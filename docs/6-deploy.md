---
title: ขึ้นเซิร์ฟเวอร์จริง
summary: โปรแกรมหนึ่งไฟล์กับโฟลเดอร์ dist วางหน้าหลังบ้านของคุณ
---

## เอาอะไรขึ้นบ้าง

```sh
npm ci && npm run build
```

แล้วโหลดโปรแกรม**รุ่นเดียวกับที่ใช้ build** ให้ตรงกับเซิร์ฟเวอร์จาก[หน้า Releases](https://github.com/Mikedev115/svelte-isr/releases) เช่น Linux ทั่วไป

```sh
curl -L https://github.com/Mikedev115/svelte-isr/releases/download/v0.3.0/svelte-isr-linux-x64.gz | gunzip > svelte-isr
chmod +x svelte-isr
```

เซิร์ฟเวอร์ต้องการแค่นี้

```text
/srv/my-shop/
├─ svelte-isr   โปรแกรม
├─ dist/        จาก npm run build
├─ media/       สร้างเองตอนรัน ต้องสำรองข้อมูล
└─ backend      หลังบ้านของคุณ
```

ไม่ต้องลง Node หรือ Rust บนเซิร์ฟเวอร์ ลง `ffmpeg` ถ้าใช้วิดีโอ

มีให้สำหรับ Linux (x64, arm64), macOS (Intel, Apple) และ Windows (x64) Linux ต้องใหม่เท่า Ubuntu 22.04 หรือ Debian 12 ขึ้นไป ยังใช้กับ Alpine ไม่ได้

## ตั้งค่าบนเซิร์ฟเวอร์

ค่าจาก `vite.config.js` ติดไปกับ `dist` แล้ว ตัวแปรพวกนี้เปลี่ยนทับได้โดยไม่ต้อง build ใหม่

| ตัวแปร | เริ่มต้น | |
|---|---|---|
| `ADDRESS` | `127.0.0.1:3000` | ที่ที่ `svelte-isr` รอรับคน |
| `BACKEND` | จาก `vite.config.js` | ที่อยู่หลังบ้าน เป็น `http://` เท่านั้น |
| `SVELTE_ISR_TOKEN` | ไม่มี | รหัสลับของ `/_isr` |
| `MEDIA_DIR` | จาก `vite.config.js` | โฟลเดอร์รูปและวิดีโอ |
| `MEDIA_OFF` | จาก `vite.config.js` | ส่วนของรูปและวิดีโอที่ปิด คั่นด้วยจุลภาค เช่น `video,av1` ใส่แล้วแทนค่าเดิมทั้งหมด |
| `MEDIA_JOBS` | `2` | แปลงรูปพร้อมกันได้กี่รูป เครื่องต่ำกว่า 4 คอร์เริ่มที่ 1 |
| `MEDIA_WAIT` | `30` | รอคิวอัปโหลดเกินกี่วินาทีให้ตอบ 503 |
| `CACHE_DIR` | จาก `vite.config.js` | โฟลเดอร์สำรองของหน้าที่เก็บไว้ |
| `ENGINES` | จำนวนคอร์ | เรนเดอร์พร้อมกันได้กี่หน้า เริ่มที่ตัวเดียว เพิ่มเมื่อมีงาน และปิดตัวที่ว่างเกินหนึ่งนาที |
| `RENDER_TIMEOUT` | `10` | หน้าที่เรนเดอร์นานเกินกี่วินาทีให้หยุด |

## แรมสำหรับรูปและวิดีโอ

แรมส่วนใหญ่ใช้ตอนแปลงไฟล์ วัดบน 4 คอร์ เครื่องที่คอร์มากกว่านี้ใช้มากกว่านี้ได้

| งาน | แรมสูงสุด |
|---|---|
| วิดีโอ 4K HDR เป็น H.264 หรือ AV1 | ราว 900 MB |
| ภาพปกของวิดีโอ 4K HDR | ราว 370 MB |
| รูป 48 ล้านพิกเซล 2 รูปพร้อมกัน | ราว 680 MB |
| รูปถ่ายเป็น AVIF | ราว 230 MB |

งานพวกนี้เกิดพร้อมกันได้ ถ้ารับวิดีโอ 4K ให้มีแรมอย่างน้อย 2 GB และเผื่อเพิ่มให้หลังบ้านกับฐานข้อมูล เครื่องเล็กกว่านั้นตั้ง `MEDIA_OFF=video` กับ `MEDIA_JOBS=1` เพื่อรับเฉพาะรูปทีละรูป หรือ[ไม่ใช้เลย](5-media.md)ก็ได้

ดูพื้นที่ดิสก์ด้วย ต้นฉบับเก็บไว้ทุกไฟล์ และยังไม่มีเพดานพื้นที่รวม ถ้าดิสก์เต็ม อัปโหลดจะได้ 500

## ตั้งให้รันตลอด

```ini title="/etc/systemd/system/my-shop-web.service"
[Unit]
Description=my-shop web
After=network.target

[Service]
WorkingDirectory=/srv/my-shop
ExecStart=/srv/my-shop/svelte-isr dist
EnvironmentFile=/etc/my-shop.env
User=my-shop
Restart=always
OOMPolicy=continue
NoNewPrivileges=true
ProtectSystem=strict
ReadWritePaths=/srv/my-shop/media
PrivateTmp=true

[Install]
WantedBy=multi-user.target
```

```sh
sudo useradd --system my-shop
echo "SVELTE_ISR_TOKEN=$(openssl rand -hex 32)" | sudo tee /etc/my-shop.env > /dev/null
sudo chmod 600 /etc/my-shop.env
sudo mkdir -p /srv/my-shop/media && sudo chown my-shop /srv/my-shop/media
sudo systemctl enable --now my-shop-web
```

หลังบ้านทำเป็นอีก service หนึ่งแบบเดียวกัน ใช้ `EnvironmentFile` เดียวกัน

ถ้าใช้ `cacheDir` ให้สร้างโฟลเดอร์นั้นแล้วเพิ่มใน `ReadWritePaths` ด้วย

`OOMPolicy=continue` ทำให้เว็บเปิดต่อถ้าแรมหมดแล้วระบบปิด ffmpeg ถ้าไม่ใส่ systemd จะหยุดทั้ง service

`ProtectSystem` กับ `ReadWritePaths` ทำให้โปรแกรมเขียนได้แค่โฟลเดอร์ `media` ถ้ามีไฟล์อัปโหลดเจาะ ffmpeg ได้ ความเสียหายก็อยู่ในนั้น

## อัปเดตรุ่น

1. ในโปรเจกต์ รันคำสั่ง `npm install` ที่ `svelte-isr build` แสดงเมื่อมีรุ่นใหม่ แล้วอ่าน[ว่าเปลี่ยนอะไรบ้าง](https://github.com/Mikedev115/svelte-isr/blob/main/CHANGELOG.md)
2. `npm run build` ใหม่
3. บนเซิร์ฟเวอร์ เปลี่ยนทั้งโปรแกรม `svelte-isr` และ `dist` พร้อมกัน แล้ว `sudo systemctl restart my-shop-web`

ถ้ารุ่นไม่ตรงกัน ทุกหน้าอาจเป็น 500 ส่วน Docker ได้รุ่นที่ตรงกันเองจากไฟล์ข้างล่าง

## Docker

```text title="Dockerfile"
FROM node:22 AS build
WORKDIR /app
COPY package*.json .npmrc ./
RUN npm ci
COPY . .
RUN npm run build && cp "$(npx svelte-isr path | tail -1)" svelte-isr

FROM debian:12-slim
RUN apt-get update && apt-get install -y --no-install-recommends ffmpeg && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=build /app/svelte-isr /app/dist /app/
ENV ADDRESS=0.0.0.0:3000 BACKEND=http://backend:8080
CMD ["./svelte-isr", "."]
```

`backend` คือชื่อ container ของหลังบ้าน เก็บ `/app/media` ไว้ใน volume

## HTTPS

วาง [Caddy](https://caddyserver.com) ไว้ข้างหน้า มันขอใบรับรองให้เอง

```text title="/etc/caddy/Caddyfile"
shop.example.com {
	reverse_proxy 127.0.0.1:3000
}
```

ใช้ nginx ก็ได้ แต่ต้องเพิ่ม `client_max_body_size 512m;` ไม่อย่างนั้นอัปโหลดไฟล์เกิน 1 MB ไม่ได้

อย่าเปิดพอร์ตของหลังบ้าน (8080) ให้คนนอกเข้าตรงๆ

## ก่อนเปิดให้คนใช้

- [ ] หน้าอัปโหลดและหน้าผู้ดูแลมีระบบ login
- [ ] ลองอัปโหลดวิดีโอจากมือถือหลายเรื่องพร้อมกัน แล้วดูแรม
- [ ] ตั้งเตือนเมื่อดิสก์ใกล้เต็ม
- [ ] หน้าที่มีข้อมูลส่วนตัวไม่ได้อยู่ใน `cache`
- [ ] สำรองโฟลเดอร์ `media` และฐานข้อมูล
- [ ] ลองปิดหลังบ้านแล้วเปิดหน้าเว็บดู
- [ ] เปิดด้วยมือถือจริง ทั้ง iPhone และ Android

## หลายเครื่อง

`svelte-isr` ออกแบบมาให้รัน**ตัวเดียว** หน้าที่เก็บอยู่ในแรม และโฟลเดอร์ `media` ใช้ได้ทีละโปรเซส ถ้าเปิดสองตัว คำสั่งอัปเดตจะไม่ข้ามเครื่อง ส่วนหลังบ้านจะมีกี่ตัวก็ได้ ถ้ามีตัวกระจายงาน (load balancer) อยู่ข้างหน้า
