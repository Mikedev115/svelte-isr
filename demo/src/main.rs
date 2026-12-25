use std::{
    sync::{Arc, RwLock},
    time::Duration,
};

use axum::{
    Router,
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde_json::{Value, json};
use svelte_box::{Isr, IsrLayer, Media, Web, media};
use tower_http::services::ServeDir;

#[derive(Clone)]
struct App {
    web: Web,
    isr: Isr,
    media: Media,
    /// Stands in for a database, and is empty again after a restart.
    data: Arc<RwLock<Data>>,
}

struct Data {
    products: Vec<(u32, &'static str, u32)>,
    gallery: Vec<String>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();

    let isr = Isr::default();
    // when a video is ready, refresh the pages that show it
    let pages = isr.clone();
    let config = media::Config::new("media").on_change(move |tag| pages.revalidate_tag(tag));

    let app = App {
        web: Web::load("dist")?.template(include_str!("../web/app.html"))?,
        media: Media::with_config(config).await?,
        data: Arc::new(RwLock::new(Data {
            products: vec![(1, "กาแฟ", 60), (2, "ชาไทย", 45)],
            gallery: Vec::new(),
        })),
        isr,
    };

    let router = Router::new()
        .route("/", get(home))
        .route("/product/{id}", get(product))
        // only the routes above are kept
        .route_layer(IsrLayer::new(app.isr.clone()))
        // a real site needs a login for these two
        .route("/admin/price/{id}/{price}", post(set_price))
        .route(
            "/upload",
            post(upload).layer(DefaultBodyLimit::max(512 * 1024 * 1024)),
        )
        .nest_service("/media", app.media.service())
        .nest_service("/assets", ServeDir::new("dist/client/assets"))
        .with_state(app);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
    println!("http://{}", listener.local_addr()?);
    Ok(axum::serve(listener, router).await?)
}

async fn home(State(app): State<App>) -> impl IntoResponse {
    slow_database().await;
    let (products, ids) = {
        let data = app.data.read().unwrap();
        let product = |(id, name, price): &_| json!({ "id": id, "name": name, "price": price });
        (
            data.products.iter().map(product).collect::<Vec<Value>>(),
            data.gallery.clone(),
        )
    };
    let mut gallery = Vec::new();
    for id in ids.iter().rev() {
        gallery.extend(app.media.get(id).await.ok());
    }
    let page = app
        .web
        .page("Home", &json!({ "products": products, "gallery": gallery }))
        .await;
    gallery
        .iter()
        .fold(page.tag("products").tag("gallery"), |page, asset| {
            page.tag(asset.tag())
        })
}

async fn product(State(app): State<App>, Path(id): Path<u32>) -> Response {
    slow_database().await;
    let found = app
        .data
        .read()
        .unwrap()
        .products
        .iter()
        .find(|product| product.0 == id)
        .copied();
    let Some((id, name, price)) = found else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let props = json!({ "product": { "id": id, "name": name, "price": price } });
    app.web
        .page("Product", &props)
        .await
        .tag(format!("product-{id}"))
        .into_response()
}

async fn set_price(State(app): State<App>, Path((id, price)): Path<(u32, u32)>) -> StatusCode {
    let mut data = app.data.write().unwrap();
    for product in data.products.iter_mut().filter(|product| product.0 == id) {
        product.2 = price;
    }
    // the product's own page must be right at once, the list may lag a moment
    app.isr.expire_tag(&format!("product-{id}"));
    app.isr.revalidate_tag("products");
    StatusCode::NO_CONTENT
}

async fn upload(State(app): State<App>, mut form: Multipart) -> Result<Redirect, Response> {
    while let Some(file) = form
        .next_field()
        .await
        .map_err(IntoResponse::into_response)?
    {
        let asset = app.media.save(file).await.map_err(|error| {
            // storage errors are for the log, not for visitors
            let status = error.status();
            tracing::warn!(%error, "upload");
            (status, status.canonical_reason().unwrap_or_default()).into_response()
        })?;
        let mut data = app.data.write().unwrap();
        if !data.gallery.iter().any(|id| id == asset.id()) {
            data.gallery.push(asset.id().to_owned());
        }
    }
    app.isr.expire_tag("gallery");
    Ok(Redirect::to("/"))
}

async fn slow_database() {
    tokio::time::sleep(Duration::from_millis(100)).await;
}
