# Kế hoạch Kiểm thử & Danh sách Test Cases — Phase 1
# MVP Vận hành Quán: Thực đơn, Sơ đồ Bàn, POS Cảm ứng, VietQR Động, In Bill 80mm/58mm & Sổ vết Tiền mặt theo Hóa đơn

> **Mã tài liệu:** `QA-PLAN-P1-v1.0`  
> **Phạm vi:** Phase 1 — MVP Vận hành Quán (Menu, Bàn, POS, VietQR, In Bill & Lưu vết Tiền mặt theo Hóa đơn)  
> **Commit nền tảng:** `bb41083` (`main`)  
> **Tài liệu tham chiếu:** [PHASE_1_SUMMARY.md](../PHASE_1_SUMMARY.md) · [PHASE_0_TEST_PLAN.md](PHASE_0_TEST_PLAN.md) · [CAFE_MANAGEMENT_PLAN.md](../CAFE_MANAGEMENT_PLAN.md)  
> **Bộ test tự động đi kèm:** [tests/phase1/README.md](../../tests/phase1/README.md)  
> **Trạng thái thực thi:** Chưa chạy nghiệm thu chính thức (tài liệu & script đã kiểm tra `py_compile`, sẵn sàng cho session QA độc lập thực thi)

---

## 1. Thông tin Chung, Mục tiêu & Phạm vi

### 1.1. Mục tiêu Kiểm thử
1. Xác minh độc lập (black-box qua HTTP API + kiểm tra DB cô lập + kiểm tra tĩnh migration) toàn bộ hợp đồng nghiệp vụ, phân quyền RBAC và tính toán tài chính **số nguyên VNĐ** của **Phase 1**.
2. Đảm bảo tính **nguyên tử (atomicity)** và chính xác tuyệt đối từng đồng cho luồng **thanh toán đơn lẻ / Split Payment**, ghi nhận **`cash_ledger` (`running_balance`)**, **hủy đơn (`cancel`)**, và **hoàn tiền đảo bút toán tiền mặt (`refund_cash`)**.
3. Đảm bảo bảo toàn **snapshot lịch sử** (tên món, size, topping, đơn giá, `vat_percent`) trên hóa đơn cũ khi Menu hoặc Cài đặt quán thay đổi, đồng thời sẵn sàng các cột chờ cho Phase 2/3 (`unit_cost_snapshot`, `kitchen_status`, `shift_id`).
4. Đảm bảo đồng bộ schema **SQLite ↔ PostgreSQL** (`20261227000002_phase1_pos_core.sql`), không phá vỡ checksum migration cũ và **tương thích ngược 100%** với Phase 0 (`GET /api/dashboard/overview`, `audit_logs`, RBAC).
5. Cung cấp checklist chi tiết để nghiệm thu giao diện cảm ứng POS, VietQR động, in nhiệt `80mm`/`58mm`, sơ đồ bàn, thực đơn, sổ cái tiền mặt và biểu đồ Recharts.

### 1.2. Trong Phạm vi (Phase 1)
- **Database Migration:** `20261227000002_phase1_pos_core.sql` (13 bảng mới, 29 chỉ mục, song song SQLite & PostgreSQL; giữ nguyên `20260101000001_init.sql` và `20261227000001_phase0_foundation.sql`).
- **Menu & Modifiers API:** `/api/menu/pos`, `/api/categories`, `/api/categories/{id}`, `/api/products`, `/api/products/{id}`, `/api/products/{id}/status`, `/api/modifier-groups`, `/api/modifier-groups/{id}`.
- **Zones & Tables API:** `/api/zones`, `/api/zones/{id}`, `/api/tables`, `/api/tables/{id}`, `/api/tables/{id}/status`, `/api/tables/{id}/transfer`, `/api/tables/{id}/merge`, `/api/orders/{id}/split`.
- **POS Orders, Payments & Cash Ledger API:** `/api/orders`, `/api/orders/{id}`, `/api/orders/{id}/items`, `/api/orders/{id}/items/{item_id}`, `/api/orders/{id}/pay`, `/api/orders/{id}/cancel`, `/api/orders/{id}/refund`, `/api/cash-ledger`.
- **Dashboard APIs:** `GET /api/dashboard/sales-summary` và mở rộng tương thích ngược `GET /api/dashboard/overview`.
- **Unicode Vietnamese Search:** `/api/products`, `/api/orders`, `/api/cash-ledger`.
- **Frontend (React 19 + TypeScript + Vite 6 + Tailwind CSS v4):** `/pos`, `/tables`, `/menu`, `/orders`, `/` (`OverviewPage`), `PosItemModal`, `PaymentModal` (VietQR động + gợi ý mệnh giá + Split Payment), `ThermalReceipt` (`80mm`/`58mm` + `@media print`).

### 1.3. Ngoài Phạm vi (Ranh giới Phase 2–5)
- KDS SSE realtime, mở/đóng ca, kiểm đếm mệnh giá VNĐ và bàn giao ca 2 bên bằng PIN → **Phase 2**.
- Kho nguyên liệu, công thức BOM, giá vốn WAC thực tế (cột `unit_cost_snapshot` tạm lưu `0`), nhà cung cấp & công nợ → **Phase 3**.
- CRM khách hàng, tích điểm, voucher / Happy Hour → **Phase 4**.
- Sổ quỹ đa tài khoản, chi phí vận hành, báo cáo P&L, nhân sự / chấm công → **Phase 5**.

---

## 2. Chiến lược Kiểm thử

| Lớp kiểm thử | Phương pháp & Công cụ | Mục tiêu chính |
| --- | --- | --- |
| **1. Static Migration Parity** | Python 3 stdlib phân tích DDL `backend/migrations/{sqlite,postgres}/` | Đồng bộ 3 file migration, 13 bảng, tên/thứ tự cột, tiền tệ `INTEGER`↔`BIGINT`, boolean, timestamp, PK/composite PK/UNIQUE/CHECK/FK, 29 chỉ mục |
| **2. Bootstrapping & SQLite DB Audit** | Spawn backend trên SQLite tạm `/tmp/cafe_p1_qa_*/test.db`, truy vấn `sqlite3` read-only & restart server | Seed 5 danh mục/15 món/3 modifier/3 khu vực/12 bàn, cột chờ Phase 2/3, FK enforcement, idempotency, `SEED_DEMO_DATA=false`, bất biến dữ liệu |
| **3. Black-Box HTTP API & RBAC** | `urllib.request` zero-dependency kiểm thử cả 4 vai trò + unauthenticated | Hợp đồng status code, validation tiếng Việt, CRUD, Unicode search, chống leo thang đặc quyền (`barista`/`cashier`) |
| **4. Financial Math, Atomicity & Concurrency** | Kịch bản VNĐ số nguyên + `ThreadPoolExecutor(6)` tạo/trả tiền mặt song song | Sequential `HD-YYYYMMDD-xxxx`, làm tròn `%`/VAT, Split Payment, `cash_ledger` `running_balance`, hoàn tiền chỉ đảo `cash`, chống race condition |
| **5. Regression & Secret Leak Scan** | Kiểm thử tương thích ngược `overview` + quét toàn bộ API Phase 1 & `audit_logs` | Bảo toàn Phase 0 fields, không lộ `password_hash`/`pin_hash`/`$argon2`/plaintext secret |
| **6. Frontend Build & Manual UI / E2E** | `npm run build` + kiểm thử trực quan trên trình duyệt & Docker PostgreSQL | POS cảm ứng, VietQR động, in nhiệt `80mm`/`58mm`, chuyển/ghép/tách bàn, sổ cái tiền mặt, Recharts |

---

## 3. Môi trường Kiểm thử, Cô lập Dữ liệu & Quy ước

### 3.1. Nguyên tắc Cô lập Dữ liệu
- **TUYỆT ĐỐI KHÔNG** chạy bộ test tự động lên `backend/data/dashboard.db`.
- Runner `tests/phase1/run_all.py` mặc định tạo thư mục tạm `/tmp/cafe_p1_qa_<random>/`, chạy backend cổng `18082` (hoặc cổng rảnh kế tiếp) với `JWT_SECRET` riêng, và tự động dừng + xóa toàn bộ file tạm sau khi kết thúc.
- Khi chạy `--base-url <url>` (trên server PostgreSQL / staging):
  - Mọi dữ liệu tạo mới đều gắn tiền tố `qa_<run_id>` / `QA<RUN_ID>`.
  - `store_settings` luôn được **khôi phục nguyên trạng** trong khối `finally`.
  - Kiểm tra `invoice_number`, `cash_ledger.running_balance`, `sales-summary` đều tính **delta so với baseline**, chạy lặp nhiều lần không gây lệch false-positive.
  - Các test `Auto (Spawned)` tự đánh dấu `SKIP` kèm lý do rõ ràng.

### 3.2. Tài khoản Demo mặc định (`SEED_DEMO_DATA=true`)

| Vai trò | `username` | Mật khẩu | Mã PIN |
| --- | --- | --- | --- |
| Chủ quán (`admin`) | `admin` | `admin123` | `1111` |
| Quản lý ca (`manager`) | `manager` | `manager123` | `2222` |
| Thu ngân (`cashier`) | `cashier` | `cashier123` | `3333` |
| Pha chế (`barista`) | `barista` | `barista123` | `4444` |

### 3.3. Quy ước Ưu tiên & Tự động hóa
- `P0` (Blocker/Critical): Migration parity, thanh toán nguyên tử, Split Payment, `cash_ledger` `running_balance`, hoàn tiền đảo tiền mặt, RBAC, snapshot lịch sử, concurrency. Bắt buộc đạt 100%.
- `P1` (High): CRUD, validation biên, Unicode Vietnamese search, bộ lọc, phân trang, dashboard reconciliation, audit logs.
- `P2` (Medium): Biên hiếm gặp, production build UX, kiểm thử Docker PostgreSQL runtime.
- Loại tự động hóa: `Auto` (HTTP chạy cả Spawned & `--base-url`), `Auto (Spawned)` (cần SQLite tạm / restart / `SEED_DEMO_DATA=false`), `Auto (Static)` (kiểm tra file `.sql`), `Manual UI` (build FE & trình duyệt / Docker PG).

---

## 4. Ma trận Phân quyền RBAC Phase 1

| Method | Endpoint | Unauth | `barista` | `cashier` | `manager` | `admin` |
| --- | --- | :---: | :---: | :---: | :---: | :---: |
| `GET` | `/api/menu/pos` | `401` | `200` | `200` | `200` | `200` |
| `GET` | `/api/categories`, `/api/products`, `/api/products/{id}`, `/api/modifier-groups` | `401` | `200` | `200` | `200` | `200` |
| `POST`/`PUT`/`PATCH`/`DELETE` | `/api/categories*`, `/api/modifier-groups*` | `401` | `403` | `403` | `201`/`200`/`204` | `201`/`200`/`204` |
| `POST`/`PUT`/`PATCH` | `/api/products`, `/api/products/{id}` | `401` | `403` | `403` | `201`/`200` | `201`/`200` |
| `PATCH` | `/api/products/{id}/status` | `401` | `200` | `403` | `200` | `200` |
| `GET` | `/api/zones`, `/api/tables`, `/api/tables/{id}` | `401` | `200` | `200` | `200` | `200` |
| `POST`/`PUT`/`PATCH`/`DELETE` | `/api/zones*`, `/api/tables`, `/api/tables/{id}` | `401` | `403` | `403` | `201`/`200`/`204` | `201`/`200`/`204` |
| `PATCH` | `/api/tables/{id}/status` | `401` | `403` | `200` | `200` | `200` |
| `POST` | `/api/tables/{id}/transfer`, `/api/tables/{id}/merge` | `401` | `403` | `200` | `200` | `200` |
| `GET` | `/api/orders`, `/api/orders/{id}` | `401` | `200` | `200` | `200` | `200` |
| `POST`/`PUT`/`PATCH`/`DELETE` | `/api/orders`, `/api/orders/{id}`, `/items*`, `/split`, `/pay`, `/cancel` | `401` | `403` | `201`/`200` | `201`/`200` | `201`/`200` |
| `POST` | `/api/orders/{id}/refund` | `401` | `403` | `403` | `200` | `200` |
| `GET` | `/api/cash-ledger` | `401` | `403` | `200` | `200` | `200` |
| `GET` | `/api/dashboard/sales-summary` | `401` | `403` | `200` | `200` | `200` |
| `GET` | `/api/dashboard/overview` | `401` | `200` (ẩn KPI TC) | `200` (ẩn KPI TC) | `200` (đủ KPI) | `200` (đủ KPI) |

> **Ghi chú:** Trên `GET /api/dashboard/overview`, `cashier` & `barista` vẫn nhận `open_tables_count` và `active_products_count` (số nguyên), còn 8 trường quản trị & tài chính (`total_users`, `active_users`, `pin_enabled_users`, `recent_audit_count`, `today_revenue`, `paid_orders_today`, `average_order_value`, `current_cash_balance`) trả `null`. Không có route `DELETE /api/products/{id}` hay `DELETE /api/tables/{id}` (dùng soft-disable `status='inactive'` / `is_active=false`).

---

## 5. Danh sách Test Cases Chi tiết (`TC-P1-001` → `TC-P1-116`)

> **Thống kê:** Tổng **116 test cases** — **95 Tự động** (`81 Auto` HTTP + `8 Auto (Spawned)` + `6 Auto (Static)`) và **21 Thủ công / Build / Docker PG** (`Manual UI`).

### Nhóm 1: Migration Parity SQLite ↔ PostgreSQL (`TC-P1-001` – `TC-P1-006`)

| ID | Nhóm | Tiêu đề | Điều kiện / Bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P1-001` | Migration | Đồng bộ file migration & giữ nguyên `init`/`phase0` | So sánh `backend/migrations/{sqlite,postgres}/` | Cùng 3 file `.sql`; `20260101000001_init.sql` (`items`) và `20261227000001_phase0_foundation.sql` (`users`, `store_settings`, `audit_logs`) giữ nguyên cấu trúc | P0 | Auto (Static) |
| `TC-P1-002` | Migration | Đủ 13 bảng Phase 1 theo đúng thứ tự | Parse `20261227000002_phase1_pos_core.sql` 2 driver | Đúng 13 bảng: `categories`, `products`, `product_variants`, `modifier_groups`, `modifier_options`, `product_modifier_groups`, `zones`, `cafe_tables`, `orders`, `order_items`, `order_item_modifiers`, `payments`, `cash_ledger` | P0 | Auto (Static) |
| `TC-P1-003` | Migration | Parity tên/thứ tự cột & kiểu tiền tệ `INTEGER`↔`BIGINT` | Đối chiếu từng cột giữa 2 file | Giống tên & thứ tự cột; **toàn bộ 20 cột tiền tệ** là `INTEGER` (SQLite) ↔ `BIGINT` (PG); boolean có `CHECK (IN (0, 1))` ↔ `BOOLEAN`; timestamp `TEXT` ↔ `TIMESTAMPTZ` | P0 | Auto (Static) |
| `TC-P1-004` | Migration | Parity `PRIMARY KEY` (gồm composite PK) & `UNIQUE` | Parse ràng buộc từng bảng | 12 bảng có `id PRIMARY KEY`; `product_modifier_groups` có `PRIMARY KEY (product_id, group_id)`; `products.sku` và `orders.invoice_number` đều `UNIQUE` | P0 | Auto (Static) |
| `TC-P1-005` | Migration | Parity `CHECK` & `FOREIGN KEY` | Đối chiếu các mệnh đề `CHECK` và `REFERENCES` | Đủ CHECK miền giá trị (`status`, `channel`, `method`, `entry_type`, `vat_percent`, `capacity > 0`, `quantity > 0`, `base_price >= 0`, `unit_cost_snapshot >= 0`, `kitchen_status`) và đủ 19 FK (`RESTRICT`/`CASCADE`/`SET NULL`) | P0 | Auto (Static) |
| `TC-P1-006` | Migration | Parity đầy đủ **29 chỉ mục** trên 13 bảng | Parse toàn bộ `CREATE INDEX` | Hai driver giống hệt nhau về tên, bảng và danh sách cột (bao gồm `DESC`) trên cả 29 chỉ mục | P1 | Auto (Static) |

### Nhóm 2: Seed & Idempotency (`TC-P1-007` – `TC-P1-013`)

| ID | Nhóm | Tiêu đề | Điều kiện / Bước thực hiện | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P1-007` | Bootstrap | Auto-migration ghi nhận 3 migrations & đủ 13 bảng | Khởi động backend trên SQLite tạm trống | `_sqlx_migrations` có `20260101000001`, `20261227000001`, `20261227000002`; đủ 13 bảng Phase 1 | P0 | Auto (Spawned) |
| `TC-P1-008` | Seed | Seed thực đơn mẫu tiếng Việt | `GET /api/menu/pos` trên DB mới | Đúng 5 danh mục, 15 món, 3 nhóm modifier (`Mức đường`, `Mức đá`, `Topping`), `ES01` có `Single`/`Double`, `CF02` có `Size S/M/L` | P0 | Auto (Spawned) |
| `TC-P1-009` | Seed | Seed khu vực & bàn mẫu | `GET /api/zones` & `GET /api/tables` | Đúng 3 khu vực (`Tầng 1`, `Tầng 2`, `Sân vườn`), 12 bàn đều `available` & `is_active=true` | P0 | Auto (Spawned) |
| `TC-P1-010` | Seed | Audit log `system.seed` ghi nhận Phase 1 | Truy vấn `audit_logs` `action='system.seed'` | Đúng 1 bản ghi với `details_json` chứa `seeded_menu: true`, `seeded_tables: true` | P1 | Auto (Spawned) |
| `TC-P1-011` | Schema | Cột chờ Phase 2/3 & thực thi `PRAGMA foreign_keys = ON` | Kiểm tra `PRAGMA table_info` & thử insert FK rác | Có `order_items.unit_cost_snapshot`, `kitchen_status`, `payments.shift_id` nullable, `cash_ledger.shift_id` nullable; insert product sai `category_id` bị `IntegrityError` | P1 | Auto (Spawned) |
| `TC-P1-012` | Seed | Idempotency sau khi khởi động lại server | `backend.restart()` với cùng SQLite tạm | Số lượng 10 bảng seed và số dòng `system.seed` không đổi (không nhân đôi) | P0 | Auto (Spawned) |
| `TC-P1-013` | Seed | `SEED_DEMO_DATA=false` không seed | Khởi động backend phụ trên DB trống với `SEED_DEMO_DATA=false` | `/api/health` → `200`; toàn bộ bảng `users`, `store_settings`, `categories`, `products`, `product_variants`, `modifier_groups`, `modifier_options`, `product_modifier_groups`, `zones`, `cafe_tables` = `0` dòng | P1 | Auto (Spawned) |

### Nhóm 3: Menu & Modifiers CRUD, RBAC & Unicode Vietnamese Search (`TC-P1-014` – `TC-P1-033`)

| ID | Nhóm | Tiêu đề | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P1-014` | Menu | Chặn unauthenticated (`401`) | Gọi không token tới `/api/menu/pos`, `/categories`, `/products`, `/modifier-groups` | 100% trả `401 Unauthorized` | P0 | Auto |
| `TC-P1-015` | Menu | `GET /api/menu/pos` mở cho cả 4 vai trò | Gọi bằng `admin`, `manager`, `cashier`, `barista` | Cả 4 trả `200 OK` với đủ `categories`, `products`, `modifier_groups` | P0 | Auto |
| `TC-P1-016` | Menu | CRUD Category (`POST`/`PUT`/`PATCH`/`DELETE`) | Tạo bởi `manager`, thử tên rỗng (`400`), `PUT`/`PATCH`, ID lạ (`404`), xóa rỗng (`204`) | Hoạt động đúng HTTP status & cập nhật bền vững | P1 | Auto |
| `TC-P1-017` | Menu | Chặn xóa danh mục đang còn món | `DELETE /api/categories/{id}` khi có sản phẩm gắn | `409 Conflict` kèm thông báo tiếng Việt | P0 | Auto |
| `TC-P1-018` | Menu | Ẩn danh mục `is_active=false` trên POS | Tạo danh mục ẩn + món thuộc nó → gọi `/api/menu/pos` | Cả danh mục lẫn món đó bị loại khỏi `/api/menu/pos` | P1 | Auto |
| `TC-P1-019` | Menu | CRUD Modifier Group & bảo toàn ID option cũ | Tạo (`single`), `PUT` đổi sang `multiple` (giữ ID 1 option, thay option khác), `PATCH`, `DELETE` | ID option cũ được giữ nguyên & cập nhật tại chỗ; xóa trả `204` | P1 | Auto |
| `TC-P1-020` | Menu | Validation Modifier Group | Tên rỗng, `selection_type='triple'`, option tên rỗng | Tất cả trả `400 Bad Request` | P1 | Auto |
| `TC-P1-021` | Menu | Tạo món chuẩn hóa SKU uppercase & variant mặc định | `POST /api/products` với SKU chữ thường có khoảng trắng & không truyền `is_default` | `201 Created`; SKU tự `trim().to_uppercase()`, variant đầu tự `is_default=true` | P1 | Auto |
| `TC-P1-022` | Menu | Chặn trùng SKU (không phân biệt hoa/thường) | Tạo mới & cập nhật trùng SKU món khác | Cả hai trả `409 Conflict` | P0 | Auto |
| `TC-P1-023` | Menu | Validation tạo món | `base_price < 0`, giá variant sau điều chỉnh `< 0`, `status` sai, `category_id`/modifier lạ, tên/SKU rỗng | Tất cả trả `400 Bad Request` | P0 | Auto |
| `TC-P1-024` | Menu | Cập nhật món `PUT`/`PATCH` & `GET` chi tiết | Cập nhật tên/giá/mô tả, đọc lại & gọi ID lạ | `200 OK` lưu bền vững; ID lạ trả `404` | P1 | Auto |
| `TC-P1-025` | Menu | `barista` bật/tắt `available` ↔ `out_of_stock` | `PATCH /api/products/{id}/status` bởi `barista`, thử status sai (`400`) | Đổi trạng thái `200 OK`; status sai trả `400` | P0 | Auto |
| `TC-P1-026` | Menu RBAC | `barista` bị `403` khi tạo/sửa giá/xóa menu & modifiers | Thử `POST`/`PUT`/`PATCH`/`DELETE` category, product, modifier-group | 100% trả `403 Forbidden` | P0 | Auto |
| `TC-P1-027` | Menu RBAC | `cashier` chỉ đọc `GET`, `403` mọi thao tác ghi | Thử CRUD menu & cả `PATCH /api/products/{id}/status` | 100% trả `403 Forbidden` | P0 | Auto |
| `TC-P1-028` | Search | Tìm kiếm tiếng Việt khác hoa/thường | `GET /api/products?search=` với `CÀ PHÊ`, `trà đào`, `bạc xỉu`, `ĐÀO`, `cf02` | `200 OK`; khớp chính xác tên/SKU tiếng Việt bất kể hoa/thường | P0 | Auto |
| `TC-P1-029` | Menu | Lọc `category_id` & `status` | Gọi `?category_id=&status=available` và `?status=bad_status` | Đúng tập kết quả; status lạ trả `400` | P1 | Auto |
| `TC-P1-030` | Menu | Hiển thị `out_of_stock` & ẩn `inactive` trên POS | Gạt món QA sang `out_of_stock` rồi `inactive`, kiểm tra `/api/menu/pos` | `out_of_stock` vẫn hiện trên POS; `inactive` bị ẩn hoàn toàn | P1 | Auto |
| `TC-P1-031` | Audit | Audit logs cho Menu & Modifiers | Quét `/api/audit-logs` | Đủ `category.create/update/delete`, `product.create/update/status`, `modifier_group.create/update/delete` | P1 | Auto |
| `TC-P1-032` | Menu | Tham số `include_inactive` trên `GET /api/categories` | Gọi `true` và `false` | `true` có danh mục ẩn; `false` loại bỏ danh mục ẩn | P2 | Auto |
| `TC-P1-033` | Menu | Cập nhật món giữ nguyên chính SKU của nó | `PUT /api/products/{id}` với `sku` hiện tại viết thường | `200 OK` (không tự báo xung đột `409`) | P1 | Auto |

### Nhóm 4: Zones & Tables + Chuyển / Ghép / Tách bàn (`TC-P1-034` – `TC-P1-049`)

| ID | Nhóm | Tiêu đề | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P1-034` | Tables | Chặn unauthenticated (`401`) | Gọi không token vào `/zones`, `/tables`, `/status`, `/transfer`, `/merge`, `/split` | 100% trả `401 Unauthorized` | P0 | Auto |
| `TC-P1-035` | Tables | CRUD Zone & validation/404 | Tạo, tên rỗng (`400`), `PUT`/`PATCH`, ID lạ (`404`), xóa rỗng (`204`) | Đúng mã HTTP và dữ liệu lưu bền vững | P1 | Auto |
| `TC-P1-036` | Tables | Chặn xóa khu vực còn bàn | `DELETE /api/zones/{id}` khi có bàn gắn | `409 Conflict` | P0 | Auto |
| `TC-P1-037` | Tables | CRUD Table & validation | `name` rỗng, `capacity <= 0`, `status` sai, `zone_id` lạ (`400`), `PUT`/`PATCH`, `404` | Đúng validation và lưu bền vững | P1 | Auto |
| `TC-P1-038` | Tables | Lọc `GET /api/tables` | `?zone_id=&status=available`, `?include_inactive=true`, `?status=unknown` | Lọc chính xác; mặc định ẩn bàn inactive; status sai trả `400` | P1 | Auto |
| `TC-P1-039` | Tables RBAC | RBAC Zones & Tables | `cashier`/`barista` CRUD zones/tables; `barista` status/transfer/merge/split; `cashier` `reserved`↔`available` | Ghi cấu hình → `403` cho cả 2; nghiệp vụ bàn → `403` cho `barista`, `200` cho `cashier` | P0 | Auto |
| `TC-P1-040` | Tables | Tự đổi `available` ↔ `occupied` khi mở/hủy đơn | Mở đơn `dine_in` → đọc `/api/tables/{id}` → hủy đơn → đọc lại | Khi mở: `occupied`, có `active_order_id`, `active_invoice_number`, `opened_at`, `current_total`; khi hủy: về `available` | P0 | Auto |
| `TC-P1-041` | Tables | Bàn có 2 đơn mở song song | Mở 2 đơn trên cùng bàn → hủy đơn 1 → hủy đơn 2 | Còn 1 đơn: vẫn `occupied` (`active_order_count=1`); hết đơn cuối: mới về `available` | P0 | Auto |
| `TC-P1-042` | Transfer | **Chuyển bàn (`transfer`)** hợp lệ | `POST /api/tables/{src}/transfer` sang bàn đích trống | `200 OK`; `moved_order_ids` khớp; nguồn về `available`; đích sang `occupied` giữ nguyên tổng tiền | P0 | Auto |
| `TC-P1-043` | Transfer | Chặn `transfer` không hợp lệ | Chính nó (`400`), nguồn trống (`400`), đích lạ (`404`), đích `inactive` (`400`), lệch `order_id` (`400`) | Từ chối sạch, không làm hỏng trạng thái bàn | P0 | Auto |
| `TC-P1-044` | Merge | **Ghép bàn (`merge`)** hợp lệ | `POST /api/tables/{src}/merge` sang bàn đích đang mở | `200 OK`; tổng tiền đích = tổng 2 đơn; `merged_item_count` đúng; đơn nguồn chuyển `cancelled` với lý do chứa `"Đã ghép từ"`; bàn nguồn về `available` | P0 | Auto |
| `TC-P1-045` | Merge | Chặn `merge` không hợp lệ | Ghép chính nó, từ bàn trống, vào bàn đích trống | Tất cả trả `400 Bad Request` | P0 | Auto |
| `TC-P1-046` | Split | **Tách 1 phần món kèm Size/Topping** sang bàn mới | Mở đơn 3 ly `Size L + Kem cheese` → tách 1 ly sang bàn đích | `201 Created`; modifiers & variant được copy nguyên vẹn sang đơn mới; `source.total + new.total == orig.total`; cả 2 bàn `occupied` | P0 | Auto |
| `TC-P1-047` | Split | Tách nguyên dòng món sang cùng bàn nguồn | Gọi `/split` không truyền `target_table_id` | `201 Created`; đơn mới gắn cùng bàn nguồn; `active_order_count=2` | P1 | Auto |
| `TC-P1-048` | Split | Chặn `split` không hợp lệ | `items=[]`, `qty=0`, `qty > hiện có`, tách toàn bộ món, item lạ, bàn đích `inactive`/thiếu, đơn đã hủy | Tất cả trả `400 Bad Request` | P0 | Auto |
| `TC-P1-049` | Audit | Audit logs nghiệp vụ bàn | Quét `/api/audit-logs` | Đủ `zone.create/update/delete`, `table.create/update/transfer/merge`, `order.split` | P1 | Auto |

### Nhóm 5: POS Orders, Tính toán Tài chính (VNĐ) & Snapshots (`TC-P1-050` – `TC-P1-068`)

| ID | Nhóm | Tiêu đề | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P1-050` | Orders | Sinh `invoice_number` tuần tự theo giờ VN | Tạo liên tiếp 3 đơn | Đúng prefix `HD-YYYYMMDD-` (UTC+7); `seq` tăng `+1` không đứt quãng (bắt đầu `0001` trên DB mới) | P0 | Auto |
| `TC-P1-051` | Orders | Kênh bán `dine_in`, `take_away`, `delivery` | Gửi kèm cả `table_id` & `delivery_source` ở từng kênh | `dine_in` xóa `delivery_source`; `take_away` xóa cả 2; `delivery` giữ đúng `delivery_source` | P1 | Auto |
| `TC-P1-052` | Orders | Thêm / sửa / xóa món trên đơn mở | `POST /items`, `PATCH /items/{id}`, `DELETE /items/{id}` | Tự động tính lại `subtotal`, `vat_amount`, `total_amount` chính xác từng đồng | P0 | Auto |
| `TC-P1-053` | Math | Cộng giá Size + nhiều Topping × SL | `CF02` (35k) + `Size L` (12k) + `Kem cheese` (12k) + `Trân châu trắng` (8k) × 2 | `unit_price=67000`, `line_total=134000`, `unit_cost_snapshot=0`, `kitchen_status='pending'` | P0 | Auto |
| `TC-P1-054` | Math | Giảm giá `percent` (%) làm tròn số nguyên | `CF01` (29,000) giảm `33%` | Khớp công thức `(subtotal * pct + 50) // 100` (9,570₫) | P0 | Auto |
| `TC-P1-055` | Math | Giảm giá `fixed` vượt `subtotal` | `CF01` (29,000) giảm `fixed = 999,999` | Clamp về `subtotal`: `discount_amount=29000`, `vat_amount=0`, `total_amount=0` *(xem Mục 7.2)* | P1 | Auto |
| `TC-P1-056` | Orders | Validation đầu vào đơn | `percent > 100`, `discount_value < 0`, `discount_type` lạ, `channel` lạ, `qty <= 0`, bàn `inactive`/thiếu | Tất cả trả `400 Bad Request` | P0 | Auto |
| `TC-P1-057` | Math | Tính VAT từ `store_settings` trên giá sau giảm | Bật `VAT=8%`, `CF02` (35k) − `fixed 5k` (khôi phục settings ở `finally`) | `vat_percent=8`, `vat_amount=2400`, `total_amount=32400` | P0 | Auto |
| `TC-P1-058` | Snapshot | Snapshot `vat_percent` theo thời điểm mở đơn | Mở đơn khi `VAT=10%` → đổi `store_settings` sang `0%` → đọc lại đơn | Đơn cũ vẫn giữ `vat_percent=10`, `vat_amount=2900` | P0 | Auto |
| `TC-P1-059` | Orders | Validation modifier trên POS | Thiếu nhóm `is_required`, chọn 2 option trong nhóm `single`, chọn option `is_available=false`, option ngoài nhóm món | Tất cả trả `400 Bad Request` | P0 | Auto |
| `TC-P1-060` | Orders | Chặn gọi món `out_of_stock` và `inactive` | Gọi cả khi tạo đơn mới lẫn thêm vào đơn mở | `400 Bad Request` | P0 | Auto |
| `TC-P1-061` | Snapshot | **Bảo toàn snapshot lịch sử khi sửa Menu** | Tạo & trả tiền đơn QA → đổi tên/giá món, variant, modifier → đọc lại đơn | `product_name_snapshot`, `variant_name_snapshot`, `unit_price`, `group_name_snapshot`, `option_name_snapshot`, `price_adjustment`, `total_amount` giữ nguyên 100% | P0 | Auto |
| `TC-P1-062` | Orders | Sửa header đơn mở & giải phóng bàn | `PUT /api/orders/{id}` đổi `dine_in` → `take_away` (`clear_table=true`) + giảm giá | Bàn cũ tự về `available`, tổng tiền tính lại đúng | P1 | Auto |
| `TC-P1-063` | Orders | Chặn sửa đơn đã đóng & `404` đơn lạ | Thử `PUT`, thêm/sửa/xóa món trên đơn `cancelled`; `GET` UUID không tồn tại | Thao tác trên đơn đóng → `400`; UUID lạ → `404` | P0 | Auto |
| `TC-P1-064` | Orders RBAC | RBAC Orders cho `barista` | `barista` đọc `GET /api/orders`, thử toàn bộ thao tác ghi | `GET` → `200`; mọi thao tác ghi → `403 Forbidden` | P0 | Auto |
| `TC-P1-065` | Orders | Bộ lọc `GET /api/orders` & clamp phân trang | `?date=&status=&channel=&page=0&page_size=500`, các tham số sai format | `page` clamp `1`, `page_size` clamp `100`; date/status/channel sai → `400` | P1 | Auto |
| `TC-P1-066` | Search | Tìm kiếm tiếng Việt trên `GET /api/orders` | `?search=` bằng mã HĐ viết thường & ghi chú tiếng Việt khác hoa/thường | `200 OK`, trả đúng đơn khớp | P1 | Auto |
| `TC-P1-067` | Orders | Tự chọn variant mặc định & chặn variant ngoại lai | Không truyền `variant_id`; truyền `variant_id` của món khác | Không truyền → chọn `is_default=true`; variant món khác → `400` | P1 | Auto |
| `TC-P1-068` | Orders | Chặn cập nhật số lượng món `<= 0` | `PATCH /api/orders/{id}/items/{item_id}` với `0` và `-3` | Cả hai trả `400 Bad Request` | P1 | Auto |

### Nhóm 6: Thanh toán Nguyên tử, Split Payment, `cash_ledger`, Hủy & Hoàn tiền (`TC-P1-069` – `TC-P1-088`)

| ID | Nhóm | Tiêu đề | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P1-069` | Payment | Thanh toán thuần tiền mặt (create + pay) | Trả `cash_received = total + 50,000` | `201 Created`; `change_given=50000`, `shift_id=null`; `cash_ledger` có `entry_type='sale_cash'`, `cash_due`, `cash_received`, `change_given`, `net_cash_delta=total`, `running_balance=base+total` | P0 | Auto |
| `TC-P1-070` | Payment | Thanh toán tiền mặt đủ không thối | Không truyền `cash_received` | `cash_received=total`, `change_given=0`, quỹ cộng đúng | P1 | Auto |
| `TC-P1-071` | Payment | Chặn `cash_received < amount` | Trả thiếu `1,000₫` | `400 Bad Request`; đơn giữ `open`, không ghi `payments`/`cash_ledger`, số dư không đổi | P0 | Auto |
| `TC-P1-072` | Split Pay | **Split Payment** (tiền mặt + VietQR + thẻ) | Trả `50k cash (nhận 100k)` + `25k bank_transfer` + phần còn lại `card` | `200 OK`; lưu đủ 3 `payments` (có `reference_code`); **chỉ duy nhất phần `50k cash`** ghi vào `cash_ledger` (`running_balance=base+50000`) | P0 | Auto |
| `TC-P1-073` | Split Pay | Chặn Split Payment lệch tổng / sai dữ liệu | Tổng thiếu/dư `1,000₫`, `amount=0`/`<0`, `method='crypto'`, `payments=[]` | Tất cả trả `400 Bad Request`; transaction rollback giữ đơn `open` | P0 | Auto |
| `TC-P1-074` | Payment | Thanh toán thuần `bank_transfer` / `card` / `ewallet` | Trả đủ từng phương thức không tiền mặt | `200 OK`; `cash_ledger_entries=[]`; `current_balance` không đổi | P0 | Auto |
| `TC-P1-075` | Payment | Chặn thanh toán đơn rỗng / `paid` / `cancelled` | Gọi `POST /pay` cho cả 3 trường hợp | Tất cả trả `400 Bad Request` | P0 | Auto |
| `TC-P1-076` | Payment | Giảm giá ngay trong payload `/pay` | `VAT=10%`, gửi `discount_type='fixed'` trong `POST /pay` | Tính lại `discount_amount`, `vat_amount`, `total_amount` khớp với `payments` | P1 | Auto |
| `TC-P1-077` | Ledger | Cộng dồn `running_balance` qua chuỗi hóa đơn hỗn hợp | `cash` → `bank_transfer` → `split` → `cash` | `current_balance` khớp tuyệt đối sau từng bước; `GET /api/cash-ledger` sắp xếp `created_at DESC` | P0 | Auto |
| `TC-P1-078` | Concurrency | **6 hóa đơn tiền mặt song song (`ThreadPoolExecutor`)** | Bắn đồng thời 6 request `POST /api/orders` trả tiền mặt | Cả 6 trả `201 Created`, 6 `invoice_number` khác nhau 100%, `current_balance = base + 6 * unit_total` *(lưu ý theo dõi SQLite deferred tx ở Mục 7.2)* | P0 | Auto |
| `TC-P1-079` | Cancel | Hủy đơn `open` & giải phóng bàn | Thử `reason="   "` (`400`), hủy hợp lệ, thử hủy lại (`400`), hủy đơn `paid` (`400`) | Hủy hợp lệ giải phóng bàn về `available`, không sinh `cash_ledger` | P0 | Auto |
| `TC-P1-080` | Refund RBAC | RBAC hoàn tiền (`POST /orders/{id}/refund`) | Unauth, `cashier`, `barista` | Unauth → `401`; `cashier` & `barista` → `403 Forbidden` | P0 | Auto |
| `TC-P1-081` | Refund | Hoàn tiền đơn thuần tiền mặt bởi `manager` | Thử `reason` rỗng (`400`) rồi hoàn hợp lệ | Đơn → `refunded`; sinh `refund_cash` với `cash_due=amount`, `cash_received=0`, `change_given=0`, `net_cash_delta=-amount`, `running_balance=base-amount` | P0 | Auto |
| `TC-P1-082` | Refund | **Hoàn tiền đơn Split Payment** | `admin` hoàn đơn `cash + bank_transfer + card` | **Chỉ đảo đúng phần tiền mặt** (`-cash_part`) trên `cash_ledger`, quỹ giảm đúng bằng phần tiền mặt | P0 | Auto |
| `TC-P1-083` | Refund | Hoàn tiền đơn thuần `bank_transfer` | `admin` hoàn đơn chuyển khoản | Đơn → `refunded`; không sinh bút toán `refund_cash`; quỹ tiền mặt không đổi | P0 | Auto |
| `TC-P1-084` | Refund | Chặn hoàn tiền 2 lần / đơn `open` / `cancelled` | Gọi `/refund` cho cả 3 trạng thái | Tất cả trả `400 Bad Request` | P0 | Auto |
| `TC-P1-085` | Ledger | Bộ lọc & tổng hợp `GET /api/cash-ledger` | `?date=`, `?entry_type=refund_cash`, `?search=` (tiếng Việt), `?invoice_number=` (thường), `?cashier_id=`, tham số sai | Khớp `period_net_delta = in - refund + adj`; lọc chính xác; tham số sai → `400` | P1 | Auto |
| `TC-P1-086` | Ledger RBAC | RBAC `GET /api/cash-ledger` | Unauth, `barista`, `cashier`, `manager`, `admin` | Unauth → `401`; `barista` → `403`; 3 vai trò còn lại → `200` | P0 | Auto |
| `TC-P1-087` | DB Integrity | Bất biến dữ liệu SQLite & đối soát tổng sổ cái | Truy vấn trực tiếp SQLite tạm | Không xóa vật lý đơn `cancelled`/`refunded`; `SUM(net_cash_delta) == latest.running_balance == current_balance` | P0 | Auto (Spawned) |
| `TC-P1-088` | Audit | Audit logs luồng đơn hàng & hoàn tiền | Quét `/api/audit-logs` | Đủ `order.create`, `order.create_and_pay`, `order.pay`, `order.cancel`, `order.refund` (có `refunded_cash_amount`) | P1 | Auto |

### Nhóm 7: Dashboard Sales Summary, Tương thích ngược Phase 0 & Bảo mật (`TC-P1-089` – `TC-P1-095`)

| ID | Nhóm | Tiêu đề | Các bước / Request | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P1-089` | Dashboard | RBAC `GET /api/dashboard/sales-summary` | Unauth, `barista`, `cashier`, `manager`, `admin` | Unauth → `401`; `barista` → `403`; 3 vai trò còn lại → `200` | P0 | Auto |
| `TC-P1-090` | Dashboard | Đối soát KPI `sales-summary` | Baseline → thêm 1 đơn `cash` paid, 1 đơn `bank` paid→refunded, 1 đơn `open` | `today_revenue` & `paid_orders_count` chỉ cộng đơn `cash` paid; `open_orders_count` +1; `average_order_value` làm tròn đúng; `current_cash_balance` khớp két | P0 | Auto |
| `TC-P1-091` | Dashboard | `payment_breakdown` khớp `today_revenue` | Đối chiếu tổng `payment_breakdown` | `sum(total_amount) == today_revenue`, `transaction_count >= 1`, không tính đơn `refunded` | P1 | Auto |
| `TC-P1-092` | Dashboard | `top_products` & chuỗi 7 ngày | Kiểm tra thứ tự & độ dài mảng | `top_products` 1..8 phần tử giảm dần theo `(revenue, quantity_sold)`; `revenue_last_7_days` đúng 7 ngày liên tiếp kết thúc hôm nay | P1 | Auto |
| `TC-P1-093` | Regression | Tương thích ngược `overview` cho `admin`/`manager` | `GET /api/dashboard/overview` | Giữ nguyên 100% trường Phase 0 + 6 KPI Phase 1 khớp `sales-summary` | P0 | Auto |
| `TC-P1-094` | Regression | Ẩn KPI tài chính/quản trị trên `overview` | Gọi bằng `cashier` & `barista` | 8 trường quản trị/tài chính = `null`; `open_tables_count` & `active_products_count` là số nguyên | P0 | Auto |
| `TC-P1-095` | Security | Quét rò rỉ bí mật trên API Phase 1 & `audit_logs` | Quét toàn bộ endpoint GET Phase 1 & mọi trang `audit_logs` | Không có `password_hash`, `pin_hash`, `$argon2`, plaintext password (và không lộ PIN trong log `auth.*`/`user.*`) | P0 | Auto |

### Nhóm 8: Frontend Build, Manual UI & PostgreSQL Runtime Checklist (`TC-P1-096` – `TC-P1-116`)

| ID | Nhóm | Tiêu đề | Các bước thực hiện | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P1-096` | FE Build | Type-check & build production xanh | `cd frontend && npm run build` | `tsc -b` 0 lỗi, `vite build` thành công (ghi nhận warning bundle > 500 kB do `recharts` nếu còn) | P0 | Manual UI |
| `TC-P1-097` | UI Nav | Sidebar mở khóa route Phase 1 đúng RBAC | Đăng nhập lần lượt `admin`, `manager`, `cashier`, `barista` | Hiển thị `/pos`, `/tables`, `/menu`, `/orders` đúng quyền; các mục Phase 2–5 vẫn mở `/roadmap/:section` | P0 | Manual UI |
| `TC-P1-098` | UI POS | Giao diện POS cảm ứng & tìm kiếm tiếng Việt (`/pos`) | Lọc theo danh mục, gõ `trà đào` / `CÀ PHÊ`, quan sát thẻ món `Tạm hết` | Danh mục lọc mượt, món `out_of_stock` hiển thị nhãn `Tạm hết` và không cho thêm vào giỏ | P0 | Manual UI |
| `TC-P1-099` | UI POS | Modal Size / Đường / Đá / Topping (`PosItemModal`) | Chạm món có nhiều Size & Topping, chọn Size L + 2 topping + ghi chú + SL=2 | Đơn giá & thành tiền cập nhật tức thì đúng VNĐ số nguyên trước khi thêm vào giỏ | P0 | Manual UI |
| `TC-P1-100` | UI POS | Kênh `Tại bàn` / `Mang về` / `Giao hàng` & giảm giá | Chuyển 3 kênh, chọn `GrabFood`/`ShopeeFood`, thử giảm `%` và `VNĐ` | Chỉ hiện chọn bàn khi `Tại bàn`, chỉ hiện nguồn giao khi `Giao hàng`, tổng VAT & giảm giá tính chuẩn | P0 | Manual UI |
| `TC-P1-101` | UI POS | Lưu tạm tại bàn & mở lại đơn từ `/tables` | Chọn bàn trống → thêm món → bấm Lưu tạm → sang `/tables` mở lại đơn | Bàn đổi sang màu `Đang phục vụ`, mở lại `/pos?orderId=...` tải đúng món cũ để gọi thêm/tính tiền | P0 | Manual UI |
| `TC-P1-102` | UI Pay | Modal Thanh toán — Tiền mặt & gợi ý mệnh giá (`PaymentModal`) | Chọn `Tiền mặt`, bấm mệnh giá gợi ý (`50k`, `100k`, `200k`, `500k`), thử nhập thiếu tiền | Báo lỗi tiếng Việt & chặn xác nhận khi thiếu tiền; hiện tiền thối chính xác `tabular-nums` | P0 | Manual UI |
| `TC-P1-103` | UI Pay | Modal Thanh toán — **VietQR động** | Chọn `VietQR`, kiểm tra URL ảnh `img.vietqr.io` (cả online & khi ngắt mạng) | Đúng `bank_bin`, `bank_account_no`, `amount`, nội dung `HD-YYYYMMDD-xxxx`; offline hiện fallback gọn | P0 | Manual UI |
| `TC-P1-104` | UI Pay | Modal Thanh toán — **Split Payment** | Bật chế độ chia nhiều phương thức (`Tiền mặt` + `VietQR`), thử lệch tổng rồi sửa khớp | Hiện rõ số tiền còn lại/lệch; chặn submit khi lệch; chỉ tạo QR đúng số tiền phần `VietQR` | P0 | Manual UI |
| `TC-P1-105` | UI Print | In hóa đơn nhiệt **`80mm` ↔ `58mm`** (`ThermalReceipt`) | Chuyển khổ `80mm`/`58mm`, nhấn `In hóa đơn` (`Cmd+P` print preview) | Ẩn hoàn toàn sidebar/modal nền khi in; bill rõ nét monospace, đủ thông tin quán, món/size/topping, tiền thối, lời cảm ơn & QR (nếu có) | P0 | Manual UI |
| `TC-P1-106` | UI Tables | Sơ đồ bàn trực quan & đồng hồ phục vụ (`/tables`) | Quan sát thẻ bàn theo khu vực `Tầng 1`/`Tầng 2`/`Sân vườn` | Đúng badge trạng thái (`Trống`, `Đang phục vụ`, `Đặt trước`, `Chờ thanh toán`), mã HĐ, phút phục vụ & tổng tạm tính | P0 | Manual UI |
| `TC-P1-107` | UI Tables | Modal **Chuyển bàn / Ghép bàn / Tách đơn** | Thực hiện lần lượt 3 thao tác trực tiếp trên `/tables` | Cập nhật tức thì sơ đồ bàn & toast thông báo tiếng Việt chính xác | P0 | Manual UI |
| `TC-P1-108` | UI Tables | CRUD Khu vực & Bàn (`admin`/`manager`) | Thêm/sửa khu vực và bàn, thử xóa khu vực còn bàn | `cashier`/`barista` không thấy nút CRUD; xóa khu vực có bàn hiện lỗi `409` dễ hiểu | P1 | Manual UI |
| `TC-P1-109` | UI Menu | Quản lý Thực đơn 3 tab (`/menu`) | Thử tab `Món uống`, `Danh mục`, `Tùy chọn & Topping`; tạo/sửa món kèm Size/Topping | Lưu bền vững sau F5, SKU tự in hoa, validate giá âm/trùng SKU rõ ràng | P0 | Manual UI |
| `TC-P1-110` | UI Menu | `barista` gạt nhanh `Đang bán ↔ Tạm hết` | Đăng nhập `barista` mở `/menu` gạt trạng thái | Gạt thành công ngay; các nút Thêm/Sửa/Xóa món/danh mục bị ẩn | P0 | Manual UI |
| `TC-P1-111` | UI Orders | Tab **Lịch sử Hóa đơn** (`/orders`) | Lọc theo ngày/trạng thái/kênh, tìm tiếng Việt, xem chi tiết & in lại bill | Phân trang đúng, nút `In lại bill` mở `ThermalReceipt` đúng snapshot gốc | P0 | Manual UI |
| `TC-P1-112` | UI Orders | Hủy đơn nháp & Hoàn tiền có lý do | `cashier` thấy hủy đơn nháp (không thấy hoàn tiền); `admin`/`manager` bấm Hoàn tiền nhập lý do | Bắt buộc nhập lý do; cập nhật trạng thái `Đã hoàn tiền` & toast xác nhận | P0 | Manual UI |
| `TC-P1-113` | UI Ledger | Tab **Sổ cái Tiền mặt theo Hóa đơn** (`/orders`) | Lọc theo ngày, loại bút toán (`sale_cash`/`refund_cash`), tìm theo mã HĐ | 4 thẻ KPI (tổng thu, tổng hoàn, biến động, số dư két hiện tại) & bảng `running_balance` khớp tuyệt đối | P0 | Manual UI |
| `TC-P1-114` | UI Overview | Dashboard Tổng quan & biểu đồ Recharts (`/`) | Đăng nhập `admin` (có dữ liệu) & `cashier` | Hiện KPI doanh thu/đơn/AOV/bàn mở/két tiền, biểu đồ doanh thu 7 ngày, PieChart phương thức thanh toán, Top món bán chạy | P0 | Manual UI |
| `TC-P1-115` | UI Mobile | Responsive trên viewport tablet/mobile (`768×1024`, `390×844`) | Mở `/pos`, `/tables`, `/orders` | Bảng cuộn ngang gọn, modal thanh toán/chọn món không cắt nút xác nhận | P1 | Manual UI |
| `TC-P1-116` | Docker PG | **Runtime test trên PostgreSQL thật** | `docker compose up --build` rồi chạy `python3 tests/phase1/run_all.py --base-url http://127.0.0.1:8080` | 81 test HTTP + 6 test Static đều `PASS`, 0 lỗi migration/advisory lock/BIGINT/TIMESTAMPTZ | P1 | Manual UI |

---

## 6. Bảng Ánh xạ Test Case ↔ Bộ Test Tự động (`tests/phase1/`)

| File script | Phạm vi Test Cases | Số TC |
| --- | --- | :---: |
| [test_01_migration_parity.py](../../tests/phase1/test_01_migration_parity.py) | `TC-P1-001` – `TC-P1-006` (Static SQLite ↔ PostgreSQL) | 6 |
| [test_02_seed_and_bootstrap.py](../../tests/phase1/test_02_seed_and_bootstrap.py) | `TC-P1-007` – `TC-P1-013` (Seed, schema, idempotency, `SEED=false`) | 7 |
| [test_03_menu_and_modifiers.py](../../tests/phase1/test_03_menu_and_modifiers.py) | `TC-P1-014` – `TC-P1-033` (Menu/Modifiers CRUD, RBAC, Vietnamese search) | 20 |
| [test_04_zones_tables.py](../../tests/phase1/test_04_zones_tables.py) | `TC-P1-034` – `TC-P1-049` (Zones/Tables CRUD, lifecycle, Transfer/Merge/Split) | 16 |
| [test_05_pos_orders_and_math.py](../../tests/phase1/test_05_pos_orders_and_math.py) | `TC-P1-050` – `TC-P1-068` (Invoices, math, VAT, modifiers, snapshots) | 19 |
| [test_06_payments_cash_ledger_refund.py](../../tests/phase1/test_06_payments_cash_ledger_refund.py) | `TC-P1-069` – `TC-P1-088` (Split pay, cash ledger, concurrency, cancel, refund) | 20 |
| [test_07_dashboard_and_regression.py](../../tests/phase1/test_07_dashboard_and_regression.py) | `TC-P1-089` – `TC-P1-095` (Sales summary, overview compat, leak scan) | 7 |
| **Tổng tự động** | `TC-P1-001` – `TC-P1-095` | **95** |
| Thủ công / UI / Build / Docker PG | `TC-P1-096` – `TC-P1-116` | **21** |
| **Tổng cộng** | `TC-P1-001` – `TC-P1-116` | **116** |

---

## 7. Tiêu chí Pass/Fail & Lưu ý Kỹ thuật Quan sát từ Mã nguồn

### 7.1. Tiêu chí Nghiệm thu Phase 1 (Exit Criteria)
- **100%** test case mức `P0` ở cả nhóm tự động (`TC-P1-001` → `TC-P1-095`) và `Manual UI` (`TC-P1-096` → `TC-P1-114`) đạt **PASS**.
- Hồi quy Phase 0 (`python3 tests/phase0/run_all.py`) vẫn đạt **92/92 PASS** (exit code `0`).
- `python3 tests/phase1/run_all.py` trả **exit code `0`**, không có lỗi `500`, không lệch `running_balance`, không rò rỉ bí mật.
- `backend/data/dashboard.db` không bị thay đổi do kiểm thử.
- Không còn bug Severity Critical/High đang mở.

### 7.2. Lưu ý Kỹ thuật & Hạng mục Quan sát từ Mã nguồn (Cần QA chú ý khi thực thi)
1. **Giảm giá `fixed > subtotal` đang được clamp thay vì trả `400`:** `compute_order_totals()` trong `backend/src/models/order.rs` (và `PosPage.tsx`) dùng `discount_value.clamp(0, subtotal)` / `Math.min(subtotal, safeVal)` → hóa đơn vẫn tạo thành công với `discount_amount = subtotal`, `total_amount = 0`. Khác với `percent > 100` (trả `400`). `TC-P1-055` kiểm chứng theo hợp đồng đồng bộ BE↔FE hiện tại; Coordinator có thể cân nhắc nếu muốn chuyển thành từ chối `400` ở bản sau.
2. **Rủi ro Concurrency trên SQLite deferred transaction (`TC-P1-078`):** Trên PostgreSQL đã có `pg_advisory_xact_lock(71001)` (số HĐ) và `71002` (sổ cái tiền mặt). Trên SQLite dùng `pool.begin()` mặc định (`DEFERRED`) — khi 6 request ghi chạy đồng thời thật sự, SQLite có thể phát sinh xung đột `UNIQUE(invoice_number)` hoặc `SQLITE_BUSY` snapshot. `TC-P1-078` được thiết kế để bắt trực tiếp lỗi này nếu xảy ra.
3. **Lệch nhỏ search `delivery_source` giữa SQLite và PostgreSQL:** `matches_order_search()` ở SQLite tìm cả `delivery_source`, còn `push_order_filters_pg()` ở PostgreSQL hiện chỉ `ILIKE` trên `invoice_number`, `notes`, `t.name`, `u1.full_name` (chưa gồm `delivery_source`). Nên đồng bộ khi tối ưu Phase 2.
4. **Không có `audit_logs` trên `PATCH /api/tables/{id}/status`:** Handler `update_table_status` trong `routes/tables.rs` gọi thẳng `update_table` mà không ghi audit log (khác với `table.update`/`table.transfer`/`table.merge`).
5. **Chưa có route `DELETE /api/products/{id}` & `DELETE /api/tables/{id}`:** Hệ thống dùng soft-disable (`status='inactive'` / `is_active=false`) để bảo toàn lịch sử hóa đơn.
6. **Chuyển bàn (`transfer_table`) cho phép chuyển sang bàn đang có đơn mở:** Hiện chỉ chặn chính nó, bàn nguồn trống, bàn đích không tồn tại/inactive (tạo ra bàn có `active_order_count >= 2`). Nếu quán chỉ muốn `transfer` sang bàn trống, hãy ghi nhận cải tiến UX.
7. **Bundle size Vite (~992 kB):** Do `recharts` + các trang Phase 1 chung chunk; build vẫn xanh 0 lỗi TS, cân nhắc `React.lazy` ở Phase 2–3.

---

## 8. Mẫu Biên bản Thực thi Kiểm thử (Dành cho Session QA Độc lập)

| Hạng mục | Giá trị |
| --- | --- |
| Ngày chạy | `YYYY-MM-DD HH:MM (+07:00)` |
| Commit / Branch | `bb41083` (`main`) |
| Người / Agent thực thi | `<tên QA>` |
| Chế độ chạy | `Spawned SQLite` / `--base-url <url>` (`sqlite` / `postgres`) |
| Lệnh thực thi | `python3 tests/phase1/run_all.py ...` |
| Tổng kết Auto Phase 1 | `PASS: __ / FAIL: __ / SKIP: __` (Exit code: `__`) |
| Hồi quy Phase 0 | `PASS: __ / FAIL: __ / SKIP: __` (Exit code: `__`) |
| File JSON summary | `/tmp/cafe_phase1_test_report.json` |
| Tổng kết Manual UI | `PASS: __ / FAIL: __ / BLOCKED: __` |
| Kết luận nghiệm thu | `☐ ĐẠT (GO Phase 2)` · `☐ CHƯA ĐẠT (Cần sửa lỗi)` |
| Danh sách lỗi phát hiện | _(Ghi mã TC, HTTP status, expected vs actual, log liên quan)_ |
