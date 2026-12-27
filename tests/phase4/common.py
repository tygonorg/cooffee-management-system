"""Shared helpers for the independent Phase 4 black-box test suite.

Zero external dependencies: Python 3.9+ standard library only.
Loads tests/phase0/common.py via importlib.util.spec_from_file_location to avoid
circular imports or module-name collisions on `common`.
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
from typing import Any, Dict, Iterable, List, Optional, Tuple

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
sign_hs256_jwt = _p0.sign_hs256_jwt
tamper_jwt_payload = _p0.tamper_jwt_payload

VN_TZ = timezone(timedelta(hours=7))


class Phase4TestRunner(TestRunner):
    """TestRunner wrapper emitting the Phase 4 report identifier."""

    def to_report(
        self,
        *,
        mode: str,
        base_url: str,
        started_at: str,
        total_ms: int,
    ) -> Dict[str, Any]:
        return {
            "suite": "cafe-management-phase4-qa",
            "mode": mode,
            "base_url": base_url,
            "started_at": started_at,
            "finished_at": datetime.now(timezone.utc).isoformat(),
            "duration_ms": total_ms,
            "summary": self.summary(),
            "results": [asdict(r) for r in self.results],
        }


def snapshot_dev_db_state() -> Optional[Tuple[int, int]]:
    """Return (size, mtime_ns) of backend/data/dashboard.db without opening it for writes."""
    if not DEV_DB_PATH.exists():
        return None
    st = DEV_DB_PATH.stat()
    return (st.st_size, st.st_mtime_ns)


def guard_not_dev_db(db_path: Path) -> None:
    """Fail loudly if a test path ever resolves to backend/data/dashboard.db."""
    resolved = db_path.resolve()
    assert_true(
        resolved != DEV_DB_PATH,
        f"VI PHẠM AN TOÀN: test cố chạm vào dev DB {DEV_DB_PATH}",
    )


def make_phase4_backend(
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
    """Create an isolated SpawnedBackend whose temp dir uses the cafe_p4_qa_ prefix."""
    temp_dir = Path(tempfile.mkdtemp(prefix="cafe_p4_qa_"))
    guard_not_dev_db(temp_dir / db_name)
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
    backend._owns_temp_dir = True  # noqa: SLF001
    return backend


def open_sqlite_readonly(db_path: Path) -> sqlite3.Connection:
    guard_not_dev_db(db_path)
    conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    return conn


def vn_now() -> datetime:
    return datetime.now(VN_TZ)


def vn_now_hhmm() -> str:
    return vn_now().strftime("%H:%M")


def parse_audit_details(entry: Dict[str, Any]) -> Dict[str, Any]:
    """Parse audit log `details_json` field safely (Phase 0..4 API contract)."""
    raw = entry.get("details_json")
    if isinstance(raw, dict):
        return raw
    if not raw:
        return {}
    parsed = json.loads(raw)
    assert_true(isinstance(parsed, dict), f"details_json phải là JSON object: {raw!r}")
    return parsed


def find_audit_logs(
    entries: Iterable[Dict[str, Any]],
    *,
    action: str,
    entity_id: Optional[str] = None,
) -> List[Dict[str, Any]]:
    matched: List[Dict[str, Any]] = []
    for item in entries:
        if item.get("action") != action:
            continue
        if entity_id is not None and item.get("entity_id") != entity_id:
            continue
        matched.append(item)
    return matched


def assert_no_secret_leak_json(obj: Any, context: str) -> None:
    assert_no_secret_keys(obj, context)
    dumped = json.dumps(obj, ensure_ascii=False)
    for forbidden in ("$argon2", "password_hash", "pin_hash"):
        assert_true(forbidden not in dumped, f"[{context}] phát hiện rò rỉ '{forbidden}'")


def normalize_phone_expected(raw: str) -> str:
    return "".join(ch for ch in raw if not ch.isspace() and ch not in "-.()")


def compute_promotion_discount(
    subtotal: int,
    discount_type: str,
    discount_value: int,
    max_discount_amount: Optional[int] = None,
) -> int:
    if subtotal <= 0 or discount_value <= 0:
        return 0
    if discount_type == "percent":
        raw = (subtotal * max(0, min(100, discount_value)) + 50) // 100
    elif discount_type == "fixed":
        raw = discount_value
    else:
        raw = 0
    capped = min(raw, max(0, max_discount_amount)) if max_discount_amount is not None else raw
    return max(0, min(capped, subtotal))


def compute_order_totals_with_crm(
    subtotal: int,
    *,
    discount_type: str = "none",
    discount_value: int = 0,
    promotion_discount_amount: int = 0,
    points_discount_amount: int = 0,
    vat_percent: int = 0,
) -> Tuple[int, int, int]:
    if discount_type == "percent":
        manual_disc = (subtotal * max(0, min(100, discount_value)) + 50) // 100
    elif discount_type == "fixed":
        manual_disc = max(0, min(discount_value, subtotal))
    else:
        manual_disc = 0
    total_disc = min(
        subtotal,
        manual_disc + max(0, promotion_discount_amount) + max(0, points_discount_amount),
    )
    taxable = max(0, subtotal - total_disc)
    vat_amount = (taxable * max(0, min(100, vat_percent)) + 50) // 100
    total_amount = taxable + vat_amount
    return manual_disc, vat_amount, total_amount


def get_store_settings(ctx: TestContext, role: str = "admin") -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request("GET", "/api/settings", token=tok)
    assert_status(resp, 200, "GET /api/settings")
    return resp.json_body


def restore_store_settings(ctx: TestContext, original: Dict[str, Any]) -> None:
    tok = ctx.ensure_demo_tokens()["admin"]
    payload = {
        "store_name": original["store_name"],
        "address": original["address"],
        "phone": original["phone"],
        "bank_bin": original["bank_bin"],
        "bank_account_no": original["bank_account_no"],
        "bank_account_name": original["bank_account_name"],
        "vat_percent": original["vat_percent"],
        "receipt_paper_width": original["receipt_paper_width"],
        "receipt_footer": original["receipt_footer"],
        "timezone": original["timezone"],
        "loyalty_earn_vnd_per_point": original["loyalty_earn_vnd_per_point"],
        "loyalty_redeem_vnd_per_point": original["loyalty_redeem_vnd_per_point"],
        "loyalty_silver_threshold": original["loyalty_silver_threshold"],
        "loyalty_gold_threshold": original["loyalty_gold_threshold"],
    }
    resp = ctx.client.request("PUT", "/api/settings", token=tok, json_body=payload)
    assert_status(resp, 200, "restore GET/PUT /api/settings")


def get_pos_menu(ctx: TestContext, role: str = "cashier") -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request("GET", "/api/menu/pos", token=tok)
    assert_status(resp, 200, "GET /api/menu/pos")
    return resp.json_body


def product_unit_price(
    product: Dict[str, Any],
    *,
    variant_name: Optional[str] = None,
) -> Tuple[int, Optional[str]]:
    variants = product.get("variants") or []
    chosen = None
    if variant_name is not None:
        chosen = next((v for v in variants if v.get("name") == variant_name), None)
        assert_true(
            chosen is not None,
            f"Không tìm thấy biến thể {variant_name!r} của {product.get('sku')}",
        )
    else:
        chosen = next((v for v in variants if v.get("is_default")), None)
        if chosen is None and variants:
            chosen = variants[0]
    adj = int(chosen["price_adjustment"]) if chosen else 0
    vid = chosen["id"] if chosen else None
    return int(product["base_price"]) + adj, vid


def default_required_modifier_option_ids(menu: Dict[str, Any], product: Dict[str, Any]) -> List[str]:
    attached = set(product.get("modifier_group_ids") or [])
    chosen: List[str] = []
    for g in menu.get("modifier_groups", []):
        if g["id"] in attached and g.get("is_required"):
            opts = [o for o in g.get("options", []) if o.get("is_available", True)]
            if opts:
                chosen.append(opts[0]["id"])
    return chosen


def build_order_item(
    menu: Dict[str, Any],
    product: Dict[str, Any],
    *,
    qty: int = 1,
    variant_name: Optional[str] = None,
) -> Tuple[Dict[str, Any], int]:
    unit_price, variant_id = product_unit_price(product, variant_name=variant_name)
    mod_ids = default_required_modifier_option_ids(menu, product)
    opt_adj = 0
    for g in menu.get("modifier_groups", []):
        for o in g.get("options", []):
            if o["id"] in mod_ids:
                opt_adj += int(o.get("price_adjustment", 0))
    item: Dict[str, Any] = {
        "product_id": product["id"],
        "quantity": qty,
        "modifier_option_ids": mod_ids,
    }
    if variant_id:
        item["variant_id"] = variant_id
    return item, unit_price + opt_adj


def make_unique_phone(seed_num: int) -> str:
    """Build a valid 10-digit QA phone starting with 097 so it never collides with 0909000001..04."""
    return f"097{seed_num:07d}"


def create_qa_customer(
    ctx: TestContext,
    phone: str,
    full_name: str,
    *,
    birthday: Optional[str] = None,
    notes: str = "",
    role: str = "admin",
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    body: Dict[str, Any] = {"phone": phone, "full_name": full_name, "notes": notes}
    if birthday is not None:
        body["birthday"] = birthday
    resp = ctx.client.request("POST", "/api/customers", token=tok, json_body=body)
    assert_status(resp, 201, f"create QA customer {phone}")
    return resp.json_body


def adjust_qa_points(
    ctx: TestContext,
    customer_id: str,
    delta: int,
    note: str,
    *,
    role: str = "admin",
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request(
        "POST",
        f"/api/customers/{customer_id}/adjust-points",
        token=tok,
        json_body={"points_delta": delta, "note": note},
    )
    assert_status(resp, 200, f"adjust points {delta} for {customer_id}")
    return resp.json_body


def create_qa_promotion(
    ctx: TestContext,
    *,
    name: str,
    promo_type: str,
    discount_type: str,
    discount_value: int,
    code: Optional[str] = None,
    description: str = "",
    max_discount_amount: Optional[int] = None,
    min_order_amount: int = 0,
    happy_hour_start: Optional[str] = None,
    happy_hour_end: Optional[str] = None,
    combo_items: Optional[List[Dict[str, Any]]] = None,
    start_at: Optional[str] = None,
    end_at: Optional[str] = None,
    usage_limit: Optional[int] = None,
    is_active: bool = True,
    role: str = "admin",
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    body: Dict[str, Any] = {
        "name": name,
        "description": description,
        "promo_type": promo_type,
        "discount_type": discount_type,
        "discount_value": discount_value,
        "min_order_amount": min_order_amount,
        "combo_items": combo_items or [],
        "is_active": is_active,
    }
    if code is not None:
        body["code"] = code
    if max_discount_amount is not None:
        body["max_discount_amount"] = max_discount_amount
    if happy_hour_start is not None:
        body["happy_hour_start"] = happy_hour_start
    if happy_hour_end is not None:
        body["happy_hour_end"] = happy_hour_end
    if start_at is not None:
        body["start_at"] = start_at
    if end_at is not None:
        body["end_at"] = end_at
    if usage_limit is not None:
        body["usage_limit"] = usage_limit
    resp = ctx.client.request("POST", "/api/promotions", token=tok, json_body=body)
    assert_status(resp, 201, f"create QA promotion {name}")
    return resp.json_body


def create_qa_category(ctx: TestContext, suffix: str) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        "/api/categories",
        token=tok,
        json_body={
            "name": f"QA4 Cat {ctx.run_id} {suffix}",
            "sort_order": 999,
            "is_active": True,
        },
    )
    assert_status(resp, 201, f"create QA category {suffix}")
    return resp.json_body


def create_qa_product(
    ctx: TestContext,
    category_id: str,
    sku_suffix: str,
    *,
    name: Optional[str] = None,
    base_price: int = 100_000,
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    sku = f"QA4P-{ctx.run_id[:4].upper()}-{sku_suffix.upper()}"
    resp = ctx.client.request(
        "POST",
        "/api/products",
        token=tok,
        json_body={
            "category_id": category_id,
            "sku": sku,
            "name": name or f"Món QA4 {sku_suffix} ({ctx.run_id})",
            "base_price": base_price,
            "status": "available",
            "sort_order": 999,
            "variants": [],
            "modifier_group_ids": [],
        },
    )
    assert_status(resp, 201, f"create QA product {sku}")
    return resp.json_body


__all__ = [
    "BACKEND_DIR",
    "DEMO_ACCOUNTS",
    "DEV_DB_PATH",
    "HttpClient",
    "HttpResponse",
    "PHASE0_COMMON_PATH",
    "Phase4TestRunner",
    "REPO_ROOT",
    "SkipTest",
    "SpawnedBackend",
    "TestContext",
    "TestRunner",
    "VN_TZ",
    "adjust_qa_points",
    "assert_eq",
    "assert_error_json",
    "assert_no_secret_keys",
    "assert_no_secret_leak_json",
    "assert_status",
    "assert_true",
    "build_order_item",
    "compute_order_totals_with_crm",
    "compute_promotion_discount",
    "create_qa_category",
    "create_qa_customer",
    "create_qa_product",
    "create_qa_promotion",
    "default_required_modifier_option_ids",
    "find_audit_logs",
    "generate_run_id",
    "get_pos_menu",
    "get_store_settings",
    "guard_not_dev_db",
    "iter_all_audit_logs",
    "make_phase4_backend",
    "make_unique_phone",
    "normalize_phone_expected",
    "open_sqlite_readonly",
    "parse_audit_details",
    "pick_free_port",
    "product_unit_price",
    "restore_store_settings",
    "sign_hs256_jwt",
    "snapshot_dev_db_state",
    "tamper_jwt_payload",
    "vn_now",
    "vn_now_hhmm",
]
