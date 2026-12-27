//! Any image becomes WebP and AVIF in several sizes, any video becomes MP4.
//!
//! ```no_run
//! # async fn example() -> Result<(), svelte_isr::media::Error> {
//! use svelte_isr::Media;
//!
//! let media = Media::open("media").await?;
//! let asset = media.save_file("photo.heic").await?; // store `asset.id()` in your database
//! let asset = media.get(asset.id()).await?;         // give this to a Svelte component
//! # Ok(()) }
//! ```
//!
//! Files are recognised by content, not by name. Originals are kept but never
//! served, because phones write the place where a photo was taken into them.

mod avif;
mod ffmpeg;
mod image;
mod serve;
mod video;

use std::{
    fmt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use bytes::Bytes;
use futures_util::{Stream, StreamExt, stream};
use http::StatusCode;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{OwnedSemaphorePermit, Semaphore, mpsc},
};

pub use serve::MediaService;

const ORIGINAL: &str = "original";
const META: &str = "meta.json";

type OnChange = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Clone)]
pub struct Config {
    /// Where the files are. One process at a time may use it.
    pub dir: PathBuf,
    /// Where [`Media::service`] is mounted. Default `/media`.
    pub url: String,
    /// Larger uploads are refused. Default 512 MiB.
    pub max_bytes: u64,
    /// Larger images are refused before they are decoded: a small file can
    /// unpack to gigabytes. Default 64 megapixels.
    pub max_pixels: u64,
    /// WebP quality, 0 to 100. Default 75.
    pub image_quality: f32,
    /// Widths to make from each image, as far as the original reaches.
    pub image_widths: Vec<u32>,
    /// Also make AVIF from photos, in the background: about 40% smaller,
    /// but slow. Default true.
    pub avif: bool,
    /// Take videos. Without it they are refused, and those that are stored stay
    /// as they are. Default true.
    pub video: bool,
    /// Longer videos are refused. Default 10 minutes.
    pub max_video_seconds: f64,
    /// Also make an AV1 version: a third smaller, but slow. Default true.
    pub av1: bool,
    /// How many images are converted at once. Each takes up to a few hundred
    /// megabytes. Default 2, or 1 with fewer than four cores.
    pub image_jobs: usize,
    /// An upload that waits longer than this for its turn is refused with
    /// [`Error::Busy`]. Default 30 seconds.
    pub max_wait: Duration,
    on_change: Option<OnChange>,
}

impl Config {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        Self {
            dir: dir.into(),
            url: "/media".into(),
            max_bytes: 512 * 1024 * 1024,
            max_pixels: 64_000_000,
            image_quality: 75.0,
            image_widths: vec![320, 640, 960, 1280, 1920, 2560],
            avif: true,
            video: true,
            max_video_seconds: 600.0,
            av1: true,
            image_jobs: (cores / 2).clamp(1, 2),
            max_wait: Duration::from_secs(30),
            on_change: None,
        }
    }

    /// Called with the [`Asset::tag`] of a video whenever its state changes, to
    /// refresh the pages that show it: `move |tag| isr.revalidate_tag(tag)`.
    pub fn on_change(mut self, f: impl Fn(&str) + Send + Sync + 'static) -> Self {
        self.on_change = Some(Arc::new(f));
        self
    }
}

/// An image or video, ready to pass to a Svelte component as a prop.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Asset {
    Image(Image),
    Video(Video),
}

impl Asset {
    pub fn id(&self) -> &str {
        match self {
            Self::Image(image) => &image.id,
            Self::Video(video) => &video.id,
        }
    }

    /// The ISR tag for pages that show this asset.
    pub fn tag(&self) -> String {
        tag(self.id())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Image {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub src: String,
    pub srcset: String,
    /// The same sizes as AVIF. Until those are made, the server answers with
    /// WebP. `None` if there will be none, as for logos and animations.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avif: Option<String>,
    /// A tiny blurred version as a `data:` URL. `None` if the image has
    /// transparent parts, where it would show through.
    pub placeholder: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Video {
    pub id: String,
    pub width: u32,
    pub height: u32,
    /// Seconds. Some files do not say before they are converted.
    pub duration: Option<f64>,
    pub status: VideoStatus,
    pub poster: String,
    /// Best first. Browsers take the first one they can play.
    pub sources: Vec<Source>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoStatus {
    Processing,
    Ready,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Source {
    pub src: String,
    pub r#type: String,
}

/// What is on disk: facts only, so that changing `Config::url` keeps working.
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Meta {
    Image(image::Meta),
    Video(video::Meta),
}

#[derive(Debug)]
pub enum Error {
    /// Not an image or video that can be converted.
    Unsupported,
    TooLarge,
    /// It looked right but could not be read.
    Broken(String),
    NotFound,
    /// Too many uploads at once. The same file can be sent again later.
    Busy,
    /// ffmpeg is needed for this file and is not installed.
    NoFfmpeg,
    Io(std::io::Error),
}

impl Error {
    /// The answer to give to an uploader.
    pub fn status(&self) -> StatusCode {
        match self {
            Self::Unsupported => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::Broken(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Busy => StatusCode::SERVICE_UNAVAILABLE,
            Self::NoFfmpeg | Self::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => f.write_str("not a supported image or video"),
            Self::TooLarge => f.write_str("the file is too large"),
            Self::Broken(why) => write!(f, "the file cannot be read: {why}"),
            Self::NotFound => f.write_str("no such image or video"),
            Self::Busy => f.write_str("too many uploads at once, try again later"),
            Self::NoFfmpeg => f.write_str("ffmpeg is not installed"),
            Self::Io(error) => write!(f, "storage: {error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// A folder of images and videos. Clones share it.
#[derive(Clone)]
pub struct Media {
    store: Arc<Store>,
    videos: mpsc::UnboundedSender<String>,
    photos: mpsc::UnboundedSender<String>,
}

struct Store {
    config: Config,
    /// Limits how many images are decoded at once, because each takes a lot of memory.
    decoding: Arc<Semaphore>,
    /// Lets one new video at a time be opened for its poster. Apart from the
    /// conversions, so that an upload does not wait for a long video.
    posters: Arc<Semaphore>,
}

impl Media {
    /// Opens the folder, and continues what was interrupted.
    pub async fn open(dir: impl Into<PathBuf>) -> Result<Self, Error> {
        Self::with_config(Config::new(dir)).await
    }

    pub async fn with_config(mut config: Config) -> Result<Self, Error> {
        fs::create_dir_all(&config.dir).await?;
        // ffmpeg must not mistake a relative path for an option or a protocol
        config.dir = fs::canonicalize(&config.dir).await?;
        config.url.truncate(config.url.trim_end_matches('/').len());

        let decoding = Arc::new(Semaphore::new(config.image_jobs.clamp(1, Semaphore::MAX_PERMITS)));
        let store = Arc::new(Store { config, decoding, posters: Arc::new(Semaphore::new(1)) });
        // half-finished uploads of an earlier run
        let _ = fs::remove_dir_all(store.tmp()).await;
        fs::create_dir_all(store.tmp()).await?;
        fs::create_dir_all(store.pending()).await?;

        let (videos, video_jobs) = mpsc::unbounded_channel();
        let (photos, photo_jobs) = mpsc::unbounded_channel();
        let mut pending = fs::read_dir(store.pending()).await?;
        while let Some(entry) = pending.next_entry().await? {
            let id = entry.file_name().to_string_lossy().into_owned();
            let is_photo = matches!(store.meta(&id).await, Ok(Meta::Image(_)));
            if is_photo || store.config.video {
                let _ = if is_photo { &photos } else { &videos }.send(id);
            }
        }
        tokio::spawn(video::convert_all(store.clone(), video_jobs));
        tokio::spawn(avif::convert_all(store.clone(), photo_jobs));
        Ok(Self { store, videos, photos })
    }

    /// Stores an upload, such as a `Field` of Axum's `Multipart`.
    ///
    /// Images can be shown when this returns, and get smaller files in the
    /// background. Videos have a poster and are converted in the background, see
    /// [`VideoStatus`]. The same file always
    /// gets the same id and is converted once.
    pub async fn save<S, E>(&self, upload: S) -> Result<Asset, Error>
    where
        S: Stream<Item = Result<Bytes, E>>,
        E: fmt::Display,
    {
        let staging = tempfile::tempdir_in(self.store.tmp())?;
        let original = staging.path().join(ORIGINAL);
        let id = self.store.receive(upload, &original).await?;

        match self.get(&id).await {
            Err(Error::NotFound) => {}
            Ok(Asset::Video(video)) if video.status == VideoStatus::Failed => {
                self.delete(&id).await?
            }
            known => return known,
        }

        let mut head = Vec::new();
        fs::File::open(&original).await?.take(64).read_to_end(&mut head).await?;
        let meta = match image::sniff(&head) {
            Some(kind) => Meta::Image(self.store.import_image(kind, staging.path()).await?),
            None if !self.store.config.video => return Err(Error::Unsupported),
            None => Meta::Video(self.store.import_video(staging.path()).await?),
        };
        write_meta(staging.path(), &meta).await?;

        let queue = match &meta {
            Meta::Video(_) => Some(&self.videos),
            Meta::Image(image) => image.wants_avif().then_some(&self.photos),
        };
        if queue.is_some() {
            fs::write(self.store.pending().join(&id), "").await?;
        }
        // The folder appears complete or not at all. If this fails because the
        // same file was uploaded twice at once, the other one is just as good.
        let renamed = fs::rename(staging.path(), self.store.dir(&id)).await;
        let asset = self.get(&id).await;
        if let (Err(error), Err(_)) = (renamed, &asset) {
            return Err(error.into());
        }
        if let Some(queue) = queue {
            let _ = queue.send(id);
        }
        asset
    }

    /// Like [`Media::save`], for a file on this machine, which stays as it is.
    pub async fn save_file(&self, path: impl AsRef<Path>) -> Result<Asset, Error> {
        let file = fs::File::open(path).await?;
        let chunks = stream::unfold(file, |mut file| async {
            let mut chunk = Vec::with_capacity(256 * 1024);
            match file.read_buf(&mut chunk).await {
                Ok(0) => None,
                Ok(_) => Some((Ok(Bytes::from(chunk)), file)),
                Err(error) => Some((Err(error), file)),
            }
        });
        self.save(chunks).await
    }

    pub async fn get(&self, id: &str) -> Result<Asset, Error> {
        let mut meta = self.store.meta(id).await?;
        if let Meta::Image(image) = &mut meta
            && self.store.config.avif
            && self.store.upgrade(id, image).await
        {
            let _ = self.photos.send(id.to_owned());
        }
        Ok(meta.describe(id, &self.store.config.url))
    }

    pub async fn delete(&self, id: &str) -> Result<(), Error> {
        if !is_id(id) {
            return Err(Error::NotFound);
        }
        let _ = fs::remove_file(self.store.pending().join(id)).await;
        match fs::remove_dir_all(self.store.dir(id)).await {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(Error::NotFound),
            result => Ok(result?),
        }
    }

    /// Serves the converted files: `router.nest_service("/media", media.service())`.
    pub fn service(&self) -> MediaService {
        MediaService::new(self.store.clone())
    }
}

impl Meta {
    fn describe(self, id: &str, url: &str) -> Asset {
        match self {
            Self::Image(meta) => Asset::Image(meta.describe(id, url)),
            Self::Video(meta) => Asset::Video(meta.describe(id, url)),
        }
    }
}

impl Store {
    fn dir(&self, id: &str) -> PathBuf {
        self.config.dir.join(id)
    }

    fn tmp(&self) -> PathBuf {
        self.config.dir.join("tmp")
    }

    /// Holds a file for each video or photo that is not finished.
    fn pending(&self) -> PathBuf {
        self.config.dir.join("pending")
    }

    async fn meta(&self, id: &str) -> Result<Meta, Error> {
        if !is_id(id) {
            return Err(Error::NotFound);
        }
        match fs::read(self.dir(id).join(META)).await {
            Ok(json) => {
                serde_json::from_slice(&json).map_err(|error| Error::Broken(error.to_string()))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(Error::NotFound),
            Err(error) => Err(error.into()),
        }
    }

    /// Waits in line for one of the jobs, first come, first served.
    async fn turn(&self, jobs: &Arc<Semaphore>) -> Result<OwnedSemaphorePermit, Error> {
        match tokio::time::timeout(self.config.max_wait, jobs.clone().acquire_owned()).await {
            Ok(permit) => Ok(permit.expect("never closed")),
            Err(_) => Err(Error::Busy),
        }
    }

    fn changed(&self, id: &str) {
        if let Some(on_change) = &self.config.on_change {
            on_change(&tag(id));
        }
    }

    /// Writes the upload to `path` and returns its id, the hash of its content.
    async fn receive<S, E>(&self, upload: S, path: &Path) -> Result<String, Error>
    where
        S: Stream<Item = Result<Bytes, E>>,
        E: fmt::Display,
    {
        let mut upload = std::pin::pin!(upload);
        let mut file = fs::File::create(path).await?;
        let mut hash = Sha256::new();
        let mut size = 0;
        let max_bytes = match self.config.video {
            true => self.config.max_bytes,
            false => self.config.max_bytes.min(image::MAX_IMAGE_BYTES),
        };
        while let Some(chunk) = upload.next().await {
            let chunk = chunk.map_err(|error| Error::Broken(error.to_string()))?;
            size += chunk.len() as u64;
            if size > max_bytes {
                return Err(Error::TooLarge);
            }
            hash.update(&chunk);
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        if size == 0 {
            return Err(Error::Unsupported);
        }
        Ok(hash.finalize()[..16].iter().map(|byte| format!("{byte:02x}")).collect())
    }
}

/// Replaces the description in one step, so a reader never sees half of it.
async fn write_meta(dir: &Path, meta: &Meta) -> Result<(), Error> {
    let json = serde_json::to_vec(meta).expect("meta is plain data");
    let part = dir.join("meta.part");
    fs::write(&part, json).await?;
    Ok(fs::rename(part, dir.join(META)).await?)
}

fn tag(id: &str) -> String {
    format!("media-{id}")
}

/// Ids come from outside, and this also keeps `../` out of paths.
fn is_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}
