# Kế hoạch Kiểm thử & Danh sách Test Cases — Phase 3
# Quản lý Kho Nguyên liệu, Động cơ Giá vốn (WAC + BOM Snapshot) & Phân hệ Nhà cung cấp + Công nợ

> **Mã tài liệu:** `QA-PLAN-P3-v1.0`  
> **Phạm vi:** Phase 3 — Kho Nguyên liệu, Công thức (BOM), Động cơ Giá vốn Bình quân Gia quyền (WAC) & COGS Snapshot bất biến, Nhà cung cấp (VietQR), Phiếu nhập hàng (PO) & Công nợ, Xuất hủy (`waste_out`), Kiểm kho (`KK-YYYYMMDD-01`), Cảnh báo tồn thấp/tồn âm & lô sắp hết hạn (14 ngày)  
> **Commit nền tảng:** `7d23476` (`main`)  
> **Tài liệu tham chiếu:** [PHASE_3_SUMMARY.md](../PHASE_3_SUMMARY.md) · [PHASE_2_TEST_PLAN.md](PHASE_2_TEST_PLAN.md) · [CAFE_MANAGEMENT_PLAN.md](../CAFE_MANAGEMENT_PLAN.md)  
> **Bộ test tự động đi kèm:** [tests/phase3/README.md](../../tests/phase3/README.md)  
> **Trạng thái thực thi:** Thiết kế hoàn tất (chưa chạy nghiệm thu final; đã qua `py_compile`, AST check `assert_true` và `--static-only`)

---

## 1. Thông tin Chung, Mục tiêu & Phạm vi

### 1.1. Mục tiêu Kiểm thử
1. Xác minh độc lập (black-box qua HTTP API, kiểm tra raw SQLite cô lập và kiểm tra tĩnh DDL migration) toàn bộ hợp đồng nghiệp vụ, số học lai (`INTEGER`↔`BIGINT` vs `REAL`↔`DOUBLE PRECISION`), RBAC và bảo mật của **Phase 3**.
2. Kiểm chứng **chính xác tuyệt đối động cơ WAC** ở cả 2 nhánh: (a) `old_stock > 0`: bình quân gia quyền giữ 4 chữ số thập phân; (b) `old_stock <= 0` (`== 0` hoặc `< 0`): reset WAC về `incoming_unit_cost` mới.
3. Kiểm chứng **tính bất biến của `order_items.unit_cost_snapshot`**: khi nhập lô PO giá cao gấp đôi sau này, chỉ `ingredients.weighted_avg_cost` và dự toán BOM tăng, còn `unit_cost_snapshot` của hóa đơn cũ tuyệt đối không đổi.
4. Xác minh nguyên tắc vận hành F&B thực tế: **cho phép tồn kho âm khi bán POS** (không chặn `400`), gắn cờ đỏ `is_negative_stock` trong `/api/inventory/alerts` và hoàn tiền hỗ trợ tùy chọn `restore_inventory` (mặc định `false`).
5. Đảm bảo **chống trùng lặp/race condition** khi nhận cùng 1 PO (`receive`) hoặc bán song song cùng 1 nguyên liệu (`BEGIN IMMEDIATE` trên SQLite; advisory lock order PostgreSQL `71001 < 71002 < 71003 < 71004 < row locks`).
6. Đảm bảo **tương thích ngược** với Phase 0–2 (món chưa gắn BOM giữ `unit_cost_snapshot = 0`, kiểm tra số lượng migration dùng `>= 5`, `audit_logs` đọc từ trường `details_json`).

### 1.2. Trong Phạm vi (Phase 3)
- **Database Migration:** `20261227000004_phase3_inventory_suppliers.sql` (10 bảng mới, 2 partial unique index trên `recipes`, 26 chỉ mục thường, giữ nguyên 4 file migration cũ).
- **Seed dữ liệu mẫu (`SEED_DEMO_DATA=true`):** 3 NCC VietQR (`NCC-001`..`NCC-003`), 12 nguyên liệu thiết yếu, liên kết `supplier_ingredients`, BOM 6 món chủ lực (`CF02`, `CF03`, `ES01` + override `Double`, `ES04`, `TR01`, `MC01`).
- **Suppliers & Purchase Orders APIs:** `/api/suppliers*`, `/api/suppliers/payables-summary`, `/api/purchase-orders*`, `/receive`, `/cancel`, `/payments`.
- **Inventory, Waste, Stocktakes & Alerts APIs:** `/api/ingredients*`, `/api/inventory/waste`, `/api/inventory/transactions`, `/api/inventory/alerts`, `/api/stocktakes*`.
- **Recipes (BOM) & Cost Analysis APIs:** `/api/products/{id}/recipes`, `/api/recipes/cost-analysis`.
- **Tích hợp POS & Dashboard:** trừ kho/snapshot lúc thanh toán, hoàn tiền `restore_inventory`, KPI Phase 3 trên `GET /api/dashboard/overview`.
- **Frontend (React 19 + TypeScript + Tailwind CSS v4):** `/inventory` (4 tab), `/suppliers` (2 tab + VietQR), `RecipeBomModal` trong `/menu`, COGS Snapshot & checkbox `restore_inventory` trong `/orders`, banner cảnh báo kho/công nợ trên `/`.

### 1.3. Ngoài Phạm vi (Ranh giới Phase 4–5)
- CRM, khách hàng, tích điểm, Voucher / Happy Hour → **Phase 4**.
- Sổ quỹ đa tài khoản tự động hạch toán dòng tiền từ `supplier_payments.fund_source`, OPEX, P&L, nhân sự/chấm công → **Phase 5**.

---

## 2. Chiến lược Kiểm thử & Cô lập Dữ liệu

| Lớp kiểm thử | Phương pháp & Công cụ | Mục tiêu chính |
| --- | --- | --- |
| **1. Static Migration Parity** | Python 3 stdlib phân tích DDL `backend/migrations/{sqlite,postgres}/` | `>= 5` file migration, giữ nguyên 4 file cũ, 10 bảng mới, số học lai `INTEGER`↔`BIGINT` & `REAL`↔`DOUBLE PRECISION`, 2 partial unique index `recipes`, 26 index thường |
| **2. Seed & Bootstrap (`Spawned`)** | API + raw SQLite trên DB tạm `/tmp/cafe_p3_qa_*` | Đủ 3 NCC VietQR, 12 NL, `supplier_ingredients`, BOM 6 món + override `ES01 Double`, restart idempotent, `SEED_DEMO_DATA=false` tạo 10 bảng nhưng 0 dữ liệu seed |
| **3. Black-Box HTTP API & RBAC** | `urllib.request` zero-dependency kiểm thử cả 4 vai trò + unauth | Hợp đồng HTTP status, CRUD, chuẩn hóa UPPERCASE/STK, tìm kiếm tiếng Việt, validation biên & lỗi `400`/`404`/`409` |
| **4. Financial Math (WAC / BOM / Payables)** | Kiểm thử độc lập bằng dữ liệu QA tạo mới (giá tròn, ranh giới `35.0%` vs `35.1%`) | WAC 2 nhánh (`old_stock > 0` & `<= 0`), snapshot bất biến sau PO giá gấp đôi, `unpaid → partial → paid`, quá hạn, `waste_out`, `stocktake_adjust`, `theoretical_vs_actual` |
| **5. Concurrency & Raw SQLite Constraints** | `ThreadPoolExecutor` + bản sao SQLite tạm (`sqlite3.backup`) | Receive song song 1 PO (`[200, 400]`), 4 đơn POS song song cùng 1 NL, kiểm thực 2 partial unique index `recipes` & `FK RESTRICT` |
| **6. Frontend Build & Manual UI / Docker PG** | `npm run build` + trình duyệt + PostgreSQL thật | 4 tab `/inventory`, VietQR trả nợ NCC trên `/suppliers`, `RecipeBomModal` trên `/menu`, `/orders`, banner `/`, responsive & advisory lock order `71001 < 71002 < 71003 < 71004` |

### Nguyên tắc Cô lập Dữ liệu
- **TUYỆT ĐỐI KHÔNG** chạm `backend/data/dashboard.db`. Runner `tests/phase3/run_all.py` tạo thư mục tạm `/tmp/cafe_p3_qa_<random>/`, chạy backend cổng mặc định **`18086`**, gọi `guard_not_dev_db()` trên mọi đường dẫn DB và đối chiếu `(size, mtime_ns)` của `backend/data/dashboard.db` trước/sau khi chạy.
- Các test nghiệp vụ PO, WAC, BOM, snapshot, waste, stocktake đều tạo NCC/nguyên liệu/sản phẩm QA riêng (gắn `run_id`) để không làm nhiễu dữ liệu seed mẫu.
- `TC-P3-067` (kiểm tra partial unique index & FK RESTRICT) dùng `src.backup(dst)` tạo bản sao SQLite tạm riêng rồi xóa ngay trong `finally`.
- `TC-P3-016` (`SEED_DEMO_DATA=false`) tự khởi động 1 instance phụ cô lập ở cổng phụ từ `18087` và dọn sạch sau khi kiểm tra.

---

## 3. Ma trận Phân quyền RBAC Phase 3

| Nhóm / Endpoint | Unauth | `barista` | `cashier` | `manager` | `admin` |
| --- | :---: | :---: | :---: | :---: | :---: |
| `GET/POST /api/suppliers`, `GET/PUT/PATCH /api/suppliers/{id}`, `PUT /ingredients`, `GET /payables-summary` | `401` | **`403`** | **`403`** | `200`/`201` | `200`/`201` |
| `GET/POST /api/purchase-orders`, `GET /{id}`, `POST /receive`, `/cancel`, `/payments` | `401` | **`403`** | **`403`** | `200`/`201` | `200`/`201` |
| `GET /api/ingredients`, `GET /api/ingredients/{id}`, `GET /api/inventory/alerts` | `401` | `200` | `200` | `200` | `200` |
| `POST /api/ingredients`, `PUT/PATCH /api/ingredients/{id}` | `401` | **`403`** | **`403`** | `200`/`201` | `200`/`201` |
| `POST /api/inventory/waste`, `GET /api/inventory/transactions` | `401` | **`403`** | **`403`** | `200`/`201` | `200`/`201` |
| `GET/POST /api/stocktakes`, `GET /api/stocktakes/{id}` | `401` | **`403`** | **`403`** | `200`/`201` | `200`/`201` |
| `GET /api/products/{id}/recipes` | `401` | `200` | `200` | `200` | `200` |
| `PUT /api/products/{id}/recipes`, `GET /api/recipes/cost-analysis` | `401` | **`403`** | **`403`** | `200` | `200` |
| `GET /api/dashboard/overview` (3 trường Phase 3: `low_stock_count`, `expiring_batches_count`, `unpaid_payables_total`) | `401` | `null` | `null` | Số thật | Số thật |

---

## 4. Danh sách Test Cases Chi tiết (`TC-P3-001` → `TC-P3-096`)

> **Thống kê:** Tổng **96 test cases** — **76 Tự động** (`10 Auto (Static)` + `4 Auto (Spawned)` + `62 Auto` HTTP/Concurrency) và **20 Thủ công / Build / Docker PG** (`Manual UI`).

### Nhóm 1: Migration Parity SQLite ↔ PostgreSQL (`TC-P3-001` – `TC-P3-010`)

| ID | Tiêu đề | Điều kiện / Bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P3-001` | Đồng bộ `>= 5` file migration & giữ nguyên 4 file cũ | So sánh `backend/migrations/{sqlite,postgres}/` | Cùng danh sách `.sql`, đủ 5 file bắt buộc (`len >= 5`, tương thích tương lai Phase 4–6); cấu trúc `init`/`phase0`/`phase1`/`phase2` nguyên vẹn | P0 | Auto (Static) |
| `TC-P3-002` | Đủ 10 bảng mới Phase 3 theo đúng thứ tự | Parse `20261227000004_phase3_inventory_suppliers.sql` | Đúng 10 bảng: `suppliers`, `ingredients`, `supplier_ingredients`, `recipes`, `purchase_orders`, `purchase_order_items`, `supplier_payments`, `inventory_transactions`, `stocktakes`, `stocktake_items` | P0 | Auto (Static) |
| `TC-P3-003` | Parity tên/thứ tự cột, `TIMESTAMPTZ` & `INTEGER` thường | Đối chiếu từng cột 2 driver | 100% cùng tên & thứ tự; mọi timestamp là `TEXT`↔`TIMESTAMPTZ`; `payment_term_days`, `lead_time_days` là `INTEGER` | P0 | Auto (Static) |
| `TC-P3-004` | Số học lai tiền tổng & định lượng/WAC | Kiểm tra 2 nhóm cột số | Tiền tổng (`last_purchase_price`, `last_unit_price`, `subtotal`, `discount_amount`, `vat_amount`, `total_amount`, `paid_amount`, `unit_price`, `line_total`, `amount`, `total_cost`, `total_variance_value`, `variance_value`) là `INTEGER`↔`BIGINT`; định lượng & WAC (`conversion_factor`, `current_stock`, `min_stock`, `weighted_avg_cost`, `quantity_required`, `quantity_in_purchase_unit`, `conversion_factor_snapshot`, `base_quantity`, `quantity_delta`, `stock_after`, `unit_cost_at_tx`, `theoretical_stock`, `actual_stock`, `variance_qty`, `unit_cost_snapshot`) là `REAL`↔`DOUBLE PRECISION` | P0 | Auto (Static) |
| `TC-P3-005` | Parity `PRIMARY KEY` & `UNIQUE` | Parse PK/UNIQUE | 9 bảng đơn `id PK`, `supplier_ingredients` composite `PK (supplier_id, ingredient_id)`; UNIQUE cho `suppliers.code`, `ingredients.sku`, `purchase_orders.po_number`, `stocktakes.stocktake_code` | P0 | Auto (Static) |
| `TC-P3-006` | Parity toàn bộ `CHECK` & cho phép tồn âm | Đối chiếu mệnh đề `CHECK` | Đủ 26 ràng buộc `CHECK` (status, payment_status, tx_type, reference_type, fund_source, `> 0` / `>= 0`); `ingredients.current_stock` **không** có CHECK chặn âm | P0 | Auto (Static) |
| `TC-P3-007` | Parity toàn bộ 18 ràng buộc `FOREIGN KEY` | Đối chiếu `REFERENCES ... ON DELETE ...` | Khớp 18 FK (`CASCADE` / `RESTRICT` / `SET NULL`) giữa 2 driver | P0 | Auto (Static) |
| `TC-P3-008` | Parity 2 partial unique index của `recipes` | Parse `CREATE UNIQUE INDEX ... WHERE` | Khớp chính xác `idx_recipes_prod_var_ing` (`WHERE variant_id IS NOT NULL`) & `idx_recipes_prod_default_ing` (`WHERE variant_id IS NULL`) | P0 | Auto (Static) |
| `TC-P3-009` | Parity toàn bộ 26 chỉ mục thường Phase 3 | Parse `CREATE INDEX` | 26 index trùng khớp 100% giữa SQLite & PostgreSQL | P0 | Auto (Static) |
| `TC-P3-010` | Parity date/boolean & an toàn DDL | Kiểm tra `due_date`/`expiry_date`, `is_active`, từ khóa phá hủy | `due_date`/`expiry_date` là `TEXT`; `is_active` là `INTEGER IN (0,1)`↔`BOOLEAN DEFAULT TRUE`; không chứa `DROP TABLE`/`DROP COLUMN`/`TRUNCATE`/`DELETE FROM`/`ALTER TABLE` | P1 | Auto (Static) |

### Nhóm 2: Seed & Bootstrap (`TC-P3-011` – `TC-P3-016`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P3-011` | Seed 3 NCC mẫu VietQR | `GET /api/suppliers` | Đủ `NCC-001` (15d), `NCC-002` (7d), `NCC-003` (30d), đủ `bank_bin`/`bank_account_no`/`bank_account_name` HOA, `is_active=true` | P0 | Auto |
| `TC-P3-012` | Seed 12 nguyên liệu thiết yếu | `GET /api/ingredients` | Đủ 12 SKU (`NL-CAFE-ROBUSTA`..`NL-ONG-HUT`), `conversion_factor > 0`, `weighted_avg_cost > 0`, tồn đầu `> min_stock` | P0 | Auto |
| `TC-P3-013` | Seed `supplier_ingredients` đủ 3 NCC | `GET /api/suppliers/{id}` cho 3 NCC | `NCC-001` ≥ 2, `NCC-002` ≥ 7, `NCC-003` ≥ 3 (tổng ≥ 12 liên kết có `last_unit_price > 0`) | P0 | Auto |
| `TC-P3-014` | Seed BOM 6 món chủ lực & override `ES01 Double` | `GET /api/products/{id}/recipes` | 6 món (`CF02`, `CF03`, `ES01`, `ES04`, `TR01`, `MC01`) có BOM mặc định & `estimated_cogs > 0`; `ES01 Double` `uses_fallback=false`, `30g` Arabica | P0 | Auto |
| `TC-P3-015` | Restart idempotent | So sánh số lượng 4 bảng trước/sau `backend.restart()` | Không nhân đôi hay mất NCC, nguyên liệu, `supplier_ingredients`, `recipes` | P0 | Auto (Spawned) |
| `TC-P3-016` | `SEED_DEMO_DATA=false` không seed | Spawn backend phụ không seed, mở raw SQLite read-only | Đủ 10 bảng Phase 3 nhưng 0 dòng dữ liệu ở cả 10 bảng & `users == 0` | P0 | Auto (Spawned) |

### Nhóm 3: Suppliers & Bảng giá NCC (`TC-P3-017` – `TC-P3-026`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P3-017` | RBAC `/api/suppliers*` | Gọi không token, `cashier`, `barista` trên 7 endpoint | Unauth → `401`; `cashier`/`barista` → `403` | P0 | Auto |
| `TC-P3-018` | Tạo NCC & chuẩn hóa VietQR | `POST /api/suppliers` mã thường, tên TK thường, STK có dấu cách | `201`; `code` UPPERCASE, `bank_account_no` bỏ dấu cách, `bank_account_name` UPPERCASE | P0 | Auto |
| `TC-P3-019` | Validation tạo NCC | Trống `code`, trống `name`, `payment_term_days=-1` | `400 Bad Request` kèm JSON lỗi tiếng Việt | P1 | Auto |
| `TC-P3-020` | Trùng `code` NCC khác hoa/thường | `POST /api/suppliers` cùng mã viết thường | `409 Conflict` | P0 | Auto |
| `TC-P3-021` | `manager` tạo/sửa NCC, trùng `code` & ID lạ | `POST`, `PATCH`, `PUT` với `manager` | `201`/`200` (chuẩn hóa lại STK/tên TK); trùng mã → `409`; ID lạ → `404` | P0 | Auto |
| `TC-P3-022` | Tìm kiếm tiếng Việt & lọc `is_active` | `?search=sữa`, `?search=đà lạt`, `?is_active=maybe` | Khớp không phân biệt hoa/thường tiếng Việt; bool sai → `400` | P1 | Auto |
| `TC-P3-023` | Chi tiết NCC mới & `404` | `GET /api/suppliers/{id}` & UUID lạ | KPI công nợ = `0`, `ingredients=[]`; UUID lạ → `404` | P1 | Auto |
| `TC-P3-024` | `PUT /api/suppliers/{id}/ingredients` | Gán 2 NL rồi thay thế còn 1 NL giá mới | Cập nhật/thay thế chính xác `last_unit_price` & `lead_time_days` | P0 | Auto |
| `TC-P3-025` | Validation bảng giá NCC | Giá âm, lead time âm, `ingredient_id` lạ | `400 Bad Request` | P1 | Auto |
| `TC-P3-026` | Ngưng hoạt động NCC & lọc `?is_active` | `PATCH is_active=false`, lọc `false` vs `true` | Chỉ hiện ở nhóm tương ứng | P1 | Auto |

### Nhóm 4: Purchase Orders, WAC Engine & Payables (`TC-P3-027` – `TC-P3-042`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P3-027` | RBAC `/api/purchase-orders*` | Unauth, `cashier`, `barista` trên 6 endpoint | Unauth → `401`; `cashier`/`barista` → `403` | P0 | Auto |
| `TC-P3-028` | Tạo PO `draft` (`PN-YYYYMMDD-0001` tuần tự) | Tạo 2 PO có discount/VAT/batch/expiry | Đúng prefix `PN-YYYYMMDD-`, tăng `+1`, `base_quantity = qty * factor`, tổng tiền & `remaining_amount` chính xác | P0 | Auto |
| `TC-P3-029` | Validation tạo PO | `items=[]`, âm, discount > subtotal, sai `supplier_id`/`ingredient_id`/định dạng ngày | `400 Bad Request` | P1 | Auto |
| `TC-P3-030` | Hủy PO `draft` thành `cancelled` | `POST /cancel` kèm lý do, thử hủy lại, ID lạ | `200` (`status='cancelled'`, lưu lý do); hủy lại → `400`; ID lạ → `404` | P0 | Auto |
| `TC-P3-031` | **WAC nhánh (b) `old_stock == 0`** | Receive PO lô đầu cho NL tồn `0` | Tồn `= base_qty`, WAC `= incoming_cost`, cập nhật `last_purchase_price` & `supplier_ingredients`, đặt `due_date = today + term`, ghi `purchase_in` | P0 | Auto |
| `TC-P3-032` | **WAC nhánh (a) `old_stock > 0`** | Receive lô 2 (`1.5kg @ 315k`) khi đang có `2000g @ 200₫` | `WAC = (2000*200 + 1500*315)/3500 = 249.2857₫/g`, cập nhật `last_purchase_price` & `supplier_ingredients` | P0 | Auto |
| `TC-P3-033` | **WAC nhánh (b) `old_stock < 0`** | Receive PO `1kg @ 280k` cho NL đang `-120g @ 500₫` | Tồn `= 880g`, WAC **reset về đúng `280.0₫/g`** | P0 | Auto |
| `TC-P3-034` | Receive kèm `initial_payment` (`partial`) | Đặt `due_date` quá hạn, `initial_payment=100k/300k` | `payment_status='partial'`, `paid=100k`, `remaining=200k`, `is_overdue=true`, lưu `supplier_payments` | P0 | Auto |
| `TC-P3-035` | Rollback nguyên tử khi `initial_payment` lỗi | Truyền vượt tổng/âm/method/fund sai | `400`, PO giữ `draft`, tồn kho không thay đổi | P0 | Auto |
| `TC-P3-036` | Chặn trạng thái không hợp lệ | Receive lại PO `received`, hủy PO `received`, trả PO `draft`/`cancelled` | Tất cả `400 Bad Request` | P0 | Auto |
| `TC-P3-037` | Thanh toán từng phần `unpaid → partial → paid` | Trả đợt 2 (`80k`) rồi tất toán (`120k`) | Cập nhật chính xác `paid_amount`, `remaining_amount`, `payment_status`, `is_overdue=false` | P0 | Auto |
| `TC-P3-038` | Validation thanh toán NCC | `<=0`, vượt `remaining`, sai method/fund, PO đã `paid` | Tất cả `400 Bad Request` | P0 | Auto |
| `TC-P3-039` | Đối soát `/api/suppliers/payables-summary` | Đọc khi có 1 PO quá hạn + 2 PO chưa hạn | Khớp `total_outstanding`, `total_overdue`, `total_unpaid_po_count`, `total_overdue_po_count`, `earliest_due_date` | P0 | Auto |
| `TC-P3-040` | Lọc/tìm tiếng Việt/clamp `GET /api/purchase-orders` | `status`, `search`, `page=0`, `page_size=500`, filter sai | Clamp `1`/`100`; tìm tiếng Việt đúng; filter sai → `400` | P1 | Auto |
| `TC-P3-041` | PO giá trị `0₫` (hàng tặng) | Receive PO `unit_price=0` | Tự động `payment_status='paid'` | P2 | Auto |
| `TC-P3-042` | Concurrency: receive song song 1 PO | `ThreadPoolExecutor(2)` gọi `/receive` | Đúng `[200, 400]`, tồn kho không nhân đôi | P0 | Auto |

### Nhóm 5: Recipes (BOM), Auto-Deduct, Snapshot COGS & Negative Stock (`TC-P3-043` – `TC-P3-056`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P3-043` | RBAC Recipes | Unauth, `cashier`, `barista` | `cashier`/`barista` đọc được `GET /products/{id}/recipes` (`200`), bị `403` ở `PUT` & `/cost-analysis`; unauth → `401` | P0 | Auto |
| `TC-P3-044` | Fallback & override trên `ES01` | `GET /api/products/{es01}/recipes` | `threshold_percent=35.0`, `Double` `uses_fallback=false`, biến thể khác `uses_fallback=true`, ID lạ → `404` | P1 | Auto |
| `TC-P3-045` | Ranh giới cảnh báo `high_cost_warning > 35%` | Sản phẩm giá `100k`: đặt COGS `35k` rồi `35.1k` | `35.0%` → `false`; `35.1%` → `true`; kiểm `estimated_cogs`, `gross_profit`, override Size L | P0 | Auto |
| `TC-P3-046` | Validation `PUT /api/products/{id}/recipes` | Trùng NL, `qty <= 0`, `variant_id` ngoại lai, NL lạ | Tất cả `400 Bad Request` | P1 | Auto |
| `TC-P3-047` | Bán thanh toán ngay trừ kho & snapshot | `POST /api/orders` kèm `payments` (3 ly × `20g`) | Trừ đúng `60g`, `sale_deduct`, `reference_type='order'`, `unit_cost_snapshot=2,000₫` | P0 | Auto |
| `TC-P3-048` | Đơn nháp `open` chưa trừ kho đến khi `/pay` | Tạo `open` rồi gọi `/pay` | Khi `open`: `snapshot=0`, kho giữ nguyên; sau `/pay`: trừ đúng & chốt `snapshot` | P0 | Auto |
| `TC-P3-049` | Bán biến thể override trừ đúng định lượng Size | Bán Size L QA (`45g`) & `ES01 Double` (`30g` Arabica) | Trừ đúng định lượng override thay vì default | P0 | Auto |
| `TC-P3-050` | Tương thích ngược món không có BOM | Bán sản phẩm chưa gắn công thức | `unit_cost_snapshot=0`, không sinh `sale_deduct` | P0 | Auto |
| `TC-P3-051` | **Bất biến `unit_cost_snapshot` sau PO giá gấp đôi** | Bán đơn cũ (`10k`), nhập PO giá ×2, reload đơn cũ & bán đơn mới | Đơn cũ **giữ nguyên `10,000₫`**; dự toán BOM & đơn mới dùng WAC mới (`18,621₫`) | P0 | Auto |
| `TC-P3-052` | **Cho phép tồn âm & cảnh báo đỏ** | Bán vượt tồn (`15g` bán `40g`) | Vẫn `201 Created`, tồn `-25g`, `is_negative_stock=true`, hiện trong `/api/inventory/alerts` | P0 | Auto |
| `TC-P3-053` | Hoàn tiền mặc định `restore_inventory=false` | `POST /orders/{id}/refund` không truyền flag | Tồn kho không đổi, không sinh `refund_restore` | P0 | Auto |
| `TC-P3-054` | Hoàn tiền `restore_inventory=true` | `POST /orders/{id}/refund` kèm `restore_inventory=true` | Hoàn đúng lượng đã trừ (`+60g`), ghi `refund_restore` | P0 | Auto |
| `TC-P3-055` | `GET /api/recipes/cost-analysis` | Đối chiếu `theoretical_vs_actual` | `actual_total_cost = snapshot_cogs + waste_cost + stocktake_variance_cost`, khớp `variance_amount`, `gross_profit_snapshot` | P0 | Auto |
| `TC-P3-056` | Concurrency: 4 đơn POS song song cùng 1 NL | `ThreadPoolExecutor(4)` bán 4 đơn × `25g` | `4×201`, 0 deadlock, tồn giảm đúng `-100g`, đủ 4 dòng `sale_deduct` | P0 | Auto |

### Nhóm 6: Ingredients, Waste, Stocktakes, Alerts & Raw SQLite (`TC-P3-057` – `TC-P3-068`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P3-057` | RBAC Ingredients/Waste/Transactions/Alerts/Stocktakes | Kiểm tra cả 4 vai trò + unauth | `cashier`/`barista` đọc được `/ingredients`, `/alerts`; bị `403` các route ghi, `/waste`, `/transactions`, `/stocktakes*` | P0 | Auto |
| `TC-P3-058` | CRUD nguyên liệu & tự suy WAC | Tạo (WAC=0, `last_purchase_price=80k`, factor `1000`), trùng SKU, PATCH, ID lạ | Auto WAC `= 80.0₫/ml`, `stock_in_purchase_unit`, `stock_value`, trùng SKU `409`, ID lạ `404` | P0 | Auto |
| `TC-P3-059` | Validation nguyên liệu | Trống SKU, `conversion_factor <= 0`, `min_stock`/WAC/giá âm | `400 Bad Request` | P1 | Auto |
| `TC-P3-060` | Tìm tiếng Việt & lọc nguyên liệu | `?search=hạnh nhân`, `?category=sữa hạt`, `?low_stock_only=true`, `?include_inactive=false` | Đúng từng bộ lọc | P1 | Auto |
| `TC-P3-061` | Xuất hủy `POST /api/inventory/waste` | Hủy `125ml @ 80₫/ml` | `201`, `tx_type='waste_out'`, `total_cost=10,000₫`, tồn giảm đúng | P0 | Auto |
| `TC-P3-062` | Validation xuất hủy | `quantity <= 0`, `reason` rỗng, `ingredient_id` lạ | `400` / `400` / `404` | P1 | Auto |
| `TC-P3-063` | Kiểm kho `KK-YYYYMMDD-01` tuần tự | Kiểm 3 NL (thiếu `-100`, dư `+50`, khớp `0`) + lập phiếu #2 | Tăng mã `+1`, `total_variance_value=+2,000₫`, cập nhật `current_stock=actual_stock`, dòng khớp `0` không tạo tx thừa | P0 | Auto |
| `TC-P3-064` | Validation, danh sách & chi tiết kiểm kho | `items=[]`, `actual_stock < 0`, NL lạ, GET list/detail/404 | Đúng mã lỗi & chi tiết 3 dòng | P1 | Auto |
| `TC-P3-065` | Cảnh báo hạn dùng đúng biên 14 vs 15 ngày | Nhận PO có lô `+3d`, `+14d`, `+15d` & PO `draft` `+1d` | Hiện `+3d` & `+14d`; loại trừ `+15d`, PO `draft` & NL `inactive` | P0 | Auto |
| `TC-P3-066` | `GET /api/inventory/transactions` lọc & clamp | `tx_type=waste_out`, `page=0`, `page_size=999`, `tx_type`/ngày sai | Clamp `1`/`200`; filter sai → `400` | P1 | Auto |
| `TC-P3-067` | Raw SQLite: 2 partial unique index & FK RESTRICT | Trên bản sao SQLite tạm (`PRAGMA foreign_keys = ON`) | Chặn trùng `(product_id, ingredient_id)` khi `variant_id IS NULL`, chặn trùng khi `NOT NULL`, chặn xóa NL đang nằm trong `recipes` | P0 | Auto (Spawned) |
| `TC-P3-068` | Đối soát dấu chênh lệch kiểm kho trong `cost-analysis` | So sánh `total_stocktake_variance_cost` với `SUM(stocktakes.total_variance_value)` | Đúng quy ước `total_stocktake_variance_cost == -SUM(total_variance_value)` | P1 | Auto |

### Nhóm 7: Audit Logs, Overview RBAC, Security & Regression (`TC-P3-069` – `TC-P3-076`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P3-069` | Audit `details_json` cho NCC & bảng giá | Parse `json.loads(entry.get("details_json") or "{}")` | Đủ `supplier.create`, `supplier.update`, `supplier.ingredients_update` với metadata chuẩn | P0 | Auto |
| `TC-P3-070` | Audit `details_json` cho PO & thanh toán NCC | Parse `details_json` | Đủ `purchase_order.create`, `.receive`, `.cancel`, `supplier_payment.create` | P0 | Auto |
| `TC-P3-071` | Audit `details_json` cho Kho/Waste/Stocktake/Recipes/Refund | Parse `details_json` | Đủ `ingredient.create`, `.update`, `inventory.waste`, `stocktake.create`, `recipe.update` và cả 2 trạng thái `order.refund` (`restore_inventory` `true` & `false`) | P0 | Auto |
| `TC-P3-072` | Overview KPI Phase 3 cho `admin`/`manager` | So sánh `/api/dashboard/overview` với `/alerts` & `/payables-summary` | Khớp 100% `low_stock_count`, `expiring_batches_count`, `unpaid_payables_total` | P0 | Auto |
| `TC-P3-073` | Overview ẩn KPI Phase 3 với `cashier`/`barista` | Gọi bằng `cashier` & `barista` | 3 trường Phase 3 + `today_revenue`/`current_cash_balance` đều là `null` | P0 | Auto |
| `TC-P3-074` | Quét rò rỉ bí mật trên toàn phân hệ Phase 3 | Quét 8 endpoint GET + `audit_logs` | Tuyệt đối không chứa `$argon2`, `password_hash`, `pin_hash` | P0 | Auto |
| `TC-P3-075` | Hồi quy nhanh Phase 1/2 | `/menu/pos`, `/kds/queue`, `/cash-ledger`, `/sales-summary` | Tất cả `200`, `current_balance` khớp nhau | P0 | Auto |
| `TC-P3-076` | Bền vững dữ liệu sau `backend.restart()` | So sánh NCC, NL (`stock`, `wac`), tổng công nợ, stocktake, `snapshot_cogs` | Khớp 100% trước và sau restart | P0 | Auto (Spawned) |

### Nhóm 8: Frontend Build, Manual UI & PostgreSQL Runtime Checklist (`TC-P3-077` – `TC-P3-096`)

| ID | Nhóm | Tiêu đề | Các bước thực hiện | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P3-077` | FE Build | Type-check & production build | `cd frontend && npm run build` | `tsc -b` 0 lỗi, `vite build` thành công | P0 | Manual UI |
| `TC-P3-078` | UI Nav | Mở khóa route `/inventory` & `/suppliers` | Đăng nhập `admin`/`manager`/`cashier`/`barista` | Chỉ `admin`/`manager` thấy đầy đủ; mục Phase 4–5 (`/roadmap/crm`, `/roadmap/finance`) giữ nguyên | P0 | Manual UI |
| `TC-P3-079` | UI Inventory | Tab 1: **Tồn kho & Cảnh báo** | Lọc tồn thấp, tìm tiếng Việt, tạo/sửa nguyên liệu, xem badge `Tồn âm` & cảnh báo lô hết hạn 14 ngày | Hiển thị đúng đơn vị quy đổi, giá trị tồn, cảnh báo đỏ/vàng rõ ràng | P0 | Manual UI |
| `TC-P3-080` | UI Inventory | Tab 1: Modal **Xuất hủy / Hao hụt** | Chọn NL, nhập SL & lý do, bấm xác nhận | Trừ tồn tức thì, hiển thị chi phí hao hụt VNĐ | P0 | Manual UI |
| `TC-P3-081` | UI Inventory | Tab 2: **Phiếu Nhập hàng (PO)** — tạo `draft` | Lập PO nhiều dòng, có lô & hạn dùng | Sinh mã `PN-YYYYMMDD-xxxx`, tự nhân `base_quantity` và tổng tiền | P0 | Manual UI |
| `TC-P3-082` | UI Inventory | Tab 2: **Nhập kho (`receive`)** + `initial_payment` | Chọn `Chuyển khoản (VietQR)` ở `initial_payment`, xác nhận nhập | Hiện ảnh **VietQR NCC**, cộng tồn, tính lại WAC & cập nhật bảng giá | P0 | Manual UI |
| `TC-P3-083` | UI Inventory | Tab 2: Hủy PO `draft` & khóa nút hủy trên `received` | Thao tác trên cả 2 trạng thái | Hủy `draft` thành công; PO `received` không cho hủy lại | P1 | Manual UI |
| `TC-P3-084` | UI Inventory | Tab 3: **Kiểm kho (Stocktake)** | Lập phiếu kiểm kho có dòng thiếu, dư & khớp | Sinh mã `KK-YYYYMMDD-xx`, tự tính `variance_qty`/`variance_value` & cập nhật tồn | P0 | Manual UI |
| `TC-P3-085` | UI Inventory | Tab 4: **Lịch sử & Giá vốn BOM** | Lọc loại GD (`purchase_in`/`sale_deduct`/`waste_out`/`stocktake_adjust`), xem bảng `theoretical_vs_actual` & bấm `Công thức` | Dữ liệu khớp chính xác; badge cảnh báo `> 35%` nổi bật | P0 | Manual UI |
| `TC-P3-086` | UI Suppliers | Tab **Công nợ & Thanh toán NCC** + VietQR động | Mở modal trả nợ trên PO chưa tất toán, chọn `Chuyển khoản (VietQR)` | Hiện mã **VietQR trả nợ NCC** đúng ngân hàng, STK, số tiền đợt trả & nội dung `TT PN-xxxx` | P0 | Manual UI |
| `TC-P3-087` | UI Suppliers | Trả nợ vượt số còn nợ trên UI | Nhập lớn hơn `remaining_amount` | Chặn/hiển thị thông báo lỗi tiếng Việt rõ ràng | P1 | Manual UI |
| `TC-P3-088` | UI Suppliers | Tab **Danh sách Nhà cung cấp** CRUD + VietQR | Tạo NCC mới có ngân hàng, sửa STK/tên TK | Tên TK tự chuẩn hóa UPPERCASE, STK bỏ dấu cách, icon VietQR hiện đúng | P0 | Manual UI |
| `TC-P3-089` | UI Suppliers | Modal **Bảng giá nguyên liệu theo NCC** | Thêm/sửa giá & lead time, lưu | Danh sách đồng bộ lại ngay | P0 | Manual UI |
| `TC-P3-090` | UI Menu | **`RecipeBomModal`** trong `/menu` | Bấm `Công thức` trên món, thêm/sửa dòng mặc định & theo Size, đẩy Food Cost `> 35%` | Tự cập nhật Giá vốn định mức, Lãi gộp, Food Cost % & badge cảnh báo `> 35%` | P0 | Manual UI |
| `TC-P3-091` | UI Orders | Thẻ **Snapshot Giá vốn (COGS lúc bán)** trên `/orders` | Mở chi tiết hóa đơn đã bán bằng `admin` vs `cashier` | `admin`/`manager` thấy tổng COGS bất biến; `cashier` không thấy | P0 | Manual UI |
| `TC-P3-092` | UI Orders | Checkbox **`Hoàn lại nguyên liệu đã trừ vào kho`** khi hoàn tiền | Hoàn 1 đơn tích chọn & 1 đơn bỏ chọn | Nhãn rõ ràng; đúng hành vi trên `/inventory` tab lịch sử | P0 | Manual UI |
| `TC-P3-093` | UI Overview | Banner cảnh báo kho & công nợ trên `/` | Đăng nhập `admin`/`manager` vs `cashier`/`barista`, bấm `Mở Kho` / `Trả nợ NCC` | Banner hiện đúng số lượng/tổng nợ & điều hướng đúng sang `/inventory` & `/suppliers`; ẩn với `cashier`/`barista` | P0 | Manual UI |
| `TC-P3-094` | UI RBAC | Truy cập trực tiếp `/inventory` bằng `cashier`/`barista` | Mở URL & kiểm tra tab | Chỉ thấy tab **Tồn kho & Cảnh báo** (read-only), ẩn nút thêm/sửa/PO/kiểm kho/lịch sử | P1 | Manual UI |
| `TC-P3-095` | UI Mobile | Responsive tablet/mobile (`768×1024`, `390×844`) | Mở `/inventory`, `/suppliers`, `RecipeBomModal` | Bảng cuộn ngang gọn, modal thao tác được không vỡ layout | P1 | Manual UI |
| `TC-P3-096` | Docker PG | **Runtime test trên PostgreSQL thật** | `docker compose up --build` + `python3 -B tests/phase3/run_all.py --base-url http://127.0.0.1:8080` | Pass toàn bộ HTTP/Static parity; xác minh `DOUBLE PRECISION` vs `BIGINT`, 2 partial unique index `recipes`, và advisory lock order `71001 < 71002 < 71003 < 71004` | P1 | Manual UI |

---

## 5. Bảng Ánh xạ Test Case ↔ Bộ Test Tự động (`tests/phase3/`)

| File script | Phạm vi Test Cases | Số TC |
| --- | --- | :---: |
| [test_01_migration_parity.py](../../tests/phase3/test_01_migration_parity.py) | `TC-P3-001` – `TC-P3-010` (Static SQLite ↔ PostgreSQL) | 10 |
| [test_02_seed_and_bootstrap.py](../../tests/phase3/test_02_seed_and_bootstrap.py) | `TC-P3-011` – `TC-P3-016` (Seed, restart idempotent, `SEED_DEMO_DATA=false`) | 6 |
| [test_03_suppliers_and_pricelist.py](../../tests/phase3/test_03_suppliers_and_pricelist.py) | `TC-P3-017` – `TC-P3-026` (Suppliers CRUD, VietQR norm, bảng giá) | 10 |
| [test_04_purchase_orders_wac_payables.py](../../tests/phase3/test_04_purchase_orders_wac_payables.py) | `TC-P3-027` – `TC-P3-042` (PO, WAC 2 nhánh, payables, race receive) | 16 |
| [test_05_recipes_bom_cogs_pos.py](../../tests/phase3/test_05_recipes_bom_cogs_pos.py) | `TC-P3-043` – `TC-P3-056` (BOM, COGS snapshot, tồn âm, refund, race POS) | 14 |
| [test_06_ingredients_waste_stocktakes_alerts.py](../../tests/phase3/test_06_ingredients_waste_stocktakes_alerts.py) | `TC-P3-057` – `TC-P3-068` (Ingredients, waste, stocktake, alerts, SQLite constraints) | 12 |
| [test_07_audit_rbac_overview_regression.py](../../tests/phase3/test_07_audit_rbac_overview_regression.py) | `TC-P3-069` – `TC-P3-076` (Audit `details_json`, Overview RBAC, leak scan, restart) | 8 |
| **Tổng tự động** | `TC-P3-001` – `TC-P3-076` | **76** |
| Thủ công / UI / Build / Docker PG | `TC-P3-077` – `TC-P3-096` | **20** |
| **Tổng cộng** | `TC-P3-001` – `TC-P3-096` | **96** |

---

## 6. Tiêu chí Nghiệm thu Phase 3 (Exit Criteria) & Lệnh Chạy cho QA

### 6.1. Exit Criteria
- **100%** test case mức `P0` ở cả nhóm tự động (`TC-P3-001` → `TC-P3-076`) và `Manual UI` (`TC-P3-077` → `TC-P3-093`) đạt **PASS**.
- `python3 -B tests/phase3/run_all.py` trả exit code `0`, không lỗi `500`, không rò rỉ `$argon2`/`password_hash`/`pin_hash`.
- `backend/data/dashboard.db` nguyên vẹn 100% trước và sau kiểm thử.
- Không còn bug Severity Critical/High đang mở.
- (Lưu ý hồi quy Phase 2: `TC-P2-001` cần dùng `>= 4` thay vì `== 4` ở nhánh test cũ khi đã có migration Phase 3 — không sửa trong scope Phase 3 test suite.)

### 6.2. Lệnh Chạy Nghiệm thu
```bash
# Kiểm tra tĩnh SQLite ↔ PostgreSQL parity (10 TCs, không cần backend/Cargo)
python3 -B tests/phase3/run_all.py --static-only

# Chạy full 76 test tự động trên SQLite tạm cô lập (mặc định port 18086)
python3 -B tests/phase3/run_all.py

# Chạy trên server PostgreSQL thật / staging
python3 -B tests/phase3/run_all.py --base-url http://127.0.0.1:8080
```
