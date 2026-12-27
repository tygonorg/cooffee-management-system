"""TC-P5-001..010: Static migration parity checks for Phase 5 (SQLite vs PostgreSQL)."""

from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Dict, List, Set, Tuple

from common import BACKEND_DIR, TestContext, TestRunner, assert_eq, assert_true

SQLITE_DIR = BACKEND_DIR / "migrations" / "sqlite"
POSTGRES_DIR = BACKEND_DIR / "migrations" / "postgres"

INIT_MIGRATION = "20260101000001_init.sql"
PHASE0_MIGRATION = "20261227000001_phase0_foundation.sql"
PHASE1_MIGRATION = "20261227000002_phase1_pos_core.sql"
PHASE2_MIGRATION = "20261227000003_phase2_kds_shifts.sql"
PHASE3_MIGRATION = "20261227000004_phase3_inventory_suppliers.sql"
PHASE4_MIGRATION = "20261227000005_phase4_crm_loyalty_promotions.sql"
PHASE5_MIGRATION = "20261227000006_phase5_finance_hr_reports.sql"

REQUIRED_MIGRATIONS = {
    INIT_MIGRATION,
    PHASE0_MIGRATION,
    PHASE1_MIGRATION,
    PHASE2_MIGRATION,
    PHASE3_MIGRATION,
    PHASE4_MIGRATION,
    PHASE5_MIGRATION,
}

EXPECTED_PHASE4_TABLES = [
    "customers",
    "loyalty_transactions",
    "promotions",
]

EXPECTED_PHASE5_TABLES = [
    "fund_accounts",
    "financial_transactions",
    "expense_categories",
    "expenses",
    "staff_profiles",
    "work_schedules",
    "attendances",
]

# Monetary columns MUST be INTEGER (SQLite 64-bit) <-> BIGINT (PostgreSQL 64-bit)
BIGINT_COLUMNS: Dict[str, Set[str]] = {
    "fund_accounts": {"opening_balance", "current_balance"},
    "financial_transactions": {"amount", "balance_after"},
    "expenses": {"amount"},
    "staff_profiles": {"hourly_rate", "monthly_salary", "monthly_allowance"},
}

# Small counters / days / minutes matching Rust i32 MUST be INTEGER on both drivers
PLAIN_INTEGER_COLUMNS: Dict[str, Set[str]] = {
    "expense_categories": {"sort_order"},
    "expenses": {"recurrence_day", "amortize_months"},
    "staff_profiles": {"standard_hours_per_month"},
    "attendances": {"worked_minutes"},
}

TIMESTAMP_COLUMNS: Dict[str, Set[str]] = {
    "fund_accounts": {"created_at", "updated_at"},
    "financial_transactions": {"created_at"},
    "expense_categories": {"created_at"},
    "expenses": {"created_at", "updated_at"},
    "staff_profiles": {"updated_at"},
    "work_schedules": {"created_at"},
    "attendances": {"clock_in_at", "clock_out_at", "created_at", "updated_at"},
}

BOOLEAN_COLUMNS: Dict[str, Set[str]] = {
    "fund_accounts": {"is_active"},
    "expense_categories": {"is_active"},
    "expenses": {"is_recurring"},
}

EXPECTED_PKS: Dict[str, str] = {
    "fund_accounts": "id",
    "financial_transactions": "id",
    "expense_categories": "id",
    "expenses": "id",
    "staff_profiles": "user_id",
    "work_schedules": "id",
    "attendances": "id",
}

EXPECTED_UNIQUE_COLS: Set[Tuple[str, str]] = {
    ("fund_accounts", "code"),
    ("expense_categories", "code"),
    ("expenses", "expense_code"),
}

EXPECTED_FKS: Set[Tuple[str, str, str, str, str]] = {
    ("financial_transactions", "fund_account_id", "fund_accounts", "id", "restrict"),
    ("financial_transactions", "created_by", "users", "id", "set null"),
    ("expenses", "category_id", "expense_categories", "id", "restrict"),
    ("expenses", "fund_account_id", "fund_accounts", "id", "set null"),
    ("expenses", "created_by", "users", "id", "set null"),
    ("staff_profiles", "user_id", "users", "id", "cascade"),
    ("work_schedules", "user_id", "users", "id", "cascade"),
    ("work_schedules", "created_by", "users", "id", "set null"),
    ("attendances", "user_id", "users", "id", "cascade"),
}

EXPECTED_INDEXES: Set[Tuple[str, str, str]] = {
    ("idx_fund_accounts_type", "fund_accounts", "account_type"),
    ("idx_fund_accounts_is_active", "fund_accounts", "is_active"),
    ("idx_fin_tx_fund_account_id", "financial_transactions", "fund_account_id"),
    ("idx_fin_tx_tx_date", "financial_transactions", "tx_date"),
    ("idx_fin_tx_category", "financial_transactions", "category"),
    ("idx_fin_tx_tx_type", "financial_transactions", "tx_type"),
    ("idx_fin_tx_created_at", "financial_transactions", "created_at desc"),
    ("idx_expense_categories_cost_type", "expense_categories", "cost_type"),
    ("idx_expenses_category_id", "expenses", "category_id"),
    ("idx_expenses_cost_type", "expenses", "cost_type"),
    ("idx_expenses_expense_date", "expenses", "expense_date"),
    ("idx_expenses_fund_account_id", "expenses", "fund_account_id"),
    ("idx_work_schedules_user_id", "work_schedules", "user_id"),
    ("idx_work_schedules_work_date", "work_schedules", "work_date"),
    ("idx_attendances_user_id", "attendances", "user_id"),
    ("idx_attendances_work_date", "attendances", "work_date"),
    ("idx_attendances_clock_out_at", "attendances", "clock_out_at"),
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


def run(runner: TestRunner, ctx: TestContext) -> None:
    _ = ctx
    group = "Migration Parity"

    def tc_001() -> None:
        sq_files = sorted(p.name for p in SQLITE_DIR.glob("*.sql"))
        pg_files = sorted(p.name for p in POSTGRES_DIR.glob("*.sql"))
        assert_eq(sq_files, pg_files, "Danh sách file migration SQLite và PostgreSQL phải đồng nhất")
        assert_true(
            len(sq_files) >= 7,
            f"Cần >= 7 file migration (tương thích Phase 5+), hiện có {len(sq_files)}: {sq_files}",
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
        ):
            sq_prev, pg_prev = _read_pair(prev)
            assert_true(len(sq_prev.strip()) > 0 and len(pg_prev.strip()) > 0, f"{prev} rỗng")
        sq_p4, pg_p4 = _read_pair(PHASE4_MIGRATION)
        assert_eq(list(_parse_tables(sq_p4).keys()), EXPECTED_PHASE4_TABLES, "Bảng Phase 4 SQLite phải nguyên vẹn")
        assert_eq(list(_parse_tables(pg_p4).keys()), EXPECTED_PHASE4_TABLES, "Bảng Phase 4 PG phải nguyên vẹn")

    def tc_002() -> None:
        sq_sql, pg_sql = _read_pair(PHASE5_MIGRATION)
        sq_names = list(_parse_tables(sq_sql).keys())
        pg_names = list(_parse_tables(pg_sql).keys())
        assert_eq(sq_names, EXPECTED_PHASE5_TABLES, "Thứ tự 7 bảng mới Phase 5 SQLite sai")
        assert_eq(pg_names, EXPECTED_PHASE5_TABLES, "Thứ tự 7 bảng mới Phase 5 PostgreSQL sai")

    def tc_003() -> None:
        sq_sql, pg_sql = _read_pair(PHASE5_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        for tbl in EXPECTED_PHASE5_TABLES:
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
                if sc in PLAIN_INTEGER_COLUMNS.get(tbl, set()):
                    assert_eq((st, pt), ("INTEGER", "INTEGER"), f"{tbl}.{sc} phải INTEGER<->INTEGER")

    def tc_004() -> None:
        sq_sql, pg_sql = _read_pair(PHASE5_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        for tbl, cols in BIGINT_COLUMNS.items():
            sq_map = {c[0]: c[1] for c in sq_tables[tbl].columns}
            pg_map = {c[0]: c[1] for c in pg_tables[tbl].columns}
            for col in cols:
                assert_eq(sq_map.get(col), "INTEGER", f"SQLite {tbl}.{col} phải là INTEGER")
                assert_eq(pg_map.get(col), "BIGINT", f"PostgreSQL {tbl}.{col} phải là BIGINT")

    def tc_005() -> None:
        sq_sql, pg_sql = _read_pair(PHASE5_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        sq_uniques: Set[Tuple[str, str]] = set()
        pg_uniques: Set[Tuple[str, str]] = set()
        for tbl, expected_pk in EXPECTED_PKS.items():
            assert_eq(_extract_pk_col(sq_tables[tbl]), [expected_pk], f"SQLite PK sai cho {tbl}")
            assert_eq(_extract_pk_col(pg_tables[tbl]), [expected_pk], f"PG PK sai cho {tbl}")
            sq_uniques |= _extract_unique_cols(sq_tables[tbl])
            pg_uniques |= _extract_unique_cols(pg_tables[tbl])
        assert_eq(sq_uniques, EXPECTED_UNIQUE_COLS, "SQLite UNIQUE constraints sai")
        assert_eq(pg_uniques, EXPECTED_UNIQUE_COLS, "PG UNIQUE constraints sai")

    def tc_006() -> None:
        sq_sql, pg_sql = _read_pair(PHASE5_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        total_checks = 0
        for tbl in EXPECTED_PHASE5_TABLES:
            sq_checks = _extract_checks(sq_tables[tbl], is_sqlite=True)
            pg_checks = _extract_checks(pg_tables[tbl], is_sqlite=False)
            assert_eq(sq_checks, pg_checks, f"CHECK constraints lệch trên bảng {tbl}")
            total_checks += len(sq_checks)
        assert_true(total_checks >= 16, f"Kỳ vọng >= 16 CHECK nghiệp vụ, thực tế {total_checks}")

        # Verify critical nested recurrence_day CHECK and 10 financial_transactions categories
        exp_checks = _extract_checks(sq_tables["expenses"], is_sqlite=True)
        assert_true(
            any(col == "recurrence_day" and "1" in expr and "28" in expr for col, expr in exp_checks),
            "expenses.recurrence_day thiếu CHECK 1..28",
        )
        ft_checks = _extract_checks(sq_tables["financial_transactions"], is_sqlite=True)
        cat_expr = next((expr for col, expr in ft_checks if col == "category"), "")
        for cat in (
            "pos_bank_sale",
            "pos_card_sale",
            "pos_ewallet_sale",
            "pos_refund",
            "shift_cash_drop",
            "supplier_payment",
            "operating_expense",
            "manual_in",
            "manual_out",
            "fund_transfer",
        ):
            assert_true(f"'{cat}'" in cat_expr, f"financial_transactions.category thiếu '{cat}'")

    def tc_007() -> None:
        sq_sql, pg_sql = _read_pair(PHASE5_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        sq_fks: Set[Tuple[str, str, str, str, str]] = set()
        pg_fks: Set[Tuple[str, str, str, str, str]] = set()
        for tbl in EXPECTED_PHASE5_TABLES:
            sq_fks |= _extract_fks(sq_tables[tbl])
            pg_fks |= _extract_fks(pg_tables[tbl])
        assert_eq(sq_fks, EXPECTED_FKS, "SQLite FOREIGN KEY không khớp kỳ vọng Phase 5")
        assert_eq(pg_fks, EXPECTED_FKS, "PostgreSQL FOREIGN KEY không khớp kỳ vọng Phase 5")

    def tc_008() -> None:
        sq_sql, pg_sql = _read_pair(PHASE5_MIGRATION)
        sq_idx = _parse_indexes(sq_sql)
        pg_idx = _parse_indexes(pg_sql)
        assert_eq(sq_idx, EXPECTED_INDEXES, "SQLite CREATE INDEX Phase 5 không khớp kỳ vọng")
        assert_eq(pg_idx, EXPECTED_INDEXES, "PG CREATE INDEX Phase 5 không khớp kỳ vọng")

    def tc_009() -> None:
        sq_sql, pg_sql = _read_pair(PHASE5_MIGRATION)
        sq_tables = _parse_tables(sq_sql)
        pg_tables = _parse_tables(pg_sql)
        for tbl, bool_cols in BOOLEAN_COLUMNS.items():
            sq_map = {c[0]: (c[1], c[2]) for c in sq_tables[tbl].columns}
            pg_map = {c[0]: (c[1], c[2]) for c in pg_tables[tbl].columns}
            for col in bool_cols:
                st, sr = sq_map[col]
                pt, pr = pg_map[col]
                assert_eq(st, "INTEGER", f"SQLite boolean {tbl}.{col} phải INTEGER")
                assert_eq(pt, "BOOLEAN", f"PG boolean {tbl}.{col} phải BOOLEAN")
                assert_true("IN (0, 1)" in sr.upper(), f"SQLite {tbl}.{col} thiếu CHECK IN (0, 1)")
                assert_true(
                    ("DEFAULT 1" in sr.upper() and "DEFAULT TRUE" in pr.upper())
                    or ("DEFAULT 0" in sr.upper() and "DEFAULT FALSE" in pr.upper()),
                    f"Default boolean lệch cho {tbl}.{col}: {sr!r} vs {pr!r}",
                )

    def tc_010() -> None:
        sq_sql, pg_sql = _read_pair(PHASE5_MIGRATION)
        for label, sql in (("SQLite", sq_sql), ("PostgreSQL", pg_sql)):
            cleaned = _strip_comments(sql).upper()
            for forbidden in ("DROP TABLE", "DROP COLUMN", "TRUNCATE", "DELETE FROM", "ALTER TABLE"):
                assert_true(
                    forbidden not in cleaned,
                    f"{label} migration Phase 5 không được chứa '{forbidden}'",
                )

    runner.run("TC-P5-001", group, "Đồng bộ >= 7 file migration & giữ nguyên 6 migration cũ", tc_001)
    runner.run("TC-P5-002", group, "Đủ 7 bảng mới Phase 5 theo đúng thứ tự", tc_002)
    runner.run("TC-P5-003", group, "Parity cột, NOT NULL, TIMESTAMPTZ & INTEGER i32", tc_003)
    runner.run("TC-P5-004", group, "Tiền tệ INTEGER<->BIGINT trên toàn bộ bảng tài chính/lương", tc_004)
    runner.run("TC-P5-005", group, "Parity PRIMARY KEY (gồm staff_profiles.user_id) & UNIQUE", tc_005)
    runner.run("TC-P5-006", group, "Parity CHECK constraints (gồm nested recurrence_day & 10 category)", tc_006)
    runner.run("TC-P5-007", group, "Parity FOREIGN KEY (RESTRICT / SET NULL / CASCADE)", tc_007)
    runner.run("TC-P5-008", group, "Parity 17 CREATE INDEX Phase 5", tc_008)
    runner.run("TC-P5-009", group, "Parity cột BOOLEAN (INTEGER IN (0,1) <-> BOOLEAN)", tc_009)
    runner.run("TC-P5-010", group, "An toàn DDL (không DROP/TRUNCATE/DELETE/ALTER)", tc_010)
