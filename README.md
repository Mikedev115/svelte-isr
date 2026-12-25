# svelte-box

ทุกอย่างที่ Svelte ต้องมีรอบตัว รวมในไลบรารี Rust ตัวเดียว ไม่ใช้ SvelteKit และไม่ต้องมี Node ตอนรัน

| ส่วน | ทำอะไร | ชื่อ feature |
|---|---|---|
| `Web` | เรนเดอร์หน้า Svelte จาก Rust ต่อ CSS/JS และข้อมูลให้เอง | `web` |
| `Isr` | เก็บหน้าไว้ แล้วอัปเดตเบื้องหลัง | `isr` |
| `Media` | รูปทุกนามสกุลเป็น WebP, วิดีโอทุกนามสกุลเป็น MP4 | `media` |

เปิดมาครบทุกส่วน ถ้าอยากได้บางส่วน:

```toml
svelte-box = { path = "../svelte-box", default-features = false, features = ["media"] }
```

## ฝั่ง Rust

```rust
use svelte_box::{Isr, IsrLayer, Media, Web, media};

let isr = Isr::default();
let web = Web::load("dist")?;

// วิดีโอแปลงเสร็จเมื่อไร หน้าที่ใช้วิดีโอนั้นอัปเดตเอง
let pages = isr.clone();
let config = media::Config::new("media").on_change(move |tag| pages.revalidate_tag(tag));
let media = Media::with_config(config).await?;

let asset = media.save(upload).await?;       // จากฟอร์มอัปโหลด
let asset = media.save_file("cat.heic").await?; // จากไฟล์ในเครื่อง
asset.id();                                  // เก็บค่านี้ในฐานข้อมูล
let asset = media.get(id).await?;            // เรียกกลับมาใช้

web.page("Home", &json!({ "photo": asset })).await.tag("home").tag(asset.tag());

isr.revalidate_tag("home"); // คนถัดไปเห็นของเก่าทันที ของใหม่ตามมา (บทความ, รายการ)
isr.expire_tag("home");     // คนถัดไปรอของใหม่ ไม่มีทางเห็นของเก่า (ราคา, ของที่ลบ)
```

## ฝั่ง Svelte

```svelte
<script>
	import { Image, Video } from 'svelte-box';
	let { photo, clip } = $props();
</script>

<Image image={photo} alt="แมวบนโซฟา" />
<Video video={clip}>
	{#snippet processing()}กำลังแปลงวิดีโอ…{/snippet}
</Video>
```

ใส่ `priority` ให้รูปใหญ่บนสุดของหน้า รูปอื่นจะโหลดเมื่อเลื่อนถึง

## ต้องติดตั้ง

- **ffmpeg** สำหรับวิดีโอ, GIF เคลื่อนไหว และ AVIF (`apt install ffmpeg`) รูปแบบอื่นรวมถึง HEIC ไม่ต้องใช้
- **Node** เฉพาะตอน build หน้าเว็บ

## ข้อควรระวัง

- `IsrLayer` ใช้กับหน้าที่ทุกคนเห็นเหมือนกันเท่านั้น มันตัด cookie, `Authorization` และ query ที่ไม่ได้ระบุไว้ออกก่อนเรนเดอร์
  แต่**ไม่ตัด request extension** (ข้อมูลที่ middleware แนบมา) อย่าอ่านข้อมูลผู้ใช้จากตรงนั้น
- อย่าเก็บข้อมูลผู้ใช้ในตัวแปรระดับ `<script module>` เพราะทุกคนใช้ตัวแปรเดียวกันบนเซิร์ฟเวอร์
- หน้าที่ ISR เก็บอยู่ในแรม และโฟลเดอร์ media ใช้ได้ทีละโปรเซส จึงเหมาะกับเซิร์ฟเวอร์เครื่องเดียว
- `await` ในคอมโพเนนต์ยังใช้ตอนเรนเดอร์บนเซิร์ฟเวอร์ไม่ได้ ให้โหลดข้อมูลใน Rust แล้วส่งเป็น props
- คอมโพเนนต์ที่วนไม่รู้จบจะทำให้ตัวเรนเดอร์ค้างไปหนึ่งตัวจนกว่าจะเริ่มโปรแกรมใหม่
- ไฟล์ต้นฉบับเก็บไว้แต่ไม่เปิดให้ดาวน์โหลด เพราะมือถือใส่พิกัดสถานที่ไว้ในรูป
- ไม่รับ SVG เพราะฝังสคริปต์อันตรายได้
- บน Linux ให้ตั้ง `MALLOC_ARENA_MAX=2` ก่อนรัน: ตอนอัปรูป 12 ล้านพิกเซล 4 รูปพร้อมกัน แรมสูงสุดลดจาก 812 เหลือ 402 MB

## ลองใช้

```sh
cd demo
npm install && npm run build
MALLOC_ARENA_MAX=2 cargo run --release   # http://127.0.0.1:3000
```

ทดสอบ: `cargo test` (ต้องมี ffmpeg)
