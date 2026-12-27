# Tài liệu Triển khai Thực tế (Deployment Guide) — v1.0

> **Dự án:** Hệ thống Quản lý Quán Cà Phê (**Cafe Management System** v1.0 — Phase 0 → Phase 6)  
> **Stack:** Rust (`Axum 0.8` + `SQLx 0.8` + `Tokio`, dual-driver `SQLite` / `PostgreSQL`) + React 19 + TypeScript + Vite 6 + Tailwind CSS v4 + Nginx.

---

## 1. Lựa chọn Mô hình Triển khai

| Mô hình | Phù hợp với | Database | Ưu điểm |
| --- | --- | --- | --- |
| **A. LAN nội bộ với SQLite** | 1 quán nhỏ/vừa, 1–2 máy POS, 1 màn KDS, chạy trên Mini PC / Mac Mini tại quầy | `SQLite` (WAL mode) | Cực gọn nhẹ, không cần cài Postgres, sao lưu nóng 1 file `.db` qua `VACUUM INTO` |
| **B. Docker Compose + PostgreSQL** | Quán đông khách, nhiều máy POS/KDS/tablet, VPS/Cloud hoặc chuẩn bị mở chuỗi | `PostgreSQL 16` | Chịu tải đồng thời cao, advisory lock đa phiên, `pg_dump`, dễ scale |

---

## 2. Cấu hình Biến Môi trường Quan trọng

Tạo file `.env` (hoặc `backend/.env` nếu chạy binary trực tiếp) từ `.env.example` / `backend/.env.example`:

| Biến | Mặc định | Khuyến nghị Production | Ý nghĩa |
| --- | --- | --- | --- |
| `JWT_SECRET` | dev fallback | **BẮT BUỘC** chuỗi ngẫu nhiên ≥ 32 ký tự | Khóa ký JWT (sinh bằng `openssl rand -hex 32`) |
| `SEED_DEMO_DATA` | `true` | `false` (sau khi tạo admin riêng) | Tắt seed 4 tài khoản demo trên máy thật |
| `AUTH_RATE_LIMIT_PER_MIN` | `0` (dev/test) | **`60`** | Giới hạn req/phút/IP cho `/api/auth/login`, `/api/auth/pin-login`, `/api/public/qr/*` |
| `BACKUP_DIR` | `./data/backups` | `/app/data/backups` (gắn volume riêng) | Thư mục lưu bản sao lưu DB |
| `STORE_TIMEZONE` | `Asia/Ho_Chi_Minh` | `Asia/Ho_Chi_Minh` | Múi giờ tính mã HĐ `HD-`, ca `CA-`, P&L & khung giờ 24h |
| `CORS_ORIGIN` | `*` | Domain thật, VD `https://pos.quancafe.vn` | Danh sách origin được phép gọi API |
| `DATABASE_URL` | `sqlite://./data/dashboard.db?mode=rwc` | URL SQLite file hoặc `postgres://...` | Backend tự phát hiện driver & chạy migration |

> [!CAUTION]
> **Không** để `JWT_SECRET` mặc định hoặc giữ nguyên mật khẩu/PIN demo (`admin123`/`1111`, `manager123`/`2222`, `cashier123`/`3333`, `barista123`/`4444`) khi đưa quán ra Internet công cộng.

---

## 3. Triển khai Nhanh với Docker Compose

### 3.1. Mô hình SQLite (1 quán tại quầy)
```bash
cp .env.example .env
# Sửa JWT_SECRET, CORS_ORIGIN, AUTH_RATE_LIMIT_PER_MIN=60 trong .env
docker compose -f docker-compose.sqlite.yml up -d --build
```
- Giao diện Web / POS / QR Order: `http://<IP-MAY-CHU>:3000`
- Backend API / Healthcheck: `http://<IP-MAY-CHU>:8080/api/health`
- Dữ liệu SQLite & Backup nằm bền vững trong Docker volume `sqlite_data` (`/app/data`).

### 3.2. Mô hình PostgreSQL (Production / nhiều máy POS)
```bash
cp .env.example .env
# Đặt POSTGRES_PASSWORD mạnh, JWT_SECRET mạnh, AUTH_RATE_LIMIT_PER_MIN=60
docker compose up -d --build
```
- Dữ liệu PostgreSQL nằm trong `postgres_data`.
- Bản sao lưu nằm trong `backups_data` (`/app/data/backups`).
- Cả `backend` và `frontend` đều có `healthcheck` tự động.
- Backend hỗ trợ **graceful shutdown** (`Ctrl+C` & `SIGTERM`).

### 3.3. Chạy Nginx Reverse Proxy / HTTPS & SSE
File [frontend/nginx.conf](file:///Users/tranphuochung/Documents/project/rust/dashboard/frontend/nginx.conf) đã cấu hình sẵn:
- Tắt `proxy_buffering off`, `proxy_cache off`, đặt `proxy_read_timeout 3600s` cho `location = /api/kds/stream` để kênh **SSE realtime** (POS ↔ KDS ↔ QR Order) truyền tức thì không bị trễ.
- Bật **gzip** và cache `1y immutable` cho `/assets/`.
- Gắn security headers: `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: strict-origin-when-cross-origin`.
- Nếu đặt Reverse Proxy HTTPS bên ngoài (Caddy / Cloudflare Tunnel / Nginx host), nhớ giữ `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;` để rate limiter nhận đúng IP thật của từng thiết bị khách hàng (không chặn nhầm cả quán cùng 1 IP proxy).

---

## 4. QR Order Tự Gọi Món Tại Bàn (Mạng LAN / Wi-Fi Quán)

1. Mở trang **Sơ đồ bàn** (`/tables`) → nhấn nút **QR** trên từng bàn.
2. Mã QR được vẽ **100% offline bằng SVG** (thư viện `qrcode` nội bộ) nên hoạt động ngay cả khi quán mất Internet.
3. Nhấn **In thẻ QR để bàn** để in thẻ đặt tại bàn.
   - **Lưu ý quan trọng khi chạy LAN:** Hãy mở trang quản trị bằng địa chỉ IP LAN tĩnh của máy chủ (VD `http://192.168.1.50:3000/tables` thay vì `http://localhost:3000/tables`) trước khi bấm in thẻ QR, để link nhúng trong mã QR trỏ đúng tới máy chủ mà điện thoại khách có thể truy cập qua Wi-Fi quán!
4. Khi thẻ QR bị lộ/hỏng hoặc muốn vô hiệu hóa khách chụp lại mã cũ, `admin`/`manager` bấm **Đổi mã QR mới** → mã cũ lập tức trả `404`.
5. Trên màn hình **POS** (`/pos`), nút **Yêu cầu QR** nhảy badge số lượng realtime nhờ SSE `qr_order.created` → thu ngân duyệt **Duyệt vào bàn** (tự gộp vào đơn đang mở hoặc tạo đơn mới) hoặc **Từ chối** kèm lý do.

---

## 5. Sao lưu & Kiểm tra Toàn vẹn Database Định kỳ

### 5.1. Từ giao diện Quản trị (`/settings` — chỉ `admin`)
1. Vào **Cài đặt** (`/settings`) → cuộn xuống khu vực **Sao lưu Database & Bảo mật Production**.
2. Nhập ghi chú (VD: `Cuối ngày 27/12`) → bấm **Tạo bản sao lưu mới**:
   - **SQLite file:** dùng `VACUUM INTO` tạo bản snapshot nóng nhất quán tuyệt đối ngay cả khi quán đang mở bán (WAL mode).
   - **PostgreSQL:** tự gọi `pg_dump` nếu có trong PATH (hoặc fallback snapshot JSON đầy đủ bảng nghiệp vụ nếu container chưa cài `pg_dump`).
3. Bấm **Verify** để kiểm tra toàn vẹn thực tế (`PRAGMA integrity_check` read-only cho `.db`, kiểm tra cấu trúc JSON/SQL).
4. Bấm **Tải về** định kỳ để cất bản sao ngoài máy chủ (Google Drive / USB / NAS).

### 5.2. Sao lưu tự động qua Cron (Khuyến nghị)
Sao chép volume backup ra ổ cứng ngoài hoặc S3 mỗi đêm lúc 23:30:
```bash
# Ví dụ với SQLite trên host:
30 23 * * * sqlite3 /path/to/dashboard.db "VACUUM INTO '/backup/cafe-$(date +\%Y\%m\%d).db'"
# Giữ lại 30 bản gần nhất:
0 0 * * * find /backup -name "cafe-*.db" -mtime +30 -delete
```

---

## 6. Thiết lập Máy in Nhiệt (80mm / 58mm) & VietQR

1. Cài driver máy in nhiệt (Xprinter / Epson TM-T82 / Zywell...) qua USB hoặc LAN trên máy POS.
2. Vào **Cài đặt** (`/settings`):
   - Chọn khổ giấy mặc định **`80mm`** hoặc **`58mm`** và lời cảm ơn chân hóa đơn.
   - Nhập **Mã BIN ngân hàng**, **Số tài khoản**, **Tên chủ tài khoản IN HOA không dấu** để sinh mã **VietQR động** (tự nhúng đúng số tiền + mã `HD-YYYYMMDD-xxxx`).
3. Trên trình duyệt máy POS (Chrome / Edge), khi in lần đầu chọn đúng máy in nhiệt, đặt **Lề (Margins) = None**, tắt **Headers and footers**. Để in nhanh 1 chạm không hộp thoại, có thể khởi chạy Chrome với cờ `--kiosk-printing`.

---

## 7. Checklist Bảo mật Trước Khi Mở Quán (Go-Live)

- [ ] Đổi `JWT_SECRET` thành chuỗi ngẫu nhiên ≥ 32 ký tự.
- [ ] Đổi mật khẩu & mã PIN mặc định của 4 vai trò; đặt `SEED_DEMO_DATA=false` sau khi khởi tạo.
- [ ] Bật `AUTH_RATE_LIMIT_PER_MIN=60` (hoặc phù hợp lưu lượng quán).
- [ ] Cấu hình `CORS_ORIGIN` đúng domain/IP quán thay vì `*`.
- [ ] Kiểm tra 3 security headers (`X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: strict-origin-when-cross-origin`).
- [ ] Đặt IP LAN tĩnh hoặc HTTPS domain cho máy chủ để QR Order & KDS hoạt động ổn định.
- [ ] Tạo 1 bản sao lưu DB, chạy **Verify OK**, và tải thử về máy khác để kiểm chứng quy trình khôi phục.
