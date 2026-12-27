# Hệ thống Quản lý Quán Cà Phê (Cafe Management System)

Nền tảng quản lý quán cà phê theo lộ trình cuốn chiếu **Phase 0 → Phase 6** (chi tiết tại [docs/CAFE_MANAGEMENT_PLAN.md](docs/CAFE_MANAGEMENT_PLAN.md)):
- **Backend**: Rust (`Axum 0.8` + `SQLx 0.8` + `Tokio`), dual-driver **SQLite** & **PostgreSQL**, tự động chạy migration khi khởi động.
- **Frontend**: React 19 + TypeScript + Vite 6 + **Tailwind CSS v4** (`@tailwindcss/vite`) + `react-router-dom` + `@tanstack/react-query` + `recharts` + `lucide-react`.
- **Ngôn ngữ & Tiền tệ mặc định**: Tiếng Việt — **VNĐ (`₫`)** (toàn bộ tiền tệ lưu kiểu số nguyên `INTEGER` / `BIGINT`), múi giờ `Asia/Ho_Chi_Minh`.

> **Trạng thái hiện tại:** Đã hoàn thành **Phase 0 — Nền tảng, Tailwind CSS & Phân quyền (Auth/RBAC)**.  
> Xem tài liệu kỹ thuật & checklist review tại [docs/PHASE_0_SUMMARY.md](docs/PHASE_0_SUMMARY.md).

## Cấu trúc thư mục

```text
dashboard/
├── docs/
│   ├── CAFE_MANAGEMENT_PLAN.md  # Kế hoạch tổng thể v2 (Phase 0 -> 6)
│   └── PHASE_0_SUMMARY.md       # Tài liệu kỹ thuật & review Phase 0
├── backend/
│   ├── Cargo.toml
│   ├── Dockerfile
│   ├── .env.example
│   ├── migrations/
│   │   ├── sqlite/              # Migration SQL song song cho SQLite
│   │   └── postgres/            # Migration SQL song song cho PostgreSQL
│   └── src/
│       ├── main.rs              # Entrypoint & HTTP server
│       ├── config.rs            # HOST, PORT, DATABASE_URL, JWT_SECRET, STORE_TIMEZONE
│       ├── error.rs             # Chuẩn hóa lỗi JSON (tiếng Việt)
│       ├── auth/                # Argon2 password/PIN, JWT, AuthUser RBAC extractor
│       ├── db/                  # DbPool (Sqlite | Postgres) + users, settings, audit
│       ├── models/              # Struct domain & DTO theo module
│       ├── routes/              # REST API endpoints (/api/...)
│       └── tests.rs             # Integration tests trên SQLite in-memory
├── frontend/
│   ├── Dockerfile
│   ├── nginx.conf               # Serve SPA + proxy /api -> backend:8080
│   └── src/
│       ├── api/client.ts        # Fetch client tự gắn Bearer token & xử lý 401/403
│       ├── contexts/AuthContext.tsx
│       ├── components/ProtectedRoute.tsx
│       ├── layouts/AdminLayout.tsx
│       ├── pages/               # Login, Overview, Users, Settings, AuditLogs, Roadmap
│       ├── types/index.ts
│       └── utils/format.ts      # formatVnd, formatDateTimeVN, VietQR helpers
├── docker-compose.yml           # Full stack: Frontend + Backend + PostgreSQL
├── docker-compose.sqlite.yml    # Full stack: Frontend + Backend + SQLite volume
└── Makefile
```

## 1. Tài khoản Demo (khi `SEED_DEMO_DATA=true`)

Khi khởi động trên database trống, backend tự động seed 4 tài khoản mẫu và 1 bản ghi cấu hình quán mặc định tiếng Việt (`Cà Phê Mộc — Flagship`):

| Vai trò | Username | Mật khẩu | Mã PIN | Quyền hạn Phase 0 |
| --- | --- | --- | --- | --- |
| Chủ quán (`admin`) | `admin` | `admin123` | `1111` | Toàn quyền: nhân sự, nhật ký, cài đặt quán & VietQR |
| Quản lý ca (`manager`) | `manager` | `manager123` | `2222` | Quản lý nhân viên (trừ Admin), xem nhật ký thao tác |
| Thu ngân (`cashier`) | `cashier` | `cashier123` | `3333` | Xem tổng quan & đọc cấu hình quán |
| Pha chế (`barista`) | `barista` | `barista123` | `4444` | Xem tổng quan & đọc cấu hình quán |

> **Lưu ý production:** Đặt `SEED_DEMO_DATA=false` và thay `JWT_SECRET` bằng chuỗi ngẫu nhiên mạnh (≥ 32 ký tự) trước khi triển khai thật.

## 2. Chạy Dev Local (mặc định dùng SQLite)

Không cần cài database ngoài. SQLite sẽ tự tạo `backend/data/dashboard.db`, chạy migrations và seed dữ liệu mẫu.

**Terminal 1 — Backend (port `8080`):**
```bash
cd backend
cargo run
```

**Terminal 2 — Frontend (port `5173`):**
```bash
cd frontend
npm install
npm run dev
```

Mở trình duyệt tại `http://localhost:5173`.

## 3. Chuyển sang PostgreSQL

Đổi `DATABASE_URL` trong `backend/.env` (hoặc biến môi trường):

```env
DATABASE_URL=postgres://cafe:cafe@localhost:5432/cafe_management
```

Backend tự động dùng driver `postgres` và chạy migrations trong `backend/migrations/postgres/`.

## 4. Chạy bằng Docker

```bash
# Full stack với PostgreSQL
docker compose up --build

# Full stack với SQLite
docker compose -f docker-compose.sqlite.yml up --build
```

## 5. Kiểm thử & Build

```bash
# Backend tests (SQLite in-memory)
cd backend && cargo test

# Frontend type-check & build
cd frontend && npm run build
```

## 6. API Endpoints (Phase 0)

| Method | Endpoint | Quyền | Mô tả |
| --- | --- | --- | --- |
| `GET` | `/api/health` | Public | Trạng thái server, app name, version, DB driver, timezone |
| `POST` | `/api/auth/login` | Public | Đăng nhập bằng `username` + `password` → JWT |
| `POST` | `/api/auth/pin-login` | Public | Đăng nhập nhanh bằng mã PIN 4–6 số → JWT |
| `GET` | `/api/auth/me` | Đã đăng nhập | Thông tin tài khoản hiện tại |
| `GET` | `/api/dashboard/overview` | Đã đăng nhập | Dữ liệu trang Tổng quan theo vai trò |
| `GET` | `/api/users` | Admin / Manager | Danh sách nhân sự (lọc `?search=&role=&is_active=`) |
| `POST` | `/api/users` | Admin / Manager* | Tạo nhân viên (*Manager không tạo được Admin) |
| `GET` | `/api/users/{id}` | Admin / Manager | Chi tiết nhân viên |
| `PUT` / `PATCH` | `/api/users/{id}` | Admin / Manager* | Cập nhật thông tin, vai trò, mật khẩu/PIN |
| `PATCH` | `/api/users/{id}/status` | Admin / Manager* | Khóa / mở khóa tài khoản |
| `POST` | `/api/users/{id}/password` | Admin / Manager* | Đặt lại mật khẩu |
| `POST` | `/api/users/{id}/pin` | Admin / Manager* | Đặt hoặc gỡ mã PIN |
| `GET` | `/api/settings` | Đã đăng nhập | Đọc thông tin quán, VietQR, VAT, khổ in bill |
| `PUT` | `/api/settings` | Admin | Cập nhật cài đặt quán & VietQR (ghi audit log) |
| `GET` | `/api/audit-logs` | Admin / Manager | Tra cứu nhật ký thao tác (phân trang & lọc) |
