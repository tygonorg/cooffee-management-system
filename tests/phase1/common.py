"""Shared helpers for the independent Phase 1 black-box test suite.

Zero external dependencies: Python 3.9+ standard library only.
Reuses safe base primitives from tests/phase0/common.py without modifying them.
"""

from __future__ import annotations

import importlib.util
import json
import sqlite3
import sys
import tempfile
from dataclasses import asdict
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any, Dict, List, Optional

REPO_ROOT = Path(__file__).resolve().parents[2]
PHASE0_COMMON_PATH = REPO_ROOT / "tests" / "phase0" / "common.py"


def _load_phase0_common() -> Any:
    existing = sys.modules.get("phase0_common")
    if existing is not None:
        return existing
    spec = importlib.util.spec_from_file_location("phase0_common", PHASE0_COMMON_PATH)
    if spec is None or spec.loader is None:
        raise ImportError(f"Không thể nạp module dùng chung từ {PHASE0_COMMON_PATH}")
    module = importlib.util.module_from_spec(spec)
    sys.modules["phase0_common"] = module
    spec.loader.exec_module(module)
    return module


_p0 = _load_phase0_common()

BACKEND_DIR = _p0.BACKEND_DIR
DEMO_ACCOUNTS = _p0.DEMO_ACCOUNTS
DEV_DB_PATH = _p0.DEV_DB_PATH
HttpClient = _p0.HttpClient
HttpResponse = _p0.HttpResponse
SkipTest = _p0.SkipTest
SpawnedBackend = _p0.SpawnedBackend
TestContext = _p0.TestContext
TestRunner = _p0.TestRunner
assert_eq = _p0.assert_eq
assert_error_json = _p0.assert_error_json
assert_no_secret_keys = _p0.assert_no_secret_keys
assert_status = _p0.assert_status
assert_true = _p0.assert_true
generate_run_id = _p0.generate_run_id
iter_all_audit_logs = _p0.iter_all_audit_logs
pick_free_port = _p0.pick_free_port

VN_TZ = timezone(timedelta(hours=7))


class Phase1TestRunner(TestRunner):
    """TestRunner wrapper emitting the Phase 1 report identifier."""

    def to_report(
        self,
        *,
        mode: str,
        base_url: str,
        started_at: str,
        total_ms: int,
    ) -> Dict[str, Any]:
        return {
            "suite": "cafe-management-phase1-qa",
            "mode": mode,
            "base_url": base_url,
            "started_at": started_at,
            "finished_at": datetime.now(timezone.utc).isoformat(),
            "duration_ms": total_ms,
            "summary": self.summary(),
            "results": [asdict(r) for r in self.results],
        }


def make_phase1_backend(
    *,
    port: int,
    jwt_secret: str,
    binary_path: Optional[Path] = None,
    seed_demo_data: bool = True,
    cors_origin: str = "http://localhost:5173",
    store_timezone: str = "Asia/Ho_Chi_Minh",
    startup_timeout: float = 180.0,
    keep_temp: bool = False,
    db_name: str = "test.db",
) -> SpawnedBackend:
    """Create an isolated SpawnedBackend whose temp dir uses the cafe_p1_qa_ prefix."""
    temp_dir = Path(tempfile.mkdtemp(prefix="cafe_p1_qa_"))
    backend = SpawnedBackend(
        port=port,
        jwt_secret=jwt_secret,
        binary_path=binary_path,
        seed_demo_data=seed_demo_data,
        cors_origin=cors_origin,
        store_timezone=store_timezone,
        startup_timeout=startup_timeout,
        keep_temp=keep_temp,
        temp_dir=temp_dir,
        db_name=db_name,
    )
    # Transfer ownership so backend.cleanup() deletes the temporary folder unless keep_temp=True.
    backend._owns_temp_dir = True  # noqa: SLF001
    return backend


def round_half_up_pct(amount: int, percent: int) -> int:
    """Matches Rust backend compute_order_totals: (amount * pct + 50) // 100."""
    return (amount * max(0, min(100, percent)) + 50) // 100


def compute_expected_totals(
    subtotal: int,
    discount_type: str = "none",
    discount_value: int = 0,
    vat_percent: int = 0,
) -> Dict[str, int]:
    """Mirror integer VNĐ calculation from backend/src/models/order.rs."""
    if discount_type == "percent":
        discount_amount = round_half_up_pct(subtotal, discount_value)
    elif discount_type == "fixed":
        discount_amount = max(0, min(subtotal, discount_value))
    else:
        discount_amount = 0
    after_discount = max(0, subtotal - discount_amount)
    vat_amount = round_half_up_pct(after_discount, vat_percent)
    total_amount = after_discount + vat_amount
    return {
        "subtotal": subtotal,
        "discount_amount": discount_amount,
        "vat_amount": vat_amount,
        "total_amount": total_amount,
    }


def vn_today_str() -> str:
    return datetime.now(VN_TZ).strftime("%Y-%m-%d")


def vn_invoice_prefix() -> str:
    return f"HD-{datetime.now(VN_TZ).strftime('%Y%m%d')}-"


def parse_invoice_seq(invoice_number: str) -> int:
    parts = invoice_number.split("-")
    assert_true(
        len(parts) == 3 and parts[0] == "HD" and parts[1].isdigit() and parts[2].isdigit(),
        f"Mã hóa đơn sai định dạng HD-YYYYMMDD-xxxx: {invoice_number!r}",
    )
    return int(parts[2])


def alloc_sku(ctx: TestContext, label: str) -> str:
    clean = "".join(ch for ch in label.upper() if ch.isalnum())[:10]
    return f"QA{ctx.run_id.upper()}{clean}"


def alloc_name(ctx: TestContext, label: str) -> str:
    return f"[QA-{ctx.run_id}] {label}"


def get_settings(ctx: TestContext, token: Optional[str] = None) -> Dict[str, Any]:
    tok = token or ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request("GET", "/api/settings", token=tok)
    assert_status(resp, 200, "GET /api/settings")
    return resp.json_body


def restore_settings(ctx: TestContext, snapshot: Dict[str, Any]) -> None:
    admin_tok = ctx.ensure_demo_tokens()["admin"]
    payload = {
        "store_name": snapshot["store_name"],
        "address": snapshot.get("address", ""),
        "phone": snapshot.get("phone", ""),
        "bank_bin": snapshot.get("bank_bin", ""),
        "bank_account_no": snapshot.get("bank_account_no", ""),
        "bank_account_name": snapshot.get("bank_account_name", ""),
        "vat_percent": snapshot.get("vat_percent", 0),
        "receipt_paper_width": snapshot.get("receipt_paper_width", "80mm"),
        "receipt_footer": snapshot.get("receipt_footer", ""),
        "timezone": snapshot.get("timezone", "Asia/Ho_Chi_Minh"),
    }
    resp = ctx.client.request("PUT", "/api/settings", token=admin_tok, json_body=payload)
    assert_status(resp, 200, "restore_settings")


def set_vat_percent(ctx: TestContext, vat_percent: int, base: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
    admin_tok = ctx.ensure_demo_tokens()["admin"]
    snap = base or get_settings(ctx, admin_tok)
    payload = {
        "store_name": snap["store_name"],
        "address": snap.get("address", ""),
        "phone": snap.get("phone", ""),
        "bank_bin": snap.get("bank_bin", ""),
        "bank_account_no": snap.get("bank_account_no", ""),
        "bank_account_name": snap.get("bank_account_name", ""),
        "vat_percent": vat_percent,
        "receipt_paper_width": snap.get("receipt_paper_width", "80mm"),
        "receipt_footer": snap.get("receipt_footer", ""),
        "timezone": snap.get("timezone", "Asia/Ho_Chi_Minh"),
    }
    resp = ctx.client.request("PUT", "/api/settings", token=admin_tok, json_body=payload)
    assert_status(resp, 200, f"set_vat_percent({vat_percent})")
    return resp.json_body


def get_pos_menu(ctx: TestContext, role: str = "cashier") -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request("GET", "/api/menu/pos", token=tok)
    assert_status(resp, 200, "GET /api/menu/pos")
    return resp.json_body


def create_qa_category(ctx: TestContext, label: str, *, is_active: bool = True, sort_order: int = 90) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        "/api/categories",
        token=tok,
        json_body={
            "name": alloc_name(ctx, label),
            "description": f"Danh mục kiểm thử {label}",
            "sort_order": sort_order,
            "is_active": is_active,
        },
    )
    assert_status(resp, 201, f"create_qa_category({label})")
    return resp.json_body


def create_qa_product(
    ctx: TestContext,
    category_id: str,
    sku_label: str,
    name: str,
    base_price: int,
    *,
    status: str = "available",
    variants: Optional[List[Dict[str, Any]]] = None,
    modifier_group_ids: Optional[List[str]] = None,
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    payload: Dict[str, Any] = {
        "category_id": category_id,
        "sku": alloc_sku(ctx, sku_label),
        "name": name,
        "description": f"Món kiểm thử QA {ctx.run_id}",
        "base_price": base_price,
        "status": status,
        "variants": variants or [],
        "modifier_group_ids": modifier_group_ids or [],
    }
    resp = ctx.client.request("POST", "/api/products", token=tok, json_body=payload)
    assert_status(resp, 201, f"create_qa_product({sku_label})")
    return resp.json_body


def create_qa_zone(ctx: TestContext, label: str, *, is_active: bool = True, sort_order: int = 90) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        "/api/zones",
        token=tok,
        json_body={
            "name": alloc_name(ctx, label),
            "sort_order": sort_order,
            "is_active": is_active,
        },
    )
    assert_status(resp, 201, f"create_qa_zone({label})")
    return resp.json_body


def create_qa_table(
    ctx: TestContext,
    zone_id: str,
    label: str,
    *,
    capacity: int = 4,
    status: str = "available",
    is_active: bool = True,
    sort_order: int = 90,
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        "/api/tables",
        token=tok,
        json_body={
            "zone_id": zone_id,
            "name": alloc_name(ctx, label),
            "capacity": capacity,
            "status": status,
            "sort_order": sort_order,
            "is_active": is_active,
        },
    )
    assert_status(resp, 201, f"create_qa_table({label})")
    return resp.json_body


def get_cash_ledger(ctx: TestContext, role: str = "cashier", query: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request("GET", "/api/cash-ledger", token=tok, query=query)
    assert_status(resp, 200, "GET /api/cash-ledger")
    return resp.json_body


def get_sales_summary(ctx: TestContext, role: str = "admin") -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request("GET", "/api/dashboard/sales-summary", token=tok)
    assert_status(resp, 200, "GET /api/dashboard/sales-summary")
    return resp.json_body


def open_sqlite_readonly(db_path: Path) -> sqlite3.Connection:
    conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    return conn


def find_variant(product: Dict[str, Any], name: str) -> Dict[str, Any]:
    for v in product.get("variants", []):
        if v["name"] == name:
            return v
    raise AssertionError(f"Không tìm thấy variant {name!r} trong món {product.get('name')!r}")


def find_modifier_group(menu: Dict[str, Any], name: str) -> Dict[str, Any]:
    for g in menu.get("modifier_groups", []):
        if g["name"] == name:
            return g
    raise AssertionError(f"Không tìm thấy nhóm modifier {name!r}")


def find_option(group: Dict[str, Any], name: str) -> Dict[str, Any]:
    for o in group.get("options", []):
        if o["name"] == name:
            return o
    raise AssertionError(f"Không tìm thấy option {name!r} trong nhóm {group.get('name')!r}")


def find_product_by_sku(menu: Dict[str, Any], sku: str) -> Dict[str, Any]:
    for p in menu.get("products", []):
        if p["sku"] == sku:
            return p
    raise AssertionError(f"Không tìm thấy sản phẩm SKU={sku!r}")


def cancel_if_open(ctx: TestContext, order_id: str, reason: str = "Dọn dẹp kiểm thử QA") -> None:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request("GET", f"/api/orders/{order_id}", token=tok)
    if resp.status == 200 and resp.json_body.get("status") == "open":
        ctx.client.request(
            "POST",
            f"/api/orders/{order_id}/cancel",
            token=tok,
            json_body={"reason": reason},
        )


def assert_no_secret_leak_json(obj: Any, context: str = "") -> None:
    assert_no_secret_keys(obj, context)
    dumped = json.dumps(obj, ensure_ascii=False)
    for forbidden in ("$argon2", "password_hash", "pin_hash"):
        assert_true(forbidden not in dumped, f"[{context}] phát hiện rò rỉ '{forbidden}'")


__all__ = [
    "BACKEND_DIR",
    "DEMO_ACCOUNTS",
    "DEV_DB_PATH",
    "HttpClient",
    "HttpResponse",
    "Phase1TestRunner",
    "REPO_ROOT",
    "SkipTest",
    "SpawnedBackend",
    "TestContext",
    "TestRunner",
    "VN_TZ",
    "alloc_name",
    "alloc_sku",
    "assert_eq",
    "assert_error_json",
    "assert_no_secret_keys",
    "assert_no_secret_leak_json",
    "assert_status",
    "assert_true",
    "cancel_if_open",
    "compute_expected_totals",
    "create_qa_category",
    "create_qa_product",
    "create_qa_table",
    "create_qa_zone",
    "find_modifier_group",
    "find_option",
    "find_product_by_sku",
    "find_variant",
    "generate_run_id",
    "get_cash_ledger",
    "get_pos_menu",
    "get_sales_summary",
    "get_settings",
    "iter_all_audit_logs",
    "make_phase1_backend",
    "open_sqlite_readonly",
    "parse_invoice_seq",
    "pick_free_port",
    "restore_settings",
    "round_half_up_pct",
    "set_vat_percent",
    "vn_invoice_prefix",
    "vn_today_str",
]
