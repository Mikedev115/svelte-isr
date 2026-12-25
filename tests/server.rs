//! The `svelte-isr` program in front of a small backend.

use std::{
    convert::Infallible,
    fs,
    path::Path as FilePath,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    time::Duration,
};

use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::Request,
    http::{HeaderMap, StatusCode, Uri},
    response::{IntoResponse, Response, Sse, sse::Event},
    routing::{any, get, post},
};
use futures_util::{StreamExt, stream};
use http_body_util::BodyExt;
use hyper_util::{
    client::legacy::{Client, connect::HttpConnector},
    rt::TokioExecutor,
};
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

struct Site {
    program: Child,
    address: String,
    _files: tempfile::TempDir,
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

impl Answer {
    fn text(&self) -> &str {
        std::str::from_utf8(&self.body).unwrap()
    }

    fn header(&self, name: &str) -> &str {
        self.headers.get(name).map_or("", |value| value.to_str().unwrap())
    }
}

/// What `svelte-isr build` makes, with a page that shows its props.
fn write_dist(dist: &FilePath, backend: &str) {
    for folder in ["client/.vite", "client/assets", "client/icons", "server"] {
        fs::create_dir_all(dist.join(folder)).unwrap();
    }
    fs::write(
        dist.join("client/.vite/manifest.json"),
        r#"{"virtual:Home": {"name": "Home", "file": "assets/Home.js", "isEntry": true}}"#,
    )
    .unwrap();
    fs::write(dist.join("client/assets/Home.js"), "start()").unwrap();
    fs::write(dist.join("client/icons/cup.svg"), "<svg/>").unwrap();
    fs::write(
        dist.join("server/server.js"),
        "globalThis.svelteIsrRender = (name, props) => {
            if (name !== 'Home') throw new Error('there is no page ' + name);
            return JSON.stringify(['', '<h1>' + props.replaceAll('<', '&lt;') + '</h1>']);
        };",
    )
    .unwrap();
    let settings = json!({
        "backend": backend,
        "cache": ["/", "/kept/{*rest}"],
        "query": ["page"],
        "headers": ["accept-language"],
        "media": dist.join("media"),
    });
    fs::write(dist.join("server/config.json"), settings.to_string()).unwrap();
}

async fn start(backend: Router) -> Site {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, backend).await });
    start_with(&format!("http://{address}")).await
}

async fn start_with(backend: &str) -> Site {
    let files = tempfile::tempdir().unwrap();
    write_dist(files.path(), backend);
    // free when asked, and nothing else here takes ports in between
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let address = free.to_string();
    let program = Command::new(env!("CARGO_BIN_EXE_svelte-isr"))
        .arg(files.path())
        .env("ADDRESS", &address)
        .env("SVELTE_ISR_TOKEN", "secret")
        .env("RUST_LOG", "error")
        .env_remove("BACKEND")
        .env_remove("MEDIA_DIR")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let site = Site { program, address, _files: files };
    for _ in 0..200 {
        if TcpStream::connect(&site.address).await.is_ok() {
            return site;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the program did not start");
}

impl Site {
    async fn send(&self, method: &str, path: &str, headers: &[(&str, &str)], body: Body) -> Answer {
        let client: Client<HttpConnector, Body> =
            Client::builder(TokioExecutor::new()).build_http();
        let mut request =
            Request::builder().method(method).uri(format!("http://{}{path}", self.address));
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = client.request(request.body(body).unwrap()).await.unwrap();
        let (parts, body) = response.into_parts();
        let body = body.collect().await.unwrap().to_bytes();
        Answer { status: parts.status, headers: parts.headers, body }
    }

    async fn get(&self, path: &str) -> Answer {
        self.send("GET", path, &[], Body::empty()).await
    }
}

fn page(props: serde_json::Value) -> Response {
    ([("x-svelte-page", "Home"), ("x-isr-tags", "price")], Json(props)).into_response()
}

/// Shows what arrived.
async fn echo(uri: Uri, headers: HeaderMap) -> Response {
    let headers: serde_json::Map<_, _> = headers
        .iter()
        .map(|(name, value)| (name.to_string(), json!(String::from_utf8_lossy(value.as_bytes()))))
        .collect();
    page(json!({ "uri": uri.to_string(), "headers": headers }))
}

#[tokio::test]
async fn kept_pages_never_see_the_visitor() {
    let site = start(Router::new().fallback(echo)).await;
    let visitor = [
        ("cookie", "session=mali"),
        ("authorization", "Bearer mali"),
        ("x-forwarded-for", "203.0.113.9"),
        ("user-agent", "mali-phone"),
        ("accept-language", "th"),
    ];
    let kept = site.send("GET", "/kept/a/b?utm=mali&page=2", &visitor, Body::empty()).await;
    assert_eq!((kept.status, kept.header("x-isr")), (StatusCode::OK, "MISS"));
    assert!(!kept.text().contains("mali") && !kept.text().contains("203.0"), "{}", kept.text());
    assert!(kept.text().contains("/kept/a/b?page=2") && kept.text().contains("\"th\""));

    let own = site.send("GET", "/account?utm=mali", &visitor, Body::empty()).await;
    assert!(own.text().contains("session=mali") && own.text().contains("Bearer mali"));
    assert!(own.text().contains("203.0.113.9, 127.0.0.1"), "{}", own.text());
    assert!(own.text().contains(&site.address), "the backend knows the public address");
    assert_eq!((own.header("x-isr"), own.header("cache-control")), ("", "private, no-cache"));
}

#[tokio::test]
async fn a_change_reaches_the_next_visitor() {
    let price = Arc::new(AtomicU32::new(60));
    let (read, write) = (price.clone(), price.clone());
    let backend = Router::new()
        .route("/", get(async move || page(json!({ "price": read.load(SeqCst) }))))
        .route(
            "/price",
            post(async move |body: String| {
                write.store(body.parse().unwrap(), SeqCst);
                let headers =
                    [("x-isr-expire", "price, other"), ("location", "/"), ("set-cookie", "a=1")];
                (StatusCode::SEE_OTHER, headers)
            }),
        );
    let site = start(backend).await;
    assert!(site.get("/").await.text().contains("60"));
    assert_eq!(site.get("/").await.header("x-isr"), "HIT");

    let changed = site.send("POST", "/price", &[], Body::from("75")).await;
    assert_eq!((changed.status, changed.header("location")), (StatusCode::SEE_OTHER, "/"));
    assert_eq!((changed.header("set-cookie"), changed.header("x-isr-expire")), ("a=1", ""));
    assert!(site.get("/").await.text().contains("75"));

    // a job that nobody asked for through the site
    price.store(80, SeqCst);
    let tag = "/_isr/expire/price";
    assert_eq!(site.send("POST", tag, &[], Body::empty()).await.status, StatusCode::UNAUTHORIZED);
    let token = [("authorization", "Bearer secret")];
    assert_eq!(site.send("POST", tag, &token, Body::empty()).await.status, StatusCode::NO_CONTENT);
    assert!(site.get("/").await.text().contains("80"));
}

#[tokio::test]
async fn other_answers_are_not_touched() {
    let backend = Router::new()
        .route("/echo", post(async |body: Body| ([("etag", "\"x\"")], body)))
        .route(
            "/live",
            get(async || {
                // never ends, so this only works if each event is sent on at once
                let first = stream::iter([Ok::<_, Infallible>(Event::default().data("one"))]);
                Sse::new(first.chain(stream::pending()))
            }),
        )
        .route("/head", get(async || page(json!({ "a": 1 }))));
    let site = start(backend).await;

    let sent = vec![7; 3_000_000];
    let answer = site.send("POST", "/echo", &[], Body::from(sent.clone())).await;
    assert!(answer.body == sent && answer.header("etag") == "\"x\"");

    let zipped = [("accept-encoding", "gzip")];
    let answer = site.send("POST", "/echo", &zipped, Body::from("a".repeat(5000))).await;
    assert_eq!(answer.header("content-encoding"), "gzip");
    assert!(answer.body.len() < 200);

    let answer = site.send("HEAD", "/head", &[], Body::empty()).await;
    assert_eq!((answer.status, answer.body.len()), (StatusCode::OK, 0));

    let mut live = TcpStream::connect(&site.address).await.unwrap();
    live.write_all(b"GET /live HTTP/1.1\r\nhost: x\r\naccept-encoding: gzip\r\n\r\n")
        .await
        .unwrap();
    let read = async {
        let mut all = String::new();
        while !all.contains("data: one") {
            let mut part = [0; 1024];
            let size = live.read(&mut part).await.unwrap();
            all.push_str(std::str::from_utf8(&part[..size]).unwrap());
        }
    };
    tokio::time::timeout(Duration::from_secs(5), read).await.unwrap();
}

#[tokio::test]
async fn live_connections_pass_through() {
    // answers like a WebSocket server and then repeats what it gets
    let upgrade = async |mut request: Request| {
        assert_eq!(request.headers()["upgrade"], "websocket");
        assert_eq!(request.headers()["cookie"], "session=mali");
        let connection = hyper::upgrade::on(&mut request);
        tokio::spawn(async move {
            let mut io = hyper_util::rt::TokioIo::new(connection.await.unwrap());
            let mut part = [0; 64];
            while let Ok(size @ 1..) = io.read(&mut part).await {
                io.write_all(&part[..size]).await.unwrap();
            }
        });
        let headers = [("connection", "upgrade"), ("upgrade", "websocket")];
        (StatusCode::SWITCHING_PROTOCOLS, headers)
    };
    let site = start(Router::new().route("/chat", any(upgrade))).await;
    let mut chat = TcpStream::connect(&site.address).await.unwrap();
    chat.write_all(
        b"GET /chat HTTP/1.1\r\nhost: x\r\ncookie: session=mali\r\n\
          connection: Upgrade\r\nupgrade: websocket\r\n\r\n",
    )
    .await
    .unwrap();
    let talk = async {
        let mut all = Vec::new();
        while !all.ends_with(b"\r\n\r\n") {
            all.push(chat.read_u8().await.unwrap());
        }
        assert!(all.starts_with(b"HTTP/1.1 101"));
        chat.write_all(b"hello").await.unwrap();
        let mut back = [0; 5];
        chat.read_exact(&mut back).await.unwrap();
        assert_eq!(&back, b"hello");
    };
    tokio::time::timeout(Duration::from_secs(5), talk).await.unwrap();
}

#[tokio::test]
async fn mistakes_of_the_backend_are_not_kept() {
    let named = |name: &'static str, body: &'static str| {
        get(async move || ([("x-svelte-page", name)], body))
    };
    let backend = Router::new()
        .route("/kept/json", named("Home", "<html>"))
        .route("/kept/list", named("Home", "[1]"))
        .route("/kept/name", named("Nope", "{}"))
        .route("/kept/gone", get(async || (StatusCode::NOT_FOUND, page(json!({ "gone": 1 })))));
    let site = start(backend).await;
    for path in ["/kept/json", "/kept/list", "/kept/name"] {
        let answer = site.get(path).await;
        assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR, "{path}");
        assert_eq!(answer.header("cache-control"), "no-store", "{path}");
    }
    let gone = site.get("/kept/gone").await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    assert!(gone.text().contains("<h1>"));

    // a port where nothing listens
    let site = start_with("http://127.0.0.1:9").await;
    assert_eq!(site.get("/kept/a").await.status, StatusCode::BAD_GATEWAY);
    assert_eq!(site.get("/account").await.status, StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn media_and_files() {
    let backend = Router::new().route(
        "/photo/{id}",
        get(async |axum::extract::Path(id): axum::extract::Path<String>| {
            page(json!({ "deep": [{ "photo": format!("media:{id}") }] }))
        }),
    );
    let site = start(backend).await;
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(400, 300, image::Rgb([200, 80, 20]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png = png.into_inner();

    let refused = site.send("POST", "/_isr/media", &[], Body::from(png.clone())).await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
    let token = [("authorization", "Bearer secret")];
    let saved = site.send("POST", "/_isr/media", &token, Body::from(png)).await;
    let saved: serde_json::Value = serde_json::from_slice(&saved.body).unwrap();
    let id = saved["media"].as_str().unwrap().strip_prefix("media:").unwrap();

    let shown = site.get(&format!("/photo/{id}")).await;
    assert!(shown.text().contains(&format!("/media/{id}/320.webp 320w")), "{}", shown.text());
    let file = site.get(&format!("/media/{id}/320.webp")).await;
    assert_eq!((file.status, file.header("content-type")), (StatusCode::OK, "image/webp"));
    assert_eq!(site.get(&format!("/media/{id}/original")).await.status, StatusCode::NOT_FOUND);

    let deleted =
        site.send("DELETE", &format!("/_isr/media/media:{id}"), &token, Body::empty()).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert!(site.get(&format!("/photo/{id}")).await.text().contains("\"photo\":null"));

    let script = site.get("/assets/Home.js").await;
    assert!(script.text() == "start()" && script.header("cache-control").contains("immutable"));
    assert_eq!(site.get("/icons/cup.svg").await.text(), "<svg/>");
    // what only the server needs
    for path in ["/.vite/manifest.json", "/server/config.json", "/assets/../server/config.json"] {
        assert_eq!(site.get(path).await.status, StatusCode::NOT_FOUND, "{path}");
    }
}
