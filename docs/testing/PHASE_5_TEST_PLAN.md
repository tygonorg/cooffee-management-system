# Kế hoạch Kiểm thử & Danh sách Test Cases — Phase 5
# Quản lý Tài chính Chuyên nghiệp (Sổ quỹ Đa tài khoản, Định/Biến phí, P&L & Điểm hòa vốn), Phân tích Chuyên sâu, Xuất CSV & Nhân sự / Chấm công PIN

> **Mã tài liệu:** `QA-PLAN-P5-v1.0`  
> **Phạm vi:** Phase 5 — Sổ quỹ đa tài khoản & tự động đồng bộ dòng tiền (`/api/finance/fund-accounts*`, `/api/finance/transactions*`), danh mục & phiếu chi Định phí/Biến phí có phân bổ `amortize_months` (`/api/finance/expense-categories`, `/api/finance/expenses*`), báo cáo P&L quản trị & điểm hòa vốn (`/api/finance/pnl`), phân tích chuyên sâu & xuất CSV UTF-8 BOM (`/api/reports/*`), nhân sự, phân ca, chấm công web/PIN & bảng lương (`/api/hr/*`)  
> **Commit nền tảng:** `6c91f42` (`main`)  
> **Tài liệu tham chiếu:** [PHASE_5_SUMMARY.md](../PHASE_5_SUMMARY.md) · [PHASE_4_TEST_PLAN.md](PHASE_4_TEST_PLAN.md) · [CAFE_MANAGEMENT_PLAN.md](../CAFE_MANAGEMENT_PLAN.md)  
> **Bộ test tự động đi kèm:** [tests/phase5/README.md](../../tests/phase5/README.md)  
> **Trạng thái thực thi:** Thiết kế hoàn tất (chưa chạy nghiệm thu final; đã qua `py_compile`, AST check `assert_true` và `--static-only`)

---

## 1. Thông tin Chung, Mục tiêu & Phạm vi

### 1.1. Mục tiêu Kiểm thử
1. Xác minh độc lập (black-box qua HTTP API, raw SQLite cô lập và kiểm tra tĩnh DDL migration) toàn bộ hợp đồng nghiệp vụ, số nguyên tiền tệ (`INTEGER`↔`BIGINT`), phân quyền RBAC và bảo mật của **Phase 5**.
2. Kiểm chứng **an toàn `SEED_DEMO_DATA=false`**: toàn bộ luồng auto-sync dòng tiền (POS `bank_transfer`/`card`/`ewallet`, hoàn tiền phi tiền mặt, `cash_drop` / chốt ca `cash_dropped_to_safe > 0`, thanh toán công nợ NCC `receive` & `/payments`) không phát sinh lỗi `500`/`404` khi `fund_accounts` trống.
3. Kiểm chứng **độ chính xác toán học từng đồng VNĐ** trên:
   - Sổ quỹ đa tài khoản (`transfer_out` + `transfer_in`, `balance_after`, bất biến `opening + inflow - outflow == current_balance`).
   - Phân bổ chi phí trả trước theo tháng dương lịch (`amortize_months = 3`, cả chia đều, chia có phần dư và cắt giữa tháng theo `overlap_days / days_in_month`).
   - Báo cáo P&L quản trị (`gross_sales`, 3 cột giảm giá, `net_revenue`, `cogs_from_sales` từ BOM snapshot, `inventory_waste_cost` gồm `waste_out` + `stocktake_adjust` âm, `gross_profit`, `fixed_expenses`/`variable_expenses`, `net_profit`, `break_even_revenue`, `daily_break_even_revenue`, `estimated_payroll` tham chiếu không cộng trùng, `daily_series`).
   - Ma trận Menu Engineering (Kasavana–Smith đủ 4 nhóm `star`/`plowhorse`/`puzzle`/`dog`), khung giờ 24h VN (`00:00`..`23:00`), hiệu suất nhân viên & bảng lương (`part_time` theo giờ / `full_time` quy đổi lương tháng + phụ cấp tỷ lệ).
4. Kiểm chứng **bảo mật & xuất CSV**:
   - Xuất đủ 6 báo cáo CSV (`pnl`, `orders`, `cash_ledger`, `menu_engineering`, `payables`, `payroll`) có **UTF-8 BOM (`\xef\xbb\xbf`)**, chuẩn RFC 4180 và **chống CSV formula injection** (`=`, `+`, `-`, `@`, giữ nguyên số âm hợp lệ).
   - Chấm công PIN sai trả **`400`** (KHÔNG `401` để tránh đăng xuất thu ngân), chặn trùng phiên mở **`409 Conflict`**, tuyệt đối không lưu/lộ plaintext PIN trong `audit_logs` hay API responses.
5. Đảm bảo **chuẩn harness tránh lỗi Phase 0–4**: migration count `>= 7`, nạp `tests/phase0/common.py` qua `importlib.util.spec_from_file_location("phase0_common", ...)`, dùng `ctx.tokens.clear()` sau `ctx.backend.restart()`, luôn bọc `list(iter_all_audit_logs(ctx.client, tok))`, parse `json.loads(entry.get("details_json") or "{}")`, mọi lời gọi `assert_true(cond, msg)` đủ 2 tham số.

### 1.2. Trong Phạm vi (Phase 5)
- **Database Migration:** `20261227000006_phase5_finance_hr_reports.sql` (7 bảng mới: `fund_accounts`, `financial_transactions`, `expense_categories`, `expenses`, `staff_profiles`, `work_schedules`, `attendances`; 17 index; giữ nguyên 6 migration cũ).
- **Seed dữ liệu mẫu (`SEED_DEMO_DATA=true`):** 4 quỹ (`CASH_DRAWER`, `MAIN_CASH`, `BANK_ACCOUNT`, `EWALLET_DELIVERY`), 8 danh mục chi phí (4 Định phí + 4 Biến phí), 4 `staff_profiles` demo.
- **APIs:** Toàn bộ `/api/finance/*`, `/api/reports/*`, `/api/hr/*` và tích hợp auto-sync vào `orders`, `shifts`, `suppliers`.
- **Frontend (React 19 + TypeScript + Tailwind CSS v4):** `/finance` (4 tab + Recharts + xuất CSV 6 báo cáo), `/hr` (chấm công 1 chạm & PIN, lưới lịch tuần, bảng công/lương), gỡ bỏ toàn bộ link `/roadmap/...`.

### 1.3. Lưu ý Thiết kế Đáng Chú ý (Cần Coordinator Xác nhận)
> [!NOTE]
> **`GET /api/hr/schedules` (phạm vi xem lịch phân ca của nhân viên):**  
> Trong [backend/src/db/hr.rs](../../backend/src/db/hr.rs#L241-L259), `list_work_schedules` hiện cho phép `cashier`/`barista` xem **lịch toàn quán** khi không truyền `user_id` (khớp bảng API trong `PHASE_5_SUMMARY.md`: "Mọi user"). Trong khi đó, `GET /api/hr/attendance` khóa chặt `user_filter = Some(requester_id)` cho nhân viên thường (ngay cả khi truyền `user_id` của người khác).  
> Bộ test `TC-P5-055` kiểm tra đúng hợp đồng thực tế này. Nếu PO muốn siết `GET /api/hr/schedules` để nhân viên thường chỉ thấy ca của chính mình, cần cập nhật cả backend lẫn `TC-P5-055`.

---

## 2. Chiến lược Kiểm thử & Cô lập Dữ liệu

| Lớp kiểm thử | Phương pháp & Công cụ | Mục tiêu chính |
| --- | --- | --- |
| **1. Static Migration Parity** | Python 3 stdlib phân tích DDL `backend/migrations/{sqlite,postgres}/` | `>= 7` file migration, giữ nguyên 6 file cũ, 7 bảng mới, `INTEGER`↔`BIGINT`, `TIMESTAMPTZ`, `BOOLEAN`, PK/UNIQUE/CHECK/FK/17 INDEX, DDL an toàn |
| **2. Seed & Bootstrap (`Spawned`)** | API + raw SQLite trên DB tạm `/tmp/cafe_p5_qa_*` | 4 quỹ, 8 danh mục chi phí, 4 `staff_profiles`, raw SQLite constraints, restart idempotent, **`SEED_DEMO_DATA=false` + HTTP auto-sync safety** |
| **3. Sổ quỹ & Auto-Sync** | Black-box HTTP API cả 4 vai trò + unauth | RBAC chặt `/api/finance/*` & `/api/reports/*`, chuyển quỹ nội bộ nguyên tử, thu/chi thủ công, tìm kiếm Unicode, auto-sync POS/Refund/Shift/Supplier |
| **4. Chi phí, P&L & Hòa vốn** | Dữ liệu QA cô lập + delta snapshot + kỳ tương lai `2028-*` | CRUD `CP-YYYYMMDD-XXXX`, hoàn quỹ khi sửa/xóa, phân bổ `amortize_months=3` (đều, lẻ dư, partial), BOM COGS, hao hụt & stocktake âm, điểm hòa vốn |
| **5. Phân tích & CSV** | Raw bytes HTTP (`urllib.request`) + `csv.reader` RFC 4180 | Menu Engineering 4 nhóm, 24 khung giờ VN, hiệu suất NV, 6 CSV UTF-8 BOM `\xef\xbb\xbf`, chống formula injection (`=,+,-,@`), `report=unknown` → `400` |
| **6. HR, Audit, Security & Restart** | User QA mới (`part_time` & `full_time`) + PIN riêng | RBAC HR, CRUD lịch/hồ sơ lương, chấm công web & PIN, sai PIN `400` (không `401`), trùng `409`, `worked_minutes` & bảng lương, audit `details_json`, quét rò rỉ PIN/secret, `restart()` |
| **7. Frontend Build & Manual UI / Docker PG** | `npm run build` + trình duyệt + PostgreSQL thật | `/finance` (4 tab), `/hr` (chấm công & lịch), zero `/roadmap/...`, responsive, advisory lock order `71001 < 71002 < 71003 < 71004 < 71005 < 71006 < row locks` |

### Nguyên tắc Cô lập Dữ liệu
- **TUYỆT ĐỐI KHÔNG** chạm `backend/data/dashboard.db`. Runner `tests/phase5/run_all.py` tạo thư mục tạm `/tmp/cafe_p5_qa_<random>/`, cổng mặc định **`18090`** (instance phụ `SEED_DEMO_DATA=false` từ **`18091`**), gọi `guard_not_dev_db()` trên mọi đường dẫn DB và đối chiếu `(size, mtime_ns)` trước/sau khi chạy.
- Các test tạm sửa `store_settings` (`TC-P5-037`) đều khôi phục nguyên trạng trong `finally`.
- Các test phân bổ chi phí trả trước (`TC-P5-036`) & zero-revenue break-even (`TC-P5-041`) dùng các kỳ tương lai cô lập (`2028-03`..`2028-11`) và xóa phiếu chi tạm trong `finally`.
- Các test nhân sự/chấm công tạo 2 user QA riêng (`qa5pt_*` PIN `582913`, `qa5ft_*` PIN `693824`) để không làm nhiễu dữ liệu demo và dễ kiểm chứng chống rò rỉ PIN.

---

## 3. Ma trận Phân quyền RBAC Phase 5

| Nhóm / Endpoint | Unauth | `barista` | `cashier` | `manager` | `admin` |
| --- | :---: | :---: | :---: | :---: | :---: |
| Toàn bộ `/api/finance/*` (fund-accounts, transfer, transactions, categories, expenses, pnl) | `401` | **`403`** | **`403`** | `200`/`201` | `200`/`201` |
| Toàn bộ `/api/reports/*` (menu-engineering, hourly-sales, staff-performance, export.csv) | `401` | **`403`** | **`403`** | `200` | `200` |
| `GET/PUT/PATCH /api/hr/staff-profiles*` | `401` | **`403`** | **`403`** | `200` | `200` |
| `POST /api/hr/schedules`, `DELETE /api/hr/schedules/{id}` | `401` | **`403`** | **`403`** | `201`/`204` | `201`/`204` |
| `GET /api/hr/schedules` | `401` | `200` | `200` | `200` | `200` |
| `GET /api/hr/attendance` | `401` | `200` (chỉ mình) | `200` (chỉ mình) | `200` (tất cả) | `200` (tất cả) |
| `POST /api/hr/attendance/clock-in`, `/clock-out` (web hoặc PIN) | `401` | `201`/`200` | `201`/`200` | `201`/`200` | `201`/`200` |
| `GET /api/hr/payroll-summary` | `401` | **`403`** | **`403`** | `200` | `200` |

---

## 4. Danh sách Test Cases Chi tiết (`TC-P5-001` → `TC-P5-086`)

> **Thống kê:** Tổng **86 test cases** — **68 Tự động** (`10 Auto (Static)` + `4 Auto (Spawned)` + `54 Auto` HTTP) và **18 Thủ công / Build / Docker PG** (`Manual UI`).

### Nhóm 1: Migration Parity SQLite ↔ PostgreSQL (`TC-P5-001` – `TC-P5-010`)

| ID | Tiêu đề | Điều kiện / Bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P5-001` | Đồng bộ `>= 7` file migration & giữ nguyên 6 migration cũ | So sánh `backend/migrations/{sqlite,postgres}/` | Danh sách `.sql` đồng nhất, `len >= 7`, đủ 7 file bắt buộc; `init`..`phase4` nguyên vẹn | P0 | Auto (Static) |
| `TC-P5-002` | Đủ 7 bảng mới Phase 5 theo đúng thứ tự | Parse `20261227000006_phase5_finance_hr_reports.sql` | Đúng 7 bảng: `fund_accounts`, `financial_transactions`, `expense_categories`, `expenses`, `staff_profiles`, `work_schedules`, `attendances` | P0 | Auto (Static) |
| `TC-P5-003` | Parity cột, `NOT NULL`, `TIMESTAMPTZ` & `INTEGER` `i32` | Đối chiếu từng cột 2 driver | 100% cùng tên, thứ tự, `NOT NULL`; `created_at`, `updated_at`, `clock_in_at`, `clock_out_at` là `TEXT`↔`TIMESTAMPTZ`; `sort_order`, `recurrence_day`, `amortize_months`, `standard_hours_per_month`, `worked_minutes` là `INTEGER` cả 2 driver | P0 | Auto (Static) |
| `TC-P5-004` | Tiền tệ `INTEGER`↔`BIGINT` | Kiểm tra cột tiền/lương | `opening_balance`, `current_balance`, `amount`, `balance_after`, `hourly_rate`, `monthly_salary`, `monthly_allowance` là `INTEGER`↔`BIGINT` | P0 | Auto (Static) |
| `TC-P5-005` | Parity `PRIMARY KEY` & `UNIQUE` | Parse PK/UNIQUE | `staff_profiles.user_id` PK, 6 bảng còn lại `id` PK; `UNIQUE` cho `fund_accounts.code`, `expense_categories.code`, `expenses.expense_code` | P0 | Auto (Static) |
| `TC-P5-006` | Parity `CHECK` constraints | Đối chiếu mệnh đề `CHECK` (gồm ngoặc lồng `recurrence_day`) | Đủ `>= 16` CHECK khớp 100%; `recurrence_day` 1..28; đủ 10 giá trị `financial_transactions.category` | P0 | Auto (Static) |
| `TC-P5-007` | Parity `FOREIGN KEY` | Đối chiếu `REFERENCES ... ON DELETE ...` | Khớp 9 FK (`RESTRICT`: `financial_transactions.fund_account_id`, `expenses.category_id`; `SET NULL`: `created_by`, `expenses.fund_account_id`; `CASCADE`: `staff_profiles`/`work_schedules`/`attendances.user_id`) | P0 | Auto (Static) |
| `TC-P5-008` | Parity 17 `CREATE INDEX` | Parse `CREATE INDEX` | Khớp chính xác 17 index (bao gồm `idx_fin_tx_created_at (created_at desc)`) | P1 | Auto (Static) |
| `TC-P5-009` | Parity cột `BOOLEAN` | Kiểm tra `is_active`, `is_recurring` | SQLite `INTEGER IN (0,1)` ↔ PG `BOOLEAN`, default `1`/`TRUE` hoặc `0`/`FALSE` khớp nhau | P0 | Auto (Static) |
| `TC-P5-010` | An toàn DDL | Quét từ khóa phá hủy | Không chứa `DROP TABLE`, `DROP COLUMN`, `TRUNCATE`, `DELETE FROM`, `ALTER TABLE` | P0 | Auto (Static) |

### Nhóm 2: Seed & Bootstrap (`TC-P5-011` – `TC-P5-016`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P5-011` | Seed 4 tài khoản quỹ | `GET /api/finance/fund-accounts` | Đủ `CASH_DRAWER` (2M), `MAIN_CASH` (20M), `BANK_ACCOUNT` (50M), `EWALLET_DELIVERY` (5M), `opening == current`, `is_active=true` | P0 | Auto |
| `TC-P5-012` | Seed 8 danh mục chi phí | `GET /api/finance/expense-categories` | Đủ 4 Định phí (`RENT`, `FIXED_SALARY`, `INTERNET_SOFTWARE`, `DEPRECIATION`) & 4 Biến phí (`UTILITIES`, `MARKETING`, `PACKAGING_SUPPLIES`, `MAINTENANCE`) | P0 | Auto |
| `TC-P5-013` | Seed 4 `staff_profiles` | `GET /api/hr/staff-profiles` | Đủ `admin`, `manager`, `cashier`, `barista` đúng `employment_type`, `hourly_rate`, `monthly_salary`, `monthly_allowance`, `standard_hours_per_month` | P0 | Auto |
| `TC-P5-014` | Raw SQLite constraints | Bản sao tạm + `PRAGMA foreign_keys = ON` | Chặn trùng `fund_accounts.code`, `expenses.amount <= 0`, `recurrence_day=29`, `amortize_months=0`, FK `RESTRICT` trên `expense_categories`/`fund_accounts`, FK `CASCADE` trên `staff_profiles` | P0 | Auto (Spawned) |
| `TC-P5-015` | Restart idempotent | Đếm 7 bảng trước/sau `restart()` + `ctx.tokens.clear()` | Không nhân đôi hay mất dữ liệu seed | P0 | Auto (Spawned) |
| `TC-P5-016` | **`SEED_DEMO_DATA=false` & an toàn auto-sync** | Spawn instance phụ không seed (kiểm 7 bảng 0 dòng); nạp riêng 3 user (giữ `fund_accounts` rỗng), chạy POS `bank_transfer`/`card`/`ewallet` + refund, shift `cash_drop` + đóng ca `cash_dropped_to_safe`, PO `receive` + `/payments` | Tất cả `200`/`201`, tuyệt đối KHÔNG `500`/`404`, `fund_accounts` & `financial_transactions` vẫn 0 dòng | P0 | Auto (Spawned) |

### Nhóm 3: Sổ quỹ Đa tài khoản & Auto-Sync Dòng tiền (`TC-P5-017` – `TC-P5-029`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P5-017` | RBAC `/api/finance/*` | Unauth, `cashier`, `barista` trên 11 route | Unauth `401`; `cashier` & `barista` `403` | P0 | Auto |
| `TC-P5-018` | RBAC `/api/reports/*` | Unauth, `cashier`, `barista` trên 4 route | Unauth `401`; `cashier` & `barista` `403` | P0 | Auto |
| `TC-P5-019` | `manager` truy cập `/api/finance/*` & `/api/reports/*` | Gọi GET 8 endpoint + CSV `pnl` | Tất cả `200` | P0 | Auto |
| `TC-P5-020` | Validation chuyển quỹ nội bộ | Tự chuyển cùng quỹ, `amount` `0`/`-50k`, ID rỗng, vượt số dư, quỹ lạ | `400`, `400`, `400`, `400`, `404` | P0 | Auto |
| `TC-P5-021` | Chuyển quỹ nội bộ nguyên tử | `MAIN_CASH` → `BANK_ACCOUNT` `1.000.000₫` | `201`, cặp `transfer_out` + `transfer_in` chung `reference_id`, `category='fund_transfer'`, đúng `balance_after`, bảo toàn tổng 4 quỹ | P0 | Auto |
| `TC-P5-022` | Thu/chi thủ công & validation | Lỗi `tx_type`, `<=0`, `note` rỗng, vượt số dư (`400`); `manual_in` `500k` & `manual_out` `200k` | `201`, ánh xạ `inflow`/`outflow`, đúng `balance_after` | P0 | Auto |
| `TC-P5-023` | Lọc, clamp & tìm Unicode sổ quỹ | Tìm chữ thường/hoa tiếng Việt, lọc `category`, `page=0, page_size=500`, filter sai | Khớp không phân biệt hoa/thường tiếng Việt; clamp `1`/`200`; `total_inflow`/`total_outflow` khớp; filter sai `400` | P1 | Auto |
| `TC-P5-024` | Auto-sync POS phi tiền mặt | Split `bank_transfer` `50k` + `card` `40k` + `ewallet` `30k` | `BANK_ACCOUNT` `+50k`; `EWALLET_DELIVERY` `+70k`; `CASH_DRAWER` không đổi | P0 | Auto |
| `TC-P5-025` | Auto-sync refund phi tiền mặt & cash isolation | Đơn `cash` `40k` + hoàn đơn `TC-P5-024` | Đơn `cash` không tác động quỹ ngân hàng/ví; hoàn đơn trừ `BANK_ACCOUNT` `-50k`, `EWALLET_DELIVERY` `-70k` | P0 | Auto |
| `TC-P5-026` | Auto-sync shift `cash_drop` | Mở ca + `cash_drop` `200k` | `CASH_DRAWER` `-200k`, `MAIN_CASH` `+200k`, bảo toàn tổng quỹ | P0 | Auto |
| `TC-P5-027` | Auto-sync đóng ca `cash_dropped_to_safe` | Đóng ca `150k` rồi mở/đóng ca `0` | `150k` trừ két/cộng quỹ tổng (+2 tx `shift_cash_drop`); `0` không sinh tx | P0 | Auto |
| `TC-P5-028` | Auto-sync `supplier_payments` | `receive` `initial_payment` (`bank_account` `50k`) + `/payments` (`main_cash` `75k`, `cash_drawer` `25k`) | Trừ chính xác từng quỹ tương ứng `fund_source` | P0 | Auto |
| `TC-P5-029` | Đối soát tổng quát 4 quỹ | Kiểm tra từng quỹ với `financial_transactions` | `opening_balance + total_inflow - total_outflow == current_balance` | P0 | Auto |

### Nhóm 4: Chi phí Định/Biến phí, Phân bổ `amortize_months` & Báo cáo P&L (`TC-P5-030` – `TC-P5-042`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P5-030` | CRUD danh mục chi phí | List `>= 8`, tạo mới chữ thường có khoảng trắng, tạo trùng, validation rỗng/`cost_type` | Tự UPPERCASE; trùng `409`; lỗi `400` | P1 | Auto |
| `TC-P5-031` | Validation tạo phiếu chi | Title rỗng, `amount<=0`, ngày lỗi, `amortize_months=0`, `recurrence_day` `0`/`29`/`-1`, `category_id`/`fund_account_id` lạ, `cost_type` sai | Tất cả `400 Bad Request` | P0 | Auto |
| `TC-P5-032` | Tạo phiếu chi `CP-YYYYMMDD-XXXX` & trừ quỹ | Phiếu chi `150k` gắn `BANK_ACCOUNT`, `recurrence_day=5` | `201`, đúng regex mã phiếu, kế thừa `cost_type='fixed'`, `BANK_ACCOUNT` giảm `150k` | P0 | Auto |
| `TC-P5-033` | Lọc & tìm kiếm Unicode phiếu chi | `?cost_type=fixed&search=mặt bằng đặc thù`, filter sai | Khớp tiếng Việt, `fixed_total + variable_total == total_amount`; sai `400` | P1 | Auto |
| `TC-P5-034` | Sửa phiếu chi (`PUT`/`PATCH`) & hoàn quỹ | Đổi quỹ `BANK`→`MAIN` + `150k`→`200k` + `clear_recurrence_day`; sau đó `clear_fund_account=true`; ID lạ | Hoàn `150k` vào `BANK`, trừ `200k` ở `MAIN`; xóa gắn quỹ hoàn `200k` vào `MAIN`; ID lạ `404` | P0 | Auto |
| `TC-P5-035` | Xóa phiếu chi hoàn quỹ | Tạo phiếu chi `120k` gắn `BANK` rồi `DELETE`; xóa phiếu không gắn quỹ; ID lạ | `200`, hoàn đúng `120k` vào `BANK`; không gắn quỹ không đổi số dư; ID lạ `404` | P0 | Auto |
| `TC-P5-036` | **Phân bổ `amortize_months = 3`** | `90M` (`2028-03-15`, 3 tháng) & `10M` (`2028-09-01`, 3 tháng) + cắt giữa tháng `2028-03-01..10` | Tháng 3/4/5 nhận `30M` mỗi tháng, tháng 6 nhận `0`, cả quý `90M`; `10M` chia `3.333.334`/`3.333.333`/`3.333.333`; cắt tháng khớp công thức ngày giao nhau; `Σ daily_series.opex == total_opex` | P0 | Auto |
| `TC-P5-037` | P&L doanh thu & tách 3 giảm giá | VAT 10% tạm: `200k` − tay `20k` − KM `10k` − điểm `10k` + VAT `16k`, kèm 1 đơn hoàn `110k` | Delta `gross_sales +200k`, 3 loại giảm đúng từng đồng, `net_revenue +160k` (không gồm VAT), `vat_collected +16k`, `refunded_amount +110k` | P0 | Auto |
| `TC-P5-038` | P&L `cogs_from_sales` từ BOM snapshot | Nguyên liệu WAC `10k`, BOM `2` đơn vị/ly, bán `3` ly | Delta `cogs_from_sales == 60.000₫` | P0 | Auto |
| `TC-P5-039` | P&L `inventory_waste_cost` | `waste_out` `1` (`10k`) + `stocktake` thiếu `-2` (`20k`) + `stocktake` dư `+5` | Delta `inventory_waste_cost == 30.000₫` (bỏ qua surplus) | P0 | Auto |
| `TC-P5-040` | P&L toàn bộ công thức & biên % | Đối soát `total_cogs`, `gross_profit`, `gross_margin_percent`, `total_opex`, `expense_breakdown`, `net_profit`, `net_margin_percent` | Khớp 100% từng đồng & 1 chữ số thập phân | P0 | Auto |
| `TC-P5-041` | **Điểm hòa vốn (`break_even_revenue`)** | Kỳ 5 ngày có doanh thu + kỳ `2028-08-01..05` không doanh thu có định phí `500k` | Khớp `round(fixed / (CM / net_revenue))` & chia `days_count`; kỳ `net_revenue=0` trả `0` (không chia cho 0) | P0 | Auto |
| `TC-P5-042` | `estimated_payroll` & toàn vẹn `daily_series` | Đối chiếu `pnl.estimated_payroll` với `/api/hr/payroll-summary`; cộng dọc `daily_series`; `?from=invalid-date` | Không cộng trùng vào `total_opex`; `len == days_count`; tổng 4 chuỗi khớp P&L; ngày lỗi `400` | P0 | Auto |

### Nhóm 5: Phân tích Chuyên sâu & Xuất CSV (`TC-P5-043` – `TC-P5-051`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P5-043` | **Menu Engineering 4 nhóm** | Bán 4 món QA cực biên (`100` ly margin `90k`, `100` ly margin `5k`, `1` ly margin `90k`, `1` ly margin `5k`) | Phân đúng `star`, `plowhorse`, `puzzle`, `dog`; đối soát công thức cho toàn bộ items & 4 biến đếm | P0 | Auto |
| `TC-P5-044` | Doanh thu 24h cao điểm VN | `GET /api/reports/hourly-sales` | Đủ 24 khung giờ `00:00`..`23:00`, tổng đơn/doanh thu khớp, giờ VN hiện tại có đơn, `peak_hour` đúng max doanh thu | P0 | Auto |
| `TC-P5-045` | Hiệu suất nhân viên | Delta `1` paid + `1` open→cancel + `1` paid→refund | Khớp `paid_orders_count`, `total_revenue`, `avg_order_value`, `cancelled_orders_count`, `refunded_orders_count` | P0 | Auto |
| `TC-P5-046` | Xuất đủ 6 báo cáo CSV UTF-8 BOM | `pnl`, `orders`, `cash_ledger`, `menu_engineering`, `payables`, `payroll` | `200`, `Content-Type: text/csv; charset=utf-8`, `attachment; ... .csv`, bắt đầu bằng `\xef\xbb\xbf`, parse RFC 4180 đồng nhất số cột | P0 | Auto |
| `TC-P5-047` | Đối soát CSV `pnl` & `menu_engineering` với JSON | So sánh từng chỉ tiêu | Khớp chính xác số tiền/dòng với JSON API | P1 | Auto |
| `TC-P5-048` | Header & số dòng CSV 4 báo cáo còn lại | `orders` (12 cột), `cash_ledger` (10), `payables` (7), `payroll` (11) | Đúng số cột & có dữ liệu thực | P1 | Auto |
| `TC-P5-049` | **Chống CSV formula injection & RFC 4180** | Bán món tên `=SUM(...)`, `+CMD|...`, `@evil`, `-cmd`, `Cà phê, "Đặc biệt"`; kiểm P&L số âm | 4 tên độc hại bị thêm tiền tố `'`; dấu phẩy/ngoặc kép round-trip đúng; số âm hợp lệ như `-20000` **không** bị thêm `'` | P0 | Auto |
| `TC-P5-050` | Validation `export.csv` | `report=unknown`, rỗng, thiếu param, `from=2026-99-99` | Tất cả `400 Bad Request` | P0 | Auto |
| `TC-P5-051` | RBAC `export.csv` cả 6 loại | `cashier`/`barista` gọi cả 6 `report=` | Tất cả `403 Forbidden` | P0 | Auto |

### Nhóm 6: Nhân sự, Phân ca, Chấm công PIN, Audit Logs & Restart (`TC-P5-052` – `TC-P5-068`)

| ID | Tiêu đề | Các bước kiểm tra | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | :---: | :---: |
| `TC-P5-052` | RBAC HR | Unauth, `cashier`, `barista`, `manager` trên các route quản trị HR | Unauth `401`; `cashier`/`barista` `403`; `manager` `200` | P0 | Auto |
| `TC-P5-053` | `staff_profiles` GET/PUT/PATCH & validation | Type sai, lương/rate/phụ cấp âm, `standard_hours=0`, user lạ; cập nhật `part_time` & `full_time` QA | Sai `400`, lạ `404`; đúng `200` | P0 | Auto |
| `TC-P5-054` | `work_schedules` CRUD | Validation `shift_name`/`work_date`/`HH:MM`/`user_id`; tạo 2 ca, lọc, xóa `204`, xóa lạ `404` | Đúng mã HTTP & filter | P0 | Auto |
| `TC-P5-055` | Phạm vi xem lịch & chấm công nhân viên | `barista` xem `/schedules`; `cashier` gọi `/attendance?user_id=<barista>` | Xem lịch được `200` (team view — xem mục 1.3); chấm công **chỉ** trả bản ghi của chính mình | P0 | Auto |
| `TC-P5-056` | Chấm công `web` & `worked_minutes` | `clock-in` web, (backdate `120m` trên SQLite tạm), `clock-out` kèm note | `clock_in_method='web'`, nối note, `worked_minutes == 120` (spawned) | P0 | Auto |
| `TC-P5-057` | **Chấm công nhanh bằng PIN tại quầy** | `cashier` gửi PIN `693824` của `ft_user` để `clock-in` & `clock-out` | Ghi nhận đúng `user_id = ft_user`, `clock_in_method='pin'`, `worked_minutes == 120` (spawned) | P0 | Auto |
| `TC-P5-058` | **Sai PIN trả `400` (KHÔNG `401`)** | Thử `999999`, `ab`, `123`, `1234567` trên cả `clock-in` & `clock-out`, sau đó gọi `/api/auth/me` | Tất cả `400`; `/api/auth/me` vẫn `200` (không đá logout) | P0 | Auto |
| `TC-P5-059` | Trùng phiên `409` & `clock-out` rỗng `400` | `clock-out` khi chưa mở; mở phiên rồi `clock-in` lặp bằng cả web và PIN | Chưa mở → `400`; trùng web/PIN → **`409 Conflict`** | P0 | Auto |
| `TC-P5-060` | **Tính lương ước tính `part_time` & `full_time`** | Kỳ 1 ngày cho `part_time` (2h × `40k` + `300k/30`) & `full_time` (2h × `10.4M/208` + `600k/30`) | `part_time = 90.000₫`; `full_time = 120.000₫` | P0 | Auto |
| `TC-P5-061` | Đối soát `payroll-summary` & phiên đang mở | Mở 1 phiên chưa ra ca, đối chiếu `total_worked_minutes`, `total_estimated_payroll`, `open_sessions_count` | Khớp tổng dọc; phiên mở tính `open_sessions_count=1` và không cộng `worked_minutes` | P0 | Auto |
| `TC-P5-062` | Audit logs tài chính | `list(iter_all_audit_logs(...))` + `parse_audit_details` | Đủ 6 action (`finance.fund_transfer`, `finance.manual_transaction`, `expense_category.create`, `expense.create`, `expense.update`, `expense.delete`) | P0 | Auto |
| `TC-P5-063` | Audit logs nhân sự | `list(iter_all_audit_logs(...))` + `parse_audit_details` | Đủ 5 action (`hr.staff_profile_update`, `hr.schedule_create`, `hr.schedule_delete`, `hr.clock_in`, `hr.clock_out`) | P0 | Auto |
| `TC-P5-064` | **Chống rò rỉ plaintext PIN** | Quét `audit_logs`, `staff-profiles`, `attendance`, `payroll-summary` | Tuyệt đối không chứa `"582913"`, `"693824"`, `"1111"`..`"4444"`, `$argon2`, `password_hash`, `pin_hash` | P0 | Auto |
| `TC-P5-065` | Quét rò rỉ secret `/api/finance/*` & `/api/reports/*` | Quét 8 endpoint GET | Sạch 100% | P0 | Auto |
| `TC-P5-066` | Hồi quy nhanh Phase 0–4 | Gọi 10 endpoint đại diện Phase 0–4 | Tất cả `200` | P0 | Auto |
| `TC-P5-067` | **Bền vững dữ liệu sau `restart()`** | `ctx.backend.restart()`, `ctx.tokens.clear()` | Quỹ, phiếu chi, P&L `net_profit`, `staff_profiles`, `work_schedules`, `payroll` khớp 100% | P0 | Auto (Spawned) |
| `TC-P5-068` | Bất biến sổ quỹ & `balance_after` mới nhất | Duyệt cả 4 quỹ | `items[0].balance_after == current_balance` & `opening + inflow - outflow == current_balance` | P0 | Auto |

### Nhóm 7: Frontend Build, Manual UI & PostgreSQL Runtime Checklist (`TC-P5-069` – `TC-P5-086`)

| ID | Nhóm | Tiêu đề | Các bước thực hiện | Kết quả mong đợi | Ưu tiên | Tự động hóa |
| --- | --- | --- | --- | --- | :---: | :---: |
| `TC-P5-069` | FE Build | Type-check & production build | `cd frontend && npm run build` | `tsc -b` 0 lỗi, `vite build` thành công | P0 | Manual UI |
| `TC-P5-070` | UI Nav | Mở khóa `/finance`, `/hr` & **xóa `/roadmap/...`** | Đăng nhập đủ 4 vai trò, rà soát Sidebar & router | Không còn bất kỳ link `/roadmap/...` nào trên Sidebar hay `App.tsx`; `/finance` chỉ hiện cho `admin`/`manager`; `/hr` hiện cho cả 4 vai trò | P0 | Manual UI |
| `TC-P5-071` | UI Finance | Tab **Báo cáo P&L & Hòa vốn** | Chọn preset `Hôm nay`/`7 ngày`/`Tháng này`/custom, kiểm biểu đồ Recharts, thanh hòa vốn & nút `Xuất CSV P&L` | Số liệu khớp API, biểu đồ hiển thị mượt, tải được CSV | P0 | Manual UI |
| `TC-P5-072` | UI Finance | Tab **Sổ quỹ & Dòng tiền** | Kiểm 4 thẻ số dư, lọc quỹ/loại/danh mục/ngày, tìm kiếm Unicode tiếng Việt | Đúng số dư, phân trang mượt | P0 | Manual UI |
| `TC-P5-073` | UI Finance | Modal **Chuyển quỹ nội bộ** | Thử chọn trùng quỹ / vượt số dư → lỗi tiếng Việt; chuyển hợp lệ | 2 thẻ quỹ nguồn/đích cập nhật tức thì | P0 | Manual UI |
| `TC-P5-074` | UI Finance | Modal **Thu/Chi thủ công** | Thử để trống lý do; tạo thu/chi hợp lệ | Bắt buộc nhập lý do; cập nhật thẻ quỹ & bảng lịch sử | P1 | Manual UI |
| `TC-P5-075` | UI Finance | Tab **Chi phí vận hành** — tạo danh mục | Tạo danh mục Định phí / Biến phí mới | Xuất hiện ngay trong bộ lọc & form phiếu chi | P1 | Manual UI |
| `TC-P5-076` | UI Finance | Tab **Chi phí vận hành** — CRUD phiếu chi | Tạo/sửa/xóa phiếu chi có `amortize_months`, `is_recurring`, `recurrence_day 1..28` & `fund_account_id` | Số dư quỹ tự trừ khi tạo & hoàn lại khi xóa | P0 | Manual UI |
| `TC-P5-077` | UI Reports | Tab **Báo cáo chuyên sâu** — Menu Engineering | Xem ma trận 4 nhóm (`Ngôi sao`, `Bò sữa`, `Tiềm năng`, `Cần xem xét`) & biểu đồ | Hiển thị rõ sản lượng, lãi gộp/ly, phân nhóm | P0 | Manual UI |
| `TC-P5-078` | UI Reports | Biểu đồ 24h cao điểm & bảng hiệu suất NV | Kiểm tra trục `00:00`..`23:00` VN và cột AOV/hủy/hoàn | Đủ 24 cột, không tràn nhãn | P1 | Manual UI |
| `TC-P5-079` | UI CSV | Thanh xuất CSV đủ 6 báo cáo | Bấm tải đủ 6 nút CSV, mở bằng Excel/LibreOffice | Tiếng Việt có dấu sắc nét (UTF-8 BOM), không bị vỡ cột | P0 | Manual UI |
| `TC-P5-080` | UI HR | Trạm **Chấm công cá nhân (1 chạm)** | Bấm chấm công vào → tải lại trang → chấm công ra | Hiện đúng trạng thái ca mở, tính phút làm việc | P0 | Manual UI |
| `TC-P5-081` | UI HR | Trạm **Chấm công nhanh tại quầy bằng mã PIN** | Nhập sai PIN (báo lỗi, không logout); nhập đúng PIN đồng nghiệp | Ghi nhận đúng tên nhân viên sở hữu PIN, phiên thu ngân giữ nguyên | P0 | Manual UI |
| `TC-P5-082` | UI HR | Tab **Lịch phân ca tuần** | Xem lưới 7 ngày; tạo/xóa ca bằng `manager` vs xem bằng `barista` | `manager` thấy nút thêm/xóa; `barista` chỉ xem | P0 | Manual UI |
| `TC-P5-083` | UI HR | Tab **Chấm công & Bảng công / Lương** | Chỉnh hồ sơ lương (`full_time`/`part_time`), bấm `Xuất CSV Lương`; đăng nhập `cashier` kiểm lại | `cashier` chỉ thấy **Lịch sử chấm công của tôi** & không thấy bảng lương | P0 | Manual UI |
| `TC-P5-084` | UI RBAC | Chặn trực tiếp URL `/finance` | Đăng nhập `cashier`/`barista` gõ `/finance` | Bị chuyển hướng/từ chối truy cập | P0 | Manual UI |
| `TC-P5-085` | UI Mobile | Responsive (`768×1024`, `390×844`) | Mở `/finance` (4 tab + biểu đồ) & `/hr` (keypad PIN + lưới lịch) | Cuộn ngang bảng gọn, không vỡ layout | P1 | Manual UI |
| `TC-P5-086` | Docker PG | **Runtime test trên PostgreSQL thật** | `docker compose up --build` + `python3 -B tests/phase5/run_all.py --base-url http://127.0.0.1:8080` | Pass toàn bộ HTTP/Static parity; xác minh `BIGINT`/`INTEGER`/`BOOLEAN`/`TIMESTAMPTZ` & advisory lock order `71001 < 71002 < 71003 < 71004 < 71005 < 71006 < row locks` | P1 | Manual UI |

---

## 5. Bảng Ánh xạ Test Case ↔ Bộ Test Tự động (`tests/phase5/`)

| File script | Phạm vi Test Cases | Số TC |
| --- | --- | :---: |
| [test_01_migration_parity.py](../../tests/phase5/test_01_migration_parity.py) | `TC-P5-001` – `TC-P5-010` (Static SQLite ↔ PostgreSQL) | 10 |
| [test_02_seed_and_bootstrap.py](../../tests/phase5/test_02_seed_and_bootstrap.py) | `TC-P5-011` – `TC-P5-016` (Seed, SQLite constraints, restart, `SEED_DEMO_DATA=false` auto-sync safety) | 6 |
| [test_03_fund_accounts_and_autosync.py](../../tests/phase5/test_03_fund_accounts_and_autosync.py) | `TC-P5-017` – `TC-P5-029` (RBAC, Chuyển quỹ, Thu/chi tay, Unicode, Auto-sync POS/Refund/Shift/PO) | 13 |
| [test_04_expenses_pnl_breakeven.py](../../tests/phase5/test_04_expenses_pnl_breakeven.py) | `TC-P5-030` – `TC-P5-042` (Chi phí, Hoàn quỹ, Phân bổ `amortize_months`, P&L & Hòa vốn) | 13 |
| [test_05_reports_and_csv.py](../../tests/phase5/test_05_reports_and_csv.py) | `TC-P5-043` – `TC-P5-051` (Menu Engineering, 24h VN, Staff Perf, 6 CSV BOM & Anti-Injection) | 9 |
| [test_06_hr_attendance_audit_security_restart.py](../../tests/phase5/test_06_hr_attendance_audit_security_restart.py) | `TC-P5-052` – `TC-P5-068` (HR RBAC, Lịch ca, Chấm công PIN, Lương, Audit, Secret Scan, Restart) | 17 |
| **Tổng tự động** | `TC-P5-001` – `TC-P5-068` | **68** |
| Thủ công / UI / Build / Docker PG | `TC-P5-069` – `TC-P5-086` | **18** |
| **Tổng cộng** | `TC-P5-001` – `TC-P5-086` | **86** |

---

## 6. Tiêu chí Nghiệm thu Phase 5 (Exit Criteria) & Lệnh Chạy cho QA

### 6.1. Exit Criteria
- **100%** test case mức `P0` ở cả nhóm tự động (`TC-P5-001` → `TC-P5-068`) và `Manual UI` (`TC-P5-069` → `TC-P5-084`) đạt **PASS**.
- `python3 -B tests/phase5/run_all.py` trả exit code `0`, không lỗi `500`, không rò rỉ plaintext PIN / `$argon2` / `password_hash` / `pin_hash`.
- `backend/data/dashboard.db` nguyên vẹn 100% trước và sau kiểm thử.
- Không còn bug Severity Critical/High đang mở.

### 6.2. Lệnh Chạy Nghiệm thu
```bash
# Kiểm tra tĩnh SQLite ↔ PostgreSQL parity (10 TCs, không cần backend/Cargo)
python3 -B tests/phase5/run_all.py --static-only

# Chạy full 68 test tự động trên SQLite tạm cô lập (mặc định port 18090)
python3 -B tests/phase5/run_all.py

# Chạy với binary build sẵn
python3 -B tests/phase5/run_all.py --binary backend/target/debug/cafe-management-backend

# Chạy trên server PostgreSQL thật / staging
python3 -B tests/phase5/run_all.py --base-url http://127.0.0.1:8080
```
