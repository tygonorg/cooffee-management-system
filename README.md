# Hệ thống Quản lý Quán Cà Phê (Cafe Management System)

Nền tảng quản lý quán cà phê theo lộ trình cuốn chiếu **Phase 0 → Phase 6** (chi tiết tại [docs/CAFE_MANAGEMENT_PLAN.md](docs/CAFE_MANAGEMENT_PLAN.md)):
- **Backend**: Rust (`Axum 0.8` + `SQLx 0.8` + `Tokio`), dual-driver **SQLite** & **PostgreSQL**, tự động chạy migration khi khởi động.
- **Frontend**: React 19 + TypeScript + Vite 6 + **Tailwind CSS v4** (`@tailwindcss/vite`) + `react-router-dom` + `@tanstack/react-query` + `recharts` + `lucide-react`.
- **Ngôn ngữ & Tiền tệ mặc định**: Tiếng Việt — **VNĐ (`₫`)** (toàn bộ tiền tệ lưu kiểu số nguyên `INTEGER` / `BIGINT`), múi giờ `Asia/Ho_Chi_Minh`.

> **Trạng thái hiện tại:** Đã hoàn thành triển khai **Phase 0** (QA độc lập `92/92 PASS`), **Phase 1 — MVP Vận hành Quán** (QA độc lập `95/95 PASS`) và **Phase 2 — Quầy Pha chế Realtime (Barista KDS via SSE) & Quản lý Ca / Kiểm đếm Mệnh giá VNĐ / Bàn giao Ca 2 bên bằng PIN** (`cargo test` 12/12 PASS, hồi quy Phase 0 `92/92` & Phase 1 `95/95` PASS).  
> Xem tài liệu kỹ thuật tại [docs/PHASE_0_SUMMARY.md](docs/PHASE_0_SUMMARY.md), [docs/PHASE_1_SUMMARY.md](docs/PHASE_1_SUMMARY.md) và [docs/PHASE_2_SUMMARY.md](docs/PHASE_2_SUMMARY.md).

## Cấu trúc thư mục

```text
dashboard/
├── docs/
│   ├── CAFE_MANAGEMENT_PLAN.md  # Kế hoạch tổng thể v2 (Phase 0 -> 6)
│   ├── PHASE_0_SUMMARY.md       # Tài liệu kỹ thuật & review Phase 0
│   ├── PHASE_1_SUMMARY.md       # Tài liệu kỹ thuật & review Phase 1
│   └── PHASE_2_SUMMARY.md       # Tài liệu kỹ thuật & review Phase 2
├── backend/
│   ├── Cargo.toml
│   ├── Dockerfile
│   ├── .env.example
│   ├── migrations/
│   │   ├── sqlite/              # Migration SQL song song cho SQLite (Phase 0, 1, 2)
│   │   └── postgres/            # Migration SQL song song cho PostgreSQL (Phase 0, 1, 2)
│   └── src/
│       ├── main.rs              # Entrypoint & HTTP server
│       ├── config.rs            # HOST, PORT, DATABASE_URL, JWT_SECRET, STORE_TIMEZONE
│       ├── error.rs             # Chuẩn hóa lỗi JSON (tiếng Việt)
│       ├── auth/                # Argon2 password/PIN, JWT, AuthUser RBAC extractor
│       ├── realtime/            # RealtimeHub (tokio::sync::broadcast) cho SSE
│       ├── db/                  # DbPool (Sqlite | Postgres) + domain repositories
│       ├── models/              # Struct domain & DTO theo module
│       ├── routes/              # REST API & SSE endpoints (/api/...)
│       └── tests.rs             # Integration tests trên SQLite (12/12 PASS)
├── frontend/
│   ├── Dockerfile
│   ├── nginx.conf               # Serve SPA + proxy /api -> backend:8080
│   └── src/
│       ├── api/client.ts        # Fetch client & SSE stream URL helper
│       ├── hooks/               # useRealtimeEvents (EventSource auto-reconnect)
│       ├── contexts/AuthContext.tsx
│       ├── components/          # ProtectedRoute, PosItemModal, PaymentModal, ThermalReceipt, ShiftZReportReceipt
│       ├── layouts/AdminLayout.tsx
│       ├── pages/               # Login, Overview, POS, Tables, Menu, Orders, KDS, Shifts, Users, Settings, AuditLogs, Roadmap
│       ├── types/index.ts
│       └── utils/format.ts      # formatVnd, formatDateTimeVN, VietQR & mệnh giá VNĐ helpers
├── tests/phase0/                # Bộ kiểm thử QA độc lập Phase 0 (92 test cases)
├── tests/phase1/                # Bộ kiểm thử QA độc lập Phase 1 (95 test cases)
├── docker-compose.yml           # Full stack: Frontend + Backend + PostgreSQL
├── docker-compose.sqlite.yml    # Full stack: Frontend + Backend + SQLite volume
└── Makefile
```

## 1. Tài khoản Demo & Dữ liệu mẫu (khi `SEED_DEMO_DATA=true`)

Khi khởi động trên database trống, backend tự động seed (idempotent):
- 4 tài khoản mẫu (`admin`, `manager`, `cashier`, `barista`) & cấu hình quán tiếng Việt (`Cà Phê Mộc — Flagship`).
- Thực đơn quán cà phê: 5 danh mục, 15 món đặc trưng Việt Nam, Size `S`/`M`/`L`, 3 nhóm tùy chọn (`Mức đường`, `Mức đá`, `Topping`).
- Sơ đồ bàn: 3 khu vực (`Tầng 1`, `Tầng 2`, `Sân vườn`) và 12 bàn.

| Vai trò | Username | Mật khẩu | Mã PIN | Quyền hạn chính (Phase 0 + Phase 1 + Phase 2) |
| --- | --- | --- | --- | --- |
| Chủ quán (`admin`) | `admin` | `admin123` | `1111` | Toàn quyền: cài đặt quán & VietQR, nhân sự, nhật ký, thực đơn, bàn, POS, hoàn tiền, sổ két, KDS, ca & bàn giao PIN |
| Quản lý ca (`manager`) | `manager` | `manager123` | `2222` | Quản lý thực đơn/bàn/POS/hoàn tiền, nhân sự (trừ Admin), KDS, ca/thu chi lẻ/chốt ca & xác nhận PIN |
| Thu ngân (`cashier`) | `cashier` | `cashier123` | `3333` | Bán hàng POS, quản lý bàn (chuyển/ghép/tách), KDS (`ready → served`), mở/thu chi lẻ/đóng ca & sổ két |
| Pha chế (`barista`) | `barista` | `barista123` | `4444` | Màn hình KDS realtime (`pending → preparing → ready → served`) & báo hết món nhanh (`86 item`) |

> **Lưu ý production:** Đặt `SEED_DEMO_DATA=false` và thay `JWT_SECRET` bằng chuỗi ngẫu nhiên mạnh (≥ 32 ký tự) trước khi triển khai thật.

## 2. Chạy Dev Local (mặc định dùng SQLite)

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
cd backend && cargo build && cargo test

# Hồi quy Phase 0 (92 test cases) & Phase 1 (95 test cases)
python3 tests/phase0/run_all.py
python3 tests/phase1/run_all.py

# Frontend type-check & build
cd frontend && npm run build
```

## 6. Nhóm API Endpoints Chính

- **Phase 0 (Auth, RBAC, Settings, Audit):** `/api/health`, `/api/auth/{login,pin-login,me}`, `/api/users*`, `/api/settings`, `/api/audit-logs`, `/api/dashboard/overview`
- **Phase 1 (Menu & Modifiers):** `/api/menu/pos`, `/api/categories*`, `/api/products*`, `/api/products/{id}/status`, `/api/modifier-groups*`
- **Phase 1 (Zones & Tables):** `/api/zones*`, `/api/tables*`, `/api/tables/{id}/{status,transfer,merge}`
- **Phase 1 (POS Orders, Cash Ledger & Dashboard):** `/api/orders*`, `/api/orders/{id}/{items,split,pay,cancel,refund}`, `/api/cash-ledger`, `/api/dashboard/sales-summary`
- **Phase 2 (Realtime Barista KDS via SSE):** `/api/kds/stream` (`Authorization: Bearer` hoặc `?token=`), `/api/kds/queue`, `/api/kds/items/{item_id}/status`, `/api/kds/orders/{order_id}/status`
- **Phase 2 (Shifts, Cash Movements & PIN Handover):** `/api/shifts`, `/api/shifts/current`, `/api/shifts/open`, `/api/shifts/current/movements`, `/api/shifts/current/close`, `/api/shifts/{id}`

Chi tiết hợp đồng API, bảng DB và checklist review xem tại [docs/PHASE_0_SUMMARY.md](docs/PHASE_0_SUMMARY.md), [docs/PHASE_1_SUMMARY.md](docs/PHASE_1_SUMMARY.md) và [docs/PHASE_2_SUMMARY.md](docs/PHASE_2_SUMMARY.md).
