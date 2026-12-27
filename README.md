# Hệ thống Quản lý Quán Cà Phê (Cafe Management System) — v1.0

Nền tảng quản lý quán cà phê hoàn chỉnh từ **Phase 0 → Phase 6** (chi tiết kế hoạch tại [docs/CAFE_MANAGEMENT_PLAN.md](docs/CAFE_MANAGEMENT_PLAN.md)):
- **Backend**: Rust (`Axum 0.8` + `SQLx 0.8` + `Tokio`), dual-driver **SQLite (WAL)** & **PostgreSQL 16**, tự động chạy migrations khi khởi động, **graceful shutdown**, **rate limiting theo IP**, **security headers**, **SSE realtime**.
- **Frontend**: React 19 + TypeScript + Vite 6 (code-splitting `React.lazy` + `manualChunks`, **0 chunk warnings**) + **Tailwind CSS v4** (`@tailwindcss/vite`) + `react-router-dom` + `@tanstack/react-query` + `recharts` + `lucide-react` + `qrcode` (SVG 100% offline LAN).
- **Ngôn ngữ & Tiền tệ mặc định**: Tiếng Việt — **VNĐ (`₫`)** (toàn bộ tiền tệ lưu kiểu số nguyên `INTEGER` / `BIGINT`), múi giờ `Asia/Ho_Chi_Minh`.

> **Phiên bản phát hành v1.0 (Phase 0 → Phase 6):**
> - **Phase 0** — Nền tảng, Auth JWT/PIN & RBAC (`92/92 PASS`) · [PHASE_0_SUMMARY.md](docs/PHASE_0_SUMMARY.md)
> - **Phase 1** — Menu, Bàn, POS, VietQR động, In bill 80mm/58mm & Cash Ledger (`95/95 PASS`) · [PHASE_1_SUMMARY.md](docs/PHASE_1_SUMMARY.md)
> - **Phase 2** — Quầy Pha chế KDS Realtime (SSE) & Bàn giao ca 2 bên bằng PIN (`80/80 PASS`) · [PHASE_2_SUMMARY.md](docs/PHASE_2_SUMMARY.md)
> - **Phase 3** — Kho Nguyên liệu, Giá vốn WAC/BOM & Nhà cung cấp / Công nợ (`76/76 PASS`) · [PHASE_3_SUMMARY.md](docs/PHASE_3_SUMMARY.md)
> - **Phase 4** — Khách hàng CRM, Tích điểm / Hạng thành viên & Khuyến mãi (`68/68 PASS`) · [PHASE_4_SUMMARY.md](docs/PHASE_4_SUMMARY.md)
> - **Phase 5** — Sổ quỹ Đa tài khoản, Chi phí, Báo cáo P&L / Điểm hòa vốn, Menu Engineering, CSV & Nhân sự / Chấm công PIN (`68/68 PASS`) · [PHASE_5_SUMMARY.md](docs/PHASE_5_SUMMARY.md)
> - **Phase 6** — QR Order tự gọi món tại bàn (offline SVG QR), Sao lưu & Kiểm tra toàn vẹn DB (`VACUUM INTO` / `pg_dump` / Verify / Download), Rate Limiting, Security Headers, Graceful Shutdown, Nginx SSE & Code Splitting · [PHASE_6_SUMMARY.md](docs/PHASE_6_SUMMARY.md)
>
> **Hướng dẫn Sử dụng (User Manual đầy đủ kèm 20 ảnh thao tác thực tế):** **[docs/USER_MANUAL.md](docs/USER_MANUAL.md)** — dành cho Chủ quán, Quản lý ca, Thu ngân, Pha chế & Khách QR Order.  
> **Hướng dẫn triển khai thực tế tại quán & production:** **[docs/DEPLOYMENT_GUIDE.md](docs/DEPLOYMENT_GUIDE.md)**.

## Hướng dẫn Sử dụng Nhanh

Toàn bộ quy trình vận hành thực tế đã được biên soạn bằng Tiếng Việt kèm **20 ảnh chụp màn hình sắc nét** tại **[docs/USER_MANUAL.md](docs/USER_MANUAL.md)**, bao gồm:
- Phân quyền 4 vai trò, đăng nhập Mật khẩu & bàn phím **Mã PIN** cho máy POS
- **Tổng quan Dashboard**, **Sơ đồ bàn**, **POS cảm ứng**, **VietQR động**, **Split Payment** & in bill nhiệt `80mm`/`58mm`
- **Quầy Pha chế Realtime (Barista KDS)**, báo hết món `86 item`, **Sổ cái Tiền mặt theo Hóa đơn**
- **Quản lý Ca**, kiểm đếm mệnh giá VNĐ `500k → 1k`, bàn giao PIN 2 bên & **Z-Report**
- **Công thức BOM / Giá vốn WAC**, **Kho nguyên liệu**, **Nhà cung cấp & Công nợ VietQR**
- **CRM Tích điểm / Khuyến mãi**, **Báo cáo P&L / Điểm hòa vốn / Sổ quỹ / Menu Engineering / CSV**
- **Chấm công nhanh PIN / Lịch phân ca / Bảng lương**, **QR Order tại bàn**, **Sao lưu DB** & **FAQ xử lý sự cố**

## Cấu trúc thư mục

```text
dashboard/
├── docs/
│   ├── CAFE_MANAGEMENT_PLAN.md  # Kế hoạch tổng thể v2 (Phase 0 -> 6)
│   ├── DEPLOYMENT_GUIDE.md      # Hướng dẫn triển khai LAN SQLite / Docker Postgres / Go-Live
│   ├── PHASE_0_SUMMARY.md       # ... PHASE_5_SUMMARY.md
│   └── PHASE_6_SUMMARY.md       # Tài liệu kỹ thuật Phase 6 (QR Order, Backup & Hardening)
├── backend/
│   ├── Cargo.toml
│   ├── Dockerfile
│   ├── .env.example
│   ├── migrations/
│   │   ├── sqlite/              # 8 migrations SQLite (Phase 0–6)
│   │   └── postgres/            # 8 migrations PostgreSQL song song (Phase 0–6)
│   └── src/
│       ├── main.rs              # Startup, QR token backfill, graceful shutdown (SIGTERM/Ctrl+C)
│       ├── config.rs            # DATABASE_URL, JWT_SECRET, AUTH_RATE_LIMIT_PER_MIN, BACKUP_DIR
│       ├── auth/                # Argon2, JWT, RBAC extractor, sliding-window RateLimiter & headers
│       ├── realtime/            # RealtimeHub (tokio::sync::broadcast) cho SSE
│       ├── db/                  # DbPool (Sqlite | Postgres) + domain repositories + backups
│       ├── models/              # Struct domain & DTO (gồm qr_order & system)
│       ├── routes/              # REST API, Public QR API, SSE & System/Backup endpoints
│       └── tests.rs             # 24 integration tests (Phase 0–6)
├── frontend/
│   ├── Dockerfile
│   ├── nginx.conf               # Gzip, security headers, SSE /api/kds/stream (no buffering), SPA
│   ├── vite.config.ts           # manualChunks (react-vendor, recharts, lucide, qrcode)
│   └── src/
│       ├── App.tsx              # React.lazy + Suspense + route công khai /order/:qrToken
│       ├── api/client.ts        # Fetch client, public QR client, blob download & SSE URL
│       ├── hooks/               # useRealtimeEvents (KDS, Ca & QR Order events)
│       ├── components/          # ProtectedRoute, PaymentModal, ThermalReceipt, ShiftZReportReceipt, RecipeBomModal
│       ├── pages/               # Overview, POS, Tables, QrOrder, Menu, Orders, KDS, Shifts, Inventory, Suppliers, Customers, Finance, Hr, Users, Settings, AuditLogs
│       └── utils/format.ts
├── tests/phase0..phase5/        # 6 bộ kiểm thử QA độc lập (479 test cases)
├── docker-compose.yml           # Full stack: Frontend + Backend + PostgreSQL + Backup volume
├── docker-compose.sqlite.yml    # Full stack: Frontend + Backend + SQLite volume
└── Makefile
```

## 1. Tài khoản Demo & Dữ liệu mẫu (khi `SEED_DEMO_DATA=true`)

Khi khởi động trên database trống, backend tự động seed (idempotent):
- 4 tài khoản mẫu (`admin`, `manager`, `cashier`, `barista`) & cấu hình quán (`Cà Phê Mộc — Flagship`).
- Thực đơn: 5 danh mục, 15 món Việt Nam, Size `S`/`M`/`L`, 3 nhóm tùy chọn (`Mức đường`, `Mức đá`, `Topping`).
- Sơ đồ bàn: 3 khu vực (`Tầng 1`, `Tầng 2`, `Sân vườn`), 12 bàn (tự động cấp `qr_token` riêng).
- Kho, NCC & BOM: 3 NCC (có VietQR), 12 nguyên liệu WAC, công thức BOM cho 6 món chủ lực.
- CRM & Khuyến mãi: 4 khách hàng (`member`/`silver`/`gold`), Voucher `CHAOBAN15`, Happy Hour `14h–17h`, Combo sáng.
- Tài chính & Nhân sự: 4 tài khoản quỹ (`CASH_DRAWER`, `MAIN_CASH`, `BANK_ACCOUNT`, `EWALLET_DELIVERY`), 8 danh mục Định phí/Biến phí, 4 hồ sơ lương `staff_profiles`.

| Vai trò | Username | Mật khẩu | Mã PIN | Quyền hạn chính |
| --- | --- | --- | --- | --- |
| Chủ quán (`admin`) | `admin` | `admin123` | `1111` | Toàn quyền hệ thống, cài đặt quán & **sao lưu/verify/tải DB** |
| Quản lý ca (`manager`) | `manager` | `manager123` | `2222` | Vận hành, thực đơn, bàn & đổi mã QR, kho/NCC, tài chính P&L, báo cáo, nhân sự |
| Thu ngân (`cashier`) | `cashier` | `cashier123` | `3333` | POS, **duyệt QR Order**, bàn, KDS (`ready → served`), mở/đóng ca |
| Pha chế (`barista`) | `barista` | `barista123` | `4444` | Màn hình KDS realtime, báo hết món nhanh (`86 item`), xem tồn thấp |

> **Cảnh báo Production:** Đặt `SEED_DEMO_DATA=false`, đổi `JWT_SECRET` ≥ 32 ký tự, đổi mật khẩu/PIN mặc định và đặt `AUTH_RATE_LIMIT_PER_MIN=60`. Xem thêm [docs/DEPLOYMENT_GUIDE.md](docs/DEPLOYMENT_GUIDE.md).

## 2. Chạy Dev Local (mặc định SQLite)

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

Mở `http://localhost:5173`. Trang gọi món QR công khai có dạng `http://localhost:5173/order/<qr_token>` (lấy từ nút **QR** trong trang `/tables`).

## 3. Chạy Production với Docker Compose

```bash
# Full stack với PostgreSQL (kèm healthcheck, rate limit 60 req/phút, Nginx SSE & backups volume)
docker compose up -d --build

# Full stack gọn nhẹ với SQLite (cho 1 quán LAN nội bộ)
docker compose -f docker-compose.sqlite.yml up -d --build
```

## 4. Kiểm thử & Build

```bash
# Backend unit & integration tests (Phase 0–6: 24/24 PASS)
cd backend && cargo build && cargo test

# Hồi quy toàn bộ 6 bộ black-box Phase 0–5 (479/479 PASS)
python3 -B tests/phase0/run_all.py
python3 -B tests/phase1/run_all.py
python3 -B tests/phase2/run_all.py
python3 -B tests/phase3/run_all.py
python3 -B tests/phase4/run_all.py
python3 -B tests/phase5/run_all.py

# Frontend type-check & production build (code splitting, 0 chunk warnings)
cd frontend && npm run build
```

## 5. Nhóm API Endpoints Đầy đủ (Phase 0 → Phase 6)

- **Phase 0 (Auth, RBAC, Settings, Audit):** `/api/health`, `/api/auth/{login,pin-login,me}`, `/api/users*`, `/api/settings`, `/api/audit-logs`, `/api/dashboard/overview`
- **Phase 1 (Menu, Tables, POS & Cash Ledger):** `/api/menu/pos`, `/api/categories*`, `/api/products*`, `/api/modifier-groups*`, `/api/zones*`, `/api/tables*`, `/api/orders*`, `/api/cash-ledger`, `/api/dashboard/sales-summary`
- **Phase 2 (Realtime Barista KDS & Shifts):** `/api/kds/{stream,queue,items/*/status,orders/*/status}`, `/api/shifts*`
- **Phase 3 (Suppliers, Inventory, WAC & BOM):** `/api/suppliers*`, `/api/purchase-orders*`, `/api/ingredients*`, `/api/inventory/{waste,transactions,alerts}`, `/api/stocktakes*`, `/api/products/{id}/recipes`, `/api/recipes/cost-analysis`
- **Phase 4 (CRM, Loyalty & Promotions):** `/api/customers*`, `/api/customers/lookup`, `/api/promotions*`, `/api/promotions/evaluate`
- **Phase 5 (Finance, Reports, CSV & HR):** `/api/finance/{fund-accounts,fund-accounts/transfer,transactions,transactions/manual,expense-categories,expenses,pnl}`, `/api/reports/{menu-engineering,hourly-sales,staff-performance,export.csv}`, `/api/hr/{staff-profiles,schedules,attendance,payroll-summary}`
- **Phase 6 (QR Order & System Backup — Admin):** `/api/tables/{id}/qr-token/rotate`, `/api/public/qr/{qr_token}/{menu,orders,requests/*}`, `/api/qr-orders*`, `/api/system/{info,backups,backups/*/verify,backups/*/download}`
