# Kế hoạch Kiểm thử & Danh sách Test Cases — Phase 2
# Quầy Pha chế Realtime (Barista KDS via SSE) & Quản lý Ca / Kiểm đếm Mệnh giá VNĐ / Bàn giao Ca 2 bên bằng PIN

> **Mã tài liệu:** `QA-PLAN-P2-v1.0`  
> **Phạm vi:** Phase 2 — Barista KDS Realtime (SSE), Vòng đời Ca làm việc, Thu/Chi lẻ & Nộp giữa ca, Kiểm đếm Mệnh giá VNĐ (`500k → 1k`), Bàn giao Ca 2 bên bằng PIN & Biên bản Z-Report  
> **Commit nền tảng:** `88324af` (`main`)  
> **Tài liệu tham chiếu:** [PHASE_2_SUMMARY.md](../PHASE_2_SUMMARY.md) · [PHASE_1_TEST_PLAN.md](PHASE_1_TEST_PLAN.md) · [CAFE_MANAGEMENT_PLAN.md](../CAFE_MANAGEMENT_PLAN.md)  
> **Bộ test tự động đi kèm:** [tests/phase2/README.md](../../tests/phase2/README.md)  
> **Trạng thái thực thi:** Thiết kế hoàn tất (chưa chạy nghiệm thu final; đã qua `py_compile`, AST check `assert_true` và `--static-only`)

---

## 1. Thông tin Chung, Mục tiêu & Phạm vi

### 1.1. Mục tiêu Kiểm thử
1. Xác minh độc lập (black-box qua HTTP API, SSE streaming thật bằng `http.client`, kiểm tra bản sao SQLite cô lập và kiểm tra tĩnh migration) toàn bộ hợp đồng nghiệp vụ, RBAC và bảo mật của **Phase 2**.
2. Đảm bảo tính **nguyên tử, chống race condition** (`BEGIN IMMEDIATE` trên SQLite, `pg_advisory_xact_lock` thứ tự `71001 < 71002 < 71003` trên PostgreSQL và partial unique index `idx_shifts_single_open`) khi mở ca đồng thời hoặc ghi nhận giao dịch tiền mặt trong ca.
3. Đảm bảo **Realtime SSE** (`GET /api/kds/stream`) xác thực chặt chẽ qua cả header `Authorization: Bearer <token>` và query `?token=<jwt>`, từ chối token sai/hết hạn/user bị khóa (`401`) và phát sự kiện `< 2s`.
4. Đảm bảo **tính toán tiền mặt VNĐ số nguyên chính xác từng đồng** cho công thức `expected_cash`, kiểm đếm đủ **9 mệnh giá VNĐ (`500.000₫ → 1.000₫`)**, phân bổ `cash_dropped_to_safe + next_shift_float == actual_cash` và xác nhận bàn giao 2 bên bằng PIN **không** rò rỉ plaintext PIN vào API hay DB/`audit_logs`.
5. Đảm bảo **tương thích ngược 100%** với Phase 0 & Phase 1 (thanh toán POS khi chưa có ca mở vẫn chạy với `shift_id = NULL`, `/api/cash-ledger`, `/api/dashboard/overview`, `/api/dashboard/sales-summary`).

### 1.2. Trong Phạm vi (Phase 2)
- **Database Migration:** `20261227000003_phase2_kds_shifts.sql` (2 bảng mới `shifts`, `cash_movements`, cột `order_items.kitchen_updated_at`, 10 index thường + partial unique index `idx_shifts_single_open`, giữ nguyên 3 file migration cũ).
- **Barista KDS APIs:** `GET /api/kds/queue?status=active|completed`, `PATCH /api/kds/items/{item_id}/status`, `PATCH /api/kds/orders/{order_id}/status`.
- **Realtime SSE Stream:** `GET /api/kds/stream` (`connected`, `order.created`, `kds.item_status_changed`, `kds.order_status_changed`, `product.status_changed`, `shift.opened`, `shift.movement_created`, `shift.closed`).
- **Shifts & Handover APIs:** `GET /api/shifts/current`, `POST /api/shifts/open`, `POST /api/shifts/current/movements`, `POST /api/shifts/current/close`, `GET /api/shifts`, `GET /api/shifts/{id}`.
- **Auto-linking `shift_id`:** `payments.shift_id` và `cash_ledger.shift_id` trên `create_order`, `pay_order`, `refund_order`.
- **Frontend (React 19 + TypeScript + Vite 6 + Tailwind CSS v4):** `/kds` (`KdsPage.tsx`), `/shifts` (`ShiftsPage.tsx`), `ShiftZReportReceipt.tsx` (`80mm`/`58mm`), `useRealtimeEvents.ts`, nâng cấp `/pos` (`PosPage.tsx`).

### 1.3. Ngoài Phạm vi (Ranh giới Phase 3–5)
- Kho nguyên liệu, công thức BOM, giá vốn WAC thực tế, nhà cung cấp & công nợ → **Phase 3**.
- CRM, tích điểm, voucher / Happy Hour → **Phase 4**.
- Sổ quỹ đa tài khoản, chi phí vận hành, báo cáo P&L, nhân sự / chấm công → **Phase 5**.

---

## 2. Chiến lược Kiểm thử & Cô lập Dữ liệu

| Lớp kiểm thử | Phương pháp & Công cụ | Mục tiêu chính |
| --- | --- | --- |
| **1. Static Migration Parity** | Python 3 stdlib phân tích DDL `backend/migrations/{sqlite,postgres}/` | Đồng bộ 4 file migration, giữ nguyên 3 file cũ, 2 bảng mới, tiền tệ `INTEGER`↔`BIGINT`, `TIMESTAMPTZ`, `CHECK`, `FK`, `ALTER TABLE`, 10 index + partial unique `idx_shifts_single_open` |
| **2. Black-Box HTTP API & RBAC** | `urllib.request` zero-dependency kiểm thử cả 4 vai trò + unauth | Hợp đồng HTTP status, KDS FIFO & transitions, Shifts CRUD/validation, bảng kê HĐ tiền mặt, `cash_movements`, đóng ca & bàn giao PIN |
| **3. Live Realtime SSE Streaming** | `SseStreamClient` (`http.client` + background reader thread + `queue.Queue`) | Auth `Bearer` & `?token=`, từ chối `401` (rác/hết hạn/user khóa), headers `text/event-stream`, nhận `connected` & 7 event domain `< 2s`, multi-client fan-out |
| **4. Concurrency & Financial Math** | `ThreadPoolExecutor(4)` mở ca song song + kịch bản số nguyên VNĐ | Chặn 1×`201` / 3×`409` khi mở ca đồng thời, công thức `expected_cash`, 9 mệnh giá `500k→1k`, `dropped + next_float == actual_cash` |
| **5. Raw SQLite Integrity & PIN Leak Scan** | Bản sao SQLite tạm `/tmp/cafe_p2_qa_*` + quét toàn bộ API/`audit_logs` | Test thực thi `idx_shifts_single_open` & `PRAGMA foreign_keys = ON`, quét plaintext PIN bằng user QA có PIN 6 số riêng biệt, kiểm tra persistence sau `backend.restart()` |
| **6. Frontend Build & Manual UI / Docker PG** | `npm run build` + kiểm thử trực quan trình duyệt & PostgreSQL thật | `/kds` beep/đồng hồ/86 item, `/shifts` kiểm đếm/PIN/Z-Report `80mm`/`58mm`, `/pos` banner ca & SSE đồng bộ món hết |

### Nguyên tắc Cô lập Dữ liệu
- **TUYỆT ĐỐI KHÔNG** chạm `backend/data/dashboard.db`. Runner `tests/phase2/run_all.py` tạo thư mục tạm `/tmp/cafe_p2_qa_<random>/`, chạy backend cổng mặc định **`18084`**, gọi `guard_not_dev_db()` trên mọi đường dẫn DB và đối chiếu `(size, mtime_ns)` của `backend/data/dashboard.db` trước/sau khi chạy.
- Các test kiểm tra rò rỉ plaintext PIN dùng user QA riêng với PIN 6 số đặc trưng (`739184`, `846295`, `618304`, `592741`, `930417`) để loại bỏ false-positive với UUID/timestamp trong raw SQLite.
- Mọi thao tác kiểm tra constraint (`idx_shifts_single_open`, `FK RESTRICT`) ở `TC-P2-075`/`076` đều thực hiện trên **bản sao tạm** rồi xóa ngay.

### Tài khoản Demo mặc định (`SEED_DEMO_DATA=true`)

| Vai trò | `username` | Mật khẩu | Mã PIN |
| --- | --- | --- | --- |
| Chủ quán (`admin`) | `admin` | `admin123` | `1111` |
| Quản lý ca (`manager`) | `manager` | `manager123` | `2222` |
| Thu ngân (`cashier`) | `cashier` | `cashier123` | `3333` |
| Pha chế (`barista`) | `barista` | `barista123` | `4444` |

---

## 3. Ma trận Phân quyền RBAC & Xử lý PIN Phase 2

| Method | Endpoint | Unauth | `barista` | `cashier` | `manager` | `admin` |
| --- | --- | :---: | :---: | :---: | :---: | :---: |
| `GET` | `/api/kds/stream` (`Bearer` hoặc `?token=`) | `401` | `200` | `200` | `200` | `200` |
| `GET` | `/api/kds/queue?status=active\|completed` | `401` | `200` | `200` | `200` | `200` |
| `PATCH` | `/api/kds/items/{id}/status` (`pending`/`preparing`/`ready`) | `401` | `200` | **`403`** | `200` | `200` |
| `PATCH` | `/api/kds/items/{id}/status` (`served`) | `401` | `200` | `200` *(khi `ready`)* / `400` | `200` | `200` |
| `PATCH` | `/api/kds/orders/{id}/status` (`pending`/`preparing`/`ready`) | `401` | `200` | **`403`** | `200` | `200` |
| `PATCH` | `/api/kds/orders/{id}/status` (`served`) | `401` | `200` | `200` *(100% `ready`/`served`)* / `400` | `200` | `200` |
| `GET` | `/api/shifts/current`, `/api/shifts`, `/api/shifts/{id}` | `401` | **`403`** | `200` | `200` | `200` |
| `POST` | `/api/shifts/open`, `/movements`, `/close` | `401` | **`403`** | `201`/`200` | `201`/`200` | `201`/`200` |

**Quy tắc mã lỗi PIN (chống tự logout phiên thu ngân ở Frontend interceptor):**
- `approved_by_pin` (`POST /api/shifts/current/movements`): hợp lệ với `admin`/`manager` active; sai/format lỗi/user khóa → **`400`**; `cashier`/`barista` → **`403`** *(KHÔNG trả `401`)*.
- `handover_to_pin` (`POST /api/shifts/current/close`): hợp lệ với `admin`/`manager`/`cashier` active; sai/format lỗi/user khóa → **`400`**; `barista` → **`403`** *(KHÔNG trả `401`)*.

---

## 4. Danh sách Test Cases Chi tiết (`TC-P2-001` → `TC-P2-102`)

> **Thống kê:** Tổng **102 test cases** — **80 Tự động** (`8 Auto (Static)` + `4 Auto (Spawned)` + `68 Auto` HTTP/SSE) và **22 Thủ công / Build / Docker PG** (`Manual UI`).

### Nhóm 1: Migration Parity SQLite ↔ PostgreSQL (`TC-P2-001` – `TC-P2-008`)

| ID | Nhóm | Tiêu đề | Điều kiện / Bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P2-001` | Migration | Đồng bộ 4 file migration & giữ nguyên 3 file cũ | So sánh `backend/migrations/{sqlite,postgres}/` | Cùng đúng 4 file `.sql`; `init` (`items`), `phase0` (`users`, `store_settings`, `audit_logs`), `phase1` (13 bảng) giữ nguyên cấu trúc | P0 | Auto (Static) |
| `TC-P2-002` | Migration | Đủ 2 bảng mới Phase 2 theo đúng thứ tự | Parse `20261227000003_phase2_kds_shifts.sql` | Đúng 2 bảng: `shifts`, `cash_movements` trên cả SQLite và PostgreSQL | P0 | Auto (Static) |
| `TC-P2-003` | Migration | Parity tên/thứ tự cột & kiểu dữ liệu | Đối chiếu từng cột giữa 2 driver | Toàn bộ 15 cột tiền tệ (`shifts` 14 + `cash_movements.amount`) là `INTEGER` ↔ `BIGINT`; 4 cột timestamp là `TEXT` ↔ `TIMESTAMPTZ`; `total_orders_count` là `INTEGER` | P0 | Auto (Static) |
| `TC-P2-004` | Migration | Parity `PRIMARY KEY` & `UNIQUE` | Parse ràng buộc từng bảng | Cả 2 bảng có `id PRIMARY KEY`; `shifts.shift_code` có `UNIQUE` | P0 | Auto (Static) |
| `TC-P2-005` | Migration | Parity ràng buộc `CHECK` | Đối chiếu từng mệnh đề `CHECK` | Đủ CHECK cho `shifts.status`, `opening_float >= 0`, `cash_dropped_to_safe >= 0`, `next_shift_float >= 0`, `cash_movements.movement_type`, `amount > 0` | P0 | Auto (Static) |
| `TC-P2-006` | Migration | Parity ràng buộc `FOREIGN KEY` | Đối chiếu `REFERENCES ... ON DELETE ...` | Đủ 7 FK: `opened_by`/`shift_id`/`created_by` (`RESTRICT`), `previous_shift_id`/`closed_by`/`handover_to_user_id`/`approved_by` (`SET NULL`) | P0 | Auto (Static) |
| `TC-P2-007` | Migration | Parity `ALTER TABLE order_items.kitchen_updated_at` | Parse lệnh `ALTER TABLE` | SQLite: `ADD COLUMN kitchen_updated_at TEXT`; PG: `ADD COLUMN IF NOT EXISTS kitchen_updated_at TIMESTAMPTZ` | P0 | Auto (Static) |
| `TC-P2-008` | Migration | Parity 10 index thường & partial unique `idx_shifts_single_open` | Parse toàn bộ `CREATE [UNIQUE] INDEX` | Giống hệt 10 index thường + `CREATE UNIQUE INDEX IF NOT EXISTS idx_shifts_single_open ON shifts (status) WHERE status = 'open'` | P0 | Auto (Static) |

### Nhóm 2: KDS Queue & Status Transitions + RBAC (`TC-P2-009` – `TC-P2-022`)

| ID | Nhóm | Tiêu đề | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P2-009` | KDS RBAC | Chặn unauthenticated (`401`) | Gọi không token vào `/queue`, `/items/{id}/status`, `/orders/{id}/status` | 100% trả `401 Unauthorized` | P0 | Auto |
| `TC-P2-010` | KDS | `GET /api/kds/queue?status=active` FIFO | Tạo 2 đơn liên tiếp (có modifiers) rồi đọc queue | Sắp xếp `created_at ASC` (FIFO), đủ `modifiers`, `overall_status='pending'`, `elapsed_seconds >= 0`, `kitchen_updated_at=null` | P0 | Auto |
| `TC-P2-011` | KDS | Status mặc định `active` & từ chối status sai | Gọi không query & `?status=cooking` | Mặc định `200` list; status sai → `400` kèm lỗi tiếng Việt | P1 | Auto |
| `TC-P2-012` | KDS | Barista chuyển món `pending → preparing → ready → served` | Gọi lần lượt trên đơn 2 món | `kitchen_updated_at` được gán; `overall_status` cập nhật chính xác từng bước (`preparing` → `ready` → `served`) | P0 | Auto |
| `TC-P2-013` | KDS RBAC | `manager` & `admin` thao tác đủ 4 trạng thái | Chuyển qua lại `preparing`/`ready`/`served`/`pending` | 100% trả `200 OK` | P0 | Auto |
| `TC-P2-014` | KDS RBAC | `cashier` bị `403` khi đổi sang `pending`/`preparing`/`ready` | `PATCH /api/kds/items/{id}/status` bởi `cashier` | 100% trả `403 Forbidden` | P0 | Auto |
| `TC-P2-015` | KDS RBAC | `cashier` đánh dấu `served` đúng điều kiện | Thử khi món `pending`/`preparing` rồi khi `ready` | `pending`/`preparing` → `400`; `ready` → `200 OK` (`overall_status='served'`) | P0 | Auto |
| `TC-P2-016` | KDS | Trạng thái sai (`400`) & item không tồn tại (`404`) | Gửi `kitchen_status='burned'` & UUID lạ | Lần lượt trả `400` và `404` | P1 | Auto |
| `TC-P2-017` | KDS | Chặn cập nhật đơn `cancelled` / `refunded` | Hủy/hoàn 2 đơn rồi gọi PATCH KDS item & order | 100% trả `400 Bad Request` | P0 | Auto |
| `TC-P2-018` | KDS | Đổi hàng loạt `PATCH /api/kds/orders/{id}/status` | Chuyển cả đơn `pending → preparing → ready` | Mọi món cập nhật đồng loạt & có `kitchen_updated_at`; đơn `ready` vẫn nằm ở tab `active` | P0 | Auto |
| `TC-P2-019` | KDS RBAC | RBAC `cashier` trên cả đơn | Thử `pending`/`preparing`/`ready`, `served` sớm, và `served` khi 100% `ready` | `403` / `400` / `200 OK` | P0 | Auto |
| `TC-P2-020` | KDS | Cả đơn: trạng thái sai (`400`) & order lạ (`404`) | Gửi `kitchen_status='done'` & UUID lạ | Lần lượt trả `400` và `404` | P1 | Auto |
| `TC-P2-021` | KDS | `GET /api/kds/queue?status=completed` | So sánh đơn `served` & đơn `active` | Chỉ chứa đơn 100% `served`, sắp xếp `updated_at DESC` (mới nhất trước) | P0 | Auto |
| `TC-P2-022` | KDS | Hỗ trợ alias JSON field `status` | Gửi `{"status": "preparing"}` | `200 OK`, cập nhật đúng như `kitchen_status` | P2 | Auto |

### Nhóm 3: Realtime SSE (`TC-P2-023` – `TC-P2-034`)

| ID | Nhóm | Tiêu đề | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P2-023` | SSE Auth | Từ chối `401` khi thiếu/rỗng/rác/tamper token | Kết nối `/api/kds/stream` không token, `?token=   `, token rác, JWT sửa payload | 100% trả `401 Unauthorized` | P0 | Auto |
| `TC-P2-024` | SSE Auth | Từ chối `401` với JWT đã hết hạn | Ký HS256 JWT `exp` quá khứ, thử cả `Bearer` & `?token=` | Cả hai trả `401 Unauthorized` | P0 | Auto (Spawned) |
| `TC-P2-025` | SSE Auth | Từ chối `401` khi tài khoản user đã bị khóa | Tạo user QA → lấy token → khóa `is_active=false` → mở SSE | Cả `Bearer` & `?token=` trả `401 Unauthorized` | P0 | Auto |
| `TC-P2-026` | SSE | Xác thực qua `Authorization: Bearer` & headers | Mở stream bằng `barista` token | `200 OK`, `Content-Type: text/event-stream`, `Cache-Control: no-cache`, `x-accel-buffering: no`, nhận ngay `event: connected` (`role='barista'`) | P0 | Auto |
| `TC-P2-027` | SSE | Xác thực qua query `?token=<jwt>` | Mở stream `?token=<cashier_jwt>` | `200 OK`, nhận ngay `event: connected` (`role='cashier'`) | P0 | Auto |
| `TC-P2-028` | SSE | Nhận realtime `< 2s` `order.created` | Mở SSE rồi tạo đơn trên POS | Nhận `order.created` trong `< 2s`, khớp `order_id` & `invoice_number` | P0 | Auto |
| `TC-P2-029` | SSE | Nhận realtime `< 2s` `kds.item_status_changed` & `order_status_changed` | Mở SSE rồi đổi trạng thái món & cả đơn | Nhận cả 2 sự kiện `< 2s` đúng `previous_status`/`kitchen_status` | P0 | Auto |
| `TC-P2-030` | SSE | Nhận realtime `< 2s` `product.status_changed` (86 item) | Mở SSE bằng `cashier`, `barista` gạt `out_of_stock` rồi `available` | Nhận đủ 2 sự kiện `< 2s` khớp `product_id` & `status` | P0 | Auto |
| `TC-P2-031` | SSE | Nhận realtime `< 2s` `shift.opened` | Mở SSE rồi gọi `POST /api/shifts/open` | Nhận `shift.opened` `< 2s`, khớp `shift_id` & `opening_float` | P0 | Auto |
| `TC-P2-032` | SSE | Nhận realtime `< 2s` `shift.movement_created` | Mở SSE rồi tạo `cash_in` `50.000₫` | Nhận `shift.movement_created` `< 2s`, `expected_cash=550000` | P0 | Auto |
| `TC-P2-033` | SSE | Nhận realtime `< 2s` `shift.closed` | Mở SSE rồi gọi `POST /api/shifts/current/close` | Nhận `shift.closed` `< 2s`, khớp `shift_id` & `cash_variance` | P0 | Auto |
| `TC-P2-034` | SSE | Fan-out đa kết nối SSE đồng thời | Mở đồng thời 2 stream (`barista` Bearer + `cashier` `?token=`) | Cả 2 cùng nhận `order.created` trong `< 2s` | P1 | Auto |

### Nhóm 4: Shifts Lifecycle, Auto-linking `shift_id` & Bảng kê Tiền mặt (`TC-P2-035` – `TC-P2-046`)

| ID | Nhóm | Tiêu đề | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P2-035` | Shifts RBAC | Chặn `401` unauth & `403` `barista` | Gọi cả 6 endpoint `/api/shifts*` | Unauth → `401`; `barista` → `403 Forbidden` | P0 | Auto |
| `TC-P2-036` | Shifts | `GET /api/shifts/current` khi chưa mở ca | Đọc khi chưa có ca mở | `active_shift: null`; trên DB mới `last_closed_shift: null`, `suggested_opening_float: 0` | P0 | Auto |
| `TC-P2-037` | Regression | Tương thích ngược POS khi chưa có ca mở | Tạo & thanh toán tiền mặt trước khi mở ca | `201 Created`; `payments[0].shift_id == null` & `cash_ledger_entries[0].shift_id == null` | P0 | Auto |
| `TC-P2-038` | Shifts | Từ chối `opening_float < 0` | `POST /api/shifts/open` với `-10,000` | `400 Bad Request` | P0 | Auto |
| `TC-P2-039` | Shifts | Mở ca sinh mã tuần tự `CA-YYYYMMDD-01` | `POST /api/shifts/open` (`opening_float=1,000,000`) | `201 Created`; đúng prefix `CA-YYYYMMDD-` (UTC+7), ca đầu tiên `-01` | P0 | Auto |
| `TC-P2-040` | Shifts | Chặn mở ca thứ 2 khi đang có ca mở | Gọi `POST /api/shifts/open` lần nữa | `409 Conflict` | P0 | Auto |
| `TC-P2-041` | Concurrency | **Mở 4 ca đồng thời (`ThreadPoolExecutor`)** | Chốt ca cũ, bắn 4 request `/open` song song | Đúng `1×201 Created` & `3×409 Conflict`, 0 lỗi `500` | P0 | Auto |
| `TC-P2-042` | Auto-link | Thanh toán tiền mặt (`create` & `/pay`) gắn `shift_id` | Tạo đơn tiền mặt trực tiếp + đơn nháp rồi `/pay` | Cả `payments.shift_id` lẫn `cash_ledger.shift_id` bằng ca đang mở | P0 | Auto |
| `TC-P2-043` | Auto-link | Split Payment gắn `shift_id` | Chia `cash` + `bank_transfer` + `card` | Mọi dòng `payments` đều gắn `shift_id`; chỉ duy nhất dòng `cash` ghi `cash_ledger` kèm `shift_id` | P0 | Auto |
| `TC-P2-044` | Auto-link | Thanh toán thuần `bank_transfer`/`ewallet` | Trả chuyển khoản & ví điện tử | `payments.shift_id` được gắn; không sinh `cash_ledger` | P1 | Auto |
| `TC-P2-045` | Auto-link | Hoàn tiền mặt gắn `shift_id` ca hiện tại | `manager` hoàn hóa đơn pre-shift trong ca đang mở | Bút toán `refund_cash` gắn `shift_id` ca hiện tại và trừ vào `expected_cash` | P0 | Auto |
| `TC-P2-046` | Shifts | Bảng kê 100% hóa đơn tiền mặt trong `GET /api/shifts/current` | Đối soát sau chuỗi A/B/Split/Bank/Ewallet/Refund | Khớp `total_orders_count=5`, tổng từng kênh, `expected_cash`, đủ 4 dòng `cash_ledger_entries` thuộc ca | P0 | Auto |

### Nhóm 5: Cash Movements (`TC-P2-047` – `TC-P2-056`)

| ID | Nhóm | Tiêu đề | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P2-047` | Movements | Lỗi khi chưa có ca mở | `POST /api/shifts/current/movements` khi không có ca | `400` / `404` kèm lỗi tiếng Việt | P0 | Auto |
| `TC-P2-048` | Movements | Validation `amount <= 0` | Gửi `0` và `-50,000` | Cả hai trả `400 Bad Request` | P0 | Auto |
| `TC-P2-049` | Movements | Validation `reason` rỗng | Gửi `""` và `"    "` | Cả hai trả `400 Bad Request` | P0 | Auto |
| `TC-P2-050` | Movements | Validation `movement_type` sai | Gửi `"steal_cash"` | `400 Bad Request` | P0 | Auto |
| `TC-P2-051` | Movements | Tạo phiếu `cash_in` (thu lẻ) | Thu thêm `120,000₫` | `201 Created`; `total_cash_in=120000`, `expected_cash` tăng đúng `+120,000` | P0 | Auto |
| `TC-P2-052` | Movements | Tạo phiếu `cash_out` (không PIN & có PIN `manager`/`admin`) | Chi `35k` (không PIN), `45k` (PIN QA manager), `10k` (PIN admin) | `201 Created`; lưu đúng `approved_by`; `total_cash_out=90000` | P0 | Auto |
| `TC-P2-053` | Movements | Tạo phiếu `cash_drop` (nộp giữa ca) | Nộp `300,000₫` giữa ca | `201 Created`; `total_cash_drop=300000`, `expected_cash` giảm đúng `−300,000` | P0 | Auto |
| `TC-P2-054` | Movements | `approved_by_pin` của `cashier`/`barista` | Gửi PIN `3333` & `4444` | Cả hai trả **`403 Forbidden`** (KHÔNG trả `401`) | P0 | Auto |
| `TC-P2-055` | Movements | `approved_by_pin` sai/format lỗi/user khóa | Gửi `"999999"`, `"12ab"`, PIN manager QA đã khóa | Tất cả trả **`400 Bad Request`** (KHÔNG trả `401`) | P0 | Auto |
| `TC-P2-056` | Movements | Công thức `expected_cash` tổng hợp & bảo mật PIN | Cộng đơn cash + hoàn cash + 5 phiếu, quét `audit_logs` | `expected_cash = opening + sale_cash − refund_cash + in − out − drop` khớp từng đồng; không rò rỉ PIN QA hay key `approved_by_pin` | P0 | Auto |

### Nhóm 6: Close Shift, Kiểm đếm Mệnh giá VNĐ, Bàn giao PIN 2 bên & Lịch sử (`TC-P2-057` – `TC-P2-074`)

| ID | Nhóm | Tiêu đề | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P2-057` | Close | Chặn chốt ca khi chưa có ca mở | `POST /api/shifts/current/close` | `400 Bad Request` | P0 | Auto |
| `TC-P2-058` | Close | Kiểm đếm đủ 9 mệnh giá VNĐ (`500k → 1k`) | Tổng hợp mỗi mệnh giá 1 tờ | `500k+200k+100k+50k+20k+10k+5k+2k+1k = 888,000₫` | P0 | Auto |
| `TC-P2-059` | Close | Từ chối mệnh giá không hợp lệ | Gửi `"30000"`, `"abc"`, `"0"` | Tất cả trả `400 Bad Request` | P0 | Auto |
| `TC-P2-060` | Close | Từ chối số lượng tờ tiền âm | Gửi `{"500000": -1, "100000": 1}` | `400 Bad Request` | P0 | Auto |
| `TC-P2-061` | Close | Từ chối `actual_cash` lệch tổng `denominations` | Gửi tổng mệnh giá `888k` kèm `actual_cash=880k` | `400 Bad Request` | P0 | Auto |
| `TC-P2-062` | Close | Thiếu cả 2 trường hoặc `actual_cash < 0` | Omit cả 2; gửi `actual_cash=-1000` | Cả hai trả `400 Bad Request` | P1 | Auto |
| `TC-P2-063` | Close | Chênh lệch `cash_variance != 0` thiếu `variance_reason` | Thực đếm `890k` so với lý thuyết `888k`, `variance_reason="   "` | `400 Bad Request` | P0 | Auto |
| `TC-P2-064` | Close | Phân bổ âm (`dropped < 0` / `next_float < 0`) | Gửi `-10,000` cho từng trường | Cả hai trả `400 Bad Request` | P0 | Auto |
| `TC-P2-065` | Close | Phân bổ lệch tổng `actual_cash` | `100k + 700k = 800k != 888k` | `400 Bad Request` | P0 | Auto |
| `TC-P2-066` | Handover | `handover_to_pin` sai hoặc sai định dạng | Gửi `"987654"` và `"12xy"` | Cả hai trả **`400 Bad Request`** (KHÔNG `401`) | P0 | Auto |
| `TC-P2-067` | Handover | `handover_to_pin` của `barista` / user bị khóa | Gửi `"4444"` và PIN thu ngân QA đã khóa | `barista` → **`403`**; user khóa → **`400`** (KHÔNG `401`) | P0 | Auto |
| `TC-P2-068` | Close | Chốt ca khớp đủ 9 mệnh giá + PIN `cashier` active | Chốt `888k` (`288k` nộp két + `600k` giữ két sau) | `200 OK`; `status='closed'`, `cash_variance=0`, lưu `handover_to_user_id`, `handover_verified_at` & đủ 9 mệnh giá | P0 | Auto |
| `TC-P2-069` | Close | Chốt ca lệch `+20k` + `variance_reason` + PIN `manager` | Mở ca B `600k`, chốt `620k` (`120k` nộp + `500k` giữ) | `200 OK`; `cash_variance=20000`, lưu đúng `handover_to_user_id` & `handover_verified_at` | P0 | Auto |
| `TC-P2-070` | Security | Không lưu plaintext PIN trong API, `audit_logs` & raw SQLite | Quét API `audit_logs`, `/api/shifts/{id}`, và 4 bảng SQLite (`shifts`, `cash_movements`, `audit_logs`, `users`) | Tuyệt đối không chứa PIN bàn giao QA hoặc key `handover_to_pin` | P0 | Auto *(raw SQLite khi Spawned)* |
| `TC-P2-071` | Handover | Ca sau kế thừa `previous_shift_id`, gợi ý float & mã ca kế tiếp | Đối chiếu cặp ca A → B và `suggested_opening_float` | `B.previous_shift_id == A.id`, mã ca tăng `+1` (`CA-YYYYMMDD-xx`), `suggested_opening_float == next_shift_float` | P0 | Auto |
| `TC-P2-072` | History | `GET /api/shifts` phân trang, clamp, lọc & validation | `?page=0&page_size=500`, lọc `status`/`date`/`from_date`/`to_date`/`opened_by`, thử `status`/`date` sai | Clamp `page=1`, `page_size=100`; lọc chuẩn; sai → `400` | P1 | Auto |
| `TC-P2-073` | History | `GET /api/shifts/{id}` Z-Report & `404` | Đọc biên bản ca A và UUID lạ | Đủ bảng kê HĐ tiền mặt, `cash_movements`, `denominations`; ID lạ → `404` | P0 | Auto |
| `TC-P2-074` | Audit | Audit logs đầy đủ Phase 2 | Quét `/api/audit-logs` | Đủ `shift.open`, `shift.cash_movement`, `shift.close` với metadata chuẩn | P1 | Auto |

### Nhóm 7: DB Integrity, Security & Regression (`TC-P2-075` – `TC-P2-080`)

| ID | Nhóm | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P2-075` | DB Integrity | Raw SQLite schema & `idx_shifts_single_open` | Trên bản sao SQLite tạm, chèn 2 dòng `status='open'` | Có bảng `shifts`, `cash_movements`, cột `kitchen_updated_at`; index UNIQUE chặn insert `open` thứ 2 (`IntegrityError`) | P0 | Auto (Spawned) |
| `TC-P2-076` | DB Integrity | `PRAGMA foreign_keys = ON` trên Phase 2 | Thử chèn `cash_movements` sai `shift_id` & `shifts` sai `opened_by` | Cả hai bị `IntegrityError` | P0 | Auto (Spawned) |
| `TC-P2-077` | Security | Quét rò rỉ bí mật trên API KDS/Shifts/Audit | Quét `/kds/queue`, `/shifts/current`, `/shifts`, `/audit-logs` | Không chứa `password_hash`, `pin_hash`, `$argon2` | P0 | Auto |
| `TC-P2-078` | Regression | Hồi quy `GET /api/cash-ledger` | Đối soát số dư và cột `shift_id` | Có các dòng gắn `shift_id`; `SUM(net_cash_delta) == current_balance` | P0 | Auto |
| `TC-P2-079` | Regression | Hồi quy `overview` & `sales-summary` | So sánh KPI `admin` vs `cashier` | `overview.current_cash_balance == sales-summary.current_cash_balance`; `cashier` vẫn trả `null` | P0 | Auto |
| `TC-P2-080` | Persistence | Bền vững dữ liệu sau `backend.restart()` | So sánh tổng ca, `denominations`, `cash_movements`, KDS `completed` trước/sau restart | Không mất/đổi bất kỳ dữ liệu nào | P0 | Auto (Spawned) |

### Nhóm 8: Frontend Build, Manual UI & PostgreSQL Runtime Checklist (`TC-P2-081` – `TC-P2-102`)

| ID | Nhóm | Tiêu đề | Các bước thực hiện | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P2-081` | FE Build | Type-check & production build xanh | `cd frontend && npm run build` | `tsc -b` 0 lỗi, `vite build` thành công | P0 | Manual UI |
| `TC-P2-082` | UI Nav | Sidebar mở khóa `/kds` & `/shifts` đúng RBAC | Đăng nhập 4 vai trò | `barista` thấy `/kds`, không truy cập `/shifts`; mục Phase 3–5 vẫn ở `/roadmap/:section` | P0 | Manual UI |
| `TC-P2-083` | UI KDS | `/kds` kết nối SSE realtime nhận đơn tức thì | Mở 2 tab (`/pos` & `/kds`), tạo đơn mới trên `/pos` | Badge kết nối xanh; thẻ đơn mới tự nhảy vào hàng đợi FIFO trên `/kds` không cần F5 | P0 | Manual UI |
| `TC-P2-084` | UI KDS | `/kds` chuông beep Web Audio API | Bật chuông → tạo đơn trên `/pos`; tắt chuông → tạo đơn khác | Có tiếng beep khi bật (sau user gesture), im lặng khi tắt | P1 | Manual UI |
| `TC-P2-085` | UI KDS | `/kds` đồng hồ đếm thời gian chờ đổi màu | Quan sát đơn `<5p`, `5–10p`, `>10p` | Đúng ngưỡng màu xanh (`<300s`) / vàng (`300–600s`) / đỏ (`>600s`) | P0 | Manual UI |
| `TC-P2-086` | UI KDS | `/kds` thao tác từng món & cả đơn theo RBAC | Thử lần lượt với `barista` và `cashier` | `barista` chuyển đủ 4 trạng thái; `cashier` chỉ bấm `Đã giao` khi món/đơn đã `Sẵn sàng` | P0 | Manual UI |
| `TC-P2-087` | UI KDS | `/kds` tab `Đã hoàn thành` | Đánh dấu 100% món của 1 đơn là `Đã giao` | Đơn biến mất khỏi tab đang làm & hiện đầu tiên ở tab `Đã hoàn thành` | P0 | Manual UI |
| `TC-P2-088` | UI KDS | `/kds` ngăn kéo **Báo hết món (86 item)** | Mở drawer 86, tìm tiếng Việt, gạt `Tạm hết` rồi mở lại | Bộ đếm món tạm hết cập nhật ngay, toast rõ ràng | P0 | Manual UI |
| `TC-P2-089` | UI POS | `/pos` đồng bộ tức thì món `86 item` qua SSE | Đứng ở `/pos` khi tab `/kds` gạt `Tạm hết` / `Đang bán` | Thẻ món trên `/pos` tự khóa/mở bán lại tức thì không cần F5 | P0 | Manual UI |
| `TC-P2-090` | UI POS | `/pos` banner nhắc mở ca & đồng bộ SSE `shift.*` | Chưa mở ca → mở ca từ `/shifts` → chốt ca | Banner vàng nhắc mở ca (kèm nút `/shifts`) tự đổi sang thanh xanh khi mở ca và quay về vàng khi chốt ca | P0 | Manual UI |
| `TC-P2-091` | UI KDS | SSE auto-reconnect & polling fallback | Tạm dừng/khởi động lại backend khi đang mở `/kds` | Badge chuyển `reconnecting` → polling fallback giữ dữ liệu → tự `connected` lại sau khi backend sống | P0 | Manual UI |
| `TC-P2-092` | UI Shifts | `/shifts` mở ca mới kế thừa `next_shift_float` | Chốt ca cũ giữ lại `500.000₫` → mở form ca mới | Form tự gợi ý `500.000₫` ở ô tiền đầu két | P0 | Manual UI |
| `TC-P2-093` | UI Shifts | `/shifts` KPI live & công thức két | Bán tiền mặt / hoàn tiền / thu-chi lẻ khi đang mở `/shifts` | KPI & công thức `expected_cash` cập nhật chính xác tức thì | P0 | Manual UI |
| `TC-P2-094` | UI Shifts | `/shifts` bảng kê 100% hóa đơn tiền mặt trong ca | So đối chiếu với `/orders` tab sổ cái | Đủ 100% dòng hóa đơn tiền mặt & hoàn tiền mặt của ca hiện tại | P0 | Manual UI |
| `TC-P2-095` | UI Shifts | `/shifts` lập phiếu `cash_in`/`cash_out`/`cash_drop` | Thử bỏ trống lý do, số tiền 0, PIN duyệt sai/barista/manager | Báo lỗi tiếng Việt rõ; lập thành công hiện người duyệt trên danh sách | P0 | Manual UI |
| `TC-P2-096` | UI Shifts | Modal Chốt ca — bảng mệnh giá VNĐ (`500k → 1k`) | Nhập số lượng tờ cho cả 9 mệnh giá | Tự nhân thành tiền từng dòng & cộng tổng `tabular-nums` chính xác | P0 | Manual UI |
| `TC-P2-097` | UI Shifts | Modal Chốt ca — giải trình lệch & phân bổ két | Nhập lệch không ghi lý do; nhập `dropped + next != actual` | Chặn submit và hiện cảnh báo tiếng Việt dễ hiểu | P0 | Manual UI |
| `TC-P2-098` | UI Shifts | Modal Chốt ca — xác nhận bàn giao 2 bên bằng PIN | Nhập PIN sai (`9999`) và PIN `barista` (`4444`), sau đó PIN `manager` (`2222`) | Báo lỗi rõ khi sai/không đủ quyền, **KHÔNG** đánh văng phiên thu ngân; hợp lệ → chốt ca thành công | P0 | Manual UI |
| `TC-P2-099` | UI Print | In **Z-Report / X-Report khổ `80mm` & `58mm`** | Chuyển khổ `80mm`/`58mm`, nhấn `In Z-Report` (`Cmd+P`) | Ẩn sidebar/modal nền, bill monospace sắc nét, đủ mệnh giá, phân bổ, chữ ký 2 bên | P0 | Manual UI |
| `TC-P2-100` | UI Shifts | Tab Lịch sử Ca & xem lại Z-Report cũ | Lọc theo ngày/trạng thái, nhấn `Z-Report` trên từng ca | Phân trang mượt, mở đúng snapshot bất biến của ca đã chốt | P0 | Manual UI |
| `TC-P2-101` | UI Mobile | Responsive tablet/mobile (`768×1024`, `390×844`) | Mở `/kds` & `/shifts` (cả modal chốt ca) | Không tràn ngang vỡ layout, nút xác nhận luôn cuộn tới được | P1 | Manual UI |
| `TC-P2-102` | Docker PG | **Runtime test trên PostgreSQL thật** | `docker compose up --build` + `python3 tests/phase2/run_all.py --base-url http://127.0.0.1:8080` | Pass toàn bộ HTTP/SSE/Static parity; xác minh `idx_shifts_single_open`, `TIMESTAMPTZ`, `BIGINT` & advisory lock order `71001 < 71002 < 71003` | P1 | Manual UI |

---

## 5. Bảng Ánh xạ Test Case ↔ Bộ Test Tự động (`tests/phase2/`)

| File script | Phạm vi Test Cases | Số TC |
| --- | --- | :---: |
| [test_01_migration_parity.py](../../tests/phase2/test_01_migration_parity.py) | `TC-P2-001` – `TC-P2-008` (Static SQLite ↔ PostgreSQL) | 8 |
| [test_02_kds_queue_and_rbac.py](../../tests/phase2/test_02_kds_queue_and_rbac.py) | `TC-P2-009` – `TC-P2-022` (KDS Queue, status transitions, RBAC) | 14 |
| [test_03_kds_sse_realtime.py](../../tests/phase2/test_03_kds_sse_realtime.py) | `TC-P2-023` – `TC-P2-034` (SSE auth, headers, `<2s` realtime events, fan-out) | 12 |
| [test_04_shifts_lifecycle_and_linking.py](../../tests/phase2/test_04_shifts_lifecycle_and_linking.py) | `TC-P2-035` – `TC-P2-046` (Shift open/409/race, auto-linking `shift_id`, ledger) | 12 |
| [test_05_cash_movements.py](../../tests/phase2/test_05_cash_movements.py) | `TC-P2-047` – `TC-P2-056` (`cash_in`/`cash_out`/`cash_drop`, PIN, formula) | 10 |
| [test_06_close_handover_and_history.py](../../tests/phase2/test_06_close_handover_and_history.py) | `TC-P2-057` – `TC-P2-074` (9 mệnh giá, handover PIN, Z-Report, history, audit) | 18 |
| [test_07_security_and_regression.py](../../tests/phase2/test_07_security_and_regression.py) | `TC-P2-075` – `TC-P2-080` (Raw SQLite unique index, FK, leak scan, restart) | 6 |
| **Tổng tự động** | `TC-P2-001` – `TC-P2-080` | **80** |
| Thủ công / UI / Build / Docker PG | `TC-P2-081` – `TC-P2-102` | **22** |
| **Tổng cộng** | `TC-P2-001` – `TC-P2-102` | **102** |

---

## 6. Tiêu chí Nghiệm thu Phase 2 (Exit Criteria) & Lệnh Chạy cho QA

### 6.1. Exit Criteria
- **100%** test case mức `P0` ở cả nhóm tự động (`TC-P2-001` → `TC-P2-080`) và `Manual UI` (`TC-P2-081` → `TC-P2-100`) đạt **PASS**.
- Hồi quy Phase 0 (`92/92`) và Phase 1 (`95/95`) tiếp tục **PASS**.
- `python3 tests/phase2/run_all.py` trả exit code `0`, không lỗi `500`, không rò rỉ plaintext PIN hay `$argon2`/`password_hash`/`pin_hash`.
- `backend/data/dashboard.db` nguyên vẹn 100% trước và sau kiểm thử.
- Không còn bug Severity Critical/High đang mở.

### 6.2. Lệnh Chạy Nghiệm thu
```bash
# Kiểm tra tĩnh SQLite ↔ PostgreSQL parity (không cần backend/Cargo)
python3 -B tests/phase2/run_all.py --static-only

# Chạy full 80 test tự động trên SQLite tạm cô lập (port 18084)
python3 tests/phase2/run_all.py

# Chạy trên server PostgreSQL thật / staging
python3 tests/phase2/run_all.py --base-url http://127.0.0.1:8080
```
