use axum::{
    Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    serve::ListenerExt,
};
use serde_json::{Value, json};
use svelte_isr::{Isr, IsrLayer, Media, Web};
use tokio::net::TcpListener;

#[derive(Clone)]
struct App {
    web: Web,
    isr: Isr,
    db: reqwest::Client,
    photos: Vec<svelte_isr::Asset>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let media = Media::open("media").await?;
    let mut photos = Vec::new();
    for id in 1..=12 {
        photos.push(media.save_file(format!("../photos/{id}.jpg")).await?);
    }
    let web = Web::load("dist")?;
    let app = App { web, isr: Isr::default(), db: reqwest::Client::new(), photos };
    let router = Router::new()
        .route("/", get(shop))
        .route_layer(IsrLayer::new(app.isr.clone()))
        .route("/refresh", post(async |State(app): State<App>| app.isr.expire_path("/")))
        .nest_service("/assets", app.web.assets())
        .nest_service("/media", media.service())
        .with_state(app);
    let listener = TcpListener::bind("127.0.0.1:4001").await?;
    let listener = listener.tap_io(|connection| {
        let _ = connection.set_nodelay(true);
    });
    Ok(axum::serve(listener, router).await?)
}

async fn shop(State(app): State<App>) -> Response {
    let products = async {
        let answer = app.db.get("http://127.0.0.1:4000/products").send().await?;
        answer.error_for_status()?.json::<Vec<Value>>().await
    };
    let Ok(mut products) = products.await else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    for (product, photo) in products.iter_mut().zip(&app.photos) {
        product["photo"] = json!(photo);
    }
    app.web.page("Shop", &json!({ "products": products })).await.revalidate(5).into_response()
}
