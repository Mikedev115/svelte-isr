---
title: รูปและวิดีโอ
summary: รับไฟล์อะไรก็ได้ ส่งไฟล์เล็กที่เปิดได้ทุกเครื่อง
---

## เปิดใช้

บอกโฟลเดอร์ที่จะเก็บไฟล์ แล้วตั้งรหัสลับ `SVELTE_ISR_TOKEN` ค่าเดียวกันให้ทั้ง `svelte-isr` และหลังบ้าน

```js title="vite.config.js"
import { svelteIsr } from 'svelte-isr/vite';

export default svelteIsr({ media: 'media' });
```

## รับไฟล์

หลังบ้านรับไฟล์จากผู้ใช้ตามปกติ ตรวจ login แล้วส่งต่อให้ `svelte-isr` แปลง

```python
@app.post("/admin/photo")
def set_photo(user: User, photo: UploadFile):
    saved = httpx.post(
        "http://127.0.0.1:3000/_isr/media",
        content=photo.file,
        headers={"Authorization": f"Bearer {os.environ['SVELTE_ISR_TOKEN']}"},
        timeout=60,
    )
    saved.raise_for_status()
    save_to_database(saved.json()["media"])   # "media:cc02f8ca188b167c775a7101b5d767d1"
```

```go
request, _ := http.NewRequest("POST", "http://127.0.0.1:3000/_isr/media", file)
request.Header.Set("Authorization", "Bearer "+os.Getenv("SVELTE_ISR_TOKEN"))
response, err := http.DefaultClient.Do(request)
```

เนื้อคำขอคือตัวไฟล์ล้วนๆ ไม่ต้องห่อ ไฟล์เดียวกันได้รหัสเดิมเสมอและแปลงครั้งเดียว ลบด้วย `DELETE /_isr/media/{รหัส}`

## แสดงผล

ใส่ข้อความ `media:...` ไว้ตรงไหนของ JSON ก็ได้

```json
{ "product": { "name": "ลาเต้", "photo": "media:cc02f8ca188b167c775a7101b5d767d1" } }
```

พอถึงหน้า Svelte ข้อความนั้นกลายเป็นข้อมูลรูปครบชุดให้ `<Image>` ใช้ หรือเป็น `null` ถ้ารูปถูกลบไปแล้ว

```svelte title="web/pages/Product.svelte"
<script>
	import { Image } from 'svelte-isr';
	let { product } = $props();
</script>

<Image image={product.photo} alt="ลาเต้ร้อนในถ้วยขาว" sizes="(min-width: 800px) 50vw, 100vw" priority />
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

หน้าที่เก็บไว้อัปเดตเองเมื่อแปลงเสร็จ ปิดโปรแกรมกลางคันก็ไม่เป็นไร เปิดใหม่แล้วแปลงต่อ

## เรื่องที่จัดการให้แล้ว

- รูปและวิดีโอตะแคงจากมือถือถูกหมุนให้ตรง
- สีของ iPhone ไม่ซีด วิดีโอ HDR ไม่เทา
- พิกัดสถานที่ในไฟล์ไม่หลุดไปบนเว็บ ต้นฉบับเก็บไว้แต่ไม่เปิดให้โหลด
- ไฟล์ปลอมที่หลอกให้ ffmpeg อ่านไฟล์อื่นในเครื่อง และรูปเล็กที่คลายออกมาหลายกิกะไบต์ ถูกปฏิเสธ

## ข้อจำกัด

- วิดีโอยาวสุด 10 นาที และย่อไม่เกิน 1080p
- ยังไม่ปรับความชัดตามความเร็วเน็ต หนังหรือคอร์สยาวๆ ใช้บริการสตรีมโดยเฉพาะจะเหมาะกว่า
- แปลงทีละเรื่อง คลิป 720p ยาว 5 วินาทีเริ่มดูได้ใน 2–3 วินาทีบนเครื่อง 4 คอร์
- **หน้าอัปโหลดต้องมีระบบ login** ไม่อย่างนั้นใครก็ใช้ซีพียูและพื้นที่ของคุณได้
