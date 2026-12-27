"""Shared helpers for the independent Phase 5 black-box test suite.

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
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import asdict
from datetime import date, datetime, timedelta, timezone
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


class Phase5TestRunner(TestRunner):
    """TestRunner wrapper emitting the Phase 5 report identifier."""

    def to_report(
        self,
        *,
        mode: str,
        base_url: str,
        started_at: str,
        total_ms: int,
    ) -> Dict[str, Any]:
        return {
            "suite": "cafe-management-phase5-qa",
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


def make_phase5_backend(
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
    temp_dir: Optional[Path] = None,
) -> SpawnedBackend:
    """Create an isolated SpawnedBackend whose temp dir uses the cafe_p5_qa_ prefix."""
    own_dir = temp_dir or Path(tempfile.mkdtemp(prefix="cafe_p5_qa_"))
    guard_not_dev_db(own_dir / db_name)
    backend = SpawnedBackend(
        port=port,
        jwt_secret=jwt_secret,
        binary_path=binary_path,
        seed_demo_data=seed_demo_data,
        cors_origin=cors_origin,
        store_timezone=store_timezone,
        startup_timeout=startup_timeout,
        keep_temp=keep_temp,
        temp_dir=own_dir,
        db_name=db_name,
    )
    backend._owns_temp_dir = temp_dir is None  # noqa: SLF001
    return backend


def open_sqlite_readonly(db_path: Path) -> sqlite3.Connection:
    guard_not_dev_db(db_path)
    conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    return conn


def open_sqlite_rw_temp(db_path: Path) -> sqlite3.Connection:
    """Open a temporary isolated SQLite DB for read-write setup (strictly guarded)."""
    guard_not_dev_db(db_path)
    conn = sqlite3.connect(str(db_path))
    conn.row_factory = sqlite3.Row
    return conn


def vn_now() -> datetime:
    return datetime.now(VN_TZ)


def vn_today_str() -> str:
    return vn_now().strftime("%Y-%m-%d")


def parse_audit_details(entry: Dict[str, Any]) -> Dict[str, Any]:
    """Parse audit log `details_json` field safely (Phase 0..5 API contract)."""
    parsed = json.loads(entry.get("details_json") or "{}")
    assert_true(isinstance(parsed, dict), f"details_json phải là JSON object: {parsed!r}")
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


def assert_no_secret_leak_json(
    obj: Any,
    context: str,
    *,
    forbidden_values: Iterable[str] = (),
) -> None:
    assert_no_secret_keys(obj, context)
    dumped = json.dumps(obj, ensure_ascii=False)
    for forbidden in ("$argon2", "password_hash", "pin_hash"):
        assert_true(forbidden not in dumped, f"[{context}] phát hiện rò rỉ '{forbidden}'")
    for val in forbidden_values:
        if val:
            assert_true(f'"{val}"' not in dumped, f"[{context}] phát hiện rò rỉ giá trị nhạy cảm")


def round_pct_1dp(value: float) -> float:
    return round(value * 10.0) / 10.0


def allocate_expense_to_range(
    expense_date: date,
    amount: int,
    amortize_months: int,
    from_date: date,
    to_date: date,
) -> int:
    """Mirror backend calendar-month-aligned prepaid expense allocation formula."""
    if amount <= 0 or from_date > to_date:
        return 0
    months = max(1, amortize_months)
    if months == 1:
        return amount if from_date <= expense_date <= to_date else 0

    base_share = amount // months
    remainder = amount % months
    start_year = expense_date.year
    start_month = expense_date.month

    total_allocated = 0
    for m in range(months):
        total_idx = (start_month - 1) + m
        y = start_year + (total_idx // 12)
        mo = (total_idx % 12) + 1
        slice_start = date(y, mo, 1)
        next_idx = total_idx + 1
        ny = start_year + (next_idx // 12)
        nmo = (next_idx % 12) + 1
        slice_end = date(ny, nmo, 1) - timedelta(days=1)

        slice_amount = base_share + (1 if m < remainder else 0)
        overlap_start = max(from_date, slice_start)
        overlap_end = min(to_date, slice_end)
        if overlap_start > overlap_end:
            continue

        slice_days = (slice_end - slice_start).days + 1
        overlap_days = (overlap_end - overlap_start).days + 1
        if overlap_days == slice_days:
            month_alloc = slice_amount
        else:
            month_alloc = (slice_amount * overlap_days + slice_days // 2) // slice_days
        total_allocated += month_alloc
    return total_allocated


def compute_estimated_wage(
    employment_type: str,
    hourly_rate: int,
    monthly_salary: int,
    monthly_allowance: int,
    standard_hours_per_month: int,
    worked_minutes: int,
    session_count: int,
    period_days: int,
) -> Tuple[int, int, int]:
    worked_hours = max(0, worked_minutes) / 60.0
    if employment_type == "part_time":
        base_pay = int(round(worked_hours * max(0, hourly_rate)))
    else:
        effective_hourly = (
            float(hourly_rate)
            if hourly_rate > 0
            else float(max(0, monthly_salary)) / float(max(1, standard_hours_per_month))
        )
        base_pay = int(round(worked_hours * effective_hourly))
    if session_count > 0 and monthly_allowance > 0:
        ratio = min(max(1, period_days) / 30.0, 1.0)
        allowance_pay = int(round(monthly_allowance * ratio))
    else:
        allowance_pay = 0
    return base_pay, allowance_pay, base_pay + allowance_pay


def http_get_raw(
    client: HttpClient,
    path: str,
    *,
    token: Optional[str] = None,
    query: Optional[Dict[str, Any]] = None,
) -> Tuple[int, Dict[str, str], bytes]:
    """Perform a GET returning raw response bytes (essential for UTF-8 BOM CSV checks)."""
    url = f"{client.base_url}{path}"
    if query:
        filtered = {k: str(v) for k, v in query.items() if v is not None}
        if filtered:
            url = f"{url}?{urllib.parse.urlencode(filtered)}"
    headers: Dict[str, str] = {"Accept": "text/csv, application/json, */*"}
    if token is not None:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(url, headers=headers, method="GET")
    try:
        with urllib.request.urlopen(req, timeout=client.timeout) as resp:
            return resp.status, {k.lower(): v for k, v in resp.headers.items()}, resp.read()
    except urllib.error.HTTPError as exc:
        raw = exc.read() if exc.fp is not None else b""
        return exc.code, {k.lower(): v for k, v in exc.headers.items()}, raw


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
    assert_status(resp, 200, "restore PUT /api/settings")


def get_fund_accounts_map(ctx: TestContext, role: str = "admin") -> Dict[str, Dict[str, Any]]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request("GET", "/api/finance/fund-accounts", token=tok)
    assert_status(resp, 200, "GET /api/finance/fund-accounts")
    return {item["code"]: item for item in resp.json_body}


def get_expense_categories_map(ctx: TestContext, role: str = "admin") -> Dict[str, Dict[str, Any]]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request("GET", "/api/finance/expense-categories", token=tok)
    assert_status(resp, 200, "GET /api/finance/expense-categories")
    return {item["code"]: item for item in resp.json_body}


def get_staff_profiles_map(ctx: TestContext, role: str = "admin") -> Dict[str, Dict[str, Any]]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request("GET", "/api/hr/staff-profiles", token=tok)
    assert_status(resp, 200, "GET /api/hr/staff-profiles")
    return {item["username"]: item for item in resp.json_body}


def create_qa_category(ctx: TestContext, suffix: str) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        "/api/categories",
        token=tok,
        json_body={
            "name": f"QA5 Cat {ctx.run_id[:5]} {suffix}",
            "sort_order": 995,
            "is_active": True,
        },
    )
    assert_status(resp, 201, f"create QA5 category {suffix}")
    return resp.json_body


def create_qa_product(
    ctx: TestContext,
    category_id: str,
    sku_suffix: str,
    *,
    name: Optional[str] = None,
    base_price: int = 50_000,
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    sku = f"QA5P-{ctx.run_id[:4].upper()}-{sku_suffix.upper()}"
    resp = ctx.client.request(
        "POST",
        "/api/products",
        token=tok,
        json_body={
            "category_id": category_id,
            "sku": sku,
            "name": name if name is not None else f"Món QA5 {sku_suffix} ({ctx.run_id[:4]})",
            "base_price": base_price,
            "status": "available",
            "sort_order": 995,
            "variants": [],
            "modifier_group_ids": [],
        },
    )
    assert_status(resp, 201, f"create QA5 product {sku}")
    return resp.json_body


def create_qa_ingredient(
    ctx: TestContext,
    sku_suffix: str,
    *,
    name: Optional[str] = None,
    current_stock: float = 50.0,
    weighted_avg_cost: float = 10_000.0,
    base_unit: str = "g",
    purchase_unit: str = "kg",
    conversion_factor: float = 1000.0,
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    sku = f"QA5I-{ctx.run_id[:4].upper()}-{sku_suffix.upper()}"
    resp = ctx.client.request(
        "POST",
        "/api/ingredients",
        token=tok,
        json_body={
            "sku": sku,
            "name": name or f"Nguyên liệu QA5 {sku_suffix}",
            "category": "QA5",
            "base_unit": base_unit,
            "purchase_unit": purchase_unit,
            "conversion_factor": conversion_factor,
            "current_stock": current_stock,
            "min_stock": 1.0,
            "weighted_avg_cost": weighted_avg_cost,
            "last_purchase_price": int(weighted_avg_cost * conversion_factor),
            "is_active": True,
        },
    )
    assert_status(resp, 201, f"create QA5 ingredient {sku}")
    return resp.json_body


def set_qa_recipe(
    ctx: TestContext,
    product_id: str,
    lines: List[Dict[str, Any]],
    *,
    variant_id: Optional[str] = None,
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "PUT",
        f"/api/products/{product_id}/recipes",
        token=tok,
        json_body={"variant_id": variant_id, "lines": lines},
    )
    assert_status(resp, 200, f"set recipe for product {product_id}")
    return resp.json_body


def create_qa_supplier(ctx: TestContext, code_suffix: str) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    code = f"QA5S{ctx.run_id[:4].upper()}{code_suffix.upper()}"
    resp = ctx.client.request(
        "POST",
        "/api/suppliers",
        token=tok,
        json_body={
            "code": code,
            "name": f"NCC QA5 {code_suffix}",
            "payment_term_days": 7,
            "is_active": True,
        },
    )
    assert_status(resp, 201, f"create QA5 supplier {code}")
    return resp.json_body


def create_qa_customer(ctx: TestContext, phone: str, full_name: str) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        "/api/customers",
        token=tok,
        json_body={"phone": phone, "full_name": full_name, "notes": "QA5"},
    )
    assert_status(resp, 201, f"create QA5 customer {phone}")
    return resp.json_body


def adjust_qa_points(ctx: TestContext, customer_id: str, delta: int, note: str) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        f"/api/customers/{customer_id}/adjust-points",
        token=tok,
        json_body={"points_delta": delta, "note": note},
    )
    assert_status(resp, 200, f"adjust points {delta}")
    return resp.json_body


def create_qa_promotion(
    ctx: TestContext,
    *,
    name: str,
    code: str,
    discount_type: str = "fixed",
    discount_value: int = 10_000,
    min_order_amount: int = 0,
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        "/api/promotions",
        token=tok,
        json_body={
            "name": name,
            "promo_type": "voucher",
            "code": code,
            "discount_type": discount_type,
            "discount_value": discount_value,
            "min_order_amount": min_order_amount,
            "combo_items": [],
            "is_active": True,
        },
    )
    assert_status(resp, 201, f"create QA5 promotion {code}")
    return resp.json_body


def make_unique_phone(seed_num: int) -> str:
    return f"096{seed_num:07d}"


def cleanup_expense_if_exists(ctx: TestContext, expense_id: Optional[str]) -> None:
    if not expense_id:
        return
    tok = ctx.ensure_demo_tokens()["admin"]
    ctx.client.request("DELETE", f"/api/finance/expenses/{expense_id}", token=tok)


def create_qa_user(
    ctx: TestContext,
    *,
    username: str,
    full_name: str,
    role: str,
    password: str,
    pin: str,
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        "/api/users",
        token=tok,
        json_body={
            "username": username,
            "full_name": full_name,
            "role": role,
            "password": password,
            "pin": pin,
            "is_active": True,
        },
    )
    assert_status(resp, 201, f"create QA5 user {username}")
    return resp.json_body


def login_password(ctx: TestContext, username: str, password: str) -> str:
    resp = ctx.client.request(
        "POST",
        "/api/auth/login",
        json_body={"username": username, "password": password},
    )
    assert_status(resp, 200, f"login {username}")
    return resp.json_body["token"]


__all__ = [
    "BACKEND_DIR",
    "DEMO_ACCOUNTS",
    "DEV_DB_PATH",
    "HttpClient",
    "HttpResponse",
    "PHASE0_COMMON_PATH",
    "Phase5TestRunner",
    "REPO_ROOT",
    "SkipTest",
    "SpawnedBackend",
    "TestContext",
    "TestRunner",
    "VN_TZ",
    "adjust_qa_points",
    "allocate_expense_to_range",
    "assert_eq",
    "assert_error_json",
    "assert_no_secret_keys",
    "assert_no_secret_leak_json",
    "assert_status",
    "assert_true",
    "cleanup_expense_if_exists",
    "compute_estimated_wage",
    "create_qa_category",
    "create_qa_customer",
    "create_qa_ingredient",
    "create_qa_product",
    "create_qa_promotion",
    "create_qa_supplier",
    "create_qa_user",
    "find_audit_logs",
    "generate_run_id",
    "get_expense_categories_map",
    "get_fund_accounts_map",
    "get_staff_profiles_map",
    "get_store_settings",
    "guard_not_dev_db",
    "http_get_raw",
    "iter_all_audit_logs",
    "login_password",
    "make_phase5_backend",
    "make_unique_phone",
    "open_sqlite_readonly",
    "open_sqlite_rw_temp",
    "parse_audit_details",
    "pick_free_port",
    "restore_store_settings",
    "round_pct_1dp",
    "set_qa_recipe",
    "sign_hs256_jwt",
    "snapshot_dev_db_state",
    "tamper_jwt_payload",
    "vn_now",
    "vn_today_str",
]
