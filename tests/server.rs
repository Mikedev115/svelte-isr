//! The `svelte-isr` program in front of a small backend.

use std::{
    convert::Infallible,
    fs,
    io::{BufRead, BufReader},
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
    // was in `public/assets`, so its name says nothing about what is in it
    fs::write(dist.join("client/assets/logo.svg"), "<svg/>").unwrap();
    fs::write(
        dist.join("server/server.js"),
        "globalThis.svelteIsrRender = (name, props) => {
            if (name !== 'Home') throw new Error('there is no page ' + name);
            const { run } = JSON.parse(props);
            if (run) {
                const result = (0, eval)(run);
                return JSON.stringify(['', '<h1>' + JSON.stringify(result) + '</h1>']);
            }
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
    run(files, &[])
}

fn run(files: tempfile::TempDir, settings: &[(&str, &str)]) -> Site {
    let mut program = Command::new(env!("CARGO_BIN_EXE_svelte-isr"))
        .arg(files.path())
        // the system picks a free port, and the program says which
        .env("ADDRESS", "127.0.0.1:0")
        .env("SVELTE_ISR_TOKEN", "secret")
        .env("RUST_LOG", "error")
        .env_remove("BACKEND")
        .env_remove("MEDIA_DIR")
        .env_remove("CACHE_DIR")
        .envs(settings.iter().copied())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(program.stdout.take().unwrap()).lines();
    let address = lines.find_map(|line| {
        Some(line.unwrap().strip_prefix("open")?.trim().strip_prefix("http://")?.to_owned())
    });
    Site { program, address: address.expect("the program did not start"), _files: files }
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
    for path in ["/icons/cup.svg", "/assets/logo.svg"] {
        let file = site.get(path).await;
        assert_eq!(file.text(), "<svg/>");
        assert_eq!(file.header("cache-control"), "public, max-age=0, must-revalidate", "{path}");
        let seen = [("if-modified-since", file.header("last-modified"))];
        let again = site.send("GET", path, &seen, Body::empty()).await;
        assert_eq!(again.status, StatusCode::NOT_MODIFIED);
    }
    // what only the server needs
    for path in ["/.vite/manifest.json", "/server/config.json", "/assets/../server/config.json"] {
        assert_eq!(site.get(path).await.status, StatusCode::NOT_FOUND, "{path}");
    }
}

/// The backend can tell its user to wait, instead of running out of memory here.
#[tokio::test]
async fn too_many_uploads_are_told_when_to_come_back() {
    let files = tempfile::tempdir().unwrap();
    write_dist(files.path(), "http://127.0.0.1:1");
    let site = run(files, &[("MEDIA_JOBS", "1"), ("MEDIA_WAIT", "0")]);
    let photo = |shade: u8| {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_fn(3000, 2000, |x, y| image::Rgb([shade, x as u8, (x * y) as u8]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        Body::from(png.into_inner())
    };
    let token = [("authorization", "Bearer secret")];
    let send = |shade| site.send("POST", "/_isr/media", &token, photo(shade));
    let answers = futures_util::future::join_all((0..4).map(send)).await;
    let busy: Vec<_> =
        answers.iter().filter(|a| a.status == StatusCode::SERVICE_UNAVAILABLE).collect();
    assert!((1..4).contains(&busy.len()), "{}", busy.len());
    assert!(busy.iter().all(|answer| answer.header("retry-after") == "30"));
    // making AVIF from the first one takes a turn as well, and then there is room
    for _ in 0..100 {
        if send(9).await.status == StatusCode::OK {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("still busy");
}

/// By the config, and by the environment, which goes first.
#[tokio::test]
async fn parts_of_media_can_be_turned_off() {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(400, 300, |x, y| image::Rgb([x as u8, y as u8, (x * y) as u8]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png = png.into_inner();
    let token = [("authorization", "Bearer secret")];
    for (env, avif) in [(None, true), (Some("video, avif"), false)] {
        let files = tempfile::tempdir().unwrap();
        write_dist(files.path(), "http://127.0.0.1:1");
        let config = files.path().join("server/config.json");
        let mut settings: serde_json::Value =
            serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
        settings["mediaOff"] = json!(["video"]);
        fs::write(&config, settings.to_string()).unwrap();
        let env: Vec<_> = env.map(|names| ("MEDIA_OFF", names)).into_iter().collect();
        let site = run(files, &env);

        // 415 also where ffmpeg is not installed, because nothing asks for it
        let other = site.send("POST", "/_isr/media", &token, Body::from("no picture")).await;
        assert_eq!(other.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        let saved = site.send("POST", "/_isr/media", &token, Body::from(png.clone())).await;
        let saved: serde_json::Value = serde_json::from_slice(&saved.body).unwrap();
        assert_eq!(saved["asset"]["avif"].is_string(), avif, "{saved}");
    }
}

/// A backend whose pages run the script in the address.
async fn scripts(settings: &[(&str, &str)]) -> Site {
    let backend = Router::new().fallback(async |uri: Uri| {
        let script = percent_decode(uri.query().unwrap_or_default());
        page(json!({ "run": script }))
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, backend).await });
    let files = tempfile::tempdir().unwrap();
    write_dist(files.path(), &format!("http://{address}"));
    run(files, settings)
}

fn percent_decode(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let hex = [rest.next().unwrap(), rest.next().unwrap()];
            bytes.push(u8::from_str_radix(std::str::from_utf8(&hex).unwrap(), 16).unwrap());
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes).unwrap()
}

impl Site {
    /// The result of a script inside a render, or nothing if that failed.
    async fn eval(&self, script: &str) -> Option<serde_json::Value> {
        let query: String = script.bytes().map(|byte| format!("%{byte:02X}")).collect();
        let answer = self.get(&format!("/run?{query}")).await;
        let text = answer.text();
        let start = text.find("<h1>")? + 4;
        Some(serde_json::from_str(&text[start..text.find("</h1>")?]).unwrap())
    }
}

#[tokio::test]
async fn a_page_that_never_ends_does_not_stop_the_others() {
    let site = scripts(&[("ENGINES", "2"), ("RENDER_TIMEOUT", "0.5")]).await;
    // more than there are engines
    let endless = (0..6).map(|_| site.eval("for (;;) {}"));
    let started = std::time::Instant::now();
    let (results, one) =
        tokio::join!(futures_util::future::join_all(endless), async { site.eval("1").await });
    assert!(results.iter().all(Option::is_none));
    assert_eq!(one, Some(json!(1)), "waits for its turn, and gets it");
    assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());

    // neither may take the program with it
    for script in ["(function f() { f() })()", "/(a+)+b/.test('a'.repeat(40))", "throw 1"] {
        assert_eq!(site.eval(script).await, None, "{script}");
        assert_eq!(site.eval("2").await, Some(json!(2)), "after {script}");
    }
}

#[tokio::test]
async fn a_page_that_eats_memory_is_stopped() {
    let site = scripts(&[("ENGINES", "1")]).await;
    let script = "const all = []; for (;;) all.push(new Array(1000).fill(all.length))";
    assert_eq!(site.eval(script).await, None);
    assert_eq!(site.eval("1").await, Some(json!(1)));
}

#[tokio::test]
async fn scripts_find_what_browsers_have() {
    let site = scripts(&[]).await;
    for (script, expected) in [
        (
            "new URL('../b?x=1#y', 'https://a.example:8443/c/d').href",
            json!("https://a.example:8443/b?x=1#y"),
        ),
        (
            "const u = new URL('https://a.example/?q=1'); u.searchParams.set('q', 'ชา & นม'); u.pathname = '/ก'; String(u)",
            json!("https://a.example/%E0%B8%81?q=%E0%B8%8A%E0%B8%B2+%26+%E0%B8%99%E0%B8%A1"),
        ),
        (
            "const v = new URL('https://a.example/?a=1'); const p = v.searchParams; v.search = '?b=2'; [...p]",
            json!([["b", "2"]]),
        ),
        ("[URL.canParse('nope'), URL.canParse('/x', 'http://a')]", json!([false, true])),
        ("try { new URL('nope') } catch (error) { error instanceof TypeError }", json!(true)),
        (
            "JSON.stringify({ u: new URL('http://EXAMPLE.com:80') })",
            json!("{\"u\":\"http://example.com/\"}"),
        ),
        (
            "const s = new URLSearchParams({ a: 1, b: 'x y' }); s.append('a', 2); s.delete('b'); [s.getAll('a'), s.size, s.get('b'), s + '']",
            json!([["1", "2"], 2, null, "a=1&a=2"]),
        ),
        ("new URLSearchParams('?a=%E0%B8%81&b=%zz+%FF').get('b')", json!("%zz \u{fffd}")),
        (
            "clearTimeout(setTimeout(() => {}, 10)); clearInterval(setInterval(() => {}, 1)); typeof setTimeout(() => {})",
            json!("number"),
        ),
        (
            "const d = structuredClone({ a: [new Date(0), new Map([[1, new Set([2])]])] }); [d.a[0].getTime(), [...d.a[1].get(1)]]",
            json!([0, [2]]),
        ),
        (
            "const loop = {}; loop.self = loop; const c = structuredClone(loop); c !== loop && c.self === c",
            json!(true),
        ),
        (
            "[...new TextEncoder().encode('ก😀\\ud800')]",
            json!([224, 184, 129, 240, 159, 152, 128, 239, 191, 189]),
        ),
        (
            "new TextDecoder().decode(new Uint8Array([0xef, 0xbb, 0xbf, 224, 184, 129, 0xff, 0xe0, 0x80, 65]))",
            json!("ก\u{fffd}\u{fffd}\u{fffd}A"),
        ),
        (
            "[btoa('a\\xff'), atob('Yf8=') === 'a\\xff', atob(btoa('abcd'))]",
            json!(["Yf8=", true, "abcd"]),
        ),
    ] {
        assert_eq!(site.eval(script).await, Some(expected), "{script}");
    }
}

/// In a long page a button works while the rest is still on its way, so the
/// scripts of islands come before the page. Those of other pages need all of it.
#[tokio::test]
async fn islands_get_their_scripts_first() {
    let files = tempfile::tempdir().unwrap();
    let dist = files.path();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    write_dist(dist, &format!("http://{}", listener.local_addr().unwrap()));
    let backend = Router::new().fallback(async |uri: Uri| {
        let name = uri.path().trim_start_matches('/').to_owned();
        ([("x-svelte-page", name)], Json(json!({ "text": "</script>" })))
    });
    tokio::spawn(async move { axum::serve(listener, backend).await });
    fs::write(
        dist.join("client/.vite/manifest.json"),
        r#"{
            "home": {"name": "Home", "file": "assets/Home.js", "isEntry": true},
            "waker": {"name": "islands", "file": "assets/islands.js", "isEntry": true},
            "cart": {"name": "island-Cart-1", "file": "assets/Cart.js", "isEntry": true},
            "map": {"name": "island-Map-2", "file": "assets/Map.js", "isEntry": true}
        }"#,
    )
    .unwrap();
    fs::write(
        dist.join("client/.vite/styles.json"),
        r#"{
            "doc": {"name": "Doc", "file": "assets/Doc.js", "isEntry": true},
            "still": {"name": "Still", "file": "assets/Still.js", "isEntry": true}
        }"#,
    )
    .unwrap();
    fs::write(
        dist.join("server/server.js"),
        "globalThis.svelteIsrRender = (name) => JSON.stringify([
            '<title>' + name + '</title>',
            '<p>all</p>',
            name === 'Doc' ? [['Cart-1', 'load'], ['Map-2', 'visible']] : [],
        ]);",
    )
    .unwrap();
    let site = run(files, &[]);
    let place = |html: &str, part: &str| {
        html.find(part).unwrap_or_else(|| panic!("there is no {part} in {html}"))
    };

    let doc = site.get("/Doc").await;
    let order = [
        "<title>Doc</title>",
        // before the script that reads it
        r#"<script type="application/json" id="islands">{"Map-2":"/assets/Map.js"}</script>"#,
        r#"<script type="module" async src="/assets/Cart.js"></script>"#,
        "</head>",
        "<div id=\"app\"><p>all</p></div>\n</body>",
    ];
    assert!(order.map(|part| place(doc.text(), part)).is_sorted(), "{}", doc.text());
    assert_eq!(doc.text().matches("<script").count(), 2);

    assert!(!site.get("/Still").await.text().contains("<script"));

    let home = site.get("/Home").await;
    let order = [
        "</head>",
        "<p>all</p></div>",
        r#"id="props">{"text":"\u003c/script>"}</script>"#,
        r#"<script type="module" async src="/assets/Home.js"></script>"#,
    ];
    assert!(order.map(|part| place(home.text(), part)).is_sorted(), "{}", home.text());
}

#[tokio::test]
async fn each_page_can_have_its_own_language() {
    let backend = Router::new().route(
        "/{lang}",
        get(async |axum::extract::Path(lang): axum::extract::Path<String>| {
            ([("content-language", lang)], page(json!({})))
        }),
    );
    let site = start(backend).await;
    assert!(site.get("/th").await.text().contains("<html lang=\"th\">"));
    assert!(site.get("/en-GB").await.text().contains("<html lang=\"en-GB\">"));
    // a list, or something else that is not a language
    assert!(site.get("/en,th").await.text().contains("<html>"));
}

#[tokio::test]
async fn a_restart_while_the_backend_is_down_shows_the_copy() {
    let cache = tempfile::tempdir().unwrap();
    let settings = [("CACHE_DIR", cache.path().to_str().unwrap())];
    // this port answers now, and later it does not
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let backend = Router::new().route("/", get(async || page(json!({ "price": 60 }))));
    let running = tokio::spawn(async move { axum::serve(listener, backend).await });

    let files = || {
        let files = tempfile::tempdir().unwrap();
        write_dist(files.path(), &address);
        files
    };
    let site = run(files(), &settings);
    assert_eq!(site.get("/").await.header("x-isr"), "MISS");
    std::thread::sleep(Duration::from_millis(500));
    drop(site); // stopped at once, as by a crash
    running.abort();
    let _ = running.await;

    let site = run(files(), &settings);
    let kept = site.get("/").await;
    assert_eq!((kept.status, kept.header("x-isr")), (StatusCode::OK, "STALE"));
    assert!(kept.text().contains("60"));
    // others were never kept
    assert_eq!(site.get("/kept/x").await.status, StatusCode::BAD_GATEWAY);
}
