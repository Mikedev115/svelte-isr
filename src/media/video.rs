use std::{path::Path, sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::{fs, sync::mpsc};

use super::{
    Error, ORIGINAL, Source, Store, VideoStatus,
    ffmpeg::{self, Args, Input, Priority},
    image, write_meta,
};

const PROBE_LIMIT: Duration = Duration::from_secs(30);

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Meta {
    width: u32,
    height: u32,
    duration: Option<f64>,
    hdr: bool,
    status: VideoStatus,
    /// Best first.
    files: Vec<File>,
}

#[derive(Clone, Serialize, Deserialize)]
struct File {
    name: String,
    r#type: String,
}

impl Meta {
    pub fn describe(self, id: &str, url: &str) -> super::Video {
        let sources = self
            .files
            .into_iter()
            .map(|file| Source { src: format!("{url}/{id}/{}", file.name), r#type: file.r#type });
        super::Video {
            id: id.to_owned(),
            width: self.width,
            height: self.height,
            duration: self.duration,
            status: self.status,
            poster: format!("{url}/{id}/poster.webp"),
            sources: sources.collect(),
        }
    }

    /// Fits the target size, and converts HDR, which iPhones record by default
    /// and which looks grey when it is played as normal video.
    fn filter(&self) -> String {
        let scale = format!("scale={}:{},setsar=1", self.width, self.height);
        if !self.hdr {
            return format!("{scale},format=yuv420p");
        }
        format!(
            "{scale},zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,\
             tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p"
        )
    }

    /// Generous: a small server may need many times the length of the video.
    fn time_limit(&self, max_seconds: f64) -> Duration {
        Duration::from_secs_f64(600.0 + 120.0 * self.duration.unwrap_or(max_seconds))
    }
}

impl Store {
    /// Checks the video and makes its poster.
    pub async fn import_video(&self, dir: &Path) -> Result<Meta, Error> {
        let _permit = self.turn(&self.posters).await?;
        let original = dir.join(ORIGINAL);
        let max_pixels = self.config.max_pixels;
        let max_seconds = self.config.max_video_seconds;
        // a file that ffmpeg does not recognise either is not a broken video
        let info = match probe(&original, max_pixels).await {
            Err(Error::Broken(_)) => return Err(Error::Unsupported),
            info => info?,
        };
        let video = stream(&info, "video").ok_or(Error::Unsupported)?;
        let side = |name: &str| video[name].as_u64().and_then(|n| u32::try_from(n).ok());
        let (Some(mut width), Some(mut height)) = (side("width"), side("height")) else {
            return Err(Error::Unsupported);
        };
        if width == 0 || height == 0 {
            return Err(Error::Unsupported);
        }
        if u64::from(width) * u64::from(height) > max_pixels {
            return Err(Error::TooLarge);
        }
        let duration = seconds(&info);
        if duration.is_some_and(|seconds| seconds > max_seconds) {
            return Err(Error::TooLarge);
        }
        let rotation = video["side_data_list"]
            .as_array()
            .and_then(|list| list.iter().find_map(|data| data["rotation"].as_f64()));
        if rotation.is_some_and(|degrees| (degrees.abs() / 90.0).round() as i64 % 2 == 1) {
            (width, height) = (height, width);
        }

        let (width, height) = fit(width, height);
        let transfer = video["color_transfer"].as_str().unwrap_or_default();
        let meta = Meta {
            width,
            height,
            duration,
            hdr: matches!(transfer, "arib-std-b67" | "smpte2084"),
            status: VideoStatus::Processing,
            files: Vec::new(),
        };

        // the very first frame is often black
        let png = dir.join("poster.png");
        let start = duration.map_or(0.0, |seconds| (seconds / 2.0).min(1.0));
        for start in [start, 0.0] {
            let args = Args::new()
                .opts("-y")
                .opts(ffmpeg::FEW_THREADS)
                .opts("-ss")
                .arg(start.to_string())
                .args(ffmpeg::input(&original, Input::Video, max_pixels))
                .opts("-map 0:V:0 -frames:v 1 -f image2 -c:v png -vf")
                .arg(meta.filter())
                .arg(&png);
            ffmpeg::run("ffmpeg", Priority::Upload, args, PROBE_LIMIT).await?;
            if fs::try_exists(&png).await? {
                break;
            }
        }
        if !fs::try_exists(&png).await? {
            return Err(Error::Broken("the video has no pictures".into()));
        }
        image::encode_poster(png, dir.join("poster.webp"), self.config.image_quality).await?;
        Ok(meta)
    }

    /// Makes the next file a video needs. Returns whether there is more to do.
    async fn convert(&self, id: &str) -> Result<bool, Error> {
        let super::Meta::Video(mut meta) = self.meta(id).await? else {
            return Ok(false);
        };
        let dir = self.dir(id);
        if meta.files.is_empty() {
            match self.encode(&dir, &meta, "h264.mp4", H264).await {
                Ok((file, _, duration)) => {
                    meta.files.push(file);
                    meta.duration = duration.or(meta.duration);
                    meta.status = VideoStatus::Ready;
                }
                Err(error) => {
                    tracing::error!(id, %error, "video cannot be converted");
                    meta.status = VideoStatus::Failed;
                }
            }
            write_meta(&dir, &super::Meta::Video(meta.clone())).await?;
            self.changed(id);
            return Ok(self.config.av1 && meta.status == VideoStatus::Ready);
        }

        // turned off since the first file was made
        if !self.config.av1 {
            return Ok(false);
        }
        let (file, size, _) = self.encode(&dir, &meta, "av1.mp4", AV1).await?;
        if size < fs::metadata(dir.join("h264.mp4")).await?.len() {
            meta.files.insert(0, file);
            write_meta(&dir, &super::Meta::Video(meta)).await?;
            self.changed(id);
        } else {
            fs::remove_file(dir.join("av1.mp4")).await?;
        }
        Ok(false)
    }

    async fn encode(
        &self,
        dir: &Path,
        meta: &Meta,
        name: &str,
        codec: &str,
    ) -> Result<(File, u64, Option<f64>), Error> {
        let max_seconds = self.config.max_video_seconds;
        let max_pixels = self.config.max_pixels;
        let part = dir.join(format!("{name}.part"));
        let args = Args::new()
            // each thread that reads holds pictures of its own
            .opts("-y -threads 2")
            .args(ffmpeg::input(&dir.join(ORIGINAL), Input::Video, max_pixels))
            // no subtitles, and no metadata: phones store the location there
            .opts("-map 0:V:0 -map 0:a:0? -map_metadata -1 -map_chapters -1")
            .opts("-fpsmax 60 -t")
            .arg(max_seconds.to_string())
            .arg("-vf")
            .arg(meta.filter())
            .opts(codec)
            // faststart: playing can begin before the whole file has arrived
            .opts("-c:a aac -b:a 128k -ac 2 -movflags +faststart -f mp4")
            .arg(&part);
        let limit = meta.time_limit(max_seconds);
        ffmpeg::run("ffmpeg", Priority::Background, args, limit).await?;

        let info = probe(&part, max_pixels).await?;
        let r#type = mime(&info).ok_or_else(|| Error::Broken("unexpected codec".into()))?;
        let size = fs::metadata(&part).await?.len();
        fs::rename(part, dir.join(name)).await?;
        Ok((File { name: name.to_owned(), r#type }, size, seconds(&info)))
    }
}

/// Plays everywhere.
const H264: &str = "-c:v libx264 -profile:v high -preset medium -crf 23";
/// `lp` is about threads. It makes the same file, and took half the memory of
/// the default with four cores: 0.9 instead of 1.7 GB.
const AV1: &str = "-c:v libsvtav1 -preset 8 -crf 35 -g 240 -svtav1-params lp=2";

/// Converts one video at a time, because ffmpeg uses all cores for one already.
/// Every video becomes playable before any gets its slower, smaller version.
pub(super) async fn convert_all(store: Arc<Store>, mut new: mpsc::UnboundedReceiver<String>) {
    let mut playable = std::collections::VecDeque::new();
    loop {
        let id = match new.try_recv() {
            Ok(id) => id,
            Err(mpsc::error::TryRecvError::Disconnected) => return,
            Err(mpsc::error::TryRecvError::Empty) => match playable.pop_front() {
                Some(id) => id,
                None => match new.recv().await {
                    Some(id) => id,
                    None => return,
                },
            },
        };
        match store.convert(&id).await {
            Ok(true) => {
                playable.push_back(id);
                continue;
            }
            Ok(false) => {}
            // deleted meanwhile
            Err(Error::NotFound) => {}
            Err(error) => tracing::warn!(id, %error, "no AV1 version for this video"),
        }
        let _ = fs::remove_file(store.pending().join(&id)).await;
    }
}

async fn probe(path: &Path, max_pixels: u64) -> Result<Value, Error> {
    let input = ffmpeg::input(path, Input::Video, max_pixels);
    let args = Args::new().opts("-show_streams -show_format -of json").args(input);
    let json = ffmpeg::run("ffprobe", Priority::Upload, args, PROBE_LIMIT).await?;
    serde_json::from_slice(&json).map_err(|error| Error::Broken(error.to_string()))
}

fn stream<'a>(info: &'a Value, kind: &str) -> Option<&'a Value> {
    info["streams"].as_array()?.iter().find(|stream| {
        // the cover of a music file is a "video" too
        stream["codec_type"] == kind && stream["disposition"]["attached_pic"] != 1
    })
}

fn seconds(info: &Value) -> Option<f64> {
    info["format"]["duration"].as_str()?.parse().ok().filter(|seconds| *seconds > 0.0)
}

/// The largest size within 1080p, upright or sideways. Codecs need even numbers.
fn fit(width: u32, height: u32) -> (u32, u32) {
    let (w, h) = (f64::from(width), f64::from(height));
    let scale = (1920.0 / w.max(h)).min(1080.0 / w.min(h)).min(1.0);
    let even = |side: f64| ((side * scale / 2.0).round() as u32 * 2).max(2);
    (even(w), even(h))
}

/// Names the exact codec, so that a browser can skip what it cannot play
/// without downloading it.
fn mime(info: &Value) -> Option<String> {
    let video = stream(info, "video")?;
    let level = video["level"].as_u64()?;
    let mut codecs = match video["codec_name"].as_str()? {
        "h264" => format!("avc1.6400{level:02x}"),
        "av1" => format!("av01.0.{level:02}M.08"),
        _ => return None,
    };
    if stream(info, "audio").is_some() {
        codecs += ", mp4a.40.2";
    }
    Some(format!("video/mp4; codecs=\"{codecs}\""))
}
