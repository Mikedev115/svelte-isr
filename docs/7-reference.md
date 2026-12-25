---
title: ค่าทั้งหมด
summary: ทุกฟังก์ชันและค่าที่ปรับได้
---

## เลือกเฉพาะที่ใช้

```toml
svelte-isr = { git = "https://github.com/Mikedev115/svelte-isr", default-features = false, features = ["isr", "media"] }
```

| feature | ได้อะไร |
|---|---|
| `web` | เรนเดอร์ Svelte ต้องเลือก `quickjs` หรือ `v8` ด้วย |
| `isr` | เก็บหน้าไว้และอัปเดตเบื้องหลัง |
| `media` | รูปและวิดีโอ |
| `quickjs` | ตัวรัน JavaScript ขนาดเล็ก เป็นค่าเริ่มต้น |
| `v8` | ตัวรันแบบเดียวกับ Chrome ยังไม่ได้ทดสอบ |

## Web

| ฟังก์ชัน | ทำอะไร |
|---|---|
| `Web::load("dist")` | เปิดตัวเรนเดอร์หนึ่งตัวต่อคอร์ |
| `Web::with_engines("dist", 2)` | กำหนดจำนวนตัวเรนเดอร์เอง |
| `.template(html)` | เปลี่ยน HTML รอบหน้า |
| `.assets()` | เสิร์ฟไฟล์ CSS และ JavaScript |
| `.page(name, &props).await` | เรนเดอร์หน้า ถ้าพังจะบันทึก log และตอบ 500 |

ค่าที่ได้จาก `.page` ปรับต่อได้

| ฟังก์ชัน | ทำอะไร |
|---|---|
| `.tag("x")` | ติดป้าย ใส่ได้หลายอัน |
| `.revalidate(60)` | สดใหม่กี่วินาที `0` คือไม่เก็บ |
| `.on_demand()` | อยู่จนกว่าจะสั่ง |
| `.status(code)` | เปลี่ยนรหัสตอบกลับ |

## isr::Config

```rust
let isr = Isr::new(isr::Config {
    revalidate: Duration::from_secs(300),
    ..Default::default()
});
```

| ค่า | เริ่มต้น | ความหมาย |
|---|---|---|
| `revalidate` | 60 วินาที | หน้าสดได้นานแค่ไหน |
| `max_stale` | 1 วัน | เก่าเกินนี้แล้วให้คนรอหน้าใหม่ `None` คือไม่จำกัด |
| `retry_after_error` | 5 วินาที | พักก่อนลองใหม่เมื่อเรนเดอร์พัง |
| `render_timeout` | 30 วินาที | เรนเดอร์นานเกินนี้นับว่าพัง |
| `max_bytes` | 64 MiB | แรมสำหรับเก็บหน้า |
| `max_background_renders` | 8 | สร้างหน้าใหม่เบื้องหลังพร้อมกันกี่หน้า |
| `compress` | `true` | บีบอัดหน้าไว้ครั้งเดียวตอนเรนเดอร์ |

## IsrLayer

| ฟังก์ชัน | ทำอะไร |
|---|---|
| `IsrLayer::new(isr)` | เก็บทุก `GET` ใน route ที่ใส่ |
| `.query(["page"])` | query ที่เปลี่ยนหน้า ตัวอื่นถูกตัดทิ้ง |
| `.headers([ACCEPT_LANGUAGE])` | header ที่เปลี่ยนหน้า ตัวอื่นถูกตัดทิ้ง |
| `.bypass(\|request\| ...)` | request ที่ไม่ผ่านที่เก็บ |
| `.max_page_bytes(n)` | หน้าใหญ่เกินนี้นับว่าพัง เริ่มต้น 8 MiB |

## media::Config

```rust
let mut config = media::Config::new("media");
config.max_video_seconds = 120.0;
let media = Media::with_config(config).await?;
```

| ค่า | เริ่มต้น | ความหมาย |
|---|---|---|
| `url` | `/media` | ต้องตรงกับที่ใส่ใน `nest_service` |
| `max_bytes` | 512 MiB | ขนาดไฟล์อัปโหลด (รูปไม่เกิน 128 MiB) |
| `max_pixels` | 64 ล้าน | รูปใหญ่เกินนี้ถูกปฏิเสธก่อนเปิด |
| `image_quality` | 75 | คุณภาพ WebP 0–100 |
| `image_widths` | 320 ถึง 2560 | ความกว้างที่จะทำ |
| `max_video_seconds` | 600 | ความยาววิดีโอ |
| `av1` | `true` | ทำ AV1 เพิ่ม ปิดได้ถ้าเครื่องเล็ก |
| `.on_change(f)` | ไม่มี | เรียกเมื่อวิดีโอเปลี่ยนสถานะ |

## Media

| ฟังก์ชัน | ทำอะไร |
|---|---|
| `.save(stream).await` | เก็บไฟล์ที่กำลังอัปโหลด |
| `.save_file(path).await` | เก็บไฟล์ในเครื่อง |
| `.get(id).await` | ข้อมูลสำหรับส่งให้ `<Image>` หรือ `<Video>` |
| `.delete(id).await` | ลบทั้งต้นฉบับและไฟล์ที่แปลงแล้ว |
| `.service()` | เสิร์ฟไฟล์ |

ข้อผิดพลาดมี `.status()` ให้ใช้ตอบกลับ

| `media::Error` | รหัส | แปลว่า |
|---|---|---|
| `Unsupported` | 415 | ไม่ใช่รูปหรือวิดีโอที่รองรับ |
| `TooLarge` | 413 | ใหญ่หรือยาวเกิน |
| `Broken` | 422 | ไฟล์เสีย |
| `NotFound` | 404 | ไม่มี id นี้ |
| `NoFfmpeg`, `Io` | 500 | เซิร์ฟเวอร์ยังไม่พร้อม |

## ลองแปลงไฟล์จากคอมมานด์ไลน์

```sh
git clone https://github.com/Mikedev115/svelte-isr && cd svelte-isr
cargo run --release --example convert -- out photo.heic clip.mov
```
