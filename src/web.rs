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
    collections::HashMap,
    convert::Infallible,
    fmt, fs,
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Arc, Mutex, mpsc},
    task::{Context, Poll},
    thread,
};

use axum_core::response::{IntoResponse, Response};
use deno_core::{JsRuntime, RuntimeOptions, v8};
use http::{HeaderValue, Request, StatusCode, header};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use tower_http::services::ServeDir;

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

/// Renders pages. Clones share the JavaScript engines.
#[derive(Clone)]
pub struct Web {
    jobs: mpsc::Sender<Job>,
    /// For each page, the tags for its scripts and styles.
    assets: Arc<HashMap<String, String>>,
    template: Arc<[String; 3]>,
    files: PathBuf,
}

struct Job {
    page: String,
    props: String,
    reply: oneshot::Sender<Result<Rendered, String>>,
}

struct Rendered {
    head: String,
    body: String,
}

impl Web {
    /// Loads the folder that `vite build` made, with one engine per CPU core.
    pub fn load(dist: impl AsRef<Path>) -> Result<Self, Error> {
        let engines = thread::available_parallelism().map_or(1, usize::from);
        Self::with_engines(dist, engines)
    }

    /// Each engine renders one page at a time and takes a few megabytes.
    pub fn with_engines(dist: impl AsRef<Path>, engines: usize) -> Result<Self, Error> {
        let read = |file: &str| {
            let path = dist.as_ref().join(file);
            fs::read_to_string(&path)
                .map_err(|error| Error(format!("{}: {error}, run the Vite build", path.display())))
        };
        let script: Arc<str> = read("server/server.js")?.into();
        let manifest = read("client/.vite/manifest.json")?;
        let assets = page_assets(&manifest, |file| read(&format!("client/{file}")))?.into();

        // `template` in vite.config.js
        let template = fs::read_to_string(dist.as_ref().join("server/template.html")).ok();

        let (jobs, queue) = mpsc::channel();
        let queue = Arc::new(Mutex::new(queue));
        for _ in 0..engines.max(1) {
            let (started, start) = mpsc::channel();
            let (script, queue) = (script.clone(), queue.clone());
            // an engine cannot move to another thread
            thread::spawn(move || run_engine(&script, &queue, &started));
            start.recv().map_err(|_| Error("the JavaScript engine crashed".into()))??;
        }
        Ok(Self {
            jobs,
            assets,
            template: Arc::new(split(template.as_deref().unwrap_or(TEMPLATE))?),
            files: dist.as_ref().join("client/assets"),
        })
    }

    /// Serves the built scripts and styles, compressed and cached for good:
    /// `router.nest_service("/assets", web.assets())`.
    pub fn assets(&self) -> Assets {
        Assets(ServeDir::new(&self.files).precompressed_br().precompressed_gzip())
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
        let job = Job { page: name.to_owned(), props: props.clone(), reply };
        let stopped = || Error("the JavaScript engines stopped".into());
        self.jobs.send(job).map_err(|_| stopped())?;
        let Rendered { head, body } = result.await.map_err(|_| stopped())?.map_err(Error)?;

        // `<` in data such as `</script>` would end the script and start another
        let data = props.replace('<', "\\u003c");
        let [start, middle, end] = &*self.template;
        let assets = self.assets.get(name).map_or("", String::as_str);
        Ok(format!(
            "{start}{head}\n{assets}{middle}<div id=\"app\">{body}</div>\n\
             <script type=\"application/json\" id=\"props\">{data}</script>{end}"
        ))
    }
}

/// Serves the scripts and styles that Vite built, see [`Web::assets`].
#[derive(Clone)]
pub struct Assets(ServeDir);

impl<B: Send + 'static> tower_service::Service<Request<B>> for Assets {
    type Response = Response;
    type Error = Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Response, Infallible>> + Send>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: Request<B>) -> Self::Future {
        let mut files = self.0.clone();
        Box::pin(async move {
            let Ok(response) = files.try_call(request).await else {
                return Ok(StatusCode::INTERNAL_SERVER_ERROR.into_response());
            };
            let mut response = response.map(axum_core::body::Body::new);
            if response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED {
                // a changed file gets another name
                response.headers_mut().insert(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("public, max-age=31536000, immutable"),
                );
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

/// The tags in `<head>` that each page needs, from what Vite wrote down.
///
/// Small styles go into the page itself: a browser shows nothing until it has
/// them, and fetching them takes another trip to the server.
fn page_assets(
    manifest: &str,
    read: impl Fn(&str) -> Result<String, Error>,
) -> Result<HashMap<String, String>, Error> {
    let manifest: HashMap<String, Chunk> = serde_json::from_str(manifest)
        .map_err(|error| Error(format!("client/.vite/manifest.json: {error}")))?;
    let mut pages = HashMap::new();
    for (key, start) in manifest.iter().filter(|(_, chunk)| chunk.is_entry) {
        // the page and everything it imports, each once
        let mut keys = vec![key];
        let mut next = 0;
        while let Some(chunk) = keys.get(next).and_then(|key| manifest.get(*key)) {
            for import in &chunk.imports {
                if !keys.contains(&import) {
                    keys.push(import);
                }
            }
            next += 1;
        }
        let chunks = || keys.iter().filter_map(|key| manifest.get(*key));

        let mut styles: Vec<&String> = Vec::new();
        // what a page imports comes first, so that its own styles win
        for css in chunks().rev().flat_map(|chunk| &chunk.css) {
            if !styles.contains(&css) {
                styles.push(css);
            }
        }
        let css: String = styles.iter().map(|file| read(file)).collect::<Result<_, _>>()?;
        let mut tags = String::new();
        if css.len() > MAX_INLINE_CSS {
            for file in styles {
                tags += &format!("<link rel=\"stylesheet\" href=\"/{file}\">\n");
            }
        } else if !css.is_empty() {
            // `</style` in a string or comment would end the element
            tags += &format!("<style>{}</style>\n", css.trim().replace("</", "<\\/"));
        }
        tags += &format!("<script type=\"module\" src=\"/{}\"></script>\n", start.file);
        for file in chunks().map(|chunk| &chunk.file).filter(|file| **file != start.file) {
            tags += &format!("<link rel=\"modulepreload\" href=\"/{file}\">\n");
        }
        pages.insert(start.name.clone(), tags);
    }
    if pages.is_empty() {
        return Err(Error("client/.vite/manifest.json has no pages".into()));
    }
    Ok(pages)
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
}

fn run_engine(
    script: &str,
    queue: &Mutex<mpsc::Receiver<Job>>,
    started: &mpsc::Sender<Result<(), Error>>,
) {
    let mut runtime = JsRuntime::new(RuntimeOptions::default());
    let render = runtime
        .execute_script("server.js", script.to_owned())
        .and_then(|_| runtime.execute_script("render.js", "svelteIsrRender"));
    let render = match render {
        Ok(render) => render,
        Err(error) => {
            let _ = started.send(Err(Error(format!("server/server.js: {error}"))));
            return;
        }
    };
    let _ = started.send(Ok(()));
    loop {
        // the lock is only held while waiting for a job, not while rendering
        let Ok(job) = queue.lock().unwrap().recv() else {
            return;
        };
        let _ = job.reply.send(call(&mut runtime, &render, &job.page, &job.props));
    }
}

fn call(
    runtime: &mut JsRuntime,
    render: &v8::Global<v8::Value>,
    page: &str,
    props: &str,
) -> Result<Rendered, String> {
    deno_core::scope!(scope, runtime);
    v8::tc_scope!(let scope, scope);
    let render = v8::Local::new(scope, render).cast::<v8::Function>();
    let receiver = v8::undefined(scope).into();
    let args = [page, props].map(|arg| v8::String::new(scope, arg).map(Into::into));
    let [Some(page), Some(props)] = args else {
        return Err("the props are too large".into());
    };
    let Some(output) = render.call(scope, receiver, &[page, props]) else {
        return Err(match scope.exception() {
            Some(error) => error.to_rust_string_lossy(scope),
            None => "the render was stopped".into(),
        });
    };
    let output = output.to_rust_string_lossy(scope);
    // `[head, body]`
    let (head, body) = serde_json::from_str(&output).map_err(|error| error.to_string())?;
    Ok(Rendered { head, body })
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
        let pages = page_assets(MANIFEST, read).unwrap();
        assert_eq!(
            pages["Home"],
            "<script type=\"module\" src=\"/assets/Home.js\"></script>\n\
             <link rel=\"modulepreload\" href=\"/assets/svelte.js\">\n"
        );
        let shop = &pages["Shop"];
        assert!(shop.starts_with(
            "<style>/* assets/card.css <\\/style> *//* assets/Shop.css <\\/style> */</style>\n"
        ));
        assert!(shop.contains("card.js") && !shop.contains("Home.js"), "{shop}");
        assert!(page_assets("{}", read).is_err());
    }

    #[test]
    fn large_styles_stay_files() {
        let pages = page_assets(MANIFEST, |_| Ok(" ".repeat(15_000))).unwrap();
        assert!(!pages["Shop"].contains("<style>"));
        assert!(pages["Shop"].starts_with("<link rel=\"stylesheet\" href=\"/assets/card.css\">"));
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
