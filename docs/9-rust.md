---
title: ฝังใน Rust โดยตรง
summary: ทางลัดสำหรับคนที่เขียนหลังบ้านด้วย Rust
---

หลังบ้าน Rust ใช้วิธีเดียวกับภาษาอื่นใน[เริ่มต้นใช้งาน](1-start.md)ได้เลย หน้านี้เป็นอีกทางเลือก คือเรียก `svelte-isr` เป็นไลบรารีในโปรแกรมของคุณ

| | แยกโปรแกรม | ฝังใน Rust |
|---|---|---|
| โปรแกรมที่ต้องรัน | สองตัว | ตัวเดียว |
| ส่งข้อมูลให้หน้าเว็บ | JSON ผ่าน HTTP | เรียกฟังก์ชัน |
| เปลี่ยนภาษาหลังบ้านทีหลัง | ได้ | ต้องเขียนใหม่ |
| `svelte-isr dev` | ใช้ได้ | ใช้ไม่ได้ ต้อง build ใหม่ทุกครั้ง |

## ตัวอย่าง

ต้องใช้ Rust 1.92 ขึ้นไป ฝั่ง Svelte เหมือนเดิมทุกอย่าง แต่ค่า `backend`, `cache`, `query`, `headers` และ `media` ใน `vite.config.js` ไม่มีผล เพราะกำหนดในโค้ด Rust แทน

```toml title="Cargo.toml"
[package]
name = "my-shop"
version = "0.1.0"
edition = "2024"

[dependencies]
axum = "0.8"
serde_json = "1"
svelte-isr = { git = "https://github.com/Mikedev115/svelte-isr" }
tokio = { version = "1", features = ["full"] }
```

```rust title="src/main.rs"
use axum::{Router, extract::State, response::IntoResponse, routing::get};
use serde_json::json;
use svelte_isr::{Isr, IsrLayer, Web};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let web = Web::load("dist")?;
    let isr = Isr::default();

    let router = Router::new()
        .route("/", get(home))
        .route_layer(IsrLayer::new(isr))
        .nest_service("/assets", web.assets())
        .with_state(web);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
    println!("เปิด http://{}", listener.local_addr()?);
    Ok(axum::serve(listener, router).await?)
}

async fn home(State(web): State<Web>) -> impl IntoResponse {
    // ของจริงตรงนี้คือการถามฐานข้อมูล
    let products = json!([
        { "id": 1, "name": "กาแฟ", "price": 60 },
        { "id": 2, "name": "ชาไทย", "price": 45 },
    ]);
    web.page("Home", &json!({ "products": products })).await.tag("products")
}
```

```sh
npx svelte-isr build
cargo run
```

เมื่อมีรุ่นใหม่ `npx svelte-isr build` จะบอก ให้อัปเดตสองที่พร้อมกัน เพราะหน้าบ้านกับไลบรารี Rust ต้องเป็นรุ่นเดียวกัน คือคำสั่ง `npm install` ที่มันแสดง และ `cargo update -p svelte-isr`

`IsrLayer` ตัด cookie, `Authorization`, header และ query ที่ไม่ได้ระบุไว้ออกก่อนถึงโค้ดของคุณ แต่**ไม่ตัด request extension** (ข้อมูลที่ middleware แนบมา) อย่าอ่านผู้ใช้จาก `Extension` ใน route ที่เก็บหน้า

## รับรูปและวิดีโอ

```rust
let media = Media::open("media").await?;           // โฟลเดอร์เก็บไฟล์

let router = Router::new()
    .route("/upload", post(upload).layer(DefaultBodyLimit::max(512 * 1024 * 1024)))
    .nest_service("/media", media.service());
```

```rust
async fn upload(State(media): State<Media>, mut form: Multipart) -> Result<String, StatusCode> {
    let Ok(Some(file)) = form.next_field().await else {
        return Err(StatusCode::BAD_REQUEST);
    };
    let asset = media.save(file).await.map_err(|error| error.status())?;
    Ok(asset.id().to_owned())   // เก็บค่านี้ลงฐานข้อมูล
}
```

ต้องเปิด feature `multipart` ของ axum: `axum = { version = "0.8", features = ["multipart"] }`

ไฟล์ในเครื่องใช้ `media.save_file("photos/cat.heic").await?`

แล้วส่งให้หน้าเว็บเป็น props

```rust
let photo = media.get(&id).await?;
web.page("Product", &json!({ "photo": photo })).await.tag(photo.tag())
```

ให้หน้าเว็บอัปเดตเองเมื่อวิดีโอแปลงเสร็จ

```rust
let pages = isr.clone();
let config = media::Config::new("media").on_change(move |tag| pages.revalidate_tag(tag));
let media = Media::with_config(config).await?;
```

## สั่งอัปเดตหน้า

```rust
isr.expire_tag("products");       // คนถัดไปรอของใหม่
isr.revalidate_tag("products");   // คนถัดไปเห็นของเก่า ของใหม่ตามมา
isr.expire_path("/news");         // ทีละหน้า
```

## เลือกเฉพาะที่ใช้

```toml
svelte-isr = { git = "https://github.com/Mikedev115/svelte-isr", default-features = false, features = ["isr", "media"] }
```

| feature | ได้อะไร |
|---|---|
| `web` | เรนเดอร์ Svelte ต้องเลือก `quickjs` หรือ `v8` ด้วย |
| `isr` | เก็บหน้าไว้และอัปเดตเบื้องหลัง |
| `media` | รูปและวิดีโอ |
| `quickjs` | ตัวรัน JavaScript ขนาดเล็ก เป็นค่าเริ่มต้น |
| `v8` | ตัวรันแบบเดียวกับ Chrome ยังไม่ได้ทดสอบ |

## Web

| ฟังก์ชัน | ทำอะไร |
|---|---|
| `Web::load("dist")` | เปิดตัวเรนเดอร์ มากสุดหนึ่งตัวต่อคอร์ |
| `Web::with_engines("dist", 2)` | กำหนดจำนวนตัวเรนเดอร์เอง |
| `Web::with_config("dist", web::Config { .. })` | กำหนด `engines` และ `render_timeout` (10 วินาที) |
| `.template(html)` | เปลี่ยน HTML รอบหน้า |
| `.assets()` | เสิร์ฟไฟล์ CSS และ JavaScript |
| `.page(name, &props).await` | เรนเดอร์หน้า ถ้าพังจะบันทึก log และตอบ 500 |

ค่าที่ได้จาก `.page` ปรับต่อได้

| ฟังก์ชัน | ทำอะไร |
|---|---|
| `.tag("x")` | ติดป้าย ใส่ได้หลายอัน |
| `.revalidate(60)` | สดใหม่กี่วินาที `0` คือไม่เก็บ |
| `.on_demand()` | อยู่จนกว่าจะสั่ง |
| `.status(code)` | เปลี่ยนรหัสตอบกลับ |
| `.lang("en")` | เปลี่ยน `<html lang>` ของหน้านี้ |

## isr::Config

```rust
let isr = Isr::new(isr::Config {
    revalidate: Duration::from_secs(300),
    ..Default::default()
});
```

| ค่า | เริ่มต้น | ความหมาย |
|---|---|---|
| `revalidate` | 60 วินาที | หน้าสดได้นานแค่ไหน |
| `max_stale` | 1 วัน | เก่าเกินนี้แล้วให้คนรอหน้าใหม่ `None` คือไม่จำกัด |
| `retry_after_error` | 5 วินาที | พักก่อนลองใหม่เมื่อเรนเดอร์พัง |
| `render_timeout` | 30 วินาที | เรนเดอร์นานเกินนี้นับว่าพัง |
| `max_bytes` | 64 MiB | แรมสำหรับเก็บหน้า หน้า 404 ได้เพิ่มอีก 1 ใน 16 |
| `max_background_renders` | 8 | สร้างหน้าใหม่เบื้องหลังพร้อมกันกี่หน้า |
| `compress` | `true` | บีบอัดหน้าไว้ครั้งเดียวตอนเรนเดอร์ |

เก็บสำรองในดิสก์ไว้ใช้ตอนเปิดใหม่แล้วเรนเดอร์ไม่ได้ เปลี่ยน `version` ทุกครั้งที่หน้าเว็บเปลี่ยน

```rust
let isr = Isr::with_dir(isr::Config::default(), "cache", env!("CARGO_PKG_VERSION"))?;
```

## IsrLayer

| ฟังก์ชัน | ทำอะไร |
|---|---|
| `IsrLayer::new(isr)` | เก็บทุก `GET` ใน route ที่ใส่ |
| `.query(["page"])` | query ที่เปลี่ยนหน้า ตัวอื่นถูกตัดทิ้ง |
| `.headers([ACCEPT_LANGUAGE])` | header ที่เปลี่ยนหน้า ตัวอื่นถูกตัดทิ้ง |
| `.bypass(\|request\| ...)` | request ที่ไม่ผ่านที่เก็บ |
| `.max_page_bytes(n)` | หน้าใหญ่เกินนี้นับว่าพัง เริ่มต้น 8 MiB |

## media::Config

```rust
let mut config = media::Config::new("media");
config.max_video_seconds = 120.0;
let media = Media::with_config(config).await?;
```

| ค่า | เริ่มต้น | ความหมาย |
|---|---|---|
| `url` | `/media` | ต้องตรงกับที่ใส่ใน `nest_service` |
| `max_bytes` | 512 MiB | ขนาดไฟล์อัปโหลด (รูปไม่เกิน 128 MiB) |
| `max_pixels` | 64 ล้าน | รูปใหญ่เกินนี้ถูกปฏิเสธก่อนเปิด |
| `image_quality` | 75 | คุณภาพ WebP 0–100 ส่วน AVIF ปรับตามให้ดูเท่ากัน |
| `image_widths` | 320 ถึง 2560 | ความกว้างที่จะทำ |
| `avif` | `true` | ทำ AVIF จากรูปถ่ายเพิ่ม ปิดได้ถ้าเครื่องเล็ก |
| `video` | `true` | รับวิดีโอ ปิดแล้วรับเฉพาะรูป |
| `max_video_seconds` | 600 | ความยาววิดีโอ |
| `av1` | `true` | ทำ AV1 เพิ่ม ปิดได้ถ้าเครื่องเล็ก |
| `image_jobs` | 2 | แปลงรูปพร้อมกันได้กี่รูป เครื่องต่ำกว่า 4 คอร์เริ่มที่ 1 |
| `max_wait` | 30 วินาที | รอคิวนานกว่านี้ได้ `Error::Busy` |
| `.on_change(f)` | ไม่มี | เรียกเมื่อวิดีโอเปลี่ยนสถานะ |

## Media

| ฟังก์ชัน | ทำอะไร |
|---|---|
| `.save(stream).await` | เก็บไฟล์ที่กำลังอัปโหลด |
| `.save_file(path).await` | เก็บไฟล์ในเครื่อง |
| `.get(id).await` | ข้อมูลสำหรับส่งให้ `<Image>` หรือ `<Video>` |
| `.delete(id).await` | ลบทั้งต้นฉบับและไฟล์ที่แปลงแล้ว |
| `.service()` | เสิร์ฟไฟล์ |

ข้อผิดพลาดมี `.status()` ให้ใช้ตอบกลับ

| `media::Error` | รหัส | แปลว่า |
|---|---|---|
| `Unsupported` | 415 | ไม่ใช่รูปหรือวิดีโอที่รองรับ |
| `TooLarge` | 413 | ใหญ่หรือยาวเกิน |
| `Broken` | 422 | ไฟล์เสีย |
| `NotFound` | 404 | ไม่มี id นี้ |
| `Busy` | 503 | คิวยาว ส่งใหม่ได้ |
| `NoFfmpeg`, `Io` | 500 | เซิร์ฟเวอร์ยังไม่พร้อม |
