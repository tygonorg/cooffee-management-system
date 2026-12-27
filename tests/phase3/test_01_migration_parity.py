"""TC-P3-001..010: Static migration parity checks for Phase 3 (SQLite vs PostgreSQL)."""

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

# Money totals MUST be INTEGER (SQLite 64-bit) <-> BIGINT (PostgreSQL 64-bit)
MONEY_COLUMNS: Dict[str, Set[str]] = {
    "ingredients": {"last_purchase_price"},
    "supplier_ingredients": {"last_unit_price"},
    "purchase_orders": {"subtotal", "discount_amount", "vat_amount", "total_amount", "paid_amount"},
    "purchase_order_items": {"unit_price", "line_total"},
    "supplier_payments": {"amount"},
    "inventory_transactions": {"total_cost"},
    "stocktakes": {"total_variance_value"},
    "stocktake_items": {"variance_value"},
}

# Physical quantities & per-base-unit costs MUST be REAL (SQLite) <-> DOUBLE PRECISION (PostgreSQL)
FLOAT_COLUMNS: Dict[str, Set[str]] = {
    "ingredients": {"conversion_factor", "current_stock", "min_stock", "weighted_avg_cost"},
    "recipes": {"quantity_required"},
    "purchase_order_items": {
        "quantity_in_purchase_unit",
        "conversion_factor_snapshot",
        "base_quantity",
    },
    "inventory_transactions": {"quantity_delta", "stock_after", "unit_cost_at_tx"},
    "stocktake_items": {
        "theoretical_stock",
        "actual_stock",
        "variance_qty",
        "unit_cost_snapshot",
    },
}

TIMESTAMP_COLUMNS: Dict[str, Set[str]] = {
    "suppliers": {"created_at", "updated_at"},
    "ingredients": {"created_at", "updated_at"},
    "supplier_ingredients": {"updated_at"},
    "recipes": {"created_at", "updated_at"},
    "purchase_orders": {"received_at", "created_at", "updated_at"},
    "supplier_payments": {"paid_at"},
    "inventory_transactions": {"created_at"},
    "stocktakes": {"created_at"},
}

BOOLEAN_COLUMNS: Dict[str, Set[str]] = {
    "suppliers": {"is_active"},
    "ingredients": {"is_active"},
}

PLAIN_INTEGER_COLUMNS: Dict[str, Set[str]] = {
    "suppliers": {"payment_term_days"},
    "supplier_ingredients": {"lead_time_days"},
}

CALENDAR_DATE_COLUMNS: Dict[str, Set[str]] = {
    "purchase_orders": {"due_date"},
    "purchase_order_items": {"expiry_date"},
}

EXPECTED_REGULAR_INDEXES: Set[Tuple[str, str, str]] = {
    ("idx_suppliers_is_active", "suppliers", "is_active"),
    ("idx_suppliers_name", "suppliers", "name"),
    ("idx_ingredients_category", "ingredients", "category"),
    ("idx_ingredients_is_active", "ingredients", "is_active"),
    ("idx_ingredients_name", "ingredients", "name"),
    ("idx_supplier_ingredients_ingredient_id", "supplier_ingredients", "ingredient_id"),
    ("idx_recipes_product_id", "recipes", "product_id"),
    ("idx_recipes_ingredient_id", "recipes", "ingredient_id"),
    ("idx_purchase_orders_supplier_id", "purchase_orders", "supplier_id"),
    ("idx_purchase_orders_status", "purchase_orders", "status"),
    ("idx_purchase_orders_payment_status", "purchase_orders", "payment_status"),
    ("idx_purchase_orders_due_date", "purchase_orders", "due_date"),
    ("idx_purchase_orders_created_at", "purchase_orders", "created_at desc"),
    ("idx_po_items_po_id", "purchase_order_items", "purchase_order_id"),
    ("idx_po_items_ingredient_id", "purchase_order_items", "ingredient_id"),
    ("idx_po_items_expiry_date", "purchase_order_items", "expiry_date"),
    ("idx_supplier_payments_po_id", "supplier_payments", "purchase_order_id"),
    ("idx_supplier_payments_supplier_id", "supplier_payments", "supplier_id"),
    ("idx_supplier_payments_paid_at", "supplier_payments", "paid_at desc"),
    ("idx_inv_tx_ingredient_id", "inventory_transactions", "ingredient_id"),
    ("idx_inv_tx_tx_type", "inventory_transactions", "tx_type"),
    ("idx_inv_tx_reference", "inventory_transactions", "reference_type, reference_id"),
    ("idx_inv_tx_created_at", "inventory_transactions", "created_at desc"),
    ("idx_stocktakes_created_at", "stocktakes", "created_at desc"),
    ("idx_stocktake_items_stocktake_id", "stocktake_items", "stocktake_id"),
    ("idx_stocktake_items_ingredient_id", "stocktake_items", "ingredient_id"),
}

EXPECTED_UNIQUE_INDEXES: Set[Tuple[str, str, str, str]] = {
    (
        "idx_recipes_prod_var_ing",
        "recipes",
        "product_id, variant_id, ingredient_id",
        "variant_id is not null",
    ),
    (
        "idx_recipes_prod_default_ing",
        "recipes",
        "product_id, ingredient_id",
        "variant_id is null",
    ),
}

COMPATIBLE_TYPES: Set[Tuple[str, str]] = {
    ("TEXT", "TEXT"),
    ("INTEGER", "INTEGER"),
    ("INTEGER", "BIGINT"),
    ("INTEGER", "BOOLEAN"),
    ("REAL", "DOUBLE PRECISION"),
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
    upper = rest_all.upper()
    if upper.startswith("DOUBLE PRECISION"):
        sql_type = "DOUBLE PRECISION"
        rest = rest_all[len("DOUBLE PRECISION") :].strip()
    else:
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
        for expected in (
            INIT_MIGRATION,
            PHASE0_MIGRATION,
            PHASE1_MIGRATION,
            PHASE2_MIGRATION,
            PHASE3_MIGRATION,
        ):
            assert_true(expected in sqlite_files, f"Thiếu file migration bắt buộc {expected}")
        # Use >= 5 so Phase 4/5/6 migrations will not break this test
        assert_true(
            len(sqlite_files) >= 5,
            f"Phase 3 trở đi cần >= 5 file migration (thực tế: {len(sqlite_files)})",
        )

        s_init, p_init = _read_pair(INIT_MIGRATION)
        assert_eq(list(_parse_tables(s_init).keys()), ["items"], "init.sql SQLite bị thay đổi")
        assert_eq(list(_parse_tables(p_init).keys()), ["items"], "init.sql Postgres bị thay đổi")

        s_p0, p_p0 = _read_pair(PHASE0_MIGRATION)
        assert_eq(
            list(_parse_tables(s_p0).keys()),
            ["users", "store_settings", "audit_logs"],
            "phase0 SQLite bị thay đổi",
        )
        assert_eq(
            list(_parse_tables(p_p0).keys()),
            ["users", "store_settings", "audit_logs"],
            "phase0 Postgres bị thay đổi",
        )

        s_p1, p_p1 = _read_pair(PHASE1_MIGRATION)
        assert_eq(
            list(_parse_tables(s_p1).keys()),
            EXPECTED_PHASE1_TABLES,
            "phase1 SQLite bị thay đổi",
        )
        assert_eq(
            list(_parse_tables(p_p1).keys()),
            EXPECTED_PHASE1_TABLES,
            "phase1 Postgres bị thay đổi",
        )

        s_p2, p_p2 = _read_pair(PHASE2_MIGRATION)
        assert_eq(
            list(_parse_tables(s_p2).keys()),
            EXPECTED_PHASE2_TABLES,
            "phase2 SQLite bị thay đổi",
        )
        assert_eq(
            list(_parse_tables(p_p2).keys()),
            EXPECTED_PHASE2_TABLES,
            "phase2 Postgres bị thay đổi",
        )

    def tc_002() -> None:
        s_sql, p_sql = _read_pair(PHASE3_MIGRATION)
        assert_eq(
            list(_parse_tables(s_sql).keys()),
            EXPECTED_PHASE3_TABLES,
            "10 bảng Phase 3 SQLite không khớp thứ tự kỳ vọng",
        )
        assert_eq(
            list(_parse_tables(p_sql).keys()),
            EXPECTED_PHASE3_TABLES,
            "10 bảng Phase 3 Postgres không khớp thứ tự kỳ vọng",
        )

    def tc_003() -> None:
        s_sql, p_sql = _read_pair(PHASE3_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        for tbl_name in EXPECTED_PHASE3_TABLES:
            s_cols = s_tables[tbl_name].columns
            p_cols = p_tables[tbl_name].columns
            assert_eq(
                [c[0] for c in s_cols],
                [c[0] for c in p_cols],
                f"Tên/thứ tự cột bảng '{tbl_name}' khác nhau giữa SQLite & Postgres",
            )
            for (sc_name, sc_type, _sc_rest), (_pc_name, pc_type, _pc_rest) in zip(s_cols, p_cols):
                assert_true(
                    (sc_type, pc_type) in COMPATIBLE_TYPES,
                    f"Kiểu không tương thích ở {tbl_name}.{sc_name}: SQLite={sc_type}, PG={pc_type}",
                )
                if sc_name in TIMESTAMP_COLUMNS.get(tbl_name, set()):
                    assert_eq(sc_type, "TEXT", f"{tbl_name}.{sc_name} SQLite phải là TEXT")
                    assert_eq(pc_type, "TIMESTAMPTZ", f"{tbl_name}.{sc_name} PG phải là TIMESTAMPTZ")
                if sc_name in PLAIN_INTEGER_COLUMNS.get(tbl_name, set()):
                    assert_eq(sc_type, "INTEGER", f"{tbl_name}.{sc_name} SQLite phải là INTEGER")
                    assert_eq(pc_type, "INTEGER", f"{tbl_name}.{sc_name} PG phải là INTEGER")

    def tc_004() -> None:
        s_sql, p_sql = _read_pair(PHASE3_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        for tbl_name, cols in MONEY_COLUMNS.items():
            sm, pm = _col_map(s_tables[tbl_name]), _col_map(p_tables[tbl_name])
            for col in cols:
                assert_eq(sm[col][0], "INTEGER", f"SQLite tiền tổng {tbl_name}.{col} phải là INTEGER")
                assert_eq(pm[col][0], "BIGINT", f"PG tiền tổng {tbl_name}.{col} phải là BIGINT")
        for tbl_name, cols in FLOAT_COLUMNS.items():
            sm, pm = _col_map(s_tables[tbl_name]), _col_map(p_tables[tbl_name])
            for col in cols:
                assert_eq(sm[col][0], "REAL", f"SQLite định lượng/WAC {tbl_name}.{col} phải là REAL")
                assert_eq(
                    pm[col][0],
                    "DOUBLE PRECISION",
                    f"PG định lượng/WAC {tbl_name}.{col} phải là DOUBLE PRECISION",
                )

    def tc_005() -> None:
        s_sql, p_sql = _read_pair(PHASE3_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        single_pk_tables = [t for t in EXPECTED_PHASE3_TABLES if t != "supplier_ingredients"]
        uniques = [
            ("suppliers", "code"),
            ("ingredients", "sku"),
            ("purchase_orders", "po_number"),
            ("stocktakes", "stocktake_code"),
        ]
        for driver, tables in (("sqlite", s_tables), ("postgres", p_tables)):
            for tbl_name in single_pk_tables:
                cols = _col_map(tables[tbl_name])
                assert_true(
                    "PRIMARY KEY" in cols["id"][1].upper(),
                    f"{driver}: {tbl_name}.id thiếu PRIMARY KEY",
                )
            si_constraints = " ".join(tables["supplier_ingredients"].table_constraints).upper()
            assert_true(
                "PRIMARY KEY (SUPPLIER_ID, INGREDIENT_ID)" in _normalize_ws(si_constraints),
                f"{driver}: supplier_ingredients thiếu composite PK (supplier_id, ingredient_id)",
            )
            for tbl_name, col_name in uniques:
                clause = _col_map(tables[tbl_name])[col_name][1].upper()
                assert_true(
                    "UNIQUE" in clause,
                    f"{driver}: {tbl_name}.{col_name} thiếu UNIQUE",
                )

    def tc_006() -> None:
        s_sql, p_sql = _read_pair(PHASE3_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        checks = [
            ("suppliers", "payment_term_days", "payment_term_days >= 0"),
            ("ingredients", "conversion_factor", "conversion_factor > 0"),
            ("ingredients", "min_stock", "min_stock >= 0"),
            ("ingredients", "weighted_avg_cost", "weighted_avg_cost >= 0"),
            ("ingredients", "last_purchase_price", "last_purchase_price >= 0"),
            ("supplier_ingredients", "last_unit_price", "last_unit_price >= 0"),
            ("supplier_ingredients", "lead_time_days", "lead_time_days >= 0"),
            ("recipes", "quantity_required", "quantity_required > 0"),
            ("purchase_orders", "status", "status in ('draft', 'received', 'cancelled')"),
            ("purchase_orders", "payment_status", "payment_status in ('unpaid', 'partial', 'paid')"),
            ("purchase_orders", "subtotal", "subtotal >= 0"),
            ("purchase_orders", "discount_amount", "discount_amount >= 0"),
            ("purchase_orders", "vat_amount", "vat_amount >= 0"),
            ("purchase_orders", "total_amount", "total_amount >= 0"),
            ("purchase_orders", "paid_amount", "paid_amount >= 0"),
            ("purchase_order_items", "quantity_in_purchase_unit", "quantity_in_purchase_unit > 0"),
            ("purchase_order_items", "conversion_factor_snapshot", "conversion_factor_snapshot > 0"),
            ("purchase_order_items", "base_quantity", "base_quantity > 0"),
            ("purchase_order_items", "unit_price", "unit_price >= 0"),
            ("purchase_order_items", "line_total", "line_total >= 0"),
            ("supplier_payments", "amount", "amount > 0"),
            (
                "supplier_payments",
                "payment_method",
                "payment_method in ('cash', 'bank_transfer', 'card', 'ewallet')",
            ),
            (
                "supplier_payments",
                "fund_source",
                "fund_source in ('cash_drawer', 'main_cash', 'bank_account')",
            ),
            (
                "inventory_transactions",
                "tx_type",
                "tx_type in ('purchase_in', 'sale_deduct', 'refund_restore', 'waste_out', 'stocktake_adjust', 'manual_adjust')",
            ),
            (
                "inventory_transactions",
                "reference_type",
                "reference_type in ('purchase_order', 'order', 'stocktake', 'waste', 'manual')",
            ),
            ("stocktakes", "status", "status in ('completed')"),
        ]
        for driver, tables in (("sqlite", s_tables), ("postgres", p_tables)):
            for tbl, col, needle in checks:
                clause = _normalize_check_clause(_col_map(tables[tbl])[col][1])
                assert_true(
                    needle in clause,
                    f"{driver}: {tbl}.{col} thiếu CHECK '{needle}' (got: {clause})",
                )
            # current_stock must NOT have >= 0 check because negative theoretical stock is allowed
            cs_clause = _normalize_ws(_col_map(tables["ingredients"])["current_stock"][1]).lower()
            assert_true(
                "check" not in cs_clause,
                f"{driver}: ingredients.current_stock không được chặn tồn âm bằng CHECK (got: {cs_clause})",
            )

    def tc_007() -> None:
        s_sql, p_sql = _read_pair(PHASE3_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        fks = [
            ("supplier_ingredients", "supplier_id", "references suppliers (id) on delete cascade"),
            ("supplier_ingredients", "ingredient_id", "references ingredients (id) on delete cascade"),
            ("recipes", "product_id", "references products (id) on delete cascade"),
            ("recipes", "variant_id", "references product_variants (id) on delete cascade"),
            ("recipes", "ingredient_id", "references ingredients (id) on delete restrict"),
            ("purchase_orders", "supplier_id", "references suppliers (id) on delete restrict"),
            ("purchase_orders", "created_by", "references users (id) on delete set null"),
            ("purchase_orders", "received_by", "references users (id) on delete set null"),
            (
                "purchase_order_items",
                "purchase_order_id",
                "references purchase_orders (id) on delete cascade",
            ),
            ("purchase_order_items", "ingredient_id", "references ingredients (id) on delete restrict"),
            ("supplier_payments", "purchase_order_id", "references purchase_orders (id) on delete restrict"),
            ("supplier_payments", "supplier_id", "references suppliers (id) on delete restrict"),
            ("supplier_payments", "paid_by", "references users (id) on delete set null"),
            ("inventory_transactions", "ingredient_id", "references ingredients (id) on delete restrict"),
            ("inventory_transactions", "created_by", "references users (id) on delete set null"),
            ("stocktakes", "created_by", "references users (id) on delete set null"),
            ("stocktake_items", "stocktake_id", "references stocktakes (id) on delete cascade"),
            ("stocktake_items", "ingredient_id", "references ingredients (id) on delete restrict"),
        ]
        for driver, tables in (("sqlite", s_tables), ("postgres", p_tables)):
            for tbl, col, needle in fks:
                clause = _normalize_ws(_col_map(tables[tbl])[col][1]).lower()
                assert_true(
                    needle in clause,
                    f"{driver}: {tbl}.{col} thiếu FK '{needle}' (got: {clause})",
                )

    def tc_008() -> None:
        s_sql, p_sql = _read_pair(PHASE3_MIGRATION)
        s_uidx = _parse_unique_indexes(s_sql)
        p_uidx = _parse_unique_indexes(p_sql)
        assert_eq(
            s_uidx,
            p_uidx,
            "2 partial unique index của recipes SQLite vs Postgres khác nhau",
        )
        assert_eq(
            s_uidx,
            EXPECTED_UNIQUE_INDEXES,
            "2 partial unique index của recipes không khớp đặc tả",
        )

    def tc_009() -> None:
        s_sql, p_sql = _read_pair(PHASE3_MIGRATION)
        s_idx = _parse_regular_indexes(s_sql)
        p_idx = _parse_regular_indexes(p_sql)
        assert_eq(s_idx, p_idx, "Tập 26 chỉ mục thường Phase 3 SQLite vs Postgres khác nhau")
        assert_eq(s_idx, EXPECTED_REGULAR_INDEXES, "Tập chỉ mục thường Phase 3 khác kỳ vọng")

    def tc_010() -> None:
        s_sql, p_sql = _read_pair(PHASE3_MIGRATION)
        s_tables, p_tables = _parse_tables(s_sql), _parse_tables(p_sql)
        # Calendar dates must remain TEXT on both drivers (YYYY-MM-DD)
        for tbl_name, cols in CALENDAR_DATE_COLUMNS.items():
            sm, pm = _col_map(s_tables[tbl_name]), _col_map(p_tables[tbl_name])
            for col in cols:
                assert_eq(sm[col][0], "TEXT", f"SQLite {tbl_name}.{col} phải là TEXT")
                assert_eq(pm[col][0], "TEXT", f"PG {tbl_name}.{col} phải là TEXT")
        # Boolean parity
        for tbl_name, cols in BOOLEAN_COLUMNS.items():
            sm, pm = _col_map(s_tables[tbl_name]), _col_map(p_tables[tbl_name])
            for col in cols:
                assert_eq(sm[col][0], "INTEGER", f"SQLite {tbl_name}.{col} phải là INTEGER")
                assert_true(
                    "check" in sm[col][1].lower() and "in (0, 1)" in _normalize_ws(sm[col][1]).lower(),
                    f"SQLite {tbl_name}.{col} thiếu CHECK (IN (0, 1))",
                )
                assert_eq(pm[col][0], "BOOLEAN", f"PG {tbl_name}.{col} phải là BOOLEAN")
                assert_true(
                    "default true" in _normalize_ws(pm[col][1]).lower(),
                    f"PG {tbl_name}.{col} thiếu DEFAULT TRUE",
                )
        # Safety: no destructive SQL in Phase 3 migration
        for driver, raw_sql in (("sqlite", s_sql), ("postgres", p_sql)):
            cleaned = _strip_comments(raw_sql).upper()
            for banned in ("DROP TABLE", "DROP COLUMN", "TRUNCATE", "DELETE FROM"):
                assert_true(
                    banned not in cleaned,
                    f"{driver}: migration Phase 3 không được chứa lệnh phá hủy '{banned}'",
                )
            assert_true(
                "ALTER TABLE" not in cleaned,
                f"{driver}: migration Phase 3 không kỳ vọng ALTER TABLE bảng cũ",
            )

    runner.run("TC-P3-001", group, "Đồng bộ >= 5 file migration & giữ nguyên 4 migration cũ", tc_001)
    runner.run("TC-P3-002", group, "Đủ 10 bảng mới Phase 3 theo đúng thứ tự", tc_002)
    runner.run("TC-P3-003", group, "Parity cột, kiểu tương thích & TIMESTAMPTZ/INTEGER", tc_003)
    runner.run("TC-P3-004", group, "Số học lai: tiền tổng INTEGER↔BIGINT & định lượng/WAC REAL↔DOUBLE PRECISION", tc_004)
    runner.run("TC-P3-005", group, "Parity PRIMARY KEY (gồm composite PK) & UNIQUE", tc_005)
    runner.run("TC-P3-006", group, "Parity toàn bộ CHECK & cho phép ingredients.current_stock âm", tc_006)
    runner.run("TC-P3-007", group, "Parity toàn bộ 18 ràng buộc FOREIGN KEY", tc_007)
    runner.run("TC-P3-008", group, "Parity 2 partial unique index của bảng recipes", tc_008)
    runner.run("TC-P3-009", group, "Parity toàn bộ 26 chỉ mục thường Phase 3", tc_009)
    runner.run("TC-P3-010", group, "Parity date/boolean & không có DDL phá hủy bảng cũ", tc_010)
