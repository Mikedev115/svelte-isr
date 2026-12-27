use std::{
    collections::HashSet,
    io::Cursor,
    path::{Path, PathBuf},
    time::Duration,
};

use ::image::{
    AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbImage, RgbaImage,
    codecs::{gif::GifDecoder, webp::WebPDecoder},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use fast_image_resize::Resizer;
use serde::{Deserialize, Serialize};
use tokio::fs;

use super::{
    Config, Error, ORIGINAL, Store,
    ffmpeg::{self, Args, Input, Priority},
};

/// The largest side a WebP can have.
const MAX_SIDE: u32 = 16_383;
pub(super) const MAX_IMAGE_BYTES: u64 = 128 * 1024 * 1024;
const FFMPEG_LIMIT: Duration = Duration::from_secs(120);

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Meta {
    width: u32,
    height: u32,
    pub widths: Vec<u32>,
    placeholder: Option<String>,
    /// Whether there is AVIF, or will be. Missing in what 0.2 wrote.
    #[serde(default)]
    pub avif: Option<bool>,
}

impl Meta {
    pub fn wants_avif(&self) -> bool {
        self.avif == Some(true)
    }

    pub fn describe(self, id: &str, url: &str) -> super::Image {
        let file = |width: &u32| format!("{url}/{id}/{width}.webp");
        let srcset = |format: &str| {
            let files = self.widths.iter().map(|w| format!("{url}/{id}/{w}.{format} {w}w"));
            files.collect::<Vec<_>>().join(", ")
        };
        // for the few browsers and crawlers that ignore `srcset`
        let default = self.widths.iter().rfind(|width| **width <= 1280);
        super::Image {
            id: id.to_owned(),
            width: self.width,
            height: self.height,
            src: file(default.unwrap_or(&self.widths[0])),
            srcset: srcset("webp"),
            avif: self.wants_avif().then(|| srcset("avif")),
            placeholder: self.placeholder,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Common(ImageFormat),
    Heic,
    Avif,
}

/// Recognises an image by its first bytes.
pub(super) fn sniff(head: &[u8]) -> Option<Kind> {
    if head.get(4..8) == Some(b"ftyp") {
        // the main brand, a version number, then compatible brands
        let brands = head.get(8..12).into_iter().chain(head.get(16..)?.chunks_exact(4));
        return brands.into_iter().find_map(|brand| match brand {
            b"avif" | b"avis" => Some(Kind::Avif),
            b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" => Some(Kind::Heic),
            _ => None,
        });
    }
    match ::image::guess_format(head).ok()? {
        format @ (ImageFormat::Jpeg
        | ImageFormat::Png
        | ImageFormat::Gif
        | ImageFormat::WebP
        | ImageFormat::Bmp
        | ImageFormat::Tiff) => Some(Kind::Common(format)),
        _ => None,
    }
}

impl Store {
    /// Makes the WebP files next to the original.
    pub async fn import_image(&self, kind: Kind, dir: &Path) -> Result<Meta, Error> {
        let original = dir.join(ORIGINAL);
        if fs::metadata(&original).await?.len() > MAX_IMAGE_BYTES {
            return Err(Error::TooLarge);
        }
        let permit = self.turn(&self.decoding).await?;

        let (kind, data) = read(kind, dir, self.config.max_pixels).await?;
        let config = self.config.clone();
        let out = dir.to_owned();
        // The work goes on when the uploader leaves, so it keeps the permit itself.
        let (meta, animated, _permit) = blocking(move || {
            let animated = is_animated(kind, &data);
            let picture = decode(kind, &data, config.max_pixels)?;
            if animated {
                let width = picture.pixels.width();
                std::fs::write(out.join(format!("{width}.webp")), &data)?;
                return Ok((picture.meta(vec![width], false), true, permit));
            }
            Ok((picture.write(&config, &out)?, false, permit))
        })
        .await?;

        // an animated WebP is served as it is, a GIF is converted
        if animated && kind == Kind::Common(ImageFormat::Gif) {
            let args = Args::new()
                .opts("-y")
                .args(ffmpeg::input(&original, Input::Gif, self.config.max_pixels))
                .opts("-c:v libwebp_anim -loop 0 -f webp -quality")
                .arg(self.config.image_quality.to_string())
                .arg(dir.join(format!("{}.webp", meta.width)));
            ffmpeg::run("ffmpeg", Priority::Upload, args, FFMPEG_LIMIT).await?;
        }
        Ok(meta)
    }
}

/// Reads the original as something that [`decode`] knows.
pub(super) async fn read(
    kind: Kind,
    dir: &Path,
    max_pixels: u64,
) -> Result<(Kind, Vec<u8>), Error> {
    let original = dir.join(ORIGINAL);
    if kind != Kind::Avif {
        return Ok((kind, fs::read(&original).await?));
    }
    let png = dir.join("avif.png");
    let args = Args::new()
        .opts("-y")
        .opts(ffmpeg::FEW_THREADS)
        .args(ffmpeg::input(&original, Input::Video, max_pixels))
        .opts("-frames:v 1 -f image2 -c:v png")
        .arg(&png);
    ffmpeg::run("ffmpeg", Priority::Upload, args, FFMPEG_LIMIT).await?;
    let data = fs::read(&png).await?;
    fs::remove_file(png).await?;
    Ok((Kind::Common(ImageFormat::Png), data))
}

/// Encodes a video frame that ffmpeg wrote as PNG.
pub(super) async fn encode_poster(png: PathBuf, webp: PathBuf, quality: f32) -> Result<(), Error> {
    blocking(move || {
        let data = std::fs::read(&png)?;
        let picture = decode(Kind::Common(ImageFormat::Png), &data, u64::MAX)?;
        std::fs::write(webp, picture.encode(picture.pixels.width(), quality)?)?;
        Ok(std::fs::remove_file(png)?)
    })
    .await
}

pub(super) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    let result = tokio::task::spawn_blocking(move || {
        let result = work();
        release_memory();
        result
    })
    .await;
    result.unwrap_or_else(|_| Err(Error::Broken("the decoder crashed".into())))
}

/// Gives the memory of decoded images back to the system. glibc otherwise keeps
/// hundreds of megabytes for later, which is all there is on a small server.
pub(super) fn release_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: takes no pointers, and may be called from any thread
    unsafe {
        libc::malloc_trim(0);
    }
}

pub(super) struct Picture {
    /// Upright, 8 bits, either RGB or RGBA.
    pub pixels: DynamicImage,
    /// The colour profile, unless it is plain sRGB. iPhones use a wider one,
    /// and without it their photos look pale.
    pub profile: Option<Vec<u8>>,
    /// Few colours, such as a logo or a screenshot.
    pub graphic: bool,
}

pub(super) fn decode(kind: Kind, data: &[u8], max_pixels: u64) -> Result<Picture, Error> {
    let check = |width: u64, height: u64| match width.checked_mul(height) {
        Some(pixels) if pixels <= max_pixels => Ok(()),
        _ => Err(Error::TooLarge),
    };
    let (pixels, profile) = match kind {
        Kind::Common(format) => {
            let broken = |error: ::image::ImageError| Error::Broken(error.to_string());
            let reader = ImageReader::with_format(Cursor::new(data), format);
            let mut decoder = reader.into_decoder().map_err(broken)?;
            let (width, height) = decoder.dimensions();
            check(width.into(), height.into())?;
            let profile = decoder.icc_profile().ok().flatten();
            // phones store photos sideways and note which way is up
            let orientation = decoder.orientation().map_err(broken)?;
            let mut pixels = DynamicImage::from_decoder(decoder).map_err(broken)?;
            pixels.apply_orientation(orientation);
            (pixels, profile)
        }
        Kind::Heic => {
            let broken = |error: heic_decoder::HeifError| Error::Broken(error.to_string());
            let info = heic_decoder::probe(data).map_err(broken)?;
            // before cropping, because that much is decoded
            check(info.coded_width as u64, info.coded_height as u64)?;
            // already upright
            let photo = heic_decoder::decode(data).map_err(broken)?;
            let pixels = if photo.alpha.is_some() {
                let rgba = photo.to_rgba8().map_err(broken)?;
                RgbaImage::from_raw(rgba.width as u32, rgba.height as u32, rgba.data)
                    .map(DynamicImage::from)
            } else {
                let rgb = photo.to_rgb8().map_err(broken)?;
                RgbImage::from_raw(rgb.width as u32, rgb.height as u32, rgb.data)
                    .map(DynamicImage::from)
            };
            let pixels = pixels.ok_or_else(|| Error::Broken("unknown pixel layout".into()))?;
            (pixels, photo.metadata.icc_profile)
        }
        Kind::Avif => unreachable!("converted to PNG before"),
    };

    let transparent = pixels.color().has_alpha() && {
        let rgba = pixels.to_rgba8();
        rgba.pixels().any(|pixel| pixel[3] < 255)
    };
    let pixels = if transparent {
        DynamicImage::from(pixels.into_rgba8())
    } else {
        DynamicImage::from(pixels.into_rgb8())
    };
    let lossless =
        matches!(kind, Kind::Common(ImageFormat::Png | ImageFormat::Bmp | ImageFormat::Gif));
    Ok(Picture {
        graphic: lossless && has_few_colors(&pixels),
        // the pixels are RGB now, so a CMYK or grey profile no longer fits
        profile: profile.filter(|icc| icc.get(16..20) == Some(b"RGB ") && !is_srgb(icc)),
        pixels,
    })
}

impl Picture {
    fn write(&self, config: &Config, dir: &Path) -> Result<Meta, Error> {
        let (width, height) = (self.pixels.width(), self.pixels.height());
        let largest = config.image_widths.iter().copied().max().unwrap_or(2560);
        let mut widths = config.image_widths.clone();
        widths.push(width.min(largest));
        widths.retain(|w| *w <= width && scaled(height, *w, width) <= MAX_SIDE && *w <= MAX_SIDE);
        widths.sort_unstable();
        widths.dedup();
        if widths.is_empty() {
            return Err(Error::TooLarge);
        }
        std::thread::scope(|scope| {
            let encode = |width: u32| -> Result<(), Error> {
                let webp = self.encode(width, config.image_quality)?;
                Ok(std::fs::write(dir.join(format!("{width}.webp")), webp)?)
            };
            let jobs: Vec<_> = widths.iter().map(|w| scope.spawn(move || encode(*w))).collect();
            jobs.into_iter().try_for_each(|job| {
                job.join().unwrap_or(Err(Error::Broken("encoder crashed".into())))
            })
        })?;
        // sharp edges stay sharp in WebP without loss, and that is small already
        Ok(self.meta(widths, config.avif && !self.graphic))
    }

    fn meta(&self, widths: Vec<u32>, avif: bool) -> Meta {
        let placeholder = (!self.pixels.color().has_alpha())
            .then(|| self.resize(16))
            .map(|tiny| encoder(&tiny).encode(40.0))
            .map(|webp| format!("data:image/webp;base64,{}", STANDARD.encode(&*webp)));
        Meta {
            width: self.pixels.width(),
            height: self.pixels.height(),
            widths,
            placeholder,
            avif: Some(avif),
        }
    }

    pub fn resize(&self, width: u32) -> DynamicImage {
        if width >= self.pixels.width() {
            return self.pixels.clone();
        }
        let height = scaled(self.pixels.height(), width, self.pixels.width());
        let mut small = DynamicImage::new(width, height, self.pixels.color());
        Resizer::new().resize(&self.pixels, &mut small, None).expect("both have the same layout");
        small
    }

    fn encode(&self, width: u32, quality: f32) -> Result<Vec<u8>, Error> {
        let pixels = self.resize(width);
        let encoder = encoder(&pixels);
        let mut webp = encoder.encode(quality);
        if self.graphic {
            // sharp edges, and often smaller too
            let lossless = encoder.encode_lossless();
            if lossless.len() <= webp.len() {
                webp = lossless;
            }
        }
        if webp.is_empty() {
            return Err(Error::Broken("the WebP encoder failed".into()));
        }
        Ok(match &self.profile {
            Some(profile) => with_profile(&webp, profile, &pixels),
            None => webp.to_vec(),
        })
    }
}

fn encoder(pixels: &DynamicImage) -> webp::Encoder<'_> {
    let layout = match pixels.color().has_alpha() {
        true => webp::PixelLayout::Rgba,
        false => webp::PixelLayout::Rgb,
    };
    webp::Encoder::new(pixels.as_bytes(), layout, pixels.width(), pixels.height())
}

fn scaled(side: u32, to: u32, from: u32) -> u32 {
    let scaled = (u64::from(side) * u64::from(to) + u64::from(from) / 2) / u64::from(from);
    scaled.max(1) as u32
}

pub(super) fn is_animated(kind: Kind, data: &[u8]) -> bool {
    match kind {
        Kind::Common(ImageFormat::Gif) => GifDecoder::new(Cursor::new(data))
            .is_ok_and(|gif| gif.into_frames().take(2).filter(Result::is_ok).count() == 2),
        Kind::Common(ImageFormat::WebP) => {
            WebPDecoder::new(Cursor::new(data)).is_ok_and(|webp| webp.has_animation())
        }
        _ => false,
    }
}

fn has_few_colors(pixels: &DynamicImage) -> bool {
    let channels = usize::from(pixels.color().channel_count());
    let mut colors = HashSet::new();
    pixels.as_bytes().chunks_exact(channels).all(|pixel| {
        colors.insert(pixel);
        colors.len() <= 1024
    })
}

/// Browsers assume sRGB, so such a profile is only extra bytes.
fn is_srgb(icc: &[u8]) -> bool {
    let ascii = icc.windows(4).any(|name| name == b"sRGB");
    let utf16 = icc.windows(8).any(|name| name == b"\0s\0R\0G\0B");
    ascii || utf16
}

/// Adds a colour profile to a WebP file, which `libwebp` does not do itself.
/// See <https://developers.google.com/speed/webp/docs/riff_container>.
fn with_profile(webp: &[u8], profile: &[u8], pixels: &DynamicImage) -> Vec<u8> {
    const HAS_PROFILE: u8 = 0x20;
    const HAS_ALPHA: u8 = 0x10;
    let chunks = &webp[12..];
    let (mut header, rest) = if chunks.starts_with(b"VP8X") {
        (chunks[..18].to_vec(), &chunks[18..])
    } else {
        let mut header = b"VP8X\x0a\0\0\0\0\0\0\0".to_vec();
        header.extend(&(pixels.width() - 1).to_le_bytes()[..3]);
        header.extend(&(pixels.height() - 1).to_le_bytes()[..3]);
        (header, chunks)
    };
    header[8] |= HAS_PROFILE;
    if pixels.color().has_alpha() {
        header[8] |= HAS_ALPHA;
    }

    let mut body = b"WEBP".to_vec();
    body.extend(header);
    body.extend(b"ICCP");
    body.extend((profile.len() as u32).to_le_bytes());
    body.extend(profile);
    if profile.len() % 2 == 1 {
        body.push(0);
    }
    body.extend(rest);

    let mut file = b"RIFF".to_vec();
    file.extend((body.len() as u32).to_le_bytes());
    file.extend(body);
    file
}
