//! Renders Svelte pages inside this process, without Node.
//!
//! ```no_run
//! # async fn example() {
//! use svelte_box::Web;
//!
//! let web = Web::load("dist").unwrap(); // what `vite build` made
//! let page = web.page("Product", &serde_json::json!({ "name": "coffee" })).await;
//! let response = page.tag("products"); // return this from an Axum handler
//! # }
//! ```

use std::{
    fmt, fs,
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread,
};

use axum_core::response::{IntoResponse, Response};
use deno_core::{JsRuntime, RuntimeOptions, v8};
use http::{HeaderValue, StatusCode, header};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::oneshot;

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
    /// Tags for the scripts and styles that Vite built.
    assets: Arc<str>,
    template: Arc<[String; 3]>,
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
        let assets = assets(&read("client/manifest.json")?)?.into();

        let (jobs, queue) = mpsc::channel();
        let queue = Arc::new(Mutex::new(queue));
        for _ in 0..engines.max(1) {
            let (started, start) = mpsc::channel();
            let (script, queue) = (script.clone(), queue.clone());
            // an engine cannot move to another thread
            thread::spawn(move || run_engine(&script, &queue, &started));
            start
                .recv()
                .map_err(|_| Error("the JavaScript engine crashed".into()))??;
        }
        Ok(Self {
            jobs,
            assets,
            template: Arc::new(split(TEMPLATE)?),
        })
    }

    /// Replaces the HTML around each page. It must contain `<!--head-->` and,
    /// after it, `<!--body-->`.
    pub fn template(mut self, html: &str) -> Result<Self, Error> {
        self.template = Arc::new(split(html)?);
        Ok(self)
    }

    /// Renders the component registered as `name` in the app's `pages`.
    ///
    /// If that fails, the error is logged and the page is a plain 500.
    pub async fn page(&self, name: &str, props: &impl Serialize) -> Page {
        match self.render(name, props).await {
            Ok(html) => Page {
                status: StatusCode::OK,
                html,
                tags: Vec::new(),
                revalidate: None,
            },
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
        #[derive(Serialize)]
        struct Data<'a, P> {
            page: &'a str,
            props: &'a P,
        }
        let json = |error: serde_json::Error| Error(error.to_string());
        let (reply, result) = oneshot::channel();
        let job = Job {
            page: name.to_owned(),
            props: serde_json::to_string(props).map_err(json)?,
            reply,
        };
        let stopped = || Error("the JavaScript engines stopped".into());
        self.jobs.send(job).map_err(|_| stopped())?;
        let Rendered { head, body } = result.await.map_err(|_| stopped())?.map_err(Error)?;

        // `<` in data such as `</script>` would end the script and start another
        let data = serde_json::to_string(&Data { page: name, props }).map_err(json)?;
        let data = data.replace('<', "\\u003c");
        let [start, middle, end] = &*self.template;
        let assets = &self.assets;
        Ok(format!(
            "{start}{head}\n{assets}{middle}<div id=\"app\">{body}</div>\n\
             <script type=\"application/json\" id=\"props\">{data}</script>{end}"
        ))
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
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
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

fn assets(manifest: &str) -> Result<String, Error> {
    let manifest: Value = serde_json::from_str(manifest)
        .map_err(|error| Error(format!("client/manifest.json: {error}")))?;
    let entries = manifest
        .as_object()
        .into_iter()
        .flat_map(|files| files.values());
    let mut tags = String::new();
    for entry in entries.filter(|file| file["isEntry"] == true) {
        for css in entry["css"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            tags += &format!("<link rel=\"stylesheet\" href=\"/{css}\">\n");
        }
        if let Some(script) = entry["file"].as_str() {
            tags += &format!("<script type=\"module\" src=\"/{script}\"></script>\n");
        }
    }
    if tags.is_empty() {
        return Err(Error("client/manifest.json has no entry".into()));
    }
    Ok(tags)
}

fn run_engine(
    script: &str,
    queue: &Mutex<mpsc::Receiver<Job>>,
    started: &mpsc::Sender<Result<(), Error>>,
) {
    let mut runtime = JsRuntime::new(RuntimeOptions::default());
    let render = runtime
        .execute_script("server.js", script.to_owned())
        .and_then(|_| runtime.execute_script("render.js", "svelteBoxRender"));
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
        let _ = job
            .reply
            .send(call(&mut runtime, &render, &job.page, &job.props));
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

    #[test]
    fn finds_scripts_and_styles() {
        let manifest = r#"{
            "web/client.js": {"file": "assets/a.js", "isEntry": true, "css": ["assets/a.css"]},
            "web/other.js": {"file": "assets/b.js"}
        }"#;
        assert_eq!(
            assets(manifest).unwrap(),
            "<link rel=\"stylesheet\" href=\"/assets/a.css\">\n\
             <script type=\"module\" src=\"/assets/a.js\"></script>\n"
        );
        assert!(assets("{}").is_err());
    }

    #[test]
    fn a_failed_page_stays_failed() {
        let page = Page {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            html: String::new(),
            tags: vec!["สินค้า".into()],
            revalidate: None,
        };
        let response = page
            .status(StatusCode::NOT_FOUND)
            .revalidate(5)
            .into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            response.headers()["x-isr-tags"].as_bytes(),
            "สินค้า".as_bytes()
        );
    }
}
