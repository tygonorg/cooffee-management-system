"""TC-P1-050..068: POS Orders, sequential invoices, VNĐ integer math, VAT, modifiers, snapshots."""

from __future__ import annotations

from common import (
    TestContext,
    TestRunner,
    alloc_name,
    assert_eq,
    assert_error_json,
    assert_status,
    assert_true,
    cancel_if_open,
    compute_expected_totals,
    create_qa_category,
    create_qa_product,
    create_qa_table,
    create_qa_zone,
    find_modifier_group,
    find_option,
    find_product_by_sku,
    find_variant,
    get_pos_menu,
    get_settings,
    open_sqlite_readonly,
    parse_invoice_seq,
    restore_settings,
    set_vat_percent,
    vn_invoice_prefix,
    vn_today_str,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "POS Orders & Math"
    state: dict = {}

    def _tokens() -> dict[str, str]:
        return ctx.ensure_demo_tokens()

    def _ensure_fixtures() -> dict:
        if "cat" not in state:
            state["cat"] = create_qa_category(ctx, "Cat Orders QA")
            state["zone"] = create_qa_zone(ctx, "Zone Orders QA")
            state["table"] = create_qa_table(ctx, state["zone"]["id"], "Bàn ORD-1")
            state["inactive_table"] = create_qa_table(ctx, state["zone"]["id"], "Bàn ORD-OFF", is_active=False)
        return state

    def tc_050() -> None:
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        prefix = vn_invoice_prefix()
        created = []
        try:
            for _ in range(3):
                r = ctx.client.request(
                    "POST",
                    "/api/orders",
                    token=_tokens()["cashier"],
                    json_body={"channel": "take_away", "items": [{"product_id": cf01["id"], "quantity": 1}]},
                )
                assert_status(r, 201)
                inv = r.json_body["invoice_number"]
                assert_true(inv.startswith(prefix), f"Mã HĐ phải bắt đầu bằng {prefix}, nhận {inv}")
                created.append(r.json_body)
            seqs = [parse_invoice_seq(o["invoice_number"]) for o in created]
            assert_eq(seqs[1], seqs[0] + 1, "Số hóa đơn phải tăng tuần tự +1")
            assert_eq(seqs[2], seqs[1] + 1, "Số hóa đơn phải tăng tuần tự +1")
            if ctx.mode == "spawned" and ctx.db_path is not None:
                with open_sqlite_readonly(ctx.db_path) as conn:
                    first_inv = conn.execute(
                        "SELECT MIN(invoice_number) FROM orders WHERE invoice_number LIKE ?",
                        (f"{prefix}%",),
                    ).fetchone()[0]
                assert_true(
                    first_inv is not None and str(first_inv).endswith("-0001"),
                    f"Đơn đầu tiên trong SQLite tạm phải kết thúc bằng -0001, nhận {first_inv!r}",
                )
        finally:
            for o in created:
                cancel_if_open(ctx, o["id"])

    def tc_051() -> None:
        fx = _ensure_fixtures()
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        tok = _tokens()["cashier"]
        o_dine = o_take = o_del = None
        try:
            r1 = ctx.client.request(
                "POST",
                "/api/orders",
                token=tok,
                json_body={"channel": "dine_in", "table_id": fx["table"]["id"], "delivery_source": "GrabFood", "items": [{"product_id": cf01["id"], "quantity": 1}]},
            )
            assert_status(r1, 201)
            o_dine = r1.json_body
            assert_eq(o_dine["channel"], "dine_in")
            assert_eq(o_dine["delivery_source"], None, "dine_in không giữ delivery_source")

            r2 = ctx.client.request(
                "POST",
                "/api/orders",
                token=tok,
                json_body={"channel": "take_away", "table_id": fx["table"]["id"], "delivery_source": "BeFood", "items": [{"product_id": cf01["id"], "quantity": 1}]},
            )
            assert_status(r2, 201)
            o_take = r2.json_body
            assert_eq(o_take["table_id"], None, "take_away không giữ table_id")
            assert_eq(o_take["delivery_source"], None, "take_away không giữ delivery_source")

            r3 = ctx.client.request(
                "POST",
                "/api/orders",
                token=tok,
                json_body={"channel": "delivery", "delivery_source": "GrabFood", "items": [{"product_id": cf01["id"], "quantity": 1}]},
            )
            assert_status(r3, 201)
            o_del = r3.json_body
            assert_eq(o_del["channel"], "delivery")
            assert_eq(o_del["delivery_source"], "GrabFood")
        finally:
            for o in (o_dine, o_take, o_del):
                if o:
                    cancel_if_open(ctx, o["id"])

    def tc_052() -> None:
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        tr01 = find_product_by_sku(menu, "TR01")
        tok = _tokens()["cashier"]
        snap = get_settings(ctx)
        vat = int(snap["vat_percent"])
        r = ctx.client.request("POST", "/api/orders", token=tok, json_body={"channel": "take_away", "items": []})
        assert_status(r, 201)
        oid = r.json_body["id"]
        try:
            r_add = ctx.client.request(
                "POST",
                f"/api/orders/{oid}/items",
                token=tok,
                json_body={"items": [{"product_id": cf01["id"], "quantity": 1}, {"product_id": tr01["id"], "quantity": 2}]},
            )
            assert_status(r_add, 200)
            exp1 = compute_expected_totals(29000 + 2 * 45000, vat_percent=vat)
            assert_eq(r_add.json_body["subtotal"], exp1["subtotal"])
            assert_eq(r_add.json_body["total_amount"], exp1["total_amount"])

            tr_item = next(i for i in r_add.json_body["items"] if i["product_id"] == tr01["id"])
            r_upd = ctx.client.request(
                "PATCH",
                f"/api/orders/{oid}/items/{tr_item['id']}",
                token=tok,
                json_body={"quantity": 3, "notes": "Ít ngọt"},
            )
            assert_status(r_upd, 200)
            exp2 = compute_expected_totals(29000 + 3 * 45000, vat_percent=vat)
            assert_eq(r_upd.json_body["subtotal"], exp2["subtotal"])
            assert_eq(r_upd.json_body["total_amount"], exp2["total_amount"])

            r_del = ctx.client.request("DELETE", f"/api/orders/{oid}/items/{tr_item['id']}", token=tok)
            assert_status(r_del, 200)
            exp3 = compute_expected_totals(29000, vat_percent=vat)
            assert_eq(r_del.json_body["subtotal"], exp3["subtotal"])
            assert_eq(r_del.json_body["total_amount"], exp3["total_amount"])
        finally:
            cancel_if_open(ctx, oid)

    def tc_053() -> None:
        menu = get_pos_menu(ctx)
        cf02 = find_product_by_sku(menu, "CF02")
        size_l = find_variant(cf02, "Size L")  # +12000
        topping = find_modifier_group(menu, "Topping")
        cheese = find_option(topping, "Kem cheese")  # +12000
        pearl = find_option(topping, "Trân châu trắng")  # +8000
        expected_unit = 35000 + 12000 + 12000 + 8000  # 67000
        r = ctx.client.request(
            "POST",
            "/api/orders",
            token=_tokens()["cashier"],
            json_body={
                "channel": "take_away",
                "items": [
                    {
                        "product_id": cf02["id"],
                        "variant_id": size_l["id"],
                        "modifier_option_ids": [cheese["id"], pearl["id"]],
                        "quantity": 2,
                    }
                ],
            },
        )
        assert_status(r, 201)
        try:
            item = r.json_body["items"][0]
            assert_eq(item["unit_price"], expected_unit)
            assert_eq(item["line_total"], expected_unit * 2)
            assert_eq(item["unit_cost_snapshot"], 0, "Phase 1 tạm lưu unit_cost_snapshot=0")
            assert_eq(item["kitchen_status"], "pending", "Phase 1 mặc định kitchen_status='pending'")
            assert_eq(len(item["modifiers"]), 2)
        finally:
            cancel_if_open(ctx, r.json_body["id"])

    def tc_054() -> None:
        snap = get_settings(ctx)
        vat = int(snap["vat_percent"])
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")  # 29,000
        # 33% of 29,000 = 9,570
        r = ctx.client.request(
            "POST",
            "/api/orders",
            token=_tokens()["cashier"],
            json_body={
                "channel": "take_away",
                "discount_type": "percent",
                "discount_value": 33,
                "items": [{"product_id": cf01["id"], "quantity": 1}],
            },
        )
        assert_status(r, 201)
        try:
            exp = compute_expected_totals(29000, "percent", 33, vat)
            assert_eq(r.json_body["discount_amount"], exp["discount_amount"])
            assert_eq(r.json_body["vat_amount"], exp["vat_amount"])
            assert_eq(r.json_body["total_amount"], exp["total_amount"])
        finally:
            cancel_if_open(ctx, r.json_body["id"])

    def tc_055() -> None:
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")  # 29,000
        # Fixed > subtotal is clamped to subtotal (consistent with backend & PosPage.tsx)
        r = ctx.client.request(
            "POST",
            "/api/orders",
            token=_tokens()["cashier"],
            json_body={
                "channel": "take_away",
                "discount_type": "fixed",
                "discount_value": 999999,
                "items": [{"product_id": cf01["id"], "quantity": 1}],
            },
        )
        assert_status(r, 201, "fixed > subtotal clamped to subtotal")
        try:
            assert_eq(r.json_body["subtotal"], 29000)
            assert_eq(r.json_body["discount_amount"], 29000, "Giảm cố định vượt subtotal được clamp về subtotal")
            assert_eq(r.json_body["vat_amount"], 0)
            assert_eq(r.json_body["total_amount"], 0)
        finally:
            cancel_if_open(ctx, r.json_body["id"])

    def tc_056() -> None:
        fx = _ensure_fixtures()
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        tok = _tokens()["cashier"]
        cases = [
            ("percent > 100", {"channel": "take_away", "discount_type": "percent", "discount_value": 101, "items": [{"product_id": cf01["id"], "quantity": 1}]}),
            ("negative discount", {"channel": "take_away", "discount_type": "fixed", "discount_value": -5000, "items": [{"product_id": cf01["id"], "quantity": 1}]}),
            ("bad discount_type", {"channel": "take_away", "discount_type": "bogo", "discount_value": 1, "items": [{"product_id": cf01["id"], "quantity": 1}]}),
            ("bad channel", {"channel": "drive_thru", "items": [{"product_id": cf01["id"], "quantity": 1}]}),
            ("quantity 0", {"channel": "take_away", "items": [{"product_id": cf01["id"], "quantity": 0}]}),
            ("inactive table", {"channel": "dine_in", "table_id": fx["inactive_table"]["id"], "items": [{"product_id": cf01["id"], "quantity": 1}]}),
            ("missing table", {"channel": "dine_in", "table_id": "missing-table", "items": [{"product_id": cf01["id"], "quantity": 1}]}),
        ]
        for label, payload in cases:
            resp = ctx.client.request("POST", "/api/orders", token=tok, json_body=payload)
            assert_status(resp, 400, label)

    def tc_057() -> None:
        orig = get_settings(ctx)
        try:
            set_vat_percent(ctx, 8, orig)
            menu = get_pos_menu(ctx)
            cf02 = find_product_by_sku(menu, "CF02")  # 35,000
            r = ctx.client.request(
                "POST",
                "/api/orders",
                token=_tokens()["cashier"],
                json_body={
                    "channel": "take_away",
                    "discount_type": "fixed",
                    "discount_value": 5000,
                    "items": [{"product_id": cf02["id"], "quantity": 1}],
                },
            )
            assert_status(r, 201)
            try:
                # (35,000 - 5,000) * 8% = 2,400 -> 32,400
                assert_eq(r.json_body["vat_percent"], 8)
                assert_eq(r.json_body["vat_amount"], 2400)
                assert_eq(r.json_body["total_amount"], 32400)
            finally:
                cancel_if_open(ctx, r.json_body["id"])
        finally:
            restore_settings(ctx, orig)

    def tc_058() -> None:
        orig = get_settings(ctx)
        oid = None
        try:
            set_vat_percent(ctx, 10, orig)
            menu = get_pos_menu(ctx)
            cf01 = find_product_by_sku(menu, "CF01")
            r = ctx.client.request(
                "POST",
                "/api/orders",
                token=_tokens()["cashier"],
                json_body={"channel": "take_away", "items": [{"product_id": cf01["id"], "quantity": 1}]},
            )
            assert_status(r, 201)
            oid = r.json_body["id"]
            assert_eq(r.json_body["vat_percent"], 10)
            assert_eq(r.json_body["vat_amount"], 2900)

            set_vat_percent(ctx, 0, orig)
            refetched = ctx.client.request("GET", f"/api/orders/{oid}", token=_tokens()["cashier"])
            assert_status(refetched, 200)
            assert_eq(refetched.json_body["vat_percent"], 10, "Đổi VAT settings không được làm thay đổi đơn đã tạo")
            assert_eq(refetched.json_body["vat_amount"], 2900)
        finally:
            if oid:
                cancel_if_open(ctx, oid)
            restore_settings(ctx, orig)

    def tc_059() -> None:
        fx = _ensure_fixtures()
        adm = _tokens()["admin"]
        csh = _tokens()["cashier"]
        req_g = ctx.client.request(
            "POST",
            "/api/modifier-groups",
            token=adm,
            json_body={
                "name": alloc_name(ctx, "Nhóm bắt buộc QA"),
                "selection_type": "single",
                "is_required": True,
                "options": [
                    {"name": "Option A", "price_adjustment": 0, "is_available": True},
                    {"name": "Option B", "price_adjustment": 5000, "is_available": True},
                    {"name": "Option Hết", "price_adjustment": 3000, "is_available": False},
                ],
            },
        )
        assert_status(req_g, 201)
        g = req_g.json_body
        opt_a, opt_b, opt_off = g["options"][0], g["options"][1], g["options"][2]

        other_g = ctx.client.request(
            "POST",
            "/api/modifier-groups",
            token=adm,
            json_body={
                "name": alloc_name(ctx, "Nhóm khác QA"),
                "selection_type": "single",
                "options": [{"name": "Khác", "price_adjustment": 1000}],
            },
        )
        assert_status(other_g, 201)
        other_opt = other_g.json_body["options"][0]

        prod = create_qa_product(
            ctx,
            fx["cat"]["id"],
            "MODVAL",
            f"Món kiểm tra Modifier {ctx.run_id}",
            30000,
            modifier_group_ids=[g["id"]],
        )
        try:
            cases = [
                ("missing required group", []),
                ("two options in single group", [opt_a["id"], opt_b["id"]]),
                ("unavailable option", [opt_off["id"]]),
                ("option from unlinked group", [opt_a["id"], other_opt["id"]]),
            ]
            for label, opt_ids in cases:
                resp = ctx.client.request(
                    "POST",
                    "/api/orders",
                    token=csh,
                    json_body={"channel": "take_away", "items": [{"product_id": prod["id"], "modifier_option_ids": opt_ids, "quantity": 1}]},
                )
                assert_status(resp, 400, label)
        finally:
            ctx.client.request("PATCH", f"/api/products/{prod['id']}/status", token=adm, json_body={"status": "inactive"})
            ctx.client.request("DELETE", f"/api/modifier-groups/{g['id']}", token=adm)
            ctx.client.request("DELETE", f"/api/modifier-groups/{other_g.json_body['id']}", token=adm)

    def tc_060() -> None:
        fx = _ensure_fixtures()
        adm = _tokens()["admin"]
        csh = _tokens()["cashier"]
        prod_oos = create_qa_product(ctx, fx["cat"]["id"], "OOS01", f"Món hết {ctx.run_id}", 20000, status="out_of_stock")
        prod_inact = create_qa_product(ctx, fx["cat"]["id"], "INA01", f"Món ngừng {ctx.run_id}", 20000, status="inactive")
        for label, pid in (("out_of_stock", prod_oos["id"]), ("inactive", prod_inact["id"])):
            r = ctx.client.request(
                "POST",
                "/api/orders",
                token=csh,
                json_body={"channel": "take_away", "items": [{"product_id": pid, "quantity": 1}]},
            )
            assert_status(r, 400, f"create order with {label}")

        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        o = ctx.client.request("POST", "/api/orders", token=csh, json_body={"channel": "take_away", "items": [{"product_id": cf01["id"], "quantity": 1}]})
        assert_status(o, 201)
        try:
            r_add = ctx.client.request(
                "POST",
                f"/api/orders/{o.json_body['id']}/items",
                token=csh,
                json_body={"items": [{"product_id": prod_oos["id"], "quantity": 1}]},
            )
            assert_status(r_add, 400, "add out_of_stock item to open order")
        finally:
            cancel_if_open(ctx, o.json_body["id"])

    def tc_061() -> None:
        fx = _ensure_fixtures()
        adm = _tokens()["admin"]
        csh = _tokens()["cashier"]
        mg = ctx.client.request(
            "POST",
            "/api/modifier-groups",
            token=adm,
            json_body={
                "name": alloc_name(ctx, "Topping Snapshot"),
                "selection_type": "multiple",
                "options": [{"name": "Kem béo gốc", "price_adjustment": 10000}],
            },
        )
        assert_status(mg, 201)
        gid = mg.json_body["id"]
        oid_opt = mg.json_body["options"][0]["id"]
        prod = create_qa_product(
            ctx,
            fx["cat"]["id"],
            "SNAP01",
            f"Món Snapshot Gốc {ctx.run_id}",
            40000,
            variants=[{"name": "Size Gốc", "price_adjustment": 5000, "is_default": True}],
            modifier_group_ids=[gid],
        )
        order = ctx.client.request(
            "POST",
            "/api/orders",
            token=csh,
            json_body={
                "channel": "take_away",
                "items": [
                    {
                        "product_id": prod["id"],
                        "variant_id": prod["variants"][0]["id"],
                        "modifier_option_ids": [oid_opt],
                        "quantity": 1,
                    }
                ],
                "payments": [{"method": "bank_transfer", "amount": 55000, "reference_code": "SNAP-TEST"}],
            },
        )
        # Note: if store VAT > 0, pay exact total by creating draft then paying
        if order.status != 201:
            draft = ctx.client.request(
                "POST",
                "/api/orders",
                token=csh,
                json_body={
                    "channel": "take_away",
                    "items": [{"product_id": prod["id"], "variant_id": prod["variants"][0]["id"], "modifier_option_ids": [oid_opt], "quantity": 1}],
                },
            )
            assert_status(draft, 201)
            order = ctx.client.request(
                "POST",
                f"/api/orders/{draft.json_body['id']}/pay",
                token=csh,
                json_body={"payments": [{"method": "bank_transfer", "amount": draft.json_body["total_amount"]}]},
            )
            assert_status(order, 200)
        order_id = order.json_body["id"]
        orig_total = order.json_body["total_amount"]

        # Mutate product, variant, and modifier heavily
        ctx.client.request(
            "PUT",
            f"/api/products/{prod['id']}",
            token=adm,
            json_body={
                "name": "MÓN ĐÃ ĐỔI TÊN",
                "base_price": 99000,
                "variants": [{"id": prod["variants"][0]["id"], "name": "Size Mới", "price_adjustment": 30000, "is_default": True}],
            },
        )
        ctx.client.request(
            "PUT",
            f"/api/modifier-groups/{gid}",
            token=adm,
            json_body={
                "name": "Topping Đã Đổi",
                "options": [{"id": oid_opt, "name": "Kem Mới", "price_adjustment": 50000}],
            },
        )
        after = ctx.client.request("GET", f"/api/orders/{order_id}", token=csh)
        assert_status(after, 200)
        item = after.json_body["items"][0]
        assert_eq(item["product_name_snapshot"], f"Món Snapshot Gốc {ctx.run_id}")
        assert_eq(item["variant_name_snapshot"], "Size Gốc")
        assert_eq(item["unit_price"], 55000)
        assert_eq(item["modifiers"][0]["group_name_snapshot"], alloc_name(ctx, "Topping Snapshot"))
        assert_eq(item["modifiers"][0]["option_name_snapshot"], "Kem béo gốc")
        assert_eq(item["modifiers"][0]["price_adjustment"], 10000)
        assert_eq(after.json_body["total_amount"], orig_total)

        # Clean up QA product/group (order history keeps snapshots safely!)
        ctx.client.request("PATCH", f"/api/products/{prod['id']}/status", token=adm, json_body={"status": "inactive"})
        ctx.client.request("DELETE", f"/api/modifier-groups/{gid}", token=adm)

    def tc_062() -> None:
        fx = _ensure_fixtures()
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        tok = _tokens()["cashier"]
        r = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={"channel": "dine_in", "table_id": fx["table"]["id"], "items": [{"product_id": cf01["id"], "quantity": 1}]},
        )
        assert_status(r, 201)
        oid = r.json_body["id"]
        try:
            u = ctx.client.request(
                "PUT",
                f"/api/orders/{oid}",
                token=tok,
                json_body={"channel": "take_away", "clear_table": True, "notes": f"Đổi mang về {ctx.run_id}", "discount_type": "fixed", "discount_value": 4000},
            )
            assert_status(u, 200)
            assert_eq(u.json_body["channel"], "take_away")
            assert_eq(u.json_body["table_id"], None)
            assert_eq(u.json_body["discount_amount"], 4000)

            tbl = ctx.client.request("GET", f"/api/tables/{fx['table']['id']}", token=tok)
            assert_eq(tbl.json_body["status"], "available", "Chuyển sang take_away phải giải phóng bàn cũ")
        finally:
            cancel_if_open(ctx, oid)

    def tc_063() -> None:
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        tok = _tokens()["cashier"]
        r = ctx.client.request("POST", "/api/orders", token=tok, json_body={"channel": "take_away", "items": [{"product_id": cf01["id"], "quantity": 1}]})
        assert_status(r, 201)
        oid = r.json_body["id"]
        item_id = r.json_body["items"][0]["id"]
        cancel_if_open(ctx, oid, "Khóa để test chặn sửa")

        for method, path, body in (
            ("PUT", f"/api/orders/{oid}", {"notes": "Sửa lậu"}),
            ("POST", f"/api/orders/{oid}/items", {"items": [{"product_id": cf01["id"], "quantity": 1}]}),
            ("PATCH", f"/api/orders/{oid}/items/{item_id}", {"quantity": 3}),
            ("DELETE", f"/api/orders/{oid}/items/{item_id}", None),
        ):
            resp = ctx.client.request(method, path, token=tok, json_body=body)
            assert_status(resp, 400, f"mutate cancelled order {method} {path}")

        nf = ctx.client.request("GET", "/api/orders/00000000-0000-0000-0000-000000000000", token=tok)
        assert_status(nf, 404, "GET unknown order")

    def tc_064() -> None:
        b_tok = _tokens()["barista"]
        assert_status(ctx.client.request("GET", "/api/orders", token=b_tok), 200, "barista GET /api/orders")
        for method, path, body in (
            ("POST", "/api/orders", {"channel": "take_away", "items": []}),
            ("PUT", "/api/orders/dummy", {"notes": "fail"}),
            ("POST", "/api/orders/dummy/items", {"items": []}),
            ("PATCH", "/api/orders/dummy/items/item", {"quantity": 2}),
            ("DELETE", "/api/orders/dummy/items/item", None),
            ("POST", "/api/orders/dummy/pay", {"payments": []}),
            ("POST", "/api/orders/dummy/cancel", {"reason": "fail"}),
            ("POST", "/api/orders/dummy/split", {"items": []}),
        ):
            resp = ctx.client.request(method, path, token=b_tok, json_body=body)
            assert_status(resp, 403, f"barista {method} {path}")

    def tc_065() -> None:
        tok = _tokens()["cashier"]
        today = vn_today_str()
        r = ctx.client.request(
            "GET",
            "/api/orders",
            token=tok,
            query={"date": today, "status": "cancelled", "channel": "take_away", "page": 0, "page_size": 500},
        )
        assert_status(r, 200)
        assert_eq(r.json_body["page"], 1, "page=0 clamp về 1")
        assert_eq(r.json_body["page_size"], 100, "page_size=500 clamp về 100")

        for label, q in (
            ("bad date", {"date": "27-12-2026"}),
            ("bad status", {"status": "shipped"}),
            ("bad channel", {"channel": "kiosk"}),
        ):
            bad = ctx.client.request("GET", "/api/orders", token=tok, query=q)
            assert_status(bad, 400, label)

    def tc_066() -> None:
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        tok = _tokens()["cashier"]
        note_tag = f"KHÁCH ĐẶC BIỆT {ctx.run_id}"
        r = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={"channel": "delivery", "delivery_source": "ShopeeFood", "notes": note_tag, "items": [{"product_id": cf01["id"], "quantity": 1}]},
        )
        assert_status(r, 201)
        oid = r.json_body["id"]
        inv = r.json_body["invoice_number"]
        try:
            by_inv = ctx.client.request("GET", "/api/orders", token=tok, query={"search": inv.lower()})
            assert_status(by_inv, 200)
            assert_true(any(x["id"] == oid for x in by_inv.json_body["items"]), "Tìm theo mã HĐ chữ thường")

            by_note = ctx.client.request("GET", "/api/orders", token=tok, query={"search": f"khách đặc biệt {ctx.run_id.lower()}"})
            assert_status(by_note, 200)
            assert_true(any(x["id"] == oid for x in by_note.json_body["items"]), "Tìm theo ghi chú tiếng Việt khác hoa/thường")
        finally:
            cancel_if_open(ctx, oid)

    def tc_067() -> None:
        menu = get_pos_menu(ctx)
        cf02 = find_product_by_sku(menu, "CF02")
        tr01 = find_product_by_sku(menu, "TR01")
        foreign_var = tr01["variants"][0]["id"]
        tok = _tokens()["cashier"]

        ok = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={"channel": "take_away", "items": [{"product_id": cf02["id"], "quantity": 1}]},
        )
        assert_status(ok, 201)
        try:
            default_var = next(v for v in cf02["variants"] if v["is_default"])
            assert_eq(ok.json_body["items"][0]["variant_id"], default_var["id"])
        finally:
            cancel_if_open(ctx, ok.json_body["id"])

        bad = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={"channel": "take_away", "items": [{"product_id": cf02["id"], "variant_id": foreign_var, "quantity": 1}]},
        )
        assert_status(bad, 400, "variant of another product")
        assert_error_json(bad)

    def tc_068() -> None:
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        tok = _tokens()["cashier"]
        r = ctx.client.request("POST", "/api/orders", token=tok, json_body={"channel": "take_away", "items": [{"product_id": cf01["id"], "quantity": 1}]})
        assert_status(r, 201)
        oid = r.json_body["id"]
        item_id = r.json_body["items"][0]["id"]
        try:
            for qty in (0, -3):
                bad = ctx.client.request("PATCH", f"/api/orders/{oid}/items/{item_id}", token=tok, json_body={"quantity": qty})
                assert_status(bad, 400, f"update item qty={qty}")
        finally:
            cancel_if_open(ctx, oid)

    runner.run("TC-P1-050", group, "Sinh invoice_number tuần tự HD-YYYYMMDD-xxxx theo giờ VN", tc_050)
    runner.run("TC-P1-051", group, "Kênh bán dine_in / take_away / delivery & delivery_source", tc_051)
    runner.run("TC-P1-052", group, "Thêm / sửa / xóa món trên đơn mở tự tính lại tổng tiền", tc_052)
    runner.run("TC-P1-053", group, "Cộng giá Size + nhiều Topping × SL, unit_cost_snapshot=0, kitchen_status=pending", tc_053)
    runner.run("TC-P1-054", group, "Giảm giá percent (%) làm tròn số nguyên VNĐ chính xác", tc_054)
    runner.run("TC-P1-055", group, "Giảm giá fixed vượt subtotal được clamp về subtotal (total=0)", tc_055)
    runner.run("TC-P1-056", group, "Validation discount/channel/quantity/table không hợp lệ (400)", tc_056)
    runner.run("TC-P1-057", group, "Tính VAT từ store_settings trên giá sau giảm (integer VNĐ)", tc_057)
    runner.run("TC-P1-058", group, "Snapshot vat_percent theo thời điểm mở đơn", tc_058)
    runner.run("TC-P1-059", group, "Validation modifier (bắt buộc / single / unavailable / sai nhóm)", tc_059)
    runner.run("TC-P1-060", group, "Chặn gọi món out_of_stock và inactive (400)", tc_060)
    runner.run("TC-P1-061", group, "Bảo toàn snapshot tên món/size/topping/giá sau khi sửa Menu", tc_061)
    runner.run("TC-P1-062", group, "Cập nhật header đơn mở & giải phóng bàn khi đổi take_away", tc_062)
    runner.run("TC-P1-063", group, "Chặn sửa/thêm/xóa món trên đơn cancelled & trả 404 đơn lạ", tc_063)
    runner.run("TC-P1-064", group, "RBAC Orders cho barista (chỉ đọc GET, 403 thao tác ghi)", tc_064)
    runner.run("TC-P1-065", group, "Bộ lọc GET /api/orders, phân trang clamp & validation query", tc_065)
    runner.run("TC-P1-066", group, "Tìm kiếm tiếng Việt không phân biệt hoa/thường trên /api/orders", tc_066)
    runner.run("TC-P1-067", group, "Tự chọn variant mặc định & chặn variant thuộc món khác", tc_067)
    runner.run("TC-P1-068", group, "Chặn cập nhật số lượng món <= 0 (400)", tc_068)
