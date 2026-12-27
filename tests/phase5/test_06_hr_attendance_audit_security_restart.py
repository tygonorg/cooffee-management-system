"""TC-P5-052..068: HR profiles, schedules, PIN attendance, payroll, audit logs, secret scan & restart persistence."""

from __future__ import annotations

from datetime import datetime, timedelta, timezone

from common import (
    SkipTest,
    TestContext,
    TestRunner,
    assert_eq,
    assert_no_secret_leak_json,
    assert_status,
    assert_true,
    compute_estimated_wage,
    create_qa_user,
    find_audit_logs,
    get_expense_categories_map,
    get_fund_accounts_map,
    get_staff_profiles_map,
    iter_all_audit_logs,
    login_password,
    open_sqlite_rw_temp,
    parse_audit_details,
    vn_today_str,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Nhân sự, Chấm công PIN & Audit"
    tag = ctx.run_id[:5].upper()
    today = vn_today_str()

    qa_pt_pin = "582913"
    qa_ft_pin = "693824"
    state_hr: dict = {}

    def _ensure_qa_users() -> tuple[dict, dict, str, str]:
        if "pt_user" not in state_hr:
            pt = create_qa_user(
                ctx,
                username=f"qa5pt_{tag.lower()}",
                full_name=f"QA5 PartTime {tag}",
                role="cashier",
                password=f"Qa5Pt!{tag}",
                pin=qa_pt_pin,
            )
            ft = create_qa_user(
                ctx,
                username=f"qa5ft_{tag.lower()}",
                full_name=f"QA5 FullTime {tag}",
                role="barista",
                password=f"Qa5Ft!{tag}",
                pin=qa_ft_pin,
            )
            state_hr["pt_user"] = pt
            state_hr["ft_user"] = ft
            state_hr["pt_tok"] = login_password(ctx, pt["username"], f"Qa5Pt!{tag}")
            state_hr["ft_tok"] = login_password(ctx, ft["username"], f"Qa5Ft!{tag}")
        return state_hr["pt_user"], state_hr["ft_user"], state_hr["pt_tok"], state_hr["ft_tok"]

    def tc_052() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        csh_tok = ctx.ensure_demo_tokens()["cashier"]
        bar_tok = ctx.ensure_demo_tokens()["barista"]
        csh_uid = get_staff_profiles_map(ctx)["cashier"]["user_id"]

        admin_only_or_mgr = [
            ("GET", "/api/hr/staff-profiles", None),
            ("PUT", f"/api/hr/staff-profiles/{csh_uid}", {"employment_type": "part_time", "hourly_rate": 30_000}),
            ("PATCH", f"/api/hr/staff-profiles/{csh_uid}", {"employment_type": "part_time", "hourly_rate": 30_000}),
            ("POST", "/api/hr/schedules", {"user_id": csh_uid, "work_date": today, "shift_name": "morning", "start_time": "07:00", "end_time": "12:00"}),
            ("DELETE", "/api/hr/schedules/fake-id", None),
            ("GET", "/api/hr/payroll-summary", None),
        ]
        for method, path, body in admin_only_or_mgr:
            assert_status(ctx.client.request(method, path, json_body=body), 401, f"unauth {method} {path}")
            for role, tok in (("cashier", csh_tok), ("barista", bar_tok)):
                assert_status(ctx.client.request(method, path, token=tok, json_body=body), 403, f"{role} {method} {path} phải 403")

        assert_status(ctx.client.request("GET", "/api/hr/staff-profiles", token=mgr_tok), 200, "manager GET staff-profiles")
        assert_status(ctx.client.request("GET", "/api/hr/payroll-summary", token=mgr_tok), 200, "manager GET payroll-summary")

    def tc_053() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        pt_user, ft_user, _, _ = _ensure_qa_users()

        # Validation failures
        for payload, desc in (
            ({"employment_type": "intern"}, "employment_type sai"),
            ({"employment_type": "part_time", "hourly_rate": -1}, "hourly_rate âm"),
            ({"employment_type": "full_time", "monthly_salary": -1}, "monthly_salary âm"),
            ({"employment_type": "full_time", "monthly_allowance": -1}, "monthly_allowance âm"),
            ({"employment_type": "full_time", "standard_hours_per_month": 0}, "standard_hours=0"),
        ):
            assert_status(
                ctx.client.request("PUT", f"/api/hr/staff-profiles/{pt_user['id']}", token=mgr_tok, json_body=payload),
                400,
                f"staff profile validation: {desc}",
            )
        assert_status(
            ctx.client.request("PUT", "/api/hr/staff-profiles/missing-user", token=mgr_tok, json_body={"employment_type": "part_time"}),
            404,
            "unknown user_id phải 404",
        )

        r_pt = ctx.client.request(
            "PUT",
            f"/api/hr/staff-profiles/{pt_user['id']}",
            token=mgr_tok,
            json_body={
                "employment_type": "part_time",
                "hourly_rate": 40_000,
                "monthly_salary": 0,
                "monthly_allowance": 300_000,
                "standard_hours_per_month": 160,
                "notes": f"QA5 PT {tag}",
            },
        )
        assert_status(r_pt, 200, "update PT profile")
        assert_eq(r_pt.json_body["hourly_rate"], 40_000, "PT hourly_rate")

        r_ft = ctx.client.request(
            "PATCH",
            f"/api/hr/staff-profiles/{ft_user['id']}",
            token=mgr_tok,
            json_body={
                "employment_type": "full_time",
                "hourly_rate": 0,
                "monthly_salary": 10_400_000,
                "monthly_allowance": 600_000,
                "standard_hours_per_month": 208,
                "notes": f"QA5 FT {tag}",
            },
        )
        assert_status(r_ft, 200, "update FT profile")
        assert_eq(r_ft.json_body["monthly_salary"], 10_400_000, "FT monthly_salary")

    def tc_054() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        pt_user, ft_user, _, _ = _ensure_qa_users()

        # Validations
        for payload, desc in (
            ({"user_id": pt_user["id"], "work_date": today, "shift_name": "night", "start_time": "07:00", "end_time": "12:00"}, "shift_name sai"),
            ({"user_id": pt_user["id"], "work_date": "bad-date", "shift_name": "morning", "start_time": "07:00", "end_time": "12:00"}, "work_date sai"),
            ({"user_id": pt_user["id"], "work_date": today, "shift_name": "morning", "start_time": "25:00", "end_time": "12:00"}, "HH:MM sai"),
            ({"user_id": "missing-u", "work_date": today, "shift_name": "morning", "start_time": "07:00", "end_time": "12:00"}, "user_id lạ"),
        ):
            assert_status(ctx.client.request("POST", "/api/hr/schedules", token=mgr_tok, json_body=payload), 400, f"schedule validation: {desc}")

        created_ids = []
        for uid, sname, st_t, end_t in (
            (pt_user["id"], "morning", "07:00", "12:00"),
            (ft_user["id"], "afternoon", "12:00", "17:00"),
        ):
            r = ctx.client.request(
                "POST",
                "/api/hr/schedules",
                token=mgr_tok,
                json_body={"user_id": uid, "work_date": today, "shift_name": sname, "start_time": st_t, "end_time": end_t, "note": f"QA5 {sname}"},
            )
            assert_status(r, 201, f"create schedule {sname}")
            created_ids.append(r.json_body["id"])
        state_hr["schedule_id_keep"] = created_ids[0]

        lst = ctx.client.request("GET", "/api/hr/schedules", token=mgr_tok, query={"from": today, "to": today, "user_id": pt_user["id"]})
        assert_status(lst, 200, "list schedules filtered")
        assert_true(all(it["user_id"] == pt_user["id"] for it in lst.json_body), "filter user_id sai")

        assert_status(ctx.client.request("DELETE", f"/api/hr/schedules/{created_ids[1]}", token=mgr_tok), 204, "DELETE schedule -> 204")
        assert_status(ctx.client.request("DELETE", "/api/hr/schedules/missing-sched", token=mgr_tok), 404, "DELETE missing schedule -> 404")

    def tc_055() -> None:
        pt_user, ft_user, pt_tok, ft_tok = _ensure_qa_users()
        # Note: Backend currently allows staff to view team schedules via GET /api/hr/schedules (documented in PHASE_5_TEST_PLAN.md)
        sch = ctx.client.request("GET", "/api/hr/schedules", token=ft_tok, query={"from": today, "to": today})
        assert_status(sch, 200, "barista GET /api/hr/schedules")
        assert_true(len(sch.json_body) >= 1, "nhân viên xem được lịch phân ca")

        # Attendance is STRICTLY self-scoped for non-management even when querying another user_id
        att = ctx.client.request("GET", "/api/hr/attendance", token=pt_tok, query={"from": today, "to": today, "user_id": ft_user["id"]})
        assert_status(att, 200, "cashier GET /api/hr/attendance")
        assert_true(
            all(row["user_id"] == pt_user["id"] for row in att.json_body),
            "nhân viên chỉ được xem chấm công của chính mình",
        )

    def tc_056() -> None:
        pt_user, _, pt_tok, _ = _ensure_qa_users()
        ci = ctx.client.request("POST", "/api/hr/attendance/clock-in", token=pt_tok, json_body={"note": f"Vào ca web {tag}"})
        assert_status(ci, 201, "web clock-in")
        assert_eq(ci.json_body["user_id"], pt_user["id"], "web clock-in user_id")
        assert_eq(ci.json_body["clock_in_method"], "web", "clock_in_method=web")
        assert_true(ci.json_body["clock_out_at"] is None, "clock_out_at phải null khi mới vào ca")
        state_hr["pt_att_id"] = ci.json_body["id"]

        # Backdate clock_in_at by 120m5s in isolated spawned SQLite to test real worked_minutes calculation
        if ctx.mode == "spawned" and ctx.db_path is not None:
            backdated = (datetime.now(timezone.utc) - timedelta(minutes=120, seconds=5)).isoformat().replace("+00:00", "Z")
            conn = open_sqlite_rw_temp(ctx.db_path)
            try:
                conn.execute("UPDATE attendances SET clock_in_at = ? WHERE id = ?", (backdated, ci.json_body["id"]))
                conn.commit()
            finally:
                conn.close()

        co = ctx.client.request("POST", "/api/hr/attendance/clock-out", token=pt_tok, json_body={"note": "Hết ca web"})
        assert_status(co, 200, "web clock-out")
        assert_true(co.json_body["clock_out_at"] is not None, "clock_out_at phải được ghi nhận")
        assert_true("Vào ca web" in co.json_body["note"] and "Hết ca web" in co.json_body["note"], "note phải được nối")
        if ctx.mode == "spawned":
            assert_eq(co.json_body["worked_minutes"], 120, "worked_minutes phải == 120 phút")
        else:
            assert_true(co.json_body["worked_minutes"] >= 0, "worked_minutes >= 0")

    def tc_057() -> None:
        _, ft_user, pt_tok, _ = _ensure_qa_users()
        # Clock-in for ft_user using ft_user's PIN from pt_user's counter terminal
        ci = ctx.client.request(
            "POST",
            "/api/hr/attendance/clock-in",
            token=pt_tok,
            json_body={"pin": qa_ft_pin, "note": f"Vào ca PIN {tag}"},
        )
        assert_status(ci, 201, "PIN clock-in tại quầy")
        assert_eq(ci.json_body["user_id"], ft_user["id"], "PIN clock-in phải ghi cho chủ PIN (ft_user)")
        assert_eq(ci.json_body["clock_in_method"], "pin", "clock_in_method=pin")
        state_hr["ft_att_id"] = ci.json_body["id"]

        if ctx.mode == "spawned" and ctx.db_path is not None:
            backdated = (datetime.now(timezone.utc) - timedelta(minutes=120, seconds=5)).isoformat().replace("+00:00", "Z")
            conn = open_sqlite_rw_temp(ctx.db_path)
            try:
                conn.execute("UPDATE attendances SET clock_in_at = ? WHERE id = ?", (backdated, ci.json_body["id"]))
                conn.commit()
            finally:
                conn.close()

        co = ctx.client.request(
            "POST",
            "/api/hr/attendance/clock-out",
            token=pt_tok,
            json_body={"pin": qa_ft_pin, "note": "Ra ca PIN"},
        )
        assert_status(co, 200, "PIN clock-out tại quầy")
        assert_eq(co.json_body["user_id"], ft_user["id"], "PIN clock-out phải đóng phiên của ft_user")
        if ctx.mode == "spawned":
            assert_eq(co.json_body["worked_minutes"], 120, "ft_user worked_minutes == 120")

    def tc_058() -> None:
        _, _, pt_tok, _ = _ensure_qa_users()
        for bad_pin in ("999999", "ab", "123", "1234567"):
            r_in = ctx.client.request("POST", "/api/hr/attendance/clock-in", token=pt_tok, json_body={"pin": bad_pin})
            assert_status(r_in, 400, f"clock-in sai PIN {bad_pin!r} phải 400 (KHÔNG 401)")
            r_out = ctx.client.request("POST", "/api/hr/attendance/clock-out", token=pt_tok, json_body={"pin": bad_pin})
            assert_status(r_out, 400, f"clock-out sai PIN {bad_pin!r} phải 400 (KHÔNG 401)")
        # Cashier session MUST still be valid
        assert_status(ctx.client.request("GET", "/api/auth/me", token=pt_tok), 200, "phiên web thu ngân vẫn sống sau khi sai PIN")

    def tc_059() -> None:
        _, _, pt_tok, ft_tok = _ensure_qa_users()
        # Clock-out with no open session -> 400
        assert_status(ctx.client.request("POST", "/api/hr/attendance/clock-out", token=pt_tok, json_body={}), 400, "clock-out khi chưa mở phiên phải 400")

        # Open session, try duplicate clock-in via web AND PIN -> 409 Conflict
        assert_status(ctx.client.request("POST", "/api/hr/attendance/clock-in", token=ft_tok, json_body={"note": "Mở trùng test"}), 201, "mở ca 1")
        try:
            assert_status(ctx.client.request("POST", "/api/hr/attendance/clock-in", token=ft_tok, json_body={}), 409, "clock-in trùng web phải 409")
            assert_status(ctx.client.request("POST", "/api/hr/attendance/clock-in", token=pt_tok, json_body={"pin": qa_ft_pin}), 409, "clock-in trùng PIN phải 409")
        finally:
            ctx.client.request("POST", "/api/hr/attendance/clock-out", token=ft_tok, json_body={"note": "Đóng sau test trùng"})

    def tc_060() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        pt_user, ft_user, _, _ = _ensure_qa_users()
        r = ctx.client.request("GET", "/api/hr/payroll-summary", token=mgr_tok, query={"from": today, "to": today})
        assert_status(r, 200, "GET payroll-summary")
        by_uid = {it["user_id"]: it for it in r.json_body["items"]}

        for uid, expected_emp in ((pt_user["id"], "part_time"), (ft_user["id"], "full_time")):
            item = by_uid[uid]
            assert_eq(item["employment_type"], expected_emp, f"{uid} employment_type")
            bp, ap, est = compute_estimated_wage(
                item["employment_type"],
                item["hourly_rate"],
                item["monthly_salary"],
                item["monthly_allowance"],
                item["standard_hours_per_month"],
                item["worked_minutes"],
                item["session_count"],
                1,
            )
            assert_eq(item["base_pay"], bp, f"{expected_emp} base_pay")
            assert_eq(item["allowance_pay"], ap, f"{expected_emp} allowance_pay")
            assert_eq(item["estimated_wage"], est, f"{expected_emp} estimated_wage")
            if ctx.mode == "spawned":
                if expected_emp == "part_time":
                    # 2h * 40k = 80k + 300k/30 = 10k -> 90k
                    assert_eq(item["worked_minutes"], 120, "PT worked_minutes=120")
                    assert_eq(item["estimated_wage"], 90_000, "PT estimated_wage=90,000")
                else:
                    # 2h * (10.4M/208=50k) = 100k + 600k/30 = 20k -> 120k
                    assert_eq(item["worked_minutes"], 120, "FT worked_minutes=120")
                    assert_eq(item["estimated_wage"], 120_000, "FT estimated_wage=120,000")

    def tc_061() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        _, _, pt_tok, _ = _ensure_qa_users()
        # Leave an open session for pt_user during check, verify open_sessions_count=1 & worked_minutes unchanged
        before = ctx.client.request("GET", "/api/hr/payroll-summary", token=mgr_tok, query={"from": today, "to": today}).json_body
        assert_status(ctx.client.request("POST", "/api/hr/attendance/clock-in", token=pt_tok, json_body={"note": "Open check"}), 201, "open pt session")
        try:
            after = ctx.client.request("GET", "/api/hr/payroll-summary", token=mgr_tok, query={"from": today, "to": today}).json_body
            assert_eq(after["total_worked_minutes"], sum(i["worked_minutes"] for i in after["items"]), "total_worked_minutes sum")
            assert_eq(after["total_estimated_payroll"], sum(i["estimated_wage"] for i in after["items"]), "total_estimated_payroll sum")
            assert_eq(after["total_worked_minutes"], before["total_worked_minutes"], "phiên mở không cộng vào worked_minutes")
            pt_item = next(i for i in after["items"] if i["user_id"] == state_hr["pt_user"]["id"])
            assert_eq(pt_item["open_sessions_count"], 1, "open_sessions_count=1")
        finally:
            ctx.client.request("POST", "/api/hr/attendance/clock-out", token=pt_tok, json_body={"note": "Close open check"})

    def tc_062() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        cats = get_expense_categories_map(ctx)
        exp_r = ctx.client.request(
            "POST",
            "/api/finance/expenses",
            token=tok,
            json_body={"category_id": cats["MAINTENANCE"]["id"], "title": f"Audit Exp {tag}", "amount": 10_000, "expense_date": today},
        )
        assert_status(exp_r, 201, "create audit expense")
        eid = exp_r.json_body["id"]
        assert_status(ctx.client.request("PATCH", f"/api/finance/expenses/{eid}", token=tok, json_body={"amount": 12_000}), 200, "update audit expense")
        assert_status(ctx.client.request("DELETE", f"/api/finance/expenses/{eid}", token=tok), 200, "delete audit expense")

        logs = list(iter_all_audit_logs(ctx.client, tok))
        for action in (
            "finance.fund_transfer",
            "finance.manual_transaction",
            "expense_category.create",
            "expense.create",
            "expense.update",
            "expense.delete",
        ):
            matched = find_audit_logs(logs, action=action)
            assert_true(len(matched) >= 1, f"Thiếu audit log {action}")
            details = parse_audit_details(matched[0])
            assert_true(isinstance(details, dict) and len(details) >= 1, f"{action} details_json không hợp lệ")

    def tc_063() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        logs = list(iter_all_audit_logs(ctx.client, tok))
        for action in (
            "hr.staff_profile_update",
            "hr.schedule_create",
            "hr.schedule_delete",
            "hr.clock_in",
            "hr.clock_out",
        ):
            matched = find_audit_logs(logs, action=action)
            assert_true(len(matched) >= 1, f"Thiếu audit log {action}")
            details = parse_audit_details(matched[0])
            if action == "hr.clock_in":
                assert_true(details.get("method") in ("pin", "web"), "hr.clock_in thiếu method")
            if action == "hr.clock_out":
                assert_true("worked_minutes" in details, "hr.clock_out thiếu worked_minutes")

    def tc_064() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        forbidden_pins = (qa_pt_pin, qa_ft_pin, "1111", "2222", "3333", "4444")
        logs = list(iter_all_audit_logs(ctx.client, tok))
        assert_no_secret_leak_json(logs, "audit_logs", forbidden_values=forbidden_pins)
        for path in (
            "/api/hr/staff-profiles",
            f"/api/hr/attendance?from={today}&to={today}",
            f"/api/hr/payroll-summary?from={today}&to={today}",
        ):
            r = ctx.client.request("GET", path, token=tok)
            assert_status(r, 200, f"secret scan {path}")
            assert_no_secret_leak_json(r.json_body, path, forbidden_values=forbidden_pins)

    def tc_065() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        for path in (
            "/api/finance/fund-accounts",
            "/api/finance/transactions",
            "/api/finance/expense-categories",
            "/api/finance/expenses",
            f"/api/finance/pnl?from={today}&to={today}",
            f"/api/reports/menu-engineering?from={today}&to={today}",
            f"/api/reports/hourly-sales?from={today}&to={today}",
            f"/api/reports/staff-performance?from={today}&to={today}",
        ):
            r = ctx.client.request("GET", path, token=tok)
            assert_status(r, 200, f"secret scan {path}")
            assert_no_secret_leak_json(r.json_body, path)

    def tc_066() -> None:
        adm_tok = ctx.ensure_demo_tokens()["admin"]
        csh_tok = ctx.ensure_demo_tokens()["cashier"]
        for path, tok in (
            ("/api/health", None),
            ("/api/settings", adm_tok),
            ("/api/menu/pos", csh_tok),
            ("/api/kds/queue", csh_tok),
            ("/api/cash-ledger", adm_tok),
            ("/api/suppliers/payables-summary", adm_tok),
            ("/api/inventory/alerts", adm_tok),
            ("/api/customers", adm_tok),
            ("/api/promotions", adm_tok),
            ("/api/dashboard/overview", adm_tok),
        ):
            assert_status(ctx.client.request("GET", path, token=tok), 200, f"regression {path}")

    def tc_067() -> None:
        if ctx.mode != "spawned" or ctx.backend is None:
            raise SkipTest("Chỉ chạy restart persistence trong chế độ spawned")
        tok = ctx.ensure_demo_tokens()["admin"]
        funds_b = get_fund_accounts_map(ctx)
        exps_b = ctx.client.request("GET", "/api/finance/expenses", token=tok, query={"page_size": 200}).json_body
        pnl_b = ctx.client.request("GET", "/api/finance/pnl", token=tok, query={"from": today, "to": today}).json_body
        profs_b = get_staff_profiles_map(ctx)
        sch_b = ctx.client.request("GET", "/api/hr/schedules", token=tok, query={"from": today, "to": today}).json_body
        pay_b = ctx.client.request("GET", "/api/hr/payroll-summary", token=tok, query={"from": today, "to": today}).json_body

        ctx.backend.restart()
        ctx.tokens.clear()
        tok2 = ctx.ensure_demo_tokens()["admin"]

        funds_a = get_fund_accounts_map(ctx)
        exps_a = ctx.client.request("GET", "/api/finance/expenses", token=tok2, query={"page_size": 200}).json_body
        pnl_a = ctx.client.request("GET", "/api/finance/pnl", token=tok2, query={"from": today, "to": today}).json_body
        profs_a = get_staff_profiles_map(ctx)
        sch_a = ctx.client.request("GET", "/api/hr/schedules", token=tok2, query={"from": today, "to": today}).json_body
        pay_a = ctx.client.request("GET", "/api/hr/payroll-summary", token=tok2, query={"from": today, "to": today}).json_body

        assert_eq(
            {k: v["current_balance"] for k, v in funds_a.items()},
            {k: v["current_balance"] for k, v in funds_b.items()},
            "Số dư quỹ bền vững sau restart",
        )
        assert_eq(exps_a["total"], exps_b["total"], "Số phiếu chi bền vững sau restart")
        assert_eq(pnl_a["net_profit"], pnl_b["net_profit"], "P&L net_profit bền vững sau restart")
        assert_eq(
            {k: (v["employment_type"], v["hourly_rate"], v["monthly_salary"]) for k, v in profs_a.items()},
            {k: (v["employment_type"], v["hourly_rate"], v["monthly_salary"]) for k, v in profs_b.items()},
            "staff_profiles bền vững sau restart",
        )
        assert_eq(len(sch_a), len(sch_b), "work_schedules bền vững sau restart")
        assert_eq(pay_a["total_estimated_payroll"], pay_b["total_estimated_payroll"], "payroll bền vững sau restart")

    def tc_068() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        funds = get_fund_accounts_map(ctx)
        for code, acc in funds.items():
            txs_resp = ctx.client.request(
                "GET",
                "/api/finance/transactions",
                token=tok,
                query={"fund_account_id": acc["id"], "page_size": 200},
            )
            assert_status(txs_resp, 200, f"audit ledger {code}")
            body = txs_resp.json_body
            items = body["items"]
            if items:
                assert_eq(items[0]["balance_after"], acc["current_balance"], f"{code} latest balance_after == current_balance")
            reconciled = acc["opening_balance"] + body["total_inflow"] - body["total_outflow"]
            assert_eq(reconciled, acc["current_balance"], f"{code} opening + inflow - outflow == current_balance")

    runner.run("TC-P5-052", group, "HR RBAC: unauth 401, cashier/barista 403 trên quản trị nhân sự/lương/lịch", tc_052)
    runner.run("TC-P5-053", group, "staff_profiles GET/PUT/PATCH & validation biên", tc_053)
    runner.run("TC-P5-054", group, "work_schedules CRUD, filter & DELETE 204/404", tc_054)
    runner.run("TC-P5-055", group, "Phạm vi xem lịch ca (team) & chấm công (strictly self) cho nhân viên", tc_055)
    runner.run("TC-P5-056", group, "Chấm công web clock-in/clock-out & tính worked_minutes", tc_056)
    runner.run("TC-P5-057", group, "Chấm công PIN nhanh tại quầy cho nhân viên khác", tc_057)
    runner.run("TC-P5-058", group, "Sai PIN trả 400 (KHÔNG 401) & không làm mất phiên web thu ngân", tc_058)
    runner.run("TC-P5-059", group, "Chặn clock-in trùng phiên mở (409 Conflict) & clock-out không phiên (400)", tc_059)
    runner.run("TC-P5-060", group, "payroll-summary: tính lương ước tính part_time & full_time chính xác", tc_060)
    runner.run("TC-P5-061", group, "payroll-summary: đối soát tổng giờ, tổng lương & loại trừ phiên đang mở", tc_061)
    runner.run("TC-P5-062", group, "Audit logs tài chính (list(iter_all_audit_logs) + details_json)", tc_062)
    runner.run("TC-P5-063", group, "Audit logs nhân sự & chấm công (details_json)", tc_063)
    runner.run("TC-P5-064", group, "Quét rò rỉ plaintext PIN & secrets trong audit_logs & HR APIs", tc_064)
    runner.run("TC-P5-065", group, "Quét rò rỉ secrets trên toàn bộ GET /api/finance/* & /api/reports/*", tc_065)
    runner.run("TC-P5-066", group, "Hồi quy nhanh Phase 0–4 endpoints", tc_066)
    runner.run("TC-P5-067", group, "Bền vững dữ liệu Phase 5 sau backend.restart() (ctx.tokens.clear())", tc_067)
    runner.run("TC-P5-068", group, "Đối soát balance_after mới nhất & bất biến sổ quỹ cả 4 tài khoản", tc_068)
