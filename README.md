# Hệ thống Quản lý Quán Cà Phê (Cafe Management System)

Nền tảng quản lý quán cà phê theo lộ trình cuốn chiếu **Phase 0 → Phase 6** (chi tiết tại [docs/CAFE_MANAGEMENT_PLAN.md](docs/CAFE_MANAGEMENT_PLAN.md)):
- **Backend**: Rust (`Axum 0.8` + `SQLx 0.8` + `Tokio`), dual-driver **SQLite** & **PostgreSQL**, tự động chạy migration khi khởi động.
- **Frontend**: React 19 + TypeScript + Vite 6 + **Tailwind CSS v4** (`@tailwindcss/vite`) + `react-router-dom` + `@tanstack/react-query` + `recharts` + `lucide-react`.
- **Ngôn ngữ & Tiền tệ mặc định**: Tiếng Việt — **VNĐ (`₫`)** (toàn bộ tiền tệ lưu kiểu số nguyên `INTEGER` / `BIGINT`), múi giờ `Asia/Ho_Chi_Minh`.

> **Trạng thái hiện tại:** Đã hoàn thành triển khai **Phase 0** (`92/92 PASS`), **Phase 1 — MVP Vận hành Quán** (`95/95 PASS`), **Phase 2 — Quầy Pha chế Realtime (KDS) & Quản lý Ca / Bàn giao PIN** (`80/80 PASS`), **Phase 3 — Quản lý Kho, Giá vốn WAC/BOM & Nhà cung cấp + Công nợ** (`76/76 PASS`), **Phase 4 — Khách hàng (CRM), Tích điểm & Hạng thành viên (Loyalty) & Khuyến mãi** (`68/68 PASS`, tổng **411/411 PASS**) và **Phase 5 — Tài chính Chuyên nghiệp (Sổ quỹ Đa tài khoản, Định phí/Biến phí, P&L & Điểm hòa vốn), Phân tích Chuyên sâu (Menu Engineering, 24h, CSV) & Nhân sự / Chấm công PIN** (đang chờ review & QA độc lập Phase 5).  
> Xem tài liệu kỹ thuật tại [docs/PHASE_0_SUMMARY.md](docs/PHASE_0_SUMMARY.md), [docs/PHASE_1_SUMMARY.md](docs/PHASE_1_SUMMARY.md), [docs/PHASE_2_SUMMARY.md](docs/PHASE_2_SUMMARY.md), [docs/PHASE_3_SUMMARY.md](docs/PHASE_3_SUMMARY.md), [docs/PHASE_4_SUMMARY.md](docs/PHASE_4_SUMMARY.md) và [docs/PHASE_5_SUMMARY.md](docs/PHASE_5_SUMMARY.md).

## Cấu trúc thư mục

```text
dashboard/
├── docs/
│   ├── CAFE_MANAGEMENT_PLAN.md  # Kế hoạch tổng thể v2 (Phase 0 -> 6)
│   ├── PHASE_0_SUMMARY.md       # Tài liệu kỹ thuật & review Phase 0
│   ├── PHASE_1_SUMMARY.md       # Tài liệu kỹ thuật & review Phase 1
│   ├── PHASE_2_SUMMARY.md       # Tài liệu kỹ thuật & review Phase 2
│   ├── PHASE_3_SUMMARY.md       # Tài liệu kỹ thuật & review Phase 3
│   ├── PHASE_4_SUMMARY.md       # Tài liệu kỹ thuật & review Phase 4
│   └── PHASE_5_SUMMARY.md       # Tài liệu kỹ thuật & review Phase 5
├── backend/
│   ├── Cargo.toml
│   ├── Dockerfile
│   ├── .env.example
│   ├── migrations/
│   │   ├── sqlite/              # Migration SQL song song cho SQLite (Phase 0–5)
│   │   └── postgres/            # Migration SQL song song cho PostgreSQL (Phase 0–5)
│   └── src/
│       ├── main.rs              # Entrypoint & HTTP server
│       ├── config.rs            # HOST, PORT, DATABASE_URL, JWT_SECRET, STORE_TIMEZONE
│       ├── error.rs             # Chuẩn hóa lỗi JSON (tiếng Việt)
│       ├── auth/                # Argon2 password/PIN, JWT, AuthUser RBAC extractor
│       ├── realtime/            # RealtimeHub (tokio::sync::broadcast) cho SSE
│       ├── db/                  # DbPool (Sqlite | Postgres) + domain repositories
│       ├── models/              # Struct domain & DTO theo module
│       ├── routes/              # REST API & SSE endpoints (/api/...)
│       └── tests.rs             # Integration tests trên SQLite (19/19 PASS)
├── frontend/
│   ├── Dockerfile
│   ├── nginx.conf               # Serve SPA + proxy /api -> backend:8080
│   └── src/
│       ├── api/client.ts        # Fetch client & SSE stream URL helper
│       ├── hooks/               # useRealtimeEvents (EventSource auto-reconnect)
│       ├── contexts/AuthContext.tsx
│       ├── components/          # ProtectedRoute, PosItemModal, PaymentModal, ThermalReceipt, ShiftZReportReceipt, RecipeBomModal
│       ├── layouts/AdminLayout.tsx
│       ├── pages/               # Login, Overview, POS, Tables, Menu, Orders, KDS, Shifts, Inventory, Suppliers, Customers, Finance, Hr, Users, Settings, AuditLogs
│       ├── types/index.ts
│       └── utils/format.ts      # formatVnd, formatQty, formatWac, VietQR & mệnh giá VNĐ helpers
├── tests/phase0/                # Bộ kiểm thử QA độc lập Phase 0 (92 test cases)
├── tests/phase1/                # Bộ kiểm thử QA độc lập Phase 1 (95 test cases)
├── tests/phase2/                # Bộ kiểm thử QA độc lập Phase 2 (80 test cases)
├── docker-compose.yml           # Full stack: Frontend + Backend + PostgreSQL
├── docker-compose.sqlite.yml    # Full stack: Frontend + Backend + SQLite volume
└── Makefile
```

## 1. Tài khoản Demo & Dữ liệu mẫu (khi `SEED_DEMO_DATA=true`)

Khi khởi động trên database trống, backend tự động seed (idempotent):
- 4 tài khoản mẫu (`admin`, `manager`, `cashier`, `barista`) & cấu hình quán tiếng Việt (`Cà Phê Mộc — Flagship`).
- Thực đơn quán cà phê: 5 danh mục, 15 món đặc trưng Việt Nam, Size `S`/`M`/`L`, 3 nhóm tùy chọn (`Mức đường`, `Mức đá`, `Topping`).
- Sơ đồ bàn: 3 khu vực (`Tầng 1`, `Tầng 2`, `Sân vườn`) và 12 bàn.
- Kho, Nhà cung cấp & BOM (Phase 3): 3 Nhà cung cấp mẫu (có sẵn VietQR), 12 nguyên liệu thiết yếu có quy đổi đơn vị & WAC thực tế, công thức BOM cho 6 món chủ lực (`CF02`, `CF03`, `ES01` + `Double`, `ES04`, `TR01`, `MC01`).
- Khách hàng & Khuyến mãi (Phase 4): 4 khách hàng mẫu (`member`, `silver`, `gold`), Voucher `CHAOBAN15`, Happy Hour `Giờ Vàng Chiều 14h–17h`, và Combo `Combo Sáng Cà Phê + Croissant` (`CF02` + `BK01`).
- Tài chính & Nhân sự (Phase 5): 4 tài khoản quỹ (`CASH_DRAWER`, `MAIN_CASH`, `BANK_ACCOUNT`, `EWALLET_DELIVERY`), 8 danh mục chi phí Định phí/Biến phí, và 4 hồ sơ lương mẫu `staff_profiles`.

| Vai trò | Username | Mật khẩu | Mã PIN | Quyền hạn chính (Phase 0 – Phase 3) |
| --- | --- | --- | --- | --- |
| Chủ quán (`admin`) | `admin` | `admin123` | `1111` | Toàn quyền: cài đặt quán & VietQR, nhân sự, nhật ký, thực đơn, bàn, POS, hoàn tiền, sổ két, KDS, ca/PIN, kho/WAC/BOM, NCC & công nợ |
| Quản lý ca (`manager`) | `manager` | `manager123` | `2222` | Quản lý thực đơn/bàn/POS/hoàn tiền, nhân sự (trừ Admin), KDS, ca/thu chi lẻ/chốt ca PIN, kho/nhập hàng/kiểm kho/BOM, NCC & trả nợ |
| Thu ngân (`cashier`) | `cashier` | `cashier123` | `3333` | Bán hàng POS, quản lý bàn (chuyển/ghép/tách), KDS (`ready → served`), mở/thu chi lẻ/đóng ca, xem cảnh báo tồn thấp |
| Pha chế (`barista`) | `barista` | `barista123` | `4444` | Màn hình KDS realtime (`pending → preparing → ready → served`), báo hết món nhanh (`86 item`), xem nguyên liệu/cảnh báo tồn thấp |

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

# Hồi quy Phase 0 (92), Phase 1 (95), Phase 2 (80), Phase 3 (76) & Phase 4 (68) = 411/411
python3 -B tests/phase0/run_all.py
python3 -B tests/phase1/run_all.py
python3 -B tests/phase2/run_all.py
python3 -B tests/phase3/run_all.py
python3 -B tests/phase4/run_all.py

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
- **Phase 3 (Suppliers, Purchase Orders & Payables):** `/api/suppliers*`, `/api/suppliers/payables-summary`, `/api/suppliers/{id}/ingredients`, `/api/purchase-orders*`, `/api/purchase-orders/{id}/{receive,cancel,payments}`
- **Phase 3 (Inventory, Waste, Stocktakes, BOM & Cost Analysis):** `/api/ingredients*`, `/api/inventory/{waste,transactions,alerts}`, `/api/stocktakes*`, `/api/products/{id}/recipes`, `/api/recipes/cost-analysis`
- **Phase 4 (CRM, Loyalty & Promotions):** `/api/customers*`, `/api/customers/lookup?phone=...`, `/api/customers/{id}/adjust-points`, `/api/promotions*`, `/api/promotions/evaluate`
- **Phase 5 (Finance, Reports, CSV & HR):** `/api/finance/{fund-accounts,fund-accounts/transfer,transactions,transactions/manual,expense-categories,expenses,pnl}`, `/api/reports/{menu-engineering,hourly-sales,staff-performance,export.csv}`, `/api/hr/{staff-profiles,schedules,attendance,attendance/clock-in,attendance/clock-out,payroll-summary}`

Chi tiết hợp đồng API, bảng DB và checklist review xem tại [docs/PHASE_0_SUMMARY.md](docs/PHASE_0_SUMMARY.md), [docs/PHASE_1_SUMMARY.md](docs/PHASE_1_SUMMARY.md), [docs/PHASE_2_SUMMARY.md](docs/PHASE_2_SUMMARY.md), [docs/PHASE_3_SUMMARY.md](docs/PHASE_3_SUMMARY.md), [docs/PHASE_4_SUMMARY.md](docs/PHASE_4_SUMMARY.md) và [docs/PHASE_5_SUMMARY.md](docs/PHASE_5_SUMMARY.md).
