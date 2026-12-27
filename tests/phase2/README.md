# Bộ Test Tự động Độc lập — Phase 2 (Black-Box / External Integration)

Bộ test kiểm thử độc lập cho **Phase 2 — Barista KDS Realtime (SSE) & Quản lý Ca / Kiểm đếm Mệnh giá VNĐ / Bàn giao Ca 2 bên bằng PIN**, viết hoàn toàn bằng **Python 3 Standard Library** (không cần `pip install`, zero external dependencies), nạp an toàn `tests/phase0/common.py` qua `importlib.util.spec_from_file_location` để tránh circular import.

Tài liệu Test Plan & danh sách đầy đủ **102 Test Cases** (`80 Auto` + `22 Manual UI`): [docs/testing/PHASE_2_TEST_PLAN.md](../../docs/testing/PHASE_2_TEST_PLAN.md).

## 1. Cấu trúc thư mục

```text
tests/phase2/
├── README.md                              # Hướng dẫn sử dụng (file này)
├── common.py                              # Phase 2 helpers, SseStreamClient (http.client), guard DEV_DB_PATH
├── test_01_migration_parity.py            # TC-P2-001..008: Static SQLite ↔ PostgreSQL parity (shifts, cash_movements, indexes)
├── test_02_kds_queue_and_rbac.py          # TC-P2-009..022: KDS FIFO queue, status transitions, RBAC, alias & validation
├── test_03_kds_sse_realtime.py            # TC-P2-023..034: SSE Bearer/?token=, 401 locked/expired, <2s realtime events
├── test_04_shifts_lifecycle_and_linking.py # TC-P2-035..046: Shift open/409/race, CA-YYYYMMDD-01, auto-link shift_id
├── test_05_cash_movements.py              # TC-P2-047..056: cash_in/cash_out/cash_drop, approved_by_pin, expected_cash
├── test_06_close_handover_and_history.py  # TC-P2-057..074: Denominations 500k->1k, handover PIN, Z-Report, history & audit
├── test_07_security_and_regression.py     # TC-P2-075..080: Raw SQLite idx_shifts_single_open, FK, leak scan, restart
└── run_all.py                             # Runner tổng hợp (mặc định port 18084, /tmp/cafe_p2_qa_*, JSON summary)
```

## 2. Yêu cầu

- **Python 3.9+** (`python3 --version`)
- **Chế độ mặc định (Spawned):** Rust/Cargo toolchain hoặc binary backend đã build sẵn tại `backend/target/debug/cafe-management-backend` / `backend/target/release/cafe-management-backend`.
- **Cô lập dữ liệu tuyệt đối:** Runner tạo thư mục tạm `/tmp/cafe_p2_qa_*/`, kiểm tra guard `DEV_DB_PATH` và chụp `(size, mtime_ns)` trước/sau để đảm bảo `backend/data/dashboard.db` không bao giờ bị chạm tới.

## 3. Các chế độ chạy

### Chế độ A — Tự động spawn Backend với SQLite DB tạm cô lập (Khuyến nghị)

Mặc định dùng cổng `18084` (tự dò cổng rảnh nếu bận), chạy đủ **80/80 test cases tự động** (`8 Auto (Static)` + `4 Auto (Spawned)` + `68 Auto` HTTP):

```bash
python3 tests/phase2/run_all.py
```

Hoặc chỉ định binary build sẵn:

```bash
python3 tests/phase2/run_all.py --binary backend/target/release/cafe-management-backend --port 18084
```

### Chế độ B — Trỏ vào server đang chạy (`--base-url`)

Dùng để nghiệm thu lại trên **PostgreSQL thật** (`docker compose up --build`) hoặc staging:

```bash
python3 tests/phase2/run_all.py --base-url http://127.0.0.1:8080
```

Lưu ý: Không chạy trực tiếp trên DB production thật (vì suite tạo user QA tạm, đơn hàng, ca làm việc, phiếu thu/chi và audit log).

### Chế độ C — Chỉ kiểm tra tĩnh Migration Parity (không cần server/Cargo)

```bash
python3 -B tests/phase2/run_all.py --static-only
```

## 4. Tùy chọn CLI của `run_all.py`

| Tham số | Mặc định | Ý nghĩa |
| --- | --- | --- |
| `--base-url URL` | _(trống → Spawned)_ | Trỏ vào backend đang chạy thay vì tự spawn |
| `--port PORT` | `18084` | Cổng HTTP khi spawn backend tạm |
| `--binary PATH` | _(tự dò debug/release/cargo run)_ | Đường dẫn binary `cafe-management-backend` |
| `--jwt-secret STR` | _(sinh ngẫu nhiên)_ | Secret HS256 dùng khi spawn backend (hoặc test JWT hết hạn ở external) |
| `--static-only` | `false` | Chỉ chạy `test_01_migration_parity.py` |
| `--keep-temp` | `false` | Giữ lại thư mục SQLite tạm để điều tra khi lỗi |
| `--json-out PATH` | `/tmp/cafe_phase2_test_report.json` | Nơi lưu báo cáo JSON chi tiết từng test case |
| `--startup-timeout SEC` | `180` | Thời gian chờ tối đa khi spawn backend |

## 5. Kiểm tra tĩnh cú pháp & dọn sạch `__pycache__`

```bash
python3 -m py_compile tests/phase2/*.py && python3 -B tests/phase2/run_all.py --static-only && rm -rf tests/phase2/__pycache__
```
