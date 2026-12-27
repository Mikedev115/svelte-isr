//! AVIF next to the WebP files of a photo: about 40% smaller at the same quality,
//! but it takes half a minute, so nobody waits for it.

use std::{io::Write, path::Path, sync::Arc};

use ::image::DynamicImage;
use ravif::{Encoder, Img};
use rgb::FromSlice;
use tokio::{
    fs,
    io::AsyncReadExt,
    sync::{mpsc, oneshot},
};

use super::{
    Error, ORIGINAL, Store,
    image::{self, Picture},
    write_meta,
};

/// How often a photo is tried. One that needs more memory than there is would
/// otherwise stop the server again after every restart.
const TRIES: u64 = 3;

impl Store {
    /// Plans AVIF for a photo that an earlier version stored. Returns whether it
    /// has to be queued.
    pub async fn upgrade(&self, id: &str, meta: &mut image::Meta) -> bool {
        if meta.avif.is_some() {
            return false;
        }
        let pending = self.pending().join(id);
        // only one of many visitors gets to do this
        let first = fs::OpenOptions::new().write(true).create_new(true).open(&pending).await;
        if first.is_err() {
            return false;
        }
        meta.avif = Some(true);
        let saved = write_meta(&self.dir(id), &super::Meta::Image(meta.clone())).await;
        if saved.is_err() {
            meta.avif = None;
            let _ = fs::remove_file(pending).await;
        }
        saved.is_ok()
    }

    async fn make_avif(&self, id: &str) -> Result<(), Error> {
        let super::Meta::Image(meta) = self.meta(id).await? else { return Ok(()) };
        if !self.config.avif || !self.may_try(id)? {
            return Ok(());
        }
        let dir = self.dir(id);
        let mut head = Vec::new();
        fs::File::open(dir.join(ORIGINAL)).await?.take(64).read_to_end(&mut head).await?;
        let kind = image::sniff(&head).ok_or(Error::Unsupported)?;

        let widths = meta.widths;
        let largest = widths.iter().copied().max().ok_or(Error::Unsupported)?;
        let picture = {
            let max_pixels = self.config.max_pixels;
            let _permit = self.decoding.acquire().await.expect("never closed");
            let (kind, data) = image::read(kind, &dir, max_pixels).await?;
            image::blocking(move || {
                // what 0.2 stored may be an animation or a logo
                if image::is_animated(kind, &data) {
                    return Ok(None);
                }
                let picture = image::decode(kind, &data, max_pixels)?;
                // the full size of a phone's photo is not needed again
                let pixels = picture.resize(largest);
                Ok((!picture.graphic).then_some(Picture { pixels, ..picture }))
            })
            .await?
        };
        let Some(picture) = picture else { return Ok(()) };
        // the scale differs: 60 looks like WebP with 75
        let quality = (self.config.image_quality * 0.8).clamp(1.0, 100.0);
        background(move || {
            // the smallest first, because phones need it most
            widths.iter().try_for_each(|width| write(&picture, *width, quality, &dir))
        })
        .await
    }

    /// Counts the tries in the file that says the photo is not finished.
    fn may_try(&self, id: &str) -> Result<bool, Error> {
        let mut pending =
            std::fs::OpenOptions::new().append(true).create(true).open(self.pending().join(id))?;
        if pending.metadata()?.len() >= TRIES {
            tracing::warn!(id, "no AVIF for this photo: it was interrupted {TRIES} times");
            return Ok(false);
        }
        pending.write_all(b".")?;
        pending.sync_all()?;
        Ok(true)
    }
}

/// Converts one photo at a time on one thread, so that visitors get the rest.
pub(super) async fn convert_all(store: Arc<Store>, mut jobs: mpsc::UnboundedReceiver<String>) {
    while let Some(id) = jobs.recv().await {
        match store.make_avif(&id).await {
            // or deleted meanwhile
            Ok(()) | Err(Error::NotFound) => {}
            Err(_) if !store.dir(&id).exists() => {}
            Err(error) => tracing::warn!(id, %error, "no AVIF for this photo"),
        }
        let _ = fs::remove_file(store.pending().join(&id)).await;
    }
}

/// Runs on a thread of its own, at low priority, as ffmpeg does for videos.
async fn background(
    work: impl FnOnce() -> Result<(), Error> + Send + 'static,
) -> Result<(), Error> {
    let (done, result) = oneshot::channel();
    std::thread::Builder::new().name("avif".into()).spawn(move || {
        #[cfg(target_os = "linux")]
        // SAFETY: takes no pointers. On Linux it is about this thread alone.
        unsafe {
            libc::setpriority(libc::PRIO_PROCESS, 0, 19);
        }
        let result = work();
        image::release_memory();
        let _ = done.send(result);
    })?;
    result.await.unwrap_or_else(|_| Err(Error::Broken("the AVIF encoder crashed".into())))
}

fn write(picture: &Picture, width: u32, quality: f32, dir: &Path) -> Result<(), Error> {
    let path = dir.join(format!("{width}.avif"));
    if path.exists() {
        return Ok(());
    }
    let mut avif = encode(&picture.resize(width), quality)?;
    if let Some(profile) = &picture.profile {
        let Some(with) = with_profile(&avif, profile) else {
            return Err(Error::Broken("no place for the colour profile".into()));
        };
        avif = with;
    }
    let webp = std::fs::metadata(dir.join(format!("{width}.webp")))?.len();
    if avif.len() as u64 >= webp {
        return Ok(());
    }
    let part = dir.join(format!("{width}.avif.part"));
    std::fs::write(&part, avif)?;
    Ok(std::fs::rename(part, path)?)
}

fn encode(pixels: &DynamicImage, quality: f32) -> Result<Vec<u8>, Error> {
    let encoder = Encoder::new().with_quality(quality).with_alpha_quality(quality).with_speed(6);
    let (width, height) = (pixels.width() as usize, pixels.height() as usize);
    let encoded = if pixels.color().has_alpha() {
        encoder.encode_rgba(Img::new(pixels.as_bytes().as_rgba(), width, height))
    } else {
        encoder.encode_rgb(Img::new(pixels.as_bytes().as_rgb(), width, height))
    };
    Ok(encoded.map_err(|error| Error::Broken(error.to_string()))?.avif_file)
}

/// Adds a colour profile, which the encoder cannot do: a `colr` box at the end of
/// the properties (`ipco`), and its number in the list of the first image (`ipma`).
/// The boxes are those of ISO/IEC 23008-12. `None` if the file looks different
/// from what `avif-serialize` writes.
fn with_profile(avif: &[u8], profile: &[u8]) -> Option<Vec<u8>> {
    let number = |at: usize, bytes: usize| {
        let bytes = avif.get(at..at + bytes)?;
        Some(bytes.iter().fold(0usize, |n, byte| n << 8 | usize::from(*byte)))
    };
    // where the box `name` is among those from `from` to `to`
    let find = |name: &[u8; 4], mut from: usize, to: usize| {
        while from + 8 <= to {
            let end = from + number(from, 4)?.max(8);
            if avif.get(from + 4..from + 8)? == name {
                return Some((from, end.min(to)));
            }
            from = end;
        }
        None
    };
    let meta = find(b"meta", 0, avif.len())?;
    // four more bytes: a version and flags
    let iloc = find(b"iloc", meta.0 + 12, meta.1)?;
    let iprp = find(b"iprp", meta.0 + 12, meta.1)?;
    let ipco = find(b"ipco", iprp.0 + 8, iprp.1)?;
    let ipma = find(b"ipma", iprp.0 + 8, iprp.1)?;
    if ipma.0 < ipco.1 || iprp.0 < iloc.1 {
        return None;
    }

    let mut properties = 0;
    let mut at = ipco.0 + 8;
    while at < ipco.1 {
        properties += 1;
        at += number(at, 4)?.max(8);
    }
    // the first image: its id (2 bytes), how many properties, and their numbers
    let count = ipma.0 + 16 + 2;
    let list_end = count + 1 + number(count, 1)?;
    if number(ipma.0 + 8, 4)? != 0 || properties >= 127 {
        return None;
    }

    let mut colr = ((profile.len() + 12) as u32).to_be_bytes().to_vec();
    colr.extend(b"colrprof");
    colr.extend(profile);

    let mut file = avif[..ipco.1].to_vec();
    file.extend(&colr);
    file.extend(&avif[ipco.1..list_end]);
    file.push(properties + 1);
    file.extend(&avif[list_end..]);

    let mut add = |at: usize, more: usize| {
        let sum = number(at, 4)? + more;
        file.get_mut(at..at + 4)?.copy_from_slice(&u32::try_from(sum).ok()?.to_be_bytes());
        Some(())
    };
    let more = colr.len() + 1;
    add(meta.0, more)?;
    add(iprp.0, more)?;
    add(ipco.0, colr.len())?;

    // the pictures now start later in the file
    let sizes = number(iloc.0 + 12, 2)?;
    if number(iloc.0 + 8, 4)? != 0 || sizes != 0x4400 {
        return None;
    }
    let mut at = iloc.0 + 16;
    for _ in 0..number(iloc.0 + 14, 2)? {
        // id and data reference, 2 bytes each, before the number of extents
        let extents = number(at + 4, 2)?;
        at += 6;
        for _ in 0..extents {
            add(at, more)?;
            at += 8;
        }
    }
    // these are after the new box
    let ipma_size = ipma.0 + colr.len();
    let size = u32::try_from(ipma.1 - ipma.0 + 1).ok()?;
    file.get_mut(ipma_size..ipma_size + 4)?.copy_from_slice(&size.to_be_bytes());
    file[count + colr.len()] += 1;
    Some(file)
}
