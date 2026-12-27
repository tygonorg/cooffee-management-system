# Bộ Test Tự động Độc lập — Phase 3 QA
# Quản lý Kho Nguyên liệu, Động cơ Giá vốn (WAC + BOM Snapshot), Nhà cung cấp & Công nợ

> **Tài liệu kế hoạch kiểm thử:** [../../docs/testing/PHASE_3_TEST_PLAN.md](../../docs/testing/PHASE_3_TEST_PLAN.md)  
> **Phụ thuộc:** **Zero external dependencies** (chỉ dùng Python 3.9+ stdlib)  
> **Cổng mặc định (spawned):** `18086` (`--port` để đổi; `TC-P3-016` dùng cổng phụ ngẫu nhiên từ `18087`)  
> **Thư mục tạm SQLite:** `/tmp/cafe_p3_qa_*` (bảo vệ bằng `guard_not_dev_db()` — không bao giờ chạm `backend/data/dashboard.db`)

## Cách chạy

```bash
# 1. Chỉ kiểm tra tĩnh migration parity SQLite ↔ PostgreSQL (10 TCs)
python3 -B tests/phase3/run_all.py --static-only

# 2. Chạy đầy đủ 76 test tự động trên backend SQLite tạm cô lập (mặc định port 18086)
python3 -B tests/phase3/run_all.py

# 3. Trỏ tới server đang chạy (PostgreSQL thật / staging — các test Auto (Spawned) sẽ SKIP)
python3 -B tests/phase3/run_all.py --base-url http://127.0.0.1:8080

# 4. Dùng binary đã build sẵn & giữ lại log debug nếu cần
python3 -B tests/phase3/run_all.py --binary backend/target/debug/cafe-management-backend --keep-temp
```

## Cấu trúc Test Modules (76 Auto TCs)

| File | Test Cases | Nội dung |
| --- | --- | --- |
| `common.py` | — | Nạp `tests/phase0/common.py` qua `importlib.util.spec_from_file_location`, helpers WAC/BOM/Audit `details_json`, guard dev DB |
| `test_01_migration_parity.py` | `TC-P3-001` – `TC-P3-010` (10) | Static DDL parity SQLite ↔ PostgreSQL (`>= 5` files, 10 bảng, `INTEGER`↔`BIGINT`, `REAL`↔`DOUBLE PRECISION`, 2 partial unique index, 26 index thường) |
| `test_02_seed_and_bootstrap.py` | `TC-P3-011` – `TC-P3-016` (6) | 3 NCC VietQR, 12 nguyên liệu, `supplier_ingredients`, BOM 6 món + override `ES01 Double`, restart idempotent & `SEED_DEMO_DATA=false` |
| `test_03_suppliers_and_pricelist.py` | `TC-P3-017` – `TC-P3-026` (10) | RBAC, CRUD NCC, chuẩn hóa UPPERCASE/STK, trùng `code` `409`, tìm tiếng Việt, `PUT /ingredients` |
| `test_04_purchase_orders_wac_payables.py` | `TC-P3-027` – `TC-P3-042` (16) | PO `PN-YYYYMMDD-0001`, hủy draft, WAC cả `old_stock > 0` & `<= 0`, `initial_payment`, trả nợ `unpaid→partial→paid`, quá hạn & `payables-summary`, receive song song |
| `test_05_recipes_bom_cogs_pos.py` | `TC-P3-043` – `TC-P3-056` (14) | RBAC BOM, ranh giới `35.0%` vs `35.1%`, trừ kho POS, bất biến `unit_cost_snapshot`, tồn âm không chặn, hoàn tiền `restore_inventory`, `cost-analysis`, POS song song |
| `test_06_ingredients_waste_stocktakes_alerts.py` | `TC-P3-057` – `TC-P3-068` (12) | RBAC, CRUD nguyên liệu, tìm tiếng Việt, `waste_out`, `KK-YYYYMMDD-01`, cảnh báo 14 ngày vs 15 ngày, raw SQLite partial unique index & FK |
| `test_07_audit_rbac_overview_regression.py` | `TC-P3-069` – `TC-P3-076` (8) | `audit_logs` (`details_json`), Overview KPI theo RBAC, secret scan, hồi quy Phase 1/2, persistence sau `restart()` |

## Báo cáo JSON
Mặc định xuất tại `/tmp/cafe_phase3_test_report.json` (tùy biến qua `--json-out`).
