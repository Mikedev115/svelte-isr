---
title: ขึ้นเซิร์ฟเวอร์จริง
summary: ไฟล์โปรแกรมหนึ่งไฟล์กับโฟลเดอร์ dist
---

## เอาอะไรขึ้นบ้าง

```sh
npm ci && npm run build
cargo build --release
```

เซิร์ฟเวอร์ต้องการแค่นี้

```text
/srv/my-shop/
├─ my-shop     จาก target/release/my-shop
├─ dist/       จาก npm run build
└─ media/      สร้างเองตอนรัน ต้องสำรองข้อมูล
```

ไม่ต้องลง Node หรือ Rust บนเซิร์ฟเวอร์ ลง `ffmpeg` ถ้าใช้วิดีโอ และ build บนระบบเดียวกับเซิร์ฟเวอร์ (เช่น Linux กับ Linux)

## ตั้งให้รันตลอด

```ini title="/etc/systemd/system/my-shop.service"
[Unit]
Description=my-shop
After=network.target

[Service]
WorkingDirectory=/srv/my-shop
ExecStart=/srv/my-shop/my-shop
User=my-shop
Restart=always
NoNewPrivileges=true
ProtectSystem=strict
ReadWritePaths=/srv/my-shop/media
PrivateTmp=true

[Install]
WantedBy=multi-user.target
```

```sh
sudo useradd --system my-shop
sudo mkdir -p /srv/my-shop/media && sudo chown my-shop /srv/my-shop/media
sudo systemctl enable --now my-shop
```

`ProtectSystem` กับ `ReadWritePaths` ทำให้โปรแกรมเขียนได้แค่โฟลเดอร์ `media` ถ้ามีไฟล์อัปโหลดเจาะ ffmpeg ได้ ความเสียหายก็อยู่ในนั้น

## HTTPS

วาง [Caddy](https://caddyserver.com) ไว้ข้างหน้า มันขอใบรับรองให้เอง

```text title="/etc/caddy/Caddyfile"
shop.example.com {
	reverse_proxy 127.0.0.1:3000
}
```

ใช้ nginx ก็ได้ แต่ต้องเพิ่ม `client_max_body_size 512m;` ไม่อย่างนั้นอัปโหลดไฟล์เกิน 1 MB ไม่ได้

## ส่งไฟล์เล็กให้ทันที

บรรทัดนี้บอกระบบว่าไม่ต้องรอรวมข้อมูลก่อนส่ง ไฟล์ CSS และ JS จึงไปถึงเร็วขึ้น

```rust
use axum::serve::ListenerExt;

let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?.tap_io(|connection| {
    let _ = connection.set_nodelay(true);
});
```

## ก่อนเปิดให้คนใช้

- [ ] หน้าอัปโหลดและหน้าผู้ดูแลมีระบบ login
- [ ] หน้าที่มีข้อมูลส่วนตัวไม่ได้อยู่ใต้ `IsrLayer`
- [ ] สำรองโฟลเดอร์ `media` และฐานข้อมูล
- [ ] ลองปิดฐานข้อมูลแล้วเปิดหน้าเว็บดู
- [ ] เปิดด้วยมือถือจริง ทั้ง iPhone และ Android

## หลายเครื่อง

ตอนนี้ออกแบบมาสำหรับ**เครื่องเดียว** หน้าที่เก็บอยู่ในแรม และโฟลเดอร์ `media` ใช้ได้ทีละโปรเซส ถ้าเปิดสองเครื่อง คำสั่งอัปเดตจะไม่ข้ามเครื่อง

เครื่องเดียวไปได้ไกลกว่าที่คิด หน้าร้านใน[ผลวัด](https://github.com/Mikedev115/svelte-isr/tree/main/bench) รับได้ราว 86,000 ครั้งต่อวินาทีบน 4 คอร์
