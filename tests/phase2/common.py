"""Shared helpers for the independent Phase 2 black-box test suite.

Zero external dependencies: Python 3.9+ standard library only.
Loads tests/phase0/common.py via importlib.util.spec_from_file_location to avoid
circular imports or module-name collisions on `common`.
"""

from __future__ import annotations

import http.client
import importlib.util
import json
import queue
import socket
import sqlite3
import sys
import tempfile
import threading
import time
import urllib.parse
from dataclasses import asdict
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any, Callable, Dict, List, Optional, Tuple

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

VND_DENOMINATIONS: List[int] = [
    500_000,
    200_000,
    100_000,
    50_000,
    20_000,
    10_000,
    5_000,
    2_000,
    1_000,
]


class Phase2TestRunner(TestRunner):
    """TestRunner wrapper emitting the Phase 2 report identifier."""

    def to_report(
        self,
        *,
        mode: str,
        base_url: str,
        started_at: str,
        total_ms: int,
    ) -> Dict[str, Any]:
        return {
            "suite": "cafe-management-phase2-qa",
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


def make_phase2_backend(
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
    """Create an isolated SpawnedBackend whose temp dir uses the cafe_p2_qa_ prefix."""
    temp_dir = Path(tempfile.mkdtemp(prefix="cafe_p2_qa_"))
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


def vn_today_str() -> str:
    return datetime.now(VN_TZ).strftime("%Y-%m-%d")


def vn_shift_prefix() -> str:
    return f"CA-{datetime.now(VN_TZ).strftime('%Y%m%d')}-"


def parse_shift_seq(shift_code: str) -> int:
    parts = shift_code.split("-")
    assert_true(
        len(parts) == 3 and parts[0] == "CA" and parts[1].isdigit() and parts[2].isdigit(),
        f"Mã ca sai định dạng CA-YYYYMMDD-xx: {shift_code!r}",
    )
    return int(parts[2])


def alloc_name(ctx: TestContext, label: str) -> str:
    return f"[QA2-{ctx.run_id}] {label}"


def open_sqlite_readonly(db_path: Path) -> sqlite3.Connection:
    guard_not_dev_db(db_path)
    conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    return conn


def get_pos_menu(ctx: TestContext, role: str = "cashier") -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request("GET", "/api/menu/pos", token=tok)
    assert_status(resp, 200, "GET /api/menu/pos")
    return resp.json_body


def product_unit_price(product: Dict[str, Any]) -> Tuple[int, Optional[str]]:
    """Return (base_price + default variant adj, default variant id)."""
    variants = product.get("variants") or []
    default_var = next((v for v in variants if v.get("is_default")), None)
    if default_var is None and variants:
        default_var = variants[0]
    adj = int(default_var["price_adjustment"]) if default_var else 0
    vid = default_var["id"] if default_var else None
    return int(product["base_price"]) + adj, vid


def pick_simple_product(menu: Dict[str, Any], prefer_sku: Optional[str] = None) -> Dict[str, Any]:
    """Pick an available product with no required modifier groups."""
    required_group_ids = {
        g["id"] for g in menu.get("modifier_groups", []) if g.get("is_required")
    }
    products = menu.get("products", [])
    if prefer_sku:
        for p in products:
            if p["sku"] == prefer_sku and p["status"] == "available":
                return p
    for p in products:
        if p["status"] != "available":
            continue
        attached = set(p.get("modifier_group_ids") or [])
        if not (attached & required_group_ids):
            return p
    assert_true(len(products) > 0, "Menu POS không có sản phẩm nào để kiểm thử")
    return products[0]


def default_required_modifier_option_ids(menu: Dict[str, Any], product: Dict[str, Any]) -> List[str]:
    """Select the first available option for every required modifier group attached to product."""
    attached = set(product.get("modifier_group_ids") or [])
    chosen: List[str] = []
    for g in menu.get("modifier_groups", []):
        if g["id"] in attached and g.get("is_required"):
            opts = [o for o in g.get("options", []) if o.get("is_available", True)]
            if opts:
                chosen.append(opts[0]["id"])
    return chosen


def get_product_min_order_item(menu: Dict[str, Any], product: Dict[str, Any], qty: int = 1) -> Tuple[Dict[str, Any], int]:
    """Build a valid order item payload and its expected unit price (without optional toppings)."""
    unit_price, variant_id = product_unit_price(product)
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


def get_current_shift(ctx: TestContext, role: str = "cashier") -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request("GET", "/api/shifts/current", token=tok)
    assert_status(resp, 200, "GET /api/shifts/current")
    return resp.json_body


_QA_USERS_CACHE: Dict[Tuple[str, str], Dict[str, Any]] = {}


def ensure_qa_user(
    ctx: TestContext,
    key: str,
    *,
    role: str,
    pin: str,
    full_name: str,
    password: str = "QaPass!2026",
) -> Dict[str, Any]:
    """Create (once per run) a dedicated QA user with a distinctive PIN to avoid false matches."""
    cache_key = (ctx.run_id, key)
    if cache_key in _QA_USERS_CACHE:
        return _QA_USERS_CACHE[cache_key]
    admin_tok = ctx.ensure_demo_tokens()["admin"]
    username = f"qa2_{ctx.run_id.lower()[:6]}_{key}"
    resp = ctx.client.request(
        "POST",
        "/api/users",
        token=admin_tok,
        json_body={
            "username": username,
            "full_name": full_name,
            "role": role,
            "password": password,
            "pin": pin,
            "is_active": True,
        },
    )
    assert_status(resp, 201, f"create QA user {username}")
    ctx.register_secret(password, pin)
    user = resp.json_body
    login_resp = ctx.client.request(
        "POST",
        "/api/auth/login",
        json_body={"username": username, "password": password},
    )
    assert_status(login_resp, 200, f"login QA user {username}")
    info = {
        "user": user,
        "id": user["id"],
        "username": username,
        "password": password,
        "pin": pin,
        "role": role,
        "token": login_resp.json_body["token"],
    }
    _QA_USERS_CACHE[cache_key] = info
    return info


def close_shift_safely(
    ctx: TestContext,
    *,
    role: str = "admin",
    handover_to_pin: Optional[str] = None,
    variance_reason: str = "Dọn dẹp kiểm thử QA",
) -> Optional[Dict[str, Any]]:
    """Close any currently open shift cleanly so subsequent tests start fresh."""
    tok = ctx.ensure_demo_tokens()[role]
    cur = ctx.client.request("GET", "/api/shifts/current", token=tok)
    if cur.status != 200 or not cur.json_body.get("active_shift"):
        return None
    expected = int(cur.json_body["active_shift"]["expected_cash"])
    actual = max(0, expected)
    payload: Dict[str, Any] = {
        "actual_cash": actual,
        "cash_dropped_to_safe": 0,
        "next_shift_float": actual,
        "closing_note": f"Auto close QA2 {ctx.run_id}",
    }
    if actual != expected:
        payload["variance_reason"] = variance_reason
    if handover_to_pin:
        payload["handover_to_pin"] = handover_to_pin
    resp = ctx.client.request("POST", "/api/shifts/current/close", token=tok, json_body=payload)
    if resp.status == 200:
        return resp.json_body
    return None


def make_denominations(counts: Dict[int, int]) -> Tuple[Dict[str, int], int]:
    """Build string-keyed denomination payload and compute exact integer VNĐ total."""
    payload: Dict[str, int] = {}
    total = 0
    for denom, count in counts.items():
        payload[str(denom)] = count
        total += int(denom) * int(count)
    return payload, total


def decompose_vnd(amount: int) -> Dict[str, int]:
    """Decompose a non-negative multiple of 1,000 VNĐ into valid VND denominations."""
    assert_true(amount >= 0, f"Số tiền decompose không được âm: {amount}")
    assert_true(amount % 1000 == 0, f"Số tiền {amount} không chia hết cho 1.000₫ để chia mệnh giá")
    rem = amount
    out: Dict[str, int] = {}
    for denom in VND_DENOMINATIONS:
        cnt, rem = divmod(rem, denom)
        if cnt > 0:
            out[str(denom)] = cnt
    return out


def cancel_if_open(ctx: TestContext, order_id: str, reason: str = "Dọn dẹp kiểm thử QA2") -> None:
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


def get_store_vat_percent(ctx: TestContext) -> int:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request("GET", "/api/settings", token=tok)
    assert_status(resp, 200, "GET /api/settings")
    return int(resp.json_body.get("vat_percent", 0))


def compute_total_with_vat(subtotal: int, vat_percent: int) -> int:
    vat_amount = (subtotal * max(0, min(100, vat_percent)) + 50) // 100
    return subtotal + vat_amount


class SseEvent:
    def __init__(self, event: str, data: str, received_at: float) -> None:
        self.event = event
        self.data = data
        self.received_at = received_at
        try:
            self.json: Any = json.loads(data) if data else None
        except json.JSONDecodeError:
            self.json = None

    def __repr__(self) -> str:
        return f"SseEvent(event={self.event!r}, data={self.data[:120]!r})"


class SseStreamClient:
    """Zero-dependency Server-Sent Events client built on http.client."""

    def __init__(
        self,
        base_url: str,
        path: str = "/api/kds/stream",
        *,
        bearer_token: Optional[str] = None,
        query_token: Optional[str] = None,
        connect_timeout: float = 5.0,
    ) -> None:
        parsed = urllib.parse.urlparse(base_url)
        self.scheme = parsed.scheme or "http"
        self.host = parsed.hostname or "127.0.0.1"
        self.port = parsed.port or (443 if self.scheme == "https" else 80)
        full_path = f"{parsed.path.rstrip('/')}{path}"
        if query_token is not None:
            sep = "&" if "?" in full_path else "?"
            full_path = f"{full_path}{sep}token={urllib.parse.quote(query_token, safe='')}"
        self.path = full_path
        self.bearer_token = bearer_token
        self.connect_timeout = connect_timeout

        self.status: int = 0
        self.headers: Dict[str, str] = {}
        self.error_body: bytes = b""
        self._conn: Optional[http.client.HTTPConnection] = None
        self._resp: Optional[http.client.HTTPResponse] = None
        self._thread: Optional[threading.Thread] = None
        self._stop = threading.Event()
        self._events: queue.Queue[SseEvent] = queue.Queue()

    def header(self, name: str) -> Optional[str]:
        target = name.lower()
        for k, v in self.headers.items():
            if k.lower() == target:
                return v
        return None

    def connect(self) -> "SseStreamClient":
        conn_cls = http.client.HTTPSConnection if self.scheme == "https" else http.client.HTTPConnection
        self._conn = conn_cls(self.host, self.port, timeout=self.connect_timeout)
        req_headers = {"Accept": "text/event-stream", "Cache-Control": "no-cache"}
        if self.bearer_token is not None:
            req_headers["Authorization"] = f"Bearer {self.bearer_token}"
        self._conn.request("GET", self.path, headers=req_headers)
        self._resp = self._conn.getresponse()
        self.status = self._resp.status
        self.headers = dict(self._resp.getheaders())
        if self.status != 200:
            self.error_body = self._resp.read()
            self.close()
            return self

        if self._conn.sock is not None:
            self._conn.sock.settimeout(0.5)

        self._thread = threading.Thread(target=self._reader_loop, daemon=True)
        self._thread.start()
        return self

    def _reader_loop(self) -> None:
        resp = self._resp
        if resp is None:
            return
        cur_event = "message"
        cur_data: List[str] = []
        while not self._stop.is_set():
            try:
                raw_line = resp.readline()
            except (socket.timeout, TimeoutError):
                continue
            except AttributeError:
                if self._stop.is_set():
                    break
                raise
            except OSError:
                break
            if not raw_line:
                break
            line = raw_line.decode("utf-8", errors="replace").rstrip("\r\n")
            if line == "":
                if cur_data:
                    evt = SseEvent(cur_event, "\n".join(cur_data), time.monotonic())
                    self._events.put(evt)
                cur_event = "message"
                cur_data = []
                continue
            if line.startswith(":"):
                # Keep-alive comment (e.g. `: ping`)
                continue
            if line.startswith("event:"):
                cur_event = line[6:].lstrip() or "message"
            elif line.startswith("data:"):
                cur_data.append(line[5:].lstrip())

    def wait_for_event(
        self,
        event_name: str,
        *,
        timeout: float = 2.0,
        predicate: Optional[Callable[[SseEvent], bool]] = None,
    ) -> SseEvent:
        deadline = time.monotonic() + timeout
        seen: List[str] = []
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise AssertionError(
                    f"Không nhận được SSE event {event_name!r} trong {timeout:.2f}s (đã thấy: {seen})"
                )
            try:
                evt = self._events.get(timeout=remaining)
            except queue.Empty as exc:
                raise AssertionError(
                    f"Timeout chờ SSE event {event_name!r} sau {timeout:.2f}s (đã thấy: {seen})"
                ) from exc
            seen.append(evt.event)
            if evt.event == event_name and (predicate is None or predicate(evt)):
                return evt

    def drain(self) -> List[SseEvent]:
        items: List[SseEvent] = []
        while True:
            try:
                items.append(self._events.get_nowait())
            except queue.Empty:
                return items

    def close(self) -> None:
        self._stop.set()
        if self._conn is not None:
            try:
                self._conn.close()
            except OSError:
                pass
        if self._thread is not None and self._thread.is_alive():
            self._thread.join(timeout=1.5)
        self._conn = None
        self._resp = None
        self._thread = None

    def __enter__(self) -> "SseStreamClient":
        return self.connect()

    def __exit__(self, *_exc: Any) -> None:
        self.close()


__all__ = [
    "BACKEND_DIR",
    "DEMO_ACCOUNTS",
    "DEV_DB_PATH",
    "HttpClient",
    "HttpResponse",
    "PHASE0_COMMON_PATH",
    "Phase2TestRunner",
    "REPO_ROOT",
    "SkipTest",
    "SpawnedBackend",
    "SseEvent",
    "SseStreamClient",
    "TestContext",
    "TestRunner",
    "VND_DENOMINATIONS",
    "VN_TZ",
    "alloc_name",
    "assert_eq",
    "assert_error_json",
    "assert_no_secret_keys",
    "assert_no_secret_leak_json",
    "assert_status",
    "assert_true",
    "cancel_if_open",
    "close_shift_safely",
    "compute_total_with_vat",
    "decompose_vnd",
    "default_required_modifier_option_ids",
    "ensure_qa_user",
    "generate_run_id",
    "get_current_shift",
    "get_pos_menu",
    "get_product_min_order_item",
    "get_store_vat_percent",
    "guard_not_dev_db",
    "iter_all_audit_logs",
    "make_denominations",
    "make_phase2_backend",
    "open_sqlite_readonly",
    "parse_shift_seq",
    "pick_free_port",
    "pick_simple_product",
    "product_unit_price",
    "sign_hs256_jwt",
    "snapshot_dev_db_state",
    "tamper_jwt_payload",
    "vn_shift_prefix",
    "vn_today_str",
]
