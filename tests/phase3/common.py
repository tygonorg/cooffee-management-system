"""Shared helpers for the independent Phase 3 black-box test suite.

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


class Phase3TestRunner(TestRunner):
    """TestRunner wrapper emitting the Phase 3 report identifier."""

    def to_report(
        self,
        *,
        mode: str,
        base_url: str,
        started_at: str,
        total_ms: int,
    ) -> Dict[str, Any]:
        return {
            "suite": "cafe-management-phase3-qa",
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


def make_phase3_backend(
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
    """Create an isolated SpawnedBackend whose temp dir uses the cafe_p3_qa_ prefix."""
    temp_dir = Path(tempfile.mkdtemp(prefix="cafe_p3_qa_"))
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


def vn_today() -> datetime:
    return datetime.now(VN_TZ)


def vn_today_str() -> str:
    return vn_today().strftime("%Y-%m-%d")


def vn_date_offset_str(days: int) -> str:
    return (vn_today() + timedelta(days=days)).strftime("%Y-%m-%d")


def vn_po_prefix() -> str:
    return f"PN-{vn_today().strftime('%Y%m%d')}-"


def vn_stocktake_prefix() -> str:
    return f"KK-{vn_today().strftime('%Y%m%d')}-"


def parse_po_seq(po_number: str) -> int:
    parts = po_number.split("-")
    assert_true(
        len(parts) == 3
        and parts[0] == "PN"
        and len(parts[1]) == 8
        and parts[1].isdigit()
        and len(parts[2]) == 4
        and parts[2].isdigit(),
        f"Mã PO sai định dạng PN-YYYYMMDD-0001: {po_number!r}",
    )
    return int(parts[2])


def parse_stocktake_seq(code: str) -> int:
    parts = code.split("-")
    assert_true(
        len(parts) == 3
        and parts[0] == "KK"
        and len(parts[1]) == 8
        and parts[1].isdigit()
        and len(parts[2]) == 2
        and parts[2].isdigit(),
        f"Mã kiểm kho sai định dạng KK-YYYYMMDD-01: {code!r}",
    )
    return int(parts[2])


def assert_float_close(actual: float, expected: float, tol: float, msg: str) -> None:
    assert_true(
        abs(float(actual) - float(expected)) <= tol,
        f"{msg}: expected={expected}, actual={actual}, tol={tol}",
    )


def compute_expected_wac(
    old_stock: float,
    old_wac: float,
    incoming_base_qty: float,
    incoming_unit_cost: float,
) -> float:
    """Mirror Phase 3 WAC formula (rounded to 4 decimals)."""
    if incoming_base_qty <= 0.0:
        return max(0.0, old_wac)
    if old_stock <= 0.0:
        return max(0.0, incoming_unit_cost)
    total_qty = old_stock + incoming_base_qty
    if total_qty <= 0.0:
        return max(0.0, incoming_unit_cost)
    raw = (old_stock * old_wac + incoming_base_qty * incoming_unit_cost) / total_qty
    return round(raw, 4)


def parse_audit_details(entry: Dict[str, Any]) -> Dict[str, Any]:
    """Parse audit log `details_json` field safely (Phase 0..3 API contract)."""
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


def get_store_vat_percent(ctx: TestContext) -> int:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request("GET", "/api/settings", token=tok)
    assert_status(resp, 200, "GET /api/settings")
    return int(resp.json_body.get("vat_percent", 0))


def compute_total_with_vat(subtotal: int, vat_percent: int) -> int:
    vat_amount = (subtotal * max(0, min(100, vat_percent)) + 50) // 100
    return subtotal + vat_amount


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
        assert_true(chosen is not None, f"Không tìm thấy biến thể {variant_name!r} của {product.get('sku')}")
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


def create_qa_supplier(
    ctx: TestContext,
    code_suffix: str,
    *,
    name: Optional[str] = None,
    payment_term_days: int = 15,
    bank_bin: str = "970422",
    bank_account_no: str = "0399 1122 33",
    bank_account_name: str = "cong ty qa supplier",
    role: str = "admin",
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    code = f"QAS-{ctx.run_id[:5].upper()}-{code_suffix.upper()}"
    resp = ctx.client.request(
        "POST",
        "/api/suppliers",
        token=tok,
        json_body={
            "code": code,
            "name": name or f"NCC Kiểm thử {ctx.run_id} {code_suffix}",
            "contact_name": "Nguyễn Văn QA",
            "phone": "0909888777",
            "email": "qa@example.vn",
            "address": "TP.HCM",
            "bank_bin": bank_bin,
            "bank_account_no": bank_account_no,
            "bank_account_name": bank_account_name,
            "payment_term_days": payment_term_days,
            "notes": f"Run {ctx.run_id}",
            "is_active": True,
        },
    )
    assert_status(resp, 201, f"create QA supplier {code}")
    return resp.json_body


def create_qa_ingredient(
    ctx: TestContext,
    sku_suffix: str,
    *,
    name: Optional[str] = None,
    category: str = "Kiểm thử",
    base_unit: str = "g",
    purchase_unit: str = "kg",
    conversion_factor: float = 1000.0,
    current_stock: float = 0.0,
    min_stock: float = 100.0,
    weighted_avg_cost: float = 0.0,
    last_purchase_price: int = 0,
    is_active: bool = True,
    role: str = "admin",
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    sku = f"NL-QA-{ctx.run_id[:5].upper()}-{sku_suffix.upper()}"
    resp = ctx.client.request(
        "POST",
        "/api/ingredients",
        token=tok,
        json_body={
            "sku": sku,
            "name": name or f"Nguyên liệu QA {sku_suffix} ({ctx.run_id})",
            "category": category,
            "base_unit": base_unit,
            "purchase_unit": purchase_unit,
            "conversion_factor": conversion_factor,
            "current_stock": current_stock,
            "min_stock": min_stock,
            "weighted_avg_cost": weighted_avg_cost,
            "last_purchase_price": last_purchase_price,
            "is_active": is_active,
        },
    )
    assert_status(resp, 201, f"create QA ingredient {sku}")
    return resp.json_body


def create_qa_category(ctx: TestContext, suffix: str) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        "/api/categories",
        token=tok,
        json_body={
            "name": f"QA3 Cat {ctx.run_id} {suffix}",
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
    variants: Optional[List[Dict[str, Any]]] = None,
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    sku = f"QA3P-{ctx.run_id[:4].upper()}-{sku_suffix.upper()}"
    resp = ctx.client.request(
        "POST",
        "/api/products",
        token=tok,
        json_body={
            "category_id": category_id,
            "sku": sku,
            "name": name or f"Món QA3 {sku_suffix} ({ctx.run_id})",
            "base_price": base_price,
            "status": "available",
            "sort_order": 999,
            "variants": variants or [],
            "modifier_group_ids": [],
        },
    )
    assert_status(resp, 201, f"create QA product {sku}")
    return resp.json_body


def get_ingredient_by_id(ctx: TestContext, ingredient_id: str, role: str = "admin") -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request("GET", f"/api/ingredients/{ingredient_id}", token=tok)
    assert_status(resp, 200, f"GET /api/ingredients/{ingredient_id}")
    return resp.json_body


def get_ingredient_transactions(
    ctx: TestContext,
    *,
    ingredient_id: Optional[str] = None,
    tx_type: Optional[str] = None,
    page_size: int = 200,
    role: str = "admin",
) -> List[Dict[str, Any]]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request(
        "GET",
        "/api/inventory/transactions",
        token=tok,
        query={
            "ingredient_id": ingredient_id,
            "tx_type": tx_type,
            "page": 1,
            "page_size": page_size,
        },
    )
    assert_status(resp, 200, "GET /api/inventory/transactions")
    return resp.json_body.get("items", [])


__all__ = [
    "BACKEND_DIR",
    "DEMO_ACCOUNTS",
    "DEV_DB_PATH",
    "HttpClient",
    "HttpResponse",
    "PHASE0_COMMON_PATH",
    "Phase3TestRunner",
    "REPO_ROOT",
    "SkipTest",
    "SpawnedBackend",
    "TestContext",
    "TestRunner",
    "VN_TZ",
    "assert_eq",
    "assert_error_json",
    "assert_float_close",
    "assert_no_secret_keys",
    "assert_no_secret_leak_json",
    "assert_status",
    "assert_true",
    "build_order_item",
    "compute_expected_wac",
    "compute_total_with_vat",
    "create_qa_category",
    "create_qa_ingredient",
    "create_qa_product",
    "create_qa_supplier",
    "default_required_modifier_option_ids",
    "find_audit_logs",
    "generate_run_id",
    "get_ingredient_by_id",
    "get_ingredient_transactions",
    "get_pos_menu",
    "get_store_vat_percent",
    "guard_not_dev_db",
    "iter_all_audit_logs",
    "make_phase3_backend",
    "open_sqlite_readonly",
    "parse_audit_details",
    "parse_po_seq",
    "parse_stocktake_seq",
    "pick_free_port",
    "product_unit_price",
    "sign_hs256_jwt",
    "snapshot_dev_db_state",
    "tamper_jwt_payload",
    "vn_date_offset_str",
    "vn_po_prefix",
    "vn_stocktake_prefix",
    "vn_today",
    "vn_today_str",
]
