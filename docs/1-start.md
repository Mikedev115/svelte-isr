---
title: เริ่มต้นใช้งาน
summary: หน้าบ้านเป็น Svelte หลังบ้านเป็นภาษาอะไรก็ได้
---

`svelte-isr` ดูแลหน้าบ้านทั้งหมด หลังบ้านทำแค่ตอบ JSON จึงใช้ Go, Python, Rust, PHP หรือภาษาไหนก็ได้ และ**ไม่ต้องลงอะไรของเราในหลังบ้าน**

```text
ผู้ใช้ ──▶ svelte-isr :3000 ──▶ หลังบ้านของคุณ :8080
           หน้าเว็บ รูป ISR        ข้อมูล login จ่ายเงิน
```

## ข้อตกลงมีข้อเดียว

หลังบ้านตอบ JSON แล้วบอกชื่อหน้าใน header

```text
HTTP/1.1 200 OK
Content-Type: application/json
X-Svelte-Page: Home

{ "products": [{ "id": 1, "name": "กาแฟ", "price": 60 }] }
```

`svelte-isr` เห็นแล้วเรนเดอร์ `web/pages/Home.svelte` ด้วยข้อมูลนั้น ถ้าไม่มี header นี้ คำตอบถูกส่งต่อไปตามเดิม ทั้ง API, redirect, cookie, ไฟล์ดาวน์โหลด และ WebSocket

## หน้าบ้าน

ต้องมี [Node.js](https://nodejs.org) 22 ขึ้นไป สร้างโฟลเดอร์แล้วใส่ 4 ไฟล์นี้

```json title="package.json"
{
	"private": true,
	"type": "module",
	"scripts": {
		"dev": "svelte-isr dev",
		"build": "svelte-isr build",
		"start": "svelte-isr start"
	},
	"devDependencies": {
		"@sveltejs/vite-plugin-svelte": "^7.4.0",
		"svelte": "^5.63.0",
		"svelte-isr": "https://github.com/Mikedev115/svelte-isr/archive/refs/tags/v0.2.1.tar.gz",
		"vite": "^8.4.6"
	}
}
```

```ini title=".npmrc"
install-links=true
```

```js title="vite.config.js"
import { svelteIsr } from 'svelte-isr/vite';

export default svelteIsr({
	backend: 'http://127.0.0.1:8080',
	cache: ['/'] // หน้าที่ทุกคนเห็นเหมือนกัน เก็บไว้แจกได้
});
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

## หลังบ้าน

เลือกภาษาที่ถนัด ทุกตัวข้างล่างทำงานเหมือนกัน

### Go

```text title="backend/main.go"
package main

import (
	"encoding/json"
	"net/http"
)

func page(w http.ResponseWriter, name string, props any) {
	w.Header().Set("X-Svelte-Page", name)
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(props)
}

func main() {
	http.HandleFunc("GET /{$}", func(w http.ResponseWriter, r *http.Request) {
		products := []map[string]any{
			{"id": 1, "name": "กาแฟ", "price": 60},
			{"id": 2, "name": "ชาไทย", "price": 45},
		}
		page(w, "Home", map[string]any{"products": products})
	})
	http.ListenAndServe("127.0.0.1:8080", nil)
}
```

เปิดด้วย `go run backend/main.go`

### Python

```text title="backend/main.py"
from fastapi import FastAPI
from fastapi.responses import JSONResponse

app = FastAPI()


def page(name, **props):
    return JSONResponse(props, headers={"x-svelte-page": name})


@app.get("/")
def home():
    products = [
        {"id": 1, "name": "กาแฟ", "price": 60},
        {"id": 2, "name": "ชาไทย", "price": 45},
    ]
    return page("Home", products=products)
```

เปิดด้วย `pip install fastapi uvicorn` แล้ว `uvicorn main:app --app-dir backend --port 8080` ส่วน Flask กับ Django ใช้วิธีเดียวกัน คือตอบ JSON พร้อม header

### Rust

```rust title="backend/src/main.rs"
use axum::{Json, Router, response::IntoResponse, routing::get};
use serde_json::{Value, json};

fn page(name: &'static str, props: Value) -> impl IntoResponse {
    ([("x-svelte-page", name)], Json(props))
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let home = async || {
        let products = json!([
            { "id": 1, "name": "กาแฟ", "price": 60 },
            { "id": 2, "name": "ชาไทย", "price": 45 },
        ]);
        page("Home", json!({ "products": products }))
    };
    let router = Router::new().route("/", get(home));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
    axum::serve(listener, router).await
}
```

ใช้ `axum`, `serde_json` และ `tokio` เปิดด้วย `cargo run` ใครอยากรวมเป็นโปรแกรมเดียว ดู[ฝังใน Rust โดยตรง](9-rust.md)

## เปิดเว็บ

เปิดหลังบ้านทิ้งไว้ แล้วเปิดอีกหน้าต่างหนึ่ง

```sh
npm install
npm run dev
```

เข้า `http://127.0.0.1:3000` ลองแก้ `Home.svelte` แล้วบันทึก หน้าเว็บเปลี่ยนตามทันที

## แบบใช้งานจริง

```sh
npm run build
npm start
```

ครั้งแรก `npm start` จะดาวน์โหลดโปรแกรมเซิร์ฟเวอร์ให้ตรงกับเครื่องคุณ โปรแกรมนี้เขียนด้วย Rust แต่คุณไม่ต้องลง Rust [ขึ้นเซิร์ฟเวอร์จริง](6-deploy.md)ไม่ต้องลง Node ด้วย

## ไปต่อ

- หน้าอ่านยาวๆ เช่น เอกสารหรือบทความ ทำให้เบาลงได้มากด้วย [islands](3-pages.md)
- หน้าที่คนดูเยอะ เก็บไว้แจกด้วย [ISR](4-isr.md)
- เมื่อมีรุ่นใหม่ `npm run dev` จะบอกพร้อมคำสั่งอัปเดต

## ตัวอย่างที่ครบกว่านี้

[ร้านเดียวกันด้วย Go, Python และ Rust](https://github.com/Mikedev115/svelte-isr/tree/main/backends) มี login แก้ราคา และอัปโหลดรูป ใช้หน้าบ้านชุดเดียวกันทุกไฟล์ และผ่านเทสต์ชุดเดียวกัน
