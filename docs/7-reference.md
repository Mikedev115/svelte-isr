---
title: ค่าทั้งหมด
summary: ทุก header คำสั่ง และค่าที่ปรับได้
---

## header ที่หลังบ้านตอบ

ทุกตัวถูกเอาออกก่อนถึงเบราว์เซอร์

| header | ทำอะไร |
|---|---|
| `X-Svelte-Page: Home` | เรนเดอร์ `web/pages/Home.svelte` ด้วย JSON ในคำตอบนี้ |
| `X-Isr-Tags: a, b` | ติดป้ายให้หน้าที่เก็บไว้ |
| `X-Isr-Revalidate: 300` | หน้าสดกี่วินาที หรือ `never` หรือ `0` คือไม่เก็บ |
| `X-Isr-Expire: a, b` | ข้อมูลของป้ายนี้เปลี่ยน คนถัดไปรอของใหม่ |
| `X-Isr-Refresh: a, b` | ข้อมูลของป้ายนี้เปลี่ยน คนถัดไปเห็นของเก่าไปก่อน |

`Content-Language: th` ที่หลังบ้านตอบ กลายเป็น `<html lang="th">` ของหน้านั้นด้วย

`X-Isr-Expire` และ `X-Isr-Refresh` ใช้ได้กับคำตอบทุกแบบ ยกเว้นหน้าที่อยู่ใน `cache`

JSON ใหญ่ได้ไม่เกิน 8 MiB

## สิ่งที่หลังบ้านได้รับ

| | หน้าทั่วไป | หน้าใน `cache` |
|---|---|---|
| path | ครบ | ครบ |
| query | ครบ | เฉพาะที่ระบุใน `query` |
| cookie, `Authorization` และ header อื่น | ครบ | เฉพาะที่ระบุใน `headers` |
| `X-Forwarded-For`, `-Proto`, `-Host` | มี | ไม่มี |
| `Host` | ที่ผู้ใช้เปิด | ที่อยู่ของหลังบ้าน |

Django ต้องใส่ทั้งโดเมนจริงและ `127.0.0.1` ใน `ALLOWED_HOSTS`

## svelteIsr({ ... }) ใน vite.config.js

| ค่า | เริ่มต้น | ความหมาย |
|---|---|---|
| `backend` | `http://127.0.0.1:8080` | ที่อยู่หลังบ้าน |
| `cache` | `[]` | หน้าที่เก็บไว้แจก เช่น `/product/{id}` |
| `query` | `[]` | query ที่เปลี่ยนหน้าใน `cache` |
| `headers` | `[]` | header ที่เปลี่ยนหน้าใน `cache` |
| `media` | ปิด | โฟลเดอร์รูปและวิดีโอ |
| `mediaOff` | `[]` | [ปิดเฉพาะส่วน](5-media.md) `'video'`, `'avif'` หรือ `'av1'` |
| `cacheDir` | ปิด | โฟลเดอร์สำรองของหน้าที่เก็บไว้ [ใช้ตอนหลังบ้านล่ม](4-isr.md) |
| `locales` | ที่เจอในโค้ด | ภาษาของ `toLocaleString` บนเซิร์ฟเวอร์ |
| `template` | โครงเปล่า | ไฟล์ HTML รอบหน้า |
| `pages` | `web/pages` | โฟลเดอร์ของหน้า |
| `svelte` | `{}` | ค่าของ [vite-plugin-svelte](https://github.com/sveltejs/vite-plugin-svelte/blob/main/docs/config.md) |
| `vite` | `{}` | ค่าอื่นของ [Vite](https://vite.dev/config/) |

## ในคอมโพเนนต์

| | ทำอะไร |
|---|---|
| `export const islands = true` ใน `<script module>` ของหน้า | [เบราว์เซอร์โหลดเฉพาะโค้ดของ island](3-pages.md) |
| `import X from './X.svelte?island'` | ส่วนที่กดได้ในหน้านั้น |
| `import X from './X.svelte?island=visible'` | โหลดเมื่อเลื่อนมาใกล้ |
| `<Long height="40rem">` | เนื้อหายาว จัดหน้าเฉพาะส่วนที่ใกล้จอ |
| `<Image>`, `<Video>` | [รูปและวิดีโอ](5-media.md) |

## คำสั่ง

| คำสั่ง | ทำอะไร |
|---|---|
| `svelte-isr dev` | เปิดแบบพัฒนา บันทึกไฟล์แล้วหน้าเปลี่ยนทันที |
| `svelte-isr build` | สร้าง `dist/` |
| `svelte-isr start` | เปิด `dist/` แบบใช้งานจริง |
| `svelte-isr path` | บอกว่าโปรแกรมเซิร์ฟเวอร์อยู่ที่ไหนในเครื่อง |

ตัวแปรระบบอยู่ใน[ขึ้นเซิร์ฟเวอร์จริง](6-deploy.md) มี `SVELTE_ISR_BIN` เพิ่มสำหรับชี้ไปที่โปรแกรมที่ compile เอง และ `RUST_LOG=debug` เพื่อดู log ละเอียด

## รู้ได้อย่างไรว่ามีรุ่นใหม่

`svelte-isr dev` และ `build` ถาม GitHub วันละครั้งต่อโปรเจกต์ ถ้ามีรุ่นใหม่จะบอกพร้อมคำสั่งอัปเดต ไม่ลงให้เอง ไม่ส่งข้อมูลอะไรของคุณไป และเงียบไว้ถ้าต่อเน็ตไม่ได้

ไม่ถามใน CI หรือเมื่อไม่มีคนดูหน้าจอ ส่วน `svelte-isr start` บนเซิร์ฟเวอร์จริงไม่ถามเลย ปิดได้ด้วย `NO_UPDATE_NOTIFIER=1`

อัปเดตแล้ว build ใหม่ทุกครั้ง และเปลี่ยนโปรแกรมเซิร์ฟเวอร์พร้อมกับ `dist`

## /_isr

ต้องมี `Authorization: Bearer <SVELTE_ISR_TOKEN>` ทุกครั้ง

| คำขอ | ทำอะไร |
|---|---|
| `POST /_isr/expire/{tag}` | เหมือน `X-Isr-Expire` |
| `POST /_isr/refresh/{tag}` | เหมือน `X-Isr-Refresh` |
| `POST /_isr/media` | แปลงและเก็บไฟล์ ตอบ `{ "media": "media:...", "asset": {...} }` |
| `GET /_isr/media/{id}` | ข้อมูลของรูปหรือวิดีโอ |
| `DELETE /_isr/media/{id}` | ลบทั้งต้นฉบับและไฟล์ที่แปลงแล้ว |

| ส่งไฟล์แล้วได้ | แปลว่า |
|---|---|
| 415 | ไม่ใช่รูปหรือวิดีโอที่รองรับ หรือปิดวิดีโอไว้ |
| 413 | ใหญ่หรือยาวเกิน (ไฟล์ 512 MiB, รูป 128 MiB, วิดีโอ 10 นาที) |
| 422 | ไฟล์เสีย |
| 503 | คิวยาว ไฟล์ไม่ได้เสีย ส่งใหม่หลังเวลาใน `Retry-After` |
| 500 | ดู log เช่น ยังไม่ได้ลง ffmpeg |
