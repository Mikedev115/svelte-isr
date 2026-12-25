---
title: รูปและวิดีโอ
summary: รับไฟล์อะไรก็ได้ ส่งไฟล์เล็กที่เปิดได้ทุกเครื่อง
---

## รับไฟล์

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

ไฟล์เดียวกันได้ `id` เดิมเสมอและแปลงครั้งเดียว เรียกซ้ำตอนเปิดโปรแกรมทุกครั้งได้

## แสดงผล

```rust
let photo = media.get(&id).await?;
web.page("Product", &json!({ "photo": photo })).await.tag(photo.tag())
```

```svelte title="web/pages/Product.svelte"
<script>
	import { Image } from 'svelte-isr';
	let { photo } = $props();
</script>

<Image image={photo} alt="ลาเต้ร้อนในถ้วยขาว" sizes="(min-width: 800px) 50vw, 100vw" priority />
```

| ใส่ | เมื่อ |
|---|---|
| `alt` | เสมอ บอกว่ารูปคืออะไร หรือใส่ `alt=""` ถ้าเป็นแค่ของตกแต่ง |
| `sizes` | รูปไม่ได้กว้างเต็มจอ บอกว่ากว้างเท่าไร จะได้โหลดไฟล์พอดี |
| `priority` | รูปใหญ่บนสุดของหน้า รูปอื่นรอโหลดเมื่อเลื่อนใกล้ถึง |

ที่เหลือ เช่น `class` หรือ `style` ใส่ได้เหมือน `<img>`

## รูปนามสกุลไหนได้บ้าง

| ไฟล์ | |
|---|---|
| JPG, PNG, WebP, BMP, TIFF | ได้ |
| HEIC จาก iPhone และ HIF จากกล้อง | ได้ รวมสี 10 บิต |
| GIF เคลื่อนไหว, AVIF | ได้ เมื่อลง ffmpeg |
| SVG | ไม่รับ เพราะซ่อนสคริปต์อันตรายได้ |

ดูจากเนื้อไฟล์ ไม่ใช่นามสกุล ทุกรูปกลายเป็น WebP หลายขนาด ตั้งแต่กว้าง 320 ถึง 2560 px

รูปถ่ายกาแฟบนหน้าแรกเดิมเป็น PNG 467 KB ที่กว้าง 320 px เหลือราว 12 KB

## วิดีโอ

```svelte
<script>
	import { Video } from 'svelte-isr';
	let { clip } = $props();
</script>

<Video video={clip}>
	{#snippet processing()}<p>กำลังแปลงวิดีโอ…</p>{/snippet}
	{#snippet failed()}<p>แปลงวิดีโอนี้ไม่ได้</p>{/snippet}
</Video>
```

`media.save` ตอบกลับทันทีที่ได้ภาพปก แล้วแปลงต่อเบื้องหลังสองรอบ

1. **H.264** เปิดได้ทุกเครื่อง เสร็จก่อนเพื่อให้ดูได้เร็ว
2. **AV1** เล็กกว่า H.264 ราว 40% ในคลิปที่เราวัด เบราว์เซอร์ที่เล่นได้จะเลือกตัวนี้เอง

ให้หน้าเว็บอัปเดตเองเมื่อแปลงเสร็จ

```rust
let pages = isr.clone();
let config = media::Config::new("media").on_change(move |tag| pages.revalidate_tag(tag));
let media = Media::with_config(config).await?;
```

แล้วอย่าลืมติด `.tag(clip.tag())` ให้หน้าที่ใช้วิดีโอนั้น ปิดโปรแกรมกลางคันก็ไม่เป็นไร เปิดใหม่แล้วแปลงต่อ

## เรื่องที่จัดการให้แล้ว

- รูปและวิดีโอตะแคงจากมือถือถูกหมุนให้ตรง
- สีของ iPhone ไม่ซีด วิดีโอ HDR ไม่เทา
- พิกัดสถานที่ในไฟล์ไม่หลุดไปบนเว็บ ต้นฉบับเก็บไว้แต่ไม่เปิดให้โหลด
- ไฟล์ปลอมที่หลอกให้ ffmpeg อ่านไฟล์อื่นในเครื่อง และรูปเล็กที่คลายออกมาหลายกิกะไบต์ ถูกปฏิเสธ

## ข้อจำกัด

- วิดีโอยาวสุด 10 นาที ([ปรับได้](7-reference.md)) และย่อไม่เกิน 1080p
- ยังไม่ปรับความชัดตามความเร็วเน็ต หนังหรือคอร์สยาวๆ ใช้บริการสตรีมโดยเฉพาะจะเหมาะกว่า
- แปลงทีละเรื่อง คลิป 720p ยาว 5 วินาทีเริ่มดูได้ใน 2–3 วินาทีบนเครื่อง 4 คอร์
- **หน้าอัปโหลดต้องมีระบบ login** ไม่อย่างนั้นใครก็ใช้ซีพียูและพื้นที่ของคุณได้
