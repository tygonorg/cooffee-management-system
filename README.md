# Dashboard Base (Rust + React + SQLite / PostgreSQL + Docker)

Base project gọn nhẹ để xây dựng ứng dụng Dashboard:
- **Backend**: Rust (`Axum` + `SQLx` + `Tokio`), tự động nhận diện **SQLite** hoặc **PostgreSQL** qua `DATABASE_URL` và tự chạy migration khi khởi động.
- **Frontend**: React 19 + TypeScript + Vite.
- **Docker**: Multi-stage build sẵn sàng chạy thành hệ thống hoàn chỉnh với **PostgreSQL** hoặc **SQLite** (Nginx reverse-proxy `/api` -> Rust backend).

## Cấu trúc thư mục

```text
dashboard/
├── backend/
│   ├── Cargo.toml
│   ├── Dockerfile
│   ├── .env.example
│   ├── migrations/
│   │   ├── sqlite/            # Migration SQL cho SQLite
│   │   └── postgres/          # Migration SQL cho PostgreSQL
│   └── src/
│       ├── main.rs            # Entrypoint & HTTP server
│       ├── config.rs          # Đọc biến môi trường
│       ├── error.rs           # Chuẩn hóa lỗi JSON
│       ├── db/                # DbPool (Sqlite | Postgres) + repository
│       ├── models/            # Struct domain & DTO
│       └── routes/            # REST API endpoints
├── frontend/
│   ├── Dockerfile
│   ├── nginx.conf             # Serve SPA + proxy /api -> backend:8080
│   └── src/
│       ├── api/client.ts      # Typed API client
│       ├── types/dashboard.ts # TypeScript types
│       └── components/        # Sidebar, StatCard, CategoryChart, ItemsTable, CreateItemModal
├── docker-compose.yml         # Full stack: Frontend + Backend + PostgreSQL
├── docker-compose.sqlite.yml  # Full stack: Frontend + Backend + SQLite volume
└── Makefile
```

## 1. Chạy Dev Local (mặc định dùng SQLite)

Không cần cài DB ngoài. SQLite sẽ tự tạo file `backend/data/dashboard.db` và tự seed dữ liệu mẫu khi bảng còn trống.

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

## 2. Chuyển sang PostgreSQL khi cần

Chỉ cần đổi `DATABASE_URL` trong `backend/.env` (hoặc biến môi trường):

```env
DATABASE_URL=postgres://dashboard:dashboard@localhost:5432/dashboard
```

Backend sẽ tự động chuyển sang driver `postgres` và chạy migration trong `backend/migrations/postgres/`. Trạng thái DB hiện tại (`SQLITE` hoặc `POSTGRES`) hiển thị trực tiếp ở góc dưới sidebar và endpoint `GET /api/health`.

## 3. Chạy toàn bộ hệ thống bằng Docker

### Chạy với PostgreSQL (mặc định)
```bash
docker compose up --build
```
Truy cập Dashboard tại `http://localhost:3000` (API: `http://localhost:8080/api/health`).

### Chạy với SQLite (không cần container Postgres)
```bash
docker compose -f docker-compose.sqlite.yml up --build
```

## API Endpoints có sẵn

| Method | Endpoint | Mô tả |
| --- | --- | --- |
| `GET` | `/api/health` | Kiểm tra trạng thái server & DB driver (`sqlite` / `postgres`) |
| `GET` | `/api/dashboard/summary` | Số liệu tổng quan & phân bổ theo category |
| `GET` | `/api/items` | Danh sách items (hỗ trợ `?search=`, `?status=`, `?category=`) |
| `GET` | `/api/items/{id}` | Chi tiết 1 item |
| `POST` | `/api/items` | Tạo item mới |
| `PATCH` | `/api/items/{id}` | Cập nhật item |
| `DELETE` | `/api/items/{id}` | Xóa item |

## Mở rộng từ Base này

- Thêm bảng mới: tạo file SQL song song trong `backend/migrations/sqlite/` và `backend/migrations/postgres/`.
- Thêm module mới: thêm file trong `backend/src/db/` và `backend/src/routes/`, đăng ký vào `routes/mod.rs`.
- Tắt seed dữ liệu mẫu khi lên production: đặt `SEED_DEMO_DATA=false`.
