# Tài liệu Kỹ thuật & Hướng dẫn Review — Phase 4
# Khách hàng (CRM), Tích điểm & Hạng thành viên (Loyalty) & Khuyến mãi (Voucher, Happy Hour, Combo)

> **Dự án:** Hệ thống Quản lý Quán Cà Phê (Cafe Management System)  
> **Commit nền tảng:** `795c03c` (`main`, Phase 0 `92/92 PASS`, Phase 1 `95/95 PASS`, Phase 2 `80/80 PASS`, Phase 3 `76/76 PASS` = **343/343 PASS**)  
> **Trạng thái:** Hoàn thành triển khai & kiểm tra kỹ thuật Phase 4 (**chưa commit/push** — chờ Coordinator review & QA độc lập Phase 4)  
> **Tài liệu gốc:** [CAFE_MANAGEMENT_PLAN.md](CAFE_MANAGEMENT_PLAN.md) · [PHASE_0_SUMMARY.md](PHASE_0_SUMMARY.md) · [PHASE_1_SUMMARY.md](PHASE_1_SUMMARY.md) · [PHASE_2_SUMMARY.md](PHASE_2_SUMMARY.md) · [PHASE_3_SUMMARY.md](PHASE_3_SUMMARY.md)  
> **Ngôn ngữ / Tiền tệ / Múi giờ mặc định:** Tiếng Việt · `VNĐ (₫)` · `Asia/Ho_Chi_Minh`

---

## 1. Tổng quan Mục tiêu & Phạm vi Phase 4

### Đã triển khai trong Phase 4
- **Database Migration song song SQLite & PostgreSQL (`20261227000005_phase4_crm_loyalty_promotions.sql`):**
  - Giữ nguyên 100% 5 file migration cũ (`20260101000001_init.sql` → `20261227000004_phase3_inventory_suppliers.sql`).
  - Tạo 3 bảng mới: `customers`, `loyalty_transactions`, `promotions`.
  - Mở rộng bảng `orders` (mọi cột đều có default tương thích ngược với Phase 0–3): `customer_id`, `promotion_id`, `promotion_code_snapshot`, `promotion_discount_amount`, `points_redeemed`, `points_discount_amount`, `points_earned`.
  - Mở rộng bảng `store_settings` (default chuẩn VNĐ): `loyalty_earn_vnd_per_point = 10000`, `loyalty_redeem_vnd_per_point = 1000`, `loyalty_silver_threshold = 2000000`, `loyalty_gold_threshold = 5000000`.
  - Toàn bộ tiền tệ & điểm tích lũy dùng **số nguyên** (`INTEGER` trên SQLite / `BIGINT` trên PostgreSQL; riêng `visit_count`, `usage_limit`, `usage_count`, `loyalty_earn_vnd_per_point`, `loyalty_redeem_vnd_per_point` dùng `INTEGER` trên cả 2 driver để khớp kiểu Rust `i32`).
- **Backend Rust (`Axum 0.8` + `SQLx 0.8` — không thêm dependency ngoài):**
  - **Khách hàng & Tích điểm (`backend/src/db/crm.rs`, `backend/src/routes/crm.rs`):** CRUD khách hàng với chuẩn hóa SĐT (loại bỏ khoảng trắng, `-`, `.`, `(`, `)`), chống trùng SĐT (`409 Conflict`), tra cứu nhanh POS (`/api/customers/lookup?phone=...` luôn trả `200 { customer: ... | null }`), tìm kiếm Unicode tiếng Việt (`str::to_lowercase()` ở SQLite / `ILIKE` ở PostgreSQL), chi tiết khách hàng kèm **lịch sử đơn gần nhất**, **món hay gọi nhất (`favorite_products`)** và **lịch sử điểm (`loyalty_transactions`)**, điều chỉnh điểm thủ công có lý do cho `admin`/`manager` (ghi `audit_logs` & chặn âm điểm).
  - **Engine Khuyến mãi (`backend/src/db/promotions.rs`, `backend/src/routes/promotions.rs`):** CRUD cho 3 loại khuyến mãi (`voucher`, `happy_hour`, `combo`), bật/tắt nhanh, **xóa an toàn** (`DELETE` mềm chuyển `is_active = false` nếu đã gắn hóa đơn lịch sử, xóa cứng nếu chưa từng gắn đơn), và `POST /api/promotions/evaluate` tự động lọc các khuyến mãi hợp lệ (kèm tham số `now_hhmm` tùy chọn để test Happy Hour).
  - **Tích hợp nguyên tử vào POS (`backend/src/db/orders.rs`):**
    - Hỗ trợ `customer_id`, `promotion_id`, `promotion_code`, `points_to_redeem` (tất cả `Option<...>` + `#[serde(default)]` tương thích ngược 100% với Phase 0–3) trên `create_order`, `update_order` và `pay_order`.
    - Kiểm tra hợp lệ khuyến mãi & số điểm khả dụng trong cùng DB transaction trước khi chốt đơn `paid`.
    - Khi đơn chuyển sang `paid`: tăng `promotions.usage_count`, trừ `points_redeemed` (`redeem`), tích `points_earned` (`earn`), tăng `total_spent`, `visit_count`, cập nhật `last_visit_at` và tự nâng hạng `tier` (`member` → `silver` → `gold`).
    - Khi `refund_order`: hoàn lại `points_redeemed` (`refund_restore`), thu hồi `points_earned` tối đa bằng `points_balance` (`refund_clawback`), giảm `total_spent = max(0, total_spent - order.total_amount)` và tính lại `tier`.
  - **Concurrency & Lock Ordering:**
    - SQLite: mọi write transaction dùng `pool.begin_with("BEGIN IMMEDIATE").await?`.
    - PostgreSQL: tuân thủ thứ tự advisory lock nghiêm ngặt: **`71001` (orders) `< 71002` (cash_ledger) `< 71003` (shifts) `< 71004` (inventory) `< 71005` (crm/promotions) `< row locks`**.
  - **Seed dữ liệu mẫu tiếng Việt idempotent (`SEED_DEMO_DATA=true`):**
    - 4 khách hàng mẫu đủ 3 hạng (`member`, `silver`, `gold`) kèm `loyalty_transactions` khởi tạo.
    - 3 chương trình khuyến mãi mẫu: Voucher `CHAOBAN15` (giảm 15%, tối đa 30.000₫, đơn tối thiểu 50.000₫), Happy Hour `Giờ Vàng Chiều 14h–17h` (giảm 15% khung `14:00–17:00`), Combo `Combo Sáng Cà Phê + Croissant` (`CF02` + `BK01` giảm 15.000₫).
  - **Tương thích ngược `UpdateStoreSettingsRequest`:** Các trường `loyalty_*` là `Option<...>` (`#[serde(default)]`); nếu request cũ không gửi thì giữ nguyên giá trị hiện có trong DB.
- **Frontend React 19 + TypeScript + Tailwind CSS v4:**
  - Mở khóa route **`/crm` (`CustomersPage.tsx`)** trên `AdminLayout.tsx` & `App.tsx` (chỉ giữ `/roadmap/finance` chờ Phase 5):
    - Tab **Khách hàng & Tích điểm**: KPI tổng khách / Thành viên / Bạc / Vàng, lọc theo hạng & trạng thái, tìm Unicode tiếng Việt / SĐT, CRUD khách hàng, drawer **Chi tiết khách hàng** (thanh tiến độ lên hạng, món hay gọi nhất, lịch sử đơn, lịch sử điểm, form điều chỉnh điểm cho `admin`/`manager`).
    - Tab **Khuyến mãi (Voucher / Happy Hour / Combo)**: thẻ khuyến mãi trực quan, bật/tắt nhanh, hiển thị lượt đã dùng / giới hạn, chọn món yêu cầu cho Combo.
  - **Tích hợp POS (`/pos` — `PosPage.tsx` & `ThermalReceipt.tsx`):**
    - Ô tra cứu nhanh khách hàng theo SĐT + **thêm nhanh khách mới ngay tại quầy** khi chưa tồn tại.
    - Nhập mã **Voucher** + hiển thị chip các khuyến mãi **Happy Hour / Combo / Voucher** khả dụng tự động từ `/api/promotions/evaluate`.
    - Ô nhập **Đổi điểm tích lũy** (kèm nút `Tối đa`) và hiển thị **điểm dự kiến tích sau đơn này**.
    - `ThermalReceipt.tsx` in rõ tên khách hàng + hạng, dòng giảm khuyến mãi, dòng đổi điểm và điểm tích lũy trên hóa đơn nhiệt 80mm / 58mm.
  - **Nâng cấp `/settings` (`SettingsPage.tsx`):** Mục cấu hình **Chính sách Tích điểm & Hạng thành viên**.

### Chưa triển khai (Ranh giới sang Phase 5)
- **Không** có sổ quỹ đa tài khoản, chi phí OPEX, báo cáo P&L, điểm hòa vốn hay nhân sự/chấm công → **Phase 5**.

---

## 2. Công thức Tính Giảm giá, VAT, Điểm & Hạng Thành viên

```mermaid
flowchart LR
    SUB["Tạm tính (subtotal)"] --> MAN["Giảm giá tay (discount_amount)"]
    SUB --> PRM["Khuyến mãi (promotion_discount_amount)"]
    PTS["Đổi điểm (points_redeemed * redeem_rate)"] --> CAP["total_discount = min(subtotal, manual + promo + points)"]
    MAN --> CAP
    PRM --> CAP
    CAP --> TAX["taxable = subtotal - total_discount"]
    TAX --> VAT["vat_amount = round(taxable * vat_percent / 100)"]
    TAX --> TOT["total_amount = taxable + vat_amount"]
    VAT --> TOT
    TOT -->|"earn_rate > 0"| EARN["points_earned = floor(total_amount / earn_rate)"]
    TOT --> SPENT["total_spent += total_amount → tier"]
```

- **Giảm khuyến mãi (`compute_promotion_discount`):**
  - `percent`: `raw = floor((subtotal * clamp(discount_value, 0, 100) + 50) / 100)`, áp trần `max_discount_amount` (nếu có), sau đó chặn không vượt `subtotal`.
  - `fixed`: `min(discount_value, subtotal)`.
- **Khung giờ Happy Hour:** dùng khoảng nửa mở **`[happy_hour_start, happy_hour_end)`** theo múi giờ quán (mặc định `Asia/Ho_Chi_Minh`); hỗ trợ khung giờ qua đêm (VD: `22:00 → 02:00` khi `start > end`).
- **Tính điểm & Hạng:**
  - `points_discount_amount = points_to_redeem * loyalty_redeem_vnd_per_point`.
  - `points_earned = total_amount / loyalty_earn_vnd_per_point` (nếu `loyalty_earn_vnd_per_point > 0`, chia nguyên).
  - `tier`: `gold` nếu `total_spent >= loyalty_gold_threshold`; `silver` nếu `>= loyalty_silver_threshold`; còn lại `member`.
  - Lưu tách biệt 3 cột `discount_amount` (thủ công), `promotion_discount_amount`, `points_discount_amount` trên bảng `orders` để báo cáo P&L Phase 5 minh bạch.

---

## 3. Database Schema Phase 4 (`20261227000005_phase4_crm_loyalty_promotions.sql`)

| Bảng / Mở rộng | Cột & Ràng buộc chính |
| --- | --- |
| `customers` | `id PK`, `phone UNIQUE` (chuẩn hóa), `full_name`, `birthday`, `tier IN ('member','silver','gold')`, `points_balance >= 0`, `lifetime_points >= 0`, `total_spent >= 0`, `visit_count >= 0`, `last_visit_at`, `is_active` |
| `loyalty_transactions` | `id PK`, `customer_id FK RESTRICT`, `order_id FK SET NULL`, `tx_type IN ('earn','redeem','refund_clawback','refund_restore','manual_adjust')`, `points_delta`, `balance_after >= 0`, `note`, `created_by FK SET NULL`, `created_at` |
| `promotions` | `id PK`, `code UNIQUE nullable`, `promo_type IN ('voucher','happy_hour','combo')`, `discount_type IN ('percent','fixed')`, `discount_value > 0`, `max_discount_amount >= 0`, `min_order_amount >= 0`, `happy_hour_start/end`, `combo_items_json`, `start_at/end_at`, `usage_limit > 0`, `usage_count >= 0`, `is_active` |
| `orders` (mở rộng) | `customer_id`, `promotion_id`, `promotion_code_snapshot`, `promotion_discount_amount DEFAULT 0`, `points_redeemed DEFAULT 0`, `points_discount_amount DEFAULT 0`, `points_earned DEFAULT 0` |
| `store_settings` (mở rộng) | `loyalty_earn_vnd_per_point DEFAULT 10000`, `loyalty_redeem_vnd_per_point DEFAULT 1000`, `loyalty_silver_threshold DEFAULT 2000000`, `loyalty_gold_threshold DEFAULT 5000000` |

---

## 4. Danh sách API Endpoints Phase 4

| HTTP | Endpoint | Role | Mô tả |
| --- | --- | --- | --- |
| `GET` | `/api/customers` | `admin`, `manager`, `cashier` | Tìm kiếm Unicode / SĐT, lọc `?tier=&is_active=`, phân trang & `summary` KPI |
| `GET` | `/api/customers/lookup?phone=...` | `admin`, `manager`, `cashier` | Tra cứu nhanh 1 khách theo SĐT (`200 { customer: ... \| null }`) |
| `POST` | `/api/customers` | `admin`, `manager`, `cashier` | Tạo khách hàng (SĐT chuẩn hóa unique → `409` nếu trùng) |
| `GET` | `/api/customers/{id}` | `admin`, `manager`, `cashier` | Hồ sơ chi tiết kèm `recent_orders`, `favorite_products`, `loyalty_transactions` |
| `PUT`/`PATCH` | `/api/customers/{id}` | `admin`, `manager`, `cashier` | Sửa hồ sơ cơ bản (`admin`/`manager` mới được đổi `is_active`) |
| `POST` | `/api/customers/{id}/adjust-points` | `admin`, `manager` | Cộng/trừ điểm thủ công có lý do (chặn âm điểm → `400`), ghi `audit_logs` |
| `GET` | `/api/promotions`, `/api/promotions/{id}` | Mọi user | Danh sách & chi tiết KM (lọc `?promo_type=&active_only=&search=`) |
| `POST`/`PUT`/`PATCH`/`DELETE` | `/api/promotions*` | `admin`, `manager` | Tạo/sửa/xóa khuyến mãi (`DELETE` mềm nếu đã gắn đơn) |
| `POST` | `/api/promotions/evaluate` | `admin`, `manager`, `cashier` | Tính danh sách KM hợp lệ (Happy Hour, Combo, Voucher) kèm `discount_amount` |

---

## 5. Kết quả Kiểm tra (Đã chạy thực tế)

1. **`cd backend && cargo build && cargo test`:**
   - Biên dịch: **0 warnings**, 0 errors.
   - Kết quả: **16 passed; 0 failed** (31.82s — gồm 6 test Phase 0, 4 test Phase 1, 2 test Phase 2, 2 test Phase 3 và 2 test Phase 4 mới: `phase4_crm_loyalty_tier_upgrade_adjust_and_refund_reversal_work`, `phase4_promotions_voucher_happy_hour_combo_and_totals_work`).
2. **`python3 -B tests/phase0/run_all.py` (Hồi quy Phase 0):** **`TOTAL=92 | PASS=92 | FAIL=0 | SKIP=0`** (`EXIT_P0=0`).
3. **`python3 -B tests/phase1/run_all.py` (Hồi quy Phase 1):** **`TOTAL=95 | PASS=95 | FAIL=0 | SKIP=0`** (`EXIT_P1=0`).
4. **`python3 -B tests/phase2/run_all.py` (Hồi quy Phase 2):** **`TOTAL=80 | PASS=80 | FAIL=0 | SKIP=0`** (`EXIT_P2=0`).
5. **`python3 -B tests/phase3/run_all.py` (Hồi quy Phase 3):** **`TOTAL=76 | PASS=76 | FAIL=0 | SKIP=0`** (`EXIT_P3=0`).
   - **Tổng hồi quy Phase 0–3:** **343/343 PASS**.
6. **`cd frontend && npm run build`:**
   - `tsc -b`: **0 errors**.
   - `vite build`: thành công (`dist/index.html` 0.78 kB, `dist/assets/index-DxEkIGdV.css` 66.91 kB, `dist/assets/index-BplftkDA.js` 1,230.84 kB; cảnh báo chunk > 500 kB do bundle chung `recharts`).

---

## 6. Checklist Gợi ý cho QA Độc lập Phase 4
- [ ] Parity migration SQLite ↔ PostgreSQL cho `20261227000005_phase4_crm_loyalty_promotions.sql` (chạy trên PostgreSQL thật, xác nhận thứ tự lock `71001 < 71002 < 71003 < 71004 < 71005 < row locks`).
- [ ] Tương thích ngược: request cũ `PUT /api/settings`, `POST /api/orders`, `PUT /api/orders/{id}`, `POST /api/orders/{id}/pay` không có field Phase 4 vẫn hoạt động 100%.
- [ ] RBAC đầy đủ: `barista` bị `403` trên `/api/customers*` và `/api/promotions/evaluate`; `cashier` bị `403` trên `adjust-points`, đổi `customers.is_active`, và `POST/PUT/PATCH/DELETE /api/promotions*`.
- [ ] Luồng tích điểm / đổi điểm / nâng hạng `member → silver → gold` / hoàn tiền đảo điểm (`refund_restore`, `refund_clawback` không làm âm `points_balance`).
- [ ] Voucher `usage_limit` dưới tải đồng thời (không vượt giới hạn), Happy Hour biên `[start, end)` và Combo nhiều món; `DELETE` khuyến mãi đã gắn đơn tự chuyển sang `is_active = false`.
- [ ] Kiểm thử giao diện POS (`/pos`), CRM & KM (`/crm`), Cài đặt chính sách (`/settings`) và hóa đơn nhiệt 80mm/58mm.
