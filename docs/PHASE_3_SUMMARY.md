# Tài liệu Kỹ thuật & Hướng dẫn Review — Phase 3
# Quản lý Kho Nguyên liệu, Động cơ Giá vốn (WAC + BOM Snapshot) & Phân hệ Nhà cung cấp + Công nợ (Suppliers & Payables)

> **Dự án:** Hệ thống Quản lý Quán Cà Phê (Cafe Management System)  
> **Commit nền tảng:** `04de19e` (`main`, Phase 0 `92/92 PASS`, Phase 1 `95/95 PASS`, Phase 2 `80/80 PASS`)  
> **Trạng thái:** Hoàn thành triển khai & kiểm tra kỹ thuật Phase 3 (**chưa commit/push** — chờ Coordinator review & QA độc lập Phase 3)  
> **Tài liệu gốc:** [CAFE_MANAGEMENT_PLAN.md](CAFE_MANAGEMENT_PLAN.md) · [PHASE_0_SUMMARY.md](PHASE_0_SUMMARY.md) · [PHASE_1_SUMMARY.md](PHASE_1_SUMMARY.md) · [PHASE_2_SUMMARY.md](PHASE_2_SUMMARY.md)  
> **Ngôn ngữ / Tiền tệ / Múi giờ mặc định:** Tiếng Việt · `VNĐ (₫)` · `Asia/Ho_Chi_Minh`

---

## 1. Tổng quan Mục tiêu & Phạm vi Phase 3

### Đã triển khai trong Phase 3
- **Database Migration song song SQLite & PostgreSQL (`20261227000004_phase3_inventory_suppliers.sql`):**
  - Giữ nguyên 100% 4 file migration cũ (`20260101000001_init.sql`, `20261227000001_phase0_foundation.sql`, `20261227000002_phase1_pos_core.sql`, `20261227000003_phase2_kds_shifts.sql`).
  - Tạo 10 bảng mới phục vụ Kho, BOM/WAC, Nhà cung cấp & Công nợ: `suppliers`, `ingredients`, `supplier_ingredients`, `recipes`, `purchase_orders`, `purchase_order_items`, `supplier_payments`, `inventory_transactions`, `stocktakes`, `stocktake_items`.
  - Áp dụng **chính xác số học lai**: toàn bộ số tiền tổng (`total_amount`, `paid_amount`, `unit_price`, `line_total`, `total_cost`, `variance_value`, `last_purchase_price`, `last_unit_price`) dùng số nguyên `INTEGER` / `BIGINT` (VNĐ); định lượng vật lý (`conversion_factor`, `current_stock`, `min_stock`, `quantity_required`, `quantity_delta`, `stock_after`) và đơn giá vốn trên 1 đơn vị cơ sở (`weighted_avg_cost`, `unit_cost_at_tx`, `unit_cost_snapshot`) dùng `REAL` (SQLite) / `DOUBLE PRECISION` (PostgreSQL) để không mất độ chính xác cho nguyên liệu rẻ (đá, đường, sữa...).
- **Backend Rust (`Axum 0.8` + `SQLx 0.8` — không thêm dependency ngoài):**
  - **Nhà cung cấp, Phiếu nhập hàng (PO) & Công nợ (`backend/src/db/suppliers.rs`, `backend/src/routes/suppliers.rs`):** CRUD NCC (kèm thông tin ngân hàng VietQR & điều khoản công nợ), bảng giá nguyên liệu theo NCC (`PUT /api/suppliers/{id}/ingredients`), tổng hợp công nợ & quá hạn (`/api/suppliers/payables-summary`), lập PO (`PN-YYYYMMDD-0001`), xác nhận nhập kho tính **Giá vốn Bình quân Gia quyền (WAC)** + đặt `due_date` + hỗ trợ `initial_payment`, hủy PO `draft`, và thanh toán công nợ từng đợt/toàn bộ (chặn trả thừa `400`).
  - **Kho nguyên liệu, Xuất hủy, Kiểm kho & Cảnh báo (`backend/src/db/inventory.rs`, `backend/src/routes/inventory.rs`):** CRUD nguyên liệu quy đổi đơn vị (`purchase_unit` ↔ `base_unit`), ghi nhận xuất hủy/hao hụt (`waste_out`), sổ biến động kho phân trang, cảnh báo tồn thấp/tồn âm & lô hàng sắp hết hạn trong 14 ngày (`/api/inventory/alerts`), kiểm kho định kỳ (`KK-YYYYMMDD-01`) tự cân bằng tồn & ghi bút toán `stocktake_adjust`.
  - **Công thức (BOM) & Phân tích Giá vốn (`backend/src/db/recipes.rs`, `backend/src/routes/recipes.rs`):** Thiết lập định mức nguyên liệu theo sản phẩm mặc định (`variant_id IS NULL`) hoặc theo từng `variant_id` (Size), tính tức thời `estimated_cogs`, `gross_profit`, `food_cost_percent`, cảnh báo `high_cost_warning` khi `> 35%`, và báo cáo `GET /api/recipes/cost-analysis` kèm tổng hợp **`theoretical_vs_actual`** (doanh thu, Snapshot COGS, hao hụt `waste_out`, chênh lệch kiểm kho).
  - **Tích hợp nguyên tử vào POS (`backend/src/db/orders.rs`):**
    - Khi đơn hàng được **thanh toán** (`create_order` có `payments` hoặc `pay_order`), trong cùng DB transaction: tra công thức BOM (ưu tiên `(product_id, variant_id)`, fallback `(product_id, variant_id IS NULL)`), cập nhật **`order_items.unit_cost_snapshot = round(sum(quantity_required * weighted_avg_cost))`** (giữ `0` nếu món chưa có công thức — tương thích ngược 100% với Phase 1/2), trừ `ingredients.current_stock` và ghi `inventory_transactions` (`sale_deduct`). **Không chặn bán hàng `400`** khi tồn lý thuyết về `<= 0` (cho phép tồn âm & cảnh báo đỏ).
    - `POST /api/orders/{id}/refund` chấp nhận thêm `restore_inventory: Option<bool>` (mặc định `false`); nếu `true` thì hoàn lại đúng lượng nguyên liệu đã trừ kèm bút toán `refund_restore`.
  - **Concurrency & Lock Ordering:**
    - SQLite: mọi write transaction dùng `pool.begin_with("BEGIN IMMEDIATE").await?`.
    - PostgreSQL: tuân thủ thứ tự advisory lock nghiêm ngặt: **`71001` (orders) `< 71002` (cash_ledger) `< 71003` (shifts) `< 71004` (inventory/PO/stocktake/recipes) `< row locks`**.
  - **Seed dữ liệu mẫu tiếng Việt idempotent (`SEED_DEMO_DATA=true`):**
    - 3 Nhà cung cấp mẫu (`NCC-001` Cà Phê Rang Xay Tây Nguyên, `NCC-002` Sữa & Nguyên Liệu Pha Chế Sài Gòn, `NCC-003` Bao Bì Ly Nhựa Xanh — có sẵn thông tin ngân hàng VietQR).
    - 12 Nguyên liệu thiết yếu (Robusta, Arabica, Sữa đặc, Sữa tươi, Trà đào, Syrup đào, Matcha, Cam sả, Đá viên, Ly nhựa, Nắp cầu, Ống hút) kèm liên kết `supplier_ingredients`.
    - Công thức BOM cho 6 món chủ lực (`CF02` Cà phê sữa đá, `CF03` Bạc xỉu, `ES01` Espresso + override `Double`, `ES04` Latte, `TR01` Trà đào cam sả, `MC01` Matcha Latte).
  - **Mở rộng tương thích ngược `GET /api/dashboard/overview`:** Bổ sung `low_stock_count`, `expiring_batches_count`, `unpaid_payables_total` (`null` cho `cashier`/`barista`).
- **Frontend React 19 + TypeScript + Tailwind CSS v4:**
  - Mở khóa 2 route thật trên `AdminLayout.tsx` & `App.tsx` (chỉ giữ `/roadmap/crm` và `/roadmap/finance` cho Phase 4–5):
    - **`/inventory` (`InventoryPage.tsx`):** 4 tab (**Tồn kho & Cảnh báo**, **Phiếu Nhập hàng (PO)**, **Kiểm kho (Stocktake)**, **Lịch sử & Giá vốn BOM**).
    - **`/suppliers` (`SuppliersPage.tsx`):** KPI công nợ & quá hạn, tab **Công nợ & Thanh toán NCC** (có sinh **mã VietQR động trả nợ NCC**), tab **Danh sách Nhà cung cấp** (CRUD hồ sơ + thông tin VietQR + modal **Bảng giá nguyên liệu theo NCC**).
    - **`RecipeBomModal.tsx` tích hợp ngay trong `/menu` (`MenuPage.tsx`):** nút `Công thức` trên từng món hiển thị tức thời Giá vốn định mức, Lãi gộp, Food Cost % và badge cảnh báo `> 35%`.
    - **Nâng cấp `/orders` (`OrdersPage.tsx`):** Hiển thị thẻ **Snapshot Giá vốn (COGS lúc bán)** cho `admin`/`manager` và checkbox **Hoàn lại nguyên liệu đã trừ vào kho** khi hoàn tiền hóa đơn.
    - **Nâng cấp Dashboard `/` (`OverviewPage.tsx`):** Banner cảnh báo nguyên liệu sắp hết / tồn âm / lô sắp hết hạn và công nợ NCC cho `admin`/`manager`, bấm nhảy thẳng sang `/inventory` và `/suppliers`.

### Chưa triển khai (Ranh giới sang Phase 4–5)
- **Không** có CRM, khách hàng, tích điểm, Voucher / Happy Hour → **Phase 4**.
- **Không** có sổ quỹ đa tài khoản tự động hạch toán dòng tiền, chi phí OPEX, báo cáo P&L, nhân sự/chấm công → **Phase 5**.

---

## 2. Động cơ Giá vốn: Công thức WAC & BOM Snapshot

```mermaid
flowchart LR
    PO["Phiếu nhập hàng (PO) Receive"] -->|"Cộng tồn & tính lại WAC"| ING["ingredients.weighted_avg_cost"]
    ING -->|"Định mức BOM (recipes)"| COST["Ước tính COGS / Food Cost % trên Menu"]
    SALE["POS Thanh toán (create+pay / pay)"] -->|"Trong cùng TX: 71001→71002→71003→71004"| SNAP["order_items.unit_cost_snapshot (CỐ ĐỊNH)"]
    SALE -->|"Trừ tồn (cho phép âm)"| TX["inventory_transactions (sale_deduct)"]
    REF["Hoàn tiền (restore_inventory=true)"] -->|"Hoàn đúng SL đã trừ"| RST["inventory_transactions (refund_restore)"]
    WST["Xuất hủy / Kiểm kho"] --> VAR["waste_out / stocktake_adjust"]
    SNAP --> ANA["Cost Analysis: Theoretical vs Actual"]
    VAR --> ANA
```

### Công thức Bình quân Gia quyền (WAC)
- Nếu `old_stock <= 0`:
  $$\text{new\_wac} = \text{incoming\_unit\_cost\_per\_base}$$
- Ngược lại (`old_stock > 0`):
  $$\text{new\_wac} = \frac{(\text{old\_stock} \times \text{old\_wac}) + (\text{base\_qty} \times \text{incoming\_unit\_cost\_per\_base})}{\text{old\_stock} + \text{base\_qty}}$$
  Trong đó `incoming_unit_cost_per_base = line_total / base_quantity` (giữ chính xác đến 4 chữ số thập phân để không làm tròn lệch nguyên liệu rẻ như đá viên `3.0₫/g`).

### Snapshot Giá vốn (COGS Snapshot)
- Tại thời điểm thanh toán đơn hàng:
  $$\text{unit\_cost\_snapshot} = \text{round}\left(\sum_{r \in \text{BOM}(p, v)} r.\text{quantity\_required} \times \text{ingredient}(r).\text{weighted\_avg\_cost}\right)$$
- Khi nhận lô PO mới ở giá cao hơn sau này, chỉ `ingredients.weighted_avg_cost` và dự toán trên `/menu` đổi — **`order_items.unit_cost_snapshot` của các hóa đơn cũ giữ nguyên bất biến**.

### Cấu trúc File Mới / Cập nhật ở Phase 3

```text
dashboard/
├── backend/
│   ├── migrations/
│   │   ├── sqlite/20261227000004_phase3_inventory_suppliers.sql
│   │   └── postgres/20261227000004_phase3_inventory_suppliers.sql
│   └── src/
│       ├── models/
│       │   ├── inventory.rs     # Suppliers, Ingredients, PO, Payments, Waste, Stocktake, Recipes, Cost Analysis + compute_wac
│       │   ├── common.rs        # Mở rộng tương thích ngược OverviewResponse
│       │   ├── order.rs         # RefundOrderRequest.restore_inventory
│       │   └── mod.rs
│       ├── db/
│       │   ├── time.rs          # format_po_date_prefix (PN-), format_stocktake_date_prefix (KK-), local_date_from_utc
│       │   ├── suppliers.rs     # CRUD NCC, supplier_ingredients, PO create/receive(WAC)/cancel, payments, payables summary
│       │   ├── inventory.rs     # Seed Phase 3 idempotent, CRUD nguyên liệu, waste_out, transactions, alerts, stocktakes
│       │   ├── recipes.rs       # GET/PUT BOM, cost analysis + transactional deduct/restore helpers
│       │   ├── orders.rs        # Tích hợp BOM deduct/snapshot + refund restore + lock order 71001<71002<71003<71004
│       │   └── mod.rs
│       ├── routes/
│       │   ├── suppliers.rs
│       │   ├── inventory.rs
│       │   ├── recipes.rs
│       │   ├── orders.rs        # Ghi audit restore_inventory
│       │   ├── settings.rs      # Bổ sung low_stock_count, expiring_batches_count, unpaid_payables_total
│       │   └── mod.rs
│       └── tests.rs             # +2 integration tests Phase 3 (tổng 14/14 PASS)
├── frontend/
│   └── src/
│       ├── types/index.ts
│       ├── utils/format.ts
│       ├── api/client.ts
│       ├── components/
│       │   └── RecipeBomModal.tsx
│       ├── pages/
│       │   ├── InventoryPage.tsx
│       │   ├── SuppliersPage.tsx
│       │   ├── MenuPage.tsx     # Nút Công thức mở RecipeBomModal
│       │   ├── OrdersPage.tsx   # Thẻ COGS Snapshot + checkbox restore_inventory khi hoàn tiền
│       │   └── OverviewPage.tsx # Banner cảnh báo kho & công nợ NCC
│       ├── layouts/AdminLayout.tsx
│       └── App.tsx
└── docs/
    └── PHASE_3_SUMMARY.md
```

---

## 3. Database Schema (10 Bảng Mới — `20261227000004_phase3_inventory_suppliers.sql`)

| Bảng | Khóa & Ràng buộc chính |
| --- | --- |
| `suppliers` | `id PK`, `code UNIQUE`, `payment_term_days >= 0`, thông tin ngân hàng VietQR (`bank_bin`, `bank_account_no`, `bank_account_name`), `is_active` |
| `ingredients` | `id PK`, `sku UNIQUE`, `base_unit`, `purchase_unit`, `conversion_factor > 0`, `current_stock` (cho phép âm), `min_stock >= 0`, `weighted_avg_cost >= 0`, `last_purchase_price >= 0` |
| `supplier_ingredients` | `PK (supplier_id, ingredient_id)` FK `ON DELETE CASCADE`, `last_unit_price >= 0`, `lead_time_days >= 0` |
| `recipes` | `id PK`, `product_id FK CASCADE`, `variant_id nullable FK CASCADE`, `ingredient_id FK RESTRICT`, `quantity_required > 0`; 2 partial unique index chặn trùng nguyên liệu trên cùng `(product_id, variant_id)` và `(product_id, NULL)` |
| `purchase_orders` | `id PK`, `po_number UNIQUE` (`PN-YYYYMMDD-0001`), `supplier_id FK RESTRICT`, `status IN ('draft','received','cancelled')`, `payment_status IN ('unpaid','partial','paid')`, tiền `>= 0`, `due_date` |
| `purchase_order_items` | `id PK`, `purchase_order_id FK CASCADE`, `ingredient_id FK RESTRICT`, `quantity_in_purchase_unit > 0`, `conversion_factor_snapshot > 0`, `base_quantity > 0`, `unit_price >= 0`, `line_total >= 0`, `batch_number`, `expiry_date` |
| `supplier_payments` | `id PK`, `purchase_order_id FK RESTRICT`, `supplier_id FK RESTRICT`, `amount > 0`, `payment_method`, `fund_source IN ('cash_drawer','main_cash','bank_account')` |
| `inventory_transactions` | `id PK`, `ingredient_id FK RESTRICT`, `tx_type IN ('purchase_in','sale_deduct','refund_restore','waste_out','stocktake_adjust','manual_adjust')`, `quantity_delta`, `stock_after`, `unit_cost_at_tx`, `total_cost`, `reference_type`, `reference_id` |
| `stocktakes` | `id PK`, `stocktake_code UNIQUE` (`KK-YYYYMMDD-01`), `status = 'completed'`, `total_variance_value` |
| `stocktake_items` | `id PK`, `stocktake_id FK CASCADE`, `ingredient_id FK RESTRICT`, `theoretical_stock`, `actual_stock`, `variance_qty`, `unit_cost_snapshot`, `variance_value` |

---

## 4. Danh sách API Endpoints Phase 3

### 4.1. Nhà cung cấp, Phiếu nhập hàng & Công nợ
| HTTP | Endpoint | Role | Mô tả |
| --- | --- | --- | --- |
| `GET`/`POST` | `/api/suppliers` | `admin`, `manager` | Danh sách (Unicode search) & tạo NCC |
| `GET`/`PUT`/`PATCH` | `/api/suppliers/{id}` | `admin`, `manager` | Chi tiết (kèm bảng giá + tổng công nợ) & cập nhật NCC |
| `PUT` | `/api/suppliers/{id}/ingredients` | `admin`, `manager` | Cập nhật bảng giá nguyên liệu & lead time theo NCC |
| `GET` | `/api/suppliers/payables-summary` | `admin`, `manager` | Tổng công nợ phải trả, công nợ quá hạn & chi tiết theo từng NCC |
| `GET`/`POST` | `/api/purchase-orders` | `admin`, `manager` | Danh sách phân trang & lập phiếu nhập `draft` (`PN-YYYYMMDD-0001`) |
| `GET` | `/api/purchase-orders/{id}` | `admin`, `manager` | Chi tiết PO kèm mặt hàng, quy đổi & lịch sử thanh toán |
| `POST` | `/api/purchase-orders/{id}/receive` | `admin`, `manager` | Xác nhận nhập kho (cộng tồn, tính lại **WAC**, cập nhật bảng giá NCC, đặt `due_date`, tùy chọn `initial_payment`) |
| `POST` | `/api/purchase-orders/{id}/cancel` | `admin`, `manager` | Hủy phiếu nhập `draft` |
| `POST` | `/api/purchase-orders/{id}/payments` | `admin`, `manager` | Thanh toán công nợ từng phần/đủ (chặn vượt số còn nợ → `400`, tự đổi `partial`/`paid`) |

### 4.2. Kho nguyên liệu, Xuất hủy, Kiểm kho & Cảnh báo
| HTTP | Endpoint | Role | Mô tả |
| --- | --- | --- | --- |
| `GET` | `/api/ingredients`, `/api/ingredients/{id}` | Mọi user | Xem tồn kho, quy đổi đơn vị, `is_low_stock`, `is_negative_stock`, `stock_value` |
| `POST`/`PUT`/`PATCH` | `/api/ingredients`, `/api/ingredients/{id}` | `admin`, `manager` | Thêm/sửa nguyên liệu & ngưỡng cảnh báo |
| `POST` | `/api/inventory/waste` | `admin`, `manager` | Xuất hủy/hao hụt (`waste_out`), trừ kho & ghi giá trị hao hụt VNĐ |
| `GET` | `/api/inventory/transactions` | `admin`, `manager` | Sổ biến động kho phân trang, lọc theo nguyên liệu/loại GD/ngày |
| `GET` | `/api/inventory/alerts` | Mọi user | Nguyên liệu dưới `min_stock` / tồn âm + lô hàng sắp hết hạn trong 14 ngày |
| `GET`/`POST` | `/api/stocktakes`, `/api/stocktakes/{id}` | `admin`, `manager` | Lập phiếu kiểm kho (`KK-YYYYMMDD-01`), tự tính chênh lệch & cân bằng tồn |

### 4.3. Công thức (BOM) & Phân tích Giá vốn
| HTTP | Endpoint | Role | Mô tả |
| --- | --- | --- | --- |
| `GET` | `/api/products/{id}/recipes` | Mọi user | Lấy công thức mặc định & theo từng Size (kèm `estimated_cogs`, `gross_profit`, `food_cost_percent`, `high_cost_warning > 35%`) |
| `PUT` | `/api/products/{id}/recipes` | `admin`, `manager` | Cập nhật định mức nguyên liệu cho công thức mặc định hoặc 1 Size cụ thể |
| `GET` | `/api/recipes/cost-analysis` | `admin`, `manager` | Bảng biên lợi nhuận toàn thực đơn + `theoretical_vs_actual` |

---

## 5. Quyết định Kỹ thuật Quan trọng & Trade-offs

| Quyết định | Lý do | Lưu ý cho QA / Phase sau |
| --- | --- | --- |
| **1. Cho phép tồn kho âm khi bán POS (`sale_deduct`)** | Đảm bảo không chặn vận hành quầy đông khách khi kho chưa kịp nhập phiếu PO và giữ 100% tương thích ngược với kiểm thử Phase 1/2 | Tồn âm được gắn badge đỏ `Tồn âm` trên `/inventory` và đếm trong `/api/inventory/alerts` + Dashboard |
| **2. Trừ kho & chốt `unit_cost_snapshot` tại thời điểm thanh toán** | Đơn nháp `open` có thể thêm/bớt/tách món nhiều lần nên giữ `unit_cost_snapshot = 0` đến khi thanh toán (giữ 100% `TC-P1-053` PASS) | Toàn bộ đơn `paid` có BOM đều lưu snapshot bất biến |
| **3. Thứ tự khóa PostgreSQL `71001 < 71002 < 71003 < 71004 < row locks`** | Ngăn deadlock tuyệt đối khi POS bán hàng (`pay`), hoàn tiền có `restore_inventory`, nhập kho PO, xuất hủy và kiểm kho chạy đồng thời | `inventory.rs`, `suppliers.rs`, `recipes.rs`, `orders.rs` tuân thủ nghiêm ngặt |
| **4. Reset WAC khi `old_stock <= 0`** | Tránh lỗi toán học hoặc giá vốn âm/vô lý khi kho vừa bị âm do bán trước nhập sau | Đã kiểm chứng riêng bằng Rust test `phase3_bom_snapshot_deduct_refund_waste_stocktake_and_negative_stock_work` |
| **5. `supplier_payments.fund_source` lưu sẵn nguồn chi** | Sẵn sàng đồng bộ sang bảng `fund_accounts` & `financial_transactions` (Sổ quỹ dòng tiền) ở Phase 5 mà không phải đổi API | Hiện hỗ trợ `cash_drawer`, `main_cash`, `bank_account` |
| **6. VietQR trả nợ NCC tái dùng `buildVietQrPreviewUrl`** | Quét QR tự điền đúng ngân hàng, STK, số tiền đợt trả và nội dung `TT PN-xxxx` ngay cả khi thanh toán ngay lúc `receive` hoặc trả nợ từng đợt | Hiện tự động ẩn nếu NCC chưa khai báo ngân hàng |

---

## 6. Kết quả Kiểm tra Đã Chạy Thực Tế

1. **`cd backend && cargo build && cargo test`:**
   - Biên dịch: **0 warnings**, 0 errors.
   - Kết quả: **14 passed; 0 failed** (36.12s — gồm 6 test Phase 0, 4 test Phase 1, 2 test Phase 2 và 2 test Phase 3 mới: `phase3_suppliers_po_wac_and_payables_work`, `phase3_bom_snapshot_deduct_refund_waste_stocktake_and_negative_stock_work`).
2. **`python3 tests/phase0/run_all.py` (Hồi quy Phase 0):**
   - Kết quả: **`TOTAL=92 | PASS=92 | FAIL=0 | SKIP=0`**.
3. **`python3 tests/phase1/run_all.py` (Hồi quy Phase 1):**
   - Kết quả: **`TOTAL=95 | PASS=95 | FAIL=0 | SKIP=0`**.
4. **`python3 tests/phase2/run_all.py` (Hồi quy Phase 2):**
   - Kết quả: **`TOTAL=80 | PASS=79 | FAIL=1 | SKIP=0`** (80,338 ms).
   - **79/79 test chức năng, KDS SSE, RBAC, Ca & bàn giao PIN, Integrity & Restart đều PASS 100%.**
   - Test duy nhất fail là **`TC-P2-001`** (`tests/phase2/test_01_migration_parity.py:210`), do test QA Phase 2 hardcode `assert_eq(len(sqlite_files), 4, "Phase 2 kỳ vọng đúng 4 file migration")` → thực tế nay là `5` file vì đã thêm migration Phase 3 `20261227000004_phase3_inventory_suppliers.sql` (cả 4 migration cũ vẫn giữ nguyên 100% và danh sách file SQLite ↔ PostgreSQL khớp nhau tuyệt đối). Không tự ý sửa file test QA cũ — chờ Coordinator/QA cập nhật `>= 4` như cách `tests/phase1` đã làm (`>= 3`).
5. **`cd frontend && npm run build`:**
   - `tsc -b`: **0 errors**.
   - `vite build`: thành công (`dist/index.html` 0.78 kB, `dist/assets/index-CKWjJ_C4.css` 64.49 kB, `dist/assets/index-jEfBjQmn.js` 1,172.40 kB; còn warning chunk > 500 kB do `recharts` chung bundle).

---

## 7. Checklist Gợi ý cho QA Độc lập Phase 3
- [ ] Parity static & runtime trên **PostgreSQL thật** cho `20261227000004_phase3_inventory_suppliers.sql` (2 partial unique index của `recipes`, kiểu `DOUBLE PRECISION` vs `BIGINT`, và advisory lock order `71001 < 71002 < 71003 < 71004`).
- [ ] Kiểm thử concurrency: nhập kho PO & bán POS cùng 1 nguyên liệu song song không deadlock và `current_stock`/`inventory_transactions` nhất quán.
- [ ] Kiểm thử RBAC đầy đủ: `cashier`/`barista` bị chặn `403` trên `/api/suppliers*`, `/api/purchase-orders*`, `/api/stocktakes*`, `/api/inventory/waste`, `/api/inventory/transactions`, `/api/recipes/cost-analysis`, `POST/PUT /api/ingredients`, `PUT /api/products/{id}/recipes`, nhưng ĐƯỢC phép `GET /api/ingredients`, `GET /api/inventory/alerts`, `GET /api/products/{id}/recipes`.
- [ ] Kiểm thử toán học WAC: nhập lô đầu khi `stock = 0`, nhập lô khi `stock > 0`, nhập lô khi `stock < 0` (reset về giá mới), đổi giá nhập mới không làm đổi `unit_cost_snapshot` của hóa đơn cũ, hoàn tiền có `restore_inventory = true` vs `false`.
- [ ] Kiểm thử UX trực quan trên trình duyệt: tạo NCC có VietQR → cập nhật bảng giá → lập & nhập PO thanh toán 1 phần → trả nợ đợt 2 có hiện mã VietQR → cấu hình BOM trên `/menu` thấy cảnh báo `> 35%` → bán món trên `/pos` thấy trừ kho & snapshot trên `/orders` → xuất hủy & kiểm kho trên `/inventory` → thấy banner cảnh báo kho & công nợ trên `/`.
