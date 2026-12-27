//! Renders Svelte pages inside this process, without Node.
//!
//! ```no_run
//! # async fn example() {
//! use svelte_isr::Web;
//!
//! let web = Web::load("dist").unwrap(); // what `vite build` made
//! let page = web.page("Product", &serde_json::json!({ "name": "coffee" })).await;
//! let response = page.tag("products"); // return this from an Axum handler
//! # }
//! ```

use std::{
    collections::{HashMap, HashSet},
    convert::Infallible,
    fmt, fs,
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    thread,
    time::{Duration, Instant},
};

use axum_core::response::{IntoResponse, Response};
use http::{HeaderValue, Request, StatusCode, header};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use tower_http::services::ServeDir;

mod engine;

use engine::{Engines, Job, Rendered, UsedIsland};

const TEMPLATE: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<!--head-->
</head>
<body>
<!--body-->
</body>
</html>
"#;

#[derive(Debug)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Debug)]
pub struct Config {
    /// How many pages render at once, at most. One engine starts at once, the
    /// others when there is work for them, and they stop when there is none.
    /// Each takes a few megabytes. Default: the number of CPU cores.
    pub engines: usize,
    /// A render that takes longer is stopped, and the page is a 500. Default 10 s.
    pub render_timeout: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            engines: thread::available_parallelism().map_or(1, usize::from),
            render_timeout: Duration::from_secs(10),
        }
    }
}

/// Renders pages. Clones share the JavaScript engines.
#[derive(Clone)]
pub struct Web {
    engines: Arc<Engines>,
    built: Arc<Built>,
    template: Arc<[String; 3]>,
    files: PathBuf,
}

impl Web {
    /// Loads the folder that `vite build` made.
    pub fn load(dist: impl AsRef<Path>) -> Result<Self, Error> {
        Self::with_config(dist, Config::default())
    }

    /// Like [`Web::load`], with at most so many engines.
    pub fn with_engines(dist: impl AsRef<Path>, engines: usize) -> Result<Self, Error> {
        Self::with_config(dist, Config { engines, ..Config::default() })
    }

    pub fn with_config(dist: impl AsRef<Path>, config: Config) -> Result<Self, Error> {
        let read = |file: &str| {
            let path = dist.as_ref().join(file);
            fs::read_to_string(&path)
                .map_err(|error| Error(format!("{}: {error}, run the Vite build", path.display())))
        };
        let script = read("server/server.js")?;
        let manifest = read("client/.vite/manifest.json")?;
        // only there when a page has `export const islands = true`
        let styles = read("client/.vite/styles.json").unwrap_or_else(|_| "{}".into());
        let built = Built::new(&manifest, &styles, |file| read(&format!("client/{file}")))?;

        // `template` in vite.config.js
        let template = fs::read_to_string(dist.as_ref().join("server/template.html")).ok();
        Ok(Self {
            template: Arc::new(split(template.as_deref().unwrap_or(TEMPLATE))?),
            engines: Arc::new(Engines::start(script, config)?),
            built: Arc::new(built),
            files: dist.as_ref().join("client/assets"),
        })
    }

    /// Serves the built scripts and styles, compressed and cached for good:
    /// `router.nest_service("/assets", web.assets())`.
    pub fn assets(&self) -> Assets {
        let files = ServeDir::new(&self.files).precompressed_br().precompressed_gzip();
        Assets { files, built: self.built.clone() }
    }

    /// Replaces the HTML around each page. It must contain `<!--head-->` and,
    /// after it, `<!--body-->`.
    pub fn template(mut self, html: &str) -> Result<Self, Error> {
        self.template = Arc::new(split(html)?);
        Ok(self)
    }

    /// Renders `web/pages/{name}.svelte`.
    ///
    /// If that fails, the error is logged and the page is a plain 500.
    pub async fn page(&self, name: &str, props: &impl Serialize) -> Page {
        match self.render(name, props).await {
            Ok(html) => Page { status: StatusCode::OK, html, tags: Vec::new(), revalidate: None },
            Err(error) => {
                tracing::error!(page = name, %error, "render failed");
                Page {
                    status: StatusCode::INTERNAL_SERVER_ERROR,
                    html: String::new(),
                    tags: Vec::new(),
                    revalidate: None,
                }
            }
        }
    }

    async fn render(&self, name: &str, props: &impl Serialize) -> Result<String, Error> {
        let json = |error: serde_json::Error| Error(error.to_string());
        let (reply, result) = oneshot::channel();
        let props = serde_json::to_string(props).map_err(json)?;
        self.engines.send(Job {
            page: name.to_owned(),
            props: props.clone(),
            reply,
            sent: Instant::now(),
        });
        let stopped = |_| Error("the JavaScript engines stopped".into());
        let Rendered(head, body, islands) = result.await.map_err(stopped)?.map_err(Error)?;

        let [start, middle, end] = &*self.template;
        let page = self.built.pages.get(name);
        let head_tags = page.map_or("", |page| page.head.as_str());
        if page.is_some_and(|page| page.islands) {
            let wake = self.built.wake(&islands)?;
            return Ok(format!(
                "{start}{head}\n{head_tags}{wake}{middle}<div id=\"app\">{body}</div>{end}"
            ));
        }
        let scripts = page.map_or("", |page| page.scripts.as_str());
        // `<` in data such as `</script>` would end the script and start another
        let data = props.replace('<', "\\u003c");
        Ok(format!(
            "{start}{head}\n{head_tags}{middle}<div id=\"app\">{body}</div>\n\
             <script type=\"application/json\" id=\"props\">{data}</script>\n{scripts}{end}"
        ))
    }
}

/// Serves the scripts and styles that Vite built, see [`Web::assets`].
#[derive(Clone)]
pub struct Assets {
    files: ServeDir,
    built: Arc<Built>,
}

impl<B: Send + 'static> tower_service::Service<Request<B>> for Assets {
    type Response = Response;
    type Error = Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Response, Infallible>> + Send>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: Request<B>) -> Self::Future {
        let mut files = self.files.clone();
        let name = request.uri().path().trim_start_matches('/');
        // a file that was in `public/assets` keeps its name when it changes
        let cache = if self.built.files.contains(name) {
            "public, max-age=31536000, immutable"
        } else {
            "public, max-age=0, must-revalidate"
        };
        Box::pin(async move {
            let Ok(response) = files.try_call(request).await else {
                return Ok(StatusCode::INTERNAL_SERVER_ERROR.into_response());
            };
            let mut response = response.map(axum_core::body::Body::new);
            if response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED {
                response
                    .headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
            }
            Ok(response)
        })
    }
}

/// A rendered page, to return from an Axum handler.
///
/// Tags and times are instructions for [`IsrLayer`](crate::isr::IsrLayer).
#[must_use]
#[derive(Clone, Debug)]
pub struct Page {
    status: StatusCode,
    html: String,
    tags: Vec<String>,
    revalidate: Option<String>,
}

impl Page {
    pub fn status(mut self, status: StatusCode) -> Self {
        // an error page must not turn into a success
        if self.status.is_success() {
            self.status = status;
        }
        self
    }

    /// Lets `isr.revalidate_tag(tag)` and `isr.expire_tag(tag)` refresh this page.
    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }

    /// Keeps this page fresh for so many seconds. 0 means it is not kept.
    pub fn revalidate(mut self, seconds: u64) -> Self {
        self.revalidate = Some(seconds.to_string());
        self
    }

    /// Refreshes this page only when one of its tags or its path is invalidated.
    pub fn on_demand(mut self) -> Self {
        self.revalidate = Some("never".into());
        self
    }

    /// The language of this page, for `<html lang>`, when it is not the one in the
    /// template: `th` or `en-GB`.
    pub fn lang(mut self, lang: &str) -> Self {
        let valid = !lang.is_empty()
            && lang.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
        if valid && let Some(html) = with_lang(&self.html, lang) {
            self.html = html;
        }
        self
    }

    pub fn html(&self) -> &str {
        &self.html
    }
}

impl IntoResponse for Page {
    fn into_response(self) -> Response {
        let mut response = (self.status, self.html).into_response();
        let headers = response.headers_mut();
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
        for tag in self.tags {
            // from bytes, because tags may be in any language
            if let Ok(tag) = HeaderValue::from_bytes(tag.as_bytes()) {
                headers.append("x-isr-tags", tag);
            }
        }
        if let Some(revalidate) = self.revalidate {
            let value = HeaderValue::from_str(&revalidate).expect("digits or `never`");
            headers.insert("x-isr-revalidate", value);
        }
        response
    }
}

fn split(html: &str) -> Result<[String; 3], Error> {
    let parts = html.split_once("<!--head-->").and_then(|(start, rest)| {
        let (middle, end) = rest.split_once("<!--body-->")?;
        Some([start.to_owned(), middle.to_owned(), end.to_owned()])
    });
    parts.ok_or_else(|| Error("the template needs <!--head--> and then <!--body-->".into()))
}

/// Sets `lang` in the `<html>` tag that the page starts with.
fn with_lang(html: &str, lang: &str) -> Option<String> {
    let start = html.find("<html").or_else(|| html.find("<HTML"))? + "<html".len();
    let tag = &html[start..start + html[start..].find('>')?];
    let old = tag
        .split_ascii_whitespace()
        .find(|part| part.get(..5).is_some_and(|name| name.eq_ignore_ascii_case("lang=")));
    let new = format!("lang=\"{lang}\"");
    let tag = match old {
        Some(old) => tag.replacen(old, &new, 1),
        None => format!(" {new}{tag}"),
    };
    Some(format!("{}{tag}{}", &html[..start], &html[start + html[start..].find('>')?..]))
}

/// What the browser needs for each page, from what Vite wrote down.
#[derive(Default)]
struct Built {
    pages: HashMap<String, PageFiles>,
    /// For each island, its script and everything that one imports.
    islands: HashMap<String, Vec<String>>,
    /// The script that wakes the islands, and everything it imports.
    waker: Vec<String>,
    /// What is in `assets/` under a name that changes with the content.
    files: HashSet<String>,
}

#[derive(Default)]
struct PageFiles {
    /// Tags for `<head>`.
    head: String,
    /// Tags for the end of `<body>`, for a page that is interactive as a whole.
    scripts: String,
    /// Only its islands get scripts, see js/islands.js.
    islands: bool,
}

/// Names of the entries that js/vite.js adds to those of the pages.
const WAKER: &str = "islands";
const ISLAND: &str = "island-";

impl Built {
    /// `styles` is about the pages with islands. Its scripts were not built.
    fn new(
        manifest: &str,
        styles_of: &str,
        read: impl Fn(&str) -> Result<String, Error>,
    ) -> Result<Self, Error> {
        let parse = |name: &str, json: &str| -> Result<HashMap<String, Chunk>, Error> {
            serde_json::from_str(json)
                .map_err(|error| Error(format!("client/.vite/{name}: {error}")))
        };
        let manifest = parse("manifest.json", manifest)?;
        let styles_of = parse("styles.json", styles_of)?;
        let mut built = Self::default();
        for chunk in manifest.values().chain(styles_of.values()) {
            let files = [&chunk.file].into_iter().chain(&chunk.css).chain(&chunk.assets);
            let names = files.filter_map(|file| file.strip_prefix("assets/"));
            built.files.extend(names.map(str::to_owned));
        }
        for (key, start) in styles_of.iter().filter(|(_, chunk)| chunk.is_entry) {
            let head = styles(&with_imports(&styles_of, key), &read)?;
            let page = PageFiles { head, islands: true, ..Default::default() };
            built.pages.insert(start.name.clone(), page);
        }
        for (key, start) in manifest.iter().filter(|(_, chunk)| chunk.is_entry) {
            let chunks = with_imports(&manifest, key);
            let scripts = chunks.iter().map(|chunk| chunk.file.clone()).collect();

            if start.name == WAKER {
                built.waker = scripts;
            } else if let Some(island) = start.name.strip_prefix(ISLAND) {
                built.islands.insert(island.to_owned(), scripts);
            } else {
                let mut head = styles(&chunks, &read)?;
                scripts.iter().for_each(|file: &String| head += &preload(file));
                let page = PageFiles { head, scripts: script(&start.file), islands: false };
                built.pages.insert(start.name.clone(), page);
            }
        }
        if built.pages.is_empty() {
            return Err(Error("client/.vite/manifest.json has no pages".into()));
        }
        Ok(built)
    }

    /// Tags for `<head>` that wake these islands while the page is still arriving,
    /// see js/islands.js. A page without islands needs no script at all.
    fn wake(&self, islands: &[UsedIsland]) -> Result<String, Error> {
        if islands.is_empty() {
            return Ok(String::new());
        }
        let mut late = serde_json::Map::new();
        let mut early: Vec<&String> = Vec::new();
        let mut start = String::new();
        for UsedIsland(name, when) in islands {
            let scripts = self.islands.get(name).filter(|scripts| !scripts.is_empty());
            let scripts = scripts.ok_or_else(|| {
                Error(format!("the island {name} is not in dist/client, build both parts again"))
            })?;
            if when == "load" {
                start += &script(&scripts[0]);
                early.extend(
                    scripts.iter().filter(|file| !early.contains(file)).collect::<Vec<_>>(),
                );
            } else {
                // fetched when they come near the screen
                late.insert(name.clone(), format!("/{}", scripts[0]).into());
            }
        }
        // each island brings the script that watches for the others
        if start.is_empty() {
            let waker = self.waker.first();
            start = script(waker.ok_or_else(|| Error("the islands were not built".into()))?);
            early.extend(&self.waker);
        }
        let mut head: String = early.into_iter().map(|file| preload(file)).collect();
        if !late.is_empty() {
            // before the scripts, which look for it at once
            let list = serde_json::Value::Object(late).to_string().replace('<', "\\u003c");
            head += "<script type=\"application/json\" id=\"islands\">";
            head += &list;
            head += "</script>\n";
        }
        Ok(head + &start)
    }
}

/// An entry and everything it imports, each once.
fn with_imports<'a>(manifest: &'a HashMap<String, Chunk>, entry: &'a String) -> Vec<&'a Chunk> {
    let mut keys = vec![entry];
    let mut next = 0;
    while let Some(chunk) = keys.get(next).and_then(|key| manifest.get(*key)) {
        for import in &chunk.imports {
            if !keys.contains(&import) {
                keys.push(import);
            }
        }
        next += 1;
    }
    keys.iter().filter_map(|key| manifest.get(*key)).collect()
}

fn preload(file: &str) -> String {
    format!("<link rel=\"modulepreload\" href=\"/{file}\">\n")
}

/// `async`, so that nothing else waits for it. It comes after all it needs.
fn script(file: &str) -> String {
    format!("<script type=\"module\" async src=\"/{file}\"></script>\n")
}

/// Small styles go into the page itself: a browser shows nothing until it has
/// them, and fetching them takes another trip to the server.
fn styles(
    chunks: &[&Chunk],
    read: impl Fn(&str) -> Result<String, Error>,
) -> Result<String, Error> {
    let mut files: Vec<&String> = Vec::new();
    // what a page imports comes first, so that its own styles win
    for css in chunks.iter().rev().flat_map(|chunk| &chunk.css) {
        if !files.contains(&css) {
            files.push(css);
        }
    }
    let css: String = files.iter().map(|file| read(file)).collect::<Result<_, _>>()?;
    if css.len() > MAX_INLINE_CSS {
        let link = |file| format!("<link rel=\"stylesheet\" href=\"/{file}\">\n");
        return Ok(files.into_iter().map(link).collect());
    }
    if css.is_empty() {
        return Ok(css);
    }
    // `</style` in a string or comment would end the element
    Ok(format!("<style>{}</style>\n", css.trim().replace("</", "<\\/")))
}

/// Styles up to this size are part of the page. About 5 kB when compressed.
const MAX_INLINE_CSS: usize = 20_000;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Chunk {
    name: String,
    file: String,
    is_entry: bool,
    imports: Vec<String>,
    css: Vec<String>,
    assets: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"{
        "_svelte.js": {"name": "svelte", "file": "assets/svelte.js"},
        "_card.js": {"name": "card", "file": "assets/card.js", "imports": ["_svelte.js"],
            "css": ["assets/card.css"]},
        "virtual:Home": {"name": "Home", "file": "assets/Home.js", "isEntry": true,
            "imports": ["_svelte.js"]},
        "virtual:Shop": {"name": "Shop", "file": "assets/Shop.js", "isEntry": true,
            "imports": ["_card.js", "_svelte.js"], "css": ["assets/Shop.css"]}
    }"#;

    #[test]
    fn a_page_gets_only_its_own_files() {
        let read = |file: &str| Ok(format!("/* {file} </style> */"));
        let built = Built::new(MANIFEST, "{}", read).unwrap();
        let home = &built.pages["Home"];
        assert_eq!(
            home.head,
            "<link rel=\"modulepreload\" href=\"/assets/Home.js\">\n\
             <link rel=\"modulepreload\" href=\"/assets/svelte.js\">\n"
        );
        assert_eq!(
            home.scripts,
            "<script type=\"module\" async src=\"/assets/Home.js\"></script>\n"
        );
        let shop = &built.pages["Shop"].head;
        assert!(shop.starts_with(
            "<style>/* assets/card.css <\\/style> *//* assets/Shop.css <\\/style> */</style>\n"
        ));
        assert!(shop.contains("card.js") && !shop.contains("Home.js"), "{shop}");
        assert!(Built::new("{}", "{}", read).is_err());
        assert!(built.files.contains("card.css") && !built.files.contains("logo.png"));
    }

    #[test]
    fn large_styles_stay_files() {
        let built = Built::new(MANIFEST, "{}", |_| Ok(" ".repeat(15_000))).unwrap();
        let shop = &built.pages["Shop"].head;
        assert!(!shop.contains("<style>"));
        assert!(shop.starts_with("<link rel=\"stylesheet\" href=\"/assets/card.css\">"));
    }

    #[test]
    fn islands_bring_only_what_they_need() {
        let manifest = r#"{
            "_svelte.js": {"name": "svelte", "file": "assets/svelte.js"},
            "waker": {"name": "islands", "file": "assets/islands.js", "isEntry": true,
                "imports": ["_svelte.js"]},
            "cart": {"name": "island-Cart-1", "file": "assets/Cart.js", "isEntry": true,
                "imports": ["_svelte.js"], "css": ["assets/Cart.css"]},
            "map": {"name": "island-Map-2", "file": "assets/Map.js", "isEntry": true}
        }"#;
        let styles = r#"{
            "_cart": {"name": "Cart", "file": "assets/other.js", "css": ["assets/Cart.css"]},
            "doc": {"name": "Doc", "file": "assets/Doc.js", "isEntry": true, "imports": ["_cart"]}
        }"#;
        let built = Built::new(manifest, styles, |file| Ok(file.into())).unwrap();
        let doc = &built.pages["Doc"];
        assert!(doc.islands && doc.head == "<style>assets/Cart.css</style>\n", "{}", doc.head);
        assert_eq!(built.wake(&[]).unwrap(), "");

        let used = |name: &str, when: &str| UsedIsland(name.into(), when.into());
        let head = built.wake(&[used("Cart-1", "load"), used("Map-2", "visible")]).unwrap();
        // the list is there before the script that reads it
        assert_eq!(
            head,
            "<link rel=\"modulepreload\" href=\"/assets/Cart.js\">\n\
             <link rel=\"modulepreload\" href=\"/assets/svelte.js\">\n\
             <script type=\"application/json\" id=\"islands\">{\"Map-2\":\"/assets/Map.js\"}</script>\n\
             <script type=\"module\" async src=\"/assets/Cart.js\"></script>\n"
        );
        let head = built.wake(&[used("Map-2", "visible")]).unwrap();
        assert!(head.ends_with("async src=\"/assets/islands.js\"></script>\n"), "{head}");
        assert_eq!(head.matches("Map.js").count(), 1);
        assert!(built.wake(&[used("Old-3", "load")]).is_err());
    }

    #[test]
    fn the_language_replaces_the_one_in_the_template() {
        let lang = |html: &str| with_lang(html, "th");
        assert_eq!(
            lang("<!doctype html>\n<html>x").unwrap(),
            "<!doctype html>\n<html lang=\"th\">x"
        );
        assert_eq!(lang("<html dir=ltr LANG='en'>").unwrap(), "<html dir=ltr lang=\"th\">");
        assert_eq!(lang("<html\n\tlang=\"en\">é").unwrap(), "<html\n\tlang=\"th\">é");
        assert_eq!(lang("<p>no such tag</p>"), None);
    }

    #[test]
    fn a_failed_page_stays_failed() {
        let page = Page {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            html: String::new(),
            tags: vec!["สินค้า".into()],
            revalidate: None,
        };
        let response = page.status(StatusCode::NOT_FOUND).revalidate(5).into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(response.headers()["x-isr-tags"].as_bytes(), "สินค้า".as_bytes());
    }
}
