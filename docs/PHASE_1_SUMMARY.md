# Tài liệu Kỹ thuật & Hướng dẫn Review — Phase 1
# MVP Vận hành Quán: Thực đơn, Sơ đồ Bàn, POS Cảm ứng, VietQR Động, In Hóa đơn 80mm/58mm & Lưu vết Tiền mặt theo Hóa đơn

> **Dự án:** Hệ thống Quản lý Quán Cà Phê (Cafe Management System)  
> **Commit nền tảng:** `e3800c3` (`main`, Phase 0 đã vượt qua QA độc lập 92/92 PASS)  
> **Trạng thái:** Hoàn thành triển khai & kiểm tra kỹ thuật Phase 1 (chưa commit/push — chờ Coordinator review, QA độc lập Phase 1)  
> **Tài liệu gốc:** [CAFE_MANAGEMENT_PLAN.md](CAFE_MANAGEMENT_PLAN.md) · [PHASE_0_SUMMARY.md](PHASE_0_SUMMARY.md)  
> **Ngôn ngữ / Tiền tệ / Múi giờ mặc định:** Tiếng Việt · `VNĐ (₫)` (số nguyên `INTEGER` / `BIGINT`) · `Asia/Ho_Chi_Minh`

---

## 1. Tổng quan Mục tiêu & Phạm vi Phase 1

### Đã triển khai trong Phase 1
- **Database Migration song song SQLite & PostgreSQL (`20261227000002_phase1_pos_core.sql`):**
  - Bổ sung 13 bảng cốt lõi cho vận hành POS (giữ nguyên 100% các file migration cũ `20260101000001_init.sql` và `20261227000001_phase0_foundation.sql` để tránh lệch checksum):
    - Thực đơn & tùy chọn: `categories`, `products`, `product_variants`, `modifier_groups`, `modifier_options`, `product_modifier_groups`.
    - Khu vực & sơ đồ bàn: `zones`, `cafe_tables`.
    - Đơn hàng, thanh toán & sổ tiền mặt: `orders`, `order_items` (có sẵn `unit_cost_snapshot DEFAULT 0` cho Phase 3 và `kitchen_status DEFAULT 'pending'` cho Phase 2), `order_item_modifiers`, `payments` (có sẵn `shift_id` nullable cho Phase 2), `cash_ledger` (lưu vết dòng tiền mặt gắn `invoice_number` & `running_balance`).
- **Backend Rust (`Axum 0.8` + `SQLx 0.8` — không thêm dependency ngoài):**
  - **Menu API** (`/api/categories`, `/api/products`, `/api/products/{id}/status`, `/api/modifier-groups`, `/api/menu/pos`).
  - **Tables & Zones API** (`/api/zones`, `/api/tables`, `/api/tables/{id}/status`, `/api/tables/{id}/transfer`, `/api/tables/{id}/merge`, `/api/orders/{id}/split`).
  - **POS & Orders API** (`/api/orders`, `/api/orders/{id}`, `/api/orders/{id}/items`, `/api/orders/{id}/items/{item_id}`, `/api/orders/{id}/pay`, `/api/orders/{id}/cancel`, `/api/orders/{id}/refund`).
  - **Cash Ledger API** (`/api/cash-ledger`).
  - **Dashboard APIs** (`GET /api/dashboard/sales-summary` + mở rộng tương thích ngược `GET /api/dashboard/overview`).
  - **Unicode Vietnamese search** (`str::to_lowercase()` ở tầng Rust cho SQLite; `ILIKE` cho PostgreSQL) áp dụng cho `/api/products`, `/api/orders`, `/api/cash-ledger`.
  - **Seed dữ liệu mẫu tiếng Việt idempotent (`SEED_DEMO_DATA=true`):** 5 danh mục, 15 món đặc trưng Việt Nam, Size `S`/`M`/`L` (`Single`/`Double` cho Espresso), 3 nhóm tùy chọn (`Mức đường`, `Mức đá`, `Topping`), 3 khu vực (`Tầng 1`, `Tầng 2`, `Sân vườn`) và 12 bàn.
  - **Integration Tests (`backend/src/tests.rs`):** 9/9 test PASS (5 test Phase 0 cũ + 1 test Unicode Phase 0 + 3 test end-to-end mới cho Phase 1).
- **Frontend React 19 + TypeScript + Vite 6 + Tailwind CSS v4:**
  - Mở khóa & nối route thật trên Sidebar cho Phase 1 (chỉ giữ `/roadmap/:section` cho Phase 2–5):
    - **`/pos`** (`PosPage.tsx`): Màn hình POS cảm ứng chọn danh mục/món, modal chọn Size/Đường/Đá/Topping (`PosItemModal.tsx`), giỏ hàng hỗ trợ `Tại bàn` / `Mang về` / `Giao hàng` (GrabFood/ShopeeFood/BeFood/Tự giao), giảm giá (`%` / `VNĐ`), lưu tạm tại bàn hoặc thanh toán nhanh, modal thanh toán (`PaymentModal.tsx`) hỗ trợ Tiền mặt (gợi ý mệnh giá VNĐ + tiền thối), **VietQR động**, Thẻ/Ví và **Split Payment**, in hóa đơn nhiệt **`80mm`/`58mm`** (`ThermalReceipt.tsx` + `@media print`).
    - **`/tables`** (`TablesPage.tsx`): Sơ đồ bàn trực quan theo khu vực với trạng thái thực tế (`Trống`, `Đang phục vụ`, `Chờ thanh toán`, `Đặt trước`), mã hóa đơn đang mở, thời gian phục vụ, tổng tiền tạm tính, thao tác `Chuyển bàn` / `Ghép bàn` / `Tách đơn` và quản lý CRUD Khu vực & Bàn cho `admin`/`manager`.
    - **`/menu`** (`MenuPage.tsx`): 3 tab `Món uống`, `Danh mục`, `Tùy chọn & Topping`; `barista`/`manager`/`admin` gạt nhanh `Đang bán ↔ Tạm hết`.
    - **`/orders`** (`OrdersPage.tsx`): 2 tab `Lịch sử Hóa đơn` (lọc ngày/trạng thái/kênh/tìm kiếm, xem chi tiết, in lại bill `80mm`/`58mm`, hủy đơn nháp, hoàn tiền hóa đơn có lý do cho `admin`/`manager`) và `Sổ cái Tiền mặt theo Hóa đơn` (KPI tổng thu/hoàn/biến động/số dư két hiện tại + bảng tra cứu minh bạch từng hóa đơn).
    - **`/`** (`OverviewPage.tsx`): Dashboard tổng quan nâng cấp với KPI doanh thu hôm nay, số đơn đã thanh toán, AOV, bàn đang mở, số dư két tiền mặt, biểu đồ Recharts doanh thu 7 ngày, cơ cấu phương thức thanh toán (`PieChart`) và Top món bán chạy hôm nay.
- **Không phá vỡ Phase 0:** Bộ kiểm thử hồi quy `python3 tests/phase0/run_all.py` đạt **92/92 PASS**.

### Chưa triển khai (Ranh giới sang Phase 2–5)
- **Không** có KDS SSE realtime, mở/đóng ca, kiểm đếm mệnh giá VNĐ hay bàn giao ca 2 bên bằng PIN → thuộc **Phase 2**.
- **Không** có kho nguyên liệu, công thức BOM, giá vốn WAC thực tế (cột `unit_cost_snapshot` tạm lưu `0`), nhà cung cấp & công nợ → thuộc **Phase 3**.
- **Không** có CRM, tích điểm, voucher/Happy Hour → thuộc **Phase 4**.
- **Không** có sổ quỹ đa tài khoản, chi phí vận hành, P&L, nhân sự/chấm công → thuộc **Phase 5**.

---

## 2. Kiến trúc & Luồng Thanh toán Nguyên tử

```mermaid
sequenceDiagram
    actor Cashier as Thu ngân
    participant POS as React POS (/pos)
    participant API as Axum API (/api/orders)
    participant DB as Atomic Transaction (SQLite / PG)

    Cashier->>POS: Chọn món + Size/Đường/Đá/Topping + Giảm giá
    alt Lưu tạm tại bàn
        POS->>API: POST /api/orders (payments: [])
        API->>DB: BEGIN -> sinh HD-YYYYMMDD-xxxx -> INSERT orders/items/modifiers -> UPDATE cafe_tables='occupied' -> COMMIT
        API-->>POS: 201 OrderDetail (status='open')
    else Thanh toán (1 phương thức hoặc Split Payment)
        POS->>API: POST /api/orders/{id}/pay (hoặc create + pay)
        API->>DB: BEGIN
        API->>DB: Kiểm tra status='open', có món, sum(payments) == total_amount
        API->>DB: Với mỗi khoản cash: cash_received >= amount, change = cash_received - amount
        API->>DB: UPDATE orders='paid', paid_at=now
        API->>DB: INSERT payments (all methods)
        API->>DB: (Nếu có cash) prev_balance = SUM(net_cash_delta) -> INSERT cash_ledger (sale_cash, running_balance)
        API->>DB: Kiểm tra còn đơn 'open' trên table_id? Nếu không -> UPDATE cafe_tables='available'
        API->>DB: COMMIT
        API-->>POS: 200 OrderDetail (kèm payments & cash_ledger_entries)
        POS->>POS: Hiển thị ThermalReceipt (80mm/58mm + VietQR) sẵn sàng in
    end
```

### Cấu trúc File Mới / Cập nhật ở Phase 1

```text
dashboard/
├── backend/
│   ├── migrations/
│   │   ├── sqlite/20261227000002_phase1_pos_core.sql
│   │   └── postgres/20261227000002_phase1_pos_core.sql
│   └── src/
│       ├── models/
│       │   ├── menu.rs          # Category, Product, Variant, ModifierGroup/Option, PosMenuResponse
│       │   ├── table.rs         # Zone, CafeTableWithOrder, Transfer/Merge/Split DTOs
│       │   ├── order.rs         # Order, OrderItem, Payment, CashLedger, SalesSummary, helpers
│       │   ├── common.rs        # Mở rộng tương thích ngược OverviewResponse
│       │   └── mod.rs
│       ├── db/
│       │   ├── time.rs          # Quy đổi múi giờ cửa hàng (UTC+7), ngày địa phương, prefix HD-YYYYMMDD-
│       │   ├── menu.rs          # CRUD menu/tùy chọn, Unicode search, seed 5 danh mục / 15 món
│       │   ├── tables.rs        # CRUD khu vực/bàn, seed 3 khu vực / 12 bàn, transfer/merge tx
│       │   ├── orders.rs        # create/update/items/split/pay/cancel/refund atomic transactions
│       │   ├── cash_ledger.rs   # Truy vấn sổ cái tiền mặt + tổng hợp kỳ lọc + số dư két hiện tại
│       │   ├── dashboard.rs     # Sales summary 7 ngày, cơ cấu thanh toán, top món bán chạy
│       │   └── mod.rs
│       ├── routes/
│       │   ├── menu.rs
│       │   ├── tables.rs
│       │   ├── orders.rs
│       │   ├── cash_ledger.rs
│       │   ├── settings.rs      # Bổ sung sales_summary & mở rộng overview tương thích ngược
│       │   └── mod.rs
│       └── tests.rs             # +3 integration tests Phase 1 (tổng 9/9 PASS)
├── frontend/
│   └── src/
│       ├── index.css            # Bổ sung @media print cho khổ 80mm / 58mm
│       ├── types/index.ts       # Toàn bộ types Phase 1
│       ├── utils/format.ts      # Labels Phase 1, gợi ý mệnh giá VNĐ, formatTimeVN/Elapsed
│       ├── api/client.ts        # API methods cho Menu, Tables, Orders, CashLedger, SalesSummary
│       ├── components/
│       │   ├── ThermalReceipt.tsx
│       │   ├── PosItemModal.tsx
│       │   └── PaymentModal.tsx
│       ├── pages/
│       │   ├── PosPage.tsx
│       │   ├── TablesPage.tsx
│       │   ├── MenuPage.tsx
│       │   ├── OrdersPage.tsx
│       │   └── OverviewPage.tsx # Nâng cấp KPI & Recharts thực tế
│       ├── layouts/AdminLayout.tsx
│       └── App.tsx
└── docs/
    └── PHASE_1_SUMMARY.md
```

---

## 3. Database Schema (13 Bảng Mới)

Migration `20261227000002_phase1_pos_core.sql` được viết song song cho **SQLite** và **PostgreSQL**:
- Toàn bộ cột tiền tệ: `INTEGER` (SQLite, 64-bit signed) / `BIGINT` (PostgreSQL).
- Toàn bộ cột boolean: `INTEGER ... CHECK (col IN (0, 1))` (SQLite) / `BOOLEAN` (PostgreSQL).
- Toàn bộ cột timestamp: `TEXT` ISO-8601 (SQLite) / `TIMESTAMPTZ` (PostgreSQL).

| Nhóm | Bảng | Ghi chú thiết kế & ràng buộc chính |
| --- | --- | --- |
| Thực đơn | `categories` | `id`, `name`, `description`, `sort_order`, `is_active`, `created_at`, `updated_at` |
| Thực đơn | `products` | `category_id` FK `RESTRICT`, `sku` `UNIQUE` (chuẩn hóa uppercase), `base_price >= 0`, `status IN ('available','out_of_stock','inactive')` |
| Thực đơn | `product_variants` | `product_id` FK `CASCADE`, `price_adjustment`, `is_default`, `sort_order` |
| Thực đơn | `modifier_groups` | `selection_type IN ('single','multiple')`, `is_required`, `sort_order` |
| Thực đơn | `modifier_options` | `group_id` FK `CASCADE`, `price_adjustment`, `is_available`, `sort_order` |
| Thực đơn | `product_modifier_groups` | PK kép `(product_id, group_id)` liên kết N-N với `ON DELETE CASCADE` |
| Bàn | `zones` | Khu vực quán (`Tầng 1`, `Tầng 2`, `Sân vườn`...) |
| Bàn | `cafe_tables` | `zone_id` FK `RESTRICT`, `capacity > 0`, `status IN ('available','occupied','reserved','waiting_payment')` |
| Đơn hàng | `orders` | `invoice_number` `UNIQUE` (`HD-YYYYMMDD-0001`), `channel`, `delivery_source`, `table_id` FK `SET NULL`, `status IN ('open','paid','cancelled','refunded')`, `discount_type/value/amount`, `vat_percent/amount`, `subtotal`, `total_amount`, `created_by`, `paid_at`, `cancelled_at/by/reason` |
| Đơn hàng | `order_items` | Snapshot `product_name_snapshot`, `variant_name_snapshot`, `unit_price`, `unit_cost_snapshot DEFAULT 0` (chờ Phase 3), `quantity > 0`, `line_total`, `kitchen_status` (chờ Phase 2) |
| Đơn hàng | `order_item_modifiers` | Snapshot `group_name_snapshot`, `option_name_snapshot`, `price_adjustment` |
| Thanh toán | `payments` | `method IN ('cash','bank_transfer','card','ewallet')`, `amount > 0`, `cash_received`, `change_given`, `reference_code`, `shift_id` nullable (chờ Phase 2), `cashier_id` |
| Sổ tiền mặt | `cash_ledger` | `order_id`, `invoice_number`, `payment_id`, `shift_id` nullable, `entry_type IN ('sale_cash','refund_cash','adjustment')`, `cash_due`, `cash_received`, `change_given`, `net_cash_delta`, `running_balance`, `cashier_id`, `note`, `created_at` |

---

## 4. Danh sách API Endpoints Phase 1

### 4.1. Thực đơn & Tùy chọn
| HTTP | Endpoint | Role | Mô tả |
| --- | --- | --- | --- |
| `GET` | `/api/menu/pos` | Mọi user | Bundle thực đơn active cho màn hình POS (bỏ `inactive`) |
| `GET` | `/api/categories` | Mọi user | Danh sách danh mục (`?include_inactive=true|false`) |
| `POST`/`PUT`/`PATCH`/`DELETE` | `/api/categories`, `/api/categories/{id}` | `admin`, `manager` | CRUD danh mục (chặn xóa nếu còn món) |
| `GET` | `/api/products`, `/api/products/{id}` | Mọi user | Danh sách & chi tiết món (`?category_id=&status=&search=`) |
| `POST`/`PUT`/`PATCH` | `/api/products`, `/api/products/{id}` | `admin`, `manager` | Tạo/sửa món kèm Size/Variants & `modifier_group_ids` |
| `PATCH` | `/api/products/{id}/status` | `admin`, `manager`, `barista` | Bật/tắt nhanh `available` ↔ `out_of_stock` / `inactive` |
| `GET` | `/api/modifier-groups` | Mọi user | Danh sách nhóm tùy chọn & các lựa chọn |
| `POST`/`PUT`/`PATCH`/`DELETE` | `/api/modifier-groups`, `/api/modifier-groups/{id}` | `admin`, `manager` | CRUD nhóm tùy chọn & options |

### 4.2. Khu vực & Sơ đồ Bàn
| HTTP | Endpoint | Role | Mô tả |
| --- | --- | --- | --- |
| `GET` | `/api/zones` | Mọi user | Danh sách khu vực (`?include_inactive=true|false`) |
| `POST`/`PUT`/`PATCH`/`DELETE` | `/api/zones`, `/api/zones/{id}` | `admin`, `manager` | CRUD khu vực (chặn xóa nếu còn bàn) |
| `GET` | `/api/tables`, `/api/tables/{id}` | Mọi user | Danh sách/chi tiết bàn kèm `active_order_id`, `active_invoice_number`, `opened_at`, `current_total` |
| `POST`/`PUT`/`PATCH` | `/api/tables`, `/api/tables/{id}` | `admin`, `manager` | Thêm/sửa bàn |
| `PATCH` | `/api/tables/{id}/status` | `admin`, `manager`, `cashier` | Cập nhật trạng thái bàn (VD: `reserved` ↔ `available`) |
| `POST` | `/api/tables/{id}/transfer` | `admin`, `manager`, `cashier` | Chuyển đơn đang mở sang bàn đích (transaction nguyên tử) |
| `POST` | `/api/tables/{id}/merge` | `admin`, `manager`, `cashier` | Ghép toàn bộ món sang đơn mở ở bàn đích & hủy đơn nguồn có lý do |

### 4.3. Đơn hàng POS, Thanh toán & Sổ cái Tiền mặt
| HTTP | Endpoint | Role | Mô tả |
| --- | --- | --- | --- |
| `GET` | `/api/orders` | Mọi user | Lịch sử hóa đơn phân trang (`?date=&from_date=&to_date=&status=&channel=&table_id=&search=&page=&page_size=`) |
| `GET` | `/api/orders/{id}` | Mọi user | Chi tiết hóa đơn kèm `items`, `modifiers`, `payments`, `cash_ledger_entries` |
| `POST` | `/api/orders` | `admin`, `manager`, `cashier` | Tạo đơn nháp tại bàn hoặc tạo + thanh toán nhanh (`payments` non-empty) |
| `PUT`/`PATCH` | `/api/orders/{id}` | `admin`, `manager`, `cashier` | Sửa kênh/bàn/giảm giá/ghi chú khi đơn còn `open` |
| `POST` | `/api/orders/{id}/items` | `admin`, `manager`, `cashier` | Thêm món vào đơn đang mở |
| `PUT`/`PATCH`/`DELETE` | `/api/orders/{id}/items/{item_id}` | `admin`, `manager`, `cashier` | Sửa số lượng/ghi chú hoặc xóa món trên đơn đang mở |
| `POST` | `/api/orders/{id}/split` | `admin`, `manager`, `cashier` | Tách món/số lượng sang đơn mới (giữ lại ≥ 1 món ở đơn gốc) |
| `POST` | `/api/orders/{id}/pay` | `admin`, `manager`, `cashier` | Thanh toán 1 hoặc nhiều phương thức (**Split Payment**), ghi `cash_ledger` & giải phóng bàn |
| `POST` | `/api/orders/{id}/cancel` | `admin`, `manager`, `cashier` | Hủy đơn nháp `open` (bắt buộc `reason`) & giải phóng bàn |
| `POST` | `/api/orders/{id}/refund` | `admin`, `manager` | Hoàn tiền hóa đơn `paid` (bắt buộc `reason`), sinh bút toán đảo `refund_cash` trên `cash_ledger` & ghi `audit_logs` |
| `GET` | `/api/cash-ledger` | `admin`, `manager`, `cashier` | Tra cứu sổ cái tiền mặt theo ngày/mã HĐ/thu ngân/loại + tổng thu/hoàn/số dư két hiện tại |
| `GET` | `/api/dashboard/sales-summary` | `admin`, `manager`, `cashier` | Doanh thu hôm nay, số đơn, AOV, bàn đang mở, cơ cấu thanh toán, top món, chuỗi 7 ngày |
| `GET` | `/api/dashboard/overview` | Mọi user | **Giữ nguyên 100% trường Phase 0**, bổ sung `today_revenue`, `paid_orders_today`, `average_order_value`, `open_tables_count`, `active_products_count`, `current_cash_balance` (`null` với `cashier`/`barista` cho KPI tài chính) |

---

## 5. Quyết định Kỹ thuật Quan trọng & Trade-offs

| Quyết định | Lý do | Lưu ý cho phase sau |
| --- | --- | --- |
| **1. `running_balance` tính từ `SUM(net_cash_delta)` trong transaction** | Đảm bảo chính xác tuyệt đối, không bị lệch do tie-breaking timestamp khi có Split Payment hoặc hoàn tiền liên tiếp | Trên PostgreSQL dùng `pg_advisory_xact_lock(71002)` để khóa ghi tuần tự sổ cái tiền mặt; `pg_advisory_xact_lock(71001)` cho số hóa đơn |
| **2. Timestamp `cash_ledger.created_at` đơn điệu tăng (`next_monotonic_ts`)** | Khi nhiều bút toán sinh ra trong cùng 1 ms (VD test tự động), sắp xếp `ORDER BY created_at DESC` luôn phản ánh đúng thứ tự `running_balance` | Rất hữu ích khi đối soát từng dòng trong Phase 2 (`Z-Report`) |
| **3. Múi giờ địa phương không thêm dependency (`db/time.rs`)** | `Asia/Ho_Chi_Minh` cố định UTC+7 (không có DST) nên tính ngày hóa đơn `HD-YYYYMMDD-0001` và ranh giới `[start_utc, end_utc)` chính xác mà không kéo thêm crate nặng | Hỗ trợ sẵn `UTC`, `Asia/Singapore`, `Asia/Tokyo`, mặc định `+07:00` |
| **4. Hoàn tiền (`refund`) chỉ đảo đúng phần thanh toán `cash`** | Nếu hóa đơn trả Split (VD 60k TM + 28k VietQR), hoàn tiền chỉ trừ `60.000₫` khỏi két tiền mặt (`refund_cash`) để két thực tế luôn khớp | Không xóa vật lý `orders` / `payments` / `cash_ledger` |
| **5. `unit_cost_snapshot = 0` & `kitchen_status = 'pending'`** | Sẵn schema & snapshot ngay từ Phase 1 để Phase 2 (KDS) và Phase 3 (WAC/BOM) cắm vào không phải sửa lại bảng cũ | Chưa trừ kho ở Phase 1 |
| **6. In hóa đơn nhiệt bằng CSS `@media print` (`#thermal-receipt-print`)** | Không bị popup blocker như `window.open`, hỗ trợ chuyển tức thì khổ `80mm`/`58mm` và in được trực tiếp trên trình duyệt POS | Đã định dạng monospace, ẩn toàn bộ sidebar/modal khác khi in |
| **7. Bundle size Vite > 500kB warning (`index-*.js` ~992kB)** | Do `recharts` + các màn hình POS/Tables/Menu/Orders chung bundle | Build thành công (`tsc -b` 0 lỗi); có thể code-split bằng `React.lazy` ở Phase 2–3 |

---

## 6. Kết quả Kiểm tra Đã Chạy Thực Tế

1. **`cd backend && cargo build && cargo test`:**
   - Biên dịch: **0 warnings**, 0 errors.
   - Kết quả: **9 passed; 0 failed** (gồm 6 test Phase 0 + 3 test Phase 1: `phase1_menu_crud_rbac_and_vietnamese_search_work`, `phase1_tables_transfer_merge_and_split_order_work`, `phase1_pos_split_payment_cash_ledger_refund_and_dashboard_work`).
2. **`python3 tests/phase0/run_all.py` (Hồi quy Phase 0):**
   - Kết quả: **`TOTAL=92 | PASS=92 | FAIL=0 | SKIP=0`** (126.8s trên SQLite cô lập).
3. **`cd frontend && npm run build`:**
   - `tsc -b`: **0 errors**.
   - `vite build`: thành công (`dist/index.html` 0.78 kB, `dist/assets/index-C247iv3e.css` 56.34 kB, `dist/assets/index-CIeSvOEj.js` 992.64 kB).

---

## 7. Checklist Gợi ý cho QA Độc lập Phase 1
- [ ] Parity static & runtime trên **PostgreSQL thật** cho `20261227000002_phase1_pos_core.sql` (đã viết song song 13 bảng, nhưng môi trường hiện tại chưa chạy container PostgreSQL).
- [ ] Đồng thời (concurrency) tạo hóa đơn & thanh toán tiền mặt song song → xác nhận không trùng `invoice_number` và `running_balance` không lệch.
- [ ] Toàn vẹn RBAC Phase 1: `cashier` bị chặn `403` trên `/api/categories` POST, `/api/products` POST, `/api/products/{id}/status`, `/api/orders/{id}/refund`; `barista` bật/tắt được `/api/products/{id}/status` nhưng bị chặn `403` trên `/api/cash-ledger`, `/api/orders` POST, `/api/dashboard/sales-summary`.
- [ ] Kiểm thử edge cases: giảm giá `percent > 100`, `fixed > subtotal`, tách toàn bộ món trong đơn gốc (bị chặn), ghép bàn vào bàn trống (bị chặn), hoàn tiền hóa đơn `open`/`cancelled`/`refunded` (bị chặn), thanh toán kết hợp lệch tổng (bị chặn), tiền khách đưa nhỏ hơn cần thu (bị chặn).
- [ ] Kiểm thử UX trực quan trên trình duyệt: POS cảm ứng, chọn Size/Đường/Đá/Topping, VietQR động tải đúng số tiền + mã `HD-...`, in thử hóa đơn `80mm`/`58mm` (`Cmd+P`), chuyển/ghép/tách bàn, sổ cái tiền mặt.
