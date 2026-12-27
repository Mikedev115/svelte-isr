//! `svelte-isr [dist]`: serves Svelte pages for a backend in any language.
//!
//! Every request goes to the backend. If the answer has an `x-svelte-page`
//! header, its JSON becomes the props of that page. Anything else, such as an
//! API, a redirect or a download, is sent on as it is.

use std::{
    collections::{HashMap, HashSet},
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    net::SocketAddr,
    path::{Path as FilePath, PathBuf},
    time::Duration,
};

use axum::{
    Json, Router,
    body::Body,
    extract::{ConnectInfo, Path, Request, State},
    handler::Handler,
    http::{
        HeaderMap, HeaderName, HeaderValue, StatusCode, Uri,
        header::{
            self, AUTHORIZATION, CACHE_CONTROL, CONNECTION, CONTENT_LANGUAGE, HOST, RETRY_AFTER,
            UPGRADE,
        },
    },
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, get_service, post},
    serve::ListenerExt,
};
use http_body_util::{BodyExt, Limited};
use hyper_util::{
    client::legacy::{Client, connect::HttpConnector},
    rt::{TokioExecutor, TokioIo, TokioTimer},
};
use serde::Deserialize;
use serde_json::{Value, json};
use svelte_isr::{Isr, IsrLayer, Media, Web, isr, media, web};
use tokio::net::TcpListener;
use tower_http::{compression::CompressionLayer, services::ServeDir};
use tower_layer::Layer;

type Error = Box<dyn std::error::Error + Send + Sync>;

const PAGE: &str = "x-svelte-page";
const EXPIRE: &str = "x-isr-expire";
const REFRESH: &str = "x-isr-refresh";
const TAGS: &str = "x-isr-tags";
const REVALIDATE: &str = "x-isr-revalidate";
const MAX_PROPS: usize = 8 * 1024 * 1024;

/// What `svelteIsr({ ... })` in vite.config.js says.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Settings {
    backend: String,
    cache: Vec<String>,
    query: Vec<String>,
    headers: Vec<String>,
    media: Option<PathBuf>,
    media_off: Vec<String>,
    cache_dir: Option<PathBuf>,
}

#[derive(Clone)]
struct App {
    backend: String,
    client: Client<HttpConnector, Body>,
    web: Web,
    isr: Isr,
    media: Option<Media>,
}

/// What the backend calls with its token.
#[derive(Clone)]
struct Control {
    token: Option<String>,
    isr: Isr,
    media: Option<Media>,
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env();
    tracing_subscriber::fmt()
        .with_env_filter(filter.unwrap_or_else(|_| "info".into()))
        .with_target(false)
        .init();
    if let Err(error) = run().await {
        eprintln!("svelte-isr: {error}");
        std::process::exit(1);
    }
    Ok(())
}

async fn run() -> Result<(), Error> {
    let dist = PathBuf::from(env::args_os().nth(1).unwrap_or_else(|| "dist".into()));
    let var = |name: &str| env::var(name).ok().filter(|value| !value.is_empty());
    let token = var("SVELTE_ISR_TOKEN");
    // first, so that a second one stops here, and not in the files of the other
    let address = var("ADDRESS").unwrap_or_else(|| "127.0.0.1:3000".into());
    let listener =
        TcpListener::bind(&address).await.map_err(|error| format!("{address}: {error}"))?;

    // `svelte-isr dev` renders in Vite and needs only the media part from here
    let media_only = var("SVELTE_ISR_MEDIA_ONLY").is_some();
    let settings = if media_only { Settings::default() } else { read_settings(&dist)? };
    let backend = var("BACKEND").unwrap_or_else(|| settings.backend.clone());
    let isr = match var("CACHE_DIR").map(PathBuf::from).or(settings.cache_dir.clone()) {
        Some(dir) if !media_only => {
            let version = version(&dist, &backend);
            Isr::with_dir(isr::Config::default(), &dir, &version)
                .map_err(|error| format!("cacheDir {}: {error}", dir.display()))?
        }
        _ => Isr::default(),
    };
    let media = match var("MEDIA_DIR").map(PathBuf::from).or(settings.media.clone()) {
        Some(dir) => {
            let pages = isr.clone();
            let mut config =
                media::Config::new(dir).on_change(move |tag| pages.revalidate_tag(tag));
            let off = match var("MEDIA_OFF") {
                Some(names) => names.split(',').map(|name| name.trim().to_owned()).collect(),
                None => settings.media_off.clone(),
            };
            for name in off {
                match name.as_str() {
                    "video" => config.video = false,
                    "avif" => config.avif = false,
                    "av1" => config.av1 = false,
                    _ => Err(format!("MEDIA_OFF {name}: write video, avif or av1"))?,
                }
            }
            if let Some(jobs) = var("MEDIA_JOBS") {
                let wrong = |_| format!("MEDIA_JOBS {jobs}: write a number, such as 2");
                config.image_jobs = jobs.parse().map_err(wrong)?;
            }
            if let Some(time) = var("MEDIA_WAIT") {
                config.max_wait = seconds("MEDIA_WAIT", &time, 30)?;
            }
            Some(Media::with_config(config).await?)
        }
        None => None,
    };

    let mut router = Router::new();
    if !media_only {
        let mut config = web::Config::default();
        if let Some(engines) = var("ENGINES") {
            let wrong = |_| format!("ENGINES {engines}: write a number, such as 2");
            config.engines = engines.parse().map_err(wrong)?;
        }
        if let Some(time) = var("RENDER_TIMEOUT") {
            config.render_timeout = seconds("RENDER_TIMEOUT", &time, 10)?;
        }
        let web = Web::with_config(&dist, config)?;
        router = pages(&dist, &settings, &backend, web, isr.clone(), media.clone())?;
        say(format_args!("backend  {backend}"));
    }
    if let Some(media) = &media {
        router = router.nest_service("/media", media.service());
    }
    let router = router.nest("/_isr", control(Control { token, isr, media }));

    say(format_args!("open     http://{}", listener.local_addr()?));
    // send small files at once instead of waiting up to 40 ms for more data
    let listener = listener.tap_io(|connection| {
        let _ = connection.set_nodelay(true);
    });
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, service).with_graceful_shutdown(shutdown()).await?;
    Ok(())
}

fn seconds(name: &str, value: &str, example: u32) -> Result<Duration, String> {
    let time = value.parse().ok().and_then(|time| Duration::try_from_secs_f64(time).ok());
    time.ok_or_else(|| format!("{name} {value}: write seconds, such as {example}"))
}

/// Unlike `println!`, does not stop the server when nobody reads its output.
fn say(line: std::fmt::Arguments) {
    let _ = writeln!(std::io::stdout(), "{line}");
}

fn read_settings(dist: &FilePath) -> Result<Settings, Error> {
    let file = dist.join("server/config.json");
    let json = fs::read_to_string(&file)
        .map_err(|error| format!("{}: {error}, run `npx svelte-isr build`", file.display()))?;
    Ok(serde_json::from_str(&json)?)
}

/// Changes with everything that the program makes pages from, but for the data.
fn version(dist: &FilePath, backend: &str) -> String {
    let mut hash = DefaultHasher::new();
    (env!("CARGO_PKG_VERSION"), backend).hash(&mut hash);
    for file in ["server/server.js", "server/template.html", "client/.vite/manifest.json"] {
        fs::read(dist.join(file)).ok().hash(&mut hash);
    }
    format!("{:016x}", hash.finish())
}

fn pages(
    dist: &FilePath,
    settings: &Settings,
    backend: &str,
    web: Web,
    isr: Isr,
    media: Option<Media>,
) -> Result<Router, Error> {
    let backend = backend.trim_end_matches('/').to_owned();
    let uri: Uri = backend.parse().map_err(|error| format!("backend {backend}: {error}"))?;
    if uri.scheme_str() != Some("http") || uri.host().is_none() {
        return Err(format!("backend {backend}: write it like http://127.0.0.1:8080").into());
    }

    let mut connector = HttpConnector::new();
    connector.set_nodelay(true);
    connector.set_connect_timeout(Some(Duration::from_secs(5)));
    let client = Client::builder(TokioExecutor::new())
        // shorter than any common server keeps a connection, or a request could
        // go out on one that the backend is just closing
        .pool_idle_timeout(Duration::from_secs(1))
        .pool_timer(TokioTimer::new())
        .build(connector);

    let app = App { backend, client, web: web.clone(), isr: isr.clone(), media };

    let names = settings.headers.iter().map(|name| name.parse());
    let layer = IsrLayer::new(isr)
        .query(settings.query.iter().cloned())
        .headers(names.collect::<Result<Vec<HeaderName>, _>>()?);
    let direct = direct.layer(CompressionLayer::new()).with_state(app.clone());
    let mut router = Router::new().nest_service("/assets", web.assets());
    for path in &settings.cache {
        let cached = layer.layer(cached.with_state(app.clone()));
        router = router.route(path, get_service(cached).fallback_service(direct.clone()));
    }
    let router = router.fallback_service(direct);

    let root = dist.join("client");
    let files = PublicFiles { names: public_files(&root), files: ServeDir::new(root) };
    Ok(router.layer(middleware::from_fn_with_state(files, public)))
}

#[derive(Clone)]
struct PublicFiles {
    names: HashSet<String>,
    files: ServeDir,
}

/// What was in `public/`, such as `/favicon.ico`. Looked up once, so that a
/// request for a page does not have to ask the disk.
fn public_files(root: &FilePath) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut folders = vec![root.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let Ok(name) = path.strip_prefix(root) else { continue };
            let name = name.to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                // these two are Vite's own
                if name != "assets" && name != ".vite" {
                    folders.push(path);
                }
            } else {
                names.insert(format!("/{name}"));
            }
        }
    }
    names
}

async fn public(State(public): State<PublicFiles>, request: Request, next: Next) -> Response {
    if !public.names.contains(request.uri().path()) {
        return next.run(request).await;
    }
    match public.files.clone().try_call(request).await {
        Ok(response) => {
            let mut response = response.map(Body::new);
            // without this, browsers guess how long an old one is good enough
            let cache = HeaderValue::from_static("public, max-age=0, must-revalidate");
            response.headers_mut().insert(CACHE_CONTROL, cache);
            response
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// A page that everyone sees the same. `IsrLayer` already removed cookies, the
/// address of the visitor must not reach the backend either.
async fn cached(State(app): State<App>, mut request: Request) -> Response {
    clean(request.headers_mut());
    match app.send(request).await {
        Ok(mut response) => {
            // a page that is only looked at must not change others
            response.headers_mut().remove(EXPIRE);
            response.headers_mut().remove(REFRESH);
            app.finish(response, true).await
        }
        Err(response) => response,
    }
}

/// Everything else: belongs to one visitor and is never kept.
async fn direct(
    State(app): State<App>,
    ConnectInfo(visitor): ConnectInfo<SocketAddr>,
    mut request: Request,
) -> Response {
    let headers = request.headers();
    let upgrade = headers.get(UPGRADE).filter(|_| headers.contains_key(CONNECTION)).cloned();
    let host = headers.get(HOST).cloned();
    let browser = upgrade.is_some().then(|| hyper::upgrade::on(&mut request));

    let headers = request.headers_mut();
    clean(headers);
    if let Some(protocol) = upgrade {
        headers.insert(CONNECTION, HeaderValue::from_static("upgrade"));
        headers.insert(UPGRADE, protocol);
    }
    let visitor = visitor.ip().to_string();
    let visitors = match headers.get("x-forwarded-for").and_then(|value| value.to_str().ok()) {
        Some(before) => format!("{before}, {visitor}"),
        None => visitor,
    };
    if let Ok(visitors) = HeaderValue::from_str(&visitors) {
        headers.insert("x-forwarded-for", visitors);
    }
    headers.entry("x-forwarded-proto").or_insert(HeaderValue::from_static("http"));
    if let Some(host) = host {
        headers.entry("x-forwarded-host").or_insert(host);
    }

    let mut response = match app.send(request).await {
        Ok(response) => response,
        Err(response) => return response,
    };
    if let (Some(browser), StatusCode::SWITCHING_PROTOCOLS) = (browser, response.status()) {
        let backend = hyper::upgrade::on(&mut response);
        tokio::spawn(async move {
            if let (Ok(browser), Ok(backend)) = tokio::join!(browser, backend) {
                let (mut browser, mut backend) = (TokioIo::new(browser), TokioIo::new(backend));
                let _ = tokio::io::copy_bidirectional(&mut browser, &mut backend).await;
            }
        });
        return response.map(Body::new);
    }
    app.obey(response.headers());
    let response = app.finish(response, false).await;
    without_instructions(response)
}

/// Removes headers that are about one connection, and those that only we may set.
fn clean(headers: &mut HeaderMap) {
    let listed: Vec<HeaderName> = headers
        .get_all(CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .filter_map(|name| name.trim().parse().ok())
        .collect();
    for name in listed {
        headers.remove(name);
    }
    for name in [
        "connection",
        "keep-alive",
        "proxy-connection",
        "te",
        "trailer",
        "transfer-encoding",
        "upgrade",
        // we read the answer, and compress it ourselves
        "accept-encoding",
    ] {
        headers.remove(name);
    }
}

fn without_instructions(mut response: Response) -> Response {
    for name in [EXPIRE, REFRESH, TAGS, REVALIDATE] {
        response.headers_mut().remove(name);
    }
    response
}

fn list<'a>(headers: &'a HeaderMap, name: &str) -> impl Iterator<Item = &'a str> {
    // from bytes, because tags may be in any language
    let values = headers.get_all(name).into_iter();
    values
        .filter_map(|value| std::str::from_utf8(value.as_bytes()).ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
}

impl App {
    async fn send(
        &self,
        mut request: Request,
    ) -> Result<Response<hyper::body::Incoming>, Response> {
        let path = request.uri().path_and_query().map_or("/", |path| path.as_str());
        *request.uri_mut() = format!("{}{path}", self.backend)
            .parse()
            .map_err(|_| StatusCode::BAD_REQUEST.into_response())?;
        *request.version_mut() = axum::http::Version::HTTP_11;
        let method = request.method().clone();
        let path = request.uri().path().to_owned();
        self.client.request(request).await.map_err(|error| {
            let why = std::error::Error::source(&error).map(ToString::to_string);
            let why = why.unwrap_or_else(|| error.to_string());
            tracing::error!(backend = self.backend, "{method} {path}: no answer: {why}");
            StatusCode::BAD_GATEWAY.into_response()
        })
    }

    /// Whatever changed data can say so in its answer. The next visitor, who may
    /// be the one who made the change, then does not see the old page.
    fn obey(&self, headers: &HeaderMap) {
        list(headers, EXPIRE).for_each(|tag| self.isr.expire_tag(tag));
        list(headers, REFRESH).for_each(|tag| self.isr.revalidate_tag(tag));
    }

    /// Turns the backend's answer into the page it asks for, if it does.
    async fn finish(&self, response: Response<hyper::body::Incoming>, shared: bool) -> Response {
        let (mut parts, body) = response.into_parts();
        for name in ["connection", "keep-alive", "transfer-encoding", "upgrade"] {
            parts.headers.remove(name);
        }
        let Some(name) = parts.headers.remove(PAGE) else {
            return Response::from_parts(parts, Body::new(body));
        };
        // about the JSON, not about the page
        for name in [
            header::CONTENT_TYPE,
            header::CONTENT_LENGTH,
            header::CONTENT_ENCODING,
            header::ETAG,
            header::LAST_MODIFIED,
        ] {
            parts.headers.remove(name);
        }
        let name = String::from_utf8_lossy(name.as_bytes()).into_owned();
        let failed = |why: String| {
            tracing::error!(page = name, "the backend's answer is not a page: {why}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        };
        let body = match Limited::new(body, MAX_PROPS).collect().await {
            Ok(body) => body.to_bytes(),
            Err(error) => return failed(error.to_string()),
        };
        let mut props = match serde_json::from_slice(&body) {
            Ok(props @ Value::Object(_)) => props,
            Ok(_) => {
                return failed("the JSON must be an object, such as {\"products\": []}".into());
            }
            // the answer to HEAD has no body
            Err(_) if body.is_empty() => json!({}),
            Err(error) => return failed(error.to_string()),
        };

        let mut assets = HashMap::new();
        self.find_media(&mut props, &mut assets).await;
        let mut page = self.web.page(&name, &props).await.status(parts.status);
        if let Some(lang) = parts.headers.get(CONTENT_LANGUAGE).and_then(|lang| lang.to_str().ok())
        {
            page = page.lang(lang);
        }
        for tag in assets.into_values().flatten() {
            page = page.tag(tag);
        }
        let mut response = page.into_response();
        let headers = response.headers_mut();
        for (name, value) in &parts.headers {
            headers.append(name, value.clone());
        }
        if !shared {
            headers.entry(CACHE_CONTROL).or_insert(HeaderValue::from_static("private, no-cache"));
        }
        response
    }

    /// Replaces each `"media:<id>"` with what `<Image>` and `<Video>` need.
    async fn find_media(&self, props: &mut Value, tags: &mut HashMap<String, Option<String>>) {
        let Some(media) = &self.media else { return };
        let mut rest = vec![props];
        while let Some(value) = rest.pop() {
            match value {
                Value::Array(values) => rest.extend(values),
                Value::Object(values) => rest.extend(values.values_mut()),
                Value::String(text) => {
                    let Some(id) = text.strip_prefix("media:").filter(|id| id.len() == 32) else {
                        continue;
                    };
                    let id = id.to_owned();
                    match media.get(&id).await {
                        Ok(asset) => {
                            tags.insert(id, Some(asset.tag()));
                            *value = json!(asset);
                        }
                        Err(error) => {
                            tracing::warn!("media:{id}: {error}");
                            *value = Value::Null;
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

fn control(control: Control) -> Router {
    Router::new()
        .route("/expire/{tag}", post(expire))
        .route("/refresh/{tag}", post(refresh))
        .route("/media", post(upload))
        .route("/media/{id}", get(describe).delete(delete))
        .layer(middleware::from_fn_with_state(control.clone(), authorize))
        .fallback(async || StatusCode::NOT_FOUND)
        .with_state(control)
}

async fn authorize(State(control): State<Control>, request: Request, next: Next) -> Response {
    let Some(token) = &control.token else {
        let why = "set SVELTE_ISR_TOKEN, here and in the backend\n";
        return (StatusCode::FORBIDDEN, why).into_response();
    };
    let given = request.headers().get(AUTHORIZATION).map_or(&b""[..], HeaderValue::as_bytes);
    let expected = format!("Bearer {token}");
    // takes equally long however much of it is right
    let same = given.len() == expected.len()
        && given.iter().zip(expected.as_bytes()).fold(0, |all, (a, b)| all | (a ^ b)) == 0;
    if !same {
        return (StatusCode::UNAUTHORIZED, "wrong SVELTE_ISR_TOKEN\n").into_response();
    }
    next.run(request).await
}

async fn expire(State(control): State<Control>, Path(tag): Path<String>) -> StatusCode {
    control.isr.expire_tag(&tag);
    StatusCode::NO_CONTENT
}

async fn refresh(State(control): State<Control>, Path(tag): Path<String>) -> StatusCode {
    control.isr.revalidate_tag(&tag);
    StatusCode::NO_CONTENT
}

/// The body is the file itself.
async fn upload(State(control): State<Control>, body: Body) -> Result<Json<Value>, Response> {
    let media = control.media()?;
    let asset = media.save(body.into_data_stream()).await.map_err(refused)?;
    Ok(Json(json!({ "media": format!("media:{}", asset.id()), "asset": asset })))
}

async fn describe(
    State(control): State<Control>,
    Path(id): Path<String>,
) -> Result<Json<Value>, Response> {
    Ok(Json(json!(control.media()?.get(id.trim_start_matches("media:")).await.map_err(refused)?)))
}

async fn delete(
    State(control): State<Control>,
    Path(id): Path<String>,
) -> Result<StatusCode, Response> {
    let id = id.trim_start_matches("media:");
    control.media()?.delete(id).await.map_err(refused)?;
    control.isr.expire_tag(&format!("media-{id}"));
    Ok(StatusCode::NO_CONTENT)
}

impl Control {
    fn media(&self) -> Result<&Media, Response> {
        let why = "add `media: 'media'` to svelteIsr() in vite.config.js\n";
        self.media.as_ref().ok_or_else(|| (StatusCode::NOT_FOUND, why).into_response())
    }
}

fn refused(error: media::Error) -> Response {
    if error.status().is_server_error() && !matches!(error, media::Error::Busy) {
        tracing::error!("media: {error}");
    }
    let mut response = (error.status(), format!("{error}\n")).into_response();
    if matches!(error, media::Error::Busy) {
        response.headers_mut().insert(RETRY_AFTER, HeaderValue::from_static("30"));
    }
    response
}

/// Lets requests finish, but not forever: a live connection may never end.
async fn shutdown() {
    #[cfg(unix)]
    let stop = async {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut signal) => _ = signal.recv().await,
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let stop = std::future::pending::<()>();
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = stop => {}
    }
    tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(10)).await;
        std::process::exit(0);
    });
}
