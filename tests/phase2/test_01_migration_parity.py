"""TC-P2-001..008: Static migration parity checks for Phase 2 (SQLite vs PostgreSQL)."""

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

EXPECTED_PHASE1_TABLES = [
    "categories",
    "products",
    "product_variants",
    "modifier_groups",
    "modifier_options",
    "product_modifier_groups",
    "zones",
    "cafe_tables",
    "orders",
    "order_items",
    "order_item_modifiers",
    "payments",
    "cash_ledger",
]

EXPECTED_PHASE2_TABLES = ["shifts", "cash_movements"]

# Money columns MUST be INTEGER (SQLite 64-bit) <-> BIGINT (PostgreSQL 64-bit)
MONEY_COLUMNS: Dict[str, Set[str]] = {
    "shifts": {
        "opening_float",
        "expected_cash",
        "actual_cash",
        "cash_variance",
        "cash_dropped_to_safe",
        "next_shift_float",
        "total_cash_sales",
        "total_cash_refunds",
        "total_bank_transfer",
        "total_card_sales",
        "total_ewallet_sales",
        "total_cash_in",
        "total_cash_out",
        "total_cash_drop",
    },
    "cash_movements": {"amount"},
}

TIMESTAMP_COLUMNS: Dict[str, Set[str]] = {
    "shifts": {"opened_at", "closed_at", "handover_verified_at"},
    "cash_movements": {"created_at"},
}

EXPECTED_REGULAR_INDEXES: Set[Tuple[str, str, str]] = {
    ("idx_shifts_status", "shifts", "status"),
    ("idx_shifts_opened_at", "shifts", "opened_at desc"),
    ("idx_shifts_opened_by", "shifts", "opened_by"),
    ("idx_cash_movements_shift_id", "cash_movements", "shift_id"),
    ("idx_cash_movements_type", "cash_movements", "movement_type"),
    ("idx_cash_movements_created_at", "cash_movements", "created_at desc"),
    ("idx_order_items_kitchen_status", "order_items", "kitchen_status"),
    ("idx_order_items_kitchen_updated_at", "order_items", "kitchen_updated_at desc"),
    ("idx_payments_shift_id", "payments", "shift_id"),
    ("idx_cash_ledger_shift_id", "cash_ledger", "shift_id"),
}

EXPECTED_UNIQUE_INDEXES: Set[Tuple[str, str, str, str]] = {
    ("idx_shifts_single_open", "shifts", "status", "status = 'open'"),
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
            tokens = line.split(" ", 2)
            assert_true(len(tokens) >= 2, f"Không parse được cột '{line}' trong bảng '{table_name}'")
            col_name = tokens[0].lower()
            sql_type = tokens[1].upper()
            rest = tokens[2].strip() if len(tokens) > 2 else ""
            cols.append((col_name, sql_type, rest))
        tables[table_name] = ParsedTable(name=table_name, columns=cols, table_constraints=constraints)
    return tables


def _parse_regular_indexes(sql: str) -> Set[Tuple[str, str, str]]:
    cleaned = _strip_comments(sql)
    pattern = re.compile(
        r"CREATE\s+INDEX\s+IF\s+NOT\s+EXISTS\s+([a-zA-Z_][a-zA-Z0-9_]*)\s+ON\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\(([^)]+)\)",
        re.IGNORECASE,
    )
    return {
        (m.group(1).lower(), m.group(2).lower(), _normalize_ws(m.group(3)).lower())
        for m in pattern.finditer(cleaned)
    }


def _parse_unique_indexes(sql: str) -> Set[Tuple[str, str, str, str]]:
    cleaned = _strip_comments(sql)
    pattern = re.compile(
        r"CREATE\s+UNIQUE\s+INDEX\s+IF\s+NOT\s+EXISTS\s+([a-zA-Z_][a-zA-Z0-9_]*)\s+ON\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\(([^)]+)\)\s*(?:WHERE\s+([^;]+))?;",
        re.IGNORECASE,
    )
    return {
        (
            m.group(1).lower(),
            m.group(2).lower(),
            _normalize_ws(m.group(3)).lower(),
            _normalize_ws(m.group(4) or "").lower(),
        )
        for m in pattern.finditer(cleaned)
    }


def _parse_alter_add_column(sql: str) -> List[Tuple[str, str, str]]:
    cleaned = _strip_comments(sql)
    pattern = re.compile(
        r"ALTER\s+TABLE\s+([a-zA-Z_][a-zA-Z0-9_]*)\s+ADD\s+COLUMN\s+(?:IF\s+NOT\s+EXISTS\s+)?([a-zA-Z_][a-zA-Z0-9_]*)\s+([a-zA-Z0-9_]+)\s*;",
        re.IGNORECASE,
    )
    return [(m.group(1).lower(), m.group(2).lower(), m.group(3).upper()) for m in pattern.finditer(cleaned)]


def _read_pair(filename: str) -> Tuple[str, str]:
    sqlite_path = SQLITE_DIR / filename
    pg_path = POSTGRES_DIR / filename
    assert_true(sqlite_path.is_file(), f"Thiếu file migration SQLite: {sqlite_path}")
    assert_true(pg_path.is_file(), f"Thiếu file migration Postgres: {pg_path}")
    return sqlite_path.read_text(encoding="utf-8"), pg_path.read_text(encoding="utf-8")


def _col_map(table: ParsedTable) -> Dict[str, Tuple[str, str]]:
    return {name: (sql_type, rest) for name, sql_type, rest in table.columns}


def run(runner: TestRunner, _ctx: TestContext) -> None:
    group = "Migration Parity"

    def tc_001() -> None:
        sqlite_files = sorted(p.name for p in SQLITE_DIR.glob("*.sql"))
        pg_files = sorted(p.name for p in POSTGRES_DIR.glob("*.sql"))
        assert_eq(sqlite_files, pg_files, "Danh sách file migration SQLite vs Postgres khác nhau")
        for expected in (INIT_MIGRATION, PHASE0_MIGRATION, PHASE1_MIGRATION, PHASE2_MIGRATION):
            assert_true(expected in sqlite_files, f"Thiếu file migration bắt buộc {expected}")
        assert_true(len(sqlite_files) >= 4, "Phase 2 trở đi cần ít nhất 4 file migration")

        s_init, p_init = _read_pair(INIT_MIGRATION)
        assert_eq(list(_parse_tables(s_init).keys()), ["items"], "init.sql SQLite bị thay đổi")
        assert_eq(list(_parse_tables(p_init).keys()), ["items"], "init.sql Postgres bị thay đổi")

        s_p0, p_p0 = _read_pair(PHASE0_MIGRATION)
        assert_eq(list(_parse_tables(s_p0).keys()), ["users", "store_settings", "audit_logs"])
        assert_eq(list(_parse_tables(p_p0).keys()), ["users", "store_settings", "audit_logs"])

        s_p1, p_p1 = _read_pair(PHASE1_MIGRATION)
        assert_eq(list(_parse_tables(s_p1).keys()), EXPECTED_PHASE1_TABLES, "phase1 SQLite bị thay đổi")
        assert_eq(list(_parse_tables(p_p1).keys()), EXPECTED_PHASE1_TABLES, "phase1 Postgres bị thay đổi")

    def tc_002() -> None:
        s_sql, p_sql = _read_pair(PHASE2_MIGRATION)
        assert_eq(list(_parse_tables(s_sql).keys()), EXPECTED_PHASE2_TABLES, "Bảng Phase 2 SQLite không khớp")
        assert_eq(list(_parse_tables(p_sql).keys()), EXPECTED_PHASE2_TABLES, "Bảng Phase 2 Postgres không khớp")

    def tc_003() -> None:
        s_sql, p_sql = _read_pair(PHASE2_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        for tbl_name in EXPECTED_PHASE2_TABLES:
            s_cols = s_tables[tbl_name].columns
            p_cols = p_tables[tbl_name].columns
            assert_eq(
                [c[0] for c in s_cols],
                [c[0] for c in p_cols],
                f"Tên/thứ tự cột bảng '{tbl_name}' khác nhau",
            )
            for (sc_name, sc_type, _sc_rest), (_pc_name, pc_type, _pc_rest) in zip(s_cols, p_cols):
                assert_true(
                    (sc_type, pc_type) in COMPATIBLE_TYPES,
                    f"Kiểu không tương thích ở {tbl_name}.{sc_name}: SQLite={sc_type}, PG={pc_type}",
                )
                if sc_name in MONEY_COLUMNS.get(tbl_name, set()):
                    assert_eq(sc_type, "INTEGER", f"{tbl_name}.{sc_name} SQLite phải là INTEGER")
                    assert_eq(pc_type, "BIGINT", f"{tbl_name}.{sc_name} Postgres phải là BIGINT")
                if sc_name in TIMESTAMP_COLUMNS.get(tbl_name, set()):
                    assert_eq(sc_type, "TEXT", f"{tbl_name}.{sc_name} SQLite phải là TEXT")
                    assert_eq(pc_type, "TIMESTAMPTZ", f"{tbl_name}.{sc_name} Postgres phải là TIMESTAMPTZ")
        assert_eq(
            _col_map(s_tables["shifts"])["total_orders_count"][0],
            "INTEGER",
            "shifts.total_orders_count SQLite phải là INTEGER",
        )
        assert_eq(
            _col_map(p_tables["shifts"])["total_orders_count"][0],
            "INTEGER",
            "shifts.total_orders_count Postgres phải là INTEGER",
        )

    def tc_004() -> None:
        s_sql, p_sql = _read_pair(PHASE2_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        for driver, tables in (("sqlite", s_tables), ("postgres", p_tables)):
            for tbl_name in EXPECTED_PHASE2_TABLES:
                cols = _col_map(tables[tbl_name])
                assert_true(
                    "PRIMARY KEY" in cols["id"][1].upper(),
                    f"{driver}: {tbl_name}.id thiếu PRIMARY KEY",
                )
            shift_code_clause = _col_map(tables["shifts"])["shift_code"][1].upper()
            assert_true(
                "UNIQUE" in shift_code_clause,
                f"{driver}: shifts.shift_code thiếu UNIQUE",
            )

    def tc_005() -> None:
        s_sql, p_sql = _read_pair(PHASE2_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        checks = [
            ("shifts", "status", "status in ('open', 'closed')"),
            ("shifts", "opening_float", "opening_float >= 0"),
            ("shifts", "cash_dropped_to_safe", "cash_dropped_to_safe >= 0"),
            ("shifts", "next_shift_float", "next_shift_float >= 0"),
            ("cash_movements", "movement_type", "movement_type in ('cash_in', 'cash_out', 'cash_drop')"),
            ("cash_movements", "amount", "amount > 0"),
        ]
        for driver, tables in (("sqlite", s_tables), ("postgres", p_tables)):
            for tbl, col, needle in checks:
                clause = _normalize_ws(_col_map(tables[tbl])[col][1]).lower()
                assert_true(needle in clause, f"{driver}: {tbl}.{col} thiếu CHECK '{needle}' (got: {clause})")

    def tc_006() -> None:
        s_sql, p_sql = _read_pair(PHASE2_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        fks = [
            ("shifts", "opened_by", "references users (id) on delete restrict"),
            ("shifts", "previous_shift_id", "references shifts (id) on delete set null"),
            ("shifts", "closed_by", "references users (id) on delete set null"),
            ("shifts", "handover_to_user_id", "references users (id) on delete set null"),
            ("cash_movements", "shift_id", "references shifts (id) on delete restrict"),
            ("cash_movements", "created_by", "references users (id) on delete restrict"),
            ("cash_movements", "approved_by", "references users (id) on delete set null"),
        ]
        for driver, tables in (("sqlite", s_tables), ("postgres", p_tables)):
            for tbl, col, needle in fks:
                clause = _normalize_ws(_col_map(tables[tbl])[col][1]).lower()
                assert_true(needle in clause, f"{driver}: {tbl}.{col} thiếu FK '{needle}' (got: {clause})")

    def tc_007() -> None:
        s_sql, p_sql = _read_pair(PHASE2_MIGRATION)
        s_alters = _parse_alter_add_column(s_sql)
        p_alters = _parse_alter_add_column(p_sql)
        assert_eq(s_alters, [("order_items", "kitchen_updated_at", "TEXT")], "ALTER TABLE SQLite khác kỳ vọng")
        assert_eq(
            p_alters,
            [("order_items", "kitchen_updated_at", "TIMESTAMPTZ")],
            "ALTER TABLE Postgres khác kỳ vọng",
        )
        assert_true(
            "IF NOT EXISTS kitchen_updated_at" in p_sql.upper().replace("  ", " ").replace("if not exists", "IF NOT EXISTS")
            or "add column if not exists kitchen_updated_at" in _normalize_ws(p_sql).lower(),
            "Postgres migration nên có ADD COLUMN IF NOT EXISTS kitchen_updated_at",
        )

    def tc_008() -> None:
        s_sql, p_sql = _read_pair(PHASE2_MIGRATION)
        s_idx = _parse_regular_indexes(s_sql)
        p_idx = _parse_regular_indexes(p_sql)
        assert_eq(s_idx, p_idx, "Tập chỉ mục thường Phase 2 SQLite vs Postgres khác nhau")
        assert_eq(s_idx, EXPECTED_REGULAR_INDEXES, "Tập 10 chỉ mục thường Phase 2 khác kỳ vọng")

        s_uidx = _parse_unique_indexes(s_sql)
        p_uidx = _parse_unique_indexes(p_sql)
        assert_eq(s_uidx, p_uidx, "Partial unique index Phase 2 SQLite vs Postgres khác nhau")
        assert_eq(s_uidx, EXPECTED_UNIQUE_INDEXES, "Partial unique index idx_shifts_single_open khác kỳ vọng")

    runner.run("TC-P2-001", group, "Đồng bộ 4 file migration & giữ nguyên init/phase0/phase1", tc_001)
    runner.run("TC-P2-002", group, "Đủ 2 bảng mới (shifts, cash_movements) theo đúng thứ tự", tc_002)
    runner.run("TC-P2-003", group, "Parity cột, kiểu tiền tệ INTEGER ↔ BIGINT & TIMESTAMPTZ", tc_003)
    runner.run("TC-P2-004", group, "Parity PRIMARY KEY & UNIQUE (shifts.shift_code)", tc_004)
    runner.run("TC-P2-005", group, "Parity ràng buộc CHECK trên shifts & cash_movements", tc_005)
    runner.run("TC-P2-006", group, "Parity ràng buộc FOREIGN KEY (RESTRICT / SET NULL)", tc_006)
    runner.run("TC-P2-007", group, "Parity ALTER TABLE order_items.kitchen_updated_at", tc_007)
    runner.run("TC-P2-008", group, "Parity 10 index thường & partial unique idx_shifts_single_open", tc_008)
