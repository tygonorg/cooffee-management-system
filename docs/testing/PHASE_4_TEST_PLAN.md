# Kế hoạch Kiểm thử & Danh sách Test Cases — Phase 4
# Khách hàng (CRM), Tích điểm & Hạng thành viên (Loyalty) & Khuyến mãi (Voucher, Happy Hour, Combo)

> **Mã tài liệu:** `QA-PLAN-P4-v1.0`  
> **Phạm vi:** Phase 4 — Hồ sơ khách hàng & tra cứu nhanh SĐT (`/api/customers*`), điều chỉnh điểm thủ công, hệ thống khuyến mãi 3 loại (`voucher`, `happy_hour`, `combo`) kèm engine đánh giá `/api/promotions/evaluate`, tích hợp nguyên tử vào POS Checkout / Hoàn tiền đảo điểm, cấu hình chính sách tích điểm & nâng hạng trên `/settings`  
> **Commit nền tảng:** `9f7424a` (`main`)  
> **Tài liệu tham chiếu:** [PHASE_4_SUMMARY.md](../PHASE_4_SUMMARY.md) · [PHASE_3_TEST_PLAN.md](PHASE_3_TEST_PLAN.md) · [CAFE_MANAGEMENT_PLAN.md](../CAFE_MANAGEMENT_PLAN.md)  
> **Bộ test tự động đi kèm:** [tests/phase4/README.md](../../tests/phase4/README.md)  
> **Trạng thái thực thi:** Thiết kế hoàn tất (chưa chạy nghiệm thu final; đã qua `py_compile`, AST check `assert_true` và `--static-only`)

---

## 1. Thông tin Chung, Mục tiêu & Phạm vi

### 1.1. Mục tiêu Kiểm thử
1. Xác minh độc lập (black-box qua HTTP API, kiểm tra raw SQLite cô lập và kiểm tra tĩnh DDL migration) toàn bộ hợp đồng nghiệp vụ, số nguyên tiền/điểm (`INTEGER`↔`BIGINT`), RBAC và bảo mật của **Phase 4**.
2. Kiểm chứng **độ chính xác từng đồng VNĐ** khi kết hợp đồng thời giảm giá thủ công (`discount_amount`), khuyến mãi (`promotion_discount_amount`), đổi điểm (`points_discount_amount`), trần `total_discount = min(subtotal, ...)` và thuế VAT.
3. Kiểm chứng **tính nguyên tử (atomic) & concurrency**:
   - Đổi điểm vượt `points_balance`, đổi điểm không gắn `customer_id`, gắn khách bị khóa → chặn `400`.
   - Voucher `usage_limit=1` dưới tải đồng thời 4 luồng (`ThreadPoolExecutor(4)`): đúng 1 thành công (`201`), 3 từ chối (`400`), `usage_count == 1`.
   - Đổi toàn bộ điểm dưới tải đồng thời 3 luồng (`ThreadPoolExecutor(3)`): đúng 1 thành công (`201`), 2 từ chối (`400`), `points_balance >= 0`.
4. Kiểm chứng vòng đời **tích điểm → nâng hạng → hoàn tiền đảo điểm**: `member → silver → gold`, `refund_restore` trước `refund_clawback`, clawback cap không bao giờ làm âm `points_balance`, giảm `total_spent` (clamp `>= 0`) và tính lại `tier`.
5. Đảm bảo **tương thích ngược tuyệt đối** với Phase 0–3:
   - `PUT /api/settings` không gửi `loyalty_*` trả `200` và giữ nguyên giá trị cũ.
   - `POST /api/orders` không gửi field Phase 4 trả `201` với 7 cột mở rộng mặc định `null`/`0`.
   - Số lượng migration kiểm tra `>= 6`, `audit_logs` đọc từ trường `details_json`, sau `backend.restart()` dùng `ctx.tokens.clear()`.

### 1.2. Trong Phạm vi (Phase 4)
- **Database Migration:** `20261227000005_phase4_crm_loyalty_promotions.sql` (3 bảng mới `customers`, `loyalty_transactions`, `promotions`; mở rộng 7 cột + 2 index trên `orders`; mở rộng 4 cột `loyalty_*` trên `store_settings`; giữ nguyên 5 file migration cũ).
- **Seed dữ liệu mẫu (`SEED_DEMO_DATA=true`):** 4 khách hàng mẫu (`0909000001`..`0909000004`, đủ `gold`/`silver`/`member`), 3 khuyến mãi (`CHAOBAN15`, Happy Hour `14:00–17:00`, Combo `CF02` + `BK01`).
- **Customers & Loyalty APIs:** `/api/customers`, `/api/customers/lookup`, `/api/customers/{id}`, `/api/customers/{id}/adjust-points`.
- **Promotions APIs:** `/api/promotions`, `/api/promotions/{id}`, `/api/promotions/evaluate`.
- **Tích hợp POS & Settings:** `POST /api/orders`, `PUT /api/orders/{id}`, `POST /api/orders/{id}/pay`, `POST /api/orders/{id}/refund`, `PUT /api/settings`.
- **Frontend (React 19 + TypeScript + Tailwind CSS v4):** `/crm` (2 tab `Khách hàng & Tích điểm` + `Khuyến mãi`), tích hợp POS (`/pos`), `ThermalReceipt` (80mm/58mm), `/settings`.

### 1.3. Ngoài Phạm vi (Ranh giới Phase 5)
- Sổ quỹ đa tài khoản, chi phí OPEX, báo cáo P&L, điểm hòa vốn, nhân sự/chấm công → **Phase 5**.

---

## 2. Chiến lược Kiểm thử & Cô lập Dữ liệu

| Lớp kiểm thử | Phương pháp & Công cụ | Mục tiêu chính |
| --- | --- | --- |
| **1. Static Migration Parity** | Python 3 stdlib phân tích DDL `backend/migrations/{sqlite,postgres}/` | `>= 6` file migration, giữ nguyên 5 file cũ, 3 bảng mới, 7 cột `orders`, 4 cột `store_settings`, `INTEGER`↔`BIGINT`, CHECK/FK/UNIQUE/INDEX, an toàn DDL |
| **2. Seed & Bootstrap (`Spawned`)** | API + raw SQLite trên DB tạm `/tmp/cafe_p4_qa_*` | 4 khách mẫu, 3 KM mẫu, default `loyalty_*`, raw SQLite constraints (`UNIQUE`, `CHECK >= 0`, `FK RESTRICT`), restart idempotent, `SEED_DEMO_DATA=false` |
| **3. Black-Box HTTP API & RBAC** | `urllib.request` zero-dependency kiểm thử cả 4 vai trò + unauth | CRUD Customers/Promotions, chuẩn hóa SĐT/mã voucher, lookup, tìm kiếm Unicode tiếng Việt, lọc, phân trang, lỗi `400`/`403`/`404`/`409` |
| **4. Engine & Financial Math** | Kiểm thử độc lập bằng sản phẩm QA giá tròn (`100k`/`60k`) | Happy Hour biên `[14:00, 17:00)` & qua đêm `[22:00, 02:00)`, Combo đủ/thiếu món/SL, tách bạch giảm tay/KM/điểm/VAT, nâng/hạ hạng, clawback floor |
| **5. Concurrency & Restart** | `ThreadPoolExecutor` + `ctx.backend.restart()` + `ctx.tokens.clear()` | Race `usage_limit=1` (4 luồng), race đổi toàn bộ điểm (3 luồng), bền vững sau restart, đối chiếu `balance_after == points_balance` |
| **6. Frontend Build & Manual UI / Docker PG** | `npm run build` + trình duyệt + PostgreSQL thật | `/crm`, POS, `ThermalReceipt` 80mm/58mm, `/settings`, responsive & advisory lock order `71001 < 71002 < 71003 < 71004 < 71005 < row locks` |

### Nguyên tắc Cô lập Dữ liệu
- **TUYỆT ĐỐI KHÔNG** chạm `backend/data/dashboard.db`. Runner `tests/phase4/run_all.py` tạo thư mục tạm `/tmp/cafe_p4_qa_<random>/`, chạy backend cổng mặc định **`18088`**, gọi `guard_not_dev_db()` trên mọi đường dẫn DB và đối chiếu `(size, mtime_ns)` của `backend/data/dashboard.db` trước/sau khi chạy.
- Các test nghiệp vụ tạo khách hàng (đầu số `097xxxxxxx`), sản phẩm (`QA4P-*`), danh mục (`QA4 Cat *`) và khuyến mãi riêng gắn `run_id` để tránh nhiễu seed mẫu.
- Các test tạm thay đổi `store_settings` (`TC-P4-044`, `045`, `053`, `056`, `057`, `058`, `060`, `061`) đều khôi phục nguyên trạng trong `finally`.
- `TC-P4-014` dùng `src.backup(dst)` tạo bản sao SQLite tạm riêng và xóa sạch ngay trong `finally`.
- `TC-P4-016` (`SEED_DEMO_DATA=false`) tự khởi động instance phụ cô lập từ cổng `18089` và dọn sạch sau khi kiểm tra.

---

## 3. Ma trận Phân quyền RBAC Phase 4

| Nhóm / Endpoint | Unauth | `barista` | `cashier` | `manager` | `admin` |
| --- | :---: | :---: | :---: | :---: | :---: |
| `GET /api/customers`, `/lookup`, `/{id}`, `POST /api/customers` | `401` | **`403`** | `200`/`201` | `200`/`201` | `200`/`201` |
| `PUT`/`PATCH /api/customers/{id}` (hồ sơ cơ bản) | `401` | **`403`** | `200` | `200` | `200` |
| `PUT`/`PATCH /api/customers/{id}` (đổi `is_active`) | `401` | **`403`** | **`403`** | `200` | `200` |
| `POST /api/customers/{id}/adjust-points` | `401` | **`403`** | **`403`** | `200` | `200` |
| `GET /api/promotions`, `GET /api/promotions/{id}` | `401` | `200` | `200` | `200` | `200` |
| `POST /api/promotions/evaluate` | `401` | **`403`** | `200` | `200` | `200` |
| `POST`/`PUT`/`PATCH`/`DELETE /api/promotions*` | `401` | **`403`** | **`403`** | `200`/`201` | `200`/`201` |
| `PUT /api/settings` (gồm `loyalty_*`) | `401` | **`403`** | **`403`** | **`403`** | `200` |

---

## 4. Danh sách Test Cases Chi tiết (`TC-P4-001` → `TC-P4-086`)

> **Thống kê:** Tổng **86 test cases** — **68 Tự động** (`10 Auto (Static)` + `4 Auto (Spawned)` + `54 Auto` HTTP/Concurrency) và **18 Thủ công / Build / Docker PG** (`Manual UI`).

### Nhóm 1: Migration Parity SQLite ↔ PostgreSQL (`TC-P4-001` – `TC-P4-010`)

| ID | Tiêu đề | Điều kiện / Bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P4-001` | Đồng bộ `>= 6` file migration & giữ nguyên 5 migration cũ | So sánh `backend/migrations/{sqlite,postgres}/` | Cùng danh sách `.sql`, đủ 6 file bắt buộc (`len >= 6`, tương thích tương lai Phase 5–6); `init`..`phase3` nguyên vẹn | P0 | Auto (Static) |
| `TC-P4-002` | Đủ 3 bảng mới Phase 4 theo đúng thứ tự | Parse `20261227000005_phase4_crm_loyalty_promotions.sql` | Đúng 3 bảng: `customers`, `loyalty_transactions`, `promotions` | P0 | Auto (Static) |
| `TC-P4-003` | Parity cột, `TIMESTAMPTZ` & `INTEGER` thường | Đối chiếu từng cột 2 driver | 100% cùng tên & thứ tự; `last_visit_at`, `start_at`, `end_at`, `created_at`, `updated_at` là `TEXT`↔`TIMESTAMPTZ`; `visit_count`, `usage_limit`, `usage_count` là `INTEGER` cả 2 driver | P0 | Auto (Static) |
| `TC-P4-004` | Tiền & điểm `INTEGER`↔`BIGINT` trên 3 bảng mới | Kiểm tra cột tiền/điểm | `points_balance`, `lifetime_points`, `total_spent`, `points_delta`, `balance_after`, `discount_value`, `max_discount_amount`, `min_order_amount` là `INTEGER`↔`BIGINT` | P0 | Auto (Static) |
| `TC-P4-005` | Parity `PRIMARY KEY` & `UNIQUE` | Parse PK/UNIQUE | 3 bảng có `id PK`; `UNIQUE` cho `customers.phone` và `promotions.code` | P0 | Auto (Static) |
| `TC-P4-006` | Parity `CHECK` constraints & `points_delta` cho phép âm | Đối chiếu mệnh đề `CHECK` | Đủ `>= 12` CHECK khớp 100% (`tier`, `tx_type`, `promo_type`, `discount_type`, `>= 0`, `> 0`); `points_delta` **không** bị chặn âm; `points_balance >= 0` | P0 | Auto (Static) |
| `TC-P4-007` | Parity `FOREIGN KEY` trên 3 bảng mới | Đối chiếu `REFERENCES ... ON DELETE ...` | `loyalty_transactions.customer_id` `RESTRICT`; `order_id` & `created_by` `SET NULL` | P0 | Auto (Static) |
| `TC-P4-008` | Mở rộng 7 cột & 2 index trên `orders` | Parse `ALTER TABLE orders ADD COLUMN` & `CREATE INDEX` | Đủ 7 cột (`customer_id`, `promotion_id`, `promotion_code_snapshot`, `promotion_discount_amount`, `points_redeemed`, `points_discount_amount`, `points_earned`) đúng `INTEGER`↔`BIGINT`, default `0`, FK `SET NULL`, 2 index | P0 | Auto (Static) |
| `TC-P4-009` | Mở rộng 4 cột `loyalty_*` trên `store_settings` | Parse `ALTER TABLE store_settings ADD COLUMN` | `loyalty_earn_vnd_per_point` (`INTEGER`, `10000`), `loyalty_redeem_vnd_per_point` (`INTEGER`, `1000`), `loyalty_silver_threshold` (`INTEGER`↔`BIGINT`, `2000000`), `loyalty_gold_threshold` (`INTEGER`↔`BIGINT`, `5000000`), đều `NOT NULL` | P0 | Auto (Static) |
| `TC-P4-010` | Parity 8 index mới, boolean & an toàn DDL | Parse `CREATE INDEX`, boolean & từ khóa phá hủy | Khớp 8 index trên 3 bảng mới; `is_active` là `INTEGER IN (0,1)`↔`BOOLEAN DEFAULT TRUE`; không `DROP`/`TRUNCATE`/`DELETE FROM`; chỉ `ALTER` `orders` & `store_settings` | P1 | Auto (Static) |

### Nhóm 2: Seed & Bootstrap (`TC-P4-011` – `TC-P4-016`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P4-011` | Seed 4 khách hàng mẫu & `loyalty_transactions` khởi tạo | `GET /api/customers` + detail từng khách | Đủ `0909000001` (`gold`), `0909000002` (`silver`), `0909000003..04` (`member`), đúng điểm/chi tiêu/lượt ghé & tx `earn` khởi tạo | P0 | Auto |
| `TC-P4-012` | Seed 3 khuyến mãi mẫu | `GET /api/promotions` | `CHAOBAN15` (15%, max 30k, min 50k), Happy Hour `14:00–17:00` (15%), Combo `CF02`+`BK01` (fixed 15k) | P0 | Auto |
| `TC-P4-013` | Default chính sách `loyalty_*` trên `store_settings` | `GET /api/settings` | `10000`, `1000`, `2000000`, `5000000` | P0 | Auto |
| `TC-P4-014` | Raw SQLite constraints trên bản sao tạm | `PRAGMA foreign_keys = ON` | Đủ 3 bảng, 7 cột `orders`, 4 cột `store_settings`; chặn trùng `phone`, chặn `points_balance < 0`, chặn xóa khách đã có tx (`FK RESTRICT`) | P0 | Auto (Spawned) |
| `TC-P4-015` | Restart idempotent | So sánh đếm 3 bảng trước/sau `restart()` + `ctx.tokens.clear()` | Không nhân đôi hay mất dữ liệu seed | P0 | Auto (Spawned) |
| `TC-P4-016` | `SEED_DEMO_DATA=false` không seed | Spawn backend phụ không seed, mở raw SQLite read-only | Đủ 3 bảng mới nhưng 0 dòng ở `customers`, `loyalty_transactions`, `promotions`, `users` | P0 | Auto (Spawned) |

### Nhóm 3: Customers CRUD, Lookup, RBAC & Điều chỉnh điểm (`TC-P4-017` – `TC-P4-029`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P4-017` | RBAC `/api/customers*` | Gọi unauth & `barista` trên 6 endpoint | Unauth → `401`; `barista` → `403` | P0 | Auto |
| `TC-P4-018` | `cashier` tạo khách & chuẩn hóa SĐT | `POST /api/customers` SĐT có `( ) - .` và khoảng trắng | `201`, SĐT chuẩn hóa chỉ còn chữ số, `tier='member'`, điểm `0`, `visit_count=0` | P0 | Auto |
| `TC-P4-019` | Trùng SĐT sau chuẩn hóa → `409` | Tạo mới & sửa sang SĐT khách khác có dấu gạch/khoảng trắng | Cả 2 trả `409 Conflict` | P0 | Auto |
| `TC-P4-020` | Validation tạo khách | SĐT rỗng/ngắn/chứa chữ/quá dài, tên trống, `birthday` sai format | Tất cả `400 Bad Request` | P1 | Auto |
| `TC-P4-021` | `GET /api/customers/lookup?phone=...` | SĐT có dấu gạch, SĐT lạ, SĐT rỗng | Luôn `200`; tìm thấy trả `{customer: {...}}`, không thấy/rỗng trả `{customer: null}` | P0 | Auto |
| `TC-P4-022` | Tìm kiếm Unicode tiếng Việt, lọc & clamp | `?search=đặng thu hương`, `THẢO VY`, `?tier=gold`, `?tier=diamond`, `?is_active=maybe`, `page=0, page_size=500` | Khớp không phân biệt hoa/thường tiếng Việt; filter sai `400`; clamp `1`/`100` | P1 | Auto |
| `TC-P4-023` | `GET /api/customers/{id}` chi tiết & `404` | Đọc khách hợp lệ & UUID lạ | Đủ `recent_orders`, `favorite_products`, `loyalty_transactions`; UUID lạ `404` | P0 | Auto |
| `TC-P4-024` | RBAC `cashier` sửa hồ sơ vs khóa khách | `PUT` notes + `clear_birthday` + `is_active=true` rồi `PATCH is_active=false` | Sửa cơ bản `200` (xóa birthday); đổi `is_active` → `403` | P0 | Auto |
| `TC-P4-025` | `manager` khóa/mở khách & chặn gắn đơn POS | `PATCH is_active=false`, lọc `false`, thử `POST /api/orders` | Khóa thành công; gắn đơn trả `400`; mở lại `200` | P0 | Auto |
| `TC-P4-026` | RBAC `adjust-points` | Unauth, `cashier`, `barista` | Unauth `401`; `cashier`/`barista` `403` | P0 | Auto |
| `TC-P4-027` | `admin`/`manager` cộng/trừ điểm thủ công | `+50` rồi `-15` kèm `note` | Cộng tăng cả `points_balance` & `lifetime_points`; trừ giữ nguyên `lifetime_points`; ghi `manual_adjust` & `created_by_name` | P0 | Auto |
| `TC-P4-028` | Validation `adjust-points` | Trừ vượt số dư (`-36` khi còn `35`), `delta=0`, `note` rỗng, khách lạ | `400` (số dư giữ nguyên `35`), `400`, `400`, `404` | P0 | Auto |
| `TC-P4-029` | Đối soát `summary` KPI khách hàng | `GET /api/customers?page_size=1` | `total_customers == member_count + silver_count + gold_count == total` | P1 | Auto |

### Nhóm 4: Promotions CRUD & Evaluate Engine (`TC-P4-030` – `TC-P4-042`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P4-030` | RBAC `/api/promotions*` | Unauth, `barista`, `cashier` trên toàn bộ route | Unauth `401`; `barista` đọc `200`, `evaluate` & ghi `403`; `cashier` đọc + `evaluate` `200`, ghi/xóa `403` | P0 | Auto |
| `TC-P4-031` | CRUD Voucher: UPPERCASE & trùng `code` `409` | Tạo mã chữ thường có dấu cách, tạo trùng, GET ID lạ | Tự UPPERCASE bỏ khoảng trắng; trùng `409`; ID lạ `404` | P0 | Auto |
| `TC-P4-032` | CRUD Happy Hour | Validate `HH:MM`, `start==end`, format sai, tạo ngày & qua đêm | Sai trả `400`; hợp lệ `201`, tự bỏ `code` | P0 | Auto |
| `TC-P4-033` | CRUD Combo | Rỗng, `product_id` lạ, `min_quantity=0`, tạo đủ 2 món | Sai `400`; hợp lệ `201`, enrich `product_sku` & `product_name` | P0 | Auto |
| `TC-P4-034` | Validation chung Promotions | `promo_type`/`discount_type` lạ, `<=0`, `percent>100`, âm cap/min, `limit<=0`, `end<start`, voucher không `code` | Tất cả `400 Bad Request` | P1 | Auto |
| `TC-P4-035` | Lọc & tìm kiếm Unicode `/api/promotions` | `?promo_type=combo`, `?search=chào bạn mới`, `?search=qa...`, `?active_only=invalid` | Lọc/tìm chính xác; bool sai `400` | P1 | Auto |
| `TC-P4-036` | Cập nhật bật/tắt & xóa optional fields | `is_active=false`, `clear_usage_limit`, `clear_max_discount`, đổi mã trùng `CHAOBAN15` | Đúng trạng thái; trùng `409` | P1 | Auto |
| `TC-P4-037` | `DELETE` khuyến mãi chưa gắn đơn | Xóa voucher mới tạo | `deleted=true, deactivated=false, promotion=null`; GET lại `404` | P0 | Auto |
| `TC-P4-038` | `evaluate` Voucher | Đúng mã (chữ thường + space), trần `max_discount_amount`, dưới `min_order_amount`, mã lạ, voucher tắt | Đúng trần giảm `30k`; 3 trường hợp lỗi trả `code_error` | P0 | Auto |
| `TC-P4-039` | `evaluate` Voucher: `start_at..end_at` & hết `usage_limit` | Voucher tương lai, quá hạn, và voucher `usage_limit=1` sau khi đã dùng 1 đơn | Cả 3 trả `code_error` | P0 | Auto |
| `TC-P4-040` | `evaluate` Happy Hour biên `[14:00, 17:00)` | `now_hhmm`: `13:59`, `14:00`, `16:59`, `17:00` | Chỉ `14:00` và `16:59` hợp lệ | P0 | Auto |
| `TC-P4-041` | `evaluate` Happy Hour qua đêm `[22:00, 02:00)` | `now_hhmm`: `21:59`, `22:00`, `00:30`, `01:59`, `02:00` | Chỉ `22:00`, `00:30`, `01:59` hợp lệ | P1 | Auto |
| `TC-P4-042` | `evaluate` Combo đủ/thiếu món & sort | Đủ `2×A+1×B`, thiếu SL (`1×A+1×B`), thiếu món B | Đủ được giảm `25k`, `eligible` xếp giảm dần theo `discount_amount`; thiếu bị loại | P0 | Auto |

### Nhóm 5: POS Checkout, Loyalty, Concurrency & Refund Reversal (`TC-P4-043` – `TC-P4-058`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P4-043` | Tương thích ngược POS kiểu Phase 0–3 | `POST /api/orders` không truyền field Phase 4 | `201`, 7 cột mở rộng đều `null`/`0` | P0 | Auto |
| `TC-P4-044` | Kết hợp giảm tay + Voucher + Đổi điểm + VAT | `subtotal=200k`, tay 10% (`20k`), voucher 15% trần `25k`, đổi 10đ (`10k`), VAT 10% | Tách bạch đúng 3 cột giảm; `vat=14,500`, `total=159,500`, `points_earned=15`, `balance=105`, `usage_count=1`, `visit_count=1` | P0 | Auto |
| `TC-P4-045` | Trần `total_discount = min(subtotal, ...)` | `subtotal=100k`, tổng giảm `120k`, VAT 10% | `vat_amount=0`, `total_amount=0`, `points_earned=0` | P0 | Auto |
| `TC-P4-046` | Checkout Happy Hour & Combo | Thanh toán đơn có HH phủ giờ hiện tại & Combo | `promotion_code_snapshot` lưu tên KM khi `code=None`; `usage_count=1` | P0 | Auto |
| `TC-P4-047` | Vòng đời `open → PUT → pay` | Tạo `open` có khách/voucher/điểm, sửa `clear_promotion` & đổi điểm, rồi `/pay` | Khi `open`: chưa trừ/tích điểm, chưa tăng `usage_count`/`visit_count`; sau `/pay`: chốt nguyên tử | P0 | Auto |
| `TC-P4-048` | Chặn đổi điểm sai | Không `customer_id`, điểm âm, vượt số dư, khách lạ | Tất cả `400 Bad Request` | P0 | Auto |
| `TC-P4-049` | Chặn khuyến mãi sai khi checkout | Lệch `id`/`code`, dưới `min_order_amount`, mã lạ, combo thiếu món | Tất cả `400 Bad Request` | P0 | Auto |
| `TC-P4-050` | Chặn vượt `usage_limit` tuần tự | Đơn `open` tham chiếu voucher `limit=1`, đơn #2 thanh toán trước, đơn #3 & đơn `open` thanh toán sau | Chỉ đơn #2 `201`; đơn #3 & `open` `/pay` bị `400`; `usage_count == 1` | P0 | Auto |
| `TC-P4-051` | **Concurrency:** 4 đơn tranh 1 lượt cuối voucher | `ThreadPoolExecutor(4)` với `usage_limit=1` | Đúng `[201, 400, 400, 400]`, `usage_count == 1` | P0 | Auto |
| `TC-P4-052` | **Concurrency:** 3 đơn cùng đổi toàn bộ điểm | `ThreadPoolExecutor(3)` cùng đổi `20/20` điểm | Đúng `[201, 400, 400]`, `points_balance >= 0` | P0 | Auto |
| `TC-P4-053` | Tự động nâng hạng `member → silver → gold` | Ngưỡng tạm `200k`/`400k`: mua `100k` → `+100k` → `+200k` | `member` → `silver` → `gold`; đúng `points_balance`, `lifetime_points`, `total_spent`, `visit_count` | P0 | Auto |
| `TC-P4-054` | `favorite_products` chỉ đếm đơn `paid` | 1 đơn `paid` (`1×A, 3×B`) + 1 `open` (`5×A`) + 1 `cancelled` (`5×A`) | `recent_orders` đủ 3; `favorite_products` chỉ 2 món, B (3) đứng trước A (1) | P1 | Auto |
| `TC-P4-055` | `DELETE` khuyến mãi đã gắn đơn → soft-deactivate | Tạo đơn dùng voucher rồi `DELETE` | `deleted=false, deactivated=true, is_active=false`; đơn cũ giữ `promotion_code_snapshot` | P0 | Auto |
| `TC-P4-056` | `refund_order` đảo điểm & tự hạ hạng | Đơn 1 (`390k`, đổi 10, tích 39) + Đơn 2 (`100k` → `gold`); hoàn Đơn 1 | `balance: 69 + 10 - 39 = 40`, `total_spent=100k`, hạ `gold → member`, có `refund_restore` & `refund_clawback` | P0 | Auto |
| `TC-P4-057` | `refund_order` clawback floor chống âm điểm | Tích 10đ, trừ 8đ (còn 2đ), hoàn đơn | `clawback` cap `-2`, `points_balance == 0`, `total_spent == 0` | P0 | Auto |
| `TC-P4-058` | Tỷ lệ `redeem_rate=0` & `earn_rate=0` | Đặt 2 rate về `0`, thử đổi điểm & thanh toán | Đổi điểm bị `400`; thanh toán không đổi điểm `201` với `points_earned=0` | P1 | Auto |

### Nhóm 6: Settings Compatibility, Audit Logs, Security & Restart (`TC-P4-059` – `TC-P4-068`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P4-059` | RBAC `PUT /api/settings` | Unauth, `manager`, `cashier`, `barista`, `admin` | Unauth `401`; non-admin `403`; `admin` `200` | P0 | Auto |
| `TC-P4-060` | Cập nhật `loyalty_*` & validation biên | Rate/threshold âm, `gold < silver`, rồi giá trị hợp lệ | Sai `400`; hợp lệ `200` lưu đúng 4 trường | P0 | Auto |
| `TC-P4-061` | **Tương thích ngược Phase 0 `PUT /api/settings`** | Đặt custom `loyalty_*`, gửi payload kiểu Phase 0 (thiếu 4 trường) | `200`, cập nhật `receipt_footer`, giữ nguyên cả 4 trường `loyalty_*` | P0 | Auto |
| `TC-P4-062` | Audit `details_json` cho Customers | Parse `json.loads(entry.get("details_json") or "{}")` | Đủ `customer.create`, `customer.update`, `customer.adjust_points` kèm metadata chuẩn | P0 | Auto |
| `TC-P4-063` | Audit `details_json` cho Promotions | Parse `details_json` | Đủ `promotion.create`, `promotion.update`, `promotion.delete` (và `promotion.deactivate` nếu có) | P0 | Auto |
| `TC-P4-064` | Audit `details_json` cho Orders & Settings | Parse `details_json` | `settings.update` có đủ 4 key `loyalty_*`; `order.create_and_pay`/`order.pay` có đủ 5 key Phase 4 | P0 | Auto |
| `TC-P4-065` | Quét rò rỉ bí mật Phase 4 | Quét 6 endpoint GET/POST Phase 4 + `audit_logs` | Tuyệt đối không chứa `$argon2`, `password_hash`, `pin_hash` | P0 | Auto |
| `TC-P4-066` | Hồi quy nhanh Phase 1/2/3 | `/menu/pos`, `/kds/queue`, `/cash-ledger`, `/sales-summary`, `/suppliers/payables-summary`, `/inventory/alerts`, `/dashboard/overview` | Tất cả `200` | P0 | Auto |
| `TC-P4-067` | Bền vững dữ liệu sau `restart()` | Lưu snapshot, `ctx.backend.restart()`, `ctx.tokens.clear()`, so sánh lại | Khách hàng (`tier`, `points_balance`, `total_spent`, `visit_count`), khuyến mãi (`usage_count`, `is_active`) & `loyalty_*` khớp 100% | P0 | Auto (Spawned) |
| `TC-P4-068` | Đối chiếu sổ cái điểm `balance_after` | Duyệt mọi khách hàng & `loyalty_transactions` mới nhất | `txs[0].balance_after == customer.points_balance >= 0` | P0 | Auto |

### Nhóm 7: Frontend Build, Manual UI & PostgreSQL Runtime Checklist (`TC-P4-069` – `TC-P4-086`)

| ID | Nhóm | Tiêu đề | Các bước thực hiện | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P4-069` | FE Build | Type-check & production build | `cd frontend && npm run build` | `tsc -b` 0 lỗi, `vite build` thành công | P0 | Manual UI |
| `TC-P4-070` | UI Nav | Mở khóa route `/crm` & menu điều hướng | Đăng nhập `admin`/`manager`/`cashier`/`barista` | `admin`/`manager`/`cashier` truy cập được `/crm`; `barista` bị chặn; chỉ còn `/roadmap/finance` chờ Phase 5 | P0 | Manual UI |
| `TC-P4-071` | UI CRM | Tab **Khách hàng & Tích điểm** KPI & lọc | Xem KPI (Tổng/Thành viên/Bạc/Vàng), tìm tiếng Việt có dấu / SĐT, lọc hạng & trạng thái | Dữ liệu khớp API, phân trang mượt | P0 | Manual UI |
| `TC-P4-072` | UI CRM | CRUD thêm/sửa khách hàng trên `/crm` | Tạo khách với SĐT có dấu gạch, thử tạo trùng, sửa ghi chú | Tự chuẩn hóa SĐT; trùng hiện thông báo lỗi tiếng Việt rõ ràng | P0 | Manual UI |
| `TC-P4-073` | UI CRM | Drawer **Chi tiết khách hàng** | Mở 1 khách: kiểm tra thanh tiến độ lên hạng, `favorite_products`, lịch sử đơn, lịch sử điểm | Hiển thị trực quan, đúng số liệu | P0 | Manual UI |
| `TC-P4-074` | UI CRM | Form **Điều chỉnh điểm** (RBAC) | Mở bằng `admin`/`manager` vs `cashier` | `admin`/`manager` thấy form cộng/trừ + lý do; `cashier` không thấy form & không thấy nút khóa khách | P0 | Manual UI |
| `TC-P4-075` | UI Promo | Tab **Khuyến mãi** — Voucher / Happy Hour / Combo | Tạo đủ 3 loại KM (Combo chọn món từ danh sách), bật/tắt nhanh, hiển thị lượt dùng/giới hạn | Thẻ KM hiển thị rõ điều kiện, khung giờ, danh sách món Combo | P0 | Manual UI |
| `TC-P4-076` | UI Promo | Xóa khuyến mãi chưa dùng vs đã gắn đơn | Xóa 1 KM mới và 1 KM đã dùng | KM mới xóa khỏi danh sách; KM đã dùng chuyển trạng thái ngưng hoạt động (bảo toàn lịch sử) | P1 | Manual UI |
| `TC-P4-077` | UI POS | Tra cứu khách hàng theo SĐT & **thêm nhanh** tại quầy | Nhập SĐT có sẵn → gắn khách; nhập SĐT lạ → bấm thêm nhanh | Gắn đúng tên, hạng, điểm khả dụng ngay trong giỏ hàng POS | P0 | Manual UI |
| `TC-P4-078` | UI POS | Nhập mã **Voucher** & chip **Happy Hour / Combo** | Nhập `CHAOBAN15`, hoặc thêm `CF02` + `BK01` | Tự gọi `/api/promotions/evaluate`, hiển thị chip KM khả dụng & trừ tiền ngay | P0 | Manual UI |
| `TC-P4-079` | UI POS | Ô **Đổi điểm tích lũy** (nút `Tối đa`) & điểm dự kiến tích | Bấm `Tối đa` trên khách có điểm, thay đổi giỏ hàng | Hiển thị đúng tiền giảm đổi điểm & điểm dự kiến nhận sau đơn | P0 | Manual UI |
| `TC-P4-080` | UI POS | Gắn khách + giảm giá tay + KM + đổi điểm cùng lúc | Kiểm tra tạm tính, VAT, tổng cần trả trên POS & `PaymentModal` | Khớp từng đồng VNĐ với backend | P0 | Manual UI |
| `TC-P4-081` | UI Receipt | **`ThermalReceipt` 80mm & 58mm** | Xem trước/in hóa đơn có khách + voucher + đổi điểm | In rõ tên khách + hạng, dòng giảm KM, dòng đổi điểm và điểm tích lũy; không tràn lề 58mm | P0 | Manual UI |
| `TC-P4-082` | UI Orders | Chi tiết hóa đơn & hoàn tiền trên `/orders` | Xem đơn có KM/điểm, bấm hoàn tiền | Hiện đúng snapshot KM/điểm; sau hoàn tiền điểm khách được đảo lại | P1 | Manual UI |
| `TC-P4-083` | UI Settings | Mục **Chính sách Tích điểm & Hạng thành viên** trên `/settings` | Đổi `loyalty_*`, reload trang, thử nhập `gold < silver` | Lưu bền vững; `gold < silver` báo lỗi tiếng Việt rõ ràng | P0 | Manual UI |
| `TC-P4-084` | UI RBAC | Đăng nhập `cashier` vào `/crm` | Kiểm tra tab Khuyến mãi & Khách hàng | Chỉ xem tab Khuyến mãi (ẩn nút tạo/sửa/xóa/bật tắt); không điều chỉnh điểm/khóa khách | P1 | Manual UI |
| `TC-P4-085` | UI Mobile | Responsive tablet/mobile (`768×1024`, `390×844`) | Mở `/crm`, drawer khách hàng, `/pos`, `/settings` | Bảng/drawer cuộn gọn, không vỡ layout | P1 | Manual UI |
| `TC-P4-086` | Docker PG | **Runtime test trên PostgreSQL thật** | `docker compose up --build` + `python3 -B tests/phase4/run_all.py --base-url http://127.0.0.1:8080` | Pass toàn bộ HTTP/Static parity; xác minh `BIGINT` vs `INTEGER`, `TIMESTAMPTZ`, `BOOLEAN`, và advisory lock order `71001 < 71002 < 71003 < 71004 < 71005 < row locks` | P1 | Manual UI |

---

## 5. Bảng Ánh xạ Test Case ↔ Bộ Test Tự động (`tests/phase4/`)

| File script | Phạm vi Test Cases | Số TC |
| --- | --- | :---: |
| [test_01_migration_parity.py](../../tests/phase4/test_01_migration_parity.py) | `TC-P4-001` – `TC-P4-010` (Static SQLite ↔ PostgreSQL) | 10 |
| [test_02_seed_and_bootstrap.py](../../tests/phase4/test_02_seed_and_bootstrap.py) | `TC-P4-011` – `TC-P4-016` (Seed, SQLite constraints, restart, `SEED_DEMO_DATA=false`) | 6 |
| [test_03_customers_and_loyalty.py](../../tests/phase4/test_03_customers_and_loyalty.py) | `TC-P4-017` – `TC-P4-029` (Customers CRUD, lookup, Unicode, RBAC, adjust-points) | 13 |
| [test_04_promotions_and_evaluate.py](../../tests/phase4/test_04_promotions_and_evaluate.py) | `TC-P4-030` – `TC-P4-042` (Promotions CRUD, RBAC, evaluate 3 loại) | 13 |
| [test_05_pos_checkout_loyalty_refund.py](../../tests/phase4/test_05_pos_checkout_loyalty_refund.py) | `TC-P4-043` – `TC-P4-058` (POS Checkout, Loyalty, Concurrency, Refund Reversal) | 16 |
| [test_06_settings_audit_security_restart.py](../../tests/phase4/test_06_settings_audit_security_restart.py) | `TC-P4-059` – `TC-P4-068` (Settings backward-compat, Audit `details_json`, Leak, Restart) | 10 |
| **Tổng tự động** | `TC-P4-001` – `TC-P4-068` | **68** |
| Thủ công / UI / Build / Docker PG | `TC-P4-069` – `TC-P4-086` | **18** |
| **Tổng cộng** | `TC-P4-001` – `TC-P4-086` | **86** |

---

## 6. Tiêu chí Nghiệm thu Phase 4 (Exit Criteria) & Lệnh Chạy cho QA

### 6.1. Exit Criteria
- **100%** test case mức `P0` ở cả nhóm tự động (`TC-P4-001` → `TC-P4-068`) và `Manual UI` (`TC-P4-069` → `TC-P4-083`) đạt **PASS**.
- `python3 -B tests/phase4/run_all.py` trả exit code `0`, không lỗi `500`, không rò rỉ `$argon2`/`password_hash`/`pin_hash`.
- `backend/data/dashboard.db` nguyên vẹn 100% trước và sau kiểm thử.
- Không còn bug Severity Critical/High đang mở.

### 6.2. Lệnh Chạy Nghiệm thu
```bash
# Kiểm tra tĩnh SQLite ↔ PostgreSQL parity (10 TCs, không cần backend/Cargo)
python3 -B tests/phase4/run_all.py --static-only

# Chạy full 68 test tự động trên SQLite tạm cô lập (mặc định port 18088)
python3 -B tests/phase4/run_all.py

# Chạy trên server PostgreSQL thật / staging
python3 -B tests/phase4/run_all.py --base-url http://127.0.0.1:8080
```
