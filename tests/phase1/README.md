# Bộ Test Tự động Độc lập — Phase 1 (Black-Box / External Integration)

Bộ test kiểm thử độc lập cho **Phase 1 — MVP Vận hành Quán (Menu, Bàn, POS, VietQR, In Bill & Sổ vết Tiền mặt theo Hóa đơn)**, viết hoàn toàn bằng **Python 3 Standard Library** (không cần `pip install`, zero external dependencies), tái sử dụng an toàn các primitive dùng chung từ `tests/phase0/common.py`.

Tài liệu Test Plan & danh sách đầy đủ **116 Test Cases** (`95 Auto` + `21 Manual UI`): [docs/testing/PHASE_1_TEST_PLAN.md](../../docs/testing/PHASE_1_TEST_PLAN.md).

## 1. Cấu trúc thư mục

```text
tests/phase1/
├── README.md                              # Hướng dẫn sử dụng (file này)
├── common.py                              # Phase 1 helpers & wrapper SpawnedBackend cô lập (/tmp/cafe_p1_qa_*)
├── test_01_migration_parity.py            # TC-P1-001..006: Static SQLite ↔ PostgreSQL parity (13 bảng, 29 index)
├── test_02_seed_and_bootstrap.py          # TC-P1-007..013: Migrations, seed menu/bàn, idempotency, SEED=false
├── test_03_menu_and_modifiers.py          # TC-P1-014..033: Menu/Modifiers CRUD, RBAC, SKU unique, Vietnamese search
├── test_04_zones_tables.py                # TC-P1-034..049: Zones/Tables CRUD, lifecycle, Transfer, Merge, Split
├── test_05_pos_orders_and_math.py         # TC-P1-050..068: Sequential invoice, VNĐ math, VAT, modifiers, snapshots
├── test_06_payments_cash_ledger_refund.py # TC-P1-069..088: Split pay, cash_ledger, concurrency, cancel, refund
├── test_07_dashboard_and_regression.py    # TC-P1-089..095: Sales summary, overview backward compat, leak scan
└── run_all.py                             # Runner tổng hợp (exit 0 khi pass 100%, xuất JSON summary)
```

## 2. Yêu cầu

- **Python 3.9+** (`python3 --version`)
- **Chế độ mặc định (Spawned):** Rust/Cargo toolchain (hoặc binary backend đã build sẵn tại `backend/target/debug/cafe-management-backend` hoặc `backend/target/release/cafe-management-backend`).
- **Tuyệt đối không** đọc/ghi `backend/data/dashboard.db`.

## 3. Các chế độ chạy

### Chế độ A — Tự động spawn Backend với SQLite DB tạm cô lập (Khuyến nghị)

Runner tạo thư mục tạm riêng `/tmp/cafe_p1_qa_*/`, khởi động backend trên cổng `18082` (tự dò cổng rảnh nếu bận), chạy đầy đủ **95/95 test cases tự động** (`6 Auto (Static)` + `8 Auto (Spawned)` + `81 Auto` HTTP), sau đó dừng server & dọn thư mục tạm:

```bash
python3 tests/phase1/run_all.py
```

Hoặc chỉ định binary build sẵn:

```bash
python3 tests/phase1/run_all.py --binary backend/target/release/cafe-management-backend --port 18083
```

### Chế độ B — Trỏ vào server đang chạy (`--base-url`)

Dùng để chạy lại trên **PostgreSQL thật** (VD qua `docker compose up --build`) hoặc server staging:

```bash
python3 tests/phase1/run_all.py --base-url http://127.0.0.1:8080
```

Lưu ý ở chế độ `--base-url`:
- Chạy **81 test HTTP + 6 test static migration parity = 87 test**; **8 test `Auto (Spawned)`** tự động `SKIP` kèm lý do.
- Các phép đo `invoice_number`, `cash_ledger`, `sales-summary` đều dùng **delta so với baseline**, tự tạo dữ liệu QA riêng theo tiền tố `qa_<run_id>`, và **tự khôi phục `store_settings`** trong `finally`.
- Không chạy trực tiếp vào DB production thật (do suite tạo hóa đơn, bút toán tiền mặt và audit log thử nghiệm).

### Chế độ C — Chỉ kiểm tra tĩnh Migration Parity (không cần server/Cargo)

```bash
python3 tests/phase1/run_all.py --static-only
```

## 4. Tùy chọn CLI của `run_all.py`

| Tham số | Mặc định | Ý nghĩa |
| --- | --- | --- |
| `--base-url URL` | _(trống → Spawned)_ | Trỏ vào backend đang chạy thay vì tự spawn |
| `--port PORT` | `18082` | Cổng HTTP khi spawn backend tạm |
| `--binary PATH` | _(tự dò debug/release/cargo run)_ | Đường dẫn binary `cafe-management-backend` |
| `--jwt-secret STR` | _(sinh ngẫu nhiên cho phiên test)_ | Secret HS256 dùng khi spawn backend |
| `--static-only` | `false` | Chỉ chạy `test_01_migration_parity.py` |
| `--keep-temp` | `false` | Giữ lại thư mục SQLite tạm để điều tra khi lỗi |
| `--json-out PATH` | `/tmp/cafe_phase1_test_report.json` | Nơi lưu báo cáo JSON chi tiết từng test case |
| `--startup-timeout SEC` | `180` | Thời gian chờ tối đa khi spawn backend |

## 5. Cách đọc kết quả & Exit Code

- **Stdout:** In `[PASS]`, `[FAIL]`, `[SKIP]` kèm mã `TC-P1-xxx`, thời gian (ms), thông báo lỗi/skip và bảng tổng kết cuối.
- **JSON Summary:** Ghi mặc định tại `/tmp/cafe_phase1_test_report.json`.
- **Exit Code:** `0` khi không có test case `FAIL`; `1` khi có ≥ 1 test case `FAIL`; `2` khi lỗi khởi tạo môi trường.

## 6. Kiểm tra cú pháp (không thực thi)

```bash
python3 -m py_compile tests/phase1/*.py
```
