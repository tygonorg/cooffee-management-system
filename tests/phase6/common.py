"""Shared helpers for the independent Phase 6 black-box test suite.

Zero external dependencies: Python 3.9+ standard library only.
Loads tests/phase0/common.py via importlib.util.spec_from_file_location to avoid
circular imports or module-name collisions on `common`.
"""

from __future__ import annotations

import http.client
import importlib.util
import json
import os
import queue
import re
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import asdict
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any, Callable, Dict, Iterable, List, Optional, Tuple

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
resolve_backend_command = _p0.resolve_backend_command
sign_hs256_jwt = _p0.sign_hs256_jwt
tamper_jwt_payload = _p0.tamper_jwt_payload

DEV_DATA_DIR = (BACKEND_DIR / "data").resolve()
DEV_BACKUP_DIR = (DEV_DATA_DIR / "backups").resolve()

VN_TZ = timezone(timedelta(hours=7))
QR_TOKEN_RE = re.compile(r"^[0-9a-f]{32}$")

EXPECTED_SECURITY_HEADERS: Dict[str, str] = {
    "x-content-type-options": "nosniff",
    "x-frame-options": "DENY",
    "referrer-policy": "strict-origin-when-cross-origin",
}

FORBIDDEN_PUBLIC_KEYS = {
    "weighted_avg_cost",
    "unit_cost_snapshot",
    "last_purchase_price",
    "bank_account_no",
    "bank_bin",
    "bank_account_name",
    "password_hash",
    "pin_hash",
    "jwt_secret",
    "qr_token",
    "recipe",
    "recipes",
    "current_stock",
    "min_stock",
}


class Phase6TestRunner(TestRunner):
    """TestRunner wrapper emitting the Phase 6 report identifier."""

    def to_report(
        self,
        *,
        mode: str,
        base_url: str,
        started_at: str,
        total_ms: int,
    ) -> Dict[str, Any]:
        return {
            "suite": "cafe-management-phase6-qa",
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


def snapshot_dev_backup_dir_state() -> Tuple[Tuple[str, int, int], ...]:
    """Return sorted snapshot of files inside backend/data/backups without modifying it."""
    if not DEV_BACKUP_DIR.exists():
        return ()
    entries: List[Tuple[str, int, int]] = []
    for p in sorted(DEV_BACKUP_DIR.iterdir()):
        try:
            st = p.stat()
            entries.append((p.name, st.st_size, st.st_mtime_ns))
        except OSError:
            continue
    return tuple(entries)


def snapshot_dev_data_state() -> Tuple[Optional[Tuple[int, int]], Tuple[Tuple[str, int, int], ...]]:
    return (snapshot_dev_db_state(), snapshot_dev_backup_dir_state())


def guard_not_dev_path(target_path: Path, label: str = "path") -> None:
    """Fail loudly if a test path ever resolves into backend/data/ (DB or backups)."""
    resolved = target_path.resolve()
    assert_true(
        resolved != DEV_DB_PATH,
        f"VI PHẠM AN TOÀN: {label} cố chạm vào dev DB {DEV_DB_PATH}",
    )
    assert_true(
        resolved != DEV_DATA_DIR and DEV_DATA_DIR not in resolved.parents,
        f"VI PHẠM AN TOÀN: {label} ({resolved}) nằm trong thư mục dev {DEV_DATA_DIR}",
    )


def guard_not_dev_db(db_path: Path) -> None:
    guard_not_dev_path(db_path, "db_path")


class Phase6SpawnedBackend(SpawnedBackend):
    """SpawnedBackend isolated with dedicated BACKUP_DIR and configurable rate limit."""

    def __init__(
        self,
        *,
        port: int,
        jwt_secret: str,
        binary_path: Optional[Path] = None,
        seed_demo_data: bool = True,
        cors_origin: str = "http://localhost:5173",
        store_timezone: str = "Asia/Ho_Chi_Minh",
        startup_timeout: float = 180.0,
        keep_temp: bool = False,
        temp_dir: Optional[Path] = None,
        db_name: str = "test.db",
        backup_dir: Optional[Path] = None,
        auth_rate_limit_per_min: int = 0,
    ) -> None:
        own_dir = temp_dir or Path(tempfile.mkdtemp(prefix="cafe_p6_qa_"))
        super().__init__(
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
        self._owns_temp_dir = temp_dir is None
        self.backup_dir = (backup_dir or (own_dir / "backups")).resolve()
        self.auth_rate_limit_per_min = auth_rate_limit_per_min
        guard_not_dev_path(self.db_path, "db_path")
        guard_not_dev_path(self.backup_dir, "backup_dir")
        self.backup_dir.mkdir(parents=True, exist_ok=True)

    def start(self) -> None:
        if self._proc is not None and self._proc.poll() is None:
            return
        cmd, _ = resolve_backend_command(self.binary_path)
        env = os.environ.copy()
        env.update(
            {
                "HOST": "127.0.0.1",
                "PORT": str(self.port),
                "DATABASE_URL": f"sqlite://{self.db_path}?mode=rwc",
                "CORS_ORIGIN": self.cors_origin,
                "SEED_DEMO_DATA": "true" if self.seed_demo_data else "false",
                "JWT_SECRET": self.jwt_secret,
                "JWT_EXPIRES_HOURS": "24",
                "STORE_TIMEZONE": self.store_timezone,
                "BACKUP_DIR": str(self.backup_dir),
                "AUTH_RATE_LIMIT_PER_MIN": str(self.auth_rate_limit_per_min),
            }
        )
        self._log_file = open(self.log_path, "ab")
        self._proc = subprocess.Popen(
            cmd,
            cwd=str(BACKEND_DIR),
            env=env,
            stdout=self._log_file,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        self._wait_ready()

    @property
    def process(self) -> Optional[subprocess.Popen[bytes]]:
        return self._proc


def make_phase6_backend(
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
    auth_rate_limit_per_min: int = 0,
    prefix: str = "cafe_p6_qa_",
) -> Phase6SpawnedBackend:
    own_dir = temp_dir or Path(tempfile.mkdtemp(prefix=prefix))
    guard_not_dev_path(own_dir / db_name, "db_path")
    guard_not_dev_path(own_dir / "backups", "backup_dir")
    backend = Phase6SpawnedBackend(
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
        backup_dir=own_dir / "backups",
        auth_rate_limit_per_min=auth_rate_limit_per_min,
    )
    backend._owns_temp_dir = temp_dir is None  # noqa: SLF001
    return backend


def open_sqlite_readonly(db_path: Path) -> sqlite3.Connection:
    guard_not_dev_db(db_path)
    conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    return conn


def open_sqlite_rw_temp(db_path: Path) -> sqlite3.Connection:
    guard_not_dev_db(db_path)
    conn = sqlite3.connect(str(db_path))
    conn.row_factory = sqlite3.Row
    return conn


def vn_now() -> datetime:
    return datetime.now(VN_TZ)


def vn_today_compact() -> str:
    return vn_now().strftime("%Y%m%d")


def vn_qr_prefix() -> str:
    return f"QR-{vn_today_compact()}-"


def vn_invoice_prefix() -> str:
    return f"HD-{vn_today_compact()}-"


def parse_audit_details(entry: Dict[str, Any]) -> Dict[str, Any]:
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


def assert_security_headers(resp: HttpResponse, context: str) -> None:
    for header_name, expected_value in EXPECTED_SECURITY_HEADERS.items():
        actual = resp.header(header_name)
        assert_eq(
            actual,
            expected_value,
            f"[{context}] thiếu hoặc sai security header '{header_name}'",
        )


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


def _walk_json_keys(obj: Any) -> Iterable[str]:
    if isinstance(obj, dict):
        for k, v in obj.items():
            yield str(k)
            yield from _walk_json_keys(v)
    elif isinstance(obj, list):
        for item in obj:
            yield from _walk_json_keys(item)


def assert_no_public_leak(
    obj: Any,
    context: str,
    *,
    forbidden_values: Iterable[str] = (),
) -> None:
    assert_no_secret_leak_json(obj, context, forbidden_values=forbidden_values)
    keys = {k.lower() for k in _walk_json_keys(obj)}
    leaked = sorted(keys & FORBIDDEN_PUBLIC_KEYS)
    assert_true(
        len(leaked) == 0,
        f"[{context}] public QR response rò rỉ các khóa nội bộ: {leaked}",
    )


def http_get_raw(
    client: HttpClient,
    path: str,
    *,
    token: Optional[str] = None,
    query: Optional[Dict[str, Any]] = None,
    headers: Optional[Dict[str, str]] = None,
) -> Tuple[int, Dict[str, str], bytes]:
    """Perform a GET returning raw response bytes (essential for binary DB backup downloads)."""
    url = f"{client.base_url}{path}"
    if query:
        filtered = {k: str(v) for k, v in query.items() if v is not None}
        if filtered:
            url = f"{url}?{urllib.parse.urlencode(filtered)}"
    req_headers: Dict[str, str] = {"Accept": "*/*"}
    if token is not None:
        req_headers["Authorization"] = f"Bearer {token}"
    if headers:
        req_headers.update(headers)
    req = urllib.request.Request(url, headers=req_headers, method="GET")
    try:
        with urllib.request.urlopen(req, timeout=client.timeout) as resp:
            return resp.status, {k.lower(): v for k, v in resp.headers.items()}, resp.read()
    except urllib.error.HTTPError as exc:
        raw = exc.read() if exc.fp is not None else b""
        return exc.code, {k.lower(): v for k, v in exc.headers.items()}, raw


class SseEvent:
    def __init__(self, event: str, data: str, received_at: float) -> None:
        self.event = event
        self.data = data
        self.received_at = received_at
        try:
            self.json: Any = json.loads(data)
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

    def connect(self) -> "SseStreamClient":
        conn_cls = (
            http.client.HTTPSConnection
            if self.scheme == "https"
            else http.client.HTTPConnection
        )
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
                    self._events.put(SseEvent(cur_event, "\n".join(cur_data), time.monotonic()))
                cur_event = "message"
                cur_data = []
                continue
            if line.startswith(":"):
                continue
            if line.startswith("event:"):
                cur_event = line[6:].lstrip() or "message"
            elif line.startswith("data:"):
                cur_data.append(line[5:].lstrip())

    def wait_for_event(
        self,
        event_name: str,
        *,
        timeout: float = 2.5,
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


def get_pos_menu(ctx: TestContext, role: str = "cashier") -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request("GET", "/api/menu/pos", token=tok)
    assert_status(resp, 200, "GET /api/menu/pos")
    return resp.json_body


def get_table_by_id(ctx: TestContext, table_id: str, role: str = "admin") -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request("GET", f"/api/tables/{table_id}", token=tok)
    assert_status(resp, 200, f"GET /api/tables/{table_id}")
    return resp.json_body


def list_all_tables(ctx: TestContext, role: str = "admin", include_inactive: bool = False) -> List[Dict[str, Any]]:
    tok = ctx.ensure_demo_tokens()[role]
    resp = ctx.client.request(
        "GET",
        "/api/tables",
        token=tok,
        query={"include_inactive": "true"} if include_inactive else None,
    )
    assert_status(resp, 200, "GET /api/tables")
    return resp.json_body


def create_qa_zone(ctx: TestContext, suffix: str, *, is_active: bool = True) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        "/api/zones",
        token=tok,
        json_body={
            "name": f"QA6 Khu {ctx.run_id[:4]} {suffix}",
            "sort_order": 996,
            "is_active": is_active,
        },
    )
    assert_status(resp, 201, f"create QA6 zone {suffix}")
    return resp.json_body


def create_qa_table(
    ctx: TestContext,
    zone_id: str,
    suffix: str,
    *,
    capacity: int = 4,
    is_active: bool = True,
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        "/api/tables",
        token=tok,
        json_body={
            "zone_id": zone_id,
            "name": f"QA6 Bàn {ctx.run_id[:4]} {suffix}",
            "capacity": capacity,
            "status": "available",
            "sort_order": 996,
            "is_active": is_active,
        },
    )
    assert_status(resp, 201, f"create QA6 table {suffix}")
    return resp.json_body


def create_qa_category(ctx: TestContext, suffix: str) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        "/api/categories",
        token=tok,
        json_body={
            "name": f"QA6 Cat {ctx.run_id[:4]} {suffix}",
            "sort_order": 996,
            "is_active": True,
        },
    )
    assert_status(resp, 201, f"create QA6 category {suffix}")
    return resp.json_body


def create_qa_modifier_group(
    ctx: TestContext,
    suffix: str,
    *,
    selection_type: str = "multiple",
    is_required: bool = False,
    options: Optional[List[Dict[str, Any]]] = None,
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    resp = ctx.client.request(
        "POST",
        "/api/modifier-groups",
        token=tok,
        json_body={
            "name": f"QA6 Mod {ctx.run_id[:4]} {suffix}",
            "selection_type": selection_type,
            "is_required": is_required,
            "sort_order": 996,
            "options": options or [],
        },
    )
    assert_status(resp, 201, f"create QA6 modifier group {suffix}")
    return resp.json_body


def create_qa_product(
    ctx: TestContext,
    category_id: str,
    sku_suffix: str,
    *,
    name: Optional[str] = None,
    base_price: int = 40_000,
    status: str = "available",
    variants: Optional[List[Dict[str, Any]]] = None,
    modifier_group_ids: Optional[List[str]] = None,
) -> Dict[str, Any]:
    tok = ctx.ensure_demo_tokens()["admin"]
    sku = f"QA6P-{ctx.run_id[:4].upper()}-{sku_suffix.upper()}"
    resp = ctx.client.request(
        "POST",
        "/api/products",
        token=tok,
        json_body={
            "category_id": category_id,
            "sku": sku,
            "name": name or f"Món QA6 {sku_suffix} ({ctx.run_id[:4]})",
            "base_price": base_price,
            "status": status,
            "sort_order": 996,
            "variants": variants or [],
            "modifier_group_ids": modifier_group_ids or [],
        },
    )
    assert_status(resp, 201, f"create QA6 product {sku}")
    return resp.json_body


__all__ = [
    "BACKEND_DIR",
    "DEMO_ACCOUNTS",
    "DEV_BACKUP_DIR",
    "DEV_DATA_DIR",
    "DEV_DB_PATH",
    "EXPECTED_SECURITY_HEADERS",
    "HttpClient",
    "HttpResponse",
    "PHASE0_COMMON_PATH",
    "Phase6SpawnedBackend",
    "Phase6TestRunner",
    "QR_TOKEN_RE",
    "REPO_ROOT",
    "SkipTest",
    "SpawnedBackend",
    "SseEvent",
    "SseStreamClient",
    "TestContext",
    "TestRunner",
    "VN_TZ",
    "assert_eq",
    "assert_error_json",
    "assert_no_public_leak",
    "assert_no_secret_keys",
    "assert_no_secret_leak_json",
    "assert_security_headers",
    "assert_status",
    "assert_true",
    "create_qa_category",
    "create_qa_modifier_group",
    "create_qa_product",
    "create_qa_table",
    "create_qa_zone",
    "find_audit_logs",
    "generate_run_id",
    "get_pos_menu",
    "get_table_by_id",
    "guard_not_dev_db",
    "guard_not_dev_path",
    "http_get_raw",
    "iter_all_audit_logs",
    "list_all_tables",
    "make_phase6_backend",
    "open_sqlite_readonly",
    "open_sqlite_rw_temp",
    "parse_audit_details",
    "pick_free_port",
    "sign_hs256_jwt",
    "snapshot_dev_backup_dir_state",
    "snapshot_dev_data_state",
    "snapshot_dev_db_state",
    "tamper_jwt_payload",
    "vn_invoice_prefix",
    "vn_now",
    "vn_qr_prefix",
    "vn_today_compact",
]
