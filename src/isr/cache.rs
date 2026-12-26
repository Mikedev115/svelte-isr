use std::{
    collections::HashMap,
    fmt,
    future::Future,
    io,
    panic::AssertUnwindSafe,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use bytes::Bytes;
use futures_util::FutureExt;
use http::{HeaderMap, HeaderValue, StatusCode};
use tokio::{
    sync::{Notify, Semaphore, watch},
    time::Instant,
};

use super::{
    compress::{Body, is_text},
    disk::Disk,
    tags::{Kind, Tags},
};

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// How many times a render is repeated because its data was expired meanwhile.
const MAX_ATTEMPTS: u32 = 3;
/// How many invalidated tags are remembered individually.
const MAX_TAGS: usize = 100_000;

#[derive(Clone, Debug)]
pub struct Config {
    /// How long a page stays fresh, unless the page says otherwise. Default 60 s.
    pub revalidate: Duration,
    /// How long after that the old page may still be served while a new one
    /// renders. Past it, the visitor waits for the new page. `None` = forever.
    /// Default 1 day.
    pub max_stale: Option<Duration>,
    /// Pause before trying again after a failed refresh. Default 5 s.
    pub retry_after_error: Duration,
    /// A render that takes longer counts as failed. Default 30 s.
    pub render_timeout: Duration,
    /// Memory limit for cached pages. Answers such as 404 get another sixteenth
    /// of it, so that nobody can push out the pages by asking for nonsense.
    /// Default 64 MiB.
    pub max_bytes: u64,
    /// How many background refreshes run at once, so that invalidating a popular
    /// tag does not flood the database. Default 8.
    pub max_background_renders: usize,
    /// Compress each page once, when it is rendered, instead of for every
    /// visitor. One that is asked for again is compressed harder in the
    /// background. Default true.
    pub compress: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            revalidate: Duration::from_secs(60),
            max_stale: Some(Duration::from_secs(24 * 60 * 60)),
            retry_after_error: Duration::from_secs(5),
            render_timeout: Duration::from_secs(30),
            max_bytes: 64 * 1024 * 1024,
            max_background_renders: 8,
            compress: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Revalidate {
    /// Use [`Config::revalidate`].
    #[default]
    Default,
    After(Duration),
    /// Only when a tag or path is invalidated.
    OnDemand,
    /// Do not keep this page.
    NoStore,
}

/// A rendered page.
#[derive(Clone, Debug)]
pub struct Page {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Bytes,
    pub revalidate: Revalidate,
    pub tags: Vec<String>,
}

impl Page {
    pub fn html(body: impl Into<Bytes>) -> Self {
        let mut headers = HeaderMap::new();
        headers.insert(
            http::header::CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
        Self {
            status: StatusCode::OK,
            headers,
            body: body.into(),
            revalidate: Revalidate::Default,
            tags: Vec::new(),
        }
    }

    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }

    pub fn revalidate(mut self, revalidate: Revalidate) -> Self {
        self.revalidate = revalidate;
        self
    }

    /// Temporary trouble, which must not replace a good page.
    fn is_failure(&self) -> bool {
        self.status.is_server_error() || self.status == StatusCode::TOO_MANY_REQUESTS
    }
}

/// A page in the cache.
#[derive(Clone, Debug)]
pub struct Kept {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub revalidate: Revalidate,
    pub tags: Vec<String>,
    pub(super) body: Arc<Body>,
}

impl Kept {
    /// The body as it was rendered. Compressed pages are unpacked for this.
    pub fn body(&self) -> Bytes {
        self.body.to_plain()
    }
}

/// Why there is no page to serve: rendering failed and no old page exists.
#[derive(Clone, Debug)]
pub enum RenderError {
    /// The renderer answered with an error page.
    Response(Arc<Page>),
    Failed(Arc<str>),
    Panicked,
    TimedOut,
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Response(page) => write!(f, "render answered {}", page.status),
            Self::Failed(error) => write!(f, "render failed: {error}"),
            Self::Panicked => f.write_str("render panicked"),
            Self::TimedOut => f.write_str("render timed out"),
        }
    }
}

impl std::error::Error for RenderError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Fresh from the cache.
    Hit,
    /// An old page. A new one is rendering, or the last attempt failed.
    Stale,
    /// The visitor waited for a render.
    Miss,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hit => "HIT",
            Self::Stale => "STALE",
            Self::Miss => "MISS",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Served {
    pub page: Arc<Kept>,
    pub etag: HeaderValue,
    pub status: Status,
}

#[derive(Clone)]
pub(super) struct Entry {
    pub page: Arc<Kept>,
    pub etag: HeaderValue,
    /// `Tags::now()` when the render started, before it read any data.
    pub started: u64,
    created: Instant,
    /// Set after a failed refresh.
    retry_at: Option<Instant>,
    /// From an earlier run of the program. Nobody knows what changed since, so
    /// it is only for when rendering fails.
    restored: bool,
}

impl Entry {
    pub fn restored(page: Arc<Kept>, etag: HeaderValue, started: u64) -> Self {
        Self { page, etag, started, created: Instant::now(), retry_at: None, restored: true }
    }

    fn serve(&self, status: Status) -> Served {
        Served { page: self.page.clone(), etag: self.etag.clone(), status }
    }
}

#[derive(PartialEq, Eq)]
enum Freshness {
    Fresh,
    Stale,
    /// Too old to serve, except when rendering fails.
    TooOld,
    /// Must never be served again.
    Expired,
}

type Outcome = Result<Served, RenderError>;

#[derive(Clone)]
struct Flight {
    outcome: watch::Receiver<Option<Outcome>>,
    /// Lets a waiting visitor push a queued background refresh to the front.
    urgent: Arc<Notify>,
}

struct Inner {
    config: Config,
    pages: Pages,
    /// Pages that say there is no such page. Nobody can limit how many there are.
    missing: Pages,
    tags: Tags,
    disk: Option<Arc<Disk>>,
    /// Renders in progress, at most one per key.
    flights: Mutex<HashMap<String, Flight>>,
    background: Arc<Semaphore>,
    /// One page at a time is compressed harder, so that visitors keep the CPU.
    compressing: Arc<Semaphore>,
}

type Pages = moka::sync::Cache<String, Entry>;

fn pages(max_bytes: u64, disk: Option<Arc<Disk>>) -> Pages {
    let pages = moka::sync::Cache::builder().max_capacity(max_bytes).weigher(
        |key: &String, entry: &Entry| {
            let headers: usize =
                entry.page.headers.iter().map(|(k, v)| k.as_str().len() + v.len() + 64).sum();
            let tags: usize = entry.page.tags.iter().map(|t| t.len() + 24).sum();
            // the last is about what the maps around it take
            let size = key.len() + entry.page.body.weight() + headers + tags + 1024;
            size.try_into().unwrap_or(u32::MAX)
        },
    );
    match disk {
        Some(disk) => pages
            .eviction_listener(move |key, _, cause| {
                if cause == moka::notification::RemovalCause::Size {
                    disk.remove(&key);
                }
            })
            .build(),
        None => pages.build(),
    }
}

/// The page cache. Clones share the same pages.
#[derive(Clone)]
pub struct Isr(Arc<Inner>);

impl Default for Isr {
    fn default() -> Self {
        Self::new(Config::default())
    }
}

impl Isr {
    pub fn new(config: Config) -> Self {
        Self::build(config, None, 0)
    }

    /// Like [`Isr::new`], with a copy of the pages in a folder. After a restart
    /// every page is rendered again, but while that fails, because the database
    /// is down for example, visitors get the copy.
    ///
    /// `version` stands for all that pages are made with. When it changes, the
    /// copies are dropped, because their scripts and styles may be gone. Only one
    /// program can use the folder at a time.
    pub fn with_dir(config: Config, dir: impl AsRef<Path>, version: &str) -> io::Result<Self> {
        let (disk, pages, last) = Disk::open(dir.as_ref(), version)?;
        let isr = Self::build(config, Some(Arc::new(disk)), last);
        for (key, entry) in pages {
            isr.0.pages.insert(key, entry);
        }
        Ok(isr)
    }

    fn build(config: Config, disk: Option<Arc<Disk>>, seq: u64) -> Self {
        Self(Arc::new(Inner {
            background: Arc::new(Semaphore::new(config.max_background_renders.max(1))),
            compressing: Arc::new(Semaphore::new(1)),
            tags: Tags::new(MAX_TAGS, seq),
            flights: Mutex::default(),
            pages: pages(config.max_bytes, disk.clone()),
            missing: pages(config.max_bytes / 16, None),
            disk,
            config,
        }))
    }

    /// Returns the page for `key`, rendering it if needed.
    ///
    /// The render runs in its own task, so it finishes and is cached even when
    /// the visitor who started it goes away. `render` must depend on nothing but
    /// `key`, because its result is shared by everyone who asks for that key.
    pub async fn get<F, Fut>(&self, key: &str, render: F) -> Result<Served, RenderError>
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Page, BoxError>> + Send + 'static,
    {
        if let Some(entry) = self.0.find(key) {
            let paused = entry.retry_at.is_some_and(|at| at > Instant::now());
            match self.0.freshness(key, &entry) {
                Freshness::Fresh => {
                    self.0.compress_later(&entry);
                    return Ok(entry.serve(Status::Hit));
                }
                Freshness::Stale | Freshness::TooOld if paused => {
                    return Ok(entry.serve(Status::Stale));
                }
                Freshness::Stale => {
                    let _ = self.join_or_start(key, render, true);
                    return Ok(entry.serve(Status::Stale));
                }
                Freshness::TooOld | Freshness::Expired => {}
            }
        }

        let mut flight = match self.join_or_start(key, render, false) {
            Ok(served) => return Ok(served),
            Err(flight) => flight,
        };
        match flight.outcome.wait_for(Option::is_some).await {
            Ok(outcome) => outcome.clone().expect("waited for it"),
            // the task is gone, which only happens when the runtime shuts down
            Err(_) => Err(RenderError::Failed("render was cancelled".into())),
        }
    }

    /// Refresh every page with this tag. Visitors get the old page while the new
    /// one renders, so nobody waits.
    pub fn revalidate_tag(&self, tag: &str) {
        self.0.tags.invalidate(tag, Kind::Stale);
    }

    /// Never serve the current pages with this tag again. The next visitor waits
    /// for a new one. For changes that must show at once: prices, removals.
    pub fn expire_tag(&self, tag: &str) {
        self.0.expire(tag);
    }

    /// Like [`Isr::revalidate_tag`], for one path with all its query variants.
    pub fn revalidate_path(&self, path: &str) {
        self.0.tags.invalidate(&path_tag(path), Kind::Stale);
    }

    /// Like [`Isr::expire_tag`], for one path with all its query variants.
    pub fn expire_path(&self, path: &str) {
        self.0.expire(&path_tag(path));
    }

    /// `Ok` if a page was stored just now, `Err` with the render to wait for.
    fn join_or_start<F, Fut>(
        &self,
        key: &str,
        render: F,
        background: bool,
    ) -> Result<Served, Flight>
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Page, BoxError>> + Send + 'static,
    {
        let mut flights = self.0.flights.lock().unwrap();
        if let Some(flight) = flights.get(key) {
            if !background {
                flight.urgent.notify_one();
            }
            return Err(flight.clone());
        }
        // a render may have finished between the caller's lookup and this lock
        if let Some(entry) = self.0.find(key)
            && self.0.freshness(key, &entry) == Freshness::Fresh
        {
            return Ok(entry.serve(Status::Hit));
        }

        let (tx, outcome) = watch::channel(None);
        let flight = Flight { outcome, urgent: Arc::new(Notify::new()) };
        flights.insert(key.to_owned(), flight.clone());
        drop(flights);

        let inner = self.0.clone();
        let key = key.to_owned();
        let urgent = flight.urgent.clone();
        tokio::spawn(async move {
            let _permit = if background {
                tokio::select! {
                    permit = inner.background.clone().acquire_owned() => permit.ok(),
                    () = urgent.notified() => None,
                }
            } else {
                None
            };
            let outcome = inner.render_and_store(&key, render).await;
            // whoever waits may close the cache and open its folder again
            drop(inner);
            let _ = tx.send(Some(outcome));
        });
        Err(flight)
    }
}

pub(super) fn path_tag(key: &str) -> String {
    // NUL cannot occur in a header, so a page cannot claim another page's path
    format!("\0{}", key.split(['?', '\0']).next().unwrap_or(key))
}

impl Inner {
    fn find(&self, key: &str) -> Option<Entry> {
        self.pages.get(key).or_else(|| self.missing.get(key))
    }

    fn keep(&self, key: &str, entry: &Entry) {
        let (to, from) = if entry.page.status.is_client_error() {
            (&self.missing, &self.pages)
        } else {
            (&self.pages, &self.missing)
        };
        if let Some(disk) = &self.disk {
            if entry.page.status.is_client_error() {
                disk.remove(key);
            } else {
                disk.write(key, entry);
            }
        }
        to.insert(key.to_owned(), entry.clone());
        from.invalidate(key);
    }

    fn forget(&self, key: &str) {
        self.pages.invalidate(key);
        self.missing.invalidate(key);
        if let Some(disk) = &self.disk {
            disk.remove(key);
        }
    }

    fn expire(&self, tag: &str) {
        let seq = self.tags.invalidate(tag, Kind::Expired);
        if let Some(disk) = &self.disk {
            disk.expire(tag, seq);
        }
    }

    /// Somebody asked for this page again, so a smaller body is worth the time.
    fn compress_later(&self, entry: &Entry) {
        if !entry.page.body.wants_best() {
            return;
        }
        let (body, turn) = (entry.page.body.clone(), self.compressing.clone());
        tokio::spawn(async move {
            let _turn = turn.acquire_owned().await;
            let _ = tokio::task::spawn_blocking(move || body.compress_best()).await;
        });
    }

    /// The same content as before is not compressed again.
    fn body(&self, page: &Page, etag: &HeaderValue, old: Option<&Entry>) -> Arc<Body> {
        if !self.config.compress {
            return Arc::new(Body::plain(page.body.clone()));
        }
        let same = old
            .filter(|old| old.etag == *etag && (!is_text(page) || old.page.body.is_compressed()));
        match same {
            Some(old) => old.page.body.clone(),
            None => Arc::new(Body::compressed(page)),
        }
    }

    fn marks(&self, key: &str, page: &Kept) -> super::tags::Marks {
        let path = path_tag(key);
        self.tags.latest(page.tags.iter().map(String::as_str).chain([path.as_str()]))
    }

    fn freshness(&self, key: &str, entry: &Entry) -> Freshness {
        let marks = self.marks(key, &entry.page);
        if marks.expired > entry.started {
            return Freshness::Expired;
        }
        if entry.restored {
            return Freshness::TooOld;
        }
        let fresh_for = match entry.page.revalidate {
            Revalidate::Default => Some(self.config.revalidate),
            Revalidate::After(duration) => Some(duration),
            Revalidate::OnDemand | Revalidate::NoStore => None,
        };
        let late_by = fresh_for.and_then(|d| entry.created.elapsed().checked_sub(d));
        match (late_by, self.config.max_stale) {
            (Some(late_by), Some(max)) if late_by > max => Freshness::TooOld,
            (Some(_), _) => Freshness::Stale,
            (None, _) if marks.stale > entry.started => Freshness::Stale,
            (None, _) => Freshness::Fresh,
        }
    }

    async fn render_and_store<F, Fut>(&self, key: &str, render: F) -> Outcome
    where
        F: Fn() -> Fut,
        Fut: Future<Output = Result<Page, BoxError>>,
    {
        let mut attempt = 1;
        loop {
            let started = self.tags.now();
            let work = AssertUnwindSafe(async { render().await }).catch_unwind();
            let result = match tokio::time::timeout(self.config.render_timeout, work).await {
                Ok(Ok(Ok(page))) if page.is_failure() => Err(RenderError::Response(Arc::new(page))),
                Ok(Ok(Ok(page))) => Ok(page),
                Ok(Ok(Err(error))) => Err(RenderError::Failed(error.to_string().into())),
                Ok(Err(_panic)) => Err(RenderError::Panicked),
                Err(_elapsed) => Err(RenderError::TimedOut),
            };

            let entry = result.map(|page| {
                let etag = etag(&page);
                let body = self.body(&page, &etag, self.find(key).as_ref());
                let Page { status, headers, revalidate, tags, .. } = page;
                Entry {
                    page: Arc::new(Kept { status, headers, revalidate, tags, body }),
                    etag,
                    started,
                    created: Instant::now(),
                    retry_at: None,
                    restored: false,
                }
            });

            // Hold the lock from the last check until the flight is gone. Whoever
            // joined this flight after an expiry is then sure to get newer data.
            let mut flights = self.flights.lock().unwrap();
            let outcome = match entry {
                Ok(entry) => {
                    let outdated = self.freshness(key, &entry) == Freshness::Expired;
                    if outdated && attempt < MAX_ATTEMPTS {
                        drop(flights);
                        attempt += 1;
                        continue;
                    }
                    if outdated || entry.page.revalidate == Revalidate::NoStore {
                        self.forget(key);
                    } else {
                        self.keep(key, &entry);
                    }
                    Ok(entry.serve(Status::Miss))
                }
                Err(error) => match self.find(key) {
                    Some(mut old) if self.freshness(key, &old) != Freshness::Expired => {
                        old.retry_at = Some(Instant::now() + self.config.retry_after_error);
                        let missing = old.page.status.is_client_error();
                        let pages = if missing { &self.missing } else { &self.pages };
                        pages.insert(key.to_owned(), old.clone());
                        Ok(old.serve(Status::Stale))
                    }
                    _ => Err(error),
                },
            };
            flights.remove(key);
            return outcome;
        }
    }
}

fn etag(page: &Page) -> HeaderValue {
    let hash = xxhash_rust::xxh3::xxh3_128(&page.body);
    HeaderValue::from_str(&format!("\"{hash:032x}\"")).expect("hex is a valid header")
}
