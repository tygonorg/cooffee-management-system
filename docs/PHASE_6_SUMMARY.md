# Tài liệu Kỹ thuật & Hướng dẫn Review — Phase 6 (Final v1.0)
# QR Order Tự Gọi Món Tại Bàn, Sao Lưu & Kiểm Tra Toàn Vẹn Database & Production Hardening

> **Dự án:** Hệ thống Quản lý Quán Cà Phê (Cafe Management System)  
> **Commit nền tảng:** `3e159c9` (`main`, Phase 0 `92/92`, Phase 1 `95/95`, Phase 2 `80/80`, Phase 3 `76/76`, Phase 4 `68/68`, Phase 5 `68/68` = **479/479 PASS**)  
> **Trạng thái:** Hoàn thành triển khai & kiểm tra kỹ thuật Phase 6 (**chưa commit/push** — sẵn sàng bàn giao QA độc lập Phase 6)  
> **Tài liệu liên quan:** [CAFE_MANAGEMENT_PLAN.md](CAFE_MANAGEMENT_PLAN.md) · [DEPLOYMENT_GUIDE.md](DEPLOYMENT_GUIDE.md) · [PHASE_5_SUMMARY.md](PHASE_5_SUMMARY.md)  
> **Ngôn ngữ / Tiền tệ / Múi giờ mặc định:** Tiếng Việt · `VNĐ (₫)` · `Asia/Ho_Chi_Minh`

---

## 1. Tổng quan Phạm vi Phase 6

### A. Database Migration song song (`20261227000007_phase6_qr_order_and_production.sql`)
- Giữ nguyên tuyệt đối 7 file migration cũ (`20260101000001_init.sql` → `20261227000006_phase5_finance_hr_reports.sql`).
- Tạo migration song song cho **SQLite** và **PostgreSQL**:
  1. **Mở rộng `cafe_tables`**: thêm cột `qr_token TEXT` + `UNIQUE INDEX idx_cafe_tables_qr_token`. Tự động sinh `qr_token` ngẫu nhiên an toàn (`16 byte OsRng → 32 hex chars`, 128-bit entropy) khi tạo bàn mới hoặc backfill tự động khi khởi động server / sau khi chạy migration (`ensure_all_tables_have_qr_tokens`).
  2. **Bảng `qr_order_requests`**: lưu yêu cầu gọi món QR chờ thu ngân duyệt (`request_code` dạng `QR-YYYYMMDD-0001`, `table_id FK CASCADE`, `status IN ('pending','approved','rejected')`, `items_json`, `estimated_total`, `approved_order_id FK SET NULL`, `reviewed_by`, `reviewed_at`, `reject_reason`, `created_at`).
  3. **Bảng `backup_records`**: nhật ký sao lưu DB (`id PK`, `filename UNIQUE`, `driver IN ('sqlite','postgres')`, `size_bytes`, `created_by FK SET NULL`, `note`, `created_at`).
- **Concurrency & Lock Order:**
  - SQLite: mọi write transaction dùng `pool.begin_with("BEGIN IMMEDIATE").await?`.
  - PostgreSQL: tuân thủ nghiêm ngặt thứ tự advisory lock toàn cục **`71001 < 71002 < 71003 < 71004 < 71005 < 71006 < 71007 (qr/backup) < row locks`**. Riêng `approve_qr_order` luôn lấy `71001` trước `71007` rồi mới `FOR UPDATE` để không bao giờ deadlock khi tạo hóa đơn `HD-YYYYMMDD-xxxx` mới.

### B. QR Order Tự Gọi Món Tại Bàn (Backend + Frontend)
- **Backend (`backend/src/models/qr_order.rs`, `backend/src/db/qr_orders.rs`, `backend/src/routes/qr_orders.rs`):**
  - `POST /api/tables/{id}/qr-token/rotate` (`admin`/`manager`): xoay `qr_token` mới, vô hiệu hóa mã QR cũ ngay lập tức và ghi `audit_logs` (`table.qr_token.rotate`).
  - **Public Guest API (không cần JWT — xác thực bằng `qr_token` của bàn & khu vực `is_active = true`):**
    - `GET /api/public/qr/{qr_token}/menu`: trả thông tin quán tối thiểu (`store_name`, `address`, `phone`), thông tin bàn/khu vực, và thực đơn công khai (`available` products, variants, `is_available` modifier options). **Tuyệt đối không lộ** giá vốn, công thức, tồn kho, tài khoản ngân hàng hay user.
    - `POST /api/public/qr/{qr_token}/orders`: kiểm tra `items` (1–50 dòng, SL 1–99), giới hạn độ dài `customer_name`/`customer_phone`/`notes`, tái sử dụng `prepare_order_items` để **tự tính lại 100% đơn giá & `estimated_total` trên server** (bỏ qua mọi giá client gửi lên), lưu `qr_order_requests` (`pending`), và **phát SSE `qr_order.created`** tới POS.
    - `GET /api/public/qr/{qr_token}/requests/{request_id}`: theo dõi trạng thái (`pending`/`approved`/`rejected`, kèm `invoice_number` nếu đã duyệt hoặc `reject_reason` nếu từ chối). **Chống IDOR nghiêm ngặt:** trả `404` nếu `request_id` không thuộc đúng `table_id` của `qr_token`.
  - **Staff Approval API (`admin`/`manager`/`cashier`):**
    - `GET /api/qr-orders?status=pending|approved|rejected`: FIFO (`ASC`) cho `pending`, mới nhất lên đầu (`DESC`) cho các trạng thái khác.
    - `POST /api/qr-orders/{id}/approve`: transaction nguyên tử → nếu bàn đang có đơn `open` thì **thêm món vào đơn đang mở** và tính lại tổng; ngược lại tạo đơn `dine_in` mới (`HD-YYYYMMDD-xxxx`, đổi bàn thành `occupied`). Cập nhật `qr_order_requests` sang `approved`, ghi `audit_logs` (`qr_order.approve`), phát SSE `qr_order.reviewed` + `order.created`/`order.items_updated`. Chặn duyệt lại (`409 Conflict`).
    - `POST /api/qr-orders/{id}/reject`: bắt buộc `reason` không rỗng (`400`), chặn xử lý lại (`409`), ghi `audit_logs` (`qr_order.reject`), phát SSE `qr_order.reviewed`.
- **Frontend:**
  - **`/order/:qrToken` (`QrOrderPage.tsx`, ngoài `ProtectedRoute`):** giao diện mobile-first tiếng Việt + VNĐ, tìm/lọc danh mục, modal chọn Size/Đường/Đá/Topping có kiểm tra nhóm bắt buộc, giỏ hàng nổi, gửi yêu cầu & tự động polling trạng thái mỗi 4s cho tới khi được duyệt/từ chối (lưu mã theo dõi vào URL `?req=` và `localStorage`).
  - **`/tables` (`TablesPage.tsx`):** nút **QR** trên từng bàn mở modal hiển thị mã **QR SVG 100% offline LAN** (thư viện `qrcode`), link `/order/<qr_token>`, nút **Copy link**, **Mở trang gọi món**, **In thẻ QR để bàn**, và **Đổi mã QR mới** (`admin`/`manager`).
  - **`/pos` (`PosPage.tsx`):** lắng nghe SSE `qr_order.created` & `qr_order.reviewed` (`useRealtimeEvents.ts`), nút **Yêu cầu QR** kèm badge số lượng chờ duyệt nổi bật mở slide-over drawer duyệt nhanh (**Duyệt vào bàn** / **Từ chối kèm lý do**).

### C. Sao lưu, Kiểm tra Toàn vẹn & Tải xuống Database (`admin` ONLY)
- **Backend (`backend/src/models/system.rs`, `backend/src/db/backups.rs`, `backend/src/routes/system.rs`):**
  - `GET /api/system/info`: trả `app_name`, `version`, `db_driver`, `timezone`, `auth_rate_limit_per_min`, `backup_dir`, `total_backups`, `security_headers_enabled`.
  - `GET /api/system/backups`: danh sách bản sao lưu kèm cờ `file_exists`.
  - `POST /api/system/backups`: tạo backup nóng:
    - **SQLite file:** dùng `VACUUM INTO ?` tạo snapshot nhất quán không khóa đọc (hỗ trợ WAL mode).
    - **SQLite `:memory:`:** fallback logical JSON snapshot (`cafe-logical-snapshot-v1`).
    - **PostgreSQL:** ưu tiên `pg_dump --no-owner --no-privileges`, fallback logical JSON snapshot nếu container không có `pg_dump`.
    - Lưu `backup_records` & `audit_logs` (`system.backup.create`).
  - `POST /api/system/backups/{id}/verify`: kiểm tra tồn tại + với `.db` mở kết nối **read-only** chạy `PRAGMA integrity_check` & đếm bảng; với `.json` parse & đếm bảng; với `.sql` kiểm tra nội dung DDL/DML.
  - `GET /api/system/backups/{id}/download`: stream 64KB chunk qua `ReceiverStream` kèm `Content-Disposition: attachment; filename="..."`, `Cache-Control: no-store`, và chống **path traversal** nghiêm ngặt (`canonicalize` + `starts_with(&canonical_dir)` + cấm `/`, `\`, `..`, `\0`).
  - `DELETE /api/system/backups/{id}`: xóa file an toàn trên đĩa + bản ghi DB + `audit_logs` (`system.backup.delete`).
- **Frontend (`/settings` — `SettingsPage.tsx`):** khu vực **Sao lưu Database & Bảo mật Production** tách ngoài `<form>` chính, hiển thị 5 thẻ trạng thái hệ thống, form tạo bản sao lưu kèm ghi chú, bảng quản lý với nút **Verify**, **Tải về**, **Xóa**.

### D. Production Hardening & Code Splitting
- **Rate Limiter (`backend/src/auth/rate_limit.rs`):** sliding-window 60s in-memory theo IP (`X-Forwarded-For` → `X-Real-IP` → `ConnectInfo<SocketAddr>`). **Mặc định `AUTH_RATE_LIMIT_PER_MIN=0` (tắt ở dev/test)** để tương thích 100% bộ hồi quy Phase 0–5; đặt `60` trong `docker-compose*.yml` và `.env.example`. Khi vượt ngưỡng trả `429 Too Many Requests` + `Retry-After` + JSON lỗi tiếng Việt. Tự dọn bucket khi > 4096 IP.
- **Security Headers Middleware:** gắn `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: strict-origin-when-cross-origin` cho **mọi response** (kể cả `401`, `429`, `404`).
- **Graceful Shutdown (`backend/src/main.rs`):** `axum::serve(..., app.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(shutdown_signal())` bắt `Ctrl+C` và `SIGTERM` trên Unix.
- **Nginx & Docker (`frontend/nginx.conf`, `docker-compose.yml`, `docker-compose.sqlite.yml`, `.env.example`, `backend/.env.example`):**
  - `location = /api/kds/stream`: `proxy_buffering off`, `proxy_cache off`, `proxy_read_timeout 3600s`, `chunked_transfer_encoding on`.
  - Bật `gzip`, cache `1y immutable` cho `/assets/`, security headers, `client_max_body_size 10m`.
  - Bổ sung `healthcheck` cho cả `backend` & `frontend`, biến `AUTH_RATE_LIMIT_PER_MIN=60` và `BACKUP_DIR=/app/data/backups`.
- **Frontend Code Splitting (`App.tsx` + `vite.config.ts`):**
  - Lazy-load toàn bộ 17 pages qua `React.lazy` + `Suspense` với fallback tiếng Việt.
  - Tách `manualChunks`: `react-vendor`, `recharts`, `lucide`, `qrcode`.

---

## 2. Danh sách API Endpoints Phase 6

| Nhóm | HTTP | Endpoint | Role | Mô tả |
| --- | --- | --- | --- | --- |
| QR Table | `POST` | `/api/tables/{id}/qr-token/rotate` | `admin`, `manager` | Xoay `qr_token` mới (vô hiệu hóa mã cũ) |
| QR Public | `GET` | `/api/public/qr/{qr_token}/menu` | Public (rate-limited) | Thực đơn công khai (`available`), thông tin bàn/quán |
| QR Public | `POST` | `/api/public/qr/{qr_token}/orders` | Public (rate-limited) | Khách gửi yêu cầu gọi món (server tự tính giá + SSE) |
| QR Public | `GET` | `/api/public/qr/{qr_token}/requests/{request_id}` | Public (rate-limited) | Theo dõi trạng thái (chống IDOR theo `table_id`) |
| QR Staff | `GET` | `/api/qr-orders?status=` | `admin`, `manager`, `cashier` | Danh sách yêu cầu QR chờ duyệt / đã xử lý |
| QR Staff | `POST` | `/api/qr-orders/{id}/approve` | `admin`, `manager`, `cashier` | Duyệt nguyên tử (gộp đơn mở hoặc tạo đơn mới + SSE) |
| QR Staff | `POST` | `/api/qr-orders/{id}/reject` | `admin`, `manager`, `cashier` | Từ chối kèm lý do bắt buộc (`400` nếu trống) |
| System | `GET` | `/api/system/info` | `admin` | Thông tin phiên bản, driver, rate limit, backup dir |
| Backup | `GET` | `/api/system/backups` | `admin` | Danh sách bản sao lưu + `file_exists` |
| Backup | `POST` | `/api/system/backups` | `admin` | Tạo bản sao lưu nóng (`VACUUM INTO` / `pg_dump` / JSON) |
| Backup | `POST` | `/api/system/backups/{id}/verify` | `admin` | Kiểm tra toàn vẹn (`PRAGMA integrity_check` read-only) |
| Backup | `GET` | `/api/system/backups/{id}/download` | `admin` | Stream tải file (`attachment`, chống path traversal) |
| Backup | `DELETE` | `/api/system/backups/{id}` | `admin` | Xóa file backup & bản ghi DB |

---

## 3. Kết quả Vite Build (Code Splitting — 0 Warnings)

Trước Phase 6: 1 bundle duy nhất **`1,362.52 kB`** (cảnh báo chunk > 500 kB).  
Sau Phase 6 (`vite build` trong `4.11s`, **0 warnings**):

| Chunk | Dung lượng | Gzip |
| --- | --- | --- |
| `dist/assets/index-*.js` (entry) | **62.29 kB** | 15.66 kB |
| `dist/assets/react-vendor-*.js` | **306.19 kB** | 96.17 kB |
| `dist/assets/recharts-*.js` | **497.64 kB** | 141.55 kB |
| `dist/assets/lucide-*.js` | **39.74 kB** | 8.14 kB |
| `dist/assets/qrcode-*.js` | **25.40 kB** | 9.97 kB |
| `dist/assets/QrOrderPage-*.js` (public mobile) | **21.15 kB** | 5.79 kB |
| `dist/assets/PosPage-*.js` | **56.99 kB** | 13.80 kB |
| `dist/assets/TablesPage-*.js` | **25.63 kB** | 6.29 kB |
| `dist/assets/SettingsPage-*.js` | **25.94 kB** | 5.82 kB |

*(Các trang còn lại đều được lazy-load riêng: `AuditLogsPage` 8.45 kB, `OverviewPage` 16.24 kB, `KdsPage` 16.80 kB, `OrdersPage` 22.28 kB, `HrPage` 24.52 kB, `MenuPage` 24.98 kB, `SuppliersPage` 26.06 kB, `CustomersPage` 38.76 kB, `ShiftsPage` 44.17 kB, `FinancePage` 51.32 kB, `InventoryPage` 58.47 kB).*

---

## 4. Kết quả Kiểm tra Đã Chạy Thực Tế

1. **`cd backend && cargo build && cargo test`:**
   - Biên dịch: **0 warnings**, 0 errors.
   - Kết quả: **24 passed; 0 failed** (45.86s — gồm 21 test Phase 0–5 + 3 test Phase 6 mới: `phase6_qr_order_public_menu_submit_approve_reject_and_token_rotate_work`, `phase6_sqlite_backup_vacuum_into_verify_download_and_delete_work`, `phase6_rate_limit_and_security_headers_work`).
2. **Hồi quy toàn bộ 6 bộ black-box Phase 0–5 (`479/479 PASS`):**
   - `phase0`: **`TOTAL=92 | PASS=92 | FAIL=0 | SKIP=0`** (`EXIT_phase0=0`)
   - `phase1`: **`TOTAL=95 | PASS=95 | FAIL=0 | SKIP=0`** (`EXIT_phase1=0`)
   - `phase2`: **`TOTAL=80 | PASS=80 | FAIL=0 | SKIP=0`** (`EXIT_phase2=0`)
   - `phase3`: **`TOTAL=76 | PASS=76 | FAIL=0 | SKIP=0`** (`EXIT_phase3=0`)
   - `phase4`: **`TOTAL=68 | PASS=68 | FAIL=0 | SKIP=0`** (`EXIT_phase4=0`)
   - `phase5`: **`TOTAL=68 | PASS=68 | FAIL=0 | SKIP=0`** (`EXIT_phase5=0`)
3. **`cd frontend && npm run build`:**
   - `tsc -b`: **0 errors**.
   - `vite build`: **4.11s**, **0 chunk size warnings (> 500 kB)** (entry `62.29 kB`, `react-vendor` `306.19 kB`, `recharts` `497.64 kB`, `lucide` `39.74 kB`, `qrcode` `25.40 kB`, `QrOrderPage` `21.15 kB`).
4. **Kiểm tra an toàn:** Toàn bộ 7 migration cũ (SQLite & PostgreSQL) giữ nguyên không sửa; chưa commit và chưa push lên Git.

---

## 5. Checklist Kiểm tra & QA Độc lập Phase 6
- [ ] Parity static & runtime PostgreSQL cho `20261227000007_phase6_qr_order_and_production.sql` và thứ tự lock `71001 < 71007 < row locks`.
- [ ] Public QR menu ẩn món `out_of_stock`, không lộ giá vốn/tồn kho/bank/user; token sai hoặc bàn inactive trả `404`.
- [ ] Chống giả mạo giá (`unit_price: 1` bị bỏ qua) & chống IDOR (`qr_token` bàn khác không xem được request bàn này → `404`).
- [ ] Duyệt QR trên bàn trống mở đơn mới `HD-...`; duyệt QR trên bàn đang có đơn `open` gộp thêm món & tính lại tổng; duyệt/từ chối lại trả `409`; từ chối trống lý do trả `400`; xoay token vô hiệu hóa mã cũ ngay lập tức.
- [ ] Backup/Verify/Download/Delete khóa chặt `admin` only (`403` với `manager`/`cashier`/`barista`); SQLite `VACUUM INTO` mở read-only `PRAGMA integrity_check = ok`; chống path traversal `../`.
- [ ] `AUTH_RATE_LIMIT_PER_MIN=0` tắt ở dev/test (không ảnh hưởng hồi quy 479/479); khi `> 0` trả `429` + `Retry-After` + JSON tiếng Việt; đủ 3 security headers trên mọi response.
- [ ] Kiểm tra giao diện `/order/:qrToken`, modal QR SVG offline & in thẻ QR trên `/tables`, drawer duyệt QR trên `/pos`, và bảng sao lưu DB trên `/settings`.
- [ ] `docker-compose.yml`, `docker-compose.sqlite.yml`, `frontend/nginx.conf` (SSE `proxy_buffering off`, gzip, security headers, healthcheck).
