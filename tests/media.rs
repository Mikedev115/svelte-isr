//! Files as phones, cameras and attackers make them. Needs ffmpeg.

use std::{
    io::Cursor,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{Router, body::Body, http::Request};
use bytes::Bytes;
use futures_util::stream;
use http::{HeaderMap, StatusCode, header};
use http_body_util::BodyExt;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use svelte_isr::{
    Asset, Media,
    media::{Config, Error, Image, Video, VideoStatus},
};
use tempfile::TempDir;
use tower::ServiceExt;

struct Setup {
    media: Media,
    dir: TempDir,
}

async fn setup() -> Setup {
    setup_with(|config| config).await
}

async fn setup_with(change: impl FnOnce(Config) -> Config) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let media = Media::with_config(change(Config::new(dir.path()))).await.unwrap();
    Setup { media, dir }
}

impl Setup {
    async fn save(&self, data: &[u8]) -> Result<Asset, Error> {
        let chunks: Vec<_> =
            data.chunks(1000).map(|chunk| Ok::<_, Error>(Bytes::copy_from_slice(chunk))).collect();
        self.media.save(stream::iter(chunks)).await
    }

    async fn image(&self, data: &[u8]) -> Image {
        match self.save(data).await.unwrap() {
            Asset::Image(image) => image,
            other => panic!("{other:?}"),
        }
    }

    fn file(&self, id: &str, name: &str) -> Vec<u8> {
        std::fs::read(self.dir.path().join(id).join(name)).unwrap()
    }

    async fn finished(&self, id: &str) -> Video {
        for _ in 0..600 {
            let Asset::Video(video) = self.media.get(id).await.unwrap() else { panic!() };
            if !self.dir.path().join("pending").join(id).exists() {
                return video;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("still converting");
    }

    async fn fetch(&self, uri: &str, range: Option<&str>) -> (StatusCode, HeaderMap, Bytes) {
        let app: Router = Router::new().nest_service("/media", self.media.service());
        let mut request = Request::get(uri);
        if let Some(range) = range {
            request = request.header(header::RANGE, range);
        }
        let response = app.oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
        let (parts, body) = response.into_parts();
        (parts.status, parts.headers, body.collect().await.unwrap().to_bytes())
    }
}

/// Red and green above blue and white, so every turn and mirror is visible.
fn quadrants(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| match (x < width / 2, y < height / 2) {
        (true, true) => Rgb([255, 0, 0]),
        (false, true) => Rgb([0, 255, 0]),
        (true, false) => Rgb([0, 0, 255]),
        (false, false) => Rgb([255, 255, 255]),
    })
}

fn noise(width: u32, height: u32) -> RgbImage {
    let mut seed = 1u32;
    RgbImage::from_fn(width, height, |x, y| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        Rgb([(x / 8) as u8, (y / 8) as u8, (seed >> 27) as u8])
    })
}

fn encode(image: impl Into<DynamicImage>, format: ImageFormat) -> Vec<u8> {
    let mut data = Cursor::new(Vec::new());
    image.into().write_to(&mut data, format).unwrap();
    data.into_inner()
}

/// The colours of the four quadrants: r, g, b or w.
fn corners(webp: &[u8]) -> String {
    let image = image::load_from_memory_with_format(webp, ImageFormat::WebP).unwrap().to_rgb8();
    let (w, h) = image.dimensions();
    [(1, 1), (3, 1), (1, 3), (3, 3)]
        .map(|(x, y)| match image.get_pixel(w * x / 4, h * y / 4).0.map(|c| c > 128) {
            [true, false, false] => 'r',
            [false, true, false] => 'g',
            [false, false, true] => 'b',
            [true, true, true] => 'w',
            _ => '?',
        })
        .iter()
        .collect()
}

fn ffmpeg(args: &str, output: &Path) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(args.split_whitespace())
        .arg(output)
        .env("SVT_LOG", "1")
        .status()
        .unwrap();
    assert!(status.success(), "{args}");
}

fn make(dir: &TempDir, name: &str, args: &str) -> PathBuf {
    let path = dir.path().join(name);
    ffmpeg(args, &path);
    path
}

#[tokio::test]
async fn every_image_format_becomes_webp() {
    let setup = setup().await;
    let mut files: Vec<(&str, Vec<u8>)> = [
        ("jpeg", ImageFormat::Jpeg),
        ("png", ImageFormat::Png),
        ("gif", ImageFormat::Gif),
        ("webp", ImageFormat::WebP),
        ("bmp", ImageFormat::Bmp),
        ("tiff", ImageFormat::Tiff),
    ]
    .map(|(name, format)| (name, encode(quadrants(128, 64), format)))
    .into();
    files.push(("heic", include_bytes!("fixtures/quad.heic").to_vec()));
    files.push(("10-bit heic", include_bytes!("fixtures/quad10.heic").to_vec()));
    files.push(("avif", include_bytes!("fixtures/quad.avif").to_vec()));
    for (name, data) in files {
        let image = setup.image(&data).await;
        assert_eq!((image.width, image.height), (128, 64), "{name}");
        assert_eq!(image.src, format!("/media/{}/128.webp", image.id));
        assert_eq!(corners(&setup.file(&image.id, "128.webp")), "rgbw", "{name}");
    }
}

#[tokio::test]
async fn sideways_phone_photos_are_turned_upright() {
    let setup = setup().await;
    let jpeg = encode(quadrants(128, 64), ImageFormat::Jpeg);
    for (orientation, size, expected) in [
        (1, (128, 64), "rgbw"),
        (3, (128, 64), "wbgr"),
        (6, (64, 128), "brwg"),
        (8, (64, 128), "gwrb"),
    ] {
        // an EXIF block with only the orientation in it
        let mut exif =
            b"\xff\xe1\x00\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        exif.extend([orientation, 0, 0, 0, 0, 0, 0, 0]);
        let photo = [&jpeg[..2], &exif, &jpeg[2..]].concat();
        let image = setup.image(&photo).await;
        assert_eq!((image.width, image.height), size, "{orientation}");
        let file = setup.file(&image.id, &format!("{}.webp", size.0));
        assert_eq!(corners(&file), expected, "{orientation}");
        assert!(!file.windows(4).any(|bytes| bytes == b"Exif"));
    }
}

#[tokio::test]
async fn sizes_follow_the_original() {
    let setup = setup().await;
    for (width, expected) in [
        (3000, "320 640 960 1280 1920 2560"),
        (1000, "320 640 960 1000"),
        (640, "320 640"),
        (50, "50"),
    ] {
        let image = setup.image(&encode(noise(width, 90), ImageFormat::Jpeg)).await;
        let widths: Vec<_> = image
            .srcset
            .split(", ")
            .map(|part| {
                let (url, width) = part.split_once(' ').unwrap();
                let width = width.trim_end_matches('w');
                let file = setup.file(&image.id, url.rsplit('/').next().unwrap());
                let real = image::load_from_memory(&file).unwrap();
                assert_eq!(real.width().to_string(), width);
                width
            })
            .collect();
        assert_eq!(widths.join(" "), expected);
    }
}

#[tokio::test]
async fn transparency_and_color_profiles_survive() {
    let setup = setup().await;
    let logo =
        RgbaImage::from_fn(700, 700, |x, _| Rgba([200, 30, 30, if x < 350 { 0 } else { 255 }]));
    let image = setup.image(&encode(logo, ImageFormat::Png)).await;
    assert_eq!(image.placeholder, None);
    let small = image::load_from_memory(&setup.file(&image.id, "320.webp")).unwrap().to_rgba8();
    assert_eq!((small.get_pixel(10, 10)[3], small.get_pixel(300, 10)[3]), (0, 255));

    // a profile that is not sRGB, as the start of a real one
    let mut profile = vec![0; 131];
    profile[16..20].copy_from_slice(b"RGB ");
    for (format, image) in [
        (ImageFormat::Jpeg, DynamicImage::from(noise(700, 300))),
        (
            ImageFormat::Png,
            DynamicImage::from(RgbaImage::from_pixel(700, 300, Rgba([9, 9, 9, 99]))),
        ),
    ] {
        let mut data = Vec::new();
        use image::ImageEncoder;
        match format {
            ImageFormat::Jpeg => {
                let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut data);
                encoder.set_icc_profile(profile.clone()).unwrap();
                image.write_with_encoder(encoder).unwrap();
            }
            _ => {
                let mut encoder = image::codecs::png::PngEncoder::new(&mut data);
                encoder.set_icc_profile(profile.clone()).unwrap();
                image.write_with_encoder(encoder).unwrap();
            }
        }
        let image = setup.image(&data).await;
        for name in ["320.webp", "700.webp"] {
            let file = setup.file(&image.id, name);
            let reader = image::ImageReader::with_format(Cursor::new(&file), ImageFormat::WebP);
            let mut decoder = reader.into_decoder().unwrap();
            use image::ImageDecoder;
            assert_eq!(decoder.icc_profile().unwrap().as_ref(), Some(&profile), "{format:?}");
            DynamicImage::from_decoder(decoder).unwrap();
        }
    }
}

/// Waits for the background, then reads the names of the AVIF files.
async fn avifs(setup: &Setup, id: &str) -> Vec<String> {
    let pending = setup.dir.path().join("pending").join(id);
    // low priority, so it may take long next to other tests
    for _ in 0..6000 {
        if !pending.exists() {
            let files = std::fs::read_dir(setup.dir.path().join(id)).unwrap();
            let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
            let mut names: Vec<_> = names.filter(|name| name.contains(".avif")).collect();
            names.sort();
            return names;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("still converting");
}

/// `image` cannot read AVIF, ffmpeg can.
fn read_avif(avif: &[u8]) -> DynamicImage {
    let files = tempfile::tempdir().unwrap();
    let path = files.path().join("a.avif");
    std::fs::write(&path, avif).unwrap();
    let png = make(&files, "a.png", &format!("-i {} -frames:v 1", path.display()));
    image::open(png).unwrap()
}

fn photo(width: u32, height: u32) -> Vec<u8> {
    encode(noise(width, height), ImageFormat::Jpeg)
}

#[tokio::test]
async fn photos_get_avif_while_webp_is_shown() {
    let setup = setup().await;
    let image = setup.image(&photo(400, 300)).await;
    let id = &image.id;
    let srcset = ["320", "400"].map(|w| format!("/media/{id}/{w}.avif {w}w")).join(", ");
    assert_eq!(image.avif, Some(srcset));

    // the smallest is made first, so the largest is not there yet
    let url = format!("/media/{id}/400.avif");
    let (status, headers, body) = setup.fetch(&url, None).await;
    assert_eq!(
        (status, &headers[header::CONTENT_TYPE]),
        (StatusCode::OK, &"image/webp".parse().unwrap())
    );
    assert_eq!(headers[header::CACHE_CONTROL], "public, max-age=60");
    assert_eq!(body, setup.file(id, "400.webp"));

    assert_eq!(avifs(&setup, id).await, ["320.avif", "400.avif"]);
    let (status, headers, body) = setup.fetch(&url, None).await;
    assert_eq!(
        (status, &headers[header::CONTENT_TYPE]),
        (StatusCode::OK, &"image/avif".parse().unwrap())
    );
    assert_eq!(headers[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
    assert!(body.len() < setup.file(id, "400.webp").len());
    let (avif, webp) = (
        read_avif(&body).to_rgb8(),
        image::load_from_memory(&setup.file(id, "400.webp")).unwrap().to_rgb8(),
    );
    assert_eq!(avif.dimensions(), (400, 300));
    let off: u64 =
        avif.as_raw().iter().zip(webp.as_raw()).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    assert!(off / (avif.as_raw().len() as u64) < 8, "another picture");
    // the page does not change, so nothing has to be rendered again
    assert_eq!(setup.media.get(id).await.unwrap(), Asset::Image(image.clone()));

    let (status, headers, _) = setup.fetch(&format!("/media/{id}/999.avif"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!headers.contains_key(header::CACHE_CONTROL));
}

#[tokio::test]
async fn avif_keeps_transparency_and_color_profiles() {
    let setup = setup().await;
    let colors = noise(400, 300);
    let cutout = RgbaImage::from_fn(400, 300, |x, y| {
        let Rgb([r, g, b]) = *colors.get_pixel(x, y);
        Rgba([r, g, b, if x < 200 { 0 } else { 255 }])
    });
    // whole boxes and list entries must move for each length
    for (length, picture) in
        [(0, DynamicImage::from(cutout.clone())), (131, cutout.into()), (548, colors.into())]
    {
        let mut profile = vec![0; length];
        let mut data = Vec::new();
        let mut encoder = image::codecs::png::PngEncoder::new(&mut data);
        if length > 0 {
            use image::ImageEncoder;
            profile[16..20].copy_from_slice(b"RGB ");
            encoder.set_icc_profile(profile.clone()).unwrap();
        }
        picture.write_with_encoder(encoder).unwrap();
        let image = setup.image(&data).await;
        // 320 may be missing: it is only kept if it is smaller than WebP
        assert!(avifs(&setup, &image.id).await.contains(&"400.avif".into()), "{length}");
        let avif = setup.file(&image.id, "400.avif");
        let place = avif.windows(8).position(|bytes| bytes == b"colrprof");
        assert_eq!(place.is_some(), length > 0);
        if let Some(place) = place {
            assert_eq!(avif[place + 8..][..length], profile);
        }
        let shown = read_avif(&avif);
        assert_eq!((shown.width(), shown.height()), (400, 300), "{length}");
        // ffmpeg leaves the transparency out, which is a second picture in the file
        let transparent = avif.windows(4).filter(|bytes| bytes == b"auxC").count();
        assert_eq!(transparent > 0, picture.color().has_alpha(), "{length}");
    }
}

#[tokio::test]
async fn no_avif_where_it_does_not_help() {
    let setup = setup().await;
    let files = tempfile::tempdir().unwrap();
    let gif = make(&files, "a.gif", "-f lavfi -i testsrc=size=120x80:rate=5:duration=1");
    let logo = encode(quadrants(400, 300), ImageFormat::Png);
    for (name, data) in [("animation", std::fs::read(gif).unwrap()), ("logo", logo)] {
        let image = setup.image(&data).await;
        assert_eq!(image.avif, None, "{name}");
        assert!(avifs(&setup, &image.id).await.is_empty(), "{name}");

        // 0.2 did not write down which these are
        forget_avif(&setup, &image.id);
        let Asset::Image(old) = setup.media.get(&image.id).await.unwrap() else { panic!() };
        assert!(avifs(&setup, &image.id).await.is_empty(), "{name}");
        let url = old.avif.unwrap().split(' ').next().unwrap().to_owned();
        let (status, headers, _) = setup.fetch(&url, None).await;
        assert_eq!(
            (status, &headers[header::CONTENT_TYPE]),
            (StatusCode::OK, &"image/webp".parse().unwrap())
        );
        assert_eq!(headers[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
    }

    let off = setup_with(|mut config| {
        config.avif = false;
        config
    })
    .await;
    let image = off.image(&photo(400, 300)).await;
    assert_eq!(image.avif, None);
    assert!(avifs(&off, &image.id).await.is_empty());
    forget_avif(&off, &image.id);
    assert_eq!(off.media.get(&image.id).await.unwrap(), Asset::Image(image));
}

/// Makes the description look as 0.2 wrote it.
fn forget_avif(setup: &Setup, id: &str) {
    let path = setup.dir.path().join(id).join("meta.json");
    let mut meta: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(meta.as_object_mut().unwrap().remove("avif").is_some());
    std::fs::write(path, meta.to_string()).unwrap();
}

#[tokio::test]
async fn photos_of_an_earlier_version_get_avif_when_shown() {
    let setup = setup().await;
    let image = setup.image(&photo(400, 300)).await;
    avifs(&setup, &image.id).await;
    for name in ["320.avif", "400.avif"] {
        std::fs::remove_file(setup.dir.path().join(&image.id).join(name)).unwrap();
    }
    forget_avif(&setup, &image.id);
    // many visitors at once
    let gets = (0..50).map(|_| setup.media.get(&image.id));
    for asset in futures_util::future::join_all(gets).await {
        assert!(matches!(asset.unwrap(), Asset::Image(_)));
    }
    assert_eq!(setup.media.get(&image.id).await.unwrap(), Asset::Image(image.clone()));
    assert_eq!(avifs(&setup, &image.id).await, ["320.avif", "400.avif"]);
}

#[tokio::test]
async fn interrupted_avif_is_continued_but_not_forever() {
    let mut setup = setup().await;
    let image = setup.image(&photo(400, 300)).await;
    avifs(&setup, &image.id).await;
    let file = setup.dir.path().join(&image.id).join("400.avif");
    let pending = setup.dir.path().join("pending").join(&image.id);
    for (tries, expected) in [(0, true), (2, true), (3, false)] {
        std::fs::remove_file(&file).ok();
        std::fs::write(&pending, ".".repeat(tries)).unwrap();
        setup.media = Media::open(setup.dir.path()).await.unwrap();
        avifs(&setup, &image.id).await;
        assert_eq!(file.exists(), expected, "{tries}");
    }
}

#[tokio::test]
async fn a_photo_deleted_while_converting_stays_deleted() {
    let setup = setup().await;
    let first = setup.image(&photo(1300, 900)).await;
    let second = setup.image(&photo(400, 300)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    setup.media.delete(&first.id).await.unwrap();
    // the queue goes on
    assert_eq!(avifs(&setup, &second.id).await, ["320.avif", "400.avif"]);
    assert!(!setup.dir.path().join(&first.id).exists());
    assert_eq!(std::fs::read_dir(setup.dir.path().join("pending")).unwrap().count(), 0);
}

#[tokio::test]
async fn animations_keep_moving() {
    let setup = setup().await;
    let files = tempfile::tempdir().unwrap();
    let gif = make(&files, "a.gif", "-f lavfi -i testsrc=size=120x80:rate=5:duration=1");
    let Asset::Image(from_gif) = setup.media.save_file(&gif).await.unwrap() else { panic!() };
    let webp = setup.file(&from_gif.id, "120.webp");
    assert!(webp.windows(4).any(|bytes| bytes == b"ANIM"));
    let from_webp = setup.image(&webp).await;
    assert_eq!(setup.file(&from_webp.id, "120.webp"), webp);
}

#[tokio::test]
async fn dangerous_and_broken_files_are_refused() {
    let setup = setup_with(|mut config| {
        config.max_bytes = 3_000_000;
        config.max_video_seconds = 2.0;
        config
    })
    .await;
    let files = tempfile::tempdir().unwrap();
    let secret = files.path().join("secret");
    std::fs::write(&secret, "password").unwrap();
    let secret = secret.display();
    let jpeg = encode(noise(500, 500), ImageFormat::Jpeg);
    // 60 000 x 60 000 pixels in a few bytes
    let mut bomb = encode(RgbImage::new(1, 1), ImageFormat::Bmp);
    bomb[18..22].copy_from_slice(&60_000u32.to_le_bytes());
    bomb[22..26].copy_from_slice(&60_000u32.to_le_bytes());
    let long = make(&files, "long.mp4", "-f lavfi -i testsrc=size=64x64:rate=5:duration=3");
    let sound = make(&files, "sound.mp4", "-f lavfi -i sine=duration=1");

    for (name, data, expected) in [
        ("empty", vec![], 415),
        ("text", b"hello".to_vec(), 415),
        ("svg", b"<svg xmlns='http://www.w3.org/2000/svg' onload='alert(1)'/>".to_vec(), 415),
        ("html", b"<script>alert(1)</script>".to_vec(), 415),
        // these make ffmpeg read other files, unless playlists are off
        ("hls", format!("#EXTM3U\n#EXTINF:1,\nfile://{secret}\n#EXT-X-ENDLIST").into_bytes(), 415),
        ("concat", format!("ffconcat version 1.0\nfile '{secret}'").into_bytes(), 415),
        ("half a jpeg", jpeg[..200].to_vec(), 422),
        ("bomb", bomb, 413),
        ("too many bytes", vec![0; 3_000_001], 413),
        ("too long", std::fs::read(long).unwrap(), 413),
        ("only sound", std::fs::read(sound).unwrap(), 415),
    ] {
        let error = setup.save(&data).await.expect_err(name);
        assert_eq!(error.status(), expected, "{name}: {error}");
    }
    // and nothing is left behind
    let mut left: Vec<_> =
        std::fs::read_dir(setup.dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    left.sort();
    assert_eq!(left, ["pending", "tmp"]);
    assert_eq!(std::fs::read_dir(setup.dir.path().join("tmp")).unwrap().count(), 0);
}

#[tokio::test]
async fn an_interrupted_upload_leaves_nothing() {
    let setup = setup().await;
    let chunks = [Ok(Bytes::from_static(b"\xff\xd8\xff")), Err("connection lost")];
    assert!(matches!(setup.media.save(stream::iter(chunks)).await, Err(Error::Broken(_))));
    assert_eq!(std::fs::read_dir(setup.dir.path().join("tmp")).unwrap().count(), 0);
}

#[tokio::test]
async fn the_same_file_is_stored_once() {
    let setup = setup().await;
    let data = encode(noise(400, 300), ImageFormat::Jpeg);
    let (a, b) = tokio::join!(setup.image(&data), setup.image(&data));
    assert_eq!(a, b);
    assert_eq!(setup.image(&data).await, a);
    setup.media.delete(&a.id).await.unwrap();
    assert!(matches!(setup.media.get(&a.id).await, Err(Error::NotFound)));
}

#[tokio::test]
async fn only_converted_files_are_served() {
    let setup = setup().await;
    let image = setup.image(&encode(noise(400, 300), ImageFormat::Jpeg)).await;
    let (status, headers, body) = setup.fetch(&image.src, None).await;
    assert_eq!(
        (status, &headers[header::CONTENT_TYPE]),
        (StatusCode::OK, &"image/webp".parse().unwrap())
    );
    assert_eq!(headers[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
    assert_eq!(body, setup.file(&image.id, "400.webp"));
    for path in [
        format!("{}/original", image.id),
        format!("{}/meta.json", image.id),
        format!("{}/999.webp", image.id),
        format!("{}/../{}/original", image.id, image.id),
        format!("{}/..%2foriginal.webp", image.id),
        image.id.clone(),
        "../../etc/passwd".into(),
        "tmp/x.webp".into(),
    ] {
        let (status, headers, _) = setup.fetch(&format!("/media/{path}"), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert!(!headers.contains_key(header::CACHE_CONTROL), "{path}");
    }
}

#[tokio::test]
async fn a_sideways_phone_video_plays_everywhere() {
    let changes = Arc::new(Mutex::new(Vec::new()));
    let log = changes.clone();
    let setup =
        setup_with(|config| config.on_change(move |tag| log.lock().unwrap().push(tag.to_owned())))
            .await;
    let files = tempfile::tempdir().unwrap();
    let flat = make(
        &files,
        "flat.mov",
        "-f lavfi -i testsrc2=size=2560x1440:rate=30:duration=1 -f lavfi -i sine=duration=1 -c:v libx264 -preset ultrafast -shortest",
    );
    let phone = files.path().join("phone.mov");
    ffmpeg(
        &format!(
            "-display_rotation 90 -i {} -c copy -metadata location=+13.7563+100.5018/",
            flat.display()
        ),
        &phone,
    );

    let Asset::Video(video) = setup.media.save_file(&phone).await.unwrap() else { panic!() };
    assert_eq!((video.width, video.height, video.status), (1080, 1920, VideoStatus::Processing));
    assert!(video.sources.is_empty());
    let poster = image::load_from_memory(&setup.file(&video.id, "poster.webp")).unwrap();
    assert_eq!((poster.width(), poster.height()), (1080, 1920));

    let video = setup.finished(&video.id).await;
    assert_eq!(video.status, VideoStatus::Ready);
    assert!((video.duration.unwrap() - 1.0).abs() < 0.1);
    let types: Vec<_> = video.sources.iter().map(|source| source.r#type.as_str()).collect();
    assert_eq!(types[0], r#"video/mp4; codecs="av01.0.08M.08, mp4a.40.2""#);
    assert!(types[1].starts_with(r#"video/mp4; codecs="avc1.6400"#), "{types:?}");
    assert_eq!(*changes.lock().unwrap(), vec![format!("media-{}", video.id); 2]);
    for name in ["h264.mp4", "av1.mp4"] {
        let file = setup.file(&video.id, name);
        assert!(!file.windows(8).any(|bytes| bytes == b"+13.7563"), "{name} tells the location");
        let find = |atom: &[u8]| file.windows(4).position(|bytes| bytes == atom).unwrap();
        assert!(find(b"moov") < find(b"mdat"), "{name} cannot start early");
    }

    let (status, headers, body) = setup.fetch(&video.sources[0].src, Some("bytes=0-99")).await;
    assert_eq!((status, body.len()), (StatusCode::PARTIAL_CONTENT, 100));
    assert_eq!(headers[header::CONTENT_TYPE], "video/mp4");
}

#[tokio::test]
async fn hdr_and_browser_recordings() {
    let setup = setup_with(|mut config| {
        config.av1 = false;
        config
    })
    .await;
    let files = tempfile::tempdir().unwrap();
    let hdr = make(
        &files,
        "hdr.mov",
        "-f lavfi -i testsrc2=size=320x180:rate=10:duration=1 \
         -vf setparams=color_primaries=bt2020:color_trc=arib-std-b67:colorspace=bt2020nc \
         -c:v libx265 -x265-params log-level=error -pix_fmt yuv420p10le",
    );
    let Asset::Video(video) = setup.media.save_file(&hdr).await.unwrap() else { panic!() };
    assert_eq!(setup.finished(&video.id).await.status, VideoStatus::Ready);
    let probe = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "stream=pix_fmt,color_transfer", "-of", "csv=p=0"])
        .arg(setup.dir.path().join(&video.id).join("h264.mp4"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&probe.stdout).trim(), "yuv420p,bt709");

    // `MediaRecorder` does not know the length, and sizes can be odd
    let webm = make(
        &files,
        "live.webm",
        "-f lavfi -i testsrc=size=321x181:rate=10:duration=1 -c:v libvpx-vp9 -pix_fmt yuv444p -live 1 -f webm",
    );
    let Asset::Video(video) = setup.media.save_file(&webm).await.unwrap() else { panic!() };
    assert_eq!((video.width % 2, video.height % 2, video.duration), (0, 0, None));
    let video = setup.finished(&video.id).await;
    assert_eq!((video.status, video.duration), (VideoStatus::Ready, Some(1.0)));
}

#[tokio::test]
async fn a_restart_continues_converting() {
    let dir = tempfile::tempdir().unwrap();
    let files = tempfile::tempdir().unwrap();
    let clip = make(&files, "a.avi", "-f lavfi -i testsrc2=size=320x180:rate=10:duration=1");
    let id = {
        // this runtime, and the conversion in it, ends with the block
        let dir = dir.path().to_owned();
        let before = std::thread::spawn(move || {
            tokio::runtime::Runtime::new().unwrap().block_on(async {
                Media::open(dir).await.unwrap().save_file(clip).await.unwrap().id().to_owned()
            })
        });
        before.join().unwrap()
    };
    let media = Media::open(dir.path()).await.unwrap();
    let setup = Setup { media, dir };
    let video = setup.finished(&id).await;
    assert_eq!((video.status, video.sources.len()), (VideoStatus::Ready, 2));
}

/// Different videos, so that none is taken for another.
fn clips(files: &TempDir, count: usize, size: &str) -> Vec<PathBuf> {
    let clip = |n| {
        let args = format!(
            "-f lavfi -i testsrc2=size={size}:rate=10:duration=1 -metadata title={n} \
             -c:v libx264 -preset ultrafast"
        );
        make(files, &format!("{n}.mp4"), &args)
    };
    (0..count).map(clip).collect()
}

fn in_tmp(setup: &Setup) -> usize {
    std::fs::read_dir(setup.dir.path().join("tmp")).unwrap().count()
}

#[tokio::test]
async fn videos_that_arrive_together_wait_for_their_turn() {
    let setup = setup_with(|mut config| {
        config.av1 = false;
        config
    })
    .await;
    let files = tempfile::tempdir().unwrap();
    let clips = clips(&files, 8, "640x360");
    let saved =
        futures_util::future::join_all(clips.iter().map(|c| setup.media.save_file(c))).await;
    for asset in saved {
        let video = setup.finished(asset.unwrap().id()).await;
        assert_eq!(video.status, VideoStatus::Ready);
    }
}

#[tokio::test]
async fn an_upload_that_waits_too_long_can_come_back() {
    let setup = setup_with(|mut config| {
        config.max_wait = Duration::ZERO;
        config
    })
    .await;
    let files = tempfile::tempdir().unwrap();
    let clips = clips(&files, 2, "1920x1080");
    let (a, b) = tokio::join!(setup.media.save_file(&clips[0]), setup.media.save_file(&clips[1]));
    let (error, again) = match (a, b) {
        (Ok(_), Err(error)) => (error, &clips[1]),
        (Err(error), Ok(_)) => (error, &clips[0]),
        other => panic!("{other:?}"),
    };
    assert_eq!(error.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(in_tmp(&setup), 0);
    // also while the other one is converted, which takes much longer
    setup.media.save_file(again).await.unwrap();
}

#[tokio::test]
async fn a_video_uploader_who_leaves_makes_room() {
    let setup = setup().await;
    let files = tempfile::tempdir().unwrap();
    let clips = clips(&files, 4, "1920x1080");
    for clip in &clips[..3] {
        let (media, clip) = (setup.media.clone(), clip.clone());
        let upload = tokio::spawn(async move { media.save_file(clip).await });
        tokio::time::sleep(Duration::from_millis(60)).await;
        upload.abort();
        let _ = upload.await;
    }
    let last = tokio::time::timeout(Duration::from_secs(20), setup.media.save_file(&clips[3]));
    last.await.expect("still taken").unwrap();
    assert_eq!(in_tmp(&setup), 0);
}

#[tokio::test]
async fn an_image_counts_until_its_work_ends() {
    let setup = setup_with(|mut config| {
        config.image_jobs = 1;
        config.max_wait = Duration::ZERO;
        config.avif = false;
        config
    })
    .await;
    let files = tempfile::tempdir().unwrap();
    let large = files.path().join("large.png");
    std::fs::write(&large, encode(noise(6000, 4000), ImageFormat::Png)).unwrap();
    let size = std::fs::metadata(&large).unwrap().len();
    let small = |n: u32| encode(noise(20 + n, 20), ImageFormat::Png);

    let media = setup.media.clone();
    let upload = tokio::spawn(async move { media.save_file(large).await });
    // it takes its turn as soon as all of it has arrived
    let arrived = || {
        let staging = std::fs::read_dir(setup.dir.path().join("tmp")).unwrap().next()?.ok()?;
        Some(std::fs::metadata(staging.path().join("original")).ok()?.len() == size)
    };
    while arrived() != Some(true) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(matches!(setup.save(&small(0)).await, Err(Error::Busy)));
    // the uploader leaves, but the picture is in memory until the work ends
    upload.abort();
    let _ = upload.await;
    assert!(matches!(setup.save(&small(1)).await, Err(Error::Busy)));
    for _ in 0..600 {
        if setup.save(&small(2)).await.is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("still taken");
}

#[tokio::test]
async fn pictures_that_ffmpeg_reads_have_a_limit_too() {
    let setup = setup_with(|mut config| {
        config.max_pixels = 100_000;
        config
    })
    .await;
    let files = tempfile::tempdir().unwrap();
    let still = "-f lavfi -i color=gray:size=400x300 -frames:v 1 -c:v libaom-av1 -cpu-used 8";
    let avif = make(&files, "a.avif", still);
    let clip = clips(&files, 1, "400x300").remove(0);
    for file in [avif, clip] {
        let error = setup.media.save_file(&file).await.unwrap_err();
        assert_eq!(error.status(), StatusCode::PAYLOAD_TOO_LARGE, "{}: {error}", file.display());
    }
    assert_eq!(in_tmp(&setup), 0);
}

#[tokio::test]
async fn videos_can_be_turned_off_and_on() {
    let files = tempfile::tempdir().unwrap();
    let clips = clips(&files, 2, "320x180");
    let reopen = async |dir: TempDir, video, av1| {
        let mut config = Config::new(dir.path());
        (config.video, config.av1) = (video, av1);
        Setup { media: Media::with_config(config).await.unwrap(), dir }
    };
    let mut setup = reopen(tempfile::tempdir().unwrap(), true, false).await;
    let id = setup.media.save_file(&clips[0]).await.unwrap().id().to_owned();
    assert_eq!(setup.finished(&id).await.sources.len(), 1);
    let pending = setup.dir.path().join("pending").join(&id);

    // new ones are refused, and work that was left is not taken up
    std::fs::write(&pending, "").unwrap();
    setup = reopen(setup.dir, false, true).await;
    let error = setup.media.save_file(&clips[1]).await.unwrap_err();
    assert_eq!(error.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(in_tmp(&setup), 0);
    setup.image(&encode(noise(40, 30), ImageFormat::Png)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(pending.exists());
    // what is stored still plays
    let Asset::Video(video) = setup.media.get(&id).await.unwrap() else { panic!() };
    assert_eq!((video.status, video.sources.len()), (VideoStatus::Ready, 1));

    // only AV1 off, with a video that was waiting for it
    setup = reopen(setup.dir, true, false).await;
    assert_eq!(setup.finished(&id).await.sources.len(), 1);
    std::fs::write(&pending, "").unwrap();
    setup = reopen(setup.dir, true, true).await;
    assert_eq!(setup.finished(&id).await.sources.len(), 2);
}
