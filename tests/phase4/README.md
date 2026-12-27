# Bộ Test Tự động Độc lập — Phase 4 QA
# Khách hàng (CRM), Tích điểm & Hạng thành viên (Loyalty) & Khuyến mãi (Voucher, Happy Hour, Combo)

> **Tài liệu kế hoạch kiểm thử:** [../../docs/testing/PHASE_4_TEST_PLAN.md](../../docs/testing/PHASE_4_TEST_PLAN.md)  
> **Phụ thuộc:** **Zero external dependencies** (chỉ dùng Python 3.9+ stdlib)  
> **Cổng mặc định (spawned):** `18088` (`--port` để đổi; `TC-P4-016` dùng cổng phụ ngẫu nhiên từ `18089`)  
> **Thư mục tạm SQLite:** `/tmp/cafe_p4_qa_*` (bảo vệ bằng `guard_not_dev_db()` — không bao giờ chạm `backend/data/dashboard.db`)

## Cách chạy

```bash
# 1. Chỉ kiểm tra tĩnh migration parity SQLite ↔ PostgreSQL (10 TCs)
python3 -B tests/phase4/run_all.py --static-only

# 2. Chạy đầy đủ 68 test tự động trên backend SQLite tạm cô lập (mặc định port 18088)
python3 -B tests/phase4/run_all.py

# 3. Trỏ tới server đang chạy (PostgreSQL thật / staging — các test Auto (Spawned) sẽ SKIP)
python3 -B tests/phase4/run_all.py --base-url http://127.0.0.1:8080

# 4. Dùng binary đã build sẵn & giữ lại log debug nếu cần
python3 -B tests/phase4/run_all.py --binary backend/target/debug/cafe-management-backend --keep-temp
```

## Cấu trúc Test Modules (68 Auto TCs)

| File | Test Cases | Nội dung |
| --- | --- | --- |
| `common.py` | — | Nạp `tests/phase0/common.py` qua `importlib.util.spec_from_file_location`, helpers CRM/Promo/POS math/Audit `details_json`, guard dev DB |
| `test_01_migration_parity.py` | `TC-P4-001` – `TC-P4-010` (10) | Static DDL parity SQLite ↔ PostgreSQL (`>= 6` files, 3 bảng mới, 7 cột `orders`, 4 cột `store_settings`, `INTEGER`↔`BIGINT`, CHECK/FK/UNIQUE/INDEX) |
| `test_02_seed_and_bootstrap.py` | `TC-P4-011` – `TC-P4-016` (6) | 4 khách hàng mẫu (`member`/`silver`/`gold`), 3 khuyến mãi (`CHAOBAN15`, Happy Hour, Combo `CF02`+`BK01`), raw SQLite constraints, restart idempotent & `SEED_DEMO_DATA=false` |
| `test_03_customers_and_loyalty.py` | `TC-P4-017` – `TC-P4-029` (13) | RBAC, CRUD khách, chuẩn hóa SĐT, trùng `409`, `/lookup`, tìm kiếm tiếng Việt, chi tiết hồ sơ, khóa khách (`cashier` `403`), `adjust-points` |
| `test_04_promotions_and_evaluate.py` | `TC-P4-030` – `TC-P4-042` (13) | RBAC, CRUD Voucher/Happy Hour/Combo, validation biên, xóa cứng chưa dùng, `evaluate` Voucher/Happy Hour (biên `[14:00,17:00)` & qua đêm `[22:00,02:00)`)/Combo |
| `test_05_pos_checkout_loyalty_refund.py` | `TC-P4-043` – `TC-P4-058` (16) | Backward-compat POS, tách bạch giảm tay/KM/điểm/VAT, cap `total_discount`, open→pay, race `usage_limit=1` & race đổi điểm, nâng hạng `member→silver→gold`, `favorite_products`, xóa mềm KM, `refund_order` đảo điểm & clawback floor |
| `test_06_settings_audit_security_restart.py` | `TC-P4-059` – `TC-P4-068` (10) | RBAC & validation `PUT /api/settings`, tương thích ngược Phase 0, `audit_logs` (`details_json`), secret scan, hồi quy Phase 1–3, persistence sau `restart()` (`ctx.tokens.clear()`), đối chiếu `balance_after` |

## Báo cáo JSON
Mặc định xuất tại `/tmp/cafe_phase4_test_report.json` (tùy biến qua `--json-out`).
