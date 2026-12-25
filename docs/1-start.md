---
title: เริ่มต้นใช้งาน
summary: จากโฟลเดอร์เปล่าถึงหน้าเว็บที่เปิดได้
---

เราจะสร้างเว็บที่มีหน้าเดียวก่อน ใช้ไฟล์ 6 ไฟล์ แล้วค่อยเติมรูป วิดีโอ และหน้าอื่นทีหลัง

## ต้องมีอะไรบ้าง

- [Rust](https://rustup.rs) รุ่น 1.92 ขึ้นไป
- [Node.js](https://nodejs.org) รุ่น 22 ขึ้นไป ใช้ตอน build เท่านั้น เซิร์ฟเวอร์จริงไม่ต้องลง
- `ffmpeg` ถ้าจะใช้วิดีโอ (`apt install ffmpeg` หรือ `brew install ffmpeg`)

## สร้างไฟล์

โฟลเดอร์จะหน้าตาแบบนี้

```text
my-shop/
├─ Cargo.toml          ส่วนของ Rust
├─ src/main.rs         เซิร์ฟเวอร์
├─ package.json        ส่วนของ Svelte
├─ vite.config.js
├─ .npmrc
└─ web/pages/
   └─ Home.svelte      หน้าเว็บ
```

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

```json title="package.json"
{
	"private": true,
	"type": "module",
	"scripts": {
		"build": "vite build --mode client && vite build --mode server"
	},
	"devDependencies": {
		"@sveltejs/vite-plugin-svelte": "^7.4.0",
		"svelte": "^5.63.0",
		"svelte-isr": "github:Mikedev115/svelte-isr",
		"vite": "^8.4.6"
	}
}
```

```ini title=".npmrc"
install-links=true
```

```js title="vite.config.js"
import { svelteIsr } from 'svelte-isr/vite';

export default svelteIsr();
```

```svelte title="web/pages/Home.svelte"
<script>
	let { products } = $props();
	let cart = $state(0);
</script>

<svelte:head><title>ร้านของฉัน</title></svelte:head>

<h1>ร้านของฉัน</h1>
<p>ในตะกร้า {cart} ชิ้น</p>

{#each products as product (product.id)}
	<p>
		{product.name} {product.price} บาท
		<button onclick={() => cart++}>ใส่ตะกร้า</button>
	</p>
{/each}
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

## เปิดเว็บ

```sh
npm install
npm run build
cargo run
```

เปิด `http://127.0.0.1:3000` แล้วลองกดปุ่ม ครั้งแรก Rust จะ compile นาน 1–3 นาที ครั้งต่อไปไม่กี่วินาที

## เกิดอะไรขึ้นบ้าง

1. มีคนเปิดหน้าเว็บ `IsrLayer` ดูว่ามีหน้านี้เก็บไว้หรือยัง
2. ยังไม่มี จึงเรียก `home` ซึ่งดึงข้อมูลแล้วสั่ง `web.page("Home", ...)`
3. Svelte เรนเดอร์ `Home.svelte` เป็น HTML ในโปรแกรม Rust เลย ไม่ต้องเปิด Node
4. ผู้ใช้เห็นหน้าทันที แล้ว JavaScript ตัวเล็กทำให้ปุ่มกดได้
5. คนถัดไปได้หน้าที่เก็บไว้ ไม่ต้องรอฐานข้อมูล

## ตอนแก้โค้ด

แก้ไฟล์ `.svelte` แล้วรัน `npm run build` กับ `cargo run` ใหม่ ยังไม่มีโหมดที่หน้าเว็บอัปเดตเองตอนบันทึกไฟล์
