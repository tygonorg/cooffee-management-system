"""TC-P0-088..092: Static migration parity checks (SQLite vs PostgreSQL)."""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path
from typing import Dict, List, Set, Tuple

from common import BACKEND_DIR, TestContext, TestRunner, assert_eq, assert_true


SQLITE_DIR = BACKEND_DIR / "migrations" / "sqlite"
POSTGRES_DIR = BACKEND_DIR / "migrations" / "postgres"
PHASE0_MIGRATION = "20261227000001_phase0_foundation.sql"
INIT_MIGRATION = "20260101000001_init.sql"

EXPECTED_TABLES = ["users", "store_settings", "audit_logs"]
EXPECTED_INDEXES = {
    ("idx_users_role", "users", "role"),
    ("idx_users_is_active", "users", "is_active"),
    ("idx_users_created_at", "users", "created_at desc"),
    ("idx_audit_logs_created_at", "audit_logs", "created_at desc"),
    ("idx_audit_logs_user_id", "audit_logs", "user_id"),
    ("idx_audit_logs_action", "audit_logs", "action"),
    ("idx_audit_logs_entity_type", "audit_logs", "entity_type"),
}

# Allowed (sqlite_type, postgres_type) mappings per column or general rule
COMPATIBLE_TYPES: Set[Tuple[str, str]] = {
    ("TEXT", "TEXT"),
    ("INTEGER", "INTEGER"),
    ("REAL", "DOUBLE PRECISION"),
    ("INTEGER", "BOOLEAN"),
    ("TEXT", "TIMESTAMPTZ"),
}


@dataclass
class ParsedTable:
    name: str
    columns: List[Tuple[str, str, str]]  # (col_name, sql_type, rest_clause)


def _strip_comments(sql: str) -> str:
    return "\n".join(line for line in sql.splitlines() if not line.lstrip().startswith("--"))


def _normalize_ws(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip()


def _parse_tables(sql: str) -> Dict[str, ParsedTable]:
    cleaned = _strip_comments(sql)
    tables: Dict[str, ParsedTable] = {}
    pattern = re.compile(
        r"CREATE\s+TABLE\s+IF\s+NOT\s+EXISTS\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\((.*?)\)\s*;",
        re.IGNORECASE | re.DOTALL,
    )
    for match in pattern.finditer(cleaned):
        table_name = match.group(1).lower()
        body = match.group(2)
        cols: List[Tuple[str, str, str]] = []
        for raw_line in _split_top_level_commas(body):
            line = _normalize_ws(raw_line)
            if not line:
                continue
            tokens = line.split(" ", 2)
            col_name = tokens[0].lower()
            if len(tokens) < 2:
                raise AssertionError(f"Không parse được định nghĩa cột '{line}' trong bảng '{table_name}'")
            # Handle multi-word PostgreSQL type DOUBLE PRECISION
            upper_rest = " ".join(tokens[1:]).upper()
            if upper_rest.startswith("DOUBLE PRECISION"):
                sql_type = "DOUBLE PRECISION"
                rest = line[len(col_name) :].strip()[len("DOUBLE PRECISION") :].strip()
            else:
                sql_type = tokens[1].upper()
                rest = tokens[2].strip() if len(tokens) > 2 else ""
            cols.append((col_name, sql_type, rest))
        tables[table_name] = ParsedTable(name=table_name, columns=cols)
    return tables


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


def _parse_indexes(sql: str) -> Set[Tuple[str, str, str]]:
    cleaned = _strip_comments(sql)
    pattern = re.compile(
        r"CREATE\s+INDEX\s+IF\s+NOT\s+EXISTS\s+([a-zA-Z_][a-zA-Z0-9_]*)\s+ON\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\(([^)]+)\)",
        re.IGNORECASE,
    )
    indexes: Set[Tuple[str, str, str]] = set()
    for match in pattern.finditer(cleaned):
        indexes.add(
            (
                match.group(1).lower(),
                match.group(2).lower(),
                _normalize_ws(match.group(3)).lower(),
            )
        )
    return indexes


def _parse_drops(sql: str) -> Set[str]:
    cleaned = _strip_comments(sql)
    pattern = re.compile(
        r"DROP\s+TABLE\s+IF\s+EXISTS\s+([a-zA-Z_][a-zA-Z0-9_]*)",
        re.IGNORECASE,
    )
    return {m.group(1).lower() for m in pattern.finditer(cleaned)}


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

    def tc_088() -> None:
        sqlite_files = sorted(p.name for p in SQLITE_DIR.glob("*.sql"))
        pg_files = sorted(p.name for p in POSTGRES_DIR.glob("*.sql"))
        assert_true(len(sqlite_files) >= 2, f"Mong đợi ≥ 2 file migration, thấy {sqlite_files}")
        assert_eq(sqlite_files, pg_files, "Danh sách file migration SQLite vs Postgres khác nhau")
        assert_true(INIT_MIGRATION in sqlite_files, f"Thiếu migration gốc {INIT_MIGRATION}")
        assert_true(PHASE0_MIGRATION in sqlite_files, f"Thiếu migration Phase 0 {PHASE0_MIGRATION}")

        s_init, p_init = _read_pair(INIT_MIGRATION)
        s_tables, p_tables = _parse_tables(s_init), _parse_tables(p_init)
        assert_eq(list(s_tables.keys()), ["items"], "init.sql SQLite phải giữ nguyên bảng items")
        assert_eq(list(p_tables.keys()), ["items"], "init.sql Postgres phải giữ nguyên bảng items")
        assert_eq(
            [c[0] for c in s_tables["items"].columns],
            [c[0] for c in p_tables["items"].columns],
            "Danh sách cột items giữa SQLite và Postgres lệch nhau",
        )

    def tc_089() -> None:
        s_sql, p_sql = _read_pair(PHASE0_MIGRATION)
        assert_true("items" in _parse_drops(s_sql), "SQLite migration thiếu DROP TABLE IF EXISTS items")
        assert_true("items" in _parse_drops(p_sql), "Postgres migration thiếu DROP TABLE IF EXISTS items")

        s_tables = _parse_tables(s_sql)
        p_tables = _parse_tables(p_sql)
        assert_eq(list(s_tables.keys()), EXPECTED_TABLES, "Bảng Phase 0 SQLite không khớp")
        assert_eq(list(p_tables.keys()), EXPECTED_TABLES, "Bảng Phase 0 Postgres không khớp")

    def tc_090() -> None:
        s_sql, p_sql = _read_pair(PHASE0_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        for tbl_name in EXPECTED_TABLES:
            s_cols = s_tables[tbl_name].columns
            p_cols = p_tables[tbl_name].columns
            assert_eq(
                [c[0] for c in s_cols],
                [c[0] for c in p_cols],
                f"Tên/thứ tự cột bảng '{tbl_name}' khác nhau giữa SQLite và Postgres",
            )
            for (sc_name, sc_type, sc_rest), (_pc_name, pc_type, _pc_rest) in zip(s_cols, p_cols):
                assert_true(
                    (sc_type, pc_type) in COMPATIBLE_TYPES,
                    f"Kiểu cột không tương thích ở {tbl_name}.{sc_name}: SQLite={sc_type}, Postgres={pc_type}",
                )
                if pc_type == "BOOLEAN":
                    assert_true(
                        "IN (0, 1)" in _normalize_ws(sc_rest).upper(),
                        f"Cột BOOLEAN '{tbl_name}.{sc_name}' ở SQLite nên có CHECK IN (0, 1)",
                    )

    def tc_091() -> None:
        s_sql, p_sql = _read_pair(PHASE0_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)

        for driver, tables in (("sqlite", s_tables), ("postgres", p_tables)):
            users = _col_map(tables["users"])
            settings = _col_map(tables["store_settings"])
            audit = _col_map(tables["audit_logs"])

            assert_true("PRIMARY KEY" in users["id"][1].upper(), f"{driver}: users.id thiếu PRIMARY KEY")
            assert_true("UNIQUE" in users["username"][1].upper(), f"{driver}: users.username thiếu UNIQUE")
            role_clause = _normalize_ws(users["role"][1]).lower()
            for role in ("'admin'", "'manager'", "'cashier'", "'barista'"):
                assert_true(role in role_clause, f"{driver}: CHECK users.role thiếu {role}")

            settings_id_clause = _normalize_ws(settings["id"][1]).lower()
            assert_true("primary key" in settings_id_clause, f"{driver}: store_settings.id thiếu PRIMARY KEY")
            assert_true("id = 1" in settings_id_clause, f"{driver}: store_settings.id thiếu CHECK (id = 1)")

            vat_clause = _normalize_ws(settings["vat_percent"][1]).lower()
            assert_true(
                "vat_percent >= 0 and vat_percent <= 100" in vat_clause,
                f"{driver}: thiếu CHECK vat_percent 0..100",
            )
            paper_clause = _normalize_ws(settings["receipt_paper_width"][1]).lower()
            assert_true(
                "'80mm'" in paper_clause and "'58mm'" in paper_clause,
                f"{driver}: thiếu CHECK receipt_paper_width ('80mm', '58mm')",
            )

            fk_clause = _normalize_ws(audit["user_id"][1]).lower()
            assert_true(
                "references users (id) on delete set null" in fk_clause,
                f"{driver}: audit_logs.user_id thiếu REFERENCES users (id) ON DELETE SET NULL",
            )

    def tc_092() -> None:
        s_sql, p_sql = _read_pair(PHASE0_MIGRATION)
        s_idx = _parse_indexes(s_sql)
        p_idx = _parse_indexes(p_sql)
        assert_eq(s_idx, p_idx, "Tập chỉ mục SQLite vs Postgres khác nhau")
        assert_eq(s_idx, EXPECTED_INDEXES, "Tập chỉ mục Phase 0 khác kỳ vọng")

    runner.run("TC-P0-088", group, "Đồng bộ danh sách file migration & giữ nguyên init.sql", tc_088)
    runner.run("TC-P0-089", group, "DROP TABLE items & tạo đủ 3 bảng nền tảng ở cả 2 driver", tc_089)
    runner.run("TC-P0-090", group, "Parity tên cột, thứ tự & kiểu dữ liệu tương thích", tc_090)
    runner.run("TC-P0-091", group, "Parity ràng buộc PK, UNIQUE, CHECK & FK ON DELETE SET NULL", tc_091)
    runner.run("TC-P0-092", group, "Parity đầy đủ 7 chỉ mục trên users và audit_logs", tc_092)
