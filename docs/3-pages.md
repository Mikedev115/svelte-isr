---
title: หน้าเว็บ
summary: ส่งข้อมูลจากหลังบ้านเข้าหน้า Svelte
---

## เพิ่มหน้า

วางไฟล์ใน `web/pages/` ชื่อไฟล์คือชื่อหน้า ขึ้นต้นด้วยตัวใหญ่

```text
web/
├─ pages/
│  ├─ Home.svelte      X-Svelte-Page: Home
│  └─ Product.svelte   X-Svelte-Page: Product
└─ Header.svelte       คอมโพเนนต์ที่ใช้ร่วมกัน อยู่ที่ไหนก็ได้
```

ที่อยู่หน้าเว็บ (URL) กำหนดในหลังบ้าน ไม่ต้องบอกหน้าบ้านซ้ำ

```python
@app.get("/product/{id}")
def product(id: int):
    return page("Product", product=find(id))
```

JSON ชั้นนอกสุดต้องเป็น object แต่ละช่องกลายเป็น prop หนึ่งตัว

```svelte
<script>
	let { product } = $props();
</script>

<h1>{product.name}</h1>
```

ส่งเฉพาะสิ่งที่หน้านั้นต้องใช้ **ทุกอย่างที่ส่งเข้าไป ผู้ใช้เปิดดูได้** แม้ไม่ได้แสดงบนจอ

## รหัสตอบกลับ, cookie และ redirect

ใช้ของหลังบ้านตามปกติ

- ตอบ 404 พร้อม `X-Svelte-Page: NotFound` ได้หน้า 404 ที่สวย
- `Set-Cookie` กับ `Location` ส่งถึงเบราว์เซอร์
- หลังบ้านเห็น cookie, `Authorization` และ IP ของผู้ใช้ (ใน `X-Forwarded-For`) ยกเว้น[หน้าที่เก็บไว้แจก](4-isr.md)

## ฟอร์ม

ส่งไปหาหลังบ้านตรงๆ ไม่ต้องมี JavaScript

```svelte
<form method="post" action="/cart">
	<button name="id" value={product.id}>ใส่ตะกร้า</button>
</form>
```

ถ้าไม่อยากให้หน้าโหลดใหม่ เรียก API ของหลังบ้านด้วย `fetch('/api/cart')` อยู่โดเมนเดียวกัน จึงไม่ต้องตั้ง CORS (กฎข้ามโดเมนของเบราว์เซอร์)

## CSS และ JavaScript

ไม่ต้องทำอะไรเพิ่ม แต่รู้ไว้ก็ดีว่ามันทำอะไรให้

- **แยกตามหน้า** หน้า `Home` ไม่โหลดโค้ดของ `Product` ส่วนที่ใช้ร่วมกันแยกเป็นไฟล์เดียว
- **ฝัง CSS ลงในหน้า** ถ้ารวมกันไม่เกิน 20 KB เบราว์เซอร์จึงวาดหน้าได้โดยไม่ต้องไปโหลด CSS อีกรอบ
- **บีบอัดตอน build** ทั้ง Brotli และ gzip ที่ระดับสูงสุด
- **เก็บไว้หนึ่งปี** ในเบราว์เซอร์ เพราะแก้ไฟล์เมื่อไร ชื่อไฟล์ก็เปลี่ยนตาม

การรวมและย่อไฟล์เป็นงานของ [Vite](https://vite.dev)

CSS ที่ใช้ทั้งเว็บให้ import ในคอมโพเนนต์ที่ทุกหน้าใช้ เช่น `Header.svelte`

```svelte title="web/Header.svelte"
<script>
	import './app.css';
</script>

<header><a href="/">ร้านของฉัน</a></header>
```

ไฟล์ใน `public/` เช่น `public/favicon.ico` เปิดได้ที่ `/favicon.ico`

## เปลี่ยน HTML รอบหน้า

ถ้าต้องการ `lang` ไอคอน หรือฟอนต์ ให้เขียนโครงเอง ต้องมี `<!--head-->` แล้วตามด้วย `<!--body-->`

```html title="web/app.html"
<!doctype html>
<html lang="th">
	<head>
		<meta charset="utf-8" />
		<meta name="viewport" content="width=device-width, initial-scale=1" />
		<link rel="icon" href="/favicon.ico" />
		<!--head-->
	</head>
	<body>
		<!--body-->
	</body>
</html>
```

```js title="vite.config.js"
import { svelteIsr } from 'svelte-isr/vite';

export default svelteIsr({ template: 'web/app.html' });
```

## เปิดหน้าถัดไปให้ทันใจ

ใส่บรรทัดนี้ในโครง HTML แล้ว Chrome กับ Edge จะโหลดหน้าถัดไปรอไว้ตั้งแต่ผู้ใช้วางเมาส์บนลิงก์ เบราว์เซอร์อื่นข้ามไปเฉยๆ

```html
<script type="speculationrules">
	{ "prefetch": [{ "where": { "href_matches": "/*" }, "eagerness": "moderate" }] }
</script>
```

อย่าใช้ถ้ามีลิงก์ธรรมดาที่เปิดแล้วเกิดผล เช่น `/logout` เปลี่ยนลิงก์แบบนั้นเป็นฟอร์ม `POST` ก่อน

## กฎสองข้อของการเรนเดอร์บนเซิร์ฟเวอร์

**อย่าเก็บข้อมูลผู้ใช้ใน `<script module>`** ตัวแปรตรงนั้นมีชุดเดียวต่อเซิร์ฟเวอร์ ข้อมูลของคนหนึ่งอาจไปโผล่ที่อีกคน

**`window` และ `document` ไม่มีบนเซิร์ฟเวอร์** ใช้ใน `$effect` หรือในฟังก์ชันที่ผู้ใช้กด ซึ่งทำงานในเบราว์เซอร์เท่านั้น
