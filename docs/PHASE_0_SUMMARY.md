# Tài liệu Kỹ thuật & Hướng dẫn Review — Phase 0
# Chuẩn hóa Nền tảng, Tailwind CSS & Phân quyền (Auth/RBAC)

> **Dự án:** Hệ thống Quản lý Quán Cà Phê (Cafe Management System)  
> **Trạng thái:** Hoàn thành triển khai & kiểm thử Phase 0 (chờ người dùng / AI review trước khi sang Phase 1)  
> **Tài liệu gốc:** [CAFE_MANAGEMENT_PLAN.md](CAFE_MANAGEMENT_PLAN.md)  
> **Ngôn ngữ / Tiền tệ / Múi giờ mặc định:** Tiếng Việt · `VNĐ (₫)` (số nguyên `INTEGER` / `BIGINT`) · `Asia/Ho_Chi_Minh`

---

## 1. Tổng quan Mục tiêu & Phạm vi Phase 0

### Đã triển khai trong Phase 0
- **Backend (Rust — Axum 0.8 + SQLx 0.8 + Tokio):**
  - Dọn dẹp hoàn toàn module mẫu `items` cũ (`db/items.rs`, `routes/items.rs`, loại bỏ bảng `items` bằng migration mới).
  - Tái cấu trúc `backend/src/` theo domain rõ ràng: `auth/`, `db/`, `models/`, `routes/`, `config.rs`, `error.rs`, `tests.rs`.
  - Bổ sung crates `argon2 = "0.5"`, `jsonwebtoken = "9"`, `rand = "0.8"` (và dev-deps `tower`, `http-body-util`).
  - Migration song song cho **SQLite** và **PostgreSQL** (`20261227000001_phase0_foundation.sql`) với 3 bảng nền tảng: `users`, `store_settings`, `audit_logs`.
  - Hệ thống xác thực **JWT** + đăng nhập nhanh bằng **mã PIN 4–6 số** + mã hóa **Argon2** + phân quyền **RBAC 4 vai trò** (`admin`, `manager`, `cashier`, `barista`).
  - Đầy đủ API quản lý nhân sự (`/api/users`), cài đặt quán & ngân hàng VietQR (`/api/settings`), tổng quan theo vai trò (`/api/dashboard/overview`), nhật ký thao tác phân trang (`/api/audit-logs`).
  - Tự động seed dữ liệu mẫu khi DB trống (`SEED_DEMO_DATA=true`): 4 tài khoản demo + 1 bản ghi `store_settings` tiếng Việt + audit log `system.seed`.
  - Bộ integration tests HTTP end-to-end chạy trên SQLite in-memory (5/5 test passed, 0 warnings).
- **Frontend (React 19 + TypeScript + Vite 6 + Tailwind CSS v4):**
  - Cài đặt & cấu hình `tailwindcss`, `@tailwindcss/vite`, `react-router-dom`, `@tanstack/react-query`, `recharts` (kèm `lucide-react` sẵn có).
  - Thiết kế theme quán cà phê ấm áp, hiện đại (`cream`, `espresso`, `roast` amber) bằng Tailwind v4 `@theme` và font `Be Vietnam Pro`.
  - Tiện ích định dạng tiếng Việt: `formatVnd`, `formatDateTimeVN`, `formatDateVN`, danh sách ngân hàng `VIETQR_BANKS`, helper tạo URL xem trước VietQR.
  - `AuthContext` + API client tự gắn Bearer token, xử lý `401` (thu hồi phiên mượt mà) và `403` (màn hình không có quyền tiếng Việt).
  - Các màn hình Phase 0: **Đăng nhập** (`/login` — 2 tab Mật khẩu & Bàn phím số PIN cảm ứng), **Layout quản trị** (`AdminLayout`), **Tổng quan** (`/`), **Nhân sự & Tài khoản** (`/users`), **Cài đặt quán & VietQR** (`/settings` kèm xem trước bill `80mm`/`58mm` + QR), **Nhật ký thao tác** (`/audit-logs`), và trang giới thiệu lộ trình (`/roadmap/:section`) cho các mục Phase 1–5.
- **Tài liệu & Docker:** Cập nhật `README.md`, `.env.example`, `backend/.env.example`, `backend/Dockerfile`, `docker-compose.yml`, `docker-compose.sqlite.yml`.

### Chưa triển khai (Ranh giới sang Phase 1–5)
- **Không** có bảng/API thực đơn, size, topping, khu vực/bàn, đơn hàng POS, thanh toán thực tế hay `cash_ledger` → thuộc **Phase 1**.
- **Không** có KDS SSE realtime, mở/đóng ca, kiểm đếm mệnh giá VNĐ hay bàn giao ca 2 bên bằng PIN → thuộc **Phase 2**.
- **Không** có kho nguyên liệu, công thức BOM, giá vốn WAC, nhà cung cấp & công nợ → thuộc **Phase 3**.
- **Không** có CRM, tích điểm, voucher/khuyến mãi → thuộc **Phase 4**.
- **Không** có sổ quỹ đa tài khoản, chi phí vận hành, P&L hay chấm công nhân sự → thuộc **Phase 5**.
- Các mục tương ứng trên Sidebar chỉ đóng vai trò điều hướng lộ trình (dẫn tới `/roadmap/:section`), **không tạo dữ liệu giả**.

---

## 2. Kiến trúc & Sơ đồ Luồng

### 2.1. Luồng Xác thực (JWT / PIN) & Kiểm tra RBAC

```mermaid
sequenceDiagram
    actor User as Nhân viên / Chủ quán
    participant FE as React Frontend (AuthContext)
    participant API as Axum API (routes)
    participant Auth as AuthUser Extractor
    participant DB as DbPool (SQLite / Postgres)

    alt Đăng nhập mật khẩu
        User->>FE: Nhập username + password
        FE->>API: POST /api/auth/login
        API->>DB: find_user_record_by_username()
        API->>API: Argon2 verify (spawn_blocking)
    else Đăng nhập nhanh bằng PIN (POS dùng chung)
        User->>FE: Chạm bàn phím số (4–6 số)
        FE->>API: POST /api/auth/pin-login
        API->>DB: find_active_user_by_pin()
        API->>API: Argon2 verify ứng viên active (spawn_blocking)
    end

    API->>API: Kiểm tra is_active == true, ký JWT (HS256)
    API->>DB: Ghi audit_logs (auth.login / auth.pin_login)
    API-->>FE: 200 { token, expires_in_hours, user }
    FE->>FE: Lưu token localStorage ("cafe_auth_token")

    Note over FE,DB: Mọi request được bảo vệ sau đó
    FE->>API: Request + Header Authorization: Bearer <token>
    API->>Auth: FromRequestParts<AppState>
    Auth->>Auth: decode_token() (chữ ký + hạn exp)
    Auth->>DB: find_user_record_by_id(claims.sub)
    Auth->>Auth: Xác nhận user tồn tại & is_active == true
    Auth->>API: Inject AuthUser (role mới nhất từ DB)
    API->>API: auth.require_roles([...])
    alt Đủ quyền
        API-->>FE: 200/201 JSON response
    else Thiếu quyền
        API-->>FE: 403 { "error": "Bạn không có quyền..." }
    else Token sai / hết hạn / bị khóa
        API-->>FE: 401 -> AuthContext tự xóa phiên & chuyển /login
    end
```

### 2.2. Kiến trúc Dual-Driver (`DbPool`)

```mermaid
flowchart LR
    ENV["DATABASE_URL"] --> Detect{"DbPool::connect()"}
    Detect -->|"sqlite:..."| SQLite[("SQLite Pool (max=5, WAL, FK=ON)")]
    Detect -->|"postgres://..."| PG[("PostgreSQL Pool (max=10)")]
    SQLite --> MigS["migrations/sqlite/*.sql"]
    PG --> MigP["migrations/postgres/*.sql"]
    MigS --> Repo["db/{users,settings,audit}.rs"]
    MigP --> Repo
```

### 2.3. Cấu trúc Thư mục Sau Phase 0

```text
dashboard/
├── backend/
│   ├── Cargo.toml                     # Đổi tên crate -> cafe-management-backend
│   ├── Dockerfile                     # Binary: cafe-management-backend
│   ├── .env.example                   # Bổ sung JWT_SECRET, JWT_EXPIRES_HOURS, STORE_TIMEZONE
│   ├── migrations/
│   │   ├── sqlite/
│   │   │   ├── 20260101000001_init.sql                # Giữ nguyên (tránh lệch checksum)
│   │   │   └── 20261227000001_phase0_foundation.sql   # Drop items + tạo 3 bảng nền tảng
│   │   └── postgres/
│   │       ├── 20260101000001_init.sql
│   │       └── 20261227000001_phase0_foundation.sql
│   └── src/
│       ├── main.rs                    # Khởi động, cảnh báo JWT mặc định, migrate, seed, serve
│       ├── config.rs                  # Đọc cấu hình env + Config::for_test()
│       ├── error.rs                   # AppError -> HTTP status + JSON tiếng Việt
│       ├── auth/
│       │   ├── mod.rs
│       │   ├── password.rs            # Argon2 hash/verify, validate_password, validate_pin
│       │   ├── jwt.rs                 # Claims, encode_token, decode_token
│       │   └── extractor.rs           # AuthUser extractor + require_roles()
│       ├── db/
│       │   ├── mod.rs                 # DbPool (Sqlite|Postgres), FK=ON cho SQLite, seed tổng
│       │   ├── users.rs               # CRUD users, PIN uniqueness, bảo vệ Admin cuối
│       │   ├── settings.rs            # Upsert store_settings (id=1), seed tiếng Việt
│       │   └── audit.rs               # Ghi & truy vấn audit_logs phân trang + LEFT JOIN users
│       ├── models/
│       │   ├── mod.rs
│       │   ├── user.rs                # UserRole, UserRecord, UserPublic, DTOs
│       │   ├── settings.rs            # StoreSettings, UpdateStoreSettingsRequest
│       │   ├── audit.rs               # AuditLogEntry, AuditLogListResponse, AuditLogQuery
│       │   └── common.rs              # HealthResponse, OverviewResponse
│       ├── routes/
│       │   ├── mod.rs                 # Router /api + CORS + TraceLayer + AppState
│       │   ├── health.rs              # GET /api/health
│       │   ├── auth.rs                # login, pin-login, me
│       │   ├── users.rs               # CRUD users + RBAC chống Manager leo thang lên Admin
│       │   ├── settings.rs            # settings GET/PUT + dashboard/overview
│       │   └── audit.rs               # GET /api/audit-logs
│       └── tests.rs                   # 5 HTTP integration tests (SQLite in-memory)
├── frontend/
│   ├── package.json                   # cafe-management-frontend
│   ├── vite.config.ts                 # Tích hợp @tailwindcss/vite + proxy /api
│   ├── index.html                     # lang="vi", Be Vietnam Pro font
│   └── src/
│       ├── index.css                  # Tailwind v4 @import + @theme (cream/espresso/roast)
│       ├── main.tsx
│       ├── App.tsx                    # QueryClient + BrowserRouter + AuthProvider + Routes
│       ├── api/client.ts              # Fetch wrapper, Bearer token, 401/403 handler
│       ├── contexts/AuthContext.tsx   # Trạng thái auth, login, pinLogin, logout, hasRole
│       ├── components/ProtectedRoute.tsx
│       ├── layouts/AdminLayout.tsx    # Espresso sidebar phân quyền, mobile drawer, DB health
│       ├── pages/
│       │   ├── LoginPage.tsx          # Tab Mật khẩu + Bàn phím PIN cảm ứng + dev hints
│       │   ├── OverviewPage.tsx       # KPI theo vai trò, thông tin quán, Recharts lộ trình
│       │   ├── UsersPage.tsx          # CRUD nhân sự, khóa/mở, đặt lại mật khẩu/PIN
│       │   ├── SettingsPage.tsx       # Cấu hình quán, VietQR preview, mẫu bill 80mm/58mm
│       │   ├── AuditLogsPage.tsx      # Tra cứu, lọc, phân trang & modal JSON chi tiết
│       │   └── RoadmapPage.tsx        # Giới thiệu các phân hệ Phase 1–5
│       ├── types/index.ts
│       └── utils/format.ts            # formatVnd, formatDateTimeVN, VIETQR_BANKS, role meta
└── docs/
    ├── CAFE_MANAGEMENT_PLAN.md
    └── PHASE_0_SUMMARY.md
```

---

## 3. Database Schema & Migrations

Migration mới: `backend/migrations/{sqlite,postgres}/20261227000001_phase0_foundation.sql`.

### 3.1. Bảng `users`
| Cột | SQLite | PostgreSQL | Ràng buộc / Ghi chú |
| --- | --- | --- | --- |
| `id` | `TEXT` | `TEXT` | `PRIMARY KEY NOT NULL` (UUID v4) |
| `username` | `TEXT` | `TEXT` | `NOT NULL UNIQUE` (chuẩn hóa lowercase) |
| `full_name` | `TEXT` | `TEXT` | `NOT NULL` |
| `role` | `TEXT` | `TEXT` | `CHECK (role IN ('admin','manager','cashier','barista'))` |
| `password_hash` | `TEXT` | `TEXT` | `NOT NULL` (Argon2id — không bao giờ trả ra API) |
| `pin_hash` | `TEXT` | `TEXT` | Nullable (Argon2id — API chỉ trả `has_pin: bool`) |
| `is_active` | `INTEGER` | `BOOLEAN` | `DEFAULT 1` / `DEFAULT TRUE` (SQLite có thêm `CHECK (is_active IN (0,1))`) |
| `created_at` | `TEXT` | `TIMESTAMPTZ` | `NOT NULL` (UTC ISO-8601) |
| `updated_at` | `TEXT` | `TIMESTAMPTZ` | `NOT NULL` (UTC ISO-8601) |

- **Chỉ mục:** `idx_users_role`, `idx_users_is_active`, `idx_users_created_at`.

### 3.2. Bảng `store_settings` (Cấu hình 1 quán — singleton `id = 1`)
| Cột | SQLite | PostgreSQL | Ràng buộc / Ghi chú |
| --- | --- | --- | --- |
| `id` | `INTEGER` | `INTEGER` | `PRIMARY KEY NOT NULL CHECK (id = 1)` |
| `store_name` | `TEXT` | `TEXT` | `NOT NULL` |
| `address` | `TEXT` | `TEXT` | `NOT NULL DEFAULT ''` |
| `phone` | `TEXT` | `TEXT` | `NOT NULL DEFAULT ''` |
| `bank_bin` | `TEXT` | `TEXT` | `NOT NULL DEFAULT ''` (VD `970422` cho MB Bank) |
| `bank_account_no` | `TEXT` | `TEXT` | `NOT NULL DEFAULT ''` (loại bỏ khoảng trắng khi lưu) |
| `bank_account_name` | `TEXT` | `TEXT` | `NOT NULL DEFAULT ''` (tự động `UPPERCASE` khi lưu) |
| `vat_percent` | `INTEGER` | `INTEGER` | `DEFAULT 0 CHECK (vat_percent >= 0 AND vat_percent <= 100)` |
| `receipt_paper_width` | `TEXT` | `TEXT` | `DEFAULT '80mm' CHECK (receipt_paper_width IN ('80mm','58mm'))` |
| `receipt_footer` | `TEXT` | `TEXT` | `NOT NULL DEFAULT ''` |
| `timezone` | `TEXT` | `TEXT` | `NOT NULL DEFAULT 'Asia/Ho_Chi_Minh'` |
| `updated_at` | `TEXT` | `TIMESTAMPTZ` | `NOT NULL` |

### 3.3. Bảng `audit_logs`
| Cột | SQLite | PostgreSQL | Ràng buộc / Ghi chú |
| --- | --- | --- | --- |
| `id` | `TEXT` | `TEXT` | `PRIMARY KEY NOT NULL` (UUID v4) |
| `user_id` | `TEXT` | `TEXT` | Nullable, `REFERENCES users(id) ON DELETE SET NULL` |
| `action` | `TEXT` | `TEXT` | `NOT NULL` (VD `auth.login`, `user.create`, `settings.update`) |
| `entity_type` | `TEXT` | `TEXT` | `NOT NULL` (`user`, `store_settings`, `system`) |
| `entity_id` | `TEXT` | `TEXT` | Nullable |
| `details_json` | `TEXT` | `TEXT` | `NOT NULL DEFAULT '{}'` (tuyệt đối không lưu password/PIN) |
| `created_at` | `TEXT` | `TIMESTAMPTZ` | `NOT NULL` |

- **Chỉ mục:** `idx_audit_logs_created_at`, `idx_audit_logs_user_id`, `idx_audit_logs_action`, `idx_audit_logs_entity_type`.

### Lưu ý đồng bộ SQLite ↔ PostgreSQL
1. **Giữ nguyên `20260101000001_init.sql`:** Việc xóa `items` được thực hiện qua `DROP TABLE IF EXISTS items;` trong migration mới để tránh lỗi checksum mismatch với DB local cũ (`backend/data/dashboard.db`).
2. **Foreign Keys SQLite:** Đã bật `.foreign_keys(true)` trong `SqliteConnectOptions` để đồng nhất hành vi `ON DELETE SET NULL` với PostgreSQL.
3. **Boolean & Integer:** `bool` trong Rust map sạch sang SQLite `INTEGER (0/1)` và PostgreSQL `BOOLEAN`. `i32` map sạch sang `INTEGER` của cả 2 driver. `COUNT(*)` luôn `CAST(... AS BIGINT)` cho `i64`.
4. **Search không phân biệt hoa thường:** Tách nhánh SQLite `LOWER(col) LIKE LOWER(?)` và PostgreSQL `col ILIKE $1`.
5. **Điểm cần lưu ý ở câu query `user_stats()`:** Hiện dùng `SUM(CASE WHEN is_active THEN 1 ELSE 0 END)`. Khi test trên PostgreSQL thật, biểu thức này chuẩn ANSI SQL (`BOOLEAN`). Trên SQLite, `1/0` cũng được đánh giá truthy/falsy hợp lệ (đã xác nhận qua `cargo test`).

---

## 4. Danh sách API Endpoints & Hợp đồng Dữ liệu

Mọi lỗi đều trả về JSON thống nhất:
```json
{ "error": "Thông báo lỗi rõ ràng bằng tiếng Việt" }
```

| HTTP | Endpoint | Role yêu cầu | Mô tả |
| --- | --- | --- | --- |
| `GET` | `/api/health` | Public | Trả về trạng thái server, `app_name`, `version`, `db_driver`, `timezone` |
| `POST` | `/api/auth/login` | Public | Đăng nhập bằng `username` + `password` |
| `POST` | `/api/auth/pin-login` | Public | Đăng nhập nhanh bằng `pin` (4–6 chữ số) |
| `GET` | `/api/auth/me` | Mọi user đã đăng nhập | Lấy thông tin user hiện tại |
| `GET` | `/api/dashboard/overview` | Mọi user đã đăng nhập | Dữ liệu trang Tổng quan (chỉ trả KPI nhân sự/audit cho `admin`/`manager`) |
| `GET` | `/api/settings` | Mọi user đã đăng nhập | Đọc cài đặt quán & cấu hình VietQR |
| `PUT` | `/api/settings` | `admin` | Cập nhật cài đặt quán & ghi `audit_logs` (`settings.update`) |
| `GET` | `/api/users` | `admin`, `manager` | Danh sách nhân sự (`?search=&role=&is_active=`) |
| `POST` | `/api/users` | `admin`, `manager`* | Tạo nhân sự (*Manager không được tạo `admin`) |
| `GET` | `/api/users/{id}` | `admin`, `manager` | Chi tiết nhân sự |
| `PUT`/`PATCH` | `/api/users/{id}` | `admin`, `manager`* | Cập nhật hồ sơ, vai trò, trạng thái, mật khẩu/PIN (*Manager không sửa/nâng lên `admin`) |
| `PATCH` | `/api/users/{id}/status` | `admin`, `manager`* | Khóa / mở khóa tài khoản (chặn tự khóa & khóa Admin cuối cùng) |
| `POST` | `/api/users/{id}/password` | `admin`, `manager`* | Đặt lại mật khẩu (≥ 6 ký tự) |
| `POST` | `/api/users/{id}/pin` | `admin`, `manager`* | Đặt hoặc gỡ mã PIN (`{ "pin": null }`) |
| `GET` | `/api/audit-logs` | `admin`, `manager` | Danh sách nhật ký (`?page=&page_size=&action=&entity_type=&user_id=&search=`) |

### Payload mẫu tiêu biểu

**`GET /api/health` → `200 OK`**
```json
{
  "status": "ok",
  "app_name": "Cafe Management System",
  "version": "0.1.0",
  "db_driver": "sqlite",
  "timezone": "Asia/Ho_Chi_Minh"
}
```

**`POST /api/auth/login` (hoặc `/api/auth/pin-login`) → `200 OK`**
```json
// Request (login): { "username": "admin", "password": "admin123" }
// Request (pin-login): { "pin": "3333" }
{
  "token": "eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9...",
  "expires_in_hours": 24,
  "user": {
    "id": "uuid",
    "username": "admin",
    "full_name": "Nguyễn Minh Quản",
    "role": "admin",
    "has_pin": true,
    "is_active": true,
    "created_at": "2026-12-27T02:19:24.849Z",
    "updated_at": "2026-12-27T02:19:24.849Z"
  }
}
```

**`PUT /api/settings` → `200 OK` (chỉ `admin`)**
```json
{
  "store_name": "Cà Phê Mộc — Flagship",
  "address": "123 Nguyễn Huệ, Quận 1, TP. Hồ Chí Minh",
  "phone": "0901 234 567",
  "bank_bin": "970422",
  "bank_account_no": "0901234567",
  "bank_account_name": "NGUYEN MINH QUAN",
  "vat_percent": 0,
  "receipt_paper_width": "80mm",
  "receipt_footer": "Cảm ơn quý khách đã ghé thăm! Hẹn gặp lại.",
  "timezone": "Asia/Ho_Chi_Minh"
}
```

**`GET /api/audit-logs?page=1&page_size=15` → `200 OK`**
```json
{
  "items": [
    {
      "id": "uuid",
      "user_id": "uuid",
      "username": "admin",
      "user_full_name": "Nguyễn Minh Quản",
      "action": "settings.update",
      "entity_type": "store_settings",
      "entity_id": "1",
      "details_json": "{\"store_name\":\"...\",\"vat_percent\":8,...}",
      "created_at": "2026-12-27T02:20:00Z"
    }
  ],
  "total": 1,
  "page": 1,
  "page_size": 15,
  "total_pages": 1
}
```

### Mã lỗi HTTP chuẩn
- `400 Bad Request`: Dữ liệu không hợp lệ (mật khẩu < 6 ký tự, PIN không phải 4–6 chữ số, VAT ngoài `0..=100`, khổ giấy khác `80mm`/`58mm`, tự khóa chính mình, khóa/hạ quyền Admin cuối cùng).
- `401 Unauthorized`: Thiếu/sai Bearer token, token hết hạn, sai tài khoản/mật khẩu/PIN, hoặc tài khoản đã bị khóa.
- `403 Forbidden`: Đã đăng nhập nhưng vai trò không đủ quyền (hoặc Manager cố tạo/sửa/nâng quyền Admin).
- `404 Not Found`: Không tìm thấy bản ghi.
- `409 Conflict`: Trùng `username` hoặc trùng mã `PIN` với nhân viên khác.

---

## 5. Giao diện Frontend & Phân quyền UI

### 5.1. Routes & Quyền truy cập
| Route | Component | Quyền | Ghi chú |
| --- | --- | --- | --- |
| `/login` | `LoginPage` | Public | 2 tab: Tài khoản & Mã PIN nhanh (`?mode=pin`), bàn phím số cảm ứng + phím cứng, gợi ý tài khoản demo chỉ hiển thị khi `import.meta.env.DEV` |
| `/` | `OverviewPage` | Mọi role | Chào mừng theo vai trò, thông tin quán, trạng thái DB/VietQR/VAT, lối tắt & biểu đồ tiến độ Phase (Recharts) |
| `/users` | `UsersPage` | `admin`, `manager` | Lọc, tìm kiếm, tạo/sửa, đặt lại mật khẩu, đặt/gỡ PIN, khóa/mở tài khoản |
| `/audit-logs` | `AuditLogsPage` | `admin`, `manager` | Lọc theo hành động/đối tượng/từ khóa, phân trang, xem JSON đẹp |
| `/settings` | `SettingsPage` | `admin` | Thông tin quán, ngân hàng VietQR (preview QR), VAT, khổ giấy `80mm`/`58mm` (preview bill nhiệt) |
| `/roadmap/:section` | `RoadmapPage` | Mọi role (menu lọc theo role) | Mô tả hạng mục sẽ xây ở Phase 1–5 |

### 5.2. Hệ màu Tailwind CSS v4 (`frontend/src/index.css`)
- **Canvas:** `cream-50` (`#faf7f2`), `cream-100` (`#f4eee4`), borders `cream-200` / `cream-300`.
- **Sidebar & Primary CTA:** `espresso-900` (`#211612`), `espresso-950` (`#160e0b`).
- **Điểm nhấn (Brand Accent):** `roast-500` (`#d97706`), `roast-600` (`#b45309`), `roast-300` (`#fcd34d`).
- **Số liệu tiền tệ/thời gian/PIN:** dùng class `tabular-nums` để căn thẳng hàng cột.

### 5.3. Luồng `AuthContext` & `api/client.ts`
- Token được lưu trong `localStorage` dưới key `cafe_auth_token`.
- Khi tải lại trang có token sẵn, `AuthProvider` gọi `GET /api/auth/me` để đồng bộ thông tin user và vai trò mới nhất.
- Mọi request lỗi `401` (ngoại trừ `/health`, `/auth/login`, `/auth/pin-login`) tự động gọi `unauthorizedHandler` để xóa phiên, clear cache React Query và điều hướng về `/login` kèm thông báo tiếng Việt.
- Nút **"Đổi ca PIN"** ở cuối sidebar xóa phiên và nhảy thẳng sang `/login?mode=pin` — tối ưu cho máy POS dùng chung tại quầy.

---

## 6. Các Quyết định Kỹ thuật Quan trọng & Trade-offs

| Quyết định | Lý do chọn | Trade-off / Lưu ý cho phase sau |
| --- | --- | --- |
| **1. `AuthUser` truy vấn lại DB ở mỗi request** | Khóa tài khoản (`is_active = false`) hoặc đổi vai trò có hiệu lực **tức thì**, không phải chờ JWT hết hạn | Tăng 1 query `SELECT ... WHERE id = ?` theo PK trên mỗi request — rất nhẹ cho quy mô quán cà phê; nếu cần scale rất lớn ở Phase 6 có thể thêm cache ngắn hạn |
| **2. Chạy Argon2 trong `tokio::task::spawn_blocking`** | Không chặn worker threads của Tokio runtime khi verify mật khẩu/PIN | Thêm chi phí dispatch task không đáng kể so với ~20–50ms CPU của Argon2 |
| **3. Quét Argon2 để đảm bảo PIN không trùng & `pin-login`** | PIN là mật khẩu ngắn được hash bằng salt ngẫu nhiên nên không thể dùng `UNIQUE` index trực tiếp | Với quy mô quán (5–30 nhân sự) thời gian kiểm tra rất ngắn; nếu lên chuỗi hàng trăm nhân viên nên dùng `username + PIN` hoặc thêm `pin_lookup_hmac` (HMAC-SHA256 keyed bằng secret server) + UNIQUE index |
| **4. Chưa thêm Rate Limiting cho `/auth/login` & `/auth/pin-login`** | Giữ phạm vi Phase 0 gọn gàng, dễ test local | **Khuyến nghị bổ sung ở Phase 6 (hoặc khi deploy public Internet)**: lockout tạm thời / rate limit IP để chống brute-force mã PIN 4 số |
| **5. `vat_percent` lưu `INTEGER` (0–100)** | Tránh hoàn toàn sai số dấu phẩy động (`REAL`/`FLOAT`), khớp chuẩn quy định lưu số nguyên VNĐ | Đủ cho 0%, 5%, 8%, 10% tại Việt Nam |
| **6. Không lưu plaintext mật khẩu/PIN vào `audit_logs`** | Đảm bảo an toàn thông tin khi kiểm toán; chỉ ghi `password_changed: true` / `cleared: true` | Đã có assertion tự động trong `tests.rs` |
| **7. Giữ `20260101000001_init.sql` và tạo migration mới** | Không phá checksum `_sqlx_migrations` khi nâng cấp từ DB starter cũ | Sạch sẽ, an toàn khi deploy rolling |
| **8. `JWT_SECRET` mặc định dev + cảnh báo `WARN`** | Chạy local thuận tiện ngay sau clone, nhưng cảnh báo rõ ràng trên log nếu quên đặt secret | Khi triển khai production bắt buộc đặt `JWT_SECRET` ≥ 32 ký tự (có thể nâng cấp lên fail-fast nếu `APP_ENV=production`) |
| **9. Vite bundle chunk warning (>500kB)** | Do `recharts` nằm chung main bundle | Không ảnh hưởng chức năng; có thể tách route bằng `React.lazy` khi giao diện POS/KDS/Admin lớn dần ở Phase 1–2 |

---

## 7. Hướng dẫn Chạy, Kiểm thử & Tài khoản Demo

### Tài khoản Demo (tự seed khi `SEED_DEMO_DATA=true` & DB trống)
| Vai trò | Username | Password | PIN | Họ tên mẫu |
| --- | --- | --- | --- | --- |
| Chủ quán (`admin`) | `admin` | `admin123` | `1111` | Nguyễn Minh Quản |
| Quản lý ca (`manager`) | `manager` | `manager123` | `2222` | Trần Thị Hương |
| Thu ngân (`cashier`) | `cashier` | `cashier123` | `3333` | Lê Hoàng Nam |
| Pha chế (`barista`) | `barista` | `barista123` | `4444` | Phạm Ngọc Anh |

### Lệnh chạy Local (SQLite mặc định)
```bash
# Terminal 1 — Backend (http://localhost:8080)
cd backend && cargo run

# Terminal 2 — Frontend (http://localhost:5173, proxy /api -> :8080)
cd frontend && npm run dev
```

### Lệnh chạy Docker
```bash
# Full stack + PostgreSQL
docker compose up --build

# Full stack + SQLite
docker compose -f docker-compose.sqlite.yml up --build
```

### Kết quả Kiểm thử Đã Chạy Thực Tế
1. **Backend Integration Tests (`cd backend && cargo test`)**:
   - Build: **0 warnings**, 0 errors.
   - Kết quả: **5 passed; 0 failed** (`health_returns_app_metadata`, `auth_password_and_pin_login_and_me_work`, `rbac_enforces_role_boundaries`, `users_crud_pin_uniqueness_lock_and_audit_logs_work`, `settings_update_and_validation_work`).
2. **Frontend Type-check & Production Build (`cd frontend && npm run build`)**:
   - `tsc -b`: **0 errors**.
   - `vite build`: **thành công** (`dist/index.html`, `dist/assets/index-*.css` 45.71 kB, `dist/assets/index-*.js` 845.67 kB — lưu ý cảnh báo bundle size của `recharts`).
3. **Live Smoke Test trên SQLite thực tế (`backend/data/dashboard.db`, port `18080`)**:
   - Tự động chạy migration nâng cấp từ DB starter cũ (`DROP TABLE IF EXISTS items` + tạo 3 bảng mới).
   - Tự động seed 4 tài khoản (`admin`, `manager`, `cashier`, `barista`), `store_settings` (`Cà Phê Mộc — Flagship`), và log `system.seed`.
   - `GET /api/health` → `200 OK` (`Cafe Management System`, `v0.1.0`, `sqlite`, `Asia/Ho_Chi_Minh`).
   - `POST /api/auth/login` (`admin`/`admin123`) → `200 OK`, không lộ `password_hash`/`pin_hash`.
   - `POST /api/auth/pin-login` (`3333`) → `200 OK` (`cashier`).
   - `cashier` gọi `GET /api/users` → `HTTP 403`; gọi `PUT /api/settings` → `HTTP 403`.
   - `admin` gọi `GET /api/settings`, `GET /api/users` (4 tài khoản), `GET /api/audit-logs` (`total: 3` gồm `auth.pin_login`, `auth.login`, `system.seed`).

---

## 8. Checklist Review cho Con người & AI Trước khi Sang Phase 1

### Bảo mật & Phân quyền
- [ ] Đã kiểm tra không có endpoint nào trả về `password_hash` hoặc `pin_hash`?
- [ ] Đã kiểm tra `audit_logs` không chứa plaintext password hoặc mã PIN?
- [ ] Đã xác nhận `Manager` không thể tạo `Admin`, không thể chỉnh sửa/khóa `Admin` và không thể nâng quyền lên `Admin`?
- [ ] Đã xác nhận tài khoản bị khóa bị chặn **ngay lập tức** trên token JWT cũ?
- [ ] Lưu ý kế hoạch: Nếu triển khai internet/public, cần bổ sung rate limiting cho `/api/auth/pin-login` & `/api/auth/login` và bắt buộc `JWT_SECRET` mạnh + `SEED_DEMO_DATA=false`.

### Edge Cases & Dữ liệu
- [ ] Đã kiểm tra chặn tự khóa chính mình và chặn hạ quyền/khóa `Admin` cuối cùng?
- [ ] Đã kiểm tra chặn trùng mã PIN giữa 2 nhân viên?
- [ ] Đã kiểm tra `audit_logs` vẫn lưu lịch sử bình thường khi xóa user (`ON DELETE SET NULL`)?
- [ ] Chưa test runtime trực tiếp trên **PostgreSQL** trong môi trường này (chưa bật container Postgres) — khuyến nghị chạy `docker compose up --build` hoặc trỏ thử `DATABASE_URL=postgres://...` để xác nhận parity 100% trước khi lên production.

### Kiến trúc & Sẵn sàng cho Phase 1
- [ ] `store_settings` đã có đủ `bank_bin`, `bank_account_no`, `bank_account_name`, `vat_percent`, `receipt_paper_width` (`80mm`/`58mm`), `receipt_footer` cho VietQR động và in bill nhiệt ở Phase 1?
- [ ] `AuthUser` extractor đã sẵn sàng để gắn vào `orders`, `payments`, `cash_ledger` (`cashier_id` / `created_by`) trong Phase 1?
- [ ] Theme Tailwind CSS v4 (`cream`/`espresso`/`roast`) & `formatVnd` đã sẵn sàng tái sử dụng cho màn hình POS cảm ứng ở Phase 1?
- [ ] Giao diện **đã được build xanh**, khuyến nghị người dùng mở trình duyệt test nhanh UX trên Desktop & Mobile (đăng nhập mật khẩu, bàn phím PIN, tạo nhân viên, xem trước VietQR/bill 80mm–58mm) trước khi commit/sang Phase 1.
