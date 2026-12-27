"""Shared helpers for the independent Phase 0 black-box test suite.

Zero external dependencies: Python 3.9+ standard library only.
"""

from __future__ import annotations

import base64
import hashlib
import hmac
import json
import os
import secrets
import shutil
import signal
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import asdict, dataclass, field
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Callable, Dict, Iterable, List, Optional, Tuple


REPO_ROOT = Path(__file__).resolve().parents[2]
BACKEND_DIR = REPO_ROOT / "backend"
DEV_DB_PATH = (BACKEND_DIR / "data" / "dashboard.db").resolve()

DEMO_ACCOUNTS: List[Dict[str, str]] = [
    {"role": "admin", "username": "admin", "password": "admin123", "pin": "1111"},
    {"role": "manager", "username": "manager", "password": "manager123", "pin": "2222"},
    {"role": "cashier", "username": "cashier", "password": "cashier123", "pin": "3333"},
    {"role": "barista", "username": "barista", "password": "barista123", "pin": "4444"},
]


class SkipTest(Exception):
    """Raised when a test case is not applicable in the current execution mode."""


@dataclass
class HttpResponse:
    status: int
    headers: Dict[str, str]
    raw_body: bytes
    json_body: Any

    def header(self, name: str) -> Optional[str]:
        target = name.lower()
        for k, v in self.headers.items():
            if k.lower() == target:
                return v
        return None


class HttpClient:
    """Minimal JSON HTTP client built on urllib.request."""

    def __init__(self, base_url: str, timeout: float = 15.0) -> None:
        self.base_url = base_url.rstrip("/")
        self.timeout = timeout

    def request(
        self,
        method: str,
        path: str,
        *,
        token: Optional[str] = None,
        auth_header: Optional[str] = None,
        json_body: Any = None,
        raw_body: Optional[bytes] = None,
        headers: Optional[Dict[str, str]] = None,
        query: Optional[Dict[str, Any]] = None,
    ) -> HttpResponse:
        url = f"{self.base_url}{path}"
        if query:
            filtered = {k: str(v) for k, v in query.items() if v is not None}
            if filtered:
                url = f"{url}?{urllib.parse.urlencode(filtered)}"

        req_headers: Dict[str, str] = {"Accept": "application/json"}
        if auth_header is not None:
            req_headers["Authorization"] = auth_header
        elif token is not None:
            req_headers["Authorization"] = f"Bearer {token}"

        data: Optional[bytes] = None
        if raw_body is not None:
            data = raw_body
            req_headers.setdefault("Content-Type", "application/json")
        elif json_body is not None:
            data = json.dumps(json_body, ensure_ascii=False).encode("utf-8")
            req_headers["Content-Type"] = "application/json"

        if headers:
            req_headers.update(headers)

        req = urllib.request.Request(
            url,
            data=data,
            headers=req_headers,
            method=method.upper(),
        )
        try:
            with urllib.request.urlopen(req, timeout=self.timeout) as resp:
                raw = resp.read()
                return HttpResponse(
                    status=resp.status,
                    headers=dict(resp.headers.items()),
                    raw_body=raw,
                    json_body=_try_parse_json(raw),
                )
        except urllib.error.HTTPError as exc:
            raw = exc.read() if exc.fp is not None else b""
            return HttpResponse(
                status=exc.code,
                headers=dict(exc.headers.items()) if exc.headers else {},
                raw_body=raw,
                json_body=_try_parse_json(raw),
            )


def _try_parse_json(raw: bytes) -> Any:
    if not raw:
        return None
    try:
        return json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError):
        return None


def _b64url_encode(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode("ascii")


def _b64url_decode(segment: str) -> bytes:
    padding = "=" * (-len(segment) % 4)
    return base64.urlsafe_b64decode(segment + padding)


def sign_hs256_jwt(claims: Dict[str, Any], secret: str) -> str:
    header = {"alg": "HS256", "typ": "JWT"}
    h_seg = _b64url_encode(json.dumps(header, separators=(",", ":")).encode("utf-8"))
    p_seg = _b64url_encode(json.dumps(claims, separators=(",", ":")).encode("utf-8"))
    signing_input = f"{h_seg}.{p_seg}".encode("ascii")
    sig = hmac.new(secret.encode("utf-8"), signing_input, hashlib.sha256).digest()
    return f"{h_seg}.{p_seg}.{_b64url_encode(sig)}"


def tamper_jwt_payload(token: str, updates: Dict[str, Any]) -> str:
    parts = token.split(".")
    assert len(parts) == 3, f"Token không phải JWT 3 phần: {token!r}"
    payload = json.loads(_b64url_decode(parts[1]).decode("utf-8"))
    payload.update(updates)
    new_p = _b64url_encode(json.dumps(payload, separators=(",", ":")).encode("utf-8"))
    return f"{parts[0]}.{new_p}.{parts[2]}"


def assert_eq(actual: Any, expected: Any, msg: str = "") -> None:
    if actual != expected:
        prefix = f"{msg}: " if msg else ""
        raise AssertionError(f"{prefix}expected {expected!r}, got {actual!r}")


def assert_true(cond: bool, msg: str) -> None:
    if not cond:
        raise AssertionError(msg)


def assert_status(resp: HttpResponse, expected: int | Tuple[int, ...], context: str = "") -> None:
    allowed = (expected,) if isinstance(expected, int) else expected
    if resp.status not in allowed:
        body_preview = resp.raw_body.decode("utf-8", errors="replace")[:400]
        label = f"[{context}] " if context else ""
        raise AssertionError(
            f"{label}expected HTTP {allowed}, got {resp.status}; body={body_preview}"
        )


def assert_error_json(resp: HttpResponse, context: str = "") -> str:
    label = f"[{context}] " if context else ""
    if not isinstance(resp.json_body, dict) or not isinstance(resp.json_body.get("error"), str):
        body_preview = resp.raw_body.decode("utf-8", errors="replace")[:300]
        raise AssertionError(f"{label}expected JSON {{'error': str}}, got {body_preview}")
    err = resp.json_body["error"].strip()
    assert_true(len(err) > 0, f"{label}error message không được rỗng")
    return err


def assert_no_secret_keys(obj: Any, context: str = "") -> None:
    label = f"[{context}] " if context else ""
    dumped = json.dumps(obj, ensure_ascii=False)
    for forbidden in ("password_hash", "pin_hash", "$argon2"):
        if forbidden in dumped:
            raise AssertionError(f"{label}phát hiện rò rỉ '{forbidden}' trong response!")


@dataclass
class TestCaseResult:
    id: str
    group: str
    title: str
    status: str  # PASS | FAIL | SKIP
    duration_ms: int
    message: str = ""


class TestRunner:
    """Collects and prints structured PASS/FAIL/SKIP results for TC-P0-xxx."""

    def __init__(self) -> None:
        self.results: List[TestCaseResult] = []

    def run(self, tc_id: str, group: str, title: str, fn: Callable[[], None]) -> None:
        start = time.monotonic()
        try:
            fn()
            status = "PASS"
            message = ""
        except SkipTest as exc:
            status = "SKIP"
            message = str(exc)
        except Exception as exc:  # noqa: BLE001 - capture any test assertion/runtime failure
            status = "FAIL"
            message = f"{type(exc).__name__}: {exc}"
        elapsed_ms = int((time.monotonic() - start) * 1000)
        res = TestCaseResult(
            id=tc_id,
            group=group,
            title=title,
            status=status,
            duration_ms=elapsed_ms,
            message=message,
        )
        self.results.append(res)
        suffix = f" — {message}" if message else ""
        print(f"[{status:4s}] {tc_id} ({elapsed_ms:4d} ms) | {group} | {title}{suffix}")

    def summary(self) -> Dict[str, int]:
        passed = sum(1 for r in self.results if r.status == "PASS")
        failed = sum(1 for r in self.results if r.status == "FAIL")
        skipped = sum(1 for r in self.results if r.status == "SKIP")
        return {
            "total": len(self.results),
            "passed": passed,
            "failed": failed,
            "skipped": skipped,
        }

    def to_report(self, *, mode: str, base_url: str, started_at: str, total_ms: int) -> Dict[str, Any]:
        return {
            "suite": "cafe-management-phase0-qa",
            "mode": mode,
            "base_url": base_url,
            "started_at": started_at,
            "finished_at": datetime.now(timezone.utc).isoformat(),
            "duration_ms": total_ms,
            "summary": self.summary(),
            "results": [asdict(r) for r in self.results],
        }


@dataclass
class TestContext:
    mode: str  # "spawned" | "external" | "static"
    base_url: str
    client: HttpClient
    run_id: str
    jwt_secret: Optional[str] = None
    db_path: Optional[Path] = None
    backend: Optional["SpawnedBackend"] = None
    binary_path: Optional[Path] = None
    startup_timeout: float = 180.0
    keep_temp: bool = False
    tokens: Dict[str, str] = field(default_factory=dict)
    demo_users: Dict[str, Dict[str, Any]] = field(default_factory=dict)
    # Every plaintext password/PIN introduced during this run for audit leak scanning
    known_secrets: set[str] = field(default_factory=set)
    # Unique numeric PIN allocator so tests do not collide with demo PINs or each other
    _next_pin_num: int = 510000

    def __post_init__(self) -> None:
        for acc in DEMO_ACCOUNTS:
            self.known_secrets.add(acc["password"])
            self.known_secrets.add(acc["pin"])

    def register_secret(self, *values: Optional[str]) -> None:
        for val in values:
            if val and val.strip():
                self.known_secrets.add(val.strip())

    def alloc_username(self, label: str) -> str:
        # Keep within 3..=32 lowercase chars [a-z0-9._-]
        clean = "".join(ch for ch in label.lower() if ch.isalnum() or ch in "_-")
        return f"qa_{self.run_id}_{clean}"[:32]

    def alloc_pin(self, digits: int = 6) -> str:
        self._next_pin_num += 1
        if digits == 4:
            val = 5000 + (self._next_pin_num % 4900)
            pin = f"{val:04d}"
        else:
            pin = f"{self._next_pin_num:06d}"
        self.known_secrets.add(pin)
        return pin

    def login_demo(self, username: str, password: str, *, cache_key: Optional[str] = None) -> str:
        resp = self.client.request(
            "POST",
            "/api/auth/login",
            json_body={"username": username, "password": password},
        )
        assert_status(resp, 200, f"login_demo({username})")
        token = resp.json_body["token"]
        key = cache_key or username
        self.tokens[key] = token
        self.demo_users[key] = resp.json_body["user"]
        return token

    def ensure_demo_tokens(self) -> Dict[str, str]:
        for acc in DEMO_ACCOUNTS:
            role = acc["role"]
            if role not in self.tokens:
                self.login_demo(acc["username"], acc["password"], cache_key=role)
        return self.tokens


def pick_free_port(preferred: int = 18080) -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        try:
            s.bind(("127.0.0.1", preferred))
            return preferred
        except OSError:
            s.bind(("127.0.0.1", 0))
            return int(s.getsockname()[1])


def resolve_backend_command(binary_override: Optional[Path] = None) -> Tuple[List[str], Optional[Path]]:
    """Return (command argv, resolved binary path if using prebuilt binary)."""
    if binary_override is not None:
        resolved = binary_override.expanduser().resolve()
        if not resolved.exists():
            raise FileNotFoundError(f"Không tìm thấy binary backend: {resolved}")
        return [str(resolved)], resolved

    for candidate in (
        BACKEND_DIR / "target" / "debug" / "cafe-management-backend",
        BACKEND_DIR / "target" / "release" / "cafe-management-backend",
    ):
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return [str(candidate)], candidate

    return ["cargo", "run", "--quiet"], None


class SpawnedBackend:
    """Runs cafe-management-backend against an isolated temporary SQLite database."""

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
    ) -> None:
        self.port = port
        self.jwt_secret = jwt_secret
        self.binary_path = binary_path
        self.seed_demo_data = seed_demo_data
        self.cors_origin = cors_origin
        self.store_timezone = store_timezone
        self.startup_timeout = startup_timeout
        self.keep_temp = keep_temp
        self._owns_temp_dir = temp_dir is None
        self.temp_dir = temp_dir or Path(tempfile.mkdtemp(prefix="cafe_p0_qa_"))
        self.db_path = (self.temp_dir / db_name).resolve()
        self.log_path = (self.temp_dir / f"backend_{port}.log").resolve()
        self._proc: Optional[subprocess.Popen[bytes]] = None
        self._log_file = None

        # Hard safety guard: never touch backend/data/dashboard.db
        if self.db_path == DEV_DB_PATH or str(self.db_path).startswith(str((BACKEND_DIR / "data").resolve())):
            raise RuntimeError(f"Từ chối chạy test trên thư mục DB dev: {self.db_path}")

    @property
    def base_url(self) -> str:
        return f"http://127.0.0.1:{self.port}"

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

    def _wait_ready(self) -> None:
        deadline = time.monotonic() + self.startup_timeout
        client = HttpClient(self.base_url, timeout=2.0)
        while time.monotonic() < deadline:
            if self._proc is not None and self._proc.poll() is not None:
                tail = self.read_log_tail()
                raise RuntimeError(
                    f"Backend thoát sớm (exit={self._proc.returncode}) khi khởi động.\nLog:\n{tail}"
                )
            try:
                resp = client.request("GET", "/api/health")
                if resp.status == 200:
                    return
            except (urllib.error.URLError, OSError, TimeoutError):
                pass
            time.sleep(0.25)
        tail = self.read_log_tail()
        self.stop()
        raise RuntimeError(
            f"Backend không sẵn sàng sau {self.startup_timeout}s tại {self.base_url}.\nLog:\n{tail}"
        )

    def read_log_tail(self, max_chars: int = 2000) -> str:
        if not self.log_path.exists():
            return "(no log file)"
        data = self.log_path.read_text(encoding="utf-8", errors="replace")
        return data[-max_chars:]

    def stop(self) -> None:
        if self._proc is not None:
            if self._proc.poll() is None:
                try:
                    os.killpg(os.getpgid(self._proc.pid), signal.SIGTERM)
                except ProcessLookupError:
                    pass
                try:
                    self._proc.wait(timeout=8)
                except subprocess.TimeoutExpired:
                    try:
                        os.killpg(os.getpgid(self._proc.pid), signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    self._proc.wait(timeout=5)
            self._proc = None
        if self._log_file is not None:
            self._log_file.close()
            self._log_file = None

    def restart(self) -> None:
        self.stop()
        time.sleep(0.3)
        self.start()

    def cleanup(self) -> None:
        self.stop()
        if self._owns_temp_dir and not self.keep_temp and self.temp_dir.exists():
            shutil.rmtree(self.temp_dir, ignore_errors=True)

    def __enter__(self) -> "SpawnedBackend":
        self.start()
        return self

    def __exit__(self, exc_type: Any, exc: Any, tb: Any) -> None:
        self.cleanup()


def generate_run_id() -> str:
    return secrets.token_hex(3)


def iter_all_audit_logs(client: HttpClient, token: str) -> Iterable[Dict[str, Any]]:
    page = 1
    while True:
        resp = client.request(
            "GET",
            "/api/audit-logs",
            token=token,
            query={"page": page, "page_size": 100},
        )
        assert_status(resp, 200, f"GET /api/audit-logs?page={page}")
        body = resp.json_body
        for item in body.get("items", []):
            yield item
        total_pages = int(body.get("total_pages", 1))
        if page >= total_pages:
            break
        page += 1
