# Bộ Test Tự động Độc lập — Phase 5 QA
# Tài chính (Sổ quỹ, Chi phí, P&L & Hòa vốn), Phân tích Chuyên sâu, Xuất CSV & Nhân sự / Chấm công PIN

> **Tài liệu kế hoạch kiểm thử:** [../../docs/testing/PHASE_5_TEST_PLAN.md](../../docs/testing/PHASE_5_TEST_PLAN.md)  
> **Phụ thuộc:** **Zero external dependencies** (chỉ dùng Python 3.9+ stdlib)  
> **Cổng mặc định (spawned):** `18090` (`--port` để đổi; `TC-P5-016` dùng cổng phụ ngẫu nhiên từ `18091`)  
> **Thư mục tạm SQLite:** `/tmp/cafe_p5_qa_*` (bảo vệ bằng `guard_not_dev_db()` — cấm chạm `backend/data/dashboard.db`)

## Cách chạy

```bash
# 1. Kiểm tra tĩnh migration parity SQLite ↔ PostgreSQL (10 TCs, không cần backend/Cargo)
python3 -B tests/phase5/run_all.py --static-only

# 2. Chạy đầy đủ 68 test tự động trên backend SQLite tạm cô lập (mặc định port 18090)
python3 -B tests/phase5/run_all.py

# 3. Trỏ tới server đang chạy (PostgreSQL thật / staging — các test Auto (Spawned) sẽ SKIP)
python3 -B tests/phase5/run_all.py --base-url http://127.0.0.1:8080

# 4. Dùng binary đã build sẵn & giữ lại log debug nếu cần
python3 -B tests/phase5/run_all.py --binary backend/target/debug/cafe-management-backend --keep-temp
```

## Cấu trúc Test Modules (68 Auto TCs)

| File | Test Cases | Nội dung |
| --- | --- | --- |
| `common.py` | — | Nạp `tests/phase0/common.py` qua `importlib.util.spec_from_file_location("phase0_common", ...)`, raw CSV GET helper, công thức phân bổ `amortize_months` & bảng lương, guard dev DB |
| `test_01_migration_parity.py` | `TC-P5-001` – `TC-P5-010` (10) | Static DDL parity SQLite ↔ PostgreSQL (`>= 7` files, 7 bảng mới, `INTEGER`↔`BIGINT`, `TIMESTAMPTZ`, `BOOLEAN`, PK/UNIQUE/CHECK/FK/17 INDEX, DDL an toàn) |
| `test_02_seed_and_bootstrap.py` | `TC-P5-011` – `TC-P5-016` (6) | Seed 4 quỹ, 8 danh mục chi phí (4+4), 4 `staff_profiles`, raw SQLite constraints, restart idempotent & `SEED_DEMO_DATA=false` (an toàn auto-sync POS/Shift/PO không lỗi 500) |
| `test_03_fund_accounts_and_autosync.py` | `TC-P5-017` – `TC-P5-029` (13) | RBAC `/api/finance/*` & `/api/reports/*`, chuyển quỹ nội bộ nguyên tử, thu/chi thủ công, lọc/tìm Unicode, auto-sync POS (bank/card/ewallet/refund), shift `cash_drop`/`cash_dropped_to_safe`, `supplier_payments`, đối soát số dư |
| `test_04_expenses_pnl_breakeven.py` | `TC-P5-030` – `TC-P5-042` (13) | CRUD danh mục & phiếu chi (`CP-YYYYMMDD-0001`), hoàn quỹ khi sửa/xóa, phân bổ `amortize_months=3` (đều, dư lẻ, partial month), toán học P&L, BOM COGS snapshot, hao hụt & stocktake âm, điểm hòa vốn, `estimated_payroll` & `daily_series` |
| `test_05_reports_and_csv.py` | `TC-P5-043` – `TC-P5-051` (9) | Menu Engineering 4 nhóm (`star`/`plowhorse`/`puzzle`/`dog`), 24h VN, Hiệu suất NV, 6 báo cáo CSV UTF-8 BOM + RFC 4180 + chống formula injection (`=`, `+`, `-`, `@`), `report=unknown` → `400`, RBAC CSV |
| `test_06_hr_attendance_audit_security_restart.py` | `TC-P5-052` – `TC-P5-068` (17) | HR RBAC, `staff_profiles`, `work_schedules`, chấm công web & PIN tại quầy, sai PIN trả `400` (không `401`), trùng phiên `409`, `worked_minutes` & lương `part_time`/`full_time`, `audit_logs` (`details_json`), quét rò rỉ PIN/secret, hồi quy Phase 0–4, persistence sau `restart()` |

## Báo cáo JSON
Mặc định xuất tại `/tmp/cafe_phase5_test_report.json` (tùy biến qua `--json-out`).
