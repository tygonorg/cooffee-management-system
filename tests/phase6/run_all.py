#!/usr/bin/env python3
"""Independent black-box external integration test runner for Phase 6.

Usage:
  python3 -B tests/phase6/run_all.py
  python3 -B tests/phase6/run_all.py --base-url http://127.0.0.1:8080
  python3 -B tests/phase6/run_all.py --static-only
"""

from __future__ import annotations

import argparse
import json
import secrets
import sys
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Optional

# Ensure sibling modules resolve regardless of current working directory
THIS_DIR = Path(__file__).resolve().parent
if str(THIS_DIR) not in sys.path:
    sys.path.insert(0, str(THIS_DIR))

import test_01_migration_and_config_parity
import test_02_qr_tokens_and_public_api
import test_03_qr_approval_pos_kds
import test_04_backups_and_system_info
import test_05_security_ratelimit_audit_restart
from common import (
    DEV_BACKUP_DIR,
    DEV_DB_PATH,
    HttpClient,
    Phase6SpawnedBackend,
    Phase6TestRunner,
    TestContext,
    generate_run_id,
    make_phase6_backend,
    pick_free_port,
    snapshot_dev_data_state,
)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Cafe Management System — Phase 6 Independent QA Test Suite",
    )
    parser.add_argument(
        "--base-url",
        default=None,
        help="Trỏ vào server đang chạy (bỏ qua spawn SQLite tạm; các test Auto (Spawned) sẽ SKIP).",
    )
    parser.add_argument(
        "--port",
        type=int,
        default=18092,
        help="Cổng HTTP khi tự spawn backend tạm (mặc định: 18092).",
    )
    parser.add_argument(
        "--binary",
        type=Path,
        default=None,
        help="Đường dẫn binary cafe-management-backend đã build sẵn.",
    )
    parser.add_argument(
        "--jwt-secret",
        default=None,
        help="JWT_SECRET dùng khi spawn backend (mặc định: sinh ngẫu nhiên).",
    )
    parser.add_argument(
        "--static-only",
        action="store_true",
        help="Chỉ chạy kiểm tra tĩnh migration parity SQLite ↔ PostgreSQL & cấu hình production.",
    )
    parser.add_argument(
        "--keep-temp",
        action="store_true",
        help="Giữ lại thư mục SQLite/backups tạm & log backend sau khi chạy để debug.",
    )
    parser.add_argument(
        "--json-out",
        type=Path,
        default=Path("/tmp/cafe_phase6_test_report.json"),
        help="Đường dẫn file báo cáo JSON summary.",
    )
    parser.add_argument(
        "--startup-timeout",
        type=float,
        default=180.0,
        help="Thời gian chờ tối đa (giây) khi spawn backend.",
    )
    return parser.parse_args()


def _write_report(path: Path, report: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")


def _print_summary(report: dict, json_out: Path) -> None:
    s = report["summary"]
    print("=" * 72)
    print(f"TỔNG KẾT PHASE 6 QA ({report['mode'].upper()})")
    print(f"Base URL : {report['base_url'] or '(static-only)'}")
    print(f"Duration : {report['duration_ms']} ms")
    print(
        f"Kết quả  : TOTAL={s['total']} | PASS={s['passed']} | FAIL={s['failed']} | SKIP={s['skipped']}"
    )
    print(f"JSON Out : {json_out}")
    print("=" * 72)
    if s["failed"] > 0:
        print("CÁC TEST CASE THẤT BẠI:")
        for item in report["results"]:
            if item["status"] == "FAIL":
                print(f"  - {item['id']} ({item['group']}): {item['message']}")


def _verify_dev_data_untouched(before: tuple) -> bool:
    after = snapshot_dev_data_state()
    if before != after:
        print(
            f"[ERROR] CẢNH BÁO AN TOÀN: dữ liệu dev ({DEV_DB_PATH} / {DEV_BACKUP_DIR}) đã bị thay đổi!\n"
            f"  before={before}\n  after ={after}",
            file=sys.stderr,
        )
        return False
    return True


def main() -> int:
    args = parse_args()
    started_at = datetime.now(timezone.utc).isoformat()
    t0 = time.monotonic()
    runner = Phase6TestRunner()
    run_id = generate_run_id()
    dev_before = snapshot_dev_data_state()

    if args.static_only:
        ctx = TestContext(
            mode="static",
            base_url="",
            client=HttpClient("http://127.0.0.1:0"),
            run_id=run_id,
        )
        print("Chạy chế độ STATIC ONLY (kiểm tra parity SQLite ↔ PG & cấu hình production Phase 6)...")
        test_01_migration_and_config_parity.run(runner, ctx)
        report = runner.to_report(
            mode="static",
            base_url="",
            started_at=started_at,
            total_ms=int((time.monotonic() - t0) * 1000),
        )
        _write_report(args.json_out, report)
        _print_summary(report, args.json_out)
        if not _verify_dev_data_untouched(dev_before):
            return 2
        return 0 if report["summary"]["failed"] == 0 else 1

    all_modules = (
        test_01_migration_and_config_parity,
        test_02_qr_tokens_and_public_api,
        test_03_qr_approval_pos_kds,
        test_04_backups_and_system_info,
        test_05_security_ratelimit_audit_restart,
    )

    if args.base_url:
        base_url = args.base_url.rstrip("/")
        client = HttpClient(base_url)
        try:
            health = client.request("GET", "/api/health")
            if health.status != 200:
                print(
                    f"[ERROR] Server tại {base_url}/api/health trả HTTP {health.status}.",
                    file=sys.stderr,
                )
                return 2
        except Exception as exc:  # noqa: BLE001
            print(f"[ERROR] Không thể kết nối {base_url}: {exc}", file=sys.stderr)
            return 2

        ctx = TestContext(
            mode="external",
            base_url=base_url,
            client=client,
            run_id=run_id,
            jwt_secret=args.jwt_secret,
        )
        print(f"Chạy chế độ EXTERNAL trỏ vào {base_url} (run_id={run_id})...")
        for mod in all_modules:
            mod.run(runner, ctx)

        report = runner.to_report(
            mode="external",
            base_url=base_url,
            started_at=started_at,
            total_ms=int((time.monotonic() - t0) * 1000),
        )
        _write_report(args.json_out, report)
        _print_summary(report, args.json_out)
        if not _verify_dev_data_untouched(dev_before):
            return 2
        return 0 if report["summary"]["failed"] == 0 else 1

    # Default mode: Spawned isolated backend with temporary SQLite DB & BACKUP_DIR (/tmp/cafe_p6_qa_*)
    port = pick_free_port(args.port)
    jwt_secret = args.jwt_secret or f"qa-phase6-{secrets.token_hex(24)}"
    backend: Optional[Phase6SpawnedBackend] = None
    try:
        backend = make_phase6_backend(
            port=port,
            jwt_secret=jwt_secret,
            binary_path=args.binary,
            seed_demo_data=True,
            startup_timeout=args.startup_timeout,
            keep_temp=args.keep_temp,
            auth_rate_limit_per_min=0,
        )
        print(
            f"Khởi động backend cô lập tại {backend.base_url}\n"
            f"  SQLite tạm : {backend.db_path}\n"
            f"  BACKUP_DIR : {backend.backup_dir}"
        )
        if args.keep_temp:
            print(f"  (--keep-temp bật: log lưu tại {backend.log_path})")
        backend.start()

        ctx = TestContext(
            mode="spawned",
            base_url=backend.base_url,
            client=HttpClient(backend.base_url),
            run_id=run_id,
            jwt_secret=jwt_secret,
            db_path=backend.db_path,
            backend=backend,
            binary_path=args.binary,
            startup_timeout=args.startup_timeout,
            keep_temp=args.keep_temp,
        )
        for mod in all_modules:
            mod.run(runner, ctx)
    except Exception as exc:  # noqa: BLE001
        print(f"[ERROR] Không thể khởi tạo môi trường kiểm thử spawned: {exc}", file=sys.stderr)
        return 2
    finally:
        if backend is not None:
            backend.cleanup()

    report = runner.to_report(
        mode="spawned",
        base_url=f"http://127.0.0.1:{port}",
        started_at=started_at,
        total_ms=int((time.monotonic() - t0) * 1000),
    )
    _write_report(args.json_out, report)
    _print_summary(report, args.json_out)
    if not _verify_dev_data_untouched(dev_before):
        return 2
    return 0 if report["summary"]["failed"] == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
