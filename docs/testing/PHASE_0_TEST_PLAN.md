# Kế hoạch Kiểm thử & Danh sách Test Cases — Phase 0
# Hệ thống Quản lý Quán Cà Phê (Cafe Management System)

> **Mã tài liệu:** `QA-PLAN-P0-v1.0`  
> **Phạm vi:** Phase 0 — Chuẩn hóa Nền tảng, Tailwind CSS & Phân quyền (Auth/RBAC)  
> **Tài liệu tham chiếu:** [PHASE_0_SUMMARY.md](../PHASE_0_SUMMARY.md) · [CAFE_MANAGEMENT_PLAN.md](../CAFE_MANAGEMENT_PLAN.md) · [README.md](../../README.md)  
> **Bộ test tự động đi kèm:** [tests/phase0/README.md](../../tests/phase0/README.md)  
> **Trạng thái thực thi:** Chưa chạy nghiệm thu chính thức (tài liệu & script đã sẵn sàng cho session QA độc lập thực thi)

---

## 1. Thông tin Chung, Mục tiêu & Phạm vi

### 1.1. Mục tiêu Kiểm thử
1. Xác minh độc lập (black-box qua HTTP API + kiểm tra DB cô lập + kiểm tra tĩnh migration) rằng nền tảng **Phase 0** hoạt động đúng hợp đồng API, ràng buộc bảo mật và toàn vẹn dữ liệu.
2. Đảm bảo không có lỗ hổng phân quyền (**RBAC / leo thang đặc quyền**), không rò rỉ bí mật (`password_hash`, `pin_hash`, plaintext password/PIN trong API hoặc `audit_logs`), và **thu hồi phiên JWT tức thì** khi tài khoản bị khóa.
3. Đảm bảo tính nhất quán schema giữa **SQLite** và **PostgreSQL** (`backend/migrations/sqlite/` ↔ `backend/migrations/postgres/`) và khả năng tự khởi tạo/seed idempotent.
4. Cung cấp checklist chuẩn để kiểm thử giao diện tiếng Việt, luồng `401/403`, bàn phím số PIN, xem trước VietQR và mẫu bill `80mm`/`58mm`.

### 1.2. Trong Phạm vi (Phase 0)
- **Backend API (Axum 0.8 + SQLx 0.8):**
  - `GET /api/health`
  - `POST /api/auth/login`, `POST /api/auth/pin-login`, `GET /api/auth/me`
  - `GET /api/dashboard/overview`
  - `GET /api/settings`, `PUT /api/settings`
  - `GET /api/users`, `POST /api/users`, `GET /api/users/{id}`, `PUT/PATCH /api/users/{id}`, `PATCH /api/users/{id}/status`, `POST /api/users/{id}/password`, `POST /api/users/{id}/pin`
  - `GET /api/audit-logs`
- **Database & Migrations:** `users`, `store_settings` (singleton `id=1`), `audit_logs` (khóa ngoại `ON DELETE SET NULL`), dọn dẹp bảng mẫu `items` cũ, seed idempotent.
- **Bảo mật:** Argon2 password/PIN hashing, HS256 JWT, `AuthUser` live DB lookup, RBAC 4 vai trò (`admin`, `manager`, `cashier`, `barista`).
- **Frontend (React 19 + TypeScript + Vite 6 + Tailwind CSS v4):** build/type-check, `/login` (2 tab Mật khẩu & PIN), `/`, `/users`, `/settings`, `/audit-logs`, `/roadmap/:section`, `ProtectedRoute` (401/403), `AdminLayout` sidebar & responsive.

### 1.3. Ngoài Phạm vi (Ranh giới Phase 1–5)
- Thực đơn, size, topping, khu vực/bàn, POS bán hàng, thanh toán thực tế, in bill thật và `cash_ledger` → **Phase 1**.
- Màn hình pha chế KDS (SSE realtime), mở/đóng ca, kiểm đếm mệnh giá VNĐ và bàn giao ca 2 bên bằng PIN → **Phase 2**.
- Kho nguyên liệu, công thức BOM, giá vốn WAC, nhà cung cấp & công nợ → **Phase 3**.
- CRM khách hàng, tích điểm, voucher/khuyến mãi → **Phase 4**.
- Sổ quỹ đa tài khoản, chi phí định/biến phí, báo cáo P&L, phân ca & chấm công → **Phase 5**.
- Rate limiting chống brute-force / production WAF hardening → khuyến nghị cho **Phase 6** (ghi nhận tại Mục 7.2).

---

## 2. Chiến lược Kiểm thử

| Lớp kiểm thử | Phương pháp & Công cụ | Mục tiêu chính |
| --- | --- | --- |
| **1. Black-Box HTTP API Integration** | Python 3 standard library (`urllib.request`) gọi qua HTTP thật vào server backend | Hợp đồng status code, cấu trúc JSON, validation, CRUD, filter, pagination, error handling tiếng Việt |
| **2. Security & RBAC Matrix** | Bộ kịch bản tự động thử chéo 4 vai trò + unauthenticated + JWT giả/hết hạn/thu hồi | Ngăn leo thang đặc quyền (`manager`→`admin`), bảo vệ Admin cuối, thu hồi phiên tức thì, không rò rỉ hash/secret |
| **3. Bootstrapping & SQLite DB Audit** | Spawn backend trên file SQLite tạm `/tmp/cafe_p0_qa_*/test.db`, kiểm tra qua `sqlite3` stdlib & restart server | Migration sạch, `items` bị xóa, hash Argon2, seed idempotent, `SEED_DEMO_DATA=false`, khóa ngoại `ON DELETE SET NULL` |
| **4. Static Migration Parity** | Phân tích cú pháp tĩnh các file `.sql` trong `backend/migrations/{sqlite,postgres}/` | Đồng bộ danh sách file, bảng, cột, kiểu tương đương, PK/UNIQUE/CHECK/FK và index giữa 2 driver |
| **5. Frontend Build & Manual UI / E2E** | `npm run build` + kiểm thử trình duyệt Desktop & Mobile | Theme tiếng Việt Tailwind v4, bàn phím PIN, 401/403 UX, VietQR preview, bill `80mm`/`58mm`, ẩn demo hints khi build prod |

---

## 3. Môi trường Kiểm thử, Cô lập Dữ liệu & Tài khoản Demo

### 3.1. Nguyên tắc Cô lập Dữ liệu
- **TUYỆT ĐỐI KHÔNG** chạy bộ test tự động trực tiếp lên `backend/data/dashboard.db` của môi trường dev.
- Runner `tests/phase0/run_all.py` mặc định tạo thư mục tạm riêng (`/tmp/cafe_p0_qa_<random>/`), cấu hình `DATABASE_URL=sqlite://<tmp>/test.db?mode=rwc`, `PORT=18080`, `JWT_SECRET` riêng cho phiên test, và **tự động dừng process + xóa file tạm** sau khi kết thúc.
- Khi chạy ở chế độ `--base-url <url>` (trỏ vào server sẵn có):
  - Mọi tài khoản test mới đều dùng tiền tố ngẫu nhiên theo phiên (`qa_<run_id>_...`).
  - Các test sửa `store_settings` **bắt buộc khôi phục lại giá trị gốc** trong khối `finally`.
  - Các test cần `JWT_SECRET` hoặc truy cập trực tiếp file SQLite (`Auto (Spawned)`) sẽ tự động đánh dấu `SKIP` kèm lý do rõ ràng.

### 3.2. Tài khoản Demo mặc định (khi `SEED_DEMO_DATA=true`)

| Vai trò | `username` | Mật khẩu | Mã PIN | Họ tên mẫu |
| --- | --- | --- | --- | --- |
| Chủ quán (`admin`) | `admin` | `admin123` | `1111` | Nguyễn Minh Quản |
| Quản lý ca (`manager`) | `manager` | `manager123` | `2222` | Trần Thị Hương |
| Thu ngân (`cashier`) | `cashier` | `cashier123` | `3333` | Lê Hoàng Nam |
| Pha chế (`barista`) | `barista` | `barista123` | `4444` | Phạm Ngọc Anh |

### 3.3. Quy ước Mức độ Ưu tiên & Trạng thái Tự động hóa
- **Ưu tiên:**
  - `P0` (Blocker/Critical): Luồng xác thực, RBAC, bảo mật secret, thu hồi token, bảo vệ Admin cuối, migration parity cốt lõi. Bắt buộc pass 100% để duyệt Phase 0.
  - `P1` (High): Validation chi tiết, bộ lọc, phân trang, idempotency, UX quan trọng, FK integrity.
  - `P2` (Medium): Biên ít gặp (`bearer` chữ thường, clamp phân trang lớn, kiểm chứng build prod ẩn gợi ý demo).
- **Trạng thái Tự động hóa:**
  - `Auto`: Tự động chạy qua HTTP ở cả chế độ **Spawned** lẫn `--base-url`.
  - `Auto (Spawned)`: Tự động chạy khi runner tự khởi động backend với SQLite DB tạm & `JWT_SECRET` kiểm soát được.
  - `Auto (Static)`: Kiểm tra tĩnh file migration trên ổ đĩa (chạy không cần server).
  - `Manual UI`: Thực thi bằng lệnh build frontend và/hoặc kiểm thử thủ công/E2E trên trình duyệt.

---

## 4. Ma trận Phân quyền RBAC Kỳ vọng

| Method | Endpoint | Unauth | `barista` | `cashier` | `manager` | `admin` |
| --- | --- | :---: | :---: | :---: | :---: | :---: |
| `GET` | `/api/health` | `200` | `200` | `200` | `200` | `200` |
| `POST` | `/api/auth/login` | `200`/`401` | `200`/`401` | `200`/`401` | `200`/`401` | `200`/`401` |
| `POST` | `/api/auth/pin-login` | `200`/`401` | `200`/`401` | `200`/`401` | `200`/`401` | `200`/`401` |
| `GET` | `/api/auth/me` | `401` | `200` | `200` | `200` | `200` |
| `GET` | `/api/dashboard/overview` | `401` | `200` (ẩn KPI) | `200` (ẩn KPI) | `200` (đủ KPI) | `200` (đủ KPI) |
| `GET` | `/api/settings` | `401` | `200` | `200` | `200` | `200` |
| `PUT` | `/api/settings` | `401` | `403` | `403` | `403` | `200` |
| `GET` | `/api/users` | `401` | `403` | `403` | `200` | `200` |
| `POST` | `/api/users` | `401` | `403` | `403` | `201` (cấm tạo `admin`→`403`) | `201` |
| `GET` | `/api/users/{id}` | `401` | `403` | `403` | `200` | `200` |
| `PUT` / `PATCH` | `/api/users/{id}` | `401` | `403` | `403` | `200` (cấm sửa/nâng `admin`→`403`) | `200`* |
| `PATCH` | `/api/users/{id}/status` | `401` | `403` | `403` | `200` (cấm `admin`/tự khóa) | `200`* |
| `POST` | `/api/users/{id}/password` | `401` | `403` | `403` | `200` (cấm `admin`→`403`) | `200` |
| `POST` | `/api/users/{id}/pin` | `401` | `403` | `403` | `200` (cấm `admin`→`403`) | `200` |
| `GET` | `/api/audit-logs` | `401` | `403` | `403` | `200` | `200` |

> `*` **Quy tắc bảo vệ an toàn bổ sung:** Không tài khoản nào (kể cả `admin` hay `manager`) được tự khóa chính mình (`400 Bad Request`). Không ai được khóa hoặc hạ quyền tài khoản `admin` đang hoạt động cuối cùng (`400 Bad Request`).

---

## 5. Danh sách Test Cases Chi tiết (`TC-P0-001` → `TC-P0-108`)

> **Thống kê:** Tổng **108 test cases** — **92 Tự động** (`76 Auto` HTTP + `11 Auto (Spawned)` + `5 Auto (Static)`) và **16 Thủ công / Build** (`Manual UI`).

### Nhóm 1: Health & Bootstrapping (`TC-P0-001` – `TC-P0-009`)

| ID | Nhóm | Tiêu đề | Điều kiện tiên quyết | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P0-001` | Health | `/api/health` trả đầy đủ metadata ứng dụng | Backend đang chạy | `GET /api/health` (không token) | `200 OK`; JSON có `status="ok"`, `app_name="Cafe Management System"`, `version` không rỗng, `db_driver` (`sqlite`/`postgres`), `timezone="Asia/Ho_Chi_Minh"` | P0 | Auto |
| `TC-P0-002` | Health | CORS header cho phép origin frontend dev | Backend chạy với `CORS_ORIGIN=http://localhost:5173` | `GET /api/health` kèm header `Origin: http://localhost:5173` (và preflight `OPTIONS /api/auth/login`) | `200 OK` (hoặc `204` cho OPTIONS); response có `Access-Control-Allow-Origin` khớp origin được cấu hình hoặc `*` | P1 | Auto |
| `TC-P0-003` | Bootstrap | Auto-migration tạo 3 bảng nền tảng & xóa bảng `items` cũ | File SQLite tạm mới tạo hoàn toàn trống | Khởi động backend → mở DB SQLite kiểm tra `sqlite_master` & `_sqlx_migrations` | Có bảng `_sqlx_migrations` ghi nhận 2 migration (`20260101000001`, `20261227000001`); có đủ `users`, `store_settings`, `audit_logs`; **không** còn bảng `items` | P0 | Auto (Spawned) |
| `TC-P0-004` | Bootstrap | Auto-seed đủ 4 tài khoản demo | DB trống, `SEED_DEMO_DATA=true` | Truy vấn bảng `users` trong SQLite tạm | Đúng 4 dòng: `admin`, `manager`, `cashier`, `barista`, đúng `role` tương ứng, tất cả `is_active = 1` và có `pin_hash IS NOT NULL` | P0 | Auto (Spawned) |
| `TC-P0-005` | Bootstrap | Mật khẩu & PIN seed được hash Argon2, không lưu plaintext | DB đã auto-seed | Truy vấn cột `password_hash`, `pin_hash` của 4 tài khoản trong SQLite | Mọi `password_hash` và `pin_hash` đều bắt đầu bằng `$argon2`; không chứa `admin123`, `manager123`, `cashier123`, `barista123`, `1111`, `2222`, `3333`, `4444` | P0 | Auto (Spawned) |
| `TC-P0-006` | Bootstrap | Auto-seed `store_settings` singleton tiếng Việt | DB trống, `SEED_DEMO_DATA=true` | Truy vấn `store_settings` và gọi `GET /api/settings` | Có đúng 1 bản ghi `id=1`, `store_name="Cà Phê Mộc — Flagship"`, `bank_bin="970422"`, `bank_account_no="0901234567"`, `bank_account_name="NGUYEN MINH QUAN"`, `vat_percent=0`, `receipt_paper_width="80mm"`, `timezone="Asia/Ho_Chi_Minh"` | P0 | Auto (Spawned) |
| `TC-P0-007` | Bootstrap | Auto-seed ghi audit log `system.seed` | DB trống, `SEED_DEMO_DATA=true` | Truy vấn `audit_logs` WHERE `action='system.seed'` | Có đúng 1 dòng với `entity_type='system'`, `user_id IS NULL`, `details_json` chứa `seeded_users: true`, `seeded_settings: true` | P1 | Auto (Spawned) |
| `TC-P0-008` | Bootstrap | Idempotent seed khi khởi động lại server | Server đã chạy & seed lần 1 trên DB tạm | Dừng server → khởi động lại cùng `DATABASE_URL` và `SEED_DEMO_DATA=true` → đếm bảng | Số lượng `users` vẫn giữ nguyên (không nhân đôi), `store_settings` vẫn có 1 dòng (`id=1`), số bản ghi `action='system.seed'` vẫn bằng `1` | P0 | Auto (Spawned) |
| `TC-P0-009` | Bootstrap | `SEED_DEMO_DATA=false` không seed tài khoản mẫu | DB trống mới | Khởi động backend phụ với `SEED_DEMO_DATA=false` → kiểm tra DB & thử `POST /api/auth/login` (`admin`/`admin123`) | Bảng `users` = 0 dòng, `store_settings` = 0 dòng, `audit_logs` = 0 dòng; đăng nhập `admin` trả `401`; `/api/health` vẫn `200 OK` | P1 | Auto (Spawned) |

### Nhóm 2: Auth — Username/Password Login (`TC-P0-010` – `TC-P0-020`)

| ID | Nhóm | Tiêu đề | Điều kiện tiên quyết | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P0-010` | Auth Login | Đăng nhập hợp lệ cho cả 4 vai trò | DB đã có 4 tài khoản demo | `POST /api/auth/login` lần lượt cho `admin`, `manager`, `cashier`, `barista` với mật khẩu đúng | Cả 4 trả `200 OK`; `user.username`, `user.role`, `user.has_pin=true`, `user.is_active=true` khớp đúng vai trò | P0 | Auto |
| `TC-P0-011` | Auth Login | Chuẩn hóa `username` (lowercase + trim) | Tài khoản `admin` active | `POST /api/auth/login` với `{"username":"  ADMIN  ","password":"admin123"}` | `200 OK`; `user.username == "admin"` | P1 | Auto |
| `TC-P0-012` | Auth Login | Sai mật khẩu trả `401` | Tài khoản `admin` active | `POST /api/auth/login` với `{"username":"admin","password":"wrongpassword"}` | `401 Unauthorized`; JSON có trường `"error"` thông báo tiếng Việt | P0 | Auto |
| `TC-P0-013` | Auth Login | Tài khoản không tồn tại trả `401` | Username không có trong DB | `POST /api/auth/login` với `{"username":"ghost_user_xyz","password":"anypassword"}` | `401 Unauthorized`; message `"error"` giống hệt sai mật khẩu (chống dò tài khoản) | P0 | Auto |
| `TC-P0-014` | Auth Login | Tài khoản bị khóa (`is_active=false`) với mật khẩu đúng | Tạo user QA rồi khóa `is_active=false` | `POST /api/auth/login` với username & mật khẩu đúng | `401 Unauthorized`; `"error"` thông báo tài khoản đã bị khóa | P0 | Auto |
| `TC-P0-015` | Auth Login | Tài khoản bị khóa với mật khẩu sai | User QA đang bị khóa | `POST /api/auth/login` với username đúng & mật khẩu sai | `401 Unauthorized`; trả thông báo sai tài khoản/mật khẩu (không tiết lộ trạng thái khóa khi sai mật khẩu) | P1 | Auto |
| `TC-P0-016` | Auth Login | Input trống / chỉ khoảng trắng trả `400` | Không cần token | Gọi `POST /api/auth/login` với `username=""`, `username="   "`, `password=""` | Cả 3 trả `400 Bad Request`; JSON có `"error"` tiếng Việt | P0 | Auto |
| `TC-P0-017` | Auth Login | Thiếu trường bắt buộc trong JSON body | Không cần token | Gọi `POST /api/auth/login` với `{"username":"admin"}` và `{}` | Axum từ chối request: trả `422 Unprocessable Entity` (hoặc `400`) — không bao giờ `200` hay `500` | P1 | Auto |
| `TC-P0-018` | Auth Login | Payload JSON sai cú pháp | Không cần token | `POST /api/auth/login` với body raw `"{bad json"` và `Content-Type: application/json` | Trả `400 Bad Request` (không `500`) | P1 | Auto |
| `TC-P0-019` | Auth Login | Không rò rỉ `password_hash` / `pin_hash` | Đăng nhập thành công | Kiểm tra key trong `response.user` và toàn bộ chuỗi JSON response | Không tồn tại key `"password_hash"` hay `"pin_hash"` ở bất kỳ cấp nào; không chứa chuỗi `$argon2` | P0 | Auto |
| `TC-P0-020` | Auth Login | Cấu trúc response JWT hợp lệ | Đăng nhập thành công | Kiểm tra `token`, `expires_in_hours`, `user` | `token` có đúng 3 đoạn phân tách bởi dấu `.`; `expires_in_hours` là số nguyên `> 0`; `user` có đủ `id`, `username`, `full_name`, `role`, `has_pin`, `is_active`, `created_at`, `updated_at` | P1 | Auto |

### Nhóm 3: Auth — PIN Login (`TC-P0-021` – `TC-P0-031`)

| ID | Nhóm | Tiêu đề | Điều kiện tiên quyết | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P0-021` | Auth PIN | Đăng nhập PIN 4 số hợp lệ cho 4 vai trò | 4 tài khoản demo active | `POST /api/auth/pin-login` lần lượt với `"1111"`, `"2222"`, `"3333"`, `"4444"` | Cả 4 trả `200 OK`, trả về đúng `username` & `role` tương ứng | P0 | Auto |
| `TC-P0-022` | Auth PIN | Đăng nhập PIN 6 số hợp lệ & trim khoảng trắng | Tạo user QA có PIN 6 số duy nhất | `POST /api/auth/pin-login` với `"  <pin6>  "` | `200 OK`, khớp đúng user mới tạo | P1 | Auto |
| `TC-P0-023` | Auth PIN | Mã PIN không khớp tài khoản nào | Chọn mã PIN chưa gán (VD `"987654"`) | `POST /api/auth/pin-login` với `{"pin":"987654"}` | `401 Unauthorized`; JSON có `"error"` tiếng Việt | P0 | Auto |
| `TC-P0-024` | Auth PIN | Mã PIN sai độ dài (<4 hoặc >6 ký tự) | Không cần token | Gọi với `""`, `"123"`, `"1234567"` | Tất cả trả `400 Bad Request`; `"error"` nêu rõ 4–6 chữ số | P0 | Auto |
| `TC-P0-025` | Auth PIN | Mã PIN chứa chữ / ký tự đặc biệt / khoảng trắng | Không cần token | Gọi với `"12a4"`, `"12-4"`, `"12 4"`, `"abcd"` | Tất cả trả `400 Bad Request` | P0 | Auto |
| `TC-P0-026` | Auth PIN | Thiếu trường `pin` trong JSON body | Không cần token | `POST /api/auth/pin-login` với `{}` | Trả `422 Unprocessable Entity` (hoặc `400`) — không `200`/`500` | P1 | Auto |
| `TC-P0-027` | Auth PIN | Tài khoản bị khóa không đăng nhập được bằng PIN | Tạo user QA có PIN riêng → khóa `is_active=false` | `POST /api/auth/pin-login` với PIN của user bị khóa | `401 Unauthorized` | P0 | Auto |
| `TC-P0-028` | Auth PIN | Gỡ mã PIN (`null`) vô hiệu hóa đăng nhập PIN | User QA đang active có PIN riêng | `POST /api/users/{id}/pin` với `{"pin":null}` → gọi `POST /api/auth/pin-login` với PIN cũ | Đặt PIN trả `200` (`has_pin=false`); đăng nhập PIN cũ trả `401` | P0 | Auto |
| `TC-P0-029` | Auth PIN | Chặn trùng mã PIN giữa 2 user đang hoạt động | `admin` đang dùng PIN `"1111"` | Tạo user mới với `pin="1111"` & cập nhật PIN của user khác thành `"1111"` | Cả hai đều trả `409 Conflict` | P0 | Auto |
| `TC-P0-030` | Auth PIN | Cho phép cập nhật lại đúng PIN hiện tại của chính user | User QA đang dùng PIN `P` | `POST /api/users/{id}/pin` với `{"pin": P}` | `200 OK`; `has_pin=true` (không tự báo xung đột với chính mình) | P1 | Auto |
| `TC-P0-031` | Auth PIN | Response `pin-login` không rò rỉ hash | Đăng nhập PIN thành công | Kiểm tra key JSON response | Không có `password_hash`, `pin_hash` hay `$argon2` | P0 | Auto |

### Nhóm 4: JWT & Session Security (`TC-P0-032` – `TC-P0-040`)

| ID | Nhóm | Tiêu đề | Điều kiện tiên quyết | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P0-032` | JWT | `GET /api/auth/me` với token hợp lệ | Có JWT của `admin`/`cashier` | `GET /api/auth/me` kèm `Authorization: Bearer <token>` | `200 OK`; khớp thông tin user, không có `password_hash`/`pin_hash` | P0 | Auto |
| `TC-P0-033` | JWT | Thiếu header `Authorization` | Không gắn token | Gọi `GET /api/auth/me`, `/api/settings`, `/api/dashboard/overview`, `/api/users`, `/api/audit-logs` | Tất cả trả `401 Unauthorized` | P0 | Auto |
| `TC-P0-034` | JWT | Sai định dạng prefix `Authorization` | Có token hợp lệ | Gửi `Token <jwt>`, `Basic <jwt>`, `Bearer`, `Bearer    ` tới `GET /api/auth/me` | Tất cả trả `401 Unauthorized` | P0 | Auto |
| `TC-P0-035` | JWT | Token rác hoặc bị sửa payload giả mạo role | Có token `cashier` hợp lệ | Gửi `"not.a.jwt"` và token đã giải mã base64 sửa `"role":"admin"` nhưng giữ chữ ký cũ | Cả hai trả `401 Unauthorized` | P0 | Auto |
| `TC-P0-036` | JWT | Token HS256 ký bằng secret khác | Biết `JWT_SECRET` test khác server | Tự ký JWT HS256 hợp lệ định dạng với `sub=admin_id`, `role=admin`, `exp=+1h` bằng secret giả → gọi `/api/auth/me` | `401 Unauthorized` | P0 | Auto (Spawned) |
| `TC-P0-037` | JWT | Token HS256 đã hết hạn (`exp` quá khứ) | Biết `JWT_SECRET` của server spawned | Ký JWT HS256 đúng secret nhưng `exp = now - 3600` → gọi `/api/auth/me` | `401 Unauthorized` | P0 | Auto (Spawned) |
| `TC-P0-038` | JWT | **Thu hồi tức thì khi user bị khóa** | Tạo user QA → đăng nhập lấy `user_token` → xác nhận `/api/auth/me` `200` | Admin gọi `PATCH /api/users/{id}/status` `{"is_active":false}` → dùng lại `user_token` cũ gọi `/api/auth/me`, `/api/settings`, `/api/dashboard/overview` | Cả 3 endpoint lập tức trả `401 Unauthorized` (không chờ JWT hết hạn) | P0 | Auto |
| `TC-P0-039` | JWT | **Đồng bộ thay đổi vai trò tức thì từ DB** | Tạo user QA role `cashier` → lấy `user_token` | Xác nhận `GET /api/users` → `403`; Admin nâng lên `manager` → gọi lại bằng `user_token` cũ → hạ về `cashier` → gọi lại | `403` → `200` → `403` ngay trên JWT cũ do `AuthUser` đọc role mới nhất từ DB | P1 | Auto |
| `TC-P0-040` | JWT | Header `Authorization: bearer <token>` (chữ thường) | Có JWT hợp lệ | `GET /api/auth/me` với `Authorization: bearer <token>` | `200 OK` | P2 | Auto |

### Nhóm 5: RBAC & Anti-Privilege-Escalation (`TC-P0-041` – `TC-P0-052`)

| ID | Nhóm | Tiêu đề | Điều kiện tiên quyết | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P0-041` | RBAC | `cashier` bị chặn toàn bộ `/api/users*` | Token `cashier` | Gọi `GET /api/users`, `POST /api/users`, `GET/PUT/PATCH /api/users/{id}`, `PATCH /status`, `POST /password`, `POST /pin` | 100% trả `403 Forbidden` | P0 | Auto |
| `TC-P0-042` | RBAC | `barista` bị chặn toàn bộ `/api/users*` | Token `barista` | Tương tự `TC-P0-041` với token `barista` | 100% trả `403 Forbidden` | P0 | Auto |
| `TC-P0-043` | RBAC | `cashier` & `barista` bị chặn `PUT /api/settings` và `GET /api/audit-logs` | Token `cashier` & `barista` | Gọi `PUT /api/settings` (body hợp lệ) và `GET /api/audit-logs` | Cả hai vai trò trả `403 Forbidden` trên cả 2 endpoint | P0 | Auto |
| `TC-P0-044` | RBAC | `manager` không được tạo tài khoản `admin` | Token `manager` | `POST /api/users` với `role: "admin"` | `403 Forbidden`; tài khoản không được tạo trong DB | P0 | Auto |
| `TC-P0-045` | RBAC | `manager` không được sửa hồ sơ / vai trò của `admin` | Token `manager`, biết `admin_id` | `PUT /api/users/{admin_id}` và `PATCH /api/users/{admin_id}` (đổi `full_name` hoặc `role`) | Cả hai trả `403 Forbidden` | P0 | Auto |
| `TC-P0-046` | RBAC | `manager` không được khóa/mở khóa `admin` | Token `manager`, biết `admin_id` | `PATCH /api/users/{admin_id}/status` với `{"is_active":false}` | `403 Forbidden`; `admin` vẫn hoạt động | P0 | Auto |
| `TC-P0-047` | RBAC | `manager` không được đổi mật khẩu hoặc PIN của `admin` | Token `manager`, biết `admin_id` | `POST /api/users/{admin_id}/password` và `POST /api/users/{admin_id}/pin` | Cả hai trả `403 Forbidden`; mật khẩu & PIN cũ của `admin` vẫn dùng được | P0 | Auto |
| `TC-P0-048` | RBAC | `manager` không được nâng quyền nhân viên lên `admin` | Token `manager`, user QA role `cashier` | `PUT` và `PATCH /api/users/{qa_id}` với `{"role":"admin"}` | Cả hai trả `403 Forbidden`; role của user không đổi | P0 | Auto |
| `TC-P0-049` | RBAC | `manager` không được sửa `PUT /api/settings` | Token `manager` | `PUT /api/settings` với payload hợp lệ | `403 Forbidden` | P0 | Auto |
| `TC-P0-050` | RBAC | `manager` quản lý hợp lệ `cashier`/`barista`/`manager` & xem audit logs | Token `manager` | Tạo `cashier`, xem danh sách & chi tiết, cập nhật tên/role sang `barista`, đặt mật khẩu/PIN, khóa/mở, xem `GET /api/audit-logs` | Tất cả thành công (`201` / `200`) | P1 | Auto |
| `TC-P0-051` | RBAC | Chặn tự khóa chính mình | Token `admin` và `manager` | `PATCH /api/users/{self_id}/status` `{"is_active":false}` và `PUT /api/users/{self_id}` `{"is_active":false}` | Cả `admin` lẫn `manager` đều nhận `400 Bad Request` | P0 | Auto |
| `TC-P0-052` | RBAC | Bảo vệ Admin hoạt động cuối cùng | Có duy nhất 1 `admin` active ban đầu | (1) `admin` tự hạ cấp `role='manager'` → `400`. (2) Tạo `admin2` (`201`) → `admin` hạ cấp/khóa `admin2` (`200`) → `admin` (nay lại là cuối cùng) thử tự hạ cấp → `400`. (3) Khôi phục trạng thái nếu cần | Đảm bảo hệ thống luôn còn ít nhất 1 `admin` hoạt động | P0 | Auto |

### Nhóm 6: Users CRUD & Filters (`TC-P0-053` – `TC-P0-068`)

| ID | Nhóm | Tiêu đề | Điều kiện tiên quyết | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P0-053` | Users | Tạo nhân viên không kèm PIN & chuẩn hóa `username` | Token `admin` | `POST /api/users` với `username="  QA_NoPin_XX  "`, không truyền `pin` | `201 Created`; `username` đã lowercase & trim; `has_pin=false`; `is_active=true` | P0 | Auto |
| `TC-P0-054` | Users | Tạo nhân viên kèm PIN 4–6 số | Token `admin` | `POST /api/users` kèm PIN duy nhất → thử login mật khẩu & login PIN | `201 Created`; `has_pin=true`; cả `/login` & `/pin-login` trả `200` | P0 | Auto |
| `TC-P0-055` | Users | Validation `username` không hợp lệ | Token `admin` | Tạo user với `username`: `"ab"`, `"a"*33`, `"user name"`, `"user@1"`, `"nhânviên"` | Tất cả trả `400 Bad Request` | P0 | Auto |
| `TC-P0-056` | Users | Validation `full_name` trống | Token `admin` | Tạo user với `full_name: "   "` và cập nhật `full_name: ""` | Trả `400 Bad Request` | P1 | Auto |
| `TC-P0-057` | Users | Validation `password` độ dài | Token `admin` | Tạo user với `"12345"`, `"  123  "` (trim <6), `"a"*129` | Tất cả trả `400 Bad Request` | P0 | Auto |
| `TC-P0-058` | Users | Validation `pin` sai format khi tạo user | Token `admin` | Tạo user với `pin`: `"123"`, `"1234567"`, `"12a4"` | Tất cả trả `400 Bad Request` | P0 | Auto |
| `TC-P0-059` | Users | Chặn trùng `username` (không phân biệt hoa/thường) | `admin` đã tồn tại | `POST /api/users` với `username="ADMIN"` và trùng username user QA vừa tạo | Trả `409 Conflict` | P0 | Auto |
| `TC-P0-060` | Users | Hành vi trùng PIN với user đang bị khóa | User QA có PIN `P` rồi bị khóa (`is_active=false`) | Tạo user mới khác với cùng PIN `P` (ghi chú: code hiện check tất cả bản ghi có `pin_hash IS NOT NULL` nhằm tránh xung đột khi mở khóa lại) | Trả `409 Conflict` (nếu gỡ PIN trước thì dùng lại được) | P1 | Auto |
| `TC-P0-061` | Users | `GET /api/users/{id}` hợp lệ & không tồn tại | Token `admin` | Gọi với ID có thật và ID `"00000000-0000-0000-0000-000000000000"` | Hợp lệ → `200`; không tồn tại → `404 Not Found` | P1 | Auto |
| `TC-P0-062` | Users | Cập nhật hồ sơ & vai trò qua `PUT` và `PATCH` | Token `admin`, user QA | Gọi `PUT /api/users/{id}` đổi `full_name` & `role`, sau đó `PATCH /api/users/{id}` đổi `full_name` → `GET /api/users/{id}` | Cả `PUT` và `PATCH` trả `200`; `GET` xác nhận giá trị mới lưu bền vững | P0 | Auto |
| `TC-P0-063` | Users | Đặt lại mật khẩu qua `POST /api/users/{id}/password` | Token `admin`, user QA | Thử `"123"` (`400`) → đặt mật khẩu mới hợp lệ (`200`) → login mật khẩu cũ (`401`) → login mật khẩu mới (`200`) | Đổi mật khẩu thành công, mật khẩu cũ hết hiệu lực ngay | P0 | Auto |
| `TC-P0-064` | Users | Đặt / gỡ PIN qua `/pin` (`null`/`""`) và `PUT` (`clear_pin: true`) | Token `admin`, user QA | Gán PIN qua `/pin` → gỡ bằng `{"pin":null}` → gán lại → gỡ bằng `{"pin":""}` → gán lại → gỡ qua `PUT` `{"clear_pin":true}` | Sau mỗi lần gỡ, `has_pin=false` và `/pin-login` trả `401` | P0 | Auto |
| `TC-P0-065` | Users | Tái sử dụng mã PIN sau khi user cũ đã gỡ PIN | User A đã gỡ PIN `P` | Gán PIN `P` cho User B → đăng nhập bằng PIN `P` | `200 OK`; `/pin-login` trả đúng User B | P1 | Auto |
| `TC-P0-066` | Users | Vòng đời khóa và mở khóa tài khoản | User QA có mật khẩu & PIN | Khóa (`is_active=false`) → login mật khẩu/PIN `401` → Mở khóa (`is_active=true`) → login lại bằng cả mật khẩu & PIN | Mở khóa xong cả 2 cách đăng nhập đều trả `200 OK` | P0 | Auto |
| `TC-P0-067` | Users | Bộ lọc `GET /api/users` | Token `admin`, có các user vừa tạo | Gọi với `?search=`, `?role=cashier`, `?is_active=true`, `?is_active=false`, kết hợp cả 3, và `?role=superadmin` | Trả đúng tập user khớp điều kiện (không phân biệt hoa/thường); `role` không hợp lệ trả `400` | P1 | Auto |
| `TC-P0-068` | Users | Không rò rỉ hash trên mọi endpoint `/api/users*` | Token `admin` | Quét JSON trả về của list, get, create, update, status, password, pin | Không endpoint nào chứa `password_hash`, `pin_hash` hoặc `$argon2` | P0 | Auto |

### Nhóm 7: Store Settings & VietQR Validation (`TC-P0-069` – `TC-P0-077`)

| ID | Nhóm | Tiêu đề | Điều kiện tiên quyết | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P0-069` | Settings | `GET /api/settings` mở cho cả 4 vai trò | Token 4 vai trò | Gọi `GET /api/settings` bằng `admin`, `manager`, `cashier`, `barista` | Cả 4 trả `200 OK`, cùng schema (`id=1`, `store_name`, `address`, `phone`, `bank_bin`, `bank_account_no`, `bank_account_name`, `vat_percent`, `receipt_paper_width`, `receipt_footer`, `timezone`, `updated_at`) | P0 | Auto |
| `TC-P0-070` | Settings | `PUT /api/settings` cập nhật & lưu bền vững | Token `admin` | Lưu payload hợp lệ mới → gọi `GET /api/settings` (sau đó khôi phục trong `finally`) | `PUT` trả `200 OK`; `GET` trả đúng giá trị mới | P0 | Auto |
| `TC-P0-071` | Settings | Chuẩn hóa số tài khoản & tên chủ tài khoản VietQR | Token `admin` | Gửi `bank_account_no="1234 5678 90"`, `bank_account_name="  nguyen minh quan  "`, các chuỗi có khoảng trắng đầu/cuối | Trả về `bank_account_no="1234567890"`, `bank_account_name="NGUYEN MINH QUAN"`, các trường text đã được trim | P0 | Auto |
| `TC-P0-072` | Settings | Validation `vat_percent` (0..100) | Token `admin` | Thử `-1`, `101`, `150` (invalid) và `0`, `8`, `100` (valid) | `-1`, `101`, `150` → `400 Bad Request`; `0`, `8`, `100` → `200 OK` | P0 | Auto |
| `TC-P0-073` | Settings | Validation `receipt_paper_width` (`80mm`/`58mm`) | Token `admin` | Thử `"100mm"`, `"76mm"`, `""` (invalid) và `"58mm"`, `"80mm"` (valid) | Giá trị lạ → `400 Bad Request`; `"58mm"` & `"80mm"` → `200 OK` | P0 | Auto |
| `TC-P0-074` | Settings | Validation `store_name` và `timezone` bắt buộc | Token `admin` | Gửi `store_name="   "` hoặc `timezone="   "` | Trả `400 Bad Request` | P1 | Auto |
| `TC-P0-075` | Settings | Validation `bank_bin` chỉ gồm chữ số | Token `admin` | Gửi `bank_bin="97AB22"` (invalid) và `bank_bin=""` hoặc `"970436"` (valid) | `"97AB22"` → `400 Bad Request`; `""` & `"970436"` → `200 OK` | P1 | Auto |
| `TC-P0-076` | Settings | Cờ `vietqr_configured` đồng bộ sang Overview | Token `admin` | Xóa `bank_bin` hoặc `bank_account_no` → gọi `GET /api/dashboard/overview`; đặt lại đủ → gọi lại | `false` khi thiếu `bank_bin`/`bank_account_no`; `true` khi đủ cả 2 | P1 | Auto |
| `TC-P0-077` | Settings | Lưu nguyên vẹn ký tự tiếng Việt UTF-8 | Token `admin` | Lưu `store_name`, `address`, `receipt_footer` có dấu tiếng Việt đầy đủ (VD `"Cà Phê Sài Gòn — Đậm Đà!"`) | `GET /api/settings` trả nguyên vẹn UTF-8, không lỗi encoding | P1 | Auto |

### Nhóm 8: Dashboard Overview (`TC-P0-078` – `TC-P0-080`)

| ID | Nhóm | Tiêu đề | Điều kiện tiên quyết | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P0-078` | Overview | `admin` & `manager` nhìn thấy KPI quản trị | Token `admin`, `manager` | `GET /api/dashboard/overview` | `200 OK`; `total_users`, `active_users`, `pin_enabled_users`, `recent_audit_count` là số nguyên không `null`, `total_users >= active_users >= 1`, khớp số lượng từ `GET /api/users` | P0 | Auto |
| `TC-P0-079` | Overview | `cashier` & `barista` bị ẩn KPI quản trị | Token `cashier`, `barista` | `GET /api/dashboard/overview` | `200 OK`; cả 4 trường `total_users`, `active_users`, `pin_enabled_users`, `recent_audit_count` đều phải bằng `null` | P0 | Auto |
| `TC-P0-080` | Overview | Đủ metadata & không rò rỉ hash | Token bất kỳ vai trò | Kiểm tra các trường còn lại trong response | Có `current_user` (không `password_hash`/`pin_hash`), `store`, `db_driver`, `version`, `vietqr_configured` | P1 | Auto |

### Nhóm 9: Audit Logs Integrity & Security (`TC-P0-081` – `TC-P0-087`)

| ID | Nhóm | Tiêu đề | Điều kiện tiên quyết | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P0-081` | Audit | Tự động ghi nhận đầy đủ các hành động | Đã chạy các luồng Auth/Users/Settings | `GET /api/audit-logs?page=1&page_size=100` (token `admin`) | Xuất hiện đầy đủ 8 action: `auth.login`, `auth.pin_login`, `user.create`, `user.update`, `user.status`, `user.password`, `user.pin`, `settings.update` | P0 | Auto |
| `TC-P0-082` | Audit | Không rò rỉ plaintext password / PIN / hash qua API | Toàn bộ log từ các test trước | Duyệt hết tất cả trang `GET /api/audit-logs?page_size=100` | `details_json` (và toàn bộ entry) **không chứa** bất kỳ mật khẩu test/demo, mã PIN test/demo, chuỗi `"password_hash"`, `"pin_hash"`, hay `"$argon2"` | P0 | Auto |
| `TC-P0-083` | Audit | Không rò rỉ secret trực tiếp trong bảng SQLite | Chế độ Spawned | Truy vấn `SELECT details_json FROM audit_logs` trên DB tạm | Xác nhận 0 dòng chứa mật khẩu/PIN plaintext hay hash Argon2 | P0 | Auto (Spawned) |
| `TC-P0-084` | Audit | Lọc `action`, `entity_type`, `user_id`, `search` | Có log đa dạng | Gọi với `?action=settings.update`, `?entity_type=user`, `?user_id=<admin_id>`, `?search=<keyword>` | Mọi item trả về đều thỏa mãn đúng điều kiện lọc; `total` khớp số lượng lọc | P1 | Auto |
| `TC-P0-085` | Audit | Phân trang & thứ tự mới nhất trước | Tổng log ≥ 3 | Gọi `?page=1&page_size=2` và `?page=2&page_size=2` | `items` không trùng `id` giữa trang 1 và trang 2; `created_at` giảm dần; `total_pages == ceil(total / page_size)` | P1 | Auto |
| `TC-P0-086` | Audit | Biên tham số phân trang | Token `admin` | Gọi `?page=0&page_size=500` và `?page=9999&page_size=20` | `page=0` chuẩn hóa thành `1`; `page_size=500` clamp về `100`; trang vượt giới hạn trả `items=[]` (`200 OK`) | P2 | Auto |
| `TC-P0-087` | Audit | Toàn vẹn khóa ngoại `ON DELETE SET NULL` | Chế độ Spawned | Tạo 1 user QA dùng 1 lần (sinh audit log có `user_id`), mở SQLite với `PRAGMA foreign_keys = ON`, `DELETE FROM users WHERE id = ?` | Log tương ứng vẫn tồn tại trong `audit_logs`, và `user_id` được tự động chuyển thành `NULL` | P1 | Auto (Spawned) |

### Nhóm 10: Migration Parity SQLite vs PostgreSQL (`TC-P0-088` – `TC-P0-092`)

| ID | Nhóm | Tiêu đề | Điều kiện tiên quyết | Các bước kiểm tra tĩnh | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P0-088` | Migration | Đồng bộ danh sách file & guard checksum `init.sql` | Đọc `backend/migrations/{sqlite,postgres}/` | So sánh danh sách file `.sql` và bảng `items` trong `20260101000001_init.sql` | Hai thư mục có cùng tập tên file; cả hai giữ nguyên `items` với cùng tập cột | P0 | Auto (Static) |
| `TC-P0-089` | Migration | Cùng lệnh `DROP TABLE IF EXISTS items` & tập bảng Phase 0 | Đọc `20261227000001_phase0_foundation.sql` | Phân tích DDL `DROP TABLE` và `CREATE TABLE` | Cả 2 đều xóa `items` và tạo đúng 3 bảng: `users`, `store_settings`, `audit_logs` | P0 | Auto (Static) |
| `TC-P0-090` | Migration | Parity tên cột, thứ tự & ánh xạ kiểu dữ liệu | Đọc DDL 2 file Phase 0 | So sánh danh sách `(col_name, sql_type)` từng bảng | Giống hệt tên và thứ tự cột; kiểu tương đương hợp lệ (`TEXT`↔`TEXT`, `INTEGER`↔`INTEGER`, `INTEGER`+`CHECK(0,1)`↔`BOOLEAN`, `TEXT`↔`TIMESTAMPTZ`) | P0 | Auto (Static) |
| `TC-P0-091` | Migration | Parity ràng buộc `PK`, `UNIQUE`, `CHECK`, `FK` | Đọc DDL 2 file Phase 0 | So sánh ràng buộc từng bảng | Cả 2 đều có: `users.id PK`, `users.username UNIQUE`, `role CHECK IN ('admin','manager','cashier','barista')`, `store_settings.id PK CHECK (id = 1)`, `vat_percent >= 0 AND vat_percent <= 100`, `receipt_paper_width IN ('80mm','58mm')`, `audit_logs.user_id REFERENCES users (id) ON DELETE SET NULL` | P0 | Auto (Static) |
| `TC-P0-092` | Migration | Parity danh sách chỉ mục (indexes) | Đọc DDL 2 file Phase 0 | So sánh tập `CREATE INDEX` | Cả 2 tạo đủ 7 chỉ mục giống hệt tên, bảng và cột (`idx_users_role`, `idx_users_is_active`, `idx_users_created_at`, `idx_audit_logs_created_at`, `idx_audit_logs_user_id`, `idx_audit_logs_action`, `idx_audit_logs_entity_type`) | P1 | Auto (Static) |

### Nhóm 11: Frontend Build & UI Manual/E2E Checklist (`TC-P0-093` – `TC-P0-108`)

| ID | Nhóm | Tiêu đề | Điều kiện tiên quyết | Các bước thực hiện | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P0-093` | FE Build | Type-check & production build xanh | Đã `npm install` trong `frontend/` | Chạy `cd frontend && npm run build` | `tsc -b` 0 lỗi, `vite build` tạo được `dist/index.html` & assets (ghi nhận warning chunk size `recharts` nếu có) | P0 | Manual UI |
| `TC-P0-094` | UI Theme | Giao diện tiếng Việt, font & theme Tailwind v4 | Mở app ở dev server | Quan sát các màn hình chính | 100% nhãn/thông báo tiếng Việt, font `Be Vietnam Pro`, bảng màu ấm `cream`/`espresso`/`roast`, số liệu/ngày giờ/PIN căn đều `tabular-nums` | P1 | Manual UI |
| `TC-P0-095` | UI Login | Tab **Tài khoản** (`/login`) | Chưa đăng nhập | Mở `/login`, bấm hiện/ẩn mật khẩu, thử sai mật khẩu, bấm gợi ý demo (dev), đăng nhập đúng | Hiện lỗi tiếng Việt khi sai, điền nhanh được tài khoản demo ở dev, đăng nhập thành công chuyển `/` | P0 | Manual UI |
| `TC-P0-096` | UI Login | Tab **Mã PIN nhanh** (`/login?mode=pin`) | Chưa đăng nhập | Chạm bàn phím số `0–9`, thử `Xóa` & `Backspace`, nhập bằng phím cứng + `Enter`/`Escape` | Chấm tròn PIN hiển thị 4–6 số chính xác, lỗi thì reset ô PIN, đúng thì vào `/` | P0 | Manual UI |
| `TC-P0-097` | UI Auth | Redirect `401` & thu hồi phiên giữa chừng | Đã đăng nhập tài khoản thử nghiệm | (a) Mở ẩn danh `/users`. (b) Ở tab khác Admin khóa tài khoản đang mở → thao tác lại trên tab đó | (a) Chuyển về `/login`. (b) Khi API trả `401`, xóa `localStorage["cafe_auth_token"]`, xóa cache React Query, về `/login` kèm thông báo `"Phiên đăng nhập đã hết hạn hoặc tài khoản bị khóa..."` | P0 | Manual UI |
| `TC-P0-098` | UI RBAC | Trang lỗi `403` của `ProtectedRoute` | Đăng nhập `cashier`, `barista`, `manager` | `cashier`/`barista` gõ URL `/users`, `/audit-logs`, `/settings`; `manager` gõ `/settings` | Hiển thị màn hình `"Không có quyền truy cập (403)"` tiếng Việt nêu rõ vai trò hiện tại + nút `"Quay về Tổng quan"` | P0 | Manual UI |
| `TC-P0-099` | UI Nav | Sidebar phân quyền & điều hướng lộ trình | Đăng nhập lần lượt 4 vai trò | Kiểm tra các mục menu Phase 0 và nhóm `Lộ trình (Phase 1–5)` | `barista` không thấy Nhân sự/Nhật ký/Cài đặt/POS; `cashier` không thấy Nhân sự/Nhật ký/Cài đặt/KDS; `manager` thấy Nhân sự & Nhật ký nhưng không thấy Cài đặt/Tài chính; các mục Phase 1–5 mở `/roadmap/:section` không tạo dữ liệu giả | P0 | Manual UI |
| `TC-P0-100` | UI Nav | DB Health badge, đồng hồ & nút **Đổi ca PIN** | Đã đăng nhập | Quan sát cuối sidebar & header; bấm nút `"Đổi ca PIN"` | Hiện `API hoạt động`, `v0.1.0`, `SQLITE`/`POSTGRES`, `Asia/Ho_Chi_Minh`, đồng hồ VN; bấm `"Đổi ca PIN"` xóa phiên và nhảy `/login?mode=pin` | P1 | Manual UI |
| `TC-P0-101` | UI Mobile | Responsive Mobile Drawer | Mở DevTools viewport `390×844` | Bấm icon menu hamburger, chọn trang `/users`, cuộn ngang bảng | Drawer trượt mượt, tự đóng sau khi chuyển route, bảng dữ liệu cuộn ngang không tràn vỡ viewport | P1 | Manual UI |
| `TC-P0-102` | UI Overview | Trang **Tổng quan** (`/`) | Đăng nhập `admin` và `cashier` | So sánh thẻ KPI, lối tắt và biểu đồ Recharts giữa 2 vai trò | `admin`/`manager` thấy KPI `active/total`, số user có PIN & số log; `cashier`/`barista` thấy thẻ trạng thái PIN cá nhân; biểu đồ 6 Phase (P0 = 100%) render sạch | P0 | Manual UI |
| `TC-P0-103` | UI Users | Trang **Nhân sự** (`/users`) | Đăng nhập `admin` và `manager` | Tìm kiếm, lọc vai trò/trạng thái, thêm mới, sửa, đặt lại mật khẩu (thử xác nhận lệch), đặt/gỡ PIN, khóa/mở | Toast xanh/đỏ tiếng Việt; nút khóa của chính mình bị disable; với `manager`, hàng của `admin` bị disable thao tác & dropdown không có tùy chọn `admin` | P0 | Manual UI |
| `TC-P0-104` | UI Settings | Trang **Cài đặt quán** — VietQR preview | Đăng nhập `admin` | Chọn ngân hàng từ dropdown `VIETQR_BANKS`, nhập BIN tùy chỉnh, nhập tên chủ TK chữ thường, kiểm tra ảnh QR (online & offline) | Tên chủ TK tự `UPPERCASE`; tạo URL `img.vietqr.io` đúng `bin`/`accountNo`/`amount=45000`; khi lỗi mạng hiện fallback tiếng Việt gọn gàng | P0 | Manual UI |
| `TC-P0-105` | UI Settings | Xem trước mẫu bill nhiệt **`80mm` ↔ `58mm`** | Đăng nhập `admin` | Chuyển khổ `80mm` / `58mm`, đổi VAT `0 → 8 → 10`, đổi tên quán/lời cảm ơn → bấm Lưu → F5 | Khung preview co/giãn đúng tỉ lệ (`max-w-[300px]` vs `max-w-[230px]`), tiền định dạng VNĐ (`₫`), lưu bền vững sau F5 và ghi audit log | P0 | Manual UI |
| `TC-P0-106` | UI Audit | Trang **Nhật ký thao tác** (`/audit-logs`) | Đăng nhập `admin`/`manager` | Lọc theo hành động, đối tượng, tìm từ khóa, bấm `Làm mới`, chuyển trang Trước/Sau, bấm `Xem` | Badge màu tiếng Việt, phân trang chuẩn, modal JSON hiển thị đẹp không chứa password/PIN | P0 | Manual UI |
| `TC-P0-107` | UI Auth | Khôi phục phiên sau F5 | Đã đăng nhập | Nhấn F5 reload trang `/users` | Spinner kiểm tra ngắn → gọi `GET /api/auth/me` → giữ nguyên trang hiện tại & vai trò mới nhất từ DB | P1 | Manual UI |
| `TC-P0-108` | Build & PG | Kiểm tra prod ẩn demo hints & smoke test PostgreSQL | Build `dist/` + bật `docker compose up --build` | Serve `frontend/dist` mở `/login`; gọi bộ test `--base-url` vào backend chạy PostgreSQL | Bản build production **không** hiển thị khối tài khoản demo; toàn bộ test `Auto` HTTP pass xanh trên driver `postgres` | P2 | Manual UI |

---

## 6. Bảng Ánh xạ Test Case ↔ Bộ Test Tự động (`tests/phase0/`)

| File script | Phạm vi Test Cases | Số TC |
| --- | --- | :---: |
| [test_01_migration_parity.py](../../tests/phase0/test_01_migration_parity.py) | `TC-P0-088` – `TC-P0-092` (Static SQLite ↔ PostgreSQL) | 5 |
| [test_02_bootstrap_and_health.py](../../tests/phase0/test_02_bootstrap_and_health.py) | `TC-P0-001` – `TC-P0-009` | 9 |
| [test_03_auth_and_jwt.py](../../tests/phase0/test_03_auth_and_jwt.py) | `TC-P0-010` – `TC-P0-040` | 31 |
| [test_04_rbac.py](../../tests/phase0/test_04_rbac.py) | `TC-P0-041` – `TC-P0-052` | 12 |
| [test_05_users_crud.py](../../tests/phase0/test_05_users_crud.py) | `TC-P0-053` – `TC-P0-068` | 16 |
| [test_06_settings_overview.py](../../tests/phase0/test_06_settings_overview.py) | `TC-P0-069` – `TC-P0-080` | 12 |
| [test_07_audit_and_security.py](../../tests/phase0/test_07_audit_and_security.py) | `TC-P0-081` – `TC-P0-087` | 7 |
| **Tổng tự động** | `TC-P0-001` – `TC-P0-092` | **92** |
| Thủ công / UI / Build / Docker PG | `TC-P0-093` – `TC-P0-108` | **16** |

---

## 7. Tiêu chí Pass/Fail & Ghi chú Kỹ thuật Phase 0

### 7.1. Tiêu chí Nghiệm thu Phase 0 (Exit Criteria)
- **100%** test case mức `P0` ở cả nhóm tự động (`TC-P0-001` → `TC-P0-092`) và `Manual UI` (`TC-P0-093` → `TC-P0-106`) đạt **PASS**.
- Runner `python3 tests/phase0/run_all.py` trả **exit code `0`**, không có lỗi rò rỉ bí mật hoặc `500 Internal Server Error`.
- `git status` không có thay đổi phát sinh trong `backend/data/dashboard.db` do việc chạy kiểm thử.
- Không có bug Severity Critical/High còn mở.

### 7.2. Lưu ý Kỹ thuật & Hạng mục Quan sát từ Mã nguồn (Không phải lỗi chặn Phase 0)
1. **Axum `Json<T>` trả `422` cho thiếu trường JSON:** Trong `POST /api/auth/login` và `POST /api/auth/pin-login`, chuỗi rỗng (`""`) trả `400`, JSON sai cú pháp trả `400`, còn thiếu hẳn key bắt buộc trả `422 Unprocessable Entity` (chuẩn Axum 0.8). Test plan ghi rõ để tránh báo false-positive.
2. **Kiểm tra trùng mã PIN áp dụng cho cả tài khoản đang khóa:** `ensure_pin_unique()` trong `backend/src/db/users.rs` quét mọi dòng có `pin_hash IS NOT NULL` (kể cả `is_active = false`). Ưu điểm là tránh xung đột khi mở lại tài khoản cũ; nhược điểm là muốn dùng lại PIN của nhân viên nghỉ việc thì cần bấm gỡ PIN trước (`TC-P0-060`).
3. **Thứ tự kiểm tra password trước `is_active`:** Khi đăng nhập user bị khóa với mật khẩu sai sẽ nhận thông báo sai tài khoản/mật khẩu (`TC-P0-015`), tránh rò rỉ trạng thái tài khoản cho người không biết mật khẩu.
4. **Chưa có Rate Limiting cho `/api/auth/login` & `/api/auth/pin-login`:** Đã được ghi nhận trong `PHASE_0_SUMMARY.md` — **bắt buộc bổ sung trước khi đưa lên public Internet** (đặc biệt vì PIN 4 số chỉ có 10.000 tổ hợp).
5. **Runtime PostgreSQL chưa được test mặc định trên SQLite runner:** Bộ test tự động hỗ trợ `--base-url` để chạy lại toàn bộ 76 test HTTP trực tiếp vào instance PostgreSQL sau khi bật Docker Compose (`TC-P0-108`).
6. **`validate_password()` dùng `.trim().len()`:** Mật khẩu chứa toàn khoảng trắng hoặc quá ngắn sau trim sẽ bị từ chối `400`.
7. **Bundle size warning trên Vite (`> 500 kB`):** Do `recharts` nằm chung main chunk — không ảnh hưởng chức năng Phase 0; theo dõi để tách `React.lazy` ở Phase 1–2.

---

## 8. Mẫu Biên bản Thực thi Kiểm thử (Dành cho Session QA Độc lập)

| Hạng mục | Giá trị |
| --- | --- |
| Ngày chạy | `YYYY-MM-DD HH:MM (+07:00)` |
| Commit / Branch | `<commit-sha>` |
| Người / Agent thực thi | `<tên QA>` |
| Chế độ chạy | `Spawned SQLite` / `--base-url <url>` (`sqlite` / `postgres`) |
| Lệnh thực thi | `python3 tests/phase0/run_all.py ...` |
| Tổng kết Auto | `PASS: __ / FAIL: __ / SKIP: __` (Exit code: `__`) |
| File JSON summary | `<đường dẫn file>` |
| Tổng kết Manual UI | `PASS: __ / FAIL: __ / BLOCKED: __` |
| Kết luận nghiệm thu | `☐ ĐẠT (GO Phase 1)` · `☐ CHƯA ĐẠT (Cần sửa lỗi)` |
| Danh sách lỗi phát hiện | _(Ghi mã TC, HTTP status, expected vs actual, log liên quan)_ |
