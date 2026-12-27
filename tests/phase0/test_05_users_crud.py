"""TC-P0-053..068: Users CRUD, validation, PIN lifecycle & filtering."""

from __future__ import annotations

from typing import Any, Dict

from common import (
    TestContext,
    TestRunner,
    assert_eq,
    assert_no_secret_keys,
    assert_status,
    assert_true,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Users CRUD"
    created_state: Dict[str, Any] = {}

    def tc_053() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        raw_user = f"  {ctx.alloc_username('nopin').upper()}  "
        pw = "NoPinPass#123"
        ctx.register_secret(pw)
        resp = ctx.client.request(
            "POST",
            "/api/users",
            token=tok,
            json_body={
                "username": raw_user,
                "full_name": "  Nguyễn Không PIN  ",
                "role": "cashier",
                "password": pw,
            },
        )
        assert_status(resp, 201, "create user without PIN")
        body = resp.json_body
        assert_eq(body["username"], raw_user.strip().lower(), "username normalized")
        assert_eq(body["full_name"], "Nguyễn Không PIN", "full_name trimmed")
        assert_eq(body["has_pin"], False, "has_pin")
        assert_eq(body["is_active"], True, "is_active")
        created_state["nopin_user"] = body

    def tc_054() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        pw = "WithPin#123"
        pin = ctx.alloc_pin(4)
        ctx.register_secret(pw, pin)
        resp = ctx.client.request(
            "POST",
            "/api/users",
            token=tok,
            json_body={
                "username": ctx.alloc_username("withpin"),
                "full_name": "Trần Có PIN",
                "role": "barista",
                "password": pw,
                "pin": pin,
            },
        )
        assert_status(resp, 201, "create user with PIN")
        body = resp.json_body
        assert_eq(body["has_pin"], True, "has_pin")
        created_state["pin_user"] = body
        created_state["pin_value"] = pin
        created_state["pin_pw"] = pw

        assert_status(
            ctx.client.request(
                "POST", "/api/auth/login", json_body={"username": body["username"], "password": pw}
            ),
            200,
            "new user password login",
        )
        assert_status(
            ctx.client.request("POST", "/api/auth/pin-login", json_body={"pin": pin}),
            200,
            "new user PIN login",
        )

    def tc_055() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        for bad_name in ("ab", "a" * 33, "bad name", "bad@user", "nhânviên"):
            resp = ctx.client.request(
                "POST",
                "/api/users",
                token=tok,
                json_body={
                    "username": bad_name,
                    "full_name": "Bad Username",
                    "role": "cashier",
                    "password": "ValidPassword123",
                },
            )
            ctx.register_secret("ValidPassword123")
            assert_status(resp, 400, f"invalid username {bad_name!r}")

    def tc_056() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request(
            "POST",
            "/api/users",
            token=tok,
            json_body={
                "username": ctx.alloc_username("blankname"),
                "full_name": "   ",
                "role": "cashier",
                "password": "ValidPassword123",
            },
        )
        assert_status(resp, 400, "blank full_name on create")

        nopin = created_state.get("nopin_user")
        if nopin:
            upd = ctx.client.request(
                "PUT", f"/api/users/{nopin['id']}", token=tok, json_body={"full_name": "  "}
            )
            assert_status(upd, 400, "blank full_name on update")

    def tc_057() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        for bad_pw in ("12345", "  123  ", "a" * 129):
            resp = ctx.client.request(
                "POST",
                "/api/users",
                token=tok,
                json_body={
                    "username": ctx.alloc_username("badpw"),
                    "full_name": "Bad Password",
                    "role": "cashier",
                    "password": bad_pw,
                },
            )
            assert_status(resp, 400, f"invalid password len={len(bad_pw)}")

    def tc_058() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        for bad_pin in ("123", "1234567", "12a4"):
            resp = ctx.client.request(
                "POST",
                "/api/users",
                token=tok,
                json_body={
                    "username": ctx.alloc_username("badpin"),
                    "full_name": "Bad PIN",
                    "role": "cashier",
                    "password": "ValidPassword123",
                    "pin": bad_pin,
                },
            )
            assert_status(resp, 400, f"invalid pin {bad_pin!r} on create")

    def tc_059() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request(
            "POST",
            "/api/users",
            token=tok,
            json_body={
                "username": "ADMIN",
                "full_name": "Duplicate Admin",
                "role": "cashier",
                "password": "ValidPassword123",
            },
        )
        assert_status(resp, 409, "duplicate ADMIN username")

        nopin = created_state.get("nopin_user")
        if nopin:
            resp2 = ctx.client.request(
                "POST",
                "/api/users",
                token=tok,
                json_body={
                    "username": nopin["username"].upper(),
                    "full_name": "Dup QA",
                    "role": "cashier",
                    "password": "ValidPassword123",
                },
            )
            assert_status(resp2, 409, "duplicate QA username case-insensitive")

    def tc_060() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        pin_locked = ctx.alloc_pin(6)
        ctx.register_secret("LockPin#123", pin_locked)
        user_a = ctx.client.request(
            "POST",
            "/api/users",
            token=tok,
            json_body={
                "username": ctx.alloc_username("inactpin"),
                "full_name": "Inactive Holds PIN",
                "role": "cashier",
                "password": "LockPin#123",
                "pin": pin_locked,
                "is_active": False,
            },
        )
        assert_status(user_a, 201, "create inactive user with PIN")
        created_state["inactive_pin_user"] = user_a.json_body
        created_state["inactive_pin_val"] = pin_locked

        dup_resp = ctx.client.request(
            "POST",
            "/api/users",
            token=tok,
            json_body={
                "username": ctx.alloc_username("inactdup"),
                "full_name": "Reuse Inactive PIN",
                "role": "cashier",
                "password": "LockPin#123",
                "pin": pin_locked,
            },
        )
        assert_status(dup_resp, 409, "PIN held by inactive user returns 409")

    def tc_061() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        uid = ctx.demo_users["cashier"]["id"]
        ok = ctx.client.request("GET", f"/api/users/{uid}", token=tok)
        assert_status(ok, 200, "GET existing user")
        assert_eq(ok.json_body["id"], uid, "user.id")

        missing = ctx.client.request(
            "GET", "/api/users/00000000-0000-0000-0000-000000000000", token=tok
        )
        assert_status(missing, 404, "GET missing user")

    def tc_062() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        target = created_state.get("nopin_user")
        assert_true(target is not None, "Cần nopin_user từ TC-P0-053")

        put_resp = ctx.client.request(
            "PUT",
            f"/api/users/{target['id']}",
            token=tok,
            json_body={"full_name": "Nguyễn Updated PUT", "role": "manager"},
        )
        assert_status(put_resp, 200, "PUT /api/users/{id}")
        assert_eq(put_resp.json_body["full_name"], "Nguyễn Updated PUT", "PUT full_name")
        assert_eq(put_resp.json_body["role"], "manager", "PUT role")

        patch_resp = ctx.client.request(
            "PATCH",
            f"/api/users/{target['id']}",
            token=tok,
            json_body={"full_name": "Nguyễn Updated PATCH"},
        )
        assert_status(patch_resp, 200, "PATCH /api/users/{id}")
        assert_eq(patch_resp.json_body["full_name"], "Nguyễn Updated PATCH", "PATCH full_name")
        assert_eq(patch_resp.json_body["role"], "manager", "PATCH giữ nguyên role")

        got = ctx.client.request("GET", f"/api/users/{target['id']}", token=tok)
        assert_status(got, 200, "GET after PUT/PATCH")
        assert_eq(got.json_body["full_name"], "Nguyễn Updated PATCH", "persisted full_name")

    def tc_063() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        target = created_state.get("pin_user")
        old_pw = created_state.get("pin_pw")
        assert_true(target is not None, "Cần pin_user từ TC-P0-054")

        bad = ctx.client.request(
            "POST", f"/api/users/{target['id']}/password", token=tok, json_body={"password": "123"}
        )
        assert_status(bad, 400, "short password reset")

        new_pw = "BrandNewPass#789"
        ctx.register_secret(new_pw)
        ok = ctx.client.request(
            "POST", f"/api/users/{target['id']}/password", token=tok, json_body={"password": new_pw}
        )
        assert_status(ok, 200, "valid password reset")

        assert_status(
            ctx.client.request(
                "POST", "/api/auth/login", json_body={"username": target["username"], "password": old_pw}
            ),
            401,
            "old password rejected",
        )
        assert_status(
            ctx.client.request(
                "POST", "/api/auth/login", json_body={"username": target["username"], "password": new_pw}
            ),
            200,
            "new password accepted",
        )

    def tc_064() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        target = created_state.get("nopin_user")
        assert_true(target is not None, "Cần nopin_user từ TC-P0-053")

        p1 = ctx.alloc_pin(6)
        assert_status(
            ctx.client.request("POST", f"/api/users/{target['id']}/pin", token=tok, json_body={"pin": p1}),
            200,
            "set PIN",
        )
        clr_null = ctx.client.request(
            "POST", f"/api/users/{target['id']}/pin", token=tok, json_body={"pin": None}
        )
        assert_status(clr_null, 200, "clear PIN via null")
        assert_eq(clr_null.json_body["has_pin"], False, "has_pin after null")
        assert_status(ctx.client.request("POST", "/api/auth/pin-login", json_body={"pin": p1}), 401, "pin cleared")

        p2 = ctx.alloc_pin(6)
        assert_status(
            ctx.client.request("POST", f"/api/users/{target['id']}/pin", token=tok, json_body={"pin": p2}),
            200,
            "set PIN #2",
        )
        clr_empty = ctx.client.request(
            "POST", f"/api/users/{target['id']}/pin", token=tok, json_body={"pin": ""}
        )
        assert_status(clr_empty, 200, "clear PIN via empty string")
        assert_eq(clr_empty.json_body["has_pin"], False, "has_pin after ''")

        p3 = ctx.alloc_pin(6)
        assert_status(
            ctx.client.request("POST", f"/api/users/{target['id']}/pin", token=tok, json_body={"pin": p3}),
            200,
            "set PIN #3",
        )
        clr_put = ctx.client.request(
            "PUT", f"/api/users/{target['id']}", token=tok, json_body={"clear_pin": True}
        )
        assert_status(clr_put, 200, "clear PIN via PUT clear_pin=true")
        assert_eq(clr_put.json_body["has_pin"], False, "has_pin after clear_pin")
        assert_status(ctx.client.request("POST", "/api/auth/pin-login", json_body={"pin": p3}), 401, "p3 cleared")

    def tc_065() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        user_a = created_state.get("inactive_pin_user")
        freed_pin = created_state.get("inactive_pin_val")
        user_b = created_state.get("nopin_user")
        assert_true(user_a is not None and user_b is not None, "Cần dữ liệu từ TC-P0-053 & TC-P0-060")

        assert_status(
            ctx.client.request("POST", f"/api/users/{user_a['id']}/pin", token=tok, json_body={"pin": None}),
            200,
            "free PIN from user A",
        )
        assign = ctx.client.request(
            "POST", f"/api/users/{user_b['id']}/pin", token=tok, json_body={"pin": freed_pin}
        )
        assert_status(assign, 200, "reuse freed PIN on user B")
        login_resp = ctx.client.request("POST", "/api/auth/pin-login", json_body={"pin": freed_pin})
        assert_status(login_resp, 200, "PIN login as user B")
        assert_eq(login_resp.json_body["user"]["id"], user_b["id"], "matched user B")

    def tc_066() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        target = created_state.get("pin_user")
        pin = created_state.get("pin_value")
        assert_true(target is not None, "Cần pin_user từ TC-P0-054")

        locked = ctx.client.request(
            "PATCH", f"/api/users/{target['id']}/status", token=tok, json_body={"is_active": False}
        )
        assert_status(locked, 200, "lock")
        assert_eq(locked.json_body["is_active"], False, "is_active=false")
        assert_status(ctx.client.request("POST", "/api/auth/pin-login", json_body={"pin": pin}), 401, "pin locked")

        unlocked = ctx.client.request(
            "PATCH", f"/api/users/{target['id']}/status", token=tok, json_body={"is_active": True}
        )
        assert_status(unlocked, 200, "unlock")
        assert_eq(unlocked.json_body["is_active"], True, "is_active=true")
        assert_status(ctx.client.request("POST", "/api/auth/pin-login", json_body={"pin": pin}), 200, "pin unlocked")

    def tc_067() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        by_search = ctx.client.request("GET", "/api/users", token=tok, query={"search": "MINH QUẢN"})
        assert_status(by_search, 200, "search by Vietnamese full_name")
        assert_true(any(u["username"] == "admin" for u in by_search.json_body), "Tìm thấy admin qua họ tên")

        by_role = ctx.client.request("GET", "/api/users", token=tok, query={"role": "barista"})
        assert_status(by_role, 200, "filter role=barista")
        assert_true(len(by_role.json_body) >= 1, "Có ít nhất 1 barista")
        assert_true(all(u["role"] == "barista" for u in by_role.json_body), "Mọi kết quả đều là barista")

        by_inactive = ctx.client.request("GET", "/api/users", token=tok, query={"is_active": "false"})
        assert_status(by_inactive, 200, "filter is_active=false")
        assert_true(all(u["is_active"] is False for u in by_inactive.json_body), "Mọi kết quả đều is_active=false")

        target = created_state.get("nopin_user")
        if target:
            combined = ctx.client.request(
                "GET",
                "/api/users",
                token=tok,
                query={"search": target["username"].upper(), "role": "manager", "is_active": "true"},
            )
            assert_status(combined, 200, "combined filters")
            assert_eq(len(combined.json_body), 1, "combined match count")
            assert_eq(combined.json_body[0]["id"], target["id"], "combined matched id")

        bad_role = ctx.client.request("GET", "/api/users", token=tok, query={"role": "superadmin"})
        assert_status(bad_role, 400, "invalid role filter")

    def tc_068() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request("GET", "/api/users", token=tok)
        assert_status(resp, 200, "list users leak scan")
        assert_no_secret_keys(resp.json_body, "GET /api/users")
        if created_state.get("nopin_user"):
            uid = created_state["nopin_user"]["id"]
            detail = ctx.client.request("GET", f"/api/users/{uid}", token=tok)
            assert_status(detail, 200, "get user leak scan")
            assert_no_secret_keys(detail.json_body, "GET /api/users/{id}")

    runner.run("TC-P0-053", group, "Tạo user không kèm PIN & chuẩn hóa username lowercase/trim", tc_053)
    runner.run("TC-P0-054", group, "Tạo user kèm PIN & đăng nhập mật khẩu/PIN thành công", tc_054)
    runner.run("TC-P0-055", group, "Validation username không hợp lệ trả 400", tc_055)
    runner.run("TC-P0-056", group, "Validation full_name rỗng trả 400", tc_056)
    runner.run("TC-P0-057", group, "Validation độ dài password (<6 / trim <6 / >128) trả 400", tc_057)
    runner.run("TC-P0-058", group, "Validation format PIN khi tạo user trả 400", tc_058)
    runner.run("TC-P0-059", group, "Chặn trùng username (không phân biệt hoa/thường) trả 409", tc_059)
    runner.run("TC-P0-060", group, "Hành vi trùng PIN với user bị khóa đang giữ pin_hash (409)", tc_060)
    runner.run("TC-P0-061", group, "GET /api/users/{id} hợp lệ (200) & không tồn tại (404)", tc_061)
    runner.run("TC-P0-062", group, "Cập nhật hồ sơ/vai trò qua cả PUT & PATCH /api/users/{id}", tc_062)
    runner.run("TC-P0-063", group, "Đặt lại mật khẩu: validation 400, cũ 401, mới 200", tc_063)
    runner.run("TC-P0-064", group, "Đặt/gỡ PIN qua /pin (null, '') và PUT (clear_pin=true)", tc_064)
    runner.run("TC-P0-065", group, "Tái sử dụng mã PIN sau khi user cũ đã gỡ PIN", tc_065)
    runner.run("TC-P0-066", group, "Khóa/mở khóa tài khoản khôi phục đăng nhập mật khẩu & PIN", tc_066)
    runner.run("TC-P0-067", group, "Lọc GET /api/users theo search/role/is_active & role sai -> 400", tc_067)
    runner.run("TC-P0-068", group, "Không rò rỉ password_hash/pin_hash trên /api/users*", tc_068)
