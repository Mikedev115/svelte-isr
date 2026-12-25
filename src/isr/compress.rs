use std::io::Write;

use bytes::Bytes;
use flate2::{Compression, write::GzEncoder};
use http::header::{CONTENT_ENCODING, CONTENT_TYPE};

use super::Page;

/// Below this, the headers weigh more than what compression saves.
const MIN_BYTES: usize = 1024;

/// The page's body as browsers can receive it.
#[derive(Clone, Debug, Default)]
pub(super) struct Compressed {
    pub br: Option<Bytes>,
    pub gzip: Option<Bytes>,
}

impl Compressed {
    pub fn new(page: &Page) -> Self {
        let is_text = page.headers.get(CONTENT_TYPE).is_some_and(|kind| {
            let kind = kind.as_bytes();
            kind.starts_with(b"text/")
                || [&b"json"[..], b"xml", b"javascript"]
                    .iter()
                    .any(|name| kind.windows(name.len()).any(|part| part == *name))
        });
        let encoded = page.headers.contains_key(CONTENT_ENCODING);
        if !is_text || encoded || page.body.len() < MIN_BYTES {
            return Self::default();
        }
        let smaller = |body: Vec<u8>| (body.len() < page.body.len()).then(|| body.into());
        Self { br: brotli(&page.body).and_then(smaller), gzip: gzip(&page.body).and_then(smaller) }
    }

    pub fn len(&self) -> usize {
        let len = |body: &Option<Bytes>| body.as_ref().map_or(0, Bytes::len);
        len(&self.br) + len(&self.gzip)
    }

    /// The smallest body that this `Accept-Encoding` allows, with its name.
    pub fn pick(&self, accepted: &str) -> Option<(&'static str, &Bytes)> {
        let accepts = |name: &str| {
            accepted.split(',').any(|item| {
                let mut parts = item.split(';').map(str::trim);
                let known = parts.next().is_some_and(|coding| coding.eq_ignore_ascii_case(name));
                // `q=0` means "not this one"
                let weight = parts.find_map(|part| part.strip_prefix("q="));
                known && weight.is_none_or(|q| q.parse().is_ok_and(|q: f32| q > 0.0))
            })
        };
        let br = self.br.as_ref().filter(|_| accepts("br")).map(|body| ("br", body));
        br.or_else(|| self.gzip.as_ref().filter(|_| accepts("gzip")).map(|body| ("gzip", body)))
    }
}

fn brotli(body: &[u8]) -> Option<Vec<u8>> {
    // 5 of 11: a few milliseconds, and most of the gain
    let params = brotli::enc::BrotliEncoderParams { quality: 5, ..Default::default() };
    let mut out = Vec::new();
    brotli::BrotliCompress(&mut &body[..], &mut out, &params).ok()?;
    Some(out)
}

fn gzip(body: &[u8]) -> Option<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(body).ok()?;
    encoder.finish().ok()
}
