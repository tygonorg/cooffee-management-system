"""TC-P1-014..033: Menu & Modifiers CRUD, RBAC, SKU uniqueness, Vietnamese search."""

from __future__ import annotations

from common import (
    TestContext,
    TestRunner,
    alloc_name,
    alloc_sku,
    assert_eq,
    assert_error_json,
    assert_status,
    assert_true,
    create_qa_category,
    create_qa_product,
    iter_all_audit_logs,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Menu & Modifiers"
    state: dict = {}

    def _tokens() -> dict[str, str]:
        return ctx.ensure_demo_tokens()

    def _ensure_cat_and_prod() -> tuple[dict, dict]:
        if "cat" not in state:
            state["cat"] = create_qa_category(ctx, "Danh mục QA Menu")
        if "prod" not in state:
            state["prod"] = create_qa_product(
                ctx,
                state["cat"]["id"],
                "MENU01",
                f"Cà phê muối QA {ctx.run_id}",
                42000,
                variants=[
                    {"name": "Size M", "price_adjustment": 0, "is_default": True},
                    {"name": "Size L", "price_adjustment": 10000},
                ],
            )
        return state["cat"], state["prod"]

    def tc_014() -> None:
        for method, path in (
            ("GET", "/api/menu/pos"),
            ("GET", "/api/categories"),
            ("POST", "/api/categories"),
            ("GET", "/api/products"),
            ("POST", "/api/products"),
            ("GET", "/api/modifier-groups"),
            ("POST", "/api/modifier-groups"),
        ):
            resp = ctx.client.request(method, path)
            assert_status(resp, 401, f"unauth {method} {path}")

    def tc_015() -> None:
        tokens = _tokens()
        for role in ("admin", "manager", "cashier", "barista"):
            resp = ctx.client.request("GET", "/api/menu/pos", token=tokens[role])
            assert_status(resp, 200, f"{role} GET /api/menu/pos")
            body = resp.json_body
            for key in ("categories", "products", "modifier_groups"):
                assert_true(isinstance(body.get(key), list), f"Thiếu list '{key}' trong /api/menu/pos")

    def tc_016() -> None:
        tokens = _tokens()
        # Manager creates
        c_resp = ctx.client.request(
            "POST",
            "/api/categories",
            token=tokens["manager"],
            json_body={"name": alloc_name(ctx, "Cat Temp"), "description": "Mô tả", "sort_order": 99},
        )
        assert_status(c_resp, 201, "manager POST /api/categories")
        cid = c_resp.json_body["id"]

        # Validation: empty name -> 400
        bad = ctx.client.request("POST", "/api/categories", token=tokens["admin"], json_body={"name": "   "})
        assert_status(bad, 400, "empty category name")
        assert_error_json(bad)

        # PUT & PATCH
        u_resp = ctx.client.request(
            "PUT",
            f"/api/categories/{cid}",
            token=tokens["admin"],
            json_body={"name": alloc_name(ctx, "Cat Temp Updated"), "is_active": True},
        )
        assert_status(u_resp, 200, "PUT /api/categories/{id}")
        p_resp = ctx.client.request(
            "PATCH",
            f"/api/categories/{cid}",
            token=tokens["manager"],
            json_body={"description": "Đã cập nhật PATCH"},
        )
        assert_status(p_resp, 200, "PATCH /api/categories/{id}")
        assert_eq(p_resp.json_body["description"], "Đã cập nhật PATCH")

        # 404 for unknown id
        nf = ctx.client.request(
            "PUT",
            "/api/categories/00000000-0000-0000-0000-000000000000",
            token=tokens["admin"],
            json_body={"name": "Ghost"},
        )
        assert_status(nf, 404, "PUT unknown category")

        # Delete empty category -> 204
        d_resp = ctx.client.request("DELETE", f"/api/categories/{cid}", token=tokens["admin"])
        assert_status(d_resp, 204, "DELETE empty category")

    def tc_017() -> None:
        cat, _prod = _ensure_cat_and_prod()
        tokens = _tokens()
        resp = ctx.client.request("DELETE", f"/api/categories/{cat['id']}", token=tokens["admin"])
        assert_status(resp, 409, "delete category with products")
        assert_error_json(resp)

    def tc_018() -> None:
        tokens = _tokens()
        hidden_cat = create_qa_category(ctx, "Cat Hidden", is_active=False)
        hidden_prod = create_qa_product(
            ctx,
            hidden_cat["id"],
            "HIDCAT",
            f"Món trong danh mục ẩn {ctx.run_id}",
            25000,
        )
        pos = ctx.client.request("GET", "/api/menu/pos", token=tokens["cashier"])
        assert_status(pos, 200)
        cat_ids = {c["id"] for c in pos.json_body["categories"]}
        prod_ids = {p["id"] for p in pos.json_body["products"]}
        assert_true(hidden_cat["id"] not in cat_ids, "Danh mục is_active=false không được hiện trên POS")
        assert_true(hidden_prod["id"] not in prod_ids, "Món thuộc danh mục ẩn không được hiện trên POS")
        state["hidden_cat"] = hidden_cat
        state["hidden_prod"] = hidden_prod

    def tc_019() -> None:
        tokens = _tokens()
        cr = ctx.client.request(
            "POST",
            "/api/modifier-groups",
            token=tokens["manager"],
            json_body={
                "name": alloc_name(ctx, "Sữa QA"),
                "selection_type": "single",
                "is_required": False,
                "sort_order": 50,
                "options": [
                    {"name": "Sữa tươi", "price_adjustment": 0, "sort_order": 1},
                    {"name": "Sữa yến mạch", "price_adjustment": 10000, "sort_order": 2},
                ],
            },
        )
        assert_status(cr, 201, "POST /api/modifier-groups")
        gid = cr.json_body["id"]
        keep_opt = cr.json_body["options"][0]

        up = ctx.client.request(
            "PUT",
            f"/api/modifier-groups/{gid}",
            token=tokens["admin"],
            json_body={
                "selection_type": "multiple",
                "options": [
                    {"id": keep_opt["id"], "name": "Sữa tươi nguyên kem", "price_adjustment": 2000, "sort_order": 1},
                    {"name": "Sữa hạnh nhân", "price_adjustment": 12000, "sort_order": 2},
                ],
            },
        )
        assert_status(up, 200, "PUT /api/modifier-groups/{id}")
        opts = up.json_body["options"]
        assert_eq(up.json_body["selection_type"], "multiple")
        assert_eq(len(opts), 2)
        kept = next((o for o in opts if o["id"] == keep_opt["id"]), None)
        assert_true(kept is not None, "Option giữ ID cũ phải được cập nhật tại chỗ")
        assert_eq(kept["price_adjustment"], 2000)

        pa = ctx.client.request(
            "PATCH",
            f"/api/modifier-groups/{gid}",
            token=tokens["manager"],
            json_body={"is_required": True},
        )
        assert_status(pa, 200, "PATCH /api/modifier-groups/{id}")
        assert_eq(pa.json_body["is_required"], True)

        dl = ctx.client.request("DELETE", f"/api/modifier-groups/{gid}", token=tokens["admin"])
        assert_status(dl, 204, "DELETE /api/modifier-groups/{id}")

    def tc_020() -> None:
        tok = _tokens()["admin"]
        r1 = ctx.client.request("POST", "/api/modifier-groups", token=tok, json_body={"name": "  "})
        assert_status(r1, 400, "empty modifier group name")
        r2 = ctx.client.request(
            "POST",
            "/api/modifier-groups",
            token=tok,
            json_body={"name": "Test Bad Type", "selection_type": "triple"},
        )
        assert_status(r2, 400, "invalid selection_type")
        r3 = ctx.client.request(
            "POST",
            "/api/modifier-groups",
            token=tok,
            json_body={"name": "Test Bad Opt", "options": [{"name": "   ", "price_adjustment": 0}]},
        )
        assert_status(r3, 400, "empty modifier option name")

    def tc_021() -> None:
        cat, _ = _ensure_cat_and_prod()
        tok = _tokens()["manager"]
        sku_lower = alloc_sku(ctx, "DEFV").lower()
        resp = ctx.client.request(
            "POST",
            "/api/products",
            token=tok,
            json_body={
                "category_id": cat["id"],
                "sku": f"  {sku_lower}  ",
                "name": f"Trà sữa nướng QA {ctx.run_id}",
                "base_price": 40000,
                "variants": [
                    {"name": "Size M", "price_adjustment": 0},
                    {"name": "Size L", "price_adjustment": 8000},
                ],
            },
        )
        assert_status(resp, 201, "create product auto uppercase SKU & default variant")
        body = resp.json_body
        assert_eq(body["sku"], sku_lower.upper())
        assert_true(body["variants"][0]["is_default"] is True, "Variant đầu phải tự thành is_default=true")
        state["prod_defv"] = body

    def tc_022() -> None:
        cat, prod = _ensure_cat_and_prod()
        tok = _tokens()["admin"]
        dup_create = ctx.client.request(
            "POST",
            "/api/products",
            token=tok,
            json_body={
                "category_id": cat["id"],
                "sku": prod["sku"].lower(),
                "name": "Trùng SKU",
                "base_price": 30000,
            },
        )
        assert_status(dup_create, 409, "duplicate SKU create")
        assert_error_json(dup_create)

        if "prod_defv" in state:
            dup_update = ctx.client.request(
                "PUT",
                f"/api/products/{state['prod_defv']['id']}",
                token=tok,
                json_body={"sku": prod["sku"].lower()},
            )
            assert_status(dup_update, 409, "duplicate SKU update")

    def tc_023() -> None:
        cat, _ = _ensure_cat_and_prod()
        tok = _tokens()["admin"]
        cases = [
            ("negative base_price", {"category_id": cat["id"], "sku": alloc_sku(ctx, "NEG1"), "name": "Âm", "base_price": -1}),
            (
                "negative adjusted variant price",
                {
                    "category_id": cat["id"],
                    "sku": alloc_sku(ctx, "NEG2"),
                    "name": "Âm variant",
                    "base_price": 10000,
                    "variants": [{"name": "Tiny", "price_adjustment": -15000}],
                },
            ),
            ("invalid status", {"category_id": cat["id"], "sku": alloc_sku(ctx, "BADST"), "name": "Sai ST", "base_price": 10000, "status": "deleted"}),
            ("missing category", {"category_id": "missing-cat-id", "sku": alloc_sku(ctx, "NOCAT"), "name": "No Cat", "base_price": 10000}),
            ("missing modifier group", {"category_id": cat["id"], "sku": alloc_sku(ctx, "NOMOD"), "name": "No Mod", "base_price": 10000, "modifier_group_ids": ["missing-mod-id"]}),
            ("empty name", {"category_id": cat["id"], "sku": alloc_sku(ctx, "NONAME"), "name": "   ", "base_price": 10000}),
            ("empty sku", {"category_id": cat["id"], "sku": "   ", "name": "No SKU", "base_price": 10000}),
        ]
        for label, payload in cases:
            resp = ctx.client.request("POST", "/api/products", token=tok, json_body=payload)
            assert_status(resp, 400, label)

    def tc_024() -> None:
        _, prod = _ensure_cat_and_prod()
        tok = _tokens()["admin"]
        u = ctx.client.request(
            "PUT",
            f"/api/products/{prod['id']}",
            token=tok,
            json_body={"name": f"Cà phê muối Đặc Biệt {ctx.run_id}", "base_price": 45000},
        )
        assert_status(u, 200, "PUT /api/products/{id}")
        assert_eq(u.json_body["base_price"], 45000)

        p = ctx.client.request(
            "PATCH",
            f"/api/products/{prod['id']}",
            token=tok,
            json_body={"description": "Mô tả đã PATCH"},
        )
        assert_status(p, 200, "PATCH /api/products/{id}")

        g = ctx.client.request("GET", f"/api/products/{prod['id']}", token=_tokens()["cashier"])
        assert_status(g, 200, "GET /api/products/{id}")
        assert_eq(g.json_body["name"], f"Cà phê muối Đặc Biệt {ctx.run_id}")
        assert_eq(g.json_body["description"], "Mô tả đã PATCH")

        nf = ctx.client.request("GET", "/api/products/00000000-0000-0000-0000-000000000000", token=tok)
        assert_status(nf, 404, "GET unknown product")

    def tc_025() -> None:
        _, prod = _ensure_cat_and_prod()
        tokens = _tokens()
        r1 = ctx.client.request(
            "PATCH",
            f"/api/products/{prod['id']}/status",
            token=tokens["barista"],
            json_body={"status": "out_of_stock"},
        )
        assert_status(r1, 200, "barista set out_of_stock")
        assert_eq(r1.json_body["status"], "out_of_stock")

        bad = ctx.client.request(
            "PATCH",
            f"/api/products/{prod['id']}/status",
            token=tokens["barista"],
            json_body={"status": "archived"},
        )
        assert_status(bad, 400, "invalid status toggle")

        r2 = ctx.client.request(
            "PATCH",
            f"/api/products/{prod['id']}/status",
            token=tokens["barista"],
            json_body={"status": "available"},
        )
        assert_status(r2, 200, "barista restore available")
        assert_eq(r2.json_body["status"], "available")

    def tc_026() -> None:
        cat, prod = _ensure_cat_and_prod()
        b_tok = _tokens()["barista"]
        checks = [
            ("POST", "/api/categories", {"name": "Barista Fail"}),
            ("PUT", f"/api/categories/{cat['id']}", {"name": "Fail"}),
            ("DELETE", f"/api/categories/{cat['id']}", None),
            ("POST", "/api/products", {"category_id": cat["id"], "sku": alloc_sku(ctx, "BFAIL"), "name": "Fail", "base_price": 1000}),
            ("PUT", f"/api/products/{prod['id']}", {"base_price": 99999}),
            ("PATCH", f"/api/products/{prod['id']}", {"name": "Fail"}),
            ("POST", "/api/modifier-groups", {"name": "Barista Fail"}),
        ]
        for method, path, body in checks:
            resp = ctx.client.request(method, path, token=b_tok, json_body=body)
            assert_status(resp, 403, f"barista {method} {path}")

    def tc_027() -> None:
        cat, prod = _ensure_cat_and_prod()
        c_tok = _tokens()["cashier"]
        checks = [
            ("POST", "/api/categories", {"name": "Cashier Fail"}),
            ("PUT", f"/api/categories/{cat['id']}", {"name": "Fail"}),
            ("DELETE", f"/api/categories/{cat['id']}", None),
            ("POST", "/api/products", {"category_id": cat["id"], "sku": alloc_sku(ctx, "CFAIL"), "name": "Fail", "base_price": 1000}),
            ("PUT", f"/api/products/{prod['id']}", {"base_price": 99999}),
            ("PATCH", f"/api/products/{prod['id']}/status", {"status": "out_of_stock"}),
            ("POST", "/api/modifier-groups", {"name": "Cashier Fail"}),
        ]
        for method, path, body in checks:
            resp = ctx.client.request(method, path, token=c_tok, json_body=body)
            assert_status(resp, 403, f"cashier {method} {path}")

    def tc_028() -> None:
        tok = _tokens()["cashier"]
        for term, expected_substring in (
            ("CÀ PHÊ", "cà phê"),
            ("trà đào", "trà đào"),
            ("bạc xỉu", "bạc xỉu"),
            ("ĐÀO", "đào"),
            ("cf02", "cà phê sữa đá"),
        ):
            resp = ctx.client.request("GET", "/api/products", token=tok, query={"search": term})
            assert_status(resp, 200, f"GET /api/products?search={term}")
            items = resp.json_body
            assert_true(len(items) >= 1, f"Tìm kiếm '{term}' phải trả ít nhất 1 món")
            assert_true(
                any(expected_substring in (p["name"].lower() + " " + p["sku"].lower()) for p in items),
                f"Kết quả tìm '{term}' không chứa '{expected_substring}'",
            )

    def tc_029() -> None:
        cat, prod = _ensure_cat_and_prod()
        tok = _tokens()["cashier"]
        resp = ctx.client.request(
            "GET",
            "/api/products",
            token=tok,
            query={"category_id": cat["id"], "status": "available"},
        )
        assert_status(resp, 200, "filter products by category & status")
        ids = {p["id"] for p in resp.json_body}
        assert_true(prod["id"] in ids, "Bộ lọc không trả đúng sản phẩm vừa tạo")

        bad = ctx.client.request("GET", "/api/products", token=tok, query={"status": "bad_status"})
        assert_status(bad, 400, "invalid status query filter")

    def tc_030() -> None:
        _, prod = _ensure_cat_and_prod()
        tokens = _tokens()
        # Out of stock stays visible in POS bundle
        ctx.client.request(
            "PATCH",
            f"/api/products/{prod['id']}/status",
            token=tokens["barista"],
            json_body={"status": "out_of_stock"},
        )
        pos1 = ctx.client.request("GET", "/api/menu/pos", token=tokens["cashier"])
        assert_status(pos1, 200)
        assert_true(
            any(p["id"] == prod["id"] and p["status"] == "out_of_stock" for p in pos1.json_body["products"]),
            "Món out_of_stock vẫn phải hiện trên POS với status='out_of_stock'",
        )

        # Inactive is hidden from POS bundle
        ctx.client.request(
            "PATCH",
            f"/api/products/{prod['id']}/status",
            token=tokens["admin"],
            json_body={"status": "inactive"},
        )
        pos2 = ctx.client.request("GET", "/api/menu/pos", token=tokens["cashier"])
        assert_status(pos2, 200)
        assert_true(
            all(p["id"] != prod["id"] for p in pos2.json_body["products"]),
            "Món inactive phải bị ẩn khỏi /api/menu/pos",
        )
        # Restore to available
        ctx.client.request(
            "PATCH",
            f"/api/products/{prod['id']}/status",
            token=tokens["admin"],
            json_body={"status": "available"},
        )

    def tc_031() -> None:
        actions = {log["action"] for log in iter_all_audit_logs(ctx.client, _tokens()["admin"])}
        for required in (
            "category.create",
            "category.update",
            "category.delete",
            "product.create",
            "product.update",
            "product.status",
            "modifier_group.create",
            "modifier_group.update",
            "modifier_group.delete",
        ):
            assert_true(required in actions, f"Thiếu audit action '{required}'")

    def tc_032() -> None:
        hidden_cat = state.get("hidden_cat")
        if hidden_cat is None:
            hidden_cat = create_qa_category(ctx, "Cat IncludeInactive", is_active=False)
        resp = ctx.client.request(
            "GET",
            "/api/categories",
            token=_tokens()["admin"],
            query={"include_inactive": "true"},
        )
        assert_status(resp, 200)
        assert_true(
            any(c["id"] == hidden_cat["id"] for c in resp.json_body),
            "include_inactive=true phải trả danh mục đang ẩn",
        )

        resp_active = ctx.client.request(
            "GET",
            "/api/categories",
            token=_tokens()["admin"],
            query={"include_inactive": "false"},
        )
        assert_status(resp_active, 200)
        assert_true(
            all(c["id"] != hidden_cat["id"] for c in resp_active.json_body),
            "include_inactive=false không được trả danh mục đang ẩn",
        )

    def tc_033() -> None:
        _, prod = _ensure_cat_and_prod()
        resp = ctx.client.request(
            "PUT",
            f"/api/products/{prod['id']}",
            token=_tokens()["admin"],
            json_body={"sku": prod["sku"].lower(), "description": "Giữ nguyên SKU"},
        )
        assert_status(resp, 200, "update product keeping same SKU")
        assert_eq(resp.json_body["sku"], prod["sku"])

    runner.run("TC-P1-014", group, "Chặn unauthenticated (401) trên toàn bộ API Menu", tc_014)
    runner.run("TC-P1-015", group, "GET /api/menu/pos mở cho cả 4 vai trò", tc_015)
    runner.run("TC-P1-016", group, "CRUD Category (POST/PUT/PATCH/DELETE) & validation/404", tc_016)
    runner.run("TC-P1-017", group, "Chặn xóa danh mục đang còn món (409 Conflict)", tc_017)
    runner.run("TC-P1-018", group, "Danh mục ẩn & món thuộc danh mục ẩn bị loại khỏi /api/menu/pos", tc_018)
    runner.run("TC-P1-019", group, "CRUD Modifier Group & bảo toàn ID option cũ khi update", tc_019)
    runner.run("TC-P1-020", group, "Validation Modifier Group (tên rỗng, selection_type sai, option rỗng)", tc_020)
    runner.run("TC-P1-021", group, "Tạo món tự chuẩn hóa SKU uppercase & variant đầu is_default", tc_021)
    runner.run("TC-P1-022", group, "Chặn trùng SKU không phân biệt hoa/thường (409 Conflict)", tc_022)
    runner.run("TC-P1-023", group, "Validation giá âm, variant âm, status/category/modifier sai (400)", tc_023)
    runner.run("TC-P1-024", group, "Cập nhật món qua PUT/PATCH & GET chi tiết / 404", tc_024)
    runner.run("TC-P1-025", group, "Barista đổi trạng thái available ↔ out_of_stock & validation status", tc_025)
    runner.run("TC-P1-026", group, "RBAC barista bị 403 khi tạo/sửa giá/xóa menu & modifiers", tc_026)
    runner.run("TC-P1-027", group, "RBAC cashier bị 403 trên mọi thao tác ghi Menu kể cả /status", tc_027)
    runner.run("TC-P1-028", group, "Tìm kiếm tiếng Việt không phân biệt hoa/thường (CÀ PHÊ, trà đào, bạc xỉu)", tc_028)
    runner.run("TC-P1-029", group, "Lọc products theo category_id & status / chặn status sai", tc_029)
    runner.run("TC-P1-030", group, "POS hiện món out_of_stock nhưng ẩn món inactive", tc_030)
    runner.run("TC-P1-031", group, "Audit logs ghi nhận đầy đủ thao tác Menu & Modifiers", tc_031)
    runner.run("TC-P1-032", group, "Tham số include_inactive trên GET /api/categories", tc_032)
    runner.run("TC-P1-033", group, "Cho phép cập nhật món giữ nguyên đúng SKU của chính nó", tc_033)
