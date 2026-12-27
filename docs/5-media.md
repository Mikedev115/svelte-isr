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

## เลือกว่าจะใช้แค่ไหน

ส่วนนี้**ปิดอยู่ตั้งแต่แรก** ถ้าไม่ใส่ `media` จะไม่มีการรับหรือแปลงไฟล์ และไม่ต้องลง ffmpeg ให้หลังบ้านเก็บรูปเองหรือใช้บริการฝากไฟล์ แล้วแสดงด้วย `<img>` ตามปกติ ส่วนอื่นของ `svelte-isr` ใช้ได้ครบ

เปิดแล้วยังปิดเฉพาะส่วนที่ไม่ต้องการได้

```js title="vite.config.js"
export default svelteIsr({ media: 'media', mediaOff: ['video'] });
```

| ใส่ใน `mediaOff` | ผล |
|---|---|
| `'video'` | รับเฉพาะรูป ส่งวิดีโอมาได้ 415 วิดีโอที่มีอยู่แล้วยังเล่นได้ |
| `'av1'` | วิดีโอมีแค่ H.264 ไฟล์ใหญ่กว่า แต่ใช้ซีพียูน้อยลง |
| `'avif'` | รูปถ่ายมีแค่ WebP ไฟล์ใหญ่กว่า แต่ไม่มีงานเบื้องหลัง |

บนเซิร์ฟเวอร์เปลี่ยนได้ด้วย `MEDIA_OFF=video,avif` แล้วเปิดโปรแกรมใหม่ ไม่ต้อง build

## รับไฟล์

หลังบ้านรับไฟล์จากผู้ใช้ตามปกติ ตรวจ login แล้วส่งต่อให้ `svelte-isr` แปลง

```text
@app.post("/admin/photo")
def set_photo(user: User, photo: UploadFile):
    saved = httpx.post(
        "http://127.0.0.1:3000/_isr/media",
        content=photo.file,
        headers={"Authorization": f"Bearer {os.environ['SVELTE_ISR_TOKEN']}"},
        timeout=60,
    )
    if saved.status_code != 200:
        raise HTTPException(saved.status_code)   # เช่น 503 ตอนคิวยาว
    save_to_database(saved.json()["media"])   # "media:cc02f8ca188b167c775a7101b5d767d1"
```

```text
request, _ := http.NewRequest("POST", "http://127.0.0.1:3000/_isr/media", file)
request.Header.Set("Authorization", "Bearer "+os.Getenv("SVELTE_ISR_TOKEN"))
response, err := http.DefaultClient.Do(request)
```

เนื้อคำขอคือตัวไฟล์ล้วนๆ ไม่ต้องห่อ ไฟล์เดียวกันได้รหัสเดิมเสมอและแปลงครั้งเดียว ลบด้วย `DELETE /_isr/media/{รหัส}`

## คิวตอนคนอัปโหลดพร้อมกัน

แปลงบนเซิร์ฟเวอร์ โดยมีคิวคั่นไม่ให้งานแปลงกินแรมจนเว็บล่ม

| งาน | ทำพร้อมกัน | ผู้ใช้รอไหม |
|---|---|---|
| รูปเป็น WebP | 2 รูป (`MEDIA_JOBS`) | รอ แล้วใช้ได้เลย |
| ตรวจวิดีโอและทำภาพปก | 1 เรื่อง | รอ |
| วิดีโอเป็น H.264 และ AV1 | 1 เรื่อง | ไม่ ทำเบื้องหลัง |
| รูปถ่ายเป็น AVIF | 1 รูป | ไม่ ทำเบื้องหลัง |

ภาพปกมีคิวแยก คนที่เพิ่งอัปโหลดจึงไม่ต้องรอวิดีโอยาวของคนอื่นแปลงเสร็จ

ใครรอคิวเกิน 30 วินาที (`MEDIA_WAIT`) ได้ **503** พร้อม `Retry-After` ไฟล์ไม่ได้เสีย ส่งใหม่ได้ ให้หลังบ้านส่งรหัสนี้ต่อไปถึงหน้าเว็บ และตั้ง timeout ของหลังบ้านให้นานกว่า `MEDIA_WAIT` อย่างน้อยครึ่งนาที

เราลองส่งคลิป 4K HDR พร้อมกัน 20 เรื่อง บนเครื่อง 4 คอร์ แรม 2 GB สองรอบ ผ่านรอบละ 17 เรื่อง อีก 3 เรื่องได้ 503 และไม่มีโปรเซสไหนถูกปิดเพราะแรมหมด ก่อนมีคิวผ่านแค่ 0 และ 4 เรื่อง ต้องใช้แรมเท่าไรดูที่[ขึ้นเซิร์ฟเวอร์จริง](6-deploy.md)

### ให้ผู้ใช้ไม่รู้สึกว่าช้า

โชว์รูปจากเครื่องของเขาทันที แล้วบอกว่าส่งไปถึงไหนแล้ว

```svelte title="web/Upload.svelte"
<script>
	let preview = $state('');
	let percent = $state(0);
	let message = $state('');

	function show(event) {
		URL.revokeObjectURL(preview);
		const file = event.target.files[0];
		preview = file ? URL.createObjectURL(file) : '';
	}

	function send(event) {
		event.preventDefault();
		const form = event.currentTarget;
		const request = new XMLHttpRequest(); // fetch ไม่บอกความคืบหน้า
		request.upload.onprogress = ({ loaded, total }) => {
			percent = Math.round((loaded / total) * 100);
			message = percent < 100 ? `ส่งแล้ว ${percent}%` : 'กำลังเตรียมไฟล์…';
		};
		request.onload = () => {
			if (request.status < 400) message = 'เสร็จแล้ว';
			else if (request.status === 503) message = 'ตอนนี้คนอัปโหลดเยอะ รอสักครู่แล้วกดส่งอีกครั้ง';
			else message = 'ใช้ไฟล์นี้ไม่ได้';
		};
		request.onerror = () => (message = 'เน็ตหลุด กดส่งอีกครั้ง');
		request.open('POST', form.action);
		request.send(new FormData(form));
	}
</script>

<form method="post" action="/admin/photo" enctype="multipart/form-data" onsubmit={send}>
	<input type="file" name="photo" accept="image/*,.heic" required onchange={show} />
	{#if preview}<img src={preview} alt="" width="160" />{/if}
	<button>อัปโหลด</button>
	<p role="status">{message}</p>
</form>
```

ในหน้าที่ใช้ island ให้ import แบบ `?island` เบราว์เซอร์นอกจาก Safari เปิดรูป HEIC ดูก่อนไม่ได้ แต่อัปโหลดได้ปกติ

### ทำไมไม่แปลงในเครื่องของผู้ใช้

ใครก็ส่งไฟล์ตรงเข้าเซิร์ฟเวอร์โดยไม่ผ่านหน้าเว็บได้ เซิร์ฟเวอร์จึงต้องเปิดตรวจเองอยู่ดี ส่วนวิดีโอ เบราว์เซอร์ยังแปลงได้ไม่ครบทุกตัว กินแบตมือถือ และงานหายเมื่อปิดแท็บ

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

ที่เหลือ เช่น `class` หรือ `style` ใส่ได้เหมือน `<img>` รูปถ่ายจะอยู่ใน `<picture>` อีกชั้น ถ้าเขียน CSS แบบ `a > img` ให้เปลี่ยนเป็น `a img`

## รูปนามสกุลไหนได้บ้าง

| ไฟล์ | |
|---|---|
| JPG, PNG, WebP, BMP, TIFF | ได้ |
| HEIC จาก iPhone และ HIF จากกล้อง | ได้ รวมสี 10 บิต |
| GIF เคลื่อนไหว, AVIF | ได้ เมื่อลง ffmpeg |
| SVG | ไม่รับ เพราะซ่อนสคริปต์อันตรายได้ |

ดูจากเนื้อไฟล์ ไม่ใช่นามสกุล ทุกรูปกลายเป็น WebP หลายขนาด ตั้งแต่กว้าง 320 ถึง 2560 px และใช้ได้ทันทีที่อัปโหลดเสร็จ

รูปถ่ายได้ **AVIF** เพิ่มเบื้องหลัง เล็กกว่า WebP ราว 40% ที่คุณภาพเท่ากัน เบราว์เซอร์ที่อ่านได้จะเลือกเอง ระหว่างที่ยังทำไม่เสร็จก็เห็น WebP ไปก่อน รูปใหญ่ใช้เวลาราวครึ่งนาทีต่อรูป ทำทีละรูป และปิดโปรแกรมกลางคันก็ไม่เป็นไร โลโก้ ภาพหน้าจอ และภาพเคลื่อนไหวเป็น WebP เหมือนเดิม เพราะ AVIF ไม่ช่วย

หน้าร้านที่มีรูปสินค้า 12 รูป บนเน็ตมือถือช้า ภาพใหญ่สุดขึ้นจอใน 924 ms จากเดิม 1,228 ms ที่มีแค่ WebP และเร็วกว่าร้านเดียวกันบน SvelteKit ที่ 1,256 ms [วัดอย่างไร](https://github.com/Mikedev115/svelte-isr/blob/main/bench/README.md)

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
- หน้าที่เปิดค้างไว้ไม่เปลี่ยนเองเมื่อวิดีโอแปลงเสร็จ ต้องโหลดใหม่
- ต้นฉบับเก็บไว้ด้วย จึงใช้ดิสก์มากกว่าไฟล์ที่อัปโหลด และยังไม่มีเพดานพื้นที่รวม
- แปลงทีละเรื่อง คลิป 720p ยาว 5 วินาทีเริ่มดูได้ใน 2–3 วินาทีบนเครื่อง 4 คอร์
- **หน้าอัปโหลดต้องมีระบบ login** ไม่อย่างนั้นใครก็ใช้ซีพียูและพื้นที่ของคุณได้
