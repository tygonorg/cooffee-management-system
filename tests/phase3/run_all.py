#!/usr/bin/env python3
"""Independent black-box external integration test runner for Phase 3.

Usage:
  python3 tests/phase3/run_all.py
  python3 tests/phase3/run_all.py --base-url http://127.0.0.1:8080
  python3 tests/phase3/run_all.py --static-only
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

import test_01_migration_parity
import test_02_seed_and_bootstrap
import test_03_suppliers_and_pricelist
import test_04_purchase_orders_wac_payables
import test_05_recipes_bom_cogs_pos
import test_06_ingredients_waste_stocktakes_alerts
import test_07_audit_rbac_overview_regression
from common import (
    DEV_DB_PATH,
    HttpClient,
    Phase3TestRunner,
    SpawnedBackend,
    TestContext,
    generate_run_id,
    make_phase3_backend,
    pick_free_port,
    snapshot_dev_db_state,
)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Cafe Management System — Phase 3 Independent QA Test Suite",
    )
    parser.add_argument(
        "--base-url",
        default=None,
        help="Trỏ vào server đang chạy (bỏ qua spawn SQLite tạm; các test Auto (Spawned) sẽ SKIP).",
    )
    parser.add_argument(
        "--port",
        type=int,
        default=18086,
        help="Cổng HTTP khi tự spawn backend tạm (mặc định: 18086).",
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
        help="Chỉ chạy kiểm tra tĩnh parity giữa SQLite & PostgreSQL migrations Phase 3.",
    )
    parser.add_argument(
        "--keep-temp",
        action="store_true",
        help="Giữ lại thư mục SQLite tạm & log backend sau khi chạy để debug.",
    )
    parser.add_argument(
        "--json-out",
        type=Path,
        default=Path("/tmp/cafe_phase3_test_report.json"),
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
    print(f"TỔNG KẾT PHASE 3 QA ({report['mode'].upper()})")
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


def _verify_dev_db_untouched(before: Optional[tuple[int, int]]) -> bool:
    after = snapshot_dev_db_state()
    if before != after:
        print(
            f"[ERROR] CẢNH BÁO AN TOÀN: dev DB {DEV_DB_PATH} đã bị thay đổi! before={before}, after={after}",
            file=sys.stderr,
        )
        return False
    return True


def main() -> int:
    args = parse_args()
    started_at = datetime.now(timezone.utc).isoformat()
    t0 = time.monotonic()
    runner = Phase3TestRunner()
    run_id = generate_run_id()
    dev_db_before = snapshot_dev_db_state()

    if args.static_only:
        ctx = TestContext(
            mode="static",
            base_url="",
            client=HttpClient("http://127.0.0.1:0"),
            run_id=run_id,
        )
        print("Chạy chế độ STATIC ONLY (kiểm tra parity SQLite ↔ PostgreSQL migrations Phase 3)...")
        test_01_migration_parity.run(runner, ctx)
        report = runner.to_report(
            mode="static",
            base_url="",
            started_at=started_at,
            total_ms=int((time.monotonic() - t0) * 1000),
        )
        _write_report(args.json_out, report)
        _print_summary(report, args.json_out)
        if not _verify_dev_db_untouched(dev_db_before):
            return 2
        return 0 if report["summary"]["failed"] == 0 else 1

    # Ordered so seed checks run on clean bootstrap before mutations, and audit checks run last
    all_modules = (
        test_01_migration_parity,
        test_02_seed_and_bootstrap,
        test_03_suppliers_and_pricelist,
        test_04_purchase_orders_wac_payables,
        test_05_recipes_bom_cogs_pos,
        test_06_ingredients_waste_stocktakes_alerts,
        test_07_audit_rbac_overview_regression,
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
        if not _verify_dev_db_untouched(dev_db_before):
            return 2
        return 0 if report["summary"]["failed"] == 0 else 1

    # Default mode: Spawned isolated backend with temporary SQLite DB (/tmp/cafe_p3_qa_*)
    port = pick_free_port(args.port)
    jwt_secret = args.jwt_secret or f"qa-phase3-{secrets.token_hex(24)}"
    backend: Optional[SpawnedBackend] = None
    try:
        backend = make_phase3_backend(
            port=port,
            jwt_secret=jwt_secret,
            binary_path=args.binary,
            seed_demo_data=True,
            startup_timeout=args.startup_timeout,
            keep_temp=args.keep_temp,
        )
        print(
            f"Khởi động backend cô lập tại {backend.base_url} với SQLite tạm: {backend.db_path}"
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
    if not _verify_dev_db_untouched(dev_db_before):
        return 2
    return 0 if report["summary"]["failed"] == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
