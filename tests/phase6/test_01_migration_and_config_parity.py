"""TC-P6-001..012: Static migration parity & production config checks for Phase 6."""

from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Dict, List, Set, Tuple

from common import BACKEND_DIR, REPO_ROOT, TestContext, TestRunner, assert_eq, assert_true

SQLITE_DIR = BACKEND_DIR / "migrations" / "sqlite"
POSTGRES_DIR = BACKEND_DIR / "migrations" / "postgres"

INIT_MIGRATION = "20260101000001_init.sql"
PHASE0_MIGRATION = "20261227000001_phase0_foundation.sql"
PHASE1_MIGRATION = "20261227000002_phase1_pos_core.sql"
PHASE2_MIGRATION = "20261227000003_phase2_kds_shifts.sql"
PHASE3_MIGRATION = "20261227000004_phase3_inventory_suppliers.sql"
PHASE4_MIGRATION = "20261227000005_phase4_crm_loyalty_promotions.sql"
PHASE5_MIGRATION = "20261227000006_phase5_finance_hr_reports.sql"
PHASE6_MIGRATION = "20261227000007_phase6_qr_order_and_production.sql"

REQUIRED_MIGRATIONS = {
    INIT_MIGRATION,
    PHASE0_MIGRATION,
    PHASE1_MIGRATION,
    PHASE2_MIGRATION,
    PHASE3_MIGRATION,
    PHASE4_MIGRATION,
    PHASE5_MIGRATION,
    PHASE6_MIGRATION,
}

EXPECTED_PHASE5_TABLES = [
    "fund_accounts",
    "financial_transactions",
    "expense_categories",
    "expenses",
    "staff_profiles",
    "work_schedules",
    "attendances",
]

EXPECTED_PHASE6_TABLES = [
    "qr_order_requests",
    "backup_records",
]

BIGINT_COLUMNS: Dict[str, Set[str]] = {
    "qr_order_requests": {"estimated_total"},
    "backup_records": {"size_bytes"},
}

TIMESTAMP_COLUMNS: Dict[str, Set[str]] = {
    "qr_order_requests": {"reviewed_at", "created_at"},
    "backup_records": {"created_at"},
}

EXPECTED_PKS: Dict[str, str] = {
    "qr_order_requests": "id",
    "backup_records": "id",
}

EXPECTED_UNIQUE_COLS: Set[Tuple[str, str]] = {
    ("qr_order_requests", "request_code"),
    ("backup_records", "filename"),
}

EXPECTED_FKS: Set[Tuple[str, str, str, str, str]] = {
    ("qr_order_requests", "table_id", "cafe_tables", "id", "cascade"),
    ("qr_order_requests", "approved_order_id", "orders", "id", "set null"),
    ("qr_order_requests", "reviewed_by", "users", "id", "set null"),
    ("backup_records", "created_by", "users", "id", "set null"),
}

EXPECTED_INDEXES: Set[Tuple[str, str, str, bool]] = {
    ("idx_cafe_tables_qr_token", "cafe_tables", "qr_token", True),
    ("idx_qr_order_requests_table_id", "qr_order_requests", "table_id", False),
    ("idx_qr_order_requests_status", "qr_order_requests", "status", False),
    ("idx_qr_order_requests_created_at", "qr_order_requests", "created_at desc", False),
    ("idx_backup_records_created_at", "backup_records", "created_at desc", False),
}

COMPATIBLE_TYPES: Set[Tuple[str, str]] = {
    ("TEXT", "TEXT"),
    ("INTEGER", "BIGINT"),
    ("TEXT", "TIMESTAMPTZ"),
}


@dataclass
class ParsedTable:
    name: str
    columns: List[Tuple[str, str, str]]
    table_constraints: List[str]


def _strip_comments(sql: str) -> str:
    return "\n".join(line for line in sql.splitlines() if not line.lstrip().startswith("--"))


def _normalize_ws(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip()


def _normalize_check_clause(text: str) -> str:
    s = _normalize_ws(text).lower()
    s = re.sub(r"\(\s+", "(", s)
    s = re.sub(r"\s+\)", ")", s)
    return s


def _split_top_level_commas(text: str) -> List[str]:
    parts: List[str] = []
    depth = 0
    current: List[str] = []
    for ch in text:
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append("".join(current))
            current = []
        else:
            current.append(ch)
    if current:
        parts.append("".join(current))
    return parts


def _parse_column_def(line: str, table_name: str) -> Tuple[str, str, str]:
    tokens = line.split(" ", 1)
    assert_true(len(tokens) == 2, f"Không parse được cột '{line}' trong bảng '{table_name}'")
    col_name = tokens[0].lower()
    sub = tokens[1].strip().split(" ", 1)
    sql_type = sub[0].upper()
    rest = sub[1].strip() if len(sub) > 1 else ""
    return col_name, sql_type, rest


def _parse_tables(sql: str) -> Dict[str, ParsedTable]:
    cleaned = _strip_comments(sql)
    tables: Dict[str, ParsedTable] = {}
    pattern = re.compile(
        r"CREATE\s+TABLE\s+IF\s+NOT\s+EXISTS\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\((.*?)\)\s*;",
        re.IGNORECASE | re.DOTALL,
    )
    for match in pattern.finditer(cleaned):
        table_name = match.group(1).lower()
        cols: List[Tuple[str, str, str]] = []
        constraints: List[str] = []
        for raw_line in _split_top_level_commas(match.group(2)):
            line = _normalize_ws(raw_line)
            if not line:
                continue
            upper = line.upper()
            if upper.startswith(("PRIMARY KEY", "UNIQUE", "FOREIGN KEY", "CHECK", "CONSTRAINT")):
                constraints.append(line)
                continue
            cols.append(_parse_column_def(line, table_name))
        tables[table_name] = ParsedTable(name=table_name, columns=cols, table_constraints=constraints)
    return tables


def _parse_indexes(sql: str) -> Set[Tuple[str, str, str, bool]]:
    cleaned = _strip_comments(sql)
    pattern = re.compile(
        r"CREATE\s+(UNIQUE\s+)?INDEX\s+IF\s+NOT\s+EXISTS\s+([a-zA-Z_][a-zA-Z0-9_]*)\s+ON\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\(([^)]+)\)",
        re.IGNORECASE,
    )
    return {
        (m.group(2).lower(), m.group(3).lower(), _normalize_ws(m.group(4)).lower(), bool(m.group(1)))
        for m in pattern.finditer(cleaned)
    }


def _extract_checks_from_text(text: str) -> List[str]:
    found: List[str] = []
    upper = text.upper()
    idx = 0
    while True:
        pos = upper.find("CHECK", idx)
        if pos == -1:
            break
        open_pos = text.find("(", pos)
        if open_pos == -1:
            break
        depth = 0
        end_pos = -1
        for i in range(open_pos, len(text)):
            if text[i] == "(":
                depth += 1
            elif text[i] == ")":
                depth -= 1
                if depth == 0:
                    end_pos = i
                    break
        if end_pos == -1:
            break
        found.append(_normalize_check_clause(text[open_pos + 1 : end_pos]))
        idx = end_pos + 1
    return found


def _extract_checks(table: ParsedTable) -> Set[Tuple[str, str]]:
    checks: Set[Tuple[str, str]] = set()
    for col_name, _, rest in table.columns:
        for expr in _extract_checks_from_text(rest):
            checks.add((col_name, expr))
    for cons in table.table_constraints:
        for expr in _extract_checks_from_text(cons):
            checks.add(("__table__", expr))
    return checks


def _extract_fks(table: ParsedTable) -> Set[Tuple[str, str, str, str, str]]:
    fks: Set[Tuple[str, str, str, str, str]] = set()
    inline_re = re.compile(
        r"REFERENCES\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\(([a-zA-Z_][a-zA-Z0-9_]*)\)(?:\s+ON\s+DELETE\s+(CASCADE|RESTRICT|SET\s+NULL|NO\s+ACTION))?",
        re.IGNORECASE,
    )
    for col_name, _, rest in table.columns:
        m = inline_re.search(rest)
        if m:
            action = _normalize_ws(m.group(3) or "NO ACTION").lower()
            fks.add((table.name, col_name, m.group(1).lower(), m.group(2).lower(), action))
    return fks


def _extract_pk_col(table: ParsedTable) -> List[str]:
    return [col for col, _, rest in table.columns if "PRIMARY KEY" in rest.upper()]


def _extract_unique_cols(table: ParsedTable) -> Set[Tuple[str, str]]:
    found: Set[Tuple[str, str]] = set()
    for col, _, rest in table.columns:
        if re.search(r"\bUNIQUE\b", rest, re.IGNORECASE):
            found.add((table.name, col))
    return found


def _read_pair(filename: str) -> Tuple[str, str]:
    sq_path = SQLITE_DIR / filename
    pg_path = POSTGRES_DIR / filename
    assert_true(sq_path.exists(), f"Thiếu SQLite migration: {sq_path}")
    assert_true(pg_path.exists(), f"Thiếu PostgreSQL migration: {pg_path}")
    return sq_path.read_text(encoding="utf-8"), pg_path.read_text(encoding="utf-8")


def _parse_nginx_location_block(nginx_conf: str, header_pattern: str) -> str:
    m = re.search(header_pattern + r"\s*\{(.*?)\}", nginx_conf, re.DOTALL)
    assert_true(m is not None, f"Không tìm thấy block nginx khớp {header_pattern!r}")
    return m.group(1)  # type: ignore[union-attr]


def run(runner: TestRunner, ctx: TestContext) -> None:
    _ = ctx
    group = "Migration & Config Parity"

    def tc_001() -> None:
        sq_files = sorted(p.name for p in SQLITE_DIR.glob("*.sql"))
        pg_files = sorted(p.name for p in POSTGRES_DIR.glob("*.sql"))
        assert_eq(sq_files, pg_files, "Danh sách file migration SQLite và PostgreSQL phải đồng nhất")
        assert_true(
            len(sq_files) >= 8,
            f"Cần >= 8 file migration (tương thích Phase 6+), hiện có {len(sq_files)}: {sq_files}",
        )
        assert_true(
            REQUIRED_MIGRATIONS.issubset(set(sq_files)),
            f"Thiếu migration bắt buộc: {REQUIRED_MIGRATIONS - set(sq_files)}",
        )
        for prev in (
            INIT_MIGRATION,
            PHASE0_MIGRATION,
            PHASE1_MIGRATION,
            PHASE2_MIGRATION,
            PHASE3_MIGRATION,
            PHASE4_MIGRATION,
            PHASE5_MIGRATION,
        ):
            sq_prev, pg_prev = _read_pair(prev)
            assert_true(len(sq_prev.strip()) > 0 and len(pg_prev.strip()) > 0, f"{prev} rỗng")
        sq_p5, pg_p5 = _read_pair(PHASE5_MIGRATION)
        assert_eq(list(_parse_tables(sq_p5).keys()), EXPECTED_PHASE5_TABLES, "Bảng Phase 5 SQLite phải nguyên vẹn")
        assert_eq(list(_parse_tables(pg_p5).keys()), EXPECTED_PHASE5_TABLES, "Bảng Phase 5 PG phải nguyên vẹn")

    def tc_002() -> None:
        sq_sql, pg_sql = _read_pair(PHASE6_MIGRATION)
        sq_clean = _strip_comments(sq_sql)
        pg_clean = _strip_comments(pg_sql)
        assert_true(
            re.search(r"ALTER\s+TABLE\s+cafe_tables\s+ADD\s+COLUMN\s+qr_token\s+TEXT\s*;", sq_clean, re.IGNORECASE)
            is not None,
            "SQLite thiếu ALTER TABLE cafe_tables ADD COLUMN qr_token TEXT;",
        )
        assert_true(
            re.search(
                r"ALTER\s+TABLE\s+cafe_tables\s+ADD\s+COLUMN\s+IF\s+NOT\s+EXISTS\s+qr_token\s+TEXT\s*;",
                pg_clean,
                re.IGNORECASE,
            )
            is not None,
            "PostgreSQL thiếu ALTER TABLE cafe_tables ADD COLUMN IF NOT EXISTS qr_token TEXT;",
        )
        sq_idx = _parse_indexes(sq_sql)
        pg_idx = _parse_indexes(pg_sql)
        target = ("idx_cafe_tables_qr_token", "cafe_tables", "qr_token", True)
        assert_true(target in sq_idx, f"SQLite thiếu UNIQUE INDEX {target}")
        assert_true(target in pg_idx, f"PostgreSQL thiếu UNIQUE INDEX {target}")

    def tc_003() -> None:
        sq_sql, pg_sql = _read_pair(PHASE6_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        assert_eq(list(sq_tables.keys()), EXPECTED_PHASE6_TABLES, "Thứ tự 2 bảng mới Phase 6 SQLite sai")
        assert_eq(list(pg_tables.keys()), EXPECTED_PHASE6_TABLES, "Thứ tự 2 bảng mới Phase 6 PG sai")
        for tbl in EXPECTED_PHASE6_TABLES:
            sq_cols = sq_tables[tbl].columns
            pg_cols = pg_tables[tbl].columns
            assert_eq(
                [c[0] for c in sq_cols],
                [c[0] for c in pg_cols],
                f"Bảng {tbl}: danh sách/thứ tự cột lệch giữa SQLite và PG",
            )
            for (sc, st, sr), (pc, pt, pr) in zip(sq_cols, pg_cols):
                assert_true(
                    (st, pt) in COMPATIBLE_TYPES,
                    f"Bảng {tbl}.{sc}: kiểu không tương thích ({st} vs {pt})",
                )
                assert_eq(
                    "NOT NULL" in sr.upper(),
                    "NOT NULL" in pr.upper(),
                    f"Bảng {tbl}.{sc}: NOT NULL lệch ({sr!r} vs {pr!r})",
                )
                if sc in TIMESTAMP_COLUMNS.get(tbl, set()):
                    assert_eq((st, pt), ("TEXT", "TIMESTAMPTZ"), f"{tbl}.{sc} phải TEXT<->TIMESTAMPTZ")

    def tc_004() -> None:
        sq_sql, pg_sql = _read_pair(PHASE6_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        for tbl, cols in BIGINT_COLUMNS.items():
            sq_map = {c[0]: c[1] for c in sq_tables[tbl].columns}
            pg_map = {c[0]: c[1] for c in pg_tables[tbl].columns}
            for col in cols:
                assert_eq(sq_map.get(col), "INTEGER", f"SQLite {tbl}.{col} phải là INTEGER")
                assert_eq(pg_map.get(col), "BIGINT", f"PostgreSQL {tbl}.{col} phải là BIGINT")

    def tc_005() -> None:
        sq_sql, pg_sql = _read_pair(PHASE6_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        sq_uniques: Set[Tuple[str, str]] = set()
        pg_uniques: Set[Tuple[str, str]] = set()
        sq_fks: Set[Tuple[str, str, str, str, str]] = set()
        pg_fks: Set[Tuple[str, str, str, str, str]] = set()
        total_checks = 0
        for tbl, expected_pk in EXPECTED_PKS.items():
            assert_eq(_extract_pk_col(sq_tables[tbl]), [expected_pk], f"SQLite PK sai cho {tbl}")
            assert_eq(_extract_pk_col(pg_tables[tbl]), [expected_pk], f"PG PK sai cho {tbl}")
            sq_uniques |= _extract_unique_cols(sq_tables[tbl])
            pg_uniques |= _extract_unique_cols(pg_tables[tbl])
            sq_checks = _extract_checks(sq_tables[tbl])
            pg_checks = _extract_checks(pg_tables[tbl])
            assert_eq(sq_checks, pg_checks, f"CHECK constraints lệch trên bảng {tbl}")
            total_checks += len(sq_checks)
            sq_fks |= _extract_fks(sq_tables[tbl])
            pg_fks |= _extract_fks(pg_tables[tbl])
        assert_eq(sq_uniques, EXPECTED_UNIQUE_COLS, "SQLite UNIQUE constraints Phase 6 sai")
        assert_eq(pg_uniques, EXPECTED_UNIQUE_COLS, "PG UNIQUE constraints Phase 6 sai")
        assert_eq(total_checks, 4, f"Kỳ vọng đúng 4 CHECK Phase 6, thực tế {total_checks}")
        assert_eq(sq_fks, EXPECTED_FKS, "SQLite FOREIGN KEY Phase 6 sai")
        assert_eq(pg_fks, EXPECTED_FKS, "PG FOREIGN KEY Phase 6 sai")

        qr_checks = _extract_checks(sq_tables["qr_order_requests"])
        st_expr = next((expr for col, expr in qr_checks if col == "status"), "")
        for val in ("pending", "approved", "rejected"):
            assert_true(f"'{val}'" in st_expr, f"qr_order_requests.status thiếu '{val}'")
        bk_checks = _extract_checks(sq_tables["backup_records"])
        drv_expr = next((expr for col, expr in bk_checks if col == "driver"), "")
        for val in ("sqlite", "postgres"):
            assert_true(f"'{val}'" in drv_expr, f"backup_records.driver thiếu '{val}'")

    def tc_006() -> None:
        sq_sql, pg_sql = _read_pair(PHASE6_MIGRATION)
        sq_idx = _parse_indexes(sq_sql)
        pg_idx = _parse_indexes(pg_sql)
        assert_eq(sq_idx, EXPECTED_INDEXES, "SQLite CREATE [UNIQUE] INDEX Phase 6 sai")
        assert_eq(pg_idx, EXPECTED_INDEXES, "PG CREATE [UNIQUE] INDEX Phase 6 sai")

    def tc_007() -> None:
        sq_sql, pg_sql = _read_pair(PHASE6_MIGRATION)
        for label, sql in (("SQLite", sq_sql), ("PostgreSQL", pg_sql)):
            cleaned = _strip_comments(sql).upper()
            for forbidden in ("DROP TABLE", "DROP COLUMN", "TRUNCATE", "DELETE FROM"):
                assert_true(
                    forbidden not in cleaned,
                    f"{label} migration Phase 6 không được chứa '{forbidden}'",
                )
            alters = re.findall(r"ALTER\s+TABLE\s+([a-zA-Z_][a-zA-Z0-9_]*)", cleaned)
            assert_eq(
                alters,
                ["CAFE_TABLES"],
                f"{label} migration Phase 6 chỉ được ALTER duy nhất bảng cafe_tables",
            )

    def tc_008() -> None:
        nginx_path = REPO_ROOT / "frontend" / "nginx.conf"
        assert_true(nginx_path.exists(), f"Thiếu {nginx_path}")
        conf = nginx_path.read_text(encoding="utf-8")
        sse_block = _parse_nginx_location_block(conf, r"location\s*=\s*/api/kds/stream")
        for directive in (
            "proxy_buffering off;",
            "proxy_cache off;",
            "proxy_read_timeout 3600s;",
            "chunked_transfer_encoding on;",
            "X-Forwarded-For $proxy_add_x_forwarded_for;",
        ):
            assert_true(directive in sse_block, f"nginx SSE block thiếu '{directive}'")
        assert_true("gzip on;" in conf, "nginx.conf thiếu 'gzip on;'")
        assert_true("client_max_body_size 10m;" in conf, "nginx.conf thiếu 'client_max_body_size 10m;'")
        for header_line in (
            'add_header X-Content-Type-Options "nosniff" always;',
            'add_header X-Frame-Options "DENY" always;',
            'add_header Referrer-Policy "strict-origin-when-cross-origin" always;',
        ):
            assert_true(header_line in conf, f"nginx.conf thiếu '{header_line}'")
        assets_block = _parse_nginx_location_block(conf, r"location\s+/assets/")
        assert_true("immutable" in assets_block, "nginx /assets/ thiếu cache immutable")
        spa_block = _parse_nginx_location_block(conf, r"location\s+/")
        assert_true("try_files $uri $uri/ /index.html;" in spa_block, "nginx thiếu SPA fallback")

    def tc_009() -> None:
        for fname, require_pg in (("docker-compose.yml", True), ("docker-compose.sqlite.yml", False)):
            fpath = REPO_ROOT / fname
            assert_true(fpath.exists(), f"Thiếu {fpath}")
            content = fpath.read_text(encoding="utf-8")
            expected_hc = 3 if require_pg else 2
            hc_count = len(re.findall(r"^\s+healthcheck:", content, re.MULTILINE))
            assert_true(
                hc_count >= expected_hc,
                f"{fname}: cần >= {expected_hc} healthcheck, thực tế {hc_count}",
            )
            assert_true(
                "AUTH_RATE_LIMIT_PER_MIN" in content,
                f"{fname} thiếu AUTH_RATE_LIMIT_PER_MIN",
            )
            assert_true("BACKUP_DIR" in content, f"{fname} thiếu BACKUP_DIR")
            assert_true("/api/health" in content, f"{fname} thiếu healthcheck /api/health")
            if require_pg:
                assert_true("backups_data:/app/data/backups" in content, f"{fname} thiếu volume backups_data")
            else:
                assert_true("sqlite_data:/app/data" in content, f"{fname} thiếu volume sqlite_data")

    def tc_010() -> None:
        root_env = (REPO_ROOT / ".env.example").read_text(encoding="utf-8")
        be_env = (BACKEND_DIR / ".env.example").read_text(encoding="utf-8")
        for label, txt in ((".env.example", root_env), ("backend/.env.example", be_env)):
            assert_true("AUTH_RATE_LIMIT_PER_MIN=" in txt, f"{label} thiếu AUTH_RATE_LIMIT_PER_MIN")
            assert_true("BACKUP_DIR=" in txt, f"{label} thiếu BACKUP_DIR")
        assert_true(
            re.search(r"^AUTH_RATE_LIMIT_PER_MIN=60\s*$", root_env, re.MULTILINE) is not None,
            ".env.example nên đặt AUTH_RATE_LIMIT_PER_MIN=60 cho production",
        )
        assert_true(
            re.search(r"^AUTH_RATE_LIMIT_PER_MIN=0\s*$", be_env, re.MULTILINE) is not None,
            "backend/.env.example phải đặt mặc định dev AUTH_RATE_LIMIT_PER_MIN=0",
        )

    def tc_011() -> None:
        qr_rs = (BACKEND_DIR / "src" / "db" / "qr_orders.rs").read_text(encoding="utf-8")
        m_approve = re.search(
            r"pub async fn approve_qr_order.*?(?=\n    pub async fn |\Z)",
            qr_rs,
            re.DOTALL,
        )
        assert_true(m_approve is not None, "Không tìm thấy hàm approve_qr_order trong qr_orders.rs")
        body = m_approve.group(0)  # type: ignore[union-attr]
        pos_71001 = body.find("pg_advisory_xact_lock(71001)")
        pos_71007 = body.find("pg_advisory_xact_lock(71007)")
        pos_for_update = body.find("FOR UPDATE")
        assert_true(pos_71001 != -1, "approve_qr_order thiếu lock 71001")
        assert_true(pos_71007 != -1, "approve_qr_order thiếu lock 71007")
        assert_true(pos_for_update != -1, "approve_qr_order thiếu FOR UPDATE")
        assert_true(
            pos_71001 < pos_71007 < pos_for_update,
            f"Sai thứ tự lock PostgreSQL trong approve_qr_order: 71001={pos_71001}, 71007={pos_71007}, FOR UPDATE={pos_for_update}",
        )

    def tc_012() -> None:
        vite_cfg = (REPO_ROOT / "frontend" / "vite.config.ts").read_text(encoding="utf-8")
        for chunk in ("react-vendor", "recharts", "lucide", "qrcode"):
            assert_true(f"'{chunk}'" in vite_cfg, f"vite.config.ts thiếu manualChunk '{chunk}'")
        app_tsx = (REPO_ROOT / "frontend" / "src" / "App.tsx").read_text(encoding="utf-8")
        assert_true("lazy(" in app_tsx and "Suspense" in app_tsx, "App.tsx phải lazy-load pages với Suspense")
        qr_route_match = re.search(r'<Route\s+path="/order/:qrToken"\s+element=\{<QrOrderPage\s*/>\}\s*/>', app_tsx)
        assert_true(qr_route_match is not None, "App.tsx thiếu route công khai /order/:qrToken")
        before_route = app_tsx[: qr_route_match.start()]  # type: ignore[union-attr]
        assert_true(
            "<ProtectedRoute" not in before_route,
            "Route /order/:qrToken phải nằm NGOÀI ProtectedRoute!",
        )
        cfg_rs = (BACKEND_DIR / "src" / "config.rs").read_text(encoding="utf-8")
        assert_true("DEFAULT_BACKUP_DIR" in cfg_rs, "config.rs thiếu DEFAULT_BACKUP_DIR")
        assert_true(".unwrap_or(0);" in cfg_rs, "AUTH_RATE_LIMIT_PER_MIN phải mặc định 0 ở dev/test")

    runner.run("TC-P6-001", group, "Đồng bộ >= 8 file migration & giữ nguyên 7 migration cũ", tc_001)
    runner.run("TC-P6-002", group, "ALTER cafe_tables.qr_token & UNIQUE INDEX idx_cafe_tables_qr_token", tc_002)
    runner.run("TC-P6-003", group, "Parity 2 bảng mới Phase 6, cột, NOT NULL & TIMESTAMPTZ", tc_003)
    runner.run("TC-P6-004", group, "Parity INTEGER<->BIGINT (estimated_total, size_bytes)", tc_004)
    runner.run("TC-P6-005", group, "Parity PK, UNIQUE, 4 CHECK & 4 FOREIGN KEY", tc_005)
    runner.run("TC-P6-006", group, "Parity 5 CREATE [UNIQUE] INDEX Phase 6", tc_006)
    runner.run("TC-P6-007", group, "An toàn DDL (không DROP/TRUNCATE/DELETE, chỉ ALTER cafe_tables)", tc_007)
    runner.run("TC-P6-008", group, "Static check frontend/nginx.conf (SSE, gzip, security headers, SPA)", tc_008)
    runner.run("TC-P6-009", group, "Static check docker-compose*.yml (healthcheck, rate limit, BACKUP_DIR)", tc_009)
    runner.run("TC-P6-010", group, "Static check .env.example & backend/.env.example", tc_010)
    runner.run("TC-P6-011", group, "Thứ tự PostgreSQL advisory lock 71001 < 71007 < FOR UPDATE", tc_011)
    runner.run("TC-P6-012", group, "Code splitting Vite, route /order/:qrToken ngoài ProtectedRoute & config mặc định", tc_012)
