//! A copy of the kept pages on disk, for when the program starts again while the
//! backend is down.
//!
//! `pages-<version>/` has a file for each page, and `expired`: which tags expired
//! since the program started. Without it, a page could come back after its data
//! was declared wrong.

use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread,
};

use bytes::Bytes;
use http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use xxhash_rust::xxh3::{xxh3_64, xxh3_128};

use super::{
    cache::{Entry, Kept, Revalidate, path_tag},
    compress::Body,
};

/// After so many expired tags, the copies start over.
const MAX_LOG: usize = if cfg!(test) { 3 } else { 100_000 };

pub(super) struct Disk {
    dir: PathBuf,
    log: Mutex<Log>,
    /// Both are there until this is dropped.
    work: Option<mpsc::Sender<Work>>,
    writer: Option<thread::JoinHandle<()>>,
}

struct Log {
    file: File,
    entries: usize,
}

enum Work {
    Write(String, Entry),
    Remove(String),
}

impl Disk {
    /// Also returns the pages that may still be shown, and the last number that
    /// `Tags` gave out.
    pub fn open(dir: &Path, version: &str) -> io::Result<(Self, Vec<(String, Entry)>, u64)> {
        let current = dir.join(format!("pages-{:016x}", xxh3_64(version.as_bytes())));
        fs::create_dir_all(&current)?;
        for other in fs::read_dir(dir)?.flatten() {
            let ours = other.file_name().to_string_lossy().starts_with("pages-");
            if ours && other.path() != current {
                let _ = fs::remove_dir_all(other.path());
            }
        }

        let log = current.join("expired");
        let mut expired: HashMap<String, u64> = HashMap::new();
        let mut last = 0;
        let bytes = fs::read(&log).unwrap_or_default();
        let mut reader = Reader(&bytes);
        while let Some((seq, tag)) = reader.number().zip(reader.text()) {
            last = last.max(seq);
            expired.insert(tag, seq);
        }

        let mut pages = Vec::new();
        for file in fs::read_dir(&current)?.flatten().map(|file| file.path()) {
            if file == log {
                continue;
            }
            let page =
                fs::read(&file).ok().and_then(|bytes| parse(&bytes)).filter(|(key, entry)| {
                    let path = path_tag(key);
                    // the empty one stands for every tag
                    let mut tags = entry.page.tags.iter().map(String::as_str).chain([&*path, ""]);
                    !tags.any(|tag| expired.get(tag).is_some_and(|at| *at > entry.started))
                });
            match page {
                Some((key, entry)) => {
                    last = last.max(entry.started);
                    pages.push((key, entry));
                }
                None => _ = fs::remove_file(file),
            }
        }

        // all of it is applied now
        // emptied like this, because Windows does not let an appending handle do it
        fs::write(&log, "")?;
        let file = File::options().append(true).open(&log)?;
        let (work, queue) = mpsc::channel();
        let folder = current.clone();
        let writer = thread::spawn(move || {
            for work in queue {
                let _ = match work {
                    Work::Write(key, entry) => write(&folder, &key, &entry),
                    Work::Remove(key) => fs::remove_file(folder.join(name(&key))),
                };
            }
        });
        let log = Mutex::new(Log { file, entries: 0 });
        let disk = Self { dir: current, log, work: Some(work), writer: Some(writer) };
        Ok((disk, pages, last))
    }

    /// Nobody waits for this. If it fails, there is no copy, and that is all.
    pub fn write(&self, key: &str, entry: &Entry) {
        self.send(Work::Write(key.to_owned(), entry.clone()));
    }

    pub fn remove(&self, key: &str) {
        self.send(Work::Remove(key.to_owned()));
    }

    fn send(&self, work: Work) {
        if let Some(queue) = &self.work {
            let _ = queue.send(work);
        }
    }

    /// Returns when it is written down, because the caller relies on it.
    pub fn expire(&self, tag: &str, seq: u64) {
        let mut log = self.log.lock().unwrap();
        let mut tag = tag;
        if log.entries >= MAX_LOG && fs::write(self.dir.join("expired"), "").is_ok() {
            log.entries = 0;
            tag = "";
        }
        let mut bytes = Vec::new();
        number(&mut bytes, seq);
        block(&mut bytes, tag.as_bytes());
        if log.file.write_all(&bytes).is_err() {
            // better no copies than wrong ones
            for file in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
                let _ = fs::remove_file(file.path());
            }
        }
        log.entries += 1;
    }
}

/// Finishes writing, so that whoever opens the folder next finds it complete.
impl Drop for Disk {
    fn drop(&mut self) {
        self.work = None;
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

fn name(key: &str) -> String {
    format!("{:032x}", xxh3_128(key.as_bytes()))
}

fn write(dir: &Path, key: &str, entry: &Entry) -> io::Result<()> {
    let page = &entry.page;
    let mut out = Vec::new();
    block(&mut out, key.as_bytes());
    number(&mut out, entry.started);
    number(&mut out, page.status.as_u16().into());
    let (kind, seconds) = match page.revalidate {
        Revalidate::Default => (0, 0),
        Revalidate::After(time) => (1, time.as_secs()),
        Revalidate::OnDemand => (2, 0),
        Revalidate::NoStore => return Ok(()),
    };
    number(&mut out, kind);
    number(&mut out, seconds);
    number(&mut out, page.headers.len() as u64);
    for (name, value) in &page.headers {
        block(&mut out, name.as_str().as_bytes());
        block(&mut out, value.as_bytes());
    }
    number(&mut out, page.tags.len() as u64);
    page.tags.iter().for_each(|tag| block(&mut out, tag.as_bytes()));
    block(&mut out, entry.etag.as_bytes());
    number(&mut out, page.body.len as u64);
    for body in [&page.body.plain, &*page.body.br.read().unwrap(), &page.body.gzip] {
        number(&mut out, body.is_some().into());
        block(&mut out, body.as_deref().unwrap_or_default());
    }
    let sum = xxh3_64(&out);
    number(&mut out, sum);

    // complete or not there at all, also when the power fails
    let (file, part) = (dir.join(name(key)), dir.join("part"));
    fs::write(&part, out)?;
    fs::rename(part, file)
}

/// `None` for anything that is not complete.
fn parse(bytes: &[u8]) -> Option<(String, Entry)> {
    let (content, sum) = bytes.split_last_chunk::<8>()?;
    if xxh3_64(content) != u64::from_le_bytes(*sum) {
        return None;
    }
    let mut reader = Reader(content);
    let key = reader.text()?;
    let started = reader.number()?;
    let status = StatusCode::from_u16(reader.number()?.try_into().ok()?).ok()?;
    let revalidate = match (reader.number()?, reader.number()?) {
        (0, _) => Revalidate::Default,
        (1, seconds) => Revalidate::After(std::time::Duration::from_secs(seconds)),
        _ => Revalidate::OnDemand,
    };
    let mut headers = HeaderMap::new();
    for _ in 0..reader.number()? {
        let name = HeaderName::from_bytes(reader.block()?).ok()?;
        headers.append(name, HeaderValue::from_bytes(reader.block()?).ok()?);
    }
    let tags = (0..reader.number()?).map(|_| reader.text()).collect::<Option<_>>()?;
    let etag = HeaderValue::from_bytes(reader.block()?).ok()?;
    let len = reader.number()?.try_into().ok()?;
    let mut body = || {
        let there = reader.number()? == 1;
        let bytes = Bytes::copy_from_slice(reader.block()?);
        Some(there.then_some(bytes))
    };
    let body = Arc::new(Body::from_parts(body()?, body()?, body()?, len));
    let page = Arc::new(Kept { status, headers, revalidate, tags, body });
    Some((key, Entry::restored(page, etag, started)))
}

fn number(out: &mut Vec<u8>, number: u64) {
    out.extend(number.to_le_bytes());
}

fn block(out: &mut Vec<u8>, bytes: &[u8]) {
    number(out, bytes.len() as u64);
    out.extend(bytes);
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn number(&mut self) -> Option<u64> {
        let (number, rest) = self.0.split_first_chunk::<8>()?;
        self.0 = rest;
        Some(u64::from_le_bytes(*number))
    }

    fn block(&mut self) -> Option<&'a [u8]> {
        let len = self.number()?.try_into().ok()?;
        let (block, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(block)
    }

    fn text(&mut self) -> Option<String> {
        String::from_utf8(self.block()?.to_vec()).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_log_forgets_pages_and_not_expiries() {
        let dir = tempfile::tempdir().unwrap();
        let entry = |started| {
            let body = Arc::new(Body::plain("x".into()));
            let page = Kept {
                status: StatusCode::OK,
                headers: HeaderMap::new(),
                revalidate: Revalidate::Default,
                tags: vec!["a".into()],
                body,
            };
            Entry::restored(Arc::new(page), HeaderValue::from_static("\"1\""), started)
        };
        let (disk, ..) = Disk::open(dir.path(), "1").unwrap();
        disk.write("/old", &entry(0));
        disk.write("/new", &entry(9));
        // the first is about the page, and pushed out by the others
        for (seq, tag) in ["a", "b", "c", "d", "e"].into_iter().enumerate() {
            disk.expire(tag, seq as u64 + 1);
        }
        drop(disk);
        let (_, pages, last) = Disk::open(dir.path(), "1").unwrap();
        let keys: Vec<_> = pages.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!((keys, last), (vec!["/new"], 9));
    }
}
