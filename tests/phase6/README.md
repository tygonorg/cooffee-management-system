# Bộ Test Tự động Độc lập — Phase 6 QA (Final v1.0)
# QR Order Tự Gọi Món Tại Bàn, Sao Lưu / Kiểm Tra Toàn Vẹn / Tải Xuống DB & Production Hardening

> **Tài liệu kế hoạch kiểm thử:** [../../docs/testing/PHASE_6_TEST_PLAN.md](../../docs/testing/PHASE_6_TEST_PLAN.md)  
> **Phụ thuộc:** **Zero external dependencies** (chỉ dùng Python 3.9+ stdlib)  
> **Cổng mặc định (spawned):** `18092` (`--port` để đổi; instance phụ Rate Limiter dùng cổng trống từ `18093`)  
> **Thư mục tạm SQLite & BACKUP_DIR:** `/tmp/cafe_p6_qa_*` (bảo vệ bằng `guard_not_dev_path()` — cấm chạm `backend/data/dashboard.db` và `backend/data/backups`)

## Cách chạy

```bash
# 1. Kiểm tra tĩnh migration parity SQLite ↔ PostgreSQL & cấu hình production (12 TCs)
python3 -B tests/phase6/run_all.py --static-only

# 2. Chạy đầy đủ 64 test tự động trên backend SQLite tạm cô lập (mặc định port 18092)
python3 -B tests/phase6/run_all.py

# 3. Dùng binary đã build sẵn & giữ lại log debug nếu cần
python3 -B tests/phase6/run_all.py --binary backend/target/debug/cafe-management-backend --keep-temp

# 4. Trỏ tới server đang chạy (PostgreSQL thật / staging — các test Auto (Spawned) sẽ SKIP)
python3 -B tests/phase6/run_all.py --base-url http://127.0.0.1:8080
```

## Cấu trúc Test Modules (64 Auto TCs)

| File | Test Cases | Số TC | Nội dung |
| --- | --- | :---: | --- |
| `common.py` | — | — | Nạp `tests/phase0/common.py` qua `importlib.util.spec_from_file_location("phase0_common", ...)`, `Phase6SpawnedBackend` cô lập `BACKUP_DIR` & `AUTH_RATE_LIMIT_PER_MIN`, `SseStreamClient` (`http.client`), `http_get_raw()`, guard `backend/data/` |
| `test_01_migration_and_config_parity.py` | `TC-P6-001` – `TC-P6-012` | 12 | Static DDL parity SQLite ↔ PG (`>= 8` files, 7 cũ nguyên vẹn, `cafe_tables.qr_token` + unique index, `qr_order_requests`, `backup_records`, `INTEGER`↔`BIGINT`, PK/UNIQUE/4 CHECK/4 FK/5 INDEX, an toàn DDL), `frontend/nginx.conf`, `docker-compose*.yml`, `.env.example`, lock order `71001 < 71007 < FOR UPDATE`, Vite code splitting & public `/order/:qrToken` |
| `test_02_qr_tokens_and_public_api.py` | `TC-P6-013` – `TC-P6-026` | 14 | 12 bàn seed 32 hex chars, bàn mới tự sinh, auto-backfill khi restart, RBAC & rotate token (mã cũ `404` + `audit_logs`), public menu không JWT (ẩn `out_of_stock`/`inactive`, không rò rỉ cost/bank/hash/qr_token), token sai/bàn khóa `404`, validation đơn QR, server-side pricing chống giả mạo giá, mã tuần tự `QR-YYYYMMDD-0001`, SSE `qr_order.created`, status & chống IDOR `404` |
| `test_03_qr_approval_pos_kds.py` | `TC-P6-027` – `TC-P6-038` | 12 | RBAC `/api/qr-orders*`, lọc & FIFO, Kịch bản A (bàn trống → đơn mới `HD-...`, `occupied`, KDS, poll `invoice_number`, SSE `qr_order.reviewed` + `order.created`), Kịch bản B (bàn đang `open` → gộp món không tạo đơn 2, SSE `order.items_updated`), chặn xử lý lại `409`, reject bắt buộc `reason` (`400`) + SSE + poll `reject_reason`, tái kiểm tra `out_of_stock` khi duyệt |
| `test_04_backups_and_system_info.py` | `TC-P6-039` – `TC-P6-051` | 13 | RBAC **`admin` ONLY** (`manager`/`cashier`/`barista` `403`), `/api/system/info`, hot backup `VACUUM INTO` vào temp `BACKUP_DIR`, list/count, `/verify` (`ok=true`, `table_count >= 28` khớp live DB), mở trực tiếp `.db` bằng `sqlite3` (`PRAGMA integrity_check == 'ok'`), `/download` (`attachment`, byte khớp 100%, mở được bằng `sqlite3`), missing file, chống path traversal `../`, `DELETE` (`204`), file hỏng, WAL concurrent backup, body rỗng & trim note |
| `test_05_security_ratelimit_audit_restart.py` | `TC-P6-052` – `TC-P6-064` | 13 | 3 Security Headers trên 200/401/403/404/429, `AUTH_RATE_LIMIT_PER_MIN=0` không chặn dev/test, spawned phụ `AUTH_RATE_LIMIT_PER_MIN=3` (3 req OK → req 4 `429` + `Retry-After` + JSON tiếng Việt, shared IP + cô lập IP khác + `X-Real-IP` + miễn `/api/health`), graceful shutdown `SIGTERM` exit `0`, `audit_logs` (`details_json`), quét rò rỉ secret, raw SQLite constraints Phase 6, hồi quy Phase 0–5, persistence sau `restart()` (`ctx.tokens.clear()`), xác nhận cô lập `backend/data/` |

## Báo cáo JSON
Mặc định xuất tại `/tmp/cafe_phase6_test_report.json` (tùy biến qua `--json-out`).
