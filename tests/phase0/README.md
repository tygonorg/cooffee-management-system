# Bộ Test Tự động Độc lập — Phase 0 (Black-Box / External Integration)

Bộ test kiểm thử độc lập cho **Phase 0** của Hệ thống Quản lý Quán Cà Phê, viết hoàn toàn bằng **Python 3 Standard Library** (không cần `pip install`, zero external dependencies).

Tài liệu Test Plan & danh sách đầy đủ 108 Test Cases: [docs/testing/PHASE_0_TEST_PLAN.md](../../docs/testing/PHASE_0_TEST_PLAN.md).

## 1. Cấu trúc thư mục

```text
tests/phase0/
├── README.md                       # Hướng dẫn sử dụng (file này)
├── common.py                       # HTTP client, TestSuite runner, SpawnedBackend cô lập
├── test_01_migration_parity.py     # TC-P0-088..092: Static SQLite ↔ PostgreSQL parity
├── test_02_bootstrap_and_health.py # TC-P0-001..009: Health, CORS, seed, idempotency, SEED=false
├── test_03_auth_and_jwt.py         # TC-P0-010..040: Login, PIN, JWT tamper/expire/revoke
├── test_04_rbac.py                 # TC-P0-041..052: RBAC matrix & chống leo thang đặc quyền
├── test_05_users_crud.py           # TC-P0-053..068: Users CRUD, validation, PIN unique, filters
├── test_06_settings_overview.py    # TC-P0-069..080: Store settings, VietQR, overview KPIs
├── test_07_audit_and_security.py   # TC-P0-081..087: Audit logs, filters, pagination, FK, leak scan
└── run_all.py                      # Runner tổng hợp (exit 0 khi pass 100%, xuất JSON summary)
```

## 2. Yêu cầu

- **Python 3.9+** (`python3 --version`)
- **Chế độ mặc định (Spawned):** Rust/Cargo toolchain (hoặc binary backend đã build sẵn tại `backend/target/debug/cafe-management-backend` hoặc `backend/target/release/cafe-management-backend`).
- **Không** đụng chạm hay ghi dữ liệu vào `backend/data/dashboard.db` của môi trường dev.

## 3. Các chế độ chạy

### Chế độ A — Tự động spawn Backend với SQLite DB tạm cô lập (Khuyến nghị)

Runner tự tạo thư mục tạm trong `/tmp/cafe_p0_qa_*/`, khởi động backend trên port `18080` với `JWT_SECRET` riêng, chạy **đầy đủ 92/92 test cases tự động** (gồm HTTP, kiểm tra DB trực tiếp, restart idempotency, `SEED_DEMO_DATA=false`, JWT expired/wrong-secret, `ON DELETE SET NULL`, và static migration parity), sau đó tự dừng server & xóa thư mục tạm:

```bash
python3 tests/phase0/run_all.py
```

Nếu đã build sẵn binary release hoặc ở đường dẫn khác:

```bash
python3 tests/phase0/run_all.py --binary backend/target/release/cafe-management-backend --port 18081
```

### Chế độ B — Trỏ vào server đang chạy (`--base-url`)

Dùng để chạy lại trên backend đã bật sẵn (ví dụ **PostgreSQL** qua `docker compose up --build` hoặc SQLite staging):

```bash
python3 tests/phase0/run_all.py --base-url http://127.0.0.1:8080
```

Lưu ý khi chạy với `--base-url`:
- Chạy **76 test HTTP + 5 test static migration parity = 81 test**; **11 test `Auto (Spawned)`** (cần `JWT_SECRET` kiểm soát được hoặc truy cập trực tiếp file SQLite) sẽ tự động được đánh dấu `SKIP` kèm lý do.
- Bộ test **tự khôi phục `store_settings`** về giá trị gốc trong `finally` và dùng tiền tố username ngẫu nhiên `qa_<run_id>_...` cho các tài khoản test mới.
- Tránh chạy vào DB production thật (chỉ chạy vào DB test/dev được phép tạo user thử nghiệm và ghi audit log).

### Chế độ C — Chỉ kiểm tra tĩnh Migration Parity (không cần server/Cargo)

```bash
python3 tests/phase0/run_all.py --static-only
```

## 4. Tùy chọn CLI của `run_all.py`

| Tham số | Mặc định | Ý nghĩa |
| --- | --- | --- |
| `--base-url URL` | _(trống → Spawned)_ | Trỏ vào backend đang chạy thay vì tự spawn |
| `--port PORT` | `18080` | Cổng HTTP khi spawn backend tạm |
| `--binary PATH` | _(tự dò debug/release/cargo run)_ | Đường dẫn binary `cafe-management-backend` |
| `--jwt-secret STR` | _(sinh ngẫu nhiên cho phiên test)_ | Secret HS256 dùng khi spawn backend |
| `--static-only` | `false` | Chỉ chạy `test_01_migration_parity.py` |
| `--keep-temp` | `false` | Giữ lại thư mục SQLite tạm để điều tra khi lỗi |
| `--json-out PATH` | `/tmp/cafe_phase0_test_report.json` | Nơi lưu báo cáo JSON chi tiết từng test case |
| `--startup-timeout SEC` | `180` | Thời gian chờ tối đa khi spawn backend |

## 5. Cách đọc kết quả & Exit Code

- **Stdout:** In từng test case theo định dạng `[PASS]`, `[FAIL]`, `[SKIP]` kèm mã `TC-P0-xxx`, thời gian thực thi (ms), lý do fail/skip và bảng tổng kết cuối.
- **JSON Summary:** Ghi mặc định tại `/tmp/cafe_phase0_test_report.json` (giúp git working tree luôn sạch), gồm:
  - `mode`, `base_url`, `started_at`, `finished_at`, `duration_ms`
  - `summary`: `total`, `passed`, `failed`, `skipped`
  - `results[]`: `id`, `group`, `title`, `status`, `duration_ms`, `message`
- **Exit Code:**
  - `0`: Không có test case `FAIL` (pass 100% các test thực thi).
  - `1`: Có ít nhất 1 test case `FAIL`.
  - `2`: Lỗi khởi tạo môi trường (VD không spawn được server hoặc không kết nối được `--base-url`).

## 6. Kiểm tra cú pháp bộ test (không thực thi)

```bash
python3 -m py_compile tests/phase0/*.py
```
