"""TC-P0-041..052: RBAC matrix & anti-privilege-escalation checks."""

from __future__ import annotations

from typing import Dict

from common import (
    TestContext,
    TestRunner,
    assert_eq,
    assert_status,
    assert_true,
)


def _valid_settings_payload(name: str = "RBAC Test Store") -> Dict[str, object]:
    return {
        "store_name": name,
        "address": "1 Test",
        "phone": "0900000000",
        "bank_bin": "970422",
        "bank_account_no": "0900000000",
        "bank_account_name": "TEST",
        "vat_percent": 0,
        "receipt_paper_width": "80mm",
        "receipt_footer": "Thanks",
        "timezone": "Asia/Ho_Chi_Minh",
    }


def _assert_all_users_endpoints_forbidden(ctx: TestContext, token: str, target_id: str, role_name: str) -> None:
    calls = [
        ("GET", "/api/users", None),
        (
            "POST",
            "/api/users",
            {
                "username": ctx.alloc_username(f"{role_name}hack"),
                "full_name": "Unauthorized Create",
                "role": "cashier",
                "password": "Password123",
            },
        ),
        ("GET", f"/api/users/{target_id}", None),
        ("PUT", f"/api/users/{target_id}", {"full_name": "Hacked"}),
        ("PATCH", f"/api/users/{target_id}", {"full_name": "Hacked"}),
        ("PATCH", f"/api/users/{target_id}/status", {"is_active": False}),
        ("POST", f"/api/users/{target_id}/password", {"password": "HackedPassword123"}),
        ("POST", f"/api/users/{target_id}/pin", {"pin": "7788"}),
    ]
    ctx.register_secret("Password123", "HackedPassword123", "7788")
    for method, path, body in calls:
        resp = ctx.client.request(method, path, token=token, json_body=body)
        assert_status(resp, 403, f"{role_name} {method} {path}")


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "RBAC & Privilege"

    def tc_041() -> None:
        tokens = ctx.ensure_demo_tokens()
        _assert_all_users_endpoints_forbidden(ctx, tokens["cashier"], ctx.demo_users["admin"]["id"], "cashier")

    def tc_042() -> None:
        tokens = ctx.ensure_demo_tokens()
        _assert_all_users_endpoints_forbidden(ctx, tokens["barista"], ctx.demo_users["admin"]["id"], "barista")

    def tc_043() -> None:
        tokens = ctx.ensure_demo_tokens()
        for role in ("cashier", "barista"):
            assert_status(
                ctx.client.request("PUT", "/api/settings", token=tokens[role], json_body=_valid_settings_payload()),
                403,
                f"{role} PUT /api/settings",
            )
            assert_status(
                ctx.client.request("GET", "/api/audit-logs", token=tokens[role]),
                403,
                f"{role} GET /api/audit-logs",
            )

    def tc_044() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        pw = "RogueAdmin#123"
        ctx.register_secret(pw)
        username = ctx.alloc_username("rogueadm")
        resp = ctx.client.request(
            "POST",
            "/api/users",
            token=mgr_tok,
            json_body={
                "username": username,
                "full_name": "Rogue Admin",
                "role": "admin",
                "password": pw,
            },
        )
        assert_status(resp, 403, "manager create admin")
        check = ctx.client.request(
            "GET", "/api/users", token=ctx.tokens["admin"], query={"search": username}
        )
        assert_status(check, 200, "verify rogue admin absent")
        assert_eq(len(check.json_body), 0, "Rogue admin không được tồn tại")

    def tc_045() -> None:
        tokens = ctx.ensure_demo_tokens()
        admin_id = ctx.demo_users["admin"]["id"]
        for method in ("PUT", "PATCH"):
            resp = ctx.client.request(
                method,
                f"/api/users/{admin_id}",
                token=tokens["manager"],
                json_body={"full_name": "Hijacked Name", "role": "cashier"},
            )
            assert_status(resp, 403, f"manager {method} admin")

    def tc_046() -> None:
        tokens = ctx.ensure_demo_tokens()
        admin_id = ctx.demo_users["admin"]["id"]
        resp = ctx.client.request(
            "PATCH",
            f"/api/users/{admin_id}/status",
            token=tokens["manager"],
            json_body={"is_active": False},
        )
        assert_status(resp, 403, "manager lock admin")
        me = ctx.client.request("GET", "/api/auth/me", token=tokens["admin"])
        assert_status(me, 200, "admin still active")

    def tc_047() -> None:
        tokens = ctx.ensure_demo_tokens()
        admin_id = ctx.demo_users["admin"]["id"]
        pw_attempt = "MgrResetAdmin#123"
        pin_attempt = ctx.alloc_pin(6)
        ctx.register_secret(pw_attempt, pin_attempt)

        assert_status(
            ctx.client.request(
                "POST",
                f"/api/users/{admin_id}/password",
                token=tokens["manager"],
                json_body={"password": pw_attempt},
            ),
            403,
            "manager reset admin password",
        )
        assert_status(
            ctx.client.request(
                "POST",
                f"/api/users/{admin_id}/pin",
                token=tokens["manager"],
                json_body={"pin": pin_attempt},
            ),
            403,
            "manager reset admin pin",
        )
        assert_status(
            ctx.client.request("POST", "/api/auth/pin-login", json_body={"pin": "1111"}),
            200,
            "admin original PIN still works",
        )

    def tc_048() -> None:
        tokens = ctx.ensure_demo_tokens()
        pw = "StaffEscal#123"
        ctx.register_secret(pw)
        created = ctx.client.request(
            "POST",
            "/api/users",
            token=tokens["admin"],
            json_body={
                "username": ctx.alloc_username("escal"),
                "full_name": "Target Cashier",
                "role": "cashier",
                "password": pw,
            },
        )
        assert_status(created, 201, "create target cashier")
        uid = created.json_body["id"]

        for method in ("PUT", "PATCH"):
            resp = ctx.client.request(
                method,
                f"/api/users/{uid}",
                token=tokens["manager"],
                json_body={"role": "admin"},
            )
            assert_status(resp, 403, f"manager escalate via {method}")

        fetched = ctx.client.request("GET", f"/api/users/{uid}", token=tokens["admin"])
        assert_status(fetched, 200, "verify role unchanged")
        assert_eq(fetched.json_body["role"], "cashier", "role không bị nâng lên admin")

    def tc_049() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        resp = ctx.client.request("PUT", "/api/settings", token=mgr_tok, json_body=_valid_settings_payload())
        assert_status(resp, 403, "manager PUT /api/settings")

    def tc_050() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        pw1 = "MgrStaff#123"
        pw2 = "MgrStaffNew#456"
        pin = ctx.alloc_pin(6)
        ctx.register_secret(pw1, pw2, pin)

        created = ctx.client.request(
            "POST",
            "/api/users",
            token=mgr_tok,
            json_body={
                "username": ctx.alloc_username("mgrstaff"),
                "full_name": "Nhân viên do Manager tạo",
                "role": "cashier",
                "password": pw1,
            },
        )
        assert_status(created, 201, "manager create cashier")
        uid = created.json_body["id"]

        assert_status(ctx.client.request("GET", "/api/users", token=mgr_tok), 200, "manager list users")
        assert_status(ctx.client.request("GET", f"/api/users/{uid}", token=mgr_tok), 200, "manager get user")
        assert_status(
            ctx.client.request(
                "PUT",
                f"/api/users/{uid}",
                token=mgr_tok,
                json_body={"full_name": "Đã chuyển Pha chế", "role": "barista"},
            ),
            200,
            "manager update user",
        )
        assert_status(
            ctx.client.request("POST", f"/api/users/{uid}/password", token=mgr_tok, json_body={"password": pw2}),
            200,
            "manager reset password",
        )
        assert_status(
            ctx.client.request("POST", f"/api/users/{uid}/pin", token=mgr_tok, json_body={"pin": pin}),
            200,
            "manager set pin",
        )
        assert_status(
            ctx.client.request("PATCH", f"/api/users/{uid}/status", token=mgr_tok, json_body={"is_active": False}),
            200,
            "manager lock staff",
        )
        assert_status(ctx.client.request("GET", "/api/audit-logs", token=mgr_tok), 200, "manager view audit logs")

    def tc_051() -> None:
        tokens = ctx.ensure_demo_tokens()
        for role in ("admin", "manager"):
            uid = ctx.demo_users[role]["id"]
            assert_status(
                ctx.client.request(
                    "PATCH",
                    f"/api/users/{uid}/status",
                    token=tokens[role],
                    json_body={"is_active": False},
                ),
                400,
                f"{role} self-lock via PATCH /status",
            )
            assert_status(
                ctx.client.request(
                    "PUT",
                    f"/api/users/{uid}",
                    token=tokens[role],
                    json_body={"is_active": False},
                ),
                400,
                f"{role} self-lock via PUT",
            )

    def tc_052() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        admin_id = ctx.demo_users["admin"]["id"]

        # Ensure only 1 active admin initially if possible before testing last-admin guard
        list_resp = ctx.client.request("GET", "/api/users", token=admin_tok, query={"role": "admin", "is_active": "true"})
        assert_status(list_resp, 200, "list active admins")
        if len(list_resp.json_body) == 1:
            demote_last = ctx.client.request(
                "PUT", f"/api/users/{admin_id}", token=admin_tok, json_body={"role": "manager"}
            )
            assert_status(demote_last, 400, "demote last active admin")

        # Create a second admin; now 2 active admins exist -> demote/lock second admin succeeds
        pw2 = "SecondAdmin#123"
        ctx.register_secret(pw2)
        second = ctx.client.request(
            "POST",
            "/api/users",
            token=admin_tok,
            json_body={
                "username": ctx.alloc_username("admin2"),
                "full_name": "Admin Thứ Hai",
                "role": "admin",
                "password": pw2,
            },
        )
        assert_status(second, 201, "create second admin")
        admin2_id = second.json_body["id"]

        try:
            assert_status(
                ctx.client.request(
                    "PUT", f"/api/users/{admin2_id}", token=admin_tok, json_body={"role": "manager"}
                ),
                200,
                "demote second admin while primary stays active",
            )
            assert_status(
                ctx.client.request(
                    "PUT", f"/api/users/{admin2_id}", token=admin_tok, json_body={"role": "admin"}
                ),
                200,
                "promote back to admin",
            )
            assert_status(
                ctx.client.request(
                    "PATCH", f"/api/users/{admin2_id}/status", token=admin_tok, json_body={"is_active": False}
                ),
                200,
                "lock second admin while primary stays active",
            )
        finally:
            # Always keep second temp admin deactivated so demo admin remains the sole active admin
            ctx.client.request(
                "PATCH", f"/api/users/{admin2_id}/status", token=admin_tok, json_body={"is_active": False}
            )

        # Verify primary admin (sole active admin again) cannot demote self
        demote_again = ctx.client.request(
            "PUT", f"/api/users/{admin_id}", token=admin_tok, json_body={"role": "manager"}
        )
        active_after = ctx.client.request("GET", "/api/users", token=admin_tok, query={"role": "admin", "is_active": "true"})
        assert_true(len(active_after.json_body) >= 1, "Luôn phải còn ít nhất 1 admin active")
        if len(active_after.json_body) == 1:
            assert_status(demote_again, 400, "demote sole active admin after lock")

    runner.run("TC-P0-041", group, "cashier bị chặn 403 trên toàn bộ /api/users*", tc_041)
    runner.run("TC-P0-042", group, "barista bị chặn 403 trên toàn bộ /api/users*", tc_042)
    runner.run("TC-P0-043", group, "cashier & barista bị chặn 403 PUT /settings & GET /audit-logs", tc_043)
    runner.run("TC-P0-044", group, "manager bị chặn 403 tạo tài khoản admin", tc_044)
    runner.run("TC-P0-045", group, "manager bị chặn 403 PUT/PATCH tài khoản admin", tc_045)
    runner.run("TC-P0-046", group, "manager bị chặn 403 khóa/mở khóa admin", tc_046)
    runner.run("TC-P0-047", group, "manager bị chặn 403 đổi mật khẩu & PIN của admin", tc_047)
    runner.run("TC-P0-048", group, "manager bị chặn 403 nâng quyền nhân viên lên admin", tc_048)
    runner.run("TC-P0-049", group, "manager bị chặn 403 sửa PUT /api/settings", tc_049)
    runner.run("TC-P0-050", group, "manager quản lý hợp lệ cashier/barista & xem audit logs", tc_050)
    runner.run("TC-P0-051", group, "Chặn tự khóa chính mình (admin & manager -> 400)", tc_051)
    runner.run("TC-P0-052", group, "Bảo vệ Admin hoạt động cuối cùng (đa Admin & đơn Admin)", tc_052)
