//! The shop with a Rust backend. It does not use the svelte-isr library either.

use std::{
    env,
    sync::{Arc, Mutex},
};

use axum::{
    Form, Json, Router,
    extract::{DefaultBodyLimit, FromRequestParts, Multipart, Path, State},
    http::{StatusCode, header::WWW_AUTHENTICATE, request::Parts},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use axum_extra::{
    TypedHeader,
    headers::{Authorization, authorization::Basic},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Serialize)]
struct Product {
    id: u32,
    name: &'static str,
    price: u32,
    photo: Option<String>,
}

/// Stands in for a database.
type Products = Arc<Mutex<Vec<Product>>>;

/// Shows `web/pages/{name}.svelte` with these props.
fn page(name: &'static str, tags: &'static str, props: Value) -> Response {
    ([("x-svelte-page", name), ("x-isr-tags", tags)], Json(props)).into_response()
}

async fn home(State(products): State<Products>) -> Response {
    page("Home", "products", json!({ "products": *products.lock().unwrap() }))
}

async fn product(State(products): State<Products>, Path(id): Path<u32>) -> Response {
    match products.lock().unwrap().iter().find(|product| product.id == id) {
        Some(product) => page("Product", "products", json!({ "product": product })),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn admin(User(user): User, State(products): State<Products>) -> Response {
    page("Admin", "", json!({ "user": user, "products": *products.lock().unwrap() }))
}

/// Saves first and then tells svelte-isr which pages are now old.
fn change(products: &Products, id: u32, f: impl FnOnce(&mut Product)) -> Response {
    products.lock().unwrap().iter_mut().find(|product| product.id == id).map(f);
    ([("x-isr-expire", "products")], Redirect::to("/admin")).into_response()
}

#[derive(Deserialize)]
struct Price {
    id: u32,
    price: u32,
}

async fn set_price(_: User, State(products): State<Products>, Form(new): Form<Price>) -> Response {
    change(&products, new.id, |product| product.price = new.price)
}

async fn set_photo(
    _: User,
    State(products): State<Products>,
    mut form: Multipart,
) -> Result<Response, StatusCode> {
    let (mut id, mut photo) = (0, None);
    while let Some(field) = form.next_field().await.map_err(|error| error.status())? {
        match field.name() {
            Some("id") => {
                let text = field.text().await.map_err(|error| error.status())?;
                id = text.parse().map_err(|_| StatusCode::BAD_REQUEST)?;
            }
            Some("photo") => photo = Some(field.bytes().await.map_err(|error| error.status())?),
            _ => {}
        }
    }
    let answer = reqwest::Client::new()
        .post("http://127.0.0.1:3000/_isr/media")
        .bearer_auth(env::var("SVELTE_ISR_TOKEN").unwrap_or_default())
        .body(photo.ok_or(StatusCode::BAD_REQUEST)?)
        .send()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    if answer.status() != StatusCode::OK {
        return Err(answer.status());
    }
    let saved: Value = answer.json().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
    let photo = saved["media"].as_str().map(str::to_owned);
    Ok(change(&products, id, |product| product.photo = photo))
}

struct User(String);

impl<S: Send + Sync> FromRequestParts<S> for User {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Response> {
        let password = env::var("ADMIN_PASSWORD").unwrap_or_default();
        match TypedHeader::<Authorization<Basic>>::from_request_parts(parts, state).await {
            Ok(given) if !password.is_empty() && given.password() == password => {
                Ok(Self(given.username().to_owned()))
            }
            _ => Err((StatusCode::UNAUTHORIZED, [(WWW_AUTHENTICATE, "Basic")]).into_response()),
        }
    }
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let products: Products = Arc::new(Mutex::new(vec![
        Product { id: 1, name: "กาแฟ", price: 60, photo: None },
        Product { id: 2, name: "ชาไทย", price: 45, photo: None },
    ]));
    let router = Router::new()
        .route("/", get(home))
        .route("/product/{id}", get(product))
        .route("/admin", get(admin))
        .route("/admin/price", post(set_price))
        .route("/admin/photo", post(set_photo).layer(DefaultBodyLimit::max(50 * 1024 * 1024)))
        .route(
            "/api/products",
            get(async |State(products): State<Products>| Json(json!(*products.lock().unwrap()))),
        )
        .with_state(products);
    println!("backend on http://127.0.0.1:8080");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
    axum::serve(listener, router).await
}
