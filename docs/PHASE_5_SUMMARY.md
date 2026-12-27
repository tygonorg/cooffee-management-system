# Tài liệu Kỹ thuật & Hướng dẫn Review — Phase 5
# Quản lý Tài chính Chuyên nghiệp (Sổ quỹ Đa tài khoản, Định phí/Biến phí, P&L & Điểm hòa vốn), Phân tích Chuyên sâu & Nhân sự / Chấm công

> **Dự án:** Hệ thống Quản lý Quán Cà Phê (Cafe Management System)  
> **Commit nền tảng:** `c588cfd` (`main`, Phase 0 `92/92`, Phase 1 `95/95`, Phase 2 `80/80`, Phase 3 `76/76`, Phase 4 `68/68` = **411/411 PASS**)  
> **Trạng thái:** Hoàn thành triển khai & kiểm tra kỹ thuật Phase 5 (**chưa commit/push** — chờ Coordinator review & QA độc lập Phase 5)  
> **Tài liệu gốc:** [CAFE_MANAGEMENT_PLAN.md](CAFE_MANAGEMENT_PLAN.md) · [PHASE_0_SUMMARY.md](PHASE_0_SUMMARY.md) · [PHASE_1_SUMMARY.md](PHASE_1_SUMMARY.md) · [PHASE_2_SUMMARY.md](PHASE_2_SUMMARY.md) · [PHASE_3_SUMMARY.md](PHASE_3_SUMMARY.md) · [PHASE_4_SUMMARY.md](PHASE_4_SUMMARY.md)  
> **Ngôn ngữ / Tiền tệ / Múi giờ mặc định:** Tiếng Việt · `VNĐ (₫)` · `Asia/Ho_Chi_Minh`

---

## 1. Tổng quan Mục tiêu & Phạm vi Phase 5

### Đã triển khai trong Phase 5
- **Database Migration song song SQLite & PostgreSQL (`20261227000006_phase5_finance_hr_reports.sql`):**
  - Giữ nguyên 100% 6 file migration cũ (`20260101000001_init.sql` → `20261227000005_phase4_crm_loyalty_promotions.sql`).
  - Tạo 7 bảng mới: `fund_accounts`, `financial_transactions`, `expense_categories`, `expenses`, `staff_profiles`, `work_schedules`, `attendances`.
  - Toàn bộ số tiền dùng **số nguyên** (`INTEGER` trên SQLite / `BIGINT` trên PostgreSQL), đơn vị `VNĐ`. Các cột số đếm/phút/giờ/ngày (`sort_order`, `recurrence_day`, `amortize_months`, `standard_hours_per_month`, `worked_minutes`) dùng `INTEGER` trên cả 2 driver để khớp kiểu Rust `i32`.
- **Backend Rust (`Axum 0.8` + `SQLx 0.8` — không thêm dependency ngoài):**
  - **Sổ quỹ Đa tài khoản & Chi phí (`backend/src/models/finance.rs`, `backend/src/db/finance.rs`, `backend/src/routes/finance.rs`):**
    - Quản lý 4 tài khoản quỹ (`CASH_DRAWER`, `MAIN_CASH`, `BANK_ACCOUNT`, `EWALLET_DELIVERY`), chuyển quỹ nội bộ nguyên tử (chặn trùng quỹ / số tiền `<= 0` / vượt số dư → `400`, ghi cặp `transfer_out` + `transfer_in` và `audit_logs`), thu/chi thủ công có lý do bắt buộc, tra cứu lịch sử dòng tiền có lọc & tìm kiếm Unicode tiếng Việt (`str::to_lowercase()` ở SQLite / `ILIKE` ở PostgreSQL).
    - Quản lý danh mục chi phí Định phí / Biến phí và CRUD phiếu chi (`CP-YYYYMMDD-0001`) hỗ trợ chi phí định kỳ (`is_recurring`, `recurrence_day` 1–28) và **phân bổ chi phí trả trước theo tháng (`amortize_months`)**. Tạo phiếu chi có `fund_account_id` tự động trừ số dư quỹ (`outflow` `operating_expense`); sửa hoặc xóa phiếu chi có gắn quỹ tự động ghi bút toán hoàn quỹ (`inflow` `operating_expense`, `reference_type = 'expense_refund'`) để bảo toàn tính bất biến của sổ quỹ.
  - **Tự động đồng bộ dòng tiền từ Phase 1–3 (an toàn khi `SEED_DEMO_DATA=false`):**
    - `orders.rs`: thanh toán `bank_transfer` → `inflow` vào `BANK_ACCOUNT` (`pos_bank_sale`); `card`/`ewallet` → `inflow` vào `EWALLET_DELIVERY` (`pos_card_sale`/`pos_ewallet_sale`); hoàn tiền phi tiền mặt → `outflow` tương ứng (`pos_refund`).
    - `shifts.rs`: `cash_drop` trong ca hoặc `cash_dropped_to_safe > 0` khi đóng ca → ghi cặp chuyển quỹ `transfer_out` (`CASH_DRAWER`) + `transfer_in` (`MAIN_CASH`) với `category = 'shift_cash_drop'` (fallback `inflow` vào `MAIN_CASH` nếu chỉ có `MAIN_CASH`).
    - `suppliers.rs`: thanh toán ngay lúc `receive` và `POST /api/purchase-orders/{id}/payments` → ghi `outflow` (`supplier_payment`) vào tài khoản tương ứng `fund_source` (`cash_drawer` → `CASH_DRAWER`, `main_cash` → `MAIN_CASH`, `bank_account` → `BANK_ACCOUNT`).
    - **Quan trọng:** mọi helper auto-sync đều **tự bỏ qua êm ái (`Ok(false)`) khi `fund_account` tương ứng không tồn tại**, đảm bảo không bao giờ phát sinh `500`/`404` khi chạy với `SEED_DEMO_DATA=false`. Các bút toán tự động hoàn tiền/nộp ca/trả NCC cũng không chặn lỗi âm quỹ để giữ 100% tương thích ngược Phase 0–4.
  - **Báo cáo P&L Chuẩn Quản trị & Điểm hòa vốn (`GET /api/finance/pnl`):**
    - Tách bạch 2 bức tranh: **Dòng tiền thực có (Cash Flow)** trên `fund_accounts` vs **Kết quả kinh doanh (P&L Statement)**.
    - Đầy đủ chỉ tiêu doanh thu gộp/thuần, tách 3 loại giảm giá (thủ công, KM, đổi điểm), COGS snapshot từ BOM + hao hụt kho (`waste_out` & chênh lệch âm `stocktake_adjust`), lợi nhuận gộp (%), OPEX Định phí/Biến phí có tính phân bổ `amortize_months`, lợi nhuận ròng (%), **Điểm hòa vốn kỳ & theo ngày**, chuỗi `daily_series`, và `estimated_payroll` hiển thị tham chiếu tách riêng.
  - **Phân tích Chuyên sâu & Xuất CSV (`backend/src/models/reports.rs`, `backend/src/db/reports.rs`, `backend/src/routes/reports.rs`):**
    - **Menu Engineering** (`star`, `plowhorse`, `puzzle`, `dog`), **Doanh thu khung giờ 24h VN**, **Hiệu suất nhân viên**.
    - **Xuất CSV UTF-8 BOM (`\u{FEFF}`)** tương thích Microsoft Excel cho 6 loại báo cáo: `pnl`, `orders`, `cash_ledger`, `menu_engineering`, `payables`, `payroll`; escape chuẩn RFC 4180 kèm phòng chống CSV formula injection (`=`, `+`, `-`, `@`, `\t`, `\r` cho giá trị chuỗi không phải số).
  - **Nhân sự, Phân ca & Chấm công (`backend/src/models/hr.rs`, `backend/src/db/hr.rs`, `backend/src/routes/hr.rs`):**
    - Hồ sơ lương nhân sự (`staff_profiles`), lịch phân ca tuần (`work_schedules`), chấm công vào/ra ca hỗ trợ cả phiên đăng nhập (`web`) và **mã PIN nhanh tại quầy (`pin`)** — sai PIN trả `400` / sai quyền `403` (KHÔNG trả `401`), tuyệt đối không ghi plaintext PIN vào `audit_logs`, chặn chấm công trùng phiên mở (`409 Conflict`), tự tính `worked_minutes` khi ra ca và tổng hợp bảng công / lương ước tính (`payroll-summary`).
  - **Concurrency & Lock Ordering:**
    - SQLite: mọi write transaction dùng `pool.begin_with("BEGIN IMMEDIATE").await?`.
    - PostgreSQL: thứ tự advisory lock nghiêm ngặt **`71001` (orders) `< 71002` (cash_ledger) `< 71003` (shifts) `< 71004` (inventory/PO) `< 71005` (crm/promotions) `< 71006` (finance/hr) `< row locks`**.
  - **Seed dữ liệu mẫu tiếng Việt idempotent (`SEED_DEMO_DATA=true`):**
    - 4 tài khoản quỹ (`CASH_DRAWER` 2.000.000₫, `MAIN_CASH` 20.000.000₫, `BANK_ACCOUNT` 50.000.000₫, `EWALLET_DELIVERY` 5.000.000₫).
    - 8 danh mục chi phí (Định phí: Mặt bằng, Lương cứng, Internet & Phần mềm, Khấu hao máy pha; Biến phí: Điện & Nước, Marketing, Bao bì & Vật tư phụ, Bảo trì & Sửa chữa).
    - 4 hồ sơ lương mẫu `staff_profiles` cho `admin`, `manager`, `cashier`, `barista`.
- **Frontend React 19 + TypeScript + Tailwind CSS v4:**
  - Mở khóa toàn bộ route thật và **xóa hoàn toàn mọi link `/roadmap/...` trên Sidebar (`AdminLayout.tsx`) & `App.tsx`**:
    - **`/finance` (`FinancePage.tsx`, `admin`/`manager`):** 4 tab (**Báo cáo P&L & Hòa vốn** kèm biểu đồ Recharts `ComposedChart`, thanh tiến độ hòa vốn & nút xuất CSV; **Sổ quỹ & Dòng tiền** với 4 thẻ số dư, modal Chuyển quỹ & Thu/Chi thủ công, bảng lọc phân trang; **Chi phí vận hành** CRUD phiếu chi Định/Biến phí + phân bổ tháng + thêm danh mục; **Báo cáo chuyên sâu** với ma trận Menu Engineering, biểu đồ 24h cao điểm, bảng hiệu suất nhân viên & thanh xuất CSV 6 báo cáo).
    - **`/hr` (`HrPage.tsx`, mọi vai trò):** Trạm **Chấm công nhanh** (1 chạm cho user đăng nhập hoặc nhập mã PIN 4–6 số tại quầy), tab **Lịch phân ca tuần** (lưới 7 ngày theo nhân viên, tạo/xóa ca cho `admin`/`manager`), tab **Chấm công & Bảng công / Lương** (chỉnh hồ sơ lương & xuất CSV bảng lương).

---

## 2. Công thức Tài chính, Phân bổ Chi phí, Menu Engineering & Bảng lương

### 2.1. Báo cáo Kết quả Kinh doanh (P&L) & Điểm hòa vốn
```mermaid
flowchart TD
    GS["Doanh thu gộp (gross_sales = Σ subtotal đơn paid)"] --> DISC["(-) Tổng giảm giá (tay + KM + đổi điểm, trần = subtotal)"]
    DISC --> NR["Doanh thu thuần (net_revenue)"]
    NR --> COGS["(-) Tổng giá vốn (cogs_from_sales + waste_out + stocktake âm)"]
    COGS --> GP["Lợi nhuận gộp (gross_profit) & Biên LN gộp (%)"]
    GP --> OPEX["(-) OPEX (fixed_expenses + variable_expenses đã phân bổ)"]
    OPEX --> NP["Lợi nhuận ròng (net_profit) & Tỷ suất LN ròng (%)"]
    NR --> CM["Số dư đảm phí = net_revenue - total_cogs - variable_expenses"]
    CM --> BE["Điểm hòa vốn kỳ = fixed_expenses / (CM / net_revenue)"]
```
- `cogs_from_sales = Σ (order_items.unit_cost_snapshot × order_items.quantity)` của đơn `paid` trong kỳ `[from, to]`.
- `inventory_waste_cost = Σ |total_cost|` của `inventory_transactions` có `tx_type = 'waste_out'` hoặc `('stocktake_adjust' AND quantity_delta < 0)` trong kỳ.
- `contribution_margin = net_revenue - total_cogs - variable_expenses`.
- `contribution_margin_ratio = contribution_margin / net_revenue` (khi `net_revenue > 0`).
- `break_even_revenue = round(fixed_expenses / contribution_margin_ratio)` khi `contribution_margin_ratio > 0` và `fixed_expenses > 0` (ngược lại `0`).
- `daily_break_even_revenue = round(break_even_revenue / days_count)`.
- `estimated_payroll` tính từ `attendances` + `staff_profiles` được trả về tách riêng để tham chiếu, **không cộng trùng** vào `total_opex` (vì chi lương thực trả được hạch toán qua phiếu chi `FIXED_SALARY`).

### 2.2. Phân bổ Chi phí Trả trước theo Tháng (`amortize_months`)
- Với `amortize_months = 1`: ghi nhận 100% `amount` vào `expense_date` nếu nằm trong `[from, to]`.
- Với `amortize_months > 1` (theo chuẩn kế toán quản trị căn theo tháng dương lịch — **calendar-month-aligned**):
  - Chia `amount` thành `amortize_months` phần bằng nhau (phần dư nguyên cộng vào các tháng đầu) cho `amortize_months` tháng liên tiếp bắt đầu từ `(expense_date.year, expense_date.month)`.
  - Ví dụ: thuê mặt bằng `90.000.000₫`, `expense_date = 2026-12-01` (hoặc bất kỳ ngày nào trong tháng 12), `amortize_months = 3` → tháng `12/2026` nhận **`30.000.000₫`**, tháng `01/2027` nhận **`30.000.000₫`**, tháng `02/2027` nhận **`30.000.000₫`**, toàn quý nhận **`90.000.000₫`**.
  - Khi kỳ báo cáo chỉ phủ một phần của tháng, phân bổ theo tỷ lệ số ngày giao nhau `overlap_days / days_in_month`, và dàn đều vào `daily_series` để `Σ daily_series.opex == total_opex` chính xác tới từng `₫`.

### 2.3. Ma trận Menu Engineering (Kasavana–Smith)
- `avg_quantity_threshold = total_quantity_sold / số_món_đã_bán`.
- `avg_unit_margin_threshold = total_gross_profit / total_quantity_sold` (bình quân gia quyền theo sản lượng).
- `unit_margin = avg_unit_price - avg_unit_cost` của từng món:
  - `star` (Ngôi sao): sản lượng `>= TB` & lãi gộp/ly `>= TB`.
  - `plowhorse` (Bò sữa): sản lượng `>= TB` & lãi gộp/ly `< TB`.
  - `puzzle` (Tiềm năng): sản lượng `< TB` & lãi gộp/ly `>= TB`.
  - `dog` (Cần xem xét): sản lượng `< TB` & lãi gộp/ly `< TB`.

### 2.4. Bảng công & Quỹ lương Ước tính (`compute_estimated_wage`)
- `part_time`: `base_pay = round((worked_minutes / 60) × hourly_rate)`.
- `full_time`: `effective_hourly = hourly_rate > 0 ? hourly_rate : monthly_salary / standard_hours_per_month`, `base_pay = round((worked_minutes / 60) × effective_hourly)`.
- `allowance_pay = (session_count > 0 && monthly_allowance > 0) ? round(monthly_allowance × min(period_days / 30, 1.0)) : 0`.
- `estimated_wage = base_pay + allowance_pay`.

---

## 3. Database Schema Phase 5 (`20261227000006_phase5_finance_hr_reports.sql`)

| Bảng | Khóa & Ràng buộc chính |
| --- | --- |
| `fund_accounts` | `id PK`, `code UNIQUE`, `account_type IN ('cash_drawer','main_cash','bank_account','ewallet')`, `opening_balance`, `current_balance`, `is_active` |
| `financial_transactions` | `id PK`, `fund_account_id FK RESTRICT`, `tx_type IN ('inflow','outflow','transfer_in','transfer_out')`, `category IN (10 giá trị)`, `amount > 0`, `balance_after`, `tx_date`, `created_by FK SET NULL` |
| `expense_categories` | `id PK`, `code UNIQUE`, `cost_type IN ('fixed','variable')`, `is_active`, `sort_order` |
| `expenses` | `id PK`, `expense_code UNIQUE` (`CP-YYYYMMDD-0001`), `category_id FK RESTRICT`, `fund_account_id nullable FK SET NULL`, `amount > 0`, `cost_type`, `expense_date`, `is_recurring`, `recurrence_day 1..28`, `amortize_months >= 1` |
| `staff_profiles` | `user_id PK FK users(id) CASCADE`, `employment_type IN ('full_time','part_time')`, `hourly_rate >= 0`, `monthly_salary >= 0`, `monthly_allowance >= 0`, `standard_hours_per_month > 0` |
| `work_schedules` | `id PK`, `user_id FK CASCADE`, `work_date`, `shift_name IN ('morning','afternoon','evening','full')`, `start_time`, `end_time`, `created_by FK SET NULL` |
| `attendances` | `id PK`, `user_id FK CASCADE`, `work_date`, `clock_in_at`, `clock_out_at nullable`, `worked_minutes >= 0`, `clock_in_method IN ('pin','web')` |

---

## 4. Danh sách API Endpoints Phase 5

| Nhóm | HTTP | Endpoint | Role | Mô tả |
| --- | --- | --- | --- | --- |
| Sổ quỹ | `GET` | `/api/finance/fund-accounts` | `admin`, `manager` | Danh sách số dư 4 tài khoản quỹ |
| Sổ quỹ | `POST` | `/api/finance/fund-accounts/transfer` | `admin`, `manager` | Chuyển quỹ nội bộ nguyên tử (`transfer_out` + `transfer_in`) |
| Sổ quỹ | `POST` | `/api/finance/transactions/manual` | `admin`, `manager` | Thu/Chi thủ công có lý do |
| Sổ quỹ | `GET` | `/api/finance/transactions` | `admin`, `manager` | Lịch sử dòng tiền phân trang, lọc quỹ/loại/danh mục/ngày/tìm Unicode |
| Chi phí | `GET`/`POST` | `/api/finance/expense-categories` | `admin`, `manager` | Danh sách & tạo danh mục Định phí / Biến phí |
| Chi phí | `GET`/`POST` | `/api/finance/expenses` | `admin`, `manager` | Danh sách phân trang & tạo phiếu chi (tự trừ quỹ nếu chọn) |
| Chi phí | `PUT`/`PATCH`/`DELETE` | `/api/finance/expenses/{id}` | `admin`, `manager` | Sửa / xóa phiếu chi (tự động hoàn quỹ nếu có gắn quỹ) |
| P&L | `GET` | `/api/finance/pnl?from=&to=` | `admin`, `manager` | Báo cáo Lãi/Lỗ quản trị, phân bổ chi phí & Điểm hòa vốn |
| Báo cáo | `GET` | `/api/reports/menu-engineering?from=&to=` | `admin`, `manager` | Phân loại `star`/`plowhorse`/`puzzle`/`dog` |
| Báo cáo | `GET` | `/api/reports/hourly-sales?from=&to=` | `admin`, `manager` | Doanh thu & số đơn theo 24 khung giờ VN |
| Báo cáo | `GET` | `/api/reports/staff-performance?from=&to=` | `admin`, `manager` | Số đơn, doanh thu, TB/đơn, hủy/hoàn theo nhân viên |
| CSV | `GET` | `/api/reports/export.csv?report=&from=&to=` | `admin`, `manager` | Xuất CSV UTF-8 BOM (`pnl\|orders\|cash_ledger\|menu_engineering\|payables\|payroll`) |
| Nhân sự | `GET`/`PUT`/`PATCH` | `/api/hr/staff-profiles`, `/{user_id}` | `admin`, `manager` | Xem & cập nhật hồ sơ lương nhân sự |
| Phân ca | `GET` | `/api/hr/schedules?from=&to=` | Mọi user | Xem lịch phân ca tuần (`admin`/`manager` lọc theo `user_id`) |
| Phân ca | `POST`/`DELETE` | `/api/hr/schedules`, `/{id}` | `admin`, `manager` | Tạo & xóa lịch phân ca |
| Chấm công | `POST` | `/api/hr/attendance/clock-in`, `/clock-out` | Mọi user | Chấm công web hoặc PIN nhanh (`400` nếu sai PIN, `409` nếu trùng phiên mở) |
| Chấm công | `GET` | `/api/hr/attendance?from=&to=` | Mọi user | Nhân viên xem của mình; `admin`/`manager` xem toàn bộ |
| Bảng lương | `GET` | `/api/hr/payroll-summary?from=&to=` | `admin`, `manager` | Tổng giờ công, số buổi & lương ước tính từng nhân viên |

---

## 5. Kết quả Kiểm tra Đã Chạy Thực Tế

1. **`cd backend && cargo build && cargo test`:**
   - Biên dịch: **0 warnings**, 0 errors.
   - Kết quả: **19 passed; 0 failed** (37.11s — gồm 6 test Phase 0, 4 test Phase 1, 2 test Phase 2, 2 test Phase 3, 2 test Phase 4 và **3 test Phase 5 mới**: `phase5_fund_accounts_autosync_and_no_seed_safety_work`, `phase5_expenses_amortization_pnl_breakeven_and_reports_csv_work`, `phase5_hr_profiles_schedules_pin_attendance_and_payroll_work`).
2. **Hồi quy 5 bộ black-box Phase 0–4 (`411/411 PASS`):**
   - `python3 -B tests/phase0/run_all.py` → **`TOTAL=92 | PASS=92 | FAIL=0 | SKIP=0`** (`EXIT_phase0=0`).
   - `python3 -B tests/phase1/run_all.py` → **`TOTAL=95 | PASS=95 | FAIL=0 | SKIP=0`** (`EXIT_phase1=0`).
   - `python3 -B tests/phase2/run_all.py` → **`TOTAL=80 | PASS=80 | FAIL=0 | SKIP=0`** (`EXIT_phase2=0`).
   - `python3 -B tests/phase3/run_all.py` → **`TOTAL=76 | PASS=76 | FAIL=0 | SKIP=0`** (`EXIT_phase3=0`).
   - `python3 -B tests/phase4/run_all.py` → **`TOTAL=68 | PASS=68 | FAIL=0 | SKIP=0`** (`EXIT_phase4=0`).
3. **`cd frontend && npm run build`:**
   - `tsc -b`: **0 errors**.
   - `vite build`: thành công (`dist/index.html` 0.78 kB, `dist/assets/index-ku3Rnl2J.css` 69.69 kB, `dist/assets/index-Dr0PGOaz.js` 1,362.52 kB; cảnh báo chunk > 500 kB do bundle chung `recharts`).

---

## 6. Checklist Gợi ý cho QA Độc lập Phase 5
- [ ] Parity static & runtime trên **PostgreSQL thật** cho `20261227000006_phase5_finance_hr_reports.sql` và kiểm chứng thứ tự lock `71001 < 71002 < 71003 < 71004 < 71005 < 71006 < row locks`.
- [ ] An toàn `SEED_DEMO_DATA=false`: thanh toán chuyển khoản/thẻ/ví POS, hoàn tiền phi tiền mặt, `cash_drop`/chốt ca `cash_dropped_to_safe`, và thanh toán công nợ NCC đều không lỗi `500`/`404` khi `fund_accounts` trống.
- [ ] RBAC chặt: `cashier`/`barista` luôn `403` trên `/api/finance/*`, `/api/reports/*`, `/api/hr/staff-profiles*`, `/api/hr/payroll-summary`, `POST/DELETE /api/hr/schedules*`; `cashier`/`barista` vẫn xem được lịch & chấm công của chính mình.
- [ ] Sổ quỹ: chuyển quỹ trùng/vượt số dư trả `400`; chuyển quỹ hợp lệ tạo cặp `transfer_out`/`transfer_in` cân bằng tổng tiền; xóa/sửa phiếu chi có gắn quỹ hoàn lại đúng số dư.
- [ ] P&L & Phân bổ `amortize_months`: chi phí trả trước 3 tháng chia đúng từng tháng, `Σ daily_series.opex == total_opex`, đối chiếu `gross_sales`, 3 cột giảm giá, `cogs_from_sales`, `inventory_waste_cost`, `break_even_revenue`.
- [ ] Báo cáo & CSV: Menu Engineering đủ 4 nhóm, 24 khung giờ VN, UTF-8 BOM `\uFEFF`, RFC 4180 & chống formula injection cho cả 6 báo cáo.
- [ ] Chấm công PIN: sai PIN trả `400` (không `401`), không lộ plaintext PIN trong `audit_logs`, chặn trùng phiên mở `409 Conflict`, tính `worked_minutes` & lương ước tính.
- [ ] Giao diện trình duyệt: kiểm tra `/finance` (4 tab), `/hr` (chấm công 1 chạm & PIN, lưới lịch tuần, bảng công/lương), xác nhận Sidebar không còn link `/roadmap/...`.
