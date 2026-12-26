use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    time::Duration,
};

use axum::{
    Router,
    body::Body,
    extract::{Path, RawQuery},
    http::{HeaderMap, Request, Response, StatusCode, header},
    routing::get,
};
use http_body_util::BodyExt;
use svelte_isr::isr::{Isr, IsrLayer};
use tower::{ServiceBuilder, ServiceExt, limit::ConcurrencyLimitLayer};

fn app(isr: Isr) -> (Router, Arc<AtomicU32>) {
    let renders = Arc::new(AtomicU32::new(0));
    let count = renders.clone();
    let page = move |Path(id): Path<String>, RawQuery(query): RawQuery, headers: HeaderMap| async move {
        count.fetch_add(1, SeqCst);
        let status = match id.as_str() {
            "broken" => StatusCode::BAD_GATEWAY,
            _ => StatusCode::OK,
        };
        let names: Vec<_> = headers.keys().map(|name| name.as_str()).collect();
        Response::builder()
            .status(status)
            .header("x-isr-tags", format!("products, product-{id}"))
            .header("x-isr-revalidate", "never")
            .header(header::SET_COOKIE, "session=secret")
            .header("x-kept", "yes")
            .body(Body::from(format!("id={id} query={query:?} headers={names:?}")))
            .unwrap()
    };
    let layer = IsrLayer::new(isr)
        .query(["page", "sort"])
        .headers([header::ACCEPT_LANGUAGE])
        .bypass(|parts| parts.headers.contains_key("x-preview"));
    let app = Router::new()
        .route("/p/{id}", get(page.clone()).post(page))
        .route_layer(ServiceBuilder::new().layer(layer).layer(ConcurrencyLimitLayer::new(1)));
    (app, renders)
}

async fn send(
    app: &Router,
    request: axum::http::request::Builder,
) -> (StatusCode, HeaderMap, String) {
    let response = app.clone().oneshot(request.body(Body::empty()).unwrap());
    let response =
        tokio::time::timeout(Duration::from_secs(2), response).await.expect("deadlock").unwrap();
    let (parts, body) = response.into_parts();
    let body = body.collect().await.unwrap().to_bytes();
    (parts.status, parts.headers, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn a_page_never_contains_one_visitors_data() {
    let (app, _) = app(Isr::default());
    let request = Request::get("/p/7?token=secret&page=2")
        .header(header::COOKIE, "session=alice")
        .header(header::AUTHORIZATION, "Bearer alice")
        .header(header::ACCEPT_LANGUAGE, "th");
    let (_, headers, body) = send(&app, request).await;
    assert_eq!(body, r#"id=7 query=Some("page=2") headers=["accept-language"]"#);
    assert!(!headers.contains_key(header::SET_COOKIE));
    assert_eq!(headers[header::VARY], "accept-language");
    assert_eq!(headers["x-kept"], "yes");
    assert!(!headers.contains_key("x-isr-tags"));
}

#[tokio::test]
async fn only_listed_inputs_make_a_new_page() {
    let (app, renders) = app(Isr::default());
    for (uri, language, expected) in [
        ("/p/7?page=1&sort=a", "th", "MISS"),
        ("/p/7?sort=a&utm_source=x&page=1", "th", "HIT"),
        ("/p/7?page=2&sort=a", "th", "MISS"),
        ("/p/7?page=1&sort=a", "en", "MISS"),
        ("/p/7", "th", "MISS"),
        ("/p/7?fbclid=1", "th", "HIT"),
        ("/p/8", "th", "MISS"),
    ] {
        let request = Request::get(uri).header(header::ACCEPT_LANGUAGE, language);
        assert_eq!(send(&app, request).await.1["x-isr"], expected, "{uri} {language}");
    }
    assert_eq!(renders.load(SeqCst), 5);
}

#[tokio::test]
async fn browsers_revalidate_with_a_304() {
    let (app, _) = app(Isr::default());
    let (_, headers, body) = send(&app, Request::get("/p/7")).await;
    assert_eq!(headers[header::CACHE_CONTROL], "public, max-age=0, must-revalidate");
    let etag = headers[header::ETAG].to_str().unwrap();
    // proxies that compress weaken the tag
    for sent in [etag.to_owned(), format!("W/{etag}"), format!("\"other\", {etag}")] {
        let (status, _, body) =
            send(&app, Request::get("/p/7").header(header::IF_NONE_MATCH, sent)).await;
        assert_eq!((status, body.as_str()), (StatusCode::NOT_MODIFIED, ""));
    }
    let (status, headers, empty) = send(&app, Request::head("/p/7")).await;
    assert_eq!((status, empty.as_str()), (StatusCode::OK, ""));
    assert_eq!(headers[header::CONTENT_LENGTH], body.len().to_string());
}

#[tokio::test]
async fn pages_are_compressed_once() {
    let text = "สวัสดี ".repeat(500);
    let page = text.clone();
    let app: Router = Router::new()
        .route("/", get(async move || axum::response::Html(page.clone())))
        .route_layer(IsrLayer::new(Isr::default()));
    let mut tags = Vec::new();
    for (accept, expected) in [
        ("gzip, deflate, br, zstd", Some("br")),
        ("gzip", Some("gzip")),
        ("br;q=0, gzip;q=0.5", Some("gzip")),
        ("identity", None),
    ] {
        let request = || Request::get("/").header(header::ACCEPT_ENCODING, accept);
        let response = app.clone().oneshot(request().body(Body::empty()).unwrap()).await.unwrap();
        let (parts, body) = response.into_parts();
        let body = body.collect().await.unwrap().to_bytes();
        let encoding =
            parts.headers.get(header::CONTENT_ENCODING).map(|name| name.to_str().unwrap());
        assert_eq!(encoding, expected, "{accept}");
        assert_eq!(parts.headers[header::VARY], "accept-encoding");
        let mut plain = Vec::new();
        match encoding {
            Some("br") => brotli::BrotliDecompress(&mut &body[..], &mut plain).unwrap(),
            Some(_) => {
                use std::io::Read;
                flate2::read::GzDecoder::new(&body[..]).read_to_end(&mut plain).unwrap();
            }
            None => plain = body.to_vec(),
        }
        assert_eq!(plain, text.as_bytes());
        let tag = parts.headers[header::ETAG].clone();
        let (status, ..) = send(&app, request().header(header::IF_NONE_MATCH, &tag)).await;
        assert_eq!(status, StatusCode::NOT_MODIFIED);
        tags.push(tag);
    }
    tags.dedup();
    assert_eq!(tags.len(), 3, "each encoding has its own tag");
}

#[tokio::test]
async fn posts_and_previews_skip_the_cache() {
    let (app, renders) = app(Isr::default());
    for request in [Request::post("/p/7"), Request::get("/p/7").header("x-preview", "1")] {
        let (_, headers, body) = send(&app, request.header(header::COOKIE, "a=b")).await;
        assert!(body.contains("cookie"), "{body}");
        assert!(!headers.contains_key("x-isr"));
    }
    assert_eq!(renders.load(SeqCst), 2);
}

#[tokio::test]
async fn error_pages_are_shown_but_not_cached() {
    let (app, renders) = app(Isr::default());
    for _ in 0..2 {
        let (status, headers, body) = send(&app, Request::get("/p/broken")).await;
        assert_eq!((status, &body[..9]), (StatusCode::BAD_GATEWAY, "id=broken"));
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    }
    assert_eq!(renders.load(SeqCst), 2);
}

#[tokio::test]
async fn tags_and_paths_invalidate() {
    let isr = Isr::default();
    let (app, _) = app(isr.clone());
    let status = async |uri: &str| send(&app, Request::get(uri)).await.1["x-isr"].clone();
    status("/p/7").await;
    status("/p/7?page=2").await;
    status("/p/8").await;
    isr.expire_tag("product-7");
    assert_eq!(status("/p/7").await, "MISS");
    assert_eq!(status("/p/8").await, "HIT");
    isr.expire_path("/p/7");
    assert_eq!(status("/p/7").await, "MISS");
    assert_eq!(status("/p/7?page=2").await, "MISS");
    assert_eq!(status("/p/8").await, "HIT");
    isr.revalidate_tag("products");
    assert_eq!(status("/p/8").await, "STALE");
}

#[tokio::test]
async fn one_path_is_one_page_however_it_is_written() {
    let isr = Isr::default();
    let (app, count) = app(isr.clone());
    for uri in ["/p/caf%2C-1?page=a%20b", "/p/%63af%2c%2D1?%70age=%61%20b"] {
        let (_, _, body) = send(&app, Request::get(uri)).await;
        assert_eq!(body, r#"id=caf,-1 query=Some("page=a%20b") headers=[]"#);
    }
    assert_eq!(count.load(SeqCst), 1);
    isr.expire_path("/p/caf%2C-1");
    send(&app, Request::get("/p/%63af%2C-1?page=a%20b")).await;
    assert_eq!(count.load(SeqCst), 2, "expired under each name");

    // these do mean something else, or nothing
    for uri in ["/p/a%2Fb", "/p/%2e%2e", "/p/a%25b", "/p/a?page=%26"] {
        send(&app, Request::get(uri)).await;
    }
    assert_eq!(count.load(SeqCst), 6);
    assert!(send(&app, Request::get("/p/a%2fb")).await.2.starts_with("id=a/b "));
    assert_eq!(count.load(SeqCst), 6);
}
