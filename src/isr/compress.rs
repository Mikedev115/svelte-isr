use std::{
    io::{Read, Write},
    sync::{
        RwLock,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

use bytes::Bytes;
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use http::header::{CONTENT_ENCODING, CONTENT_TYPE};

use super::Page;

/// Below this, the headers weigh more than what compression saves.
const MIN_BYTES: usize = 1024;
/// While a visitor waits: a few milliseconds, and most of the gain.
const FAST: i32 = 5;
/// Later, for a page that people come back to.
const BEST: i32 = 11;
/// Larger pages would keep a CPU core busy for seconds at that level.
const MAX_BEST_BYTES: usize = 2 * 1024 * 1024;

/// The page's body as browsers can receive it.
///
/// Nearly every browser takes a compressed one. The plain body is several times
/// larger, so it is not kept but made again for the few who need it.
#[derive(Debug)]
pub(super) struct Body {
    pub(super) plain: Option<Bytes>,
    pub(super) br: RwLock<Option<Bytes>>,
    pub(super) gzip: Option<Bytes>,
    pub(super) len: usize,
    /// Whether `br` is as small as it gets, or somebody is working on it.
    best: AtomicBool,
}

impl Body {
    pub fn plain(body: Bytes) -> Self {
        Self::from_parts(Some(body.clone()), None, None, body.len())
    }

    pub fn from_parts(
        plain: Option<Bytes>,
        br: Option<Bytes>,
        gzip: Option<Bytes>,
        len: usize,
    ) -> Self {
        let best = AtomicBool::new(br.is_none() || len > MAX_BEST_BYTES);
        Self { plain, br: RwLock::new(br), gzip, len, best }
    }

    pub fn compressed(page: &Page) -> Self {
        let body = &page.body;
        if !is_text(page) || body.len() < MIN_BYTES {
            return Self::plain(body.clone());
        }
        let smaller = |result: Vec<u8>| (result.len() < body.len()).then(|| result.into());
        let gzip = gzip(body).and_then(smaller);
        let plain = gzip.is_none().then(|| body.clone());
        Self::from_parts(plain, brotli(body, FAST).and_then(smaller), gzip, body.len())
    }

    /// True for one caller only, who should then call `compress_best`.
    pub fn wants_best(&self) -> bool {
        !self.best.load(Relaxed) && !self.best.swap(true, Relaxed)
    }

    pub fn compress_best(&self) {
        let Some(best) = brotli(&self.to_plain(), BEST) else { return };
        let mut br = self.br.write().unwrap();
        if br.as_ref().is_some_and(|br| best.len() < br.len()) {
            *br = Some(best.into());
        }
    }

    pub fn to_plain(&self) -> Bytes {
        if let Some(plain) = &self.plain {
            return plain.clone();
        }
        let mut plain = Vec::with_capacity(self.len);
        let gzip = self.gzip.as_deref().expect("without a plain body there is a gzip one");
        GzDecoder::new(gzip).read_to_end(&mut plain).expect("we compressed it ourselves");
        plain.into()
    }

    /// Bytes in memory.
    pub fn weight(&self) -> usize {
        let len = |body: &Option<Bytes>| body.as_ref().map_or(0, Bytes::len);
        len(&self.plain) + len(&self.br.read().unwrap()) + len(&self.gzip)
    }

    pub fn is_compressed(&self) -> bool {
        self.gzip.is_some() || self.br.read().unwrap().is_some()
    }

    /// The smallest body that this `Accept-Encoding` allows, with its name.
    pub fn pick(&self, accepted: &str) -> Option<(&'static str, Bytes)> {
        let accepts = |name: &str| {
            accepted.split(',').any(|item| {
                let mut parts = item.split(';').map(str::trim);
                let known = parts.next().is_some_and(|coding| coding.eq_ignore_ascii_case(name));
                // `q=0` means "not this one"
                let weight = parts.find_map(|part| part.strip_prefix("q="));
                known && weight.is_none_or(|q| q.parse().is_ok_and(|q: f32| q > 0.0))
            })
        };
        if accepts("br")
            && let Some(body) = &*self.br.read().unwrap()
        {
            return Some(("br", body.clone()));
        }
        self.gzip.as_ref().filter(|_| accepts("gzip")).map(|body| ("gzip", body.clone()))
    }
}

/// Whether compressing it helps, and nobody did so yet.
pub(super) fn is_text(page: &Page) -> bool {
    let is_text = page.headers.get(CONTENT_TYPE).is_some_and(|kind| {
        let kind = kind.as_bytes();
        kind.starts_with(b"text/")
            || [&b"json"[..], b"xml", b"javascript"]
                .iter()
                .any(|name| kind.windows(name.len()).any(|part| part == *name))
    });
    is_text && !page.headers.contains_key(CONTENT_ENCODING)
}

fn brotli(body: &[u8], quality: i32) -> Option<Vec<u8>> {
    let params = brotli::enc::BrotliEncoderParams { quality, ..Default::default() };
    let mut out = Vec::new();
    brotli::BrotliCompress(&mut &body[..], &mut out, &params).ok()?;
    Some(out)
}

fn gzip(body: &[u8]) -> Option<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(body).ok()?;
    encoder.finish().ok()
}
