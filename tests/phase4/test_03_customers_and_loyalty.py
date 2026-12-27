"""TC-P4-017..029: Customers CRUD, phone normalization, lookup, Unicode search, RBAC & adjust-points."""

from __future__ import annotations

from common import (
    TestContext,
    TestRunner,
    adjust_qa_points,
    assert_eq,
    assert_error_json,
    assert_status,
    assert_true,
    build_order_item,
    create_qa_customer,
    get_pos_menu,
    make_unique_phone,
    normalize_phone_expected,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Customers & Loyalty"
    seed_base = abs(hash(ctx.run_id)) % 8000000 + 100000

    state = {
        "c_main": None,
        "c_second": None,
    }

    def tc_017() -> None:
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        sample_id = ctx.client.request("GET", "/api/customers", token=admin_tok).json_body["items"][0]["id"]
        calls = [
            ("GET", "/api/customers", None),
            ("GET", "/api/customers/lookup?phone=0909000001", None),
            ("POST", "/api/customers", {"phone": make_unique_phone(seed_base + 99), "full_name": "Blocked"}),
            ("GET", f"/api/customers/{sample_id}", None),
            ("PATCH", f"/api/customers/{sample_id}", {"full_name": "Blocked"}),
            ("POST", f"/api/customers/{sample_id}/adjust-points", {"points_delta": 10, "note": "Blocked"}),
        ]
        for method, path, body in calls:
            unauth = ctx.client.request(method, path, json_body=body)
            assert_status(unauth, 401, f"unauth {method} {path}")
            bar = ctx.client.request(method, path, token=barista_tok, json_body=body)
            assert_status(bar, 403, f"barista {method} {path}")

    def tc_018() -> None:
        raw_phone = f" 097-{seed_base:07d} "
        # Ensure total digits == 10 by formatting cleanly with separators
        clean = make_unique_phone(seed_base + 1)
        formatted = f"({clean[:4]}) {clean[4:7]}-{clean[7:10]}."
        _ = raw_phone
        created = create_qa_customer(
            ctx,
            formatted,
            f"Đặng Thu Hương QA {ctx.run_id}",
            birthday="1998-07-25",
            notes="Ưa thích ít đường đá riêng",
            role="cashier",
        )
        assert_eq(created["phone"], normalize_phone_expected(formatted), "Chuẩn hóa SĐT phải bỏ dấu/khoảng trắng")
        assert_eq(created["phone"], clean, "SĐT sau chuẩn hóa không khớp")
        assert_eq(created["tier"], "member", "Khách mới phải ở hạng member")
        assert_eq(created["points_balance"], 0, "Khách mới phải có 0 điểm")
        assert_eq(created["lifetime_points"], 0, "Khách mới phải có 0 lifetime_points")
        assert_eq(created["total_spent"], 0, "Khách mới phải có 0 total_spent")
        assert_eq(created["visit_count"], 0, "Khách mới phải có 0 visit_count")
        assert_eq(created["birthday"], "1998-07-25", "Sai birthday")
        assert_true(created["is_active"] is True, "Khách mới phải active")
        state["c_main"] = created

    def tc_019() -> None:
        c_main = state["c_main"]
        assert_true(c_main is not None, "Cần khách c_main từ TC-P4-018")
        tok = ctx.ensure_demo_tokens()["admin"]
        spaced_dup = f"{c_main['phone'][:4]} - {c_main['phone'][4:7]} {c_main['phone'][7:]}"
        resp = ctx.client.request(
            "POST",
            "/api/customers",
            token=tok,
            json_body={"phone": spaced_dup, "full_name": "Khách trùng SĐT"},
        )
        assert_status(resp, 409, "Trùng SĐT sau chuẩn hóa phải trả 409")
        assert_error_json(resp, "duplicate phone create")

        second = create_qa_customer(ctx, make_unique_phone(seed_base + 2), f"Bùi Quốc Bảo QA {ctx.run_id}")
        state["c_second"] = second
        upd_dup = ctx.client.request(
            "PATCH",
            f"/api/customers/{second['id']}",
            token=tok,
            json_body={"phone": spaced_dup},
        )
        assert_status(upd_dup, 409, "Sửa sang SĐT khách khác phải trả 409")
        assert_error_json(upd_dup, "duplicate phone update")

    def tc_020() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        bad_payloads = [
            {"phone": "", "full_name": "Tên hợp lệ"},
            {"phone": "090123", "full_name": "Quá ngắn"},
            {"phone": "09012abc89", "full_name": "Có chữ"},
            {"phone": "01234567890123456", "full_name": "Quá dài"},
            {"phone": make_unique_phone(seed_base + 3), "full_name": "   "},
            {"phone": make_unique_phone(seed_base + 3), "full_name": "Sai ngày sinh", "birthday": "25/07/1998"},
        ]
        for idx, body in enumerate(bad_payloads):
            resp = ctx.client.request("POST", "/api/customers", token=tok, json_body=body)
            assert_status(resp, 400, f"bad create customer #{idx}")
            assert_error_json(resp, f"bad create customer #{idx}")

    def tc_021() -> None:
        c_main = state["c_main"]
        assert_true(c_main is not None, "Cần khách c_main")
        tok = ctx.ensure_demo_tokens()["cashier"]
        p = c_main["phone"]
        found = ctx.client.request(
            "GET",
            "/api/customers/lookup",
            token=tok,
            query={"phone": f"{p[:3]} {p[3:6]}-{p[6:]}"},
        )
        assert_status(found, 200, "GET /api/customers/lookup found")
        assert_true(found.json_body["customer"] is not None, "Lookup phải tìm thấy khách sau chuẩn hóa SĐT")
        assert_eq(found.json_body["customer"]["id"], c_main["id"], "Lookup sai customer.id")

        missing = ctx.client.request(
            "GET",
            "/api/customers/lookup",
            token=tok,
            query={"phone": "0999888776"},
        )
        assert_status(missing, 200, "Lookup không thấy vẫn phải trả 200")
        assert_true(missing.json_body["customer"] is None, "Lookup không thấy phải trả customer: null")

        blank = ctx.client.request("GET", "/api/customers/lookup", token=tok, query={"phone": "   "})
        assert_status(blank, 200, "Lookup rỗng trả 200")
        assert_true(blank.json_body["customer"] is None, "Lookup rỗng phải trả customer: null")

    def tc_022() -> None:
        tok = ctx.ensure_demo_tokens()["cashier"]
        res_lower = ctx.client.request("GET", "/api/customers", token=tok, query={"search": "đặng thu hương"})
        assert_status(res_lower, 200, "search lowercase Vietnamese")
        assert_true(
            any(c["id"] == state["c_main"]["id"] for c in res_lower.json_body["items"]),
            "Tìm kiếm tiếng Việt thường phải khớp tên có dấu hoa",
        )
        res_upper = ctx.client.request("GET", "/api/customers", token=tok, query={"search": "THẢO VY"})
        assert_status(res_upper, 200, "search uppercase Vietnamese")
        assert_true(
            any(c["phone"] == "0909000001" for c in res_upper.json_body["items"]),
            "Tìm kiếm tiếng Việt HOA phải khớp Nguyễn Thảo Vy",
        )
        res_gold = ctx.client.request("GET", "/api/customers", token=tok, query={"tier": "gold"})
        assert_status(res_gold, 200, "filter tier=gold")
        assert_true(all(c["tier"] == "gold" for c in res_gold.json_body["items"]), "Lọc tier=gold sai")

        bad_tier = ctx.client.request("GET", "/api/customers", token=tok, query={"tier": "diamond"})
        assert_status(bad_tier, 400, "tier không hợp lệ phải trả 400")
        bad_bool = ctx.client.request("GET", "/api/customers", token=tok, query={"is_active": "maybe"})
        assert_status(bad_bool, 400, "is_active không hợp lệ phải trả 400")

        # Pagination clamp
        paged = ctx.client.request("GET", "/api/customers", token=tok, query={"page": 0, "page_size": 500})
        assert_status(paged, 200, "pagination clamp")
        assert_eq(paged.json_body["page"], 1, "page=0 phải clamp về 1")
        assert_eq(paged.json_body["page_size"], 100, "page_size=500 phải clamp về 100")

    def tc_023() -> None:
        tok = ctx.ensure_demo_tokens()["cashier"]
        c_main = state["c_main"]
        detail = ctx.client.request("GET", f"/api/customers/{c_main['id']}", token=tok)
        assert_status(detail, 200, "GET /api/customers/{id}")
        body = detail.json_body
        assert_eq(body["id"], c_main["id"], "Chi tiết sai id")
        for key in ("recent_orders", "favorite_products", "loyalty_transactions"):
            assert_true(isinstance(body.get(key), list), f"Thiếu list {key} trong CustomerDetail")

        not_found = ctx.client.request("GET", "/api/customers/00000000-0000-0000-0000-000000000000", token=tok)
        assert_status(not_found, 404, "Khách không tồn tại phải trả 404")

    def tc_024() -> None:
        c_main = state["c_main"]
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        # Cashier can update basic fields & send unchanged is_active=true
        ok_resp = ctx.client.request(
            "PUT",
            f"/api/customers/{c_main['id']}",
            token=cashier_tok,
            json_body={
                "notes": "Cập nhật bởi thu ngân",
                "clear_birthday": True,
                "is_active": True,
            },
        )
        assert_status(ok_resp, 200, "cashier update basic profile")
        assert_eq(ok_resp.json_body["notes"], "Cập nhật bởi thu ngân", "notes chưa cập nhật")
        assert_true(ok_resp.json_body["birthday"] is None, "clear_birthday=true phải xóa ngày sinh")

        # Cashier CANNOT deactivate/lock customer
        deny_resp = ctx.client.request(
            "PATCH",
            f"/api/customers/{c_main['id']}",
            token=cashier_tok,
            json_body={"is_active": False},
        )
        assert_status(deny_resp, 403, "cashier khóa khách hàng phải trả 403")

    def tc_025() -> None:
        c_second = state["c_second"]
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        lock_resp = ctx.client.request(
            "PATCH",
            f"/api/customers/{c_second['id']}",
            token=mgr_tok,
            json_body={"is_active": False},
        )
        assert_status(lock_resp, 200, "manager khóa khách hàng")
        assert_true(lock_resp.json_body["is_active"] is False, "is_active phải là false")

        inactive_list = ctx.client.request("GET", "/api/customers", token=mgr_tok, query={"is_active": "false"})
        assert_status(inactive_list, 200, "filter is_active=false")
        assert_true(
            any(c["id"] == c_second["id"] for c in inactive_list.json_body["items"]),
            "Khách bị khóa phải hiện khi lọc is_active=false",
        )

        # Inactive customer blocked on POS order
        menu = get_pos_menu(ctx)
        prod = menu["products"][0]
        item, _ = build_order_item(menu, prod, qty=1)
        blocked_order = ctx.client.request(
            "POST",
            "/api/orders",
            token=cashier_tok,
            json_body={"channel": "take_away", "customer_id": c_second["id"], "items": [item]},
        )
        assert_status(blocked_order, 400, "Đơn gắn khách bị khóa phải trả 400")

        # Unlock again
        unlock_resp = ctx.client.request(
            "PATCH",
            f"/api/customers/{c_second['id']}",
            token=mgr_tok,
            json_body={"is_active": True},
        )
        assert_status(unlock_resp, 200, "manager mở lại khách hàng")
        assert_true(unlock_resp.json_body["is_active"] is True, "is_active phải về true")

    def tc_026() -> None:
        c_main = state["c_main"]
        for role in ("cashier", "barista"):
            tok = ctx.ensure_demo_tokens()[role]
            resp = ctx.client.request(
                "POST",
                f"/api/customers/{c_main['id']}/adjust-points",
                token=tok,
                json_body={"points_delta": 10, "note": "Thử vượt quyền"},
            )
            assert_status(resp, 403, f"{role} không được adjust-points")
        unauth = ctx.client.request(
            "POST",
            f"/api/customers/{c_main['id']}/adjust-points",
            json_body={"points_delta": 10, "note": "No auth"},
        )
        assert_status(unauth, 401, "unauth adjust-points phải trả 401")

    def tc_027() -> None:
        c_main = state["c_main"]
        plus = adjust_qa_points(ctx, c_main["id"], 50, "Thưởng khai trương QA", role="manager")
        assert_eq(plus["customer"]["points_balance"], 50, "Sau +50 points_balance phải 50")
        assert_eq(plus["customer"]["lifetime_points"], 50, "Sau +50 lifetime_points phải 50")
        assert_eq(plus["transaction"]["tx_type"], "manual_adjust", "tx_type phải manual_adjust")
        assert_eq(plus["transaction"]["points_delta"], 50, "points_delta phải +50")
        assert_eq(plus["transaction"]["balance_after"], 50, "balance_after phải 50")
        assert_true(bool(plus["transaction"]["created_by_name"]), "Phải lưu created_by_name")

        minus = adjust_qa_points(ctx, c_main["id"], -15, "Điều chỉnh nhập nhầm", role="admin")
        assert_eq(minus["customer"]["points_balance"], 35, "Sau -15 points_balance phải 35")
        assert_eq(minus["customer"]["lifetime_points"], 50, "Trừ điểm không giảm lifetime_points")
        assert_eq(minus["transaction"]["tx_type"], "manual_adjust", "tx_type phải manual_adjust")
        assert_eq(minus["transaction"]["points_delta"], -15, "points_delta phải -15")
        assert_eq(minus["transaction"]["balance_after"], 35, "balance_after phải 35")

    def tc_028() -> None:
        c_main = state["c_main"]
        tok = ctx.ensure_demo_tokens()["admin"]
        over_deduct = ctx.client.request(
            "POST",
            f"/api/customers/{c_main['id']}/adjust-points",
            token=tok,
            json_body={"points_delta": -36, "note": "Cố trừ âm điểm"},
        )
        assert_status(over_deduct, 400, "Trừ vượt số dư phải trả 400")
        assert_error_json(over_deduct, "negative balance adjust")
        # Confirm balance remained untouched (35)
        after = ctx.client.request("GET", f"/api/customers/{c_main['id']}", token=tok).json_body
        assert_eq(after["points_balance"], 35, "Số dư điểm không được đổi sau lỗi 400")

        zero_delta = ctx.client.request(
            "POST",
            f"/api/customers/{c_main['id']}/adjust-points",
            token=tok,
            json_body={"points_delta": 0, "note": "Không đổi"},
        )
        assert_status(zero_delta, 400, "points_delta=0 phải trả 400")

        empty_note = ctx.client.request(
            "POST",
            f"/api/customers/{c_main['id']}/adjust-points",
            token=tok,
            json_body={"points_delta": 5, "note": "   "},
        )
        assert_status(empty_note, 400, "note rỗng phải trả 400")

        missing = ctx.client.request(
            "POST",
            "/api/customers/00000000-0000-0000-0000-000000000000/adjust-points",
            token=tok,
            json_body={"points_delta": 5, "note": "Khách lạ"},
        )
        assert_status(missing, 404, "adjust-points khách lạ phải trả 404")

    def tc_029() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request("GET", "/api/customers", token=tok, query={"page_size": 1})
        assert_status(resp, 200, "GET /api/customers summary check")
        s = resp.json_body["summary"]
        assert_eq(
            s["total_customers"],
            s["member_count"] + s["silver_count"] + s["gold_count"],
            "summary.total_customers phải bằng tổng member + silver + gold",
        )
        assert_true(resp.json_body["total"] == s["total_customers"], "total phải khớp summary.total_customers")
        assert_eq(len(resp.json_body["items"]), 1, "page_size=1 trả đúng 1 khách")

    runner.run("TC-P4-017", group, "RBAC /api/customers*: unauth 401 & barista 403", tc_017)
    runner.run("TC-P4-018", group, "Cashier tạo khách & chuẩn hóa SĐT bỏ dấu/khoảng trắng", tc_018)
    runner.run("TC-P4-019", group, "Chặn trùng SĐT sau chuẩn hóa (409 Conflict) khi tạo/sửa", tc_019)
    runner.run("TC-P4-020", group, "Validation tạo khách (SĐT sai, tên rỗng, birthday sai)", tc_020)
    runner.run("TC-P4-021", group, "GET /api/customers/lookup?phone=... trả customer hoặc null", tc_021)
    runner.run("TC-P4-022", group, "Tìm kiếm Unicode tiếng Việt, lọc tier/is_active & clamp", tc_022)
    runner.run("TC-P4-023", group, "GET /api/customers/{id} trả đủ trường chi tiết & 404", tc_023)
    runner.run("TC-P4-024", group, "RBAC cashier sửa hồ sơ cơ bản ok nhưng khóa khách bị 403", tc_024)
    runner.run("TC-P4-025", group, "Manager khóa/mở khách & chặn gắn khách bị khóa vào đơn", tc_025)
    runner.run("TC-P4-026", group, "RBAC adjust-points: unauth 401, cashier/barista 403", tc_026)
    runner.run("TC-P4-027", group, "Admin/manager adjust-points cộng/trừ & ghi manual_adjust", tc_027)
    runner.run("TC-P4-028", group, "Validation adjust-points (chặn âm điểm, delta=0, note rỗng)", tc_028)
    runner.run("TC-P4-029", group, "Đối soát summary KPI khách hàng theo hạng thành viên", tc_029)
