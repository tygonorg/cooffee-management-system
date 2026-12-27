"""TC-P4-001..010: Static migration parity checks for Phase 4 (SQLite vs PostgreSQL)."""

from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Dict, List, Optional, Set, Tuple

from common import BACKEND_DIR, TestContext, TestRunner, assert_eq, assert_true

SQLITE_DIR = BACKEND_DIR / "migrations" / "sqlite"
POSTGRES_DIR = BACKEND_DIR / "migrations" / "postgres"

INIT_MIGRATION = "20260101000001_init.sql"
PHASE0_MIGRATION = "20261227000001_phase0_foundation.sql"
PHASE1_MIGRATION = "20261227000002_phase1_pos_core.sql"
PHASE2_MIGRATION = "20261227000003_phase2_kds_shifts.sql"
PHASE3_MIGRATION = "20261227000004_phase3_inventory_suppliers.sql"
PHASE4_MIGRATION = "20261227000005_phase4_crm_loyalty_promotions.sql"

REQUIRED_MIGRATIONS = {
    INIT_MIGRATION,
    PHASE0_MIGRATION,
    PHASE1_MIGRATION,
    PHASE2_MIGRATION,
    PHASE3_MIGRATION,
    PHASE4_MIGRATION,
}

EXPECTED_PHASE3_TABLES = [
    "suppliers",
    "ingredients",
    "supplier_ingredients",
    "recipes",
    "purchase_orders",
    "purchase_order_items",
    "supplier_payments",
    "inventory_transactions",
    "stocktakes",
    "stocktake_items",
]

EXPECTED_PHASE4_TABLES = [
    "customers",
    "loyalty_transactions",
    "promotions",
]

# Money & point counters MUST be INTEGER (SQLite 64-bit) <-> BIGINT (PostgreSQL 64-bit)
BIGINT_COLUMNS: Dict[str, Set[str]] = {
    "customers": {"points_balance", "lifetime_points", "total_spent"},
    "loyalty_transactions": {"points_delta", "balance_after"},
    "promotions": {"discount_value", "max_discount_amount", "min_order_amount"},
}

# Small counters matching Rust i32 MUST be INTEGER on both drivers
PLAIN_INTEGER_COLUMNS: Dict[str, Set[str]] = {
    "customers": {"visit_count"},
    "promotions": {"usage_limit", "usage_count"},
}

TIMESTAMP_COLUMNS: Dict[str, Set[str]] = {
    "customers": {"last_visit_at", "created_at", "updated_at"},
    "loyalty_transactions": {"created_at"},
    "promotions": {"start_at", "end_at", "created_at", "updated_at"},
}

BOOLEAN_COLUMNS: Dict[str, Set[str]] = {
    "customers": {"is_active"},
    "promotions": {"is_active"},
}

EXPECTED_TABLE_INDEXES: Set[Tuple[str, str, str]] = {
    ("idx_customers_tier", "customers", "tier"),
    ("idx_customers_is_active", "customers", "is_active"),
    ("idx_customers_full_name", "customers", "full_name"),
    ("idx_loyalty_tx_customer_id", "loyalty_transactions", "customer_id"),
    ("idx_loyalty_tx_order_id", "loyalty_transactions", "order_id"),
    ("idx_loyalty_tx_created_at", "loyalty_transactions", "created_at desc"),
    ("idx_promotions_promo_type", "promotions", "promo_type"),
    ("idx_promotions_is_active", "promotions", "is_active"),
}

EXPECTED_ORDER_ALTER_INDEXES: Set[Tuple[str, str, str]] = {
    ("idx_orders_customer_id", "orders", "customer_id"),
    ("idx_orders_promotion_id", "orders", "promotion_id"),
}

# (column_name, sqlite_type, postgres_type, default_expr_or_none, fk_tuple_or_none)
EXPECTED_ORDER_ADDED_COLS: List[
    Tuple[str, str, str, Optional[str], Optional[Tuple[str, str, str]]]
] = [
    ("customer_id", "TEXT", "TEXT", None, ("customers", "id", "set null")),
    ("promotion_id", "TEXT", "TEXT", None, ("promotions", "id", "set null")),
    ("promotion_code_snapshot", "TEXT", "TEXT", None, None),
    ("promotion_discount_amount", "INTEGER", "BIGINT", "0", None),
    ("points_redeemed", "INTEGER", "BIGINT", "0", None),
    ("points_discount_amount", "INTEGER", "BIGINT", "0", None),
    ("points_earned", "INTEGER", "BIGINT", "0", None),
]

EXPECTED_SETTINGS_ADDED_COLS: List[Tuple[str, str, str, str]] = [
    ("loyalty_earn_vnd_per_point", "INTEGER", "INTEGER", "10000"),
    ("loyalty_redeem_vnd_per_point", "INTEGER", "INTEGER", "1000"),
    ("loyalty_silver_threshold", "INTEGER", "BIGINT", "2000000"),
    ("loyalty_gold_threshold", "INTEGER", "BIGINT", "5000000"),
]

EXPECTED_TABLE_FKS: Set[Tuple[str, str, str, str, str]] = {
    ("loyalty_transactions", "customer_id", "customers", "id", "restrict"),
    ("loyalty_transactions", "order_id", "orders", "id", "set null"),
    ("loyalty_transactions", "created_by", "users", "id", "set null"),
}

EXPECTED_UNIQUE_COLS: Set[Tuple[str, str]] = {
    ("customers", "phone"),
    ("promotions", "code"),
}

COMPATIBLE_TYPES: Set[Tuple[str, str]] = {
    ("TEXT", "TEXT"),
    ("INTEGER", "INTEGER"),
    ("INTEGER", "BIGINT"),
    ("INTEGER", "BOOLEAN"),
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
    rest_all = tokens[1].strip()
    sub = rest_all.split(" ", 1)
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


def _parse_alter_add_columns(sql: str) -> Dict[str, Dict[str, Tuple[str, str]]]:
    cleaned = _strip_comments(sql)
    pattern = re.compile(
        r"ALTER\s+TABLE\s+([a-zA-Z_][a-zA-Z0-9_]*)\s+ADD\s+COLUMN(?:\s+IF\s+NOT\s+EXISTS)?\s+([a-zA-Z_][a-zA-Z0-9_]*)\s+([a-zA-Z0-9_]+)(.*?);",
        re.IGNORECASE | re.DOTALL,
    )
    result: Dict[str, Dict[str, Tuple[str, str]]] = {}
    for m in pattern.finditer(cleaned):
        tbl = m.group(1).lower()
        col = m.group(2).lower()
        typ = m.group(3).upper()
        rest = _normalize_ws(m.group(4))
        result.setdefault(tbl, {})[col] = (typ, rest)
    return result


def _parse_indexes(sql: str) -> Set[Tuple[str, str, str]]:
    cleaned = _strip_comments(sql)
    pattern = re.compile(
        r"CREATE\s+INDEX\s+IF\s+NOT\s+EXISTS\s+([a-zA-Z_][a-zA-Z0-9_]*)\s+ON\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\(([^)]+)\)",
        re.IGNORECASE,
    )
    return {
        (m.group(1).lower(), m.group(2).lower(), _normalize_ws(m.group(3)).lower())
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


def _extract_checks(table: ParsedTable, *, is_sqlite: bool) -> Set[Tuple[str, str]]:
    checks: Set[Tuple[str, str]] = set()
    for col_name, _, rest in table.columns:
        for expr in _extract_checks_from_text(rest):
            if is_sqlite and col_name in BOOLEAN_COLUMNS.get(table.name, set()) and "in (0, 1)" in expr:
                continue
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


def _extract_fk_from_clause(clause: str) -> Optional[Tuple[str, str, str]]:
    m = re.search(
        r"REFERENCES\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\(([a-zA-Z_][a-zA-Z0-9_]*)\)(?:\s+ON\s+DELETE\s+(CASCADE|RESTRICT|SET\s+NULL|NO\s+ACTION))?",
        clause,
        re.IGNORECASE,
    )
    if not m:
        return None
    return (m.group(1).lower(), m.group(2).lower(), _normalize_ws(m.group(3) or "NO ACTION").lower())


def _extract_default_value(clause: str) -> Optional[str]:
    m = re.search(r"DEFAULT\s+([^\s,]+)", clause, re.IGNORECASE)
    return m.group(1) if m else None


def _read_pair(filename: str) -> Tuple[str, str]:
    sq_path = SQLITE_DIR / filename
    pg_path = POSTGRES_DIR / filename
    assert_true(sq_path.exists(), f"Thiếu SQLite migration: {sq_path}")
    assert_true(pg_path.exists(), f"Thiếu PostgreSQL migration: {pg_path}")
    return sq_path.read_text(encoding="utf-8"), pg_path.read_text(encoding="utf-8")


def run(runner: TestRunner, ctx: TestContext) -> None:
    _ = ctx
    group = "Migration Parity"

    def tc_001() -> None:
        sq_files = sorted(p.name for p in SQLITE_DIR.glob("*.sql"))
        pg_files = sorted(p.name for p in POSTGRES_DIR.glob("*.sql"))
        assert_eq(sq_files, pg_files, "Danh sách file migration SQLite và PostgreSQL phải đồng nhất")
        assert_true(
            len(sq_files) >= 6,
            f"Cần >= 6 file migration (tương thích Phase 4+), hiện có {len(sq_files)}: {sq_files}",
        )
        assert_true(
            REQUIRED_MIGRATIONS.issubset(set(sq_files)),
            f"Thiếu migration bắt buộc: {REQUIRED_MIGRATIONS - set(sq_files)}",
        )
        for prev in (INIT_MIGRATION, PHASE0_MIGRATION, PHASE1_MIGRATION, PHASE2_MIGRATION, PHASE3_MIGRATION):
            sq_prev, pg_prev = _read_pair(prev)
            assert_true(len(sq_prev.strip()) > 0 and len(pg_prev.strip()) > 0, f"{prev} rỗng")
        sq_p3, pg_p3 = _read_pair(PHASE3_MIGRATION)
        assert_eq(list(_parse_tables(sq_p3).keys()), EXPECTED_PHASE3_TABLES, "Bảng Phase 3 SQLite phải nguyên vẹn")
        assert_eq(list(_parse_tables(pg_p3).keys()), EXPECTED_PHASE3_TABLES, "Bảng Phase 3 PG phải nguyên vẹn")

    def tc_002() -> None:
        sq_sql, pg_sql = _read_pair(PHASE4_MIGRATION)
        sq_names = list(_parse_tables(sq_sql).keys())
        pg_names = list(_parse_tables(pg_sql).keys())
        assert_eq(sq_names, EXPECTED_PHASE4_TABLES, "Thứ tự 3 bảng mới Phase 4 SQLite sai")
        assert_eq(pg_names, EXPECTED_PHASE4_TABLES, "Thứ tự 3 bảng mới Phase 4 PostgreSQL sai")

    def tc_003() -> None:
        sq_sql, pg_sql = _read_pair(PHASE4_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        for tbl in EXPECTED_PHASE4_TABLES:
            sq_cols = sq_tables[tbl].columns
            pg_cols = pg_tables[tbl].columns
            assert_eq(
                [c[0] for c in sq_cols],
                [c[0] for c in pg_cols],
                f"Bảng {tbl}: tên hoặc thứ tự cột lệch giữa SQLite & PostgreSQL",
            )
            for (cname, stype, _), (_, ptype, _) in zip(sq_cols, pg_cols):
                assert_true(
                    (stype, ptype) in COMPATIBLE_TYPES,
                    f"Bảng {tbl}.{cname}: kiểu không tương thích ({stype} vs {ptype})",
                )
            for cname in TIMESTAMP_COLUMNS.get(tbl, set()):
                smap = {c[0]: c[1] for c in sq_cols}
                pmap = {c[0]: c[1] for c in pg_cols}
                assert_eq(smap.get(cname), "TEXT", f"SQLite {tbl}.{cname} phải là TEXT")
                assert_eq(pmap.get(cname), "TIMESTAMPTZ", f"PG {tbl}.{cname} phải là TIMESTAMPTZ")
            for cname in PLAIN_INTEGER_COLUMNS.get(tbl, set()):
                smap = {c[0]: c[1] for c in sq_cols}
                pmap = {c[0]: c[1] for c in pg_cols}
                assert_eq(smap.get(cname), "INTEGER", f"SQLite {tbl}.{cname} phải là INTEGER")
                assert_eq(pmap.get(cname), "INTEGER", f"PG {tbl}.{cname} phải là INTEGER (i32)")

    def tc_004() -> None:
        sq_sql, pg_sql = _read_pair(PHASE4_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        for tbl, cols in BIGINT_COLUMNS.items():
            smap = {c[0]: c[1] for c in sq_tables[tbl].columns}
            pmap = {c[0]: c[1] for c in pg_tables[tbl].columns}
            for cname in cols:
                assert_eq(smap.get(cname), "INTEGER", f"SQLite {tbl}.{cname} tiền/điểm phải là INTEGER")
                assert_eq(pmap.get(cname), "BIGINT", f"PG {tbl}.{cname} tiền/điểm phải là BIGINT")

    def tc_005() -> None:
        sq_sql, pg_sql = _read_pair(PHASE4_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        for tbl in EXPECTED_PHASE4_TABLES:
            sq_id = next((c for c in sq_tables[tbl].columns if c[0] == "id"), None)
            pg_id = next((c for c in pg_tables[tbl].columns if c[0] == "id"), None)
            assert_true(sq_id is not None and "PRIMARY KEY" in sq_id[2].upper(), f"SQLite {tbl}.id phải là PK")
            assert_true(pg_id is not None and "PRIMARY KEY" in pg_id[2].upper(), f"PG {tbl}.id phải là PK")
        for tbl, cname in EXPECTED_UNIQUE_COLS:
            sq_col = next(c for c in sq_tables[tbl].columns if c[0] == cname)
            pg_col = next(c for c in pg_tables[tbl].columns if c[0] == cname)
            assert_true("UNIQUE" in sq_col[2].upper(), f"SQLite {tbl}.{cname} phải có UNIQUE")
            assert_true("UNIQUE" in pg_col[2].upper(), f"PG {tbl}.{cname} phải có UNIQUE")

    def tc_006() -> None:
        sq_sql, pg_sql = _read_pair(PHASE4_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        total_checks = 0
        for tbl in EXPECTED_PHASE4_TABLES:
            sq_checks = _extract_checks(sq_tables[tbl], is_sqlite=True)
            pg_checks = _extract_checks(pg_tables[tbl], is_sqlite=False)
            assert_eq(sq_checks, pg_checks, f"CHECK constraints lệch trên bảng {tbl}")
            total_checks += len(sq_checks)
        assert_true(total_checks >= 12, f"Kỳ vọng >= 12 CHECK constraints (got {total_checks})")
        # points_delta MUST allow negative values for redeem/clawback/manual deductions
        lt_checks = _extract_checks(sq_tables["loyalty_transactions"], is_sqlite=True)
        delta_checks = [c for c in lt_checks if c[0] == "points_delta"]
        assert_eq(delta_checks, [], "loyalty_transactions.points_delta không được chặn âm")
        # customers.points_balance MUST prohibit negative values
        cust_checks = _extract_checks(sq_tables["customers"], is_sqlite=True)
        assert_true(
            ("points_balance", "points_balance >= 0") in cust_checks,
            "customers.points_balance phải có CHECK (points_balance >= 0)",
        )

    def tc_007() -> None:
        sq_sql, pg_sql = _read_pair(PHASE4_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        sq_fks: Set[Tuple[str, str, str, str, str]] = set()
        pg_fks: Set[Tuple[str, str, str, str, str]] = set()
        for tbl in EXPECTED_PHASE4_TABLES:
            sq_fks |= _extract_fks(sq_tables[tbl])
            pg_fks |= _extract_fks(pg_tables[tbl])
        assert_eq(sq_fks, pg_fks, "FOREIGN KEY 3 bảng mới lệch giữa SQLite và PostgreSQL")
        assert_eq(sq_fks, EXPECTED_TABLE_FKS, "Thiếu/sai FOREIGN KEY bắt buộc trên 3 bảng mới Phase 4")

    def tc_008() -> None:
        sq_sql, pg_sql = _read_pair(PHASE4_MIGRATION)
        sq_alters = _parse_alter_add_columns(sq_sql).get("orders", {})
        pg_alters = _parse_alter_add_columns(pg_sql).get("orders", {})
        expected_names = {c[0] for c in EXPECTED_ORDER_ADDED_COLS}
        assert_eq(set(sq_alters.keys()), expected_names, "SQLite orders ALTER cột không khớp")
        assert_eq(set(pg_alters.keys()), expected_names, "PG orders ALTER cột không khớp")
        for cname, stype, ptype, default_val, fk in EXPECTED_ORDER_ADDED_COLS:
            assert_eq(sq_alters[cname][0], stype, f"SQLite orders.{cname} sai kiểu")
            assert_eq(pg_alters[cname][0], ptype, f"PG orders.{cname} sai kiểu")
            assert_eq(_extract_default_value(sq_alters[cname][1]), default_val, f"SQLite orders.{cname} sai DEFAULT")
            assert_eq(_extract_default_value(pg_alters[cname][1]), default_val, f"PG orders.{cname} sai DEFAULT")
            assert_eq(_extract_fk_from_clause(sq_alters[cname][1]), fk, f"SQLite orders.{cname} sai FK")
            assert_eq(_extract_fk_from_clause(pg_alters[cname][1]), fk, f"PG orders.{cname} sai FK")
        sq_idx = {i for i in _parse_indexes(sq_sql) if i[1] == "orders"}
        pg_idx = {i for i in _parse_indexes(pg_sql) if i[1] == "orders"}
        assert_eq(sq_idx, EXPECTED_ORDER_ALTER_INDEXES, "SQLite index trên orders sai")
        assert_eq(pg_idx, EXPECTED_ORDER_ALTER_INDEXES, "PG index trên orders sai")

    def tc_009() -> None:
        sq_sql, pg_sql = _read_pair(PHASE4_MIGRATION)
        sq_alters = _parse_alter_add_columns(sq_sql).get("store_settings", {})
        pg_alters = _parse_alter_add_columns(pg_sql).get("store_settings", {})
        expected_names = {c[0] for c in EXPECTED_SETTINGS_ADDED_COLS}
        assert_eq(set(sq_alters.keys()), expected_names, "SQLite store_settings ALTER cột không khớp")
        assert_eq(set(pg_alters.keys()), expected_names, "PG store_settings ALTER cột không khớp")
        for cname, stype, ptype, default_val in EXPECTED_SETTINGS_ADDED_COLS:
            assert_eq(sq_alters[cname][0], stype, f"SQLite store_settings.{cname} sai kiểu")
            assert_eq(pg_alters[cname][0], ptype, f"PG store_settings.{cname} sai kiểu")
            assert_eq(
                _extract_default_value(sq_alters[cname][1]),
                default_val,
                f"SQLite store_settings.{cname} sai DEFAULT",
            )
            assert_eq(
                _extract_default_value(pg_alters[cname][1]),
                default_val,
                f"PG store_settings.{cname} sai DEFAULT",
            )
            assert_true("NOT NULL" in sq_alters[cname][1].upper(), f"SQLite store_settings.{cname} cần NOT NULL")
            assert_true("NOT NULL" in pg_alters[cname][1].upper(), f"PG store_settings.{cname} cần NOT NULL")

    def tc_010() -> None:
        sq_sql, pg_sql = _read_pair(PHASE4_MIGRATION)
        sq_idx = {i for i in _parse_indexes(sq_sql) if i[1] in EXPECTED_PHASE4_TABLES}
        pg_idx = {i for i in _parse_indexes(pg_sql) if i[1] in EXPECTED_PHASE4_TABLES}
        assert_eq(sq_idx, EXPECTED_TABLE_INDEXES, "SQLite 8 index Phase 4 sai")
        assert_eq(pg_idx, EXPECTED_TABLE_INDEXES, "PG 8 index Phase 4 sai")
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        for tbl, cols in BOOLEAN_COLUMNS.items():
            smap = {c[0]: (c[1], c[2].upper()) for c in sq_tables[tbl].columns}
            pmap = {c[0]: (c[1], c[2].upper()) for c in pg_tables[tbl].columns}
            for cname in cols:
                assert_eq(smap[cname][0], "INTEGER", f"SQLite {tbl}.{cname} phải là INTEGER")
                assert_true("IN (0, 1)" in smap[cname][1], f"SQLite {tbl}.{cname} phải CHECK IN (0, 1)")
                assert_eq(pmap[cname][0], "BOOLEAN", f"PG {tbl}.{cname} phải là BOOLEAN")
                assert_true("DEFAULT TRUE" in pmap[cname][1], f"PG {tbl}.{cname} phải DEFAULT TRUE")
        forbidden_kw = ("DROP TABLE", "DROP COLUMN", "TRUNCATE", "DELETE FROM")
        for label, sql in (("sqlite", sq_sql), ("postgres", pg_sql)):
            cleaned = _strip_comments(sql).upper()
            for kw in forbidden_kw:
                assert_true(kw not in cleaned, f"{PHASE4_MIGRATION} ({label}) không được chứa '{kw}'")
            # Only orders and store_settings are allowed to be altered
            altered = {
                m.group(1).lower()
                for m in re.finditer(r"ALTER\s+TABLE\s+([a-zA-Z_][a-zA-Z0-9_]*)", cleaned)
            }
            assert_eq(
                altered,
                {"orders", "store_settings"},
                f"{PHASE4_MIGRATION} ({label}) chỉ được ALTER TABLE orders và store_settings",
            )

    runner.run("TC-P4-001", group, "Đồng bộ >= 6 file migration & giữ nguyên 5 migration cũ", tc_001)
    runner.run("TC-P4-002", group, "Đủ 3 bảng mới Phase 4 theo đúng thứ tự", tc_002)
    runner.run("TC-P4-003", group, "Parity cột, TIMESTAMPTZ & INTEGER thường (visit/usage)", tc_003)
    runner.run("TC-P4-004", group, "Tiền & điểm INTEGER↔BIGINT trên 3 bảng mới Phase 4", tc_004)
    runner.run("TC-P4-005", group, "Parity PRIMARY KEY & UNIQUE (phone, code)", tc_005)
    runner.run("TC-P4-006", group, "Parity CHECK constraints & points_delta cho phép âm", tc_006)
    runner.run("TC-P4-007", group, "Parity FOREIGN KEY trên 3 bảng mới (RESTRICT/SET NULL)", tc_007)
    runner.run("TC-P4-008", group, "Mở rộng 7 cột & 2 index trên orders (backward-compatible)", tc_008)
    runner.run("TC-P4-009", group, "Mở rộng 4 cột loyalty_* trên store_settings đúng default", tc_009)
    runner.run("TC-P4-010", group, "Parity 8 index mới, boolean & an toàn DDL", tc_010)
