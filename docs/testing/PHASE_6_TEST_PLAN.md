# Kế hoạch Kiểm thử & Danh sách Test Cases — Phase 6 (Final v1.0)
# QR Order Tự Gọi Món Tại Bàn, Sao Lưu / Kiểm Tra Toàn Vẹn / Tải Xuống DB & Production Hardening

> **Mã tài liệu:** `QA-PLAN-P6-v1.0`  
> **Phạm vi:** Phase 6 (v1.0) — Xoay & tự sinh `qr_token` bàn (`/api/tables/{id}/qr-token/rotate`), Public Guest QR Order API (`/api/public/qr/{qr_token}/*`), Hàng đợi duyệt/từ chối QR tích hợp POS & KDS (`/api/qr-orders*`), Thông tin hệ thống & Sao lưu/Verify/Tải xuống/Xóa DB (`/api/system/info`, `/api/system/backups*`), Rate Limiter (`429`), Security Headers, Graceful Shutdown (`SIGTERM`), Nginx SSE, Docker Compose & Vite Code Splitting  
> **Commit nền tảng:** `d6c004e` (`main`)  
> **Tài liệu tham chiếu:** [PHASE_6_SUMMARY.md](../PHASE_6_SUMMARY.md) · [DEPLOYMENT_GUIDE.md](../DEPLOYMENT_GUIDE.md) · [PHASE_5_TEST_PLAN.md](PHASE_5_TEST_PLAN.md)  
> **Bộ test tự động đi kèm:** [tests/phase6/README.md](../../tests/phase6/README.md)  
> **Trạng thái thực thi:** Thiết kế hoàn tất (chưa chạy nghiệm thu final; đã qua `py_compile`, AST check `assert_true` và `--static-only`)

---

## 1. Thông tin Chung, Mục tiêu & Phạm vi

### 1.1. Mục tiêu Kiểm thử
1. Xác minh độc lập (black-box qua HTTP API, `http.client` SSE stream, raw `sqlite3` cô lập và kiểm tra tĩnh DDL/config) toàn bộ hợp đồng nghiệp vụ, bảo mật và cấu hình triển khai Production của **Phase 6 (v1.0)**.
2. Kiểm chứng **bảo mật tuyệt đối trên Public Guest QR Order API** (không cần JWT):
   - Chỉ trả món `available` và tùy chọn `is_available = true`; ẩn món `out_of_stock` / `inactive`.
   - Không rò rỉ dữ liệu nội bộ (`weighted_avg_cost`, `unit_cost_snapshot`, `bank_account_no`, `password_hash`, `pin_hash`, `$argon2`, `qr_token`, `recipes`, `current_stock`).
   - **Tự tính giá 100% trên server**: bỏ qua mọi trường giá giả từ client (`unit_price: 1`, `line_total: 2`, `estimated_total: 0`).
   - **Chống IDOR nghiêm ngặt**: dùng `qr_token` bàn B đọc `request_id` của bàn A hoặc dùng mã QR cũ sau khi xoay phải trả **`404`**.
3. Kiểm chứng **luồng duyệt / từ chối QR & tích hợp POS/KDS realtime**:
   - **Kịch bản A (bàn trống `available`):** mở đơn `dine_in` mới (`HD-YYYYMMDD-xxxx`), chuyển bàn sang `occupied`, gắn `approved_order_id`, đẩy món lên `/api/kds/queue`, phát SSE `qr_order.reviewed` + `order.created`, khách poll thấy `status="approved"` & `invoice_number`.
   - **Kịch bản B (bàn đang có đơn `open`):** gộp thêm món vào **chính đơn `open` đó** (không tạo đơn thứ 2!), cập nhật tổng tiền & `approved_order_id`, phát SSE `qr_order.reviewed` + `order.items_updated`.
   - Chặn duyệt/từ chối lại (`409 Conflict`), từ chối rỗng lý do (`400 Bad Request`), tái kiểm tra món `out_of_stock` khi duyệt (`400`, giữ `pending`).
4. Kiểm chứng **Sao lưu nóng DB (`VACUUM INTO`), Verify (`PRAGMA integrity_check`), Download & Delete (`admin` ONLY)**:
   - `manager`, `cashier`, `barista` đều bị **`403`** trên `/api/system/info` và toàn bộ `/api/system/backups*`.
   - Mở trực tiếp file `.db` backup bằng `sqlite3` stdlib xác nhận `PRAGMA integrity_check == 'ok'` và chứa dữ liệu thực.
   - Tải xuống khớp 100% byte trên đĩa, `Content-Disposition: attachment`, `Cache-Control: no-store`, chặn path traversal `../`.
5. Kiểm chứng **Production Hardening**:
   - 3 Security Headers (`X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: strict-origin-when-cross-origin`) trên mọi response (`200`, `401`, `403`, `404`, `429`).
   - Rate Limiter: tắt khi `AUTH_RATE_LIMIT_PER_MIN=0` (giữ tương thích hồi quy 479/479); khi spawn phụ với `AUTH_RATE_LIMIT_PER_MIN=3`, 3 req OK → req 4 trả **`429 Too Many Requests`** kèm **`Retry-After`** và JSON tiếng Việt; chia sẻ bucket theo IP, cô lập IP khác, hỗ trợ `X-Forwarded-For`/`X-Real-IP`, miễn trừ `/api/health`.
   - Graceful shutdown khi nhận `SIGTERM` (thoát sạch `exit_code = 0`).
6. Đảm bảo **chuẩn chất lượng harness tích lũy từ Phase 0–5**: kiểm tra `>= 8` file migration (KHÔNG `== 8`), nạp `tests/phase0/common.py` bằng `importlib.util.spec_from_file_location("phase0_common", ...)`, cô lập `BACKUP_DIR` trong `/tmp/cafe_p6_qa_*/backups` (KHÔNG ghi vào `backend/data/backups`), dùng `ctx.tokens.clear()` sau `ctx.backend.restart()`, bọc `list(iter_all_audit_logs(ctx.client, tok))` + parse `json.loads(entry.get("details_json") or "{}")`, mọi `assert_true(cond, msg)` đủ 2 tham số.

### 1.2. Trong Phạm vi (Phase 6)
- **Database Migration:** `20261227000007_phase6_qr_order_and_production.sql` (SQLite & PostgreSQL: `ALTER TABLE cafe_tables ADD COLUMN qr_token` + `UNIQUE INDEX idx_cafe_tables_qr_token`, 2 bảng mới `qr_order_requests` và `backup_records`, 5 index mới, giữ nguyên 7 migration cũ).
- **Backend APIs:**
  - `POST /api/tables/{id}/qr-token/rotate`
  - `GET /api/public/qr/{qr_token}/menu`
  - `POST /api/public/qr/{qr_token}/orders`
  - `GET /api/public/qr/{qr_token}/requests/{request_id}`
  - `GET /api/qr-orders?status=pending|approved|rejected`
  - `POST /api/qr-orders/{id}/approve`
  - `POST /api/qr-orders/{id}/reject`
  - `GET /api/system/info`
  - `GET /api/system/backups`, `POST /api/system/backups`, `POST /api/system/backups/{id}/verify`, `GET /api/system/backups/{id}/download`, `DELETE /api/system/backups/{id}`
- **Production Config:** `frontend/nginx.conf`, `docker-compose.yml`, `docker-compose.sqlite.yml`, `.env.example`, `backend/.env.example`, `frontend/vite.config.ts`, `frontend/src/App.tsx`.
- **Frontend:** `/order/:qrToken` (mobile-first, public), modal QR SVG offline & in thẻ trên `/tables`, drawer duyệt QR realtime trên `/pos`, khu vực Sao lưu DB & Bảo mật trên `/settings`.

### 1.3. Hợp đồng Field Đáng Chú Ý
> [!NOTE]
> Đối chiếu chính xác với mã nguồn `backend/src/models/system.rs` & `backend/src/models/qr_order.rs`:
> - `POST /api/system/backups/{id}/verify` trả các khóa **`ok`** (`bool`), **`table_count`** (`i64`), `file_exists`, `size_bytes`, `integrity_message`, `checked_at`.
> - `DELETE /api/system/backups/{id}` trả **`204 No Content`**.
> - `GET /api/public/qr/{qr_token}/requests/{request_id}` trả **`invoice_number`** (khi đã duyệt), `reject_reason` (khi từ chối) và **không** lộ `table_id` hay `approved_order_id`.
> - `POST /api/tables/{id}/qr-token/rotate` ghi `audit_logs` (`table.qr_token.rotate`) không chứa raw `qr_token`.

---

## 2. Chiến lược Kiểm thử & Cô lập Dữ liệu

| Lớp kiểm thử | Phương pháp & Công cụ | Mục tiêu chính |
| --- | --- | --- |
| **1. Static Migration & Config Parity** | Python 3 stdlib parse DDL + Nginx/Compose/Env/Rust/Vite/App | `>= 8` file migration, giữ 7 cũ, `cafe_tables.qr_token`, 2 bảng mới, `INTEGER`↔`BIGINT`, PK/UNIQUE/CHECK/FK/5 INDEX, `nginx.conf` SSE, `docker-compose*.yml`, lock order `71001 < 71007 < FOR UPDATE`, Vite code splitting |
| **2. QR Token & Public Guest API** | Black-box HTTP + `http.client` SSE + SQLite tạm (backfill) | 12 bàn seed 32 hex chars, auto-generate, backfill sau restart, rotate & vô hiệu mã cũ, ẩn `out_of_stock`/`inactive`, leak scan, validation, server-side pricing, `QR-YYYYMMDD-0001`, SSE `qr_order.created`, anti-IDOR `404` |
| **3. Staff QR Approval & POS/KDS** | Black-box HTTP đủ 4 role + `http.client` SSE | RBAC (`barista` `403`), FIFO, Kịch bản A (mở đơn mới + `occupied` + KDS + SSE), Kịch bản B (gộp đơn `open` + không tạo đơn 2 + SSE), `409` duplicate, reject bắt buộc `reason`, re-validate `out_of_stock` |
| **4. Hot Backup & System Info** | Black-box HTTP + raw byte GET + `sqlite3` stdlib + thread WAL | RBAC **`admin` ONLY**, `/api/system/info`, `VACUUM INTO` vào temp `BACKUP_DIR`, `/verify` (`ok`, `table_count >= 28` khớp live DB), mở trực tiếp `.db`, `/download` khớp byte 100%, missing file, path traversal `../`, `DELETE 204`, file hỏng, WAL concurrent |
| **5. Security, Rate Limit, Audit & Restart** | Instance phụ `AUTH_RATE_LIMIT_PER_MIN=3` + `SIGTERM` + `restart()` | 3 Security Headers trên 200/401/403/404/429, dev `0` không chặn, `429` + `Retry-After` + tiếng Việt, shared IP + isolation + `X-Real-IP` + miễn `/api/health`, graceful shutdown, `audit_logs` (`details_json`), secret scan, raw SQLite constraints, hồi quy Phase 0–5, persistence sau `restart()` |
| **6. Build, Manual UI & Docker PG** | `npm run build` + trình duyệt + Docker Compose PostgreSQL | 0 chunk warning `> 500 kB`, `/order/:qrToken` mobile-first, modal QR SVG offline & in thẻ `/tables`, drawer QR realtime `/pos`, backup UI `/settings`, Docker PG runtime & Go-Live checklist |

### Nguyên tắc Cô lập An toàn
- **TUYỆT ĐỐI KHÔNG** chạm `backend/data/dashboard.db` hoặc `backend/data/backups/`.
- Runner `tests/phase6/run_all.py` tạo thư mục tạm `/tmp/cafe_p6_qa_<random>/` (instance chính) và `/tmp/cafe_p6_qa_rl_<random>/` (instance phụ Rate Limiter), luôn truyền:
  - `DATABASE_URL=sqlite:///tmp/cafe_p6_qa_.../test.db?mode=rwc`
  - `BACKUP_DIR=/tmp/cafe_p6_qa_.../backups`
  - `AUTH_RATE_LIMIT_PER_MIN=0` (instance chính, cổng mặc định **`18092`**) hoặc `3` (instance phụ, cổng trống từ **`18093`**).
- Guard `guard_not_dev_path()` chặn mọi đường dẫn nằm trong `backend/data/`, đồng thời `snapshot_dev_data_state()` đối chiếu cả `dashboard.db` lẫn danh sách file trong `backend/data/backups/` trước và sau khi chạy.

---

## 3. Ma trận Phân quyền RBAC Phase 6

| Nhóm / Endpoint | Unauth | `barista` | `cashier` | `manager` | `admin` |
| --- | :---: | :---: | :---: | :---: | :---: |
| `GET /api/public/qr/{qr_token}/menu` | `200` (token hợp lệ) | `200` | `200` | `200` | `200` |
| `POST /api/public/qr/{qr_token}/orders` | `201` (token hợp lệ) | `201` | `201` | `201` | `201` |
| `GET /api/public/qr/{qr_token}/requests/{request_id}` | `200` / `404` (IDOR) | `200` / `404` | `200` / `404` | `200` / `404` | `200` / `404` |
| `POST /api/tables/{id}/qr-token/rotate` | `401` | **`403`** | **`403`** | `200` | `200` |
| `GET /api/qr-orders?status=...` | `401` | **`403`** | `200` | `200` | `200` |
| `POST /api/qr-orders/{id}/approve` | `401` | **`403`** | `200` | `200` | `200` |
| `POST /api/qr-orders/{id}/reject` | `401` | **`403`** | `200` | `200` | `200` |
| `GET /api/system/info` | `401` | **`403`** | **`403`** | **`403`** | **`200`** |
| `GET /api/system/backups` | `401` | **`403`** | **`403`** | **`403`** | **`200`** |
| `POST /api/system/backups` | `401` | **`403`** | **`403`** | **`403`** | **`201`** |
| `POST /api/system/backups/{id}/verify` | `401` | **`403`** | **`403`** | **`403`** | **`200`** |
| `GET /api/system/backups/{id}/download` | `401` | **`403`** | **`403`** | **`403`** | **`200`** |
| `DELETE /api/system/backups/{id}` | `401` | **`403`** | **`403`** | **`403`** | **`204`** |

---

## 4. Danh sách Test Cases Chi tiết (`TC-P6-001` → `TC-P6-080`)

> **Thống kê:** Tổng **80 test cases** — **64 Tự động** (`12 Auto (Static)` + `11 Auto (Spawned)` + `41 Auto` HTTP/SSE) và **16 Thủ công / Build / Docker PG** (`Manual UI`).

### Nhóm 1: Migration Parity & Production Config (`TC-P6-001` – `TC-P6-012`)

| ID | Tiêu đề | Điều kiện / Bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P6-001` | Đồng bộ `>= 8` file migration & giữ nguyên 7 migration cũ | So sánh `backend/migrations/{sqlite,postgres}/` | Danh sách `.sql` đồng nhất, `len >= 8`, đủ 8 file bắt buộc; `init`..`phase5` nguyên vẹn | P0 | Auto (Static) |
| `TC-P6-002` | `ALTER cafe_tables.qr_token` & `UNIQUE INDEX` | Parse `20261227000007_phase6_qr_order_and_production.sql` | SQLite `ADD COLUMN qr_token TEXT;` ↔ PG `ADD COLUMN IF NOT EXISTS qr_token TEXT;`; cả 2 có `CREATE UNIQUE INDEX IF NOT EXISTS idx_cafe_tables_qr_token ON cafe_tables (qr_token)` | P0 | Auto (Static) |
| `TC-P6-003` | Parity 2 bảng mới Phase 6, cột, `NOT NULL` & `TIMESTAMPTZ` | Đối chiếu từng cột 2 driver | Đúng thứ tự `qr_order_requests`, `backup_records`; `reviewed_at`/`created_at` là `TEXT`↔`TIMESTAMPTZ`; `NOT NULL` khớp 100% | P0 | Auto (Static) |
| `TC-P6-004` | Tiền & dung lượng `INTEGER`↔`BIGINT` | Kiểm tra `estimated_total`, `size_bytes` | SQLite `INTEGER` ↔ PostgreSQL `BIGINT` | P0 | Auto (Static) |
| `TC-P6-005` | Parity `PK`, `UNIQUE`, 4 `CHECK` & 4 `FOREIGN KEY` | Parse constraints 2 driver | PK `id`; UNIQUE `request_code`/`filename`; 4 CHECK (`status`, `estimated_total>=0`, `driver`, `size_bytes>=0`); 4 FK (`CASCADE` `table_id`, `SET NULL` `approved_order_id`/`reviewed_by`/`created_by`) | P0 | Auto (Static) |
| `TC-P6-006` | Parity 5 `CREATE [UNIQUE] INDEX` | Parse tất cả index trong file migration Phase 6 | Khớp chính xác 5 index (`idx_cafe_tables_qr_token` UNIQUE, 3 index `qr_order_requests`, 1 index `backup_records`) | P1 | Auto (Static) |
| `TC-P6-007` | An toàn DDL | Quét từ khóa phá hủy & `ALTER TABLE` | Không chứa `DROP TABLE`, `DROP COLUMN`, `TRUNCATE`, `DELETE FROM`; chỉ `ALTER TABLE cafe_tables` | P0 | Auto (Static) |
| `TC-P6-008` | Static check `frontend/nginx.conf` | Parse block `/api/kds/stream`, `/assets/`, `/` | `proxy_buffering off`, `proxy_cache off`, `proxy_read_timeout 3600s`, `chunked_transfer_encoding on`, `X-Forwarded-For`, `gzip on`, `client_max_body_size 10m`, 3 security headers, `/assets/` `immutable`, SPA fallback | P0 | Auto (Static) |
| `TC-P6-009` | Static check `docker-compose*.yml` | Parse `docker-compose.yml` & `docker-compose.sqlite.yml` | Đủ `healthcheck` (PG: 3, SQLite: 2) kèm `/api/health`, `AUTH_RATE_LIMIT_PER_MIN`, `BACKUP_DIR`, volume backup bền vững | P0 | Auto (Static) |
| `TC-P6-010` | Static check `.env.example` & `backend/.env.example` | Đọc cả 2 file cấu hình mẫu | Có `AUTH_RATE_LIMIT_PER_MIN` (`60` root / `0` backend dev) & `BACKUP_DIR` | P1 | Auto (Static) |
| `TC-P6-011` | Thứ tự advisory lock PostgreSQL | Parse hàm `approve_qr_order` trong `backend/src/db/qr_orders.rs` | `pg_advisory_xact_lock(71001)` đứng trước `pg_advisory_xact_lock(71007)` và trước `FOR UPDATE` | P0 | Auto (Static) |
| `TC-P6-012` | Code splitting Vite, public `/order/:qrToken` & defaults | Kiểm tra `vite.config.ts`, `App.tsx`, `config.rs` | Có 4 `manualChunks` (`react-vendor`, `recharts`, `lucide`, `qrcode`), `React.lazy`+`Suspense`, `/order/:qrToken` ngoài `ProtectedRoute`, `AUTH_RATE_LIMIT_PER_MIN` mặc định `0` | P1 | Auto (Static) |

### Nhóm 2: QR Token Backfill/Rotate & Public Guest QR Order API (`TC-P6-013` – `TC-P6-026`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P6-013` | Backfill 12 bàn seed | `GET /api/tables` | `>= 12` bàn, tất cả có `qr_token` duy nhất khớp `^[0-9a-f]{32}$` | P0 | Auto |
| `TC-P6-014` | Tạo bàn mới tự có `qr_token` | `POST /api/tables` | Tự sinh `qr_token` 32 hex chars duy nhất khác toàn bộ bàn cũ | P0 | Auto |
| `TC-P6-015` | Tự backfill `qr_token` khi restart | Đặt `qr_token = NULL` trên 1 bàn QA trong SQLite tạm → `restart()` + `ctx.tokens.clear()` | Tự sinh token 32 hex chars mới khác token cũ | P0 | Auto (Spawned) |
| `TC-P6-016` | RBAC xoay `qr_token` | Unauth, `barista`, `cashier`, `manager`, `admin`, ID lạ trên `POST /api/tables/{id}/qr-token/rotate` | Unauth `401`; `barista`/`cashier` `403`; `manager`/`admin` `200`; ID lạ `404` | P0 | Auto |
| `TC-P6-017` | Rotate vô hiệu mã cũ & ghi audit | Xoay token → gọi public menu bằng mã cũ & mã mới → kiểm `audit_logs` | Mã cũ trả **`404`** ngay; mã mới trả `200`; có audit `table.qr_token.rotate` (`rotated=true`, không lưu raw token) | P0 | Auto |
| `TC-P6-018` | Public menu không JWT & ẩn món hết/ẩn | Tạo món `available`, `out_of_stock`, `inactive`, topping bật/tắt → `GET /api/public/qr/{tok}/menu` | `200` không cần JWT; trả đủ `store`/`table`/`categories`/`products`/`modifier_groups`; ẩn `out_of_stock`, `inactive`, topping `is_available=false` | P0 | Auto |
| `TC-P6-019` | Public menu không rò rỉ nội bộ | Quét đệ quy key & value response menu công khai | Không chứa `weighted_avg_cost`, `unit_cost_snapshot`, `bank_account_no`, `password_hash`, `pin_hash`, `$argon2`, `qr_token`, `recipes`, `current_stock`, hay số TK ngân hàng thật | P0 | Auto |
| `TC-P6-020` | Token sai / bàn khóa / khu vực khóa | Gọi đủ 3 public endpoint với token sai, rỗng/dài `>128`, bàn `is_active=false`, khu vực `is_active=false` | Tất cả trả **`404`** | P0 | Auto |
| `TC-P6-021` | Validation gửi đơn QR | Giỏ rỗng, `items > 50`, `qty` `0`/`-2`/`100`, món `out_of_stock`, `inactive`, thiếu modifier bắt buộc, vượt max length tên/SĐT/ghi chú | Tất cả trả **`400`** kèm JSON `{"error": "..."}` | P0 | Auto |
| `TC-P6-022` | **Server-side pricing chống giả mạo giá** | Gửi kèm `unit_price: 1`, `line_total: 2`, `estimated_total: 0`, `total_amount: 1` với Size L + Topping × 2 | `201 Created`; server bỏ qua giá giả, tính đúng `unit_price=60.000₫`, `estimated_total=120.000₫`, `status="pending"` | P0 | Auto |
| `TC-P6-023` | Sinh mã tuần tự `QR-YYYYMMDD-0001` | Gửi 2 yêu cầu liên tiếp | Đúng regex `QR-YYYYMMDD-XXXX` múi giờ VN, số thứ tự tăng `+1` | P0 | Auto |
| `TC-P6-024` | SSE `qr_order.created` | Mở `http.client` `/api/kds/stream` bằng token `cashier`, gửi đơn QR | Nhận `qr_order.created` trong `< 2s` với đủ `request_id`, `request_code`, `table_id`, `item_count`, `estimated_total` | P0 | Auto |
| `TC-P6-025` | Khách poll trạng thái đúng bàn | `GET /api/public/qr/{tok_a}/requests/{req_1}` | `200`, đúng `status="pending"`, không lộ `table_id` / `approved_order_id` | P0 | Auto |
| `TC-P6-026` | **Chống IDOR nghiêm ngặt** | Dùng `qr_token` bàn B đọc `request_id` bàn A (và ngược lại), token cũ sau rotate đọc request cũ, `request_id` lạ | Tất cả trả **`404`** | P0 | Auto |

### Nhóm 3: Staff QR Approval / Rejection & POS/KDS Integration (`TC-P6-027` – `TC-P6-038`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P6-027` | RBAC `/api/qr-orders*` | Unauth, `barista`, `cashier`, `manager`, `admin` | Unauth `401`; `barista` **`403`** trên list/approve/reject; `cashier`/`manager`/`admin` `200` | P0 | Auto |
| `TC-P6-028` | Lọc `?status=`, FIFO & lỗi filter | `?status=unknown`, `?status=pending` | Filter sai `400`; `pending` sắp xếp tăng dần (`ASC` FIFO) | P1 | Auto |
| `TC-P6-029` | **Kịch bản A: Duyệt bàn trống (`available`)** | `POST /api/qr-orders/{id}/approve` | `200`, `created_new_order=true`, tạo đơn `dine_in` mới `HD-YYYYMMDD-xxxx`, bàn chuyển `occupied`, gắn `approved_order_id`, đúng `subtotal` | P0 | Auto |
| `TC-P6-030` | KDS & khách poll sau Kịch bản A | `GET /api/kds/queue` + khách poll `/requests/{id}` | Đơn xuất hiện trên KDS; khách thấy `status="approved"` & đúng `invoice_number` | P0 | Auto |
| `TC-P6-031` | SSE sau duyệt Kịch bản A | Bắt stream `/api/kds/stream` | Phát đủ `qr_order.reviewed` (`status="approved"`, `created_new_order=true`) + `order.created` | P0 | Auto |
| `TC-P6-032` | **Kịch bản B: Gộp vào đơn `open` sẵn có** | Mở sẵn đơn `dine_in` (`30k`) trên bàn → gửi QR (`90k`) → duyệt | `created_new_order=false`, cùng `order.id` & `invoice_number`, không sinh đơn thứ 2 (`total=1`), `subtotal=120k`, `approved_order_id` trỏ đúng đơn cũ | P0 | Auto |
| `TC-P6-033` | SSE sau duyệt Kịch bản B | Bắt stream `/api/kds/stream` | Phát đủ `qr_order.reviewed` (`created_new_order=false`) + `order.items_updated` (`item_count=2`) | P0 | Auto |
| `TC-P6-034` | Chặn xử lý lại yêu cầu đã `approved` | Duyệt lại / từ chối lại / ID lạ | `409 Conflict`, `409 Conflict`, `404` | P0 | Auto |
| `TC-P6-035` | Từ chối QR bắt buộc `reason` | Gửi `""`/`"   "` → `400`; gửi lý do hợp lệ → `200` + khách poll | Đặt `status="rejected"`, lưu `reject_reason`; khách poll thấy `status="rejected"` + `reject_reason` | P0 | Auto |
| `TC-P6-036` | SSE sau từ chối | Bắt stream `/api/kds/stream` | Phát `qr_order.reviewed` (`status="rejected"`, đúng `reject_reason`) | P0 | Auto |
| `TC-P6-037` | Chặn xử lý lại yêu cầu đã `rejected` | Duyệt / từ chối lại yêu cầu đã từ chối | Cả hai trả **`409 Conflict`** | P0 | Auto |
| `TC-P6-038` | Tái xác minh tồn kho món khi duyệt | Đổi món sang `out_of_stock` sau khi khách gửi QR → duyệt | Trả `400`, giữ nguyên `status="pending"` (không tạo đơn mồ côi) | P1 | Auto |

### Nhóm 4: Database Hot Backup (`VACUUM INTO`), Verify, Download & Delete (`TC-P6-039` – `TC-P6-051`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P6-039` | **RBAC `admin` ONLY** | Unauth, `manager`, `cashier`, `barista` trên `/api/system/info` & 5 route `/api/system/backups*` | Unauth `401`; cả `manager`, `cashier`, `barista` đều bị **`403`** | P0 | Auto |
| `TC-P6-040` | Metadata `GET /api/system/info` | Gọi bằng `admin` | Đủ 8 trường; `security_headers_enabled=true`, `db_driver="sqlite"`, `backup_dir` trỏ đúng temp `/tmp/cafe_p6_qa_*/backups` | P0 | Auto |
| `TC-P6-041` | Tạo hot backup (`VACUUM INTO`) | `POST /api/system/backups` kèm `note` có khoảng trắng | `201`, tạo file `.db` trong temp `BACKUP_DIR`, `size_bytes > 0` khớp đĩa, `file_exists=true`, `note` đã trim | P0 | Auto |
| `TC-P6-042` | Danh sách backups & đếm tổng | `GET /api/system/backups` & `GET /api/system/info` | Bản mới nhất lên đầu, có `created_by_name`, `total_backups` tăng `+1` | P1 | Auto |
| `TC-P6-043` | Kiểm tra toàn vẹn `/verify` | `POST /api/system/backups/{id}/verify` | `200`, `ok=true`, `file_exists=true`, `size_bytes > 0`, `table_count >= 28` khớp số bảng non-`sqlite_%` live DB, `integrity_message` chứa `PRAGMA integrity_check = ok` | P0 | Auto |
| `TC-P6-044` | Mở trực tiếp `.db` bằng `sqlite3` stdlib | Kết nối read-only tới file backup trong temp `BACKUP_DIR` | `PRAGMA integrity_check == ['ok']`, chứa dữ liệu thực (`users >= 4`, `cafe_tables >= 12`, `qr_order_requests >= 1`) | P0 | Auto (Spawned) |
| `TC-P6-045` | Tải xuống `/download` | `http_get_raw` tới `/api/system/backups/{id}/download` | `200`, `Content-Disposition: attachment; filename="..."`, `Cache-Control: no-store`, `Content-Length` đúng, byte khớp 100% file đĩa, bản tải về mở bằng `sqlite3` `integrity_check == 'ok'` | P0 | Auto |
| `TC-P6-046` | Xử lý khi file backup mất trên đĩa | Xóa file vật lý tạm → gọi `/verify` & `/download` | `/verify` trả `200` (`ok=false`, `file_exists=false`); `/download` trả `404` | P1 | Auto (Spawned) |
| `TC-P6-047` | **Chống Path Traversal (`../`)** | ID chứa `..%2F..%2Fetc%2Fpasswd`; chèn synthetic `filename='../outside_secret.db'` trong SQLite tạm | ID bị `400`/`404`; filename traversal bị **`400`/`403`** trên `/download`, `ok=false`/`file_exists=false` trên `/verify` | P0 | Auto (Spawned) |
| `TC-P6-048` | Xóa backup (`DELETE 204`) | `DELETE /api/system/backups/{id}` → gọi lại `DELETE`/`verify`/`download` | `204`, xóa sạch file vật lý lẫn bản ghi DB; các lời gọi sau đều `404` | P0 | Auto |
| `TC-P6-049` | Verify phát hiện file `.db` hỏng | Ghi đè byte rác vào bản backup tạm → gọi `/verify` | `200`, `ok=false`, `file_exists=true`, có `integrity_message` mô tả lỗi | P0 | Auto (Spawned) |
| `TC-P6-050` | Hot backup WAL song song ghi đơn QR | Tạo thread gọi `POST /api/system/backups` đồng thời gửi đơn QR | Cả hai trả `201`, verify `ok=true` (không lỗi SQLite locked) | P1 | Auto |
| `TC-P6-051` | Edge cases payload backup | Gửi body `{}` & `note` dài `350` ký tự | Cả hai `201`, `note` được cắt còn tối đa `300` ký tự | P2 | Auto |

### Nhóm 5: Production Security, Rate Limiter, Graceful Shutdown, Audit & Restart (`TC-P6-052` – `TC-P6-064`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P6-052` | 3 Security Headers trên mọi response | Kiểm tra `/api/health` (`200`), public menu (`200`/`404`), `/api/auth/me` (`401`/`200`), `/api/system/info` (`403`/`200`) | Đủ `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: strict-origin-when-cross-origin` | P0 | Auto |
| `TC-P6-053` | Dev default `AUTH_RATE_LIMIT_PER_MIN=0` | Gửi 10 request `/api/auth/login` sai mật khẩu liên tiếp | Tất cả trả `401` (không bao giờ `429`) | P0 | Auto (Spawned) |
| `TC-P6-054` | **Rate Limiter `429` (`AUTH_RATE_LIMIT_PER_MIN=3`)** | Instance phụ loopback (không header XFF): gửi 3 req `/api/auth/login` → req 4 | 3 req đầu `401`; req 4 trả **`429`**, **`Retry-After`** (`1..60`), JSON `{"error": "Quá nhiều yêu cầu..."}` tiếng Việt + 3 Security Headers | P0 | Auto (Spawned) |
| `TC-P6-055` | Chia sẻ bucket IP, cô lập IP khác & `X-Real-IP` | IP A (`XFF`): 2 login + 1 pin-login → public QR; IP B (`XFF`); `/api/health` từ IP A; `X-Real-IP` 4 req | IP A QR bị `429`; IP B `200`; `/api/health` `200` (không giới hạn); `X-Real-IP` req 4 bị `429` | P0 | Auto (Spawned) |
| `TC-P6-056` | **Graceful Shutdown (`SIGTERM`)** | Gửi `SIGTERM` tới process backend phụ | Thoát sạch `exit_code == 0`, log chứa `"SIGTERM"` & `"tắt an toàn"` | P0 | Auto (Spawned) |
| `TC-P6-057` | Audit logs QR | `list(iter_all_audit_logs(...))` + `json.loads(details_json)` | Đủ `table.qr_token.rotate`, `qr_order.approve` (cả `created_new_order=true` & `false`), `qr_order.reject` (`reject_reason`) | P0 | Auto |
| `TC-P6-058` | Audit logs Backup | `list(iter_all_audit_logs(...))` + `json.loads(details_json)` | Đủ `system.backup.create` (`filename`, `size_bytes`) & `system.backup.delete` (`filename`) | P0 | Auto |
| `TC-P6-059` | Quét rò rỉ secret Phase 6 | Quét `/api/system/info`, `/backups`, `/qr-orders`, `/tables`, public menu, `/audit-logs` | Không có `$argon2`, `password_hash`, `pin_hash`, demo passwords/PINs, hoặc `jwt_secret` | P0 | Auto |
| `TC-P6-060` | Raw SQLite constraints Phase 6 | Trên bản sao DB tạm (`PRAGMA foreign_keys = ON`) | Chặn trùng `qr_token`, `request_code`, `filename`; chặn `status`/`driver` sai, `estimated_total < 0`, `size_bytes < 0`; xóa bàn `CASCADE` `qr_order_requests` | P0 | Auto (Spawned) |
| `TC-P6-061` | Hồi quy nhanh Phase 0–5 | Gọi 10 endpoint đại diện Phase 0–5 | Tất cả trả `200` | P0 | Auto |
| `TC-P6-062` | **Bền vững sau `restart()`** | `ctx.backend.restart()` + `ctx.tokens.clear()` | `qr_token` (đã rotate), `qr_order_requests`, `backup_records` & `file_exists=true` khớp 100% | P0 | Auto (Spawned) |
| `TC-P6-063` | Cô lập đường dẫn dev | Kiểm tra `db_path` & `backup_dir` của backend spawned | Nằm hoàn toàn trong `/tmp/cafe_p6_qa_*`, khác `backend/data/dashboard.db` & `backend/data/backups` | P0 | Auto (Spawned) |
| `TC-P6-064` | `system/info` instance phụ Rate Limiter | Gọi `/api/system/info` trên instance phụ | Báo đúng `auth_rate_limit_per_min == 3` & `backup_dir` cô lập riêng | P1 | Auto (Spawned) |

### Nhóm 6: Frontend Build, Manual UI Checklist & Docker Production (`TC-P6-065` – `TC-P6-080`)

| ID | Nhóm | Tiêu đề | Các bước thực hiện | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P6-065` | FE Build | Type-check & Vite Code Splitting | `cd frontend && npm run build` | `tsc -b` 0 lỗi, `vite build` **0 cảnh báo chunk `> 500 kB`** (`react-vendor`, `recharts`, `lucide`, `qrcode`, `QrOrderPage` tách riêng) | P0 | Manual UI |
| `TC-P6-066` | UI QR | Trang gọi món `/order/:qrToken` (không đăng nhập) | Mở trực tiếp `/order/<qr_token>` trên tab ẩn danh | Không bị redirect sang `/login`; hiển thị tên quán, tên bàn/khu vực, danh mục & chỉ món `available` | P0 | Manual UI |
| `TC-P6-067` | UI QR | Mobile-first `390×844` — chọn Size/Topping & giỏ hàng | Tìm kiếm/lọc danh mục, mở modal chọn Size/Đường/Đá/Topping bắt buộc, kiểm giỏ nổi | Không tràn ngang, nút cộng/trừ mượt, kiểm bắt buộc nhóm modifier đúng tiếng Việt | P0 | Manual UI |
| `TC-P6-068` | UI QR | Gửi đơn & tự polling trạng thái (URL `?req=`) | Gửi yêu cầu → F5 tải lại trang → duyệt trên `/pos` | Giữ mã theo dõi qua `?req=` & `localStorage`; tự cập nhật `Đã duyệt` + mã `HD-...` (hoặc `Từ chối` + lý do) mỗi 4s | P0 | Manual UI |
| `TC-P6-069` | UI QR | Token QR sai / bàn bị khóa | Mở `/order/token-khong-ton-tai` | Hiện màn hình lỗi thân thiện tiếng Việt (không trắng trang) | P1 | Manual UI |
| `TC-P6-070` | UI Tables | Modal QR SVG offline 100% LAN | Vào `/tables` → nhấn nút **QR** trên 1 bàn (kể cả khi ngắt Internet ngoài) | Hiển thị mã **QR SVG offline**, link `/order/<qr_token>`, nút **Copy link** & **Mở trang gọi món** | P0 | Manual UI |
| `TC-P6-071` | UI Tables | In thẻ QR để bàn & Đổi mã QR mới | Bấm **In thẻ QR để bàn**; đăng nhập `manager` bấm **Đổi mã QR mới** vs đăng nhập `cashier` | Print preview thẻ QR gọn đẹp; `manager` xoay được mã (mã cũ lập tức `404`); `cashier` không thấy nút xoay | P0 | Manual UI |
| `TC-P6-072` | UI POS | Drawer duyệt yêu cầu QR realtime | Mở `/pos`, gửi đơn QR từ tab điện thoại khác | Nút **Yêu cầu QR** nhảy badge realtime nhờ SSE `qr_order.created` mà không cần F5 | P0 | Manual UI |
| `TC-P6-073` | UI POS | Duyệt vào bàn / Từ chối kèm lý do trên drawer | Duyệt 1 đơn (bàn trống & bàn có đơn `open`); từ chối 1 đơn kèm lý do | Cập nhật sơ đồ bàn & hóa đơn tức thì; chặn từ chối trống lý do | P0 | Manual UI |
| `TC-P6-074` | UI Settings | Khu vực **Sao lưu Database & Bảo mật Production** | Đăng nhập `admin` mở `/settings` (cuộn ngoài `<form>` chính) | Hiện 5 thẻ trạng thái hệ thống (driver, rate limit, backup dir, tổng bản sao, security headers) | P0 | Manual UI |
| `TC-P6-075` | UI Settings | Tạo backup, Verify, Tải về & Xóa | Nhập ghi chú → **Tạo bản sao lưu mới** → **Verify** → **Tải về** → **Xóa** | Verify báo OK + số bảng; tải được file `.db`/`.json`/`.sql`; xóa sạch dòng khỏi bảng | P0 | Manual UI |
| `TC-P6-076` | UI RBAC | Chặn truy cập `/settings` với vai trò khác | Đăng nhập `manager`/`cashier`/`barista` gõ `/settings` | Bị chuyển hướng/từ chối truy cập | P0 | Manual UI |
| `TC-P6-077` | Docker SQLite | Smoke test `docker-compose.sqlite.yml` | `docker compose -f docker-compose.sqlite.yml up -d --build` | `backend` & `frontend` đạt `healthy`, Nginx `/api/kds/stream` truyền SSE tức thì, tạo/tải backup vào volume `sqlite_data` | P1 | Manual UI |
| `TC-P6-078` | Docker PG | **Runtime test trên PostgreSQL 16 thật** | `docker compose up -d --build` + `python3 -B tests/phase6/run_all.py --base-url http://127.0.0.1:8080` | Pass toàn bộ HTTP/Static parity; xác nhận migration `qr_token`/`qr_order_requests`/`backup_records` (`BIGINT`/`TIMESTAMPTZ`), `pg_dump` hoặc JSON snapshot verify OK | P0 | Manual UI |
| `TC-P6-079` | Proxy SSE | Kiểm chứng Nginx `proxy_buffering off` qua container | Mở `/pos` & `/order/:qrToken` qua cổng `3000` (Nginx) | Event `qr_order.created` & `qr_order.reviewed` truyền `< 1s`, headers bảo mật đầy đủ, `gzip` bật | P1 | Manual UI |
| `TC-P6-080` | Go-Live | Checklist bảo mật Go-Live (`DEPLOYMENT_GUIDE.md`) | Rà soát `JWT_SECRET` ≥ 32 ký tự, `SEED_DEMO_DATA=false`, đổi mật khẩu/PIN demo, `AUTH_RATE_LIMIT_PER_MIN=60`, `CORS_ORIGIN`, IP LAN tĩnh | Hoàn tất toàn bộ checklist trước khi bàn giao quán vận hành thực tế | P0 | Manual UI |

---

## 5. Bảng Ánh xạ Test Case ↔ Bộ Test Tự động (`tests/phase6/`)

| File script | Phạm vi Test Cases | Số TC |
| --- | --- | :---: |
| [test_01_migration_and_config_parity.py](../../tests/phase6/test_01_migration_and_config_parity.py) | `TC-P6-001` – `TC-P6-012` (Static DDL, Nginx, Docker Compose, Env, Lock Order, Vite/App) | 12 |
| [test_02_qr_tokens_and_public_api.py](../../tests/phase6/test_02_qr_tokens_and_public_api.py) | `TC-P6-013` – `TC-P6-026` (Backfill/Rotate, Public Menu, Leak Scan, Pricing, SSE `qr_order.created`, Anti-IDOR) | 14 |
| [test_03_qr_approval_pos_kds.py](../../tests/phase6/test_03_qr_approval_pos_kds.py) | `TC-P6-027` – `TC-P6-038` (RBAC, FIFO, Kịch bản A/B, KDS, SSE `qr_order.reviewed`, `409`, Reject, OOS) | 12 |
| [test_04_backups_and_system_info.py](../../tests/phase6/test_04_backups_and_system_info.py) | `TC-P6-039` – `TC-P6-051` (Admin-only RBAC, `VACUUM INTO`, Verify, `sqlite3`, Download, Path Traversal, Delete, WAL) | 13 |
| [test_05_security_ratelimit_audit_restart.py](../../tests/phase6/test_05_security_ratelimit_audit_restart.py) | `TC-P6-052` – `TC-P6-064` (Security Headers, Rate Limit `429`, `SIGTERM`, Audit Logs, Secret Scan, Constraints, Regression, Restart) | 13 |
| **Tổng tự động** | `TC-P6-001` – `TC-P6-064` | **64** |
| Thủ công / Build / Docker PG | `TC-P6-065` – `TC-P6-080` | **16** |
| **Tổng cộng** | `TC-P6-001` – `TC-P6-080` | **80** |

---

## 6. Tiêu chí Nghiệm thu Phase 6 (Exit Criteria) & Lệnh Chạy cho QA

### 6.1. Exit Criteria (v1.0 Release Gate)
- **100%** test case mức `P0` ở cả nhóm tự động (`TC-P6-001` → `TC-P6-064`) và `Manual UI` / Build / Docker PG (`TC-P6-065` → `TC-P6-080`) đạt **PASS**.
- `python3 -B tests/phase6/run_all.py` trả exit code `0`, 0 lỗi `500`, 0 rò rỉ dữ liệu nội bộ / secret trên public API và `audit_logs`.
- `backend/data/dashboard.db` và `backend/data/backups/` nguyên vẹn 100% trước và sau kiểm thử.
- Không còn bug Severity Critical/High đang mở trên toàn bộ luồng v1.0 (Phase 0–6).

### 6.2. Lệnh Chạy Nghiệm thu
```bash
# Kiểm tra tĩnh SQLite ↔ PostgreSQL parity & cấu hình production (12 TCs)
python3 -B tests/phase6/run_all.py --static-only

# Chạy full 64 test tự động trên SQLite tạm & temp BACKUP_DIR (port 18092, RL aux port 18093)
python3 -B tests/phase6/run_all.py

# Chạy với binary build sẵn
python3 -B tests/phase6/run_all.py --binary backend/target/debug/cafe-management-backend

# Chạy trên server PostgreSQL thật / staging
python3 -B tests/phase6/run_all.py --base-url http://127.0.0.1:8080
```
