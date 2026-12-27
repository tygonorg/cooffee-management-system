"""TC-P1-001..006: Static migration parity checks for Phase 1 (SQLite vs PostgreSQL)."""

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

EXPECTED_TABLES = [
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

# Money columns MUST be INTEGER (SQLite 64-bit) <-> BIGINT (PostgreSQL 64-bit)
MONEY_COLUMNS: Dict[str, Set[str]] = {
    "products": {"base_price"},
    "product_variants": {"price_adjustment"},
    "modifier_options": {"price_adjustment"},
    "orders": {
        "subtotal",
        "discount_value",
        "discount_amount",
        "vat_amount",
        "total_amount",
    },
    "order_items": {"unit_price", "unit_cost_snapshot", "line_total"},
    "order_item_modifiers": {"price_adjustment"},
    "payments": {"amount", "cash_received", "change_given"},
    "cash_ledger": {
        "cash_due",
        "cash_received",
        "change_given",
        "net_cash_delta",
        "running_balance",
    },
}

EXPECTED_INDEXES: Set[Tuple[str, str, str]] = {
    ("idx_categories_sort_order", "categories", "sort_order, name"),
    ("idx_categories_is_active", "categories", "is_active"),
    ("idx_products_category_id", "products", "category_id"),
    ("idx_products_status", "products", "status"),
    ("idx_products_sort_order", "products", "sort_order, name"),
    ("idx_product_variants_product_id", "product_variants", "product_id"),
    ("idx_modifier_groups_sort_order", "modifier_groups", "sort_order, name"),
    ("idx_modifier_options_group_id", "modifier_options", "group_id"),
    ("idx_product_modifier_groups_group_id", "product_modifier_groups", "group_id"),
    ("idx_zones_sort_order", "zones", "sort_order, name"),
    ("idx_cafe_tables_zone_id", "cafe_tables", "zone_id"),
    ("idx_cafe_tables_status", "cafe_tables", "status"),
    ("idx_orders_status", "orders", "status"),
    ("idx_orders_table_id", "orders", "table_id"),
    ("idx_orders_channel", "orders", "channel"),
    ("idx_orders_created_at", "orders", "created_at desc"),
    ("idx_orders_paid_at", "orders", "paid_at desc"),
    ("idx_order_items_order_id", "order_items", "order_id"),
    ("idx_order_items_product_id", "order_items", "product_id"),
    ("idx_order_items_kitchen_status", "order_items", "kitchen_status"),
    ("idx_order_item_modifiers_order_item_id", "order_item_modifiers", "order_item_id"),
    ("idx_payments_order_id", "payments", "order_id"),
    ("idx_payments_method", "payments", "method"),
    ("idx_payments_paid_at", "payments", "paid_at desc"),
    ("idx_cash_ledger_created_at", "cash_ledger", "created_at desc"),
    ("idx_cash_ledger_order_id", "cash_ledger", "order_id"),
    ("idx_cash_ledger_invoice_number", "cash_ledger", "invoice_number"),
    ("idx_cash_ledger_entry_type", "cash_ledger", "entry_type"),
    ("idx_cash_ledger_cashier_id", "cash_ledger", "cashier_id"),
}

COMPATIBLE_TYPES: Set[Tuple[str, str]] = {
    ("TEXT", "TEXT"),
    ("INTEGER", "INTEGER"),
    ("INTEGER", "BIGINT"),
    ("INTEGER", "BOOLEAN"),
    ("TEXT", "TIMESTAMPTZ"),
    ("REAL", "DOUBLE PRECISION"),
}


@dataclass
class ParsedTable:
    name: str
    columns: List[Tuple[str, str, str]]  # (col_name, sql_type, rest_clause)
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
            rest_all = " ".join(tokens[1:]).upper()
            if rest_all.startswith("DOUBLE PRECISION"):
                sql_type = "DOUBLE PRECISION"
                rest = line[len(col_name) :].strip()[len("DOUBLE PRECISION") :].strip()
            else:
                sql_type = tokens[1].upper()
                rest = tokens[2].strip() if len(tokens) > 2 else ""
            cols.append((col_name, sql_type, rest))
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
        for expected in (INIT_MIGRATION, PHASE0_MIGRATION, PHASE1_MIGRATION):
            assert_true(expected in sqlite_files, f"Thiếu file migration bắt buộc {expected}")
        # Ensure legacy init and phase0 migrations remain untouched structurally
        s_init, p_init = _read_pair(INIT_MIGRATION)
        assert_eq(list(_parse_tables(s_init).keys()), ["items"], "init.sql SQLite bị sửa bảng items")
        assert_eq(list(_parse_tables(p_init).keys()), ["items"], "init.sql Postgres bị sửa bảng items")
        s_p0, p_p0 = _read_pair(PHASE0_MIGRATION)
        assert_eq(list(_parse_tables(s_p0).keys()), ["users", "store_settings", "audit_logs"])
        assert_eq(list(_parse_tables(p_p0).keys()), ["users", "store_settings", "audit_logs"])

    def tc_002() -> None:
        s_sql, p_sql = _read_pair(PHASE1_MIGRATION)
        s_tables = _parse_tables(s_sql)
        p_tables = _parse_tables(p_sql)
        assert_eq(list(s_tables.keys()), EXPECTED_TABLES, "13 bảng Phase 1 trên SQLite không khớp")
        assert_eq(list(p_tables.keys()), EXPECTED_TABLES, "13 bảng Phase 1 trên Postgres không khớp")

    def tc_003() -> None:
        s_sql, p_sql = _read_pair(PHASE1_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        for tbl_name in EXPECTED_TABLES:
            s_cols = s_tables[tbl_name].columns
            p_cols = p_tables[tbl_name].columns
            assert_eq(
                [c[0] for c in s_cols],
                [c[0] for c in p_cols],
                f"Tên/thứ tự cột bảng '{tbl_name}' khác nhau",
            )
            for (sc_name, sc_type, sc_rest), (_pc_name, pc_type, _pc_rest) in zip(s_cols, p_cols):
                assert_true(
                    (sc_type, pc_type) in COMPATIBLE_TYPES,
                    f"Kiểu không tương thích ở {tbl_name}.{sc_name}: SQLite={sc_type}, PG={pc_type}",
                )
                if sc_name in MONEY_COLUMNS.get(tbl_name, set()):
                    assert_eq(sc_type, "INTEGER", f"{tbl_name}.{sc_name} SQLite phải là INTEGER")
                    assert_eq(pc_type, "BIGINT", f"{tbl_name}.{sc_name} Postgres phải là BIGINT")
                if pc_type == "BOOLEAN":
                    assert_true(
                        "IN (0, 1)" in _normalize_ws(sc_rest).upper(),
                        f"SQLite boolean {tbl_name}.{sc_name} thiếu CHECK (IN (0, 1))",
                    )

    def tc_004() -> None:
        s_sql, p_sql = _read_pair(PHASE1_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        for driver, tables in (("sqlite", s_tables), ("postgres", p_tables)):
            for tbl_name in EXPECTED_TABLES:
                if tbl_name == "product_modifier_groups":
                    joined = " ".join(_normalize_ws(c).lower() for c in tables[tbl_name].table_constraints)
                    assert_true(
                        "primary key (product_id, group_id)" in joined,
                        f"{driver}: thiếu composite PK (product_id, group_id)",
                    )
                else:
                    cols = _col_map(tables[tbl_name])
                    assert_true(
                        "PRIMARY KEY" in cols["id"][1].upper(),
                        f"{driver}: {tbl_name}.id thiếu PRIMARY KEY",
                    )
            assert_true(
                "UNIQUE" in _col_map(tables["products"])["sku"][1].upper(),
                f"{driver}: products.sku thiếu UNIQUE",
            )
            assert_true(
                "UNIQUE" in _col_map(tables["orders"])["invoice_number"][1].upper(),
                f"{driver}: orders.invoice_number thiếu UNIQUE",
            )

    def tc_005() -> None:
        s_sql, p_sql = _read_pair(PHASE1_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        checks = [
            ("products", "base_price", "base_price >= 0"),
            ("products", "status", "'available', 'out_of_stock', 'inactive'"),
            ("modifier_groups", "selection_type", "'single', 'multiple'"),
            ("cafe_tables", "capacity", "capacity > 0"),
            ("cafe_tables", "status", "'available', 'occupied', 'reserved', 'waiting_payment'"),
            ("orders", "channel", "'dine_in', 'take_away', 'delivery'"),
            ("orders", "status", "'open', 'paid', 'cancelled', 'refunded'"),
            ("orders", "discount_type", "'none', 'percent', 'fixed'"),
            ("orders", "vat_percent", "vat_percent >= 0 and vat_percent <= 100"),
            ("order_items", "unit_cost_snapshot", "unit_cost_snapshot >= 0"),
            ("order_items", "quantity", "quantity > 0"),
            ("order_items", "kitchen_status", "'pending', 'preparing', 'ready', 'served'"),
            ("payments", "method", "'cash', 'bank_transfer', 'card', 'ewallet'"),
            ("payments", "amount", "amount > 0"),
            ("cash_ledger", "entry_type", "'sale_cash', 'refund_cash', 'adjustment'"),
        ]
        fks = [
            ("products", "category_id", "references categories (id) on delete restrict"),
            ("product_variants", "product_id", "references products (id) on delete cascade"),
            ("modifier_options", "group_id", "references modifier_groups (id) on delete cascade"),
            ("product_modifier_groups", "product_id", "references products (id) on delete cascade"),
            ("product_modifier_groups", "group_id", "references modifier_groups (id) on delete cascade"),
            ("cafe_tables", "zone_id", "references zones (id) on delete restrict"),
            ("orders", "table_id", "references cafe_tables (id) on delete set null"),
            ("orders", "created_by", "references users (id) on delete set null"),
            ("orders", "cancelled_by", "references users (id) on delete set null"),
            ("order_items", "order_id", "references orders (id) on delete cascade"),
            ("order_items", "product_id", "references products (id) on delete set null"),
            ("order_items", "variant_id", "references product_variants (id) on delete set null"),
            ("order_item_modifiers", "order_item_id", "references order_items (id) on delete cascade"),
            ("order_item_modifiers", "modifier_option_id", "references modifier_options (id) on delete set null"),
            ("payments", "order_id", "references orders (id) on delete restrict"),
            ("payments", "cashier_id", "references users (id) on delete set null"),
            ("cash_ledger", "order_id", "references orders (id) on delete restrict"),
            ("cash_ledger", "payment_id", "references payments (id) on delete set null"),
            ("cash_ledger", "cashier_id", "references users (id) on delete set null"),
        ]
        for driver, tables in (("sqlite", s_tables), ("postgres", p_tables)):
            for tbl, col, needle in checks:
                clause = _normalize_ws(_col_map(tables[tbl])[col][1]).lower()
                assert_true(needle in clause, f"{driver}: {tbl}.{col} thiếu CHECK '{needle}' (got: {clause})")
            for tbl, col, needle in fks:
                clause = _normalize_ws(_col_map(tables[tbl])[col][1]).lower()
                assert_true(needle in clause, f"{driver}: {tbl}.{col} thiếu FK '{needle}' (got: {clause})")

    def tc_006() -> None:
        s_sql, p_sql = _read_pair(PHASE1_MIGRATION)
        s_idx = _parse_indexes(s_sql)
        p_idx = _parse_indexes(p_sql)
        assert_eq(s_idx, p_idx, "Tập chỉ mục Phase 1 SQLite vs Postgres khác nhau")
        assert_eq(s_idx, EXPECTED_INDEXES, "Tập 29 chỉ mục Phase 1 khác kỳ vọng")

    runner.run("TC-P1-001", group, "Đồng bộ file migration & giữ nguyên init/phase0", tc_001)
    runner.run("TC-P1-002", group, "Đủ 13 bảng Phase 1 theo đúng thứ tự trên cả 2 driver", tc_002)
    runner.run("TC-P1-003", group, "Parity cột & kiểu tiền tệ INTEGER ↔ BIGINT / BOOLEAN / TIMESTAMPTZ", tc_003)
    runner.run("TC-P1-004", group, "Parity PRIMARY KEY (gồm composite PK) & UNIQUE (sku, invoice_number)", tc_004)
    runner.run("TC-P1-005", group, "Parity ràng buộc CHECK & FOREIGN KEY (RESTRICT/CASCADE/SET NULL)", tc_005)
    runner.run("TC-P1-006", group, "Parity đầy đủ 29 chỉ mục trên 13 bảng Phase 1", tc_006)
