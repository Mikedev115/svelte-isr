# svelte-isr

หน้าบ้านเป็น Svelte หลังบ้านเป็นภาษาอะไรก็ได้ `svelte-isr` เรนเดอร์หน้า ทำ ISR (เก็บหน้าไว้แจก แล้วทำหน้าใหม่เบื้องหลัง) และแปลงรูปกับวิดีโอให้ หลังบ้านทำแค่ตอบ JSON

*Svelte pages for a backend in any language. Your backend answers with JSON and an `X-Svelte-Page` header; svelte-isr renders the page, keeps it (ISR), and converts images and video. The documentation is in Thai.*

**[เริ่มต้นใช้งาน](docs/1-start.md)** · [Svelte ใน 10 นาที](docs/2-svelte.md) · [หน้าเว็บ](docs/3-pages.md) · [ISR](docs/4-isr.md) · [รูปและวิดีโอ](docs/5-media.md) · [ขึ้นเซิร์ฟเวอร์จริง](docs/6-deploy.md) · [ค่าทั้งหมด](docs/7-reference.md) · [แก้ปัญหา](docs/8-help.md) · [ฝังใน Rust](docs/9-rust.md)

## หลังบ้านพูดแค่นี้

```http
HTTP/1.1 200 OK
Content-Type: application/json
X-Svelte-Page: Home
X-Isr-Tags: products

{ "products": [{ "id": 1, "name": "กาแฟ", "price": 60 }] }
```

ไม่ต้องลงไลบรารีในหลังบ้าน [ร้านเดียวกันด้วย Go, Python และ Rust](backends/) ใช้หน้าบ้านชุดเดียวกัน และผ่านเทสต์ชุดเดียวกัน

```svelte
<script>
	let { products } = $props();
</script>

{#each products as product (product.id)}
	<p>{product.name} {product.price} บาท</p>
{/each}
```

ข้อมูลเปลี่ยนเมื่อไร ตอบ `X-Isr-Expire: products` ทุกหน้าที่ใช้สินค้าก็ใหม่ทันที

## ได้อะไรบ้าง

- **`svelte-isr dev`** บันทึกไฟล์แล้วหน้าเว็บเปลี่ยนทันที
- **ISR** คนแห่มาร้อยคน ถามหลังบ้านครั้งเดียว และหน้าเว็บยังเปิดได้ตอนหลังบ้านล่ม
- **CSS/JS** แยกตามหน้า ฝัง CSS เล็กๆ และบีบอัดตั้งแต่ตอน build
- **รูปและวิดีโอ** HEIC, PNG, TIFF ฯลฯ เป็น WebP หลายขนาด วิดีโอเป็น MP4 ด้วย ffmpeg
- **ส่งต่ออย่างอื่นตามเดิม** API, ฟอร์ม, cookie, redirect, WebSocket

เซิร์ฟเวอร์เป็นโปรแกรมไฟล์เดียว ข้างในเขียนด้วย Rust แต่คุณไม่ต้องรู้หรือลง Rust

## ตัวเลข

ร้านค้า 12 สินค้าหน้าเดียวกัน บนเครื่อง 4 คอร์ [วิธีวัดและข้อควรระวัง](bench/README.md)

| | svelte-isr | Next.js 16 | SvelteKit 3 |
|---|---|---|---|
| ภาพใหญ่สุดขึ้นจอ (เน็ตมือถือช้า) | **1,116 ms** | 1,524 ms | 1,172 ms |
| ปุ่มกดได้ | 806 ms | 2,203 ms | **632 ms** |
| JavaScript | **17 KB** | 145 KB | 38 KB |
| รวมทั้งหน้า | 327 KB | 453 KB | **266 KB** |
| ครั้ง/วินาที ต่อ 1 คอร์ | **32,201** | 1,049 | 437 |

SvelteKit ไม่มี ISR ในตัวเมื่อรันบนเซิร์ฟเวอร์เอง จึงเรนเดอร์ทุกครั้ง

## ควรรู้ก่อนใช้

- รุ่น 0.1 ยังไม่มีเว็บใหญ่ใช้จริง
- `svelte-isr` รันได้ตัวเดียว หน้าที่เก็บอยู่ในแรม ส่วนหลังบ้านมีกี่ตัวก็ได้
- เก็บไว้แจกได้เฉพาะหน้าที่ทุกคนเห็นเหมือนกัน หลังบ้านจะไม่ได้รับ cookie ในหน้าเหล่านั้น
- ใช้ `await` ในคอมโพเนนต์ไม่ได้ ดึงข้อมูลในหลังบ้านแล้วส่งมา
- เปลี่ยนหน้าด้วยการโหลดหน้าใหม่ตามปกติ ไม่ใช่แบบแอปหน้าเดียว (SPA)
- คอมโพเนนต์ที่วนไม่รู้จบจะทำให้ตัวเรนเดอร์ค้างไปหนึ่งตัวจนกว่าจะเปิดโปรแกรมใหม่

## ในรีโปนี้

| โฟลเดอร์ | |
|---|---|
| `js/` | ส่วนที่ใช้ในโปรเจกต์ Svelte: คำสั่ง, `<Image>`, `<Video>` |
| `src/` | โปรแกรมเซิร์ฟเวอร์ และไลบรารี Rust ที่มันใช้ |
| `backends/` | ร้านเดียวกันด้วย Go, Python และ Rust พร้อมเทสต์ |
| `demo/` | ตัวอย่างแบบฝังใน Rust: `npm install && npm run build && cargo run --release` |
| `docs/`, `site/` | เอกสาร และเว็บที่สร้างจากเอกสาร: `cd site && npm ci && npm run build` |
| `bench/` | การวัดทั้งหมด |

ทดสอบด้วย `cargo test --features server` (ต้องมี ffmpeg)

**ออกรุ่นใหม่:** แก้เลขรุ่นใน `package.json` และ `Cargo.toml` ให้ตรงกัน รัน `cargo check` เพื่ออัปเดต `Cargo.lock` แล้ว push ขึ้น `main` ถ้าเทสต์ผ่านครบทุกระบบ GitHub จะสร้าง tag และ release ให้เอง

## License

[MIT](LICENSE)
