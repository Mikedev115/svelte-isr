# svelte-isr

หน้า Svelte ที่เสิร์ฟจาก Rust พร้อม ISR (เก็บหน้าไว้แจก แล้วทำหน้าใหม่เบื้องหลัง) รูป และวิดีโอ ไม่ใช้ SvelteKit และไม่ต้องมี Node บนเซิร์ฟเวอร์

*Serve Svelte pages from Rust, with ISR, image and video conversion built in. No SvelteKit, no Node at runtime. The documentation is in Thai.*

**[เริ่มต้นใช้งาน](docs/1-start.md)** · [Svelte ใน 10 นาที](docs/2-svelte.md) · [หน้าเว็บ](docs/3-pages.md) · [ISR](docs/4-isr.md) · [รูปและวิดีโอ](docs/5-media.md) · [ขึ้นเซิร์ฟเวอร์จริง](docs/6-deploy.md) · [ค่าทั้งหมด](docs/7-reference.md) · [แก้ปัญหา](docs/8-help.md)

```rust
let router = Router::new()
    .route("/", get(home))
    .route_layer(IsrLayer::new(isr))
    .nest_service("/assets", web.assets())
    .with_state(web);

async fn home(State(web): State<Web>) -> impl IntoResponse {
    let products = products_from_database().await;
    web.page("Home", &json!({ "products": products })).await.tag("products")
}
```

```svelte
<script>
	import { Image } from 'svelte-isr';
	let { products } = $props();
</script>

{#each products as product (product.id)}
	<Image image={product.photo} alt={product.name} />
{/each}
```

## ได้อะไรบ้าง

| ส่วน | ทำอะไร | feature |
|---|---|---|
| `Web` | เรนเดอร์ Svelte ในโปรแกรม Rust แยก CSS/JS ตามหน้า ฝัง CSS และบีบอัดให้ | `web` |
| `Isr` | เก็บหน้าไว้แจก อัปเดตเบื้องหลัง สั่งอัปเดตด้วยป้าย และยังเปิดได้ตอนฐานข้อมูลล่ม | `isr` |
| `Media` | HEIC, PNG, TIFF ฯลฯ เป็น WebP หลายขนาด วิดีโอเป็น MP4 ด้วย ffmpeg | `media` |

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
- ออกแบบมาสำหรับเซิร์ฟเวอร์เครื่องเดียว หน้าที่เก็บอยู่ในแรม
- `IsrLayer` ใช้กับหน้าที่ทุกคนเห็นเหมือนกันเท่านั้น [อ่านเหตุผล](docs/4-isr.md#อย่าใช้กับหน้าส่วนตัว)
- ใช้ `await` ในคอมโพเนนต์ไม่ได้ ดึงข้อมูลใน Rust แล้วส่งเป็น props
- คอมโพเนนต์ที่วนไม่รู้จบจะทำให้ตัวเรนเดอร์ค้างไปหนึ่งตัวจนกว่าจะเปิดโปรแกรมใหม่
- ยังไม่มีโหมดที่หน้าเว็บอัปเดตเองตอนบันทึกไฟล์

## ในรีโปนี้

| โฟลเดอร์ | |
|---|---|
| `src/`, `js/` | ไลบรารีฝั่ง Rust และฝั่ง Svelte |
| `demo/` | ตัวอย่างเต็ม: `npm install && npm run build && cargo run --release` |
| `docs/`, `site/` | เอกสาร และเว็บที่สร้างจากเอกสาร: `cd site && npm ci && npm run build` |
| `bench/` | การวัดทั้งหมด |

ทดสอบด้วย `cargo test` (ต้องมี ffmpeg)

## License

[MIT](LICENSE)
