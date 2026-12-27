"""TC-P5-011..016: Seed data, raw SQLite constraints, restart idempotency & SEED_DEMO_DATA=false auto-sync safety."""

from __future__ import annotations

import secrets
import sqlite3
import tempfile
from pathlib import Path

from common import (
    DEMO_ACCOUNTS,
    SkipTest,
    TestContext,
    TestRunner,
    assert_eq,
    assert_status,
    assert_true,
    guard_not_dev_db,
    make_phase5_backend,
    open_sqlite_readonly,
    open_sqlite_rw_temp,
    pick_free_port,
)

EXPECTED_PHASE5_TABLES = [
    "fund_accounts",
    "financial_transactions",
    "expense_categories",
    "expenses",
    "staff_profiles",
    "work_schedules",
    "attendances",
]

EXPECTED_FUND_ACCOUNTS = {
    "CASH_DRAWER": ("cash_drawer", 2_000_000),
    "MAIN_CASH": ("main_cash", 20_000_000),
    "BANK_ACCOUNT": ("bank_account", 50_000_000),
    "EWALLET_DELIVERY": ("ewallet", 5_000_000),
}

EXPECTED_EXPENSE_CATEGORIES = {
    "RENT": "fixed",
    "FIXED_SALARY": "fixed",
    "INTERNET_SOFTWARE": "fixed",
    "DEPRECIATION": "fixed",
    "UTILITIES": "variable",
    "MARKETING": "variable",
    "PACKAGING_SUPPLIES": "variable",
    "MAINTENANCE": "variable",
}

EXPECTED_STAFF_PROFILES = {
    "admin": ("full_time", 0, 18_000_000, 2_000_000, 208),
    "manager": ("full_time", 0, 12_000_000, 1_500_000, 208),
    "cashier": ("part_time", 30_000, 0, 300_000, 160),
    "barista": ("full_time", 35_000, 8_500_000, 500_000, 208),
}


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Seed & Bootstrap"

    def tc_011() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request("GET", "/api/finance/fund-accounts", token=tok)
        assert_status(resp, 200, "GET /api/finance/fund-accounts")
        funds = resp.json_body
        by_code = {f["code"]: f for f in funds}
        assert_true(
            set(EXPECTED_FUND_ACCOUNTS.keys()).issubset(by_code.keys()),
            f"Thiếu tài khoản quỹ seed: {set(EXPECTED_FUND_ACCOUNTS.keys()) - set(by_code.keys())}",
        )
        for code, (acc_type, opening) in EXPECTED_FUND_ACCOUNTS.items():
            f = by_code[code]
            assert_eq(f["account_type"], acc_type, f"{code} sai account_type")
            assert_eq(f["opening_balance"], opening, f"{code} sai opening_balance")
            assert_eq(f["current_balance"], opening, f"{code} sai current_balance khởi tạo")
            assert_true(f["is_active"] is True, f"{code} phải is_active=true")

    def tc_012() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request("GET", "/api/finance/expense-categories", token=tok)
        assert_status(resp, 200, "GET /api/finance/expense-categories")
        by_code = {c["code"]: c for c in resp.json_body}
        assert_true(
            set(EXPECTED_EXPENSE_CATEGORIES.keys()).issubset(by_code.keys()),
            f"Thiếu danh mục chi phí seed: {set(EXPECTED_EXPENSE_CATEGORIES.keys()) - set(by_code.keys())}",
        )
        fixed_cnt = 0
        var_cnt = 0
        for code, cost_type in EXPECTED_EXPENSE_CATEGORIES.items():
            assert_eq(by_code[code]["cost_type"], cost_type, f"{code} sai cost_type")
            assert_true(by_code[code]["is_active"] is True, f"{code} phải is_active=true")
            if cost_type == "fixed":
                fixed_cnt += 1
            else:
                var_cnt += 1
        assert_eq((fixed_cnt, var_cnt), (4, 4), "Phải seed đủ 4 định phí và 4 biến phí")

    def tc_013() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request("GET", "/api/hr/staff-profiles", token=tok)
        assert_status(resp, 200, "GET /api/hr/staff-profiles")
        by_user = {p["username"]: p for p in resp.json_body}
        assert_true(
            set(EXPECTED_STAFF_PROFILES.keys()).issubset(by_user.keys()),
            f"Thiếu staff_profiles seed: {set(EXPECTED_STAFF_PROFILES.keys()) - set(by_user.keys())}",
        )
        for username, (emp_type, hourly, monthly, allowance, std_h) in EXPECTED_STAFF_PROFILES.items():
            p = by_user[username]
            assert_eq(p["employment_type"], emp_type, f"{username} sai employment_type")
            assert_eq(p["hourly_rate"], hourly, f"{username} sai hourly_rate")
            assert_eq(p["monthly_salary"], monthly, f"{username} sai monthly_salary")
            assert_eq(p["monthly_allowance"], allowance, f"{username} sai monthly_allowance")
            assert_eq(p["standard_hours_per_month"], std_h, f"{username} sai standard_hours_per_month")
            assert_true(p["has_pin"] is True, f"{username} demo phải có has_pin=true")

    def tc_014() -> None:
        if ctx.mode != "spawned" or ctx.db_path is None:
            raise SkipTest("Chỉ chạy raw SQLite constraints trong chế độ spawned")
        temp_copy = Path(tempfile.mkdtemp(prefix="cafe_p5_qa_copy_")) / "copy.db"
        guard_not_dev_db(temp_copy)
        src = open_sqlite_readonly(ctx.db_path)
        dst = sqlite3.connect(str(temp_copy))
        try:
            src.backup(dst)
        finally:
            src.close()
        try:
            dst.execute("PRAGMA foreign_keys = ON")
            tables = {
                r[0]
                for r in dst.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()
            }
            for tbl in EXPECTED_PHASE5_TABLES:
                assert_true(tbl in tables, f"Thiếu bảng {tbl} trong SQLite")

            # UNIQUE fund_accounts.code
            raised = False
            try:
                dst.execute(
                    "INSERT INTO fund_accounts (id, code, name, account_type, created_at, updated_at) "
                    "VALUES ('qa-dup-fa', 'CASH_DRAWER', 'Dup', 'cash_drawer', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')"
                )
            except sqlite3.IntegrityError:
                raised = True
            assert_true(raised, "SQLite phải chặn trùng fund_accounts.code (UNIQUE)")

            # CHECK expenses.amount > 0
            cat_id = dst.execute("SELECT id FROM expense_categories LIMIT 1").fetchone()[0]
            raised = False
            try:
                dst.execute(
                    "INSERT INTO expenses (id, expense_code, category_id, title, amount, cost_type, expense_date, created_at, updated_at) "
                    "VALUES ('qa-exp-0', 'CP-QA-0', ?, 'Zero', 0, 'fixed', '2026-01-01', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
                    (cat_id,),
                )
            except sqlite3.IntegrityError:
                raised = True
            assert_true(raised, "SQLite phải chặn expenses.amount <= 0 (CHECK)")

            # CHECK expenses.recurrence_day 1..28
            raised = False
            try:
                dst.execute(
                    "INSERT INTO expenses (id, expense_code, category_id, title, amount, cost_type, expense_date, recurrence_day, created_at, updated_at) "
                    "VALUES ('qa-exp-29', 'CP-QA-29', ?, 'BadDay', 1000, 'fixed', '2026-01-01', 29, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
                    (cat_id,),
                )
            except sqlite3.IntegrityError:
                raised = True
            assert_true(raised, "SQLite phải chặn expenses.recurrence_day=29 (CHECK)")

            # CHECK expenses.amortize_months >= 1
            raised = False
            try:
                dst.execute(
                    "INSERT INTO expenses (id, expense_code, category_id, title, amount, cost_type, expense_date, amortize_months, created_at, updated_at) "
                    "VALUES ('qa-exp-am', 'CP-QA-AM', ?, 'BadAmort', 1000, 'fixed', '2026-01-01', 0, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
                    (cat_id,),
                )
            except sqlite3.IntegrityError:
                raised = True
            assert_true(raised, "SQLite phải chặn expenses.amortize_months=0 (CHECK)")

            # FK RESTRICT expenses.category_id -> expense_categories.id
            dst.execute(
                "INSERT INTO expenses (id, expense_code, category_id, title, amount, cost_type, expense_date, created_at, updated_at) "
                "VALUES ('qa-exp-ok', 'CP-QA-OK', ?, 'Valid', 1000, 'fixed', '2026-01-01', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
                (cat_id,),
            )
            raised = False
            try:
                dst.execute("DELETE FROM expense_categories WHERE id = ?", (cat_id,))
            except sqlite3.IntegrityError:
                raised = True
            assert_true(raised, "SQLite phải chặn xóa expense_category đã có expense (FK RESTRICT)")

            # FK RESTRICT financial_transactions.fund_account_id -> fund_accounts.id
            fa_id = dst.execute("SELECT id FROM fund_accounts LIMIT 1").fetchone()[0]
            dst.execute(
                "INSERT INTO financial_transactions (id, fund_account_id, tx_type, category, amount, balance_after, tx_date, created_at) "
                "VALUES ('qa-ft-1', ?, 'inflow', 'manual_in', 1000, 1000, '2026-01-01', '2026-01-01T00:00:00Z')",
                (fa_id,),
            )
            raised = False
            try:
                dst.execute("DELETE FROM fund_accounts WHERE id = ?", (fa_id,))
            except sqlite3.IntegrityError:
                raised = True
            assert_true(raised, "SQLite phải chặn xóa fund_account đã có financial_transactions (FK RESTRICT)")

            # FK CASCADE staff_profiles.user_id -> users.id
            dst.execute(
                "INSERT INTO users (id, username, full_name, role, password_hash, is_active, created_at, updated_at) "
                "VALUES ('qa-u-del', 'qadel', 'Del', 'barista', 'x', 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')"
            )
            dst.execute(
                "INSERT INTO staff_profiles (user_id, updated_at) VALUES ('qa-u-del', '2026-01-01T00:00:00Z')"
            )
            dst.execute("DELETE FROM users WHERE id = 'qa-u-del'")
            leftover = dst.execute("SELECT COUNT(*) FROM staff_profiles WHERE user_id = 'qa-u-del'").fetchone()[0]
            assert_eq(leftover, 0, "FK CASCADE phải xóa staff_profiles khi xóa user")
        finally:
            dst.close()
            try:
                temp_copy.unlink()
                temp_copy.parent.rmdir()
            except OSError:
                pass

    def tc_015() -> None:
        if ctx.mode != "spawned" or ctx.backend is None or ctx.db_path is None:
            raise SkipTest("Chỉ chạy restart idempotency trong chế độ spawned")
        conn_before = open_sqlite_readonly(ctx.db_path)
        try:
            counts_before = {
                tbl: conn_before.execute(f"SELECT COUNT(*) FROM {tbl}").fetchone()[0]
                for tbl in EXPECTED_PHASE5_TABLES
            }
        finally:
            conn_before.close()

        ctx.backend.restart()
        ctx.tokens.clear()
        tok2 = ctx.ensure_demo_tokens()["admin"]
        assert_status(
            ctx.client.request("GET", "/api/finance/fund-accounts", token=tok2),
            200,
            "GET /api/finance/fund-accounts sau restart",
        )

        conn_after = open_sqlite_readonly(ctx.db_path)
        try:
            counts_after = {
                tbl: conn_after.execute(f"SELECT COUNT(*) FROM {tbl}").fetchone()[0]
                for tbl in EXPECTED_PHASE5_TABLES
            }
        finally:
            conn_after.close()
        assert_eq(counts_after, counts_before, "Restart không được nhân đôi/mất dữ liệu seed Phase 5")

    def tc_016() -> None:
        if ctx.mode != "spawned" or ctx.db_path is None:
            raise SkipTest("Chỉ chạy SEED_DEMO_DATA=false + auto-sync safety trong chế độ spawned")
        port = pick_free_port(18091)
        no_seed = make_phase5_backend(
            port=port,
            jwt_secret=f"qa-p5-noseed-{secrets.token_hex(12)}",
            binary_path=ctx.binary_path,
            seed_demo_data=False,
            startup_timeout=ctx.startup_timeout,
            keep_temp=ctx.keep_temp,
        )
        try:
            no_seed.start()
            # 1) Verify empty migration with zero seed rows
            conn = open_sqlite_readonly(no_seed.db_path)
            try:
                tables = {
                    r[0]
                    for r in conn.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()
                }
                for tbl in EXPECTED_PHASE5_TABLES:
                    assert_true(tbl in tables, f"SEED_DEMO_DATA=false vẫn phải tạo bảng {tbl}")
                    cnt = conn.execute(f"SELECT COUNT(*) FROM {tbl}").fetchone()[0]
                    assert_eq(cnt, 0, f"SEED_DEMO_DATA=false không được seed bảng {tbl}")
                assert_eq(
                    conn.execute("SELECT COUNT(*) FROM users").fetchone()[0],
                    0,
                    "SEED_DEMO_DATA=false không được seed users",
                )
            finally:
                conn.close()

            # 2) Copy ONLY admin/manager/cashier users (argon2 hashes from our isolated spawned DB)
            #    while leaving ALL Phase 5 tables (including fund_accounts) completely EMPTY (0 rows).
            no_seed.stop()
            src = open_sqlite_readonly(ctx.db_path)
            dst = open_sqlite_rw_temp(no_seed.db_path)
            try:
                user_rows = src.execute(
                    "SELECT id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at "
                    "FROM users WHERE username IN ('admin', 'manager', 'cashier')"
                ).fetchall()
                assert_true(len(user_rows) == 3, "Phải đọc được 3 user demo từ temp DB")
                dst.executemany(
                    "INSERT INTO users (id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at) "
                    "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    [tuple(r) for r in user_rows],
                )
                dst.commit()
            finally:
                src.close()
                dst.close()

            no_seed.start()
            from common import HttpClient

            ns_client = HttpClient(no_seed.base_url)
            creds = {a["role"]: (a["username"], a["password"]) for a in DEMO_ACCOUNTS}
            adm_tok = ns_client.request(
                "POST", "/api/auth/login", json_body={"username": creds["admin"][0], "password": creds["admin"][1]}
            ).json_body["token"]
            mgr_tok = ns_client.request(
                "POST", "/api/auth/login", json_body={"username": creds["manager"][0], "password": creds["manager"][1]}
            ).json_body["token"]
            csh_tok = ns_client.request(
                "POST", "/api/auth/login", json_body={"username": creds["cashier"][0], "password": creds["cashier"][1]}
            ).json_body["token"]

            # Confirm fund_accounts is STILL empty
            fa_resp = ns_client.request("GET", "/api/finance/fund-accounts", token=adm_tok)
            assert_status(fa_resp, 200, "no-seed GET fund-accounts")
            assert_eq(len(fa_resp.json_body), 0, "fund_accounts phải rỗng khi SEED_DEMO_DATA=false")

            # Seed minimal menu/ingredient/supplier via API so we exercise all 3 auto-sync paths
            cat_r = ns_client.request(
                "POST", "/api/categories", token=adm_tok, json_body={"name": "NoSeed Cat", "sort_order": 1, "is_active": True}
            )
            assert_status(cat_r, 201, "no-seed create category")
            prod_r = ns_client.request(
                "POST",
                "/api/products",
                token=adm_tok,
                json_body={
                    "category_id": cat_r.json_body["id"],
                    "sku": "NS01",
                    "name": "NoSeed Coffee",
                    "base_price": 50_000,
                    "status": "available",
                    "sort_order": 1,
                    "variants": [],
                    "modifier_group_ids": [],
                },
            )
            assert_status(prod_r, 201, "no-seed create product")
            prod_id = prod_r.json_body["id"]

            # Auto-sync path A: POS bank_transfer + card + ewallet & refund
            for method in ("bank_transfer", "card", "ewallet"):
                ord_r = ns_client.request(
                    "POST",
                    "/api/orders",
                    token=csh_tok,
                    json_body={
                        "channel": "take_away",
                        "items": [{"product_id": prod_id, "quantity": 1}],
                        "payments": [{"method": method, "amount": 50_000}],
                    },
                )
                assert_status(ord_r, 201, f"no-seed POS {method} không được lỗi 500")
                ref_r = ns_client.request(
                    "POST",
                    f"/api/orders/{ord_r.json_body['id']}/refund",
                    token=mgr_tok,
                    json_body={"reason": "Test no-seed refund"},
                )
                assert_status(ref_r, 200, f"no-seed refund {method} không được lỗi 500")

            # Auto-sync path B: Shift open + cash_drop + close cash_dropped_to_safe > 0
            assert_status(
                ns_client.request(
                    "POST", "/api/shifts/open", token=csh_tok, json_body={"opening_float": 500_000, "opening_note": "no-seed"}
                ),
                201,
                "no-seed shift open",
            )
            assert_status(
                ns_client.request(
                    "POST",
                    "/api/shifts/current/movements",
                    token=csh_tok,
                    json_body={"movement_type": "cash_drop", "amount": 100_000, "reason": "no-seed drop"},
                ),
                201,
                "no-seed cash_drop không được lỗi 500",
            )
            assert_status(
                ns_client.request(
                    "POST",
                    "/api/shifts/current/close",
                    token=csh_tok,
                    json_body={"actual_cash": 400_000, "cash_dropped_to_safe": 200_000, "next_shift_float": 200_000},
                ),
                200,
                "no-seed close shift cash_dropped_to_safe không được lỗi 500",
            )

            # Auto-sync path C: Supplier receive initial_payment + subsequent payment
            sup_r = ns_client.request(
                "POST", "/api/suppliers", token=adm_tok, json_body={"code": "NSSUP1", "name": "NoSeed Sup", "payment_term_days": 0}
            )
            assert_status(sup_r, 201, "no-seed supplier")
            ing_r = ns_client.request(
                "POST",
                "/api/ingredients",
                token=adm_tok,
                json_body={
                    "sku": "NSING1",
                    "name": "NoSeed Bean",
                    "base_unit": "g",
                    "purchase_unit": "kg",
                    "conversion_factor": 1000.0,
                    "current_stock": 0.0,
                    "min_stock": 1.0,
                    "weighted_avg_cost": 100.0,
                    "last_purchase_price": 100_000,
                },
            )
            assert_status(ing_r, 201, "no-seed ingredient")
            po_r = ns_client.request(
                "POST",
                "/api/purchase-orders",
                token=adm_tok,
                json_body={
                    "supplier_id": sup_r.json_body["id"],
                    "items": [{"ingredient_id": ing_r.json_body["id"], "quantity_in_purchase_unit": 2.0, "unit_price": 100_000}],
                },
            )
            assert_status(po_r, 201, "no-seed PO")
            po_id = po_r.json_body["id"]
            assert_status(
                ns_client.request(
                    "POST",
                    f"/api/purchase-orders/{po_id}/receive",
                    token=adm_tok,
                    json_body={"initial_payment": {"amount": 50_000, "payment_method": "bank_transfer", "fund_source": "bank_account"}},
                ),
                200,
                "no-seed receive PO initial_payment không được lỗi 500",
            )
            assert_status(
                ns_client.request(
                    "POST",
                    f"/api/purchase-orders/{po_id}/payments",
                    token=adm_tok,
                    json_body={"amount": 50_000, "payment_method": "cash", "fund_source": "main_cash"},
                ),
                200,
                "no-seed supplier payment không được lỗi 500",
            )

            # Verify zero financial_transactions were created while fund_accounts stayed empty
            tx_resp = ns_client.request("GET", "/api/finance/transactions", token=adm_tok)
            assert_status(tx_resp, 200, "no-seed GET transactions")
            assert_eq(tx_resp.json_body["total"], 0, "Không được ghi financial_transactions khi fund_accounts trống")
        finally:
            no_seed.cleanup()

    runner.run("TC-P5-011", group, "Seed 4 tài khoản quỹ mẫu (CASH_DRAWER, MAIN_CASH, BANK_ACCOUNT, EWALLET_DELIVERY)", tc_011)
    runner.run("TC-P5-012", group, "Seed 8 danh mục chi phí (4 Định phí + 4 Biến phí)", tc_012)
    runner.run("TC-P5-013", group, "Seed 4 hồ sơ nhân sự staff_profiles demo", tc_013)
    runner.run("TC-P5-014", group, "Raw SQLite: 7 bảng, UNIQUE, CHECK (amount, 1..28, amortize) & FK RESTRICT/CASCADE", tc_014)
    runner.run("TC-P5-015", group, "Restart idempotent không nhân đôi seed Phase 5", tc_015)
    runner.run("TC-P5-016", group, "SEED_DEMO_DATA=false: 0 seed & auto-sync POS/Shift/PO không lỗi 500", tc_016)
