---
title: หน้าเว็บ
summary: เรนเดอร์ Svelte จาก Rust และจัดการ CSS กับ JavaScript
---

## เพิ่มหน้า

วางไฟล์ใน `web/pages/` ชื่อไฟล์คือชื่อหน้า ขึ้นต้นด้วยตัวใหญ่

```text
web/
├─ pages/
│  ├─ Home.svelte      web.page("Home", ...)
│  └─ Product.svelte   web.page("Product", ...)
└─ Header.svelte       คอมโพเนนต์ที่ใช้ร่วมกัน อยู่ที่ไหนก็ได้
```

แล้วเพิ่ม route ใน Rust

```rust
async fn product(State(web): State<Web>, Path(id): Path<u32>) -> Response {
    let Some(product) = find(id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    web.page("Product", &json!({ "product": product }))
        .await
        .tag(format!("product-{id}"))
        .into_response()
}
```

ข้อมูลที่ส่งเป็นอะไรก็ได้ที่ใช้กับ `serde::Serialize` จะใช้ `json!` หรือ struct ของคุณก็ได้

ส่งเฉพาะสิ่งที่หน้านั้นต้องใช้ **ทุกอย่างที่ส่งเข้าไป ผู้ใช้เปิดดูได้** แม้ไม่ได้แสดงบนจอ

## CSS และ JavaScript

ไม่ต้องทำอะไรเพิ่ม แต่รู้ไว้ก็ดีว่ามันทำอะไรให้

- **แยกตามหน้า** หน้า `Home` ไม่โหลดโค้ดของ `Product` ส่วนที่ใช้ร่วมกันแยกเป็นไฟล์เดียว
- **ฝัง CSS ลงในหน้า** ถ้ารวมกันไม่เกิน 20 KB เบราว์เซอร์จึงวาดหน้าได้โดยไม่ต้องไปโหลด CSS อีกรอบ
- **บีบอัดตอน build** ทั้ง Brotli และ gzip ที่ระดับสูงสุด
- **เก็บไว้หนึ่งปี** ในเบราว์เซอร์ เพราะแก้ไฟล์เมื่อไร ชื่อไฟล์ก็เปลี่ยนตาม

การรวมและย่อไฟล์เป็นงานของ [Vite](https://vite.dev) สิ่งที่ `svelte-isr` เพิ่มคือการรู้ว่า Rust กำลังเรนเดอร์หน้าไหน

CSS ที่ใช้ทั้งเว็บให้ import ในคอมโพเนนต์ที่ทุกหน้าใช้ เช่น `Header.svelte`

```svelte title="web/Header.svelte"
<script>
	import './app.css';
</script>

<header><a href="/">ร้านของฉัน</a></header>
```

## เปลี่ยน HTML รอบหน้า

ถ้าต้องการ `lang` ไอคอน หรือฟอนต์ ให้เขียนโครงเอง ต้องมี `<!--head-->` แล้วตามด้วย `<!--body-->`

```html title="web/app.html"
<!doctype html>
<html lang="th">
	<head>
		<meta charset="utf-8" />
		<meta name="viewport" content="width=device-width, initial-scale=1" />
		<link rel="icon" href="/assets/icon.svg" />
		<!--head-->
	</head>
	<body>
		<!--body-->
	</body>
</html>
```

```rust
let web = Web::load("dist")?.template(include_str!("../web/app.html"))?;
```

## เปิดหน้าถัดไปให้ทันใจ

ใส่บรรทัดนี้ในโครง HTML แล้ว Chrome กับ Edge จะโหลดหน้าถัดไปรอไว้ตั้งแต่ผู้ใช้วางเมาส์บนลิงก์ เบราว์เซอร์อื่นข้ามไปเฉยๆ

```html
<script type="speculationrules">
	{ "prefetch": [{ "where": { "href_matches": "/*" }, "eagerness": "moderate" }] }
</script>
```

อย่าใช้ถ้ามีลิงก์ธรรมดาที่เปิดแล้วเกิดผล เช่น `/logout` เปลี่ยนลิงก์แบบนั้นเป็นฟอร์ม `POST` ก่อน

## ปรับ Vite

```js title="vite.config.js"
import { svelteIsr } from 'svelte-isr/vite';

export default svelteIsr({
	pages: 'web/pages',
	svelte: { compilerOptions: { runes: true } },
	vite: { resolve: { alias: { $lib: '/web/lib' } } }
});
```

## กฎสองข้อของการเรนเดอร์บนเซิร์ฟเวอร์

**อย่าเก็บข้อมูลผู้ใช้ใน `<script module>`** ตัวแปรตรงนั้นมีชุดเดียวต่อเซิร์ฟเวอร์ ข้อมูลของคนหนึ่งอาจไปโผล่ที่อีกคน

**`window` และ `document` ไม่มีบนเซิร์ฟเวอร์** ใช้ใน `$effect` หรือในฟังก์ชันที่ผู้ใช้กด ซึ่งทำงานในเบราว์เซอร์เท่านั้น
