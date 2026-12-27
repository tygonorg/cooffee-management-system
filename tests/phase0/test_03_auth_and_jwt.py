"""TC-P0-010..040: Password login, PIN login, JWT & session security."""

from __future__ import annotations

import time
from typing import Any, Dict

from common import (
    DEMO_ACCOUNTS,
    SkipTest,
    TestContext,
    TestRunner,
    assert_eq,
    assert_error_json,
    assert_no_secret_keys,
    assert_status,
    assert_true,
    sign_hs256_jwt,
    tamper_jwt_payload,
)


def _create_temp_user(
    ctx: TestContext,
    admin_token: str,
    *,
    label: str,
    role: str = "cashier",
    password: str = "QaPass!123",
    pin: str | None = None,
    is_active: bool = True,
) -> Dict[str, Any]:
    username = ctx.alloc_username(label)
    ctx.register_secret(password, pin)
    payload: Dict[str, Any] = {
        "username": username,
        "full_name": f"QA Auth {label}",
        "role": role,
        "password": password,
        "is_active": is_active,
    }
    if pin is not None:
        payload["pin"] = pin
    resp = ctx.client.request("POST", "/api/users", token=admin_token, json_body=payload)
    assert_status(resp, 201, f"create_temp_user({label})")
    return resp.json_body


def run(runner: TestRunner, ctx: TestContext) -> None:
    group_pw = "Auth Password"
    group_pin = "Auth PIN"
    group_jwt = "JWT & Session"

    cached_login_resp: Dict[str, Any] = {}
    wrong_pw_error: Dict[str, str] = {}

    def tc_010() -> None:
        for acc in DEMO_ACCOUNTS:
            resp = ctx.client.request(
                "POST",
                "/api/auth/login",
                json_body={"username": acc["username"], "password": acc["password"]},
            )
            assert_status(resp, 200, f"login {acc['username']}")
            body = resp.json_body
            user = body["user"]
            assert_eq(user["username"], acc["username"], "username")
            assert_eq(user["role"], acc["role"], "role")
            assert_eq(user["has_pin"], True, "has_pin")
            assert_eq(user["is_active"], True, "is_active")
            ctx.tokens[acc["role"]] = body["token"]
            ctx.demo_users[acc["role"]] = user
            if acc["role"] == "admin":
                cached_login_resp["admin"] = body

    def tc_011() -> None:
        resp = ctx.client.request(
            "POST",
            "/api/auth/login",
            json_body={"username": "  ADMIN  ", "password": "admin123"},
        )
        assert_status(resp, 200, "normalized username login")
        assert_eq(resp.json_body["user"]["username"], "admin", "username")

    def tc_012() -> None:
        resp = ctx.client.request(
            "POST",
            "/api/auth/login",
            json_body={"username": "admin", "password": "wrong-password-xyz"},
        )
        assert_status(resp, 401, "wrong password")
        wrong_pw_error["msg"] = assert_error_json(resp, "wrong password")

    def tc_013() -> None:
        resp = ctx.client.request(
            "POST",
            "/api/auth/login",
            json_body={"username": f"nonexistent_{ctx.run_id}", "password": "any-password"},
        )
        assert_status(resp, 401, "nonexistent user")
        msg = assert_error_json(resp, "nonexistent user")
        if "msg" in wrong_pw_error:
            assert_eq(msg, wrong_pw_error["msg"], "Thông báo lỗi phải đồng nhất chống dò user")

    def tc_014() -> None:
        admin_token = ctx.ensure_demo_tokens()["admin"]
        pw = "LockedUser#123"
        user = _create_temp_user(ctx, admin_token, label="lockedpw", password=pw, is_active=False)
        resp = ctx.client.request(
            "POST",
            "/api/auth/login",
            json_body={"username": user["username"], "password": pw},
        )
        assert_status(resp, 401, "locked user right password")
        msg = assert_error_json(resp, "locked user right password")
        assert_true("khóa" in msg.lower(), f"Thông báo lỗi nên nhắc tài khoản bị khóa: {msg!r}")

    def tc_015() -> None:
        admin_token = ctx.ensure_demo_tokens()["admin"]
        user = _create_temp_user(
            ctx, admin_token, label="lockedwpw", password="Correct#123", is_active=False
        )
        resp = ctx.client.request(
            "POST",
            "/api/auth/login",
            json_body={"username": user["username"], "password": "WrongPassword#999"},
        )
        assert_status(resp, 401, "locked user wrong password")
        msg = assert_error_json(resp, "locked user wrong password")
        if "msg" in wrong_pw_error:
            assert_eq(
                msg,
                wrong_pw_error["msg"],
                "Không nên tiết lộ trạng thái khóa khi sai mật khẩu",
            )

    def tc_016() -> None:
        for idx, payload in enumerate(
            [
                {"username": "", "password": "admin123"},
                {"username": "   ", "password": "admin123"},
                {"username": "admin", "password": ""},
            ]
        ):
            resp = ctx.client.request("POST", "/api/auth/login", json_body=payload)
            assert_status(resp, 400, f"empty login #{idx}")
            assert_error_json(resp, f"empty login #{idx}")

    def tc_017() -> None:
        for idx, payload in enumerate([{"username": "admin"}, {"password": "admin123"}, {}]):
            resp = ctx.client.request("POST", "/api/auth/login", json_body=payload)
            assert_status(resp, (400, 422), f"missing field #{idx}")

    def tc_018() -> None:
        resp = ctx.client.request(
            "POST",
            "/api/auth/login",
            raw_body=b"{malformed-json",
            headers={"Content-Type": "application/json"},
        )
        assert_status(resp, 400, "malformed json")

    def tc_019() -> None:
        body = cached_login_resp.get("admin")
        if body is None:
            resp = ctx.client.request(
                "POST",
                "/api/auth/login",
                json_body={"username": "admin", "password": "admin123"},
            )
            assert_status(resp, 200, "login for leak check")
            body = resp.json_body
        assert_no_secret_keys(body, "POST /api/auth/login")

    def tc_020() -> None:
        body = cached_login_resp.get("admin")
        if body is None:
            resp = ctx.client.request(
                "POST",
                "/api/auth/login",
                json_body={"username": "admin", "password": "admin123"},
            )
            assert_status(resp, 200, "login structure check")
            body = resp.json_body
        token = body.get("token", "")
        assert_true(isinstance(token, str) and len(token.split(".")) == 3, "JWT phải gồm 3 phần")
        assert_true(
            isinstance(body.get("expires_in_hours"), int) and body["expires_in_hours"] > 0,
            "expires_in_hours phải là số nguyên dương",
        )
        user = body.get("user", {})
        for key in ("id", "username", "full_name", "role", "has_pin", "is_active", "created_at", "updated_at"):
            assert_true(key in user, f"Thiếu trường user.{key}")

    def tc_021() -> None:
        for acc in DEMO_ACCOUNTS:
            resp = ctx.client.request(
                "POST",
                "/api/auth/pin-login",
                json_body={"pin": acc["pin"]},
            )
            assert_status(resp, 200, f"pin-login {acc['role']}")
            assert_eq(resp.json_body["user"]["username"], acc["username"], "username")
            assert_eq(resp.json_body["user"]["role"], acc["role"], "role")

    def tc_022() -> None:
        admin_token = ctx.ensure_demo_tokens()["admin"]
        pin6 = ctx.alloc_pin(6)
        user = _create_temp_user(ctx, admin_token, label="pin6", pin=pin6)
        resp = ctx.client.request(
            "POST",
            "/api/auth/pin-login",
            json_body={"pin": f"  {pin6}  "},
        )
        assert_status(resp, 200, "pin6 login trimmed")
        assert_eq(resp.json_body["user"]["id"], user["id"], "user.id")

    def tc_023() -> None:
        resp = ctx.client.request("POST", "/api/auth/pin-login", json_body={"pin": "987654"})
        assert_status(resp, 401, "wrong PIN")
        assert_error_json(resp, "wrong PIN")

    def tc_024() -> None:
        for bad_pin in ("", "123", "1234567", "99999999"):
            resp = ctx.client.request("POST", "/api/auth/pin-login", json_body={"pin": bad_pin})
            assert_status(resp, 400, f"bad pin length {bad_pin!r}")
            assert_error_json(resp, f"bad pin length {bad_pin!r}")

    def tc_025() -> None:
        for bad_pin in ("12a4", "12-4", "12 4", "abcd", "12.4"):
            resp = ctx.client.request("POST", "/api/auth/pin-login", json_body={"pin": bad_pin})
            assert_status(resp, 400, f"bad pin chars {bad_pin!r}")
            assert_error_json(resp, f"bad pin chars {bad_pin!r}")

    def tc_026() -> None:
        resp = ctx.client.request("POST", "/api/auth/pin-login", json_body={})
        assert_status(resp, (400, 422), "missing pin field")

    def tc_027() -> None:
        admin_token = ctx.ensure_demo_tokens()["admin"]
        pin = ctx.alloc_pin(6)
        _create_temp_user(ctx, admin_token, label="lockedpin", pin=pin, is_active=False)
        resp = ctx.client.request("POST", "/api/auth/pin-login", json_body={"pin": pin})
        assert_status(resp, 401, "locked user PIN login")

    def tc_028() -> None:
        admin_token = ctx.ensure_demo_tokens()["admin"]
        pin = ctx.alloc_pin(6)
        user = _create_temp_user(ctx, admin_token, label="clearpin", pin=pin)
        clr = ctx.client.request(
            "POST",
            f"/api/users/{user['id']}/pin",
            token=admin_token,
            json_body={"pin": None},
        )
        assert_status(clr, 200, "clear PIN")
        assert_eq(clr.json_body["has_pin"], False, "has_pin after clear")
        login_resp = ctx.client.request("POST", "/api/auth/pin-login", json_body={"pin": pin})
        assert_status(login_resp, 401, "login with cleared PIN")

    def tc_029() -> None:
        admin_token = ctx.ensure_demo_tokens()["admin"]
        dup_resp = ctx.client.request(
            "POST",
            "/api/users",
            token=admin_token,
            json_body={
                "username": ctx.alloc_username("duppin"),
                "full_name": "Duplicate PIN User",
                "role": "cashier",
                "password": "QaPassword123",
                "pin": "1111",
            },
        )
        ctx.register_secret("QaPassword123")
        assert_status(dup_resp, 409, "create with admin PIN 1111")

        other = _create_temp_user(ctx, admin_token, label="duppin2", pin=None)
        upd_resp = ctx.client.request(
            "POST",
            f"/api/users/{other['id']}/pin",
            token=admin_token,
            json_body={"pin": "1111"},
        )
        assert_status(upd_resp, 409, "update to admin PIN 1111")

    def tc_030() -> None:
        admin_token = ctx.ensure_demo_tokens()["admin"]
        pin = ctx.alloc_pin(6)
        user = _create_temp_user(ctx, admin_token, label="samepin", pin=pin)
        upd_resp = ctx.client.request(
            "POST",
            f"/api/users/{user['id']}/pin",
            token=admin_token,
            json_body={"pin": pin},
        )
        assert_status(upd_resp, 200, "re-set own PIN")
        assert_eq(upd_resp.json_body["has_pin"], True, "has_pin")

    def tc_031() -> None:
        resp = ctx.client.request("POST", "/api/auth/pin-login", json_body={"pin": "3333"})
        assert_status(resp, 200, "pin-login leak check")
        assert_no_secret_keys(resp.json_body, "POST /api/auth/pin-login")

    def tc_032() -> None:
        admin_token = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request("GET", "/api/auth/me", token=admin_token)
        assert_status(resp, 200, "GET /api/auth/me")
        assert_eq(resp.json_body["username"], "admin", "username")
        assert_eq(resp.json_body["role"], "admin", "role")
        assert_no_secret_keys(resp.json_body, "GET /api/auth/me")

    def tc_033() -> None:
        for path in (
            "/api/auth/me",
            "/api/settings",
            "/api/dashboard/overview",
            "/api/users",
            "/api/audit-logs",
        ):
            resp = ctx.client.request("GET", path)
            assert_status(resp, 401, f"missing token {path}")

    def tc_034() -> None:
        token = ctx.ensure_demo_tokens()["cashier"]
        for bad_hdr in (f"Token {token}", f"Basic {token}", "Bearer", "Bearer    ", token):
            resp = ctx.client.request("GET", "/api/auth/me", auth_header=bad_hdr)
            assert_status(resp, 401, f"bad auth header {bad_hdr[:18]!r}")

    def tc_035() -> None:
        cashier_token = ctx.ensure_demo_tokens()["cashier"]
        forged = tamper_jwt_payload(cashier_token, {"role": "admin", "username": "admin"})
        for bad_tok in ("not.a.jwt", "a.b.c", forged):
            resp = ctx.client.request("GET", "/api/auth/me", token=bad_tok)
            assert_status(resp, 401, f"tampered/garbage token {bad_tok[:20]!r}")

    def tc_036() -> None:
        if not ctx.jwt_secret:
            raise SkipTest("Cần biết JWT_SECRET (chế độ Spawned)")
        admin = ctx.demo_users.get("admin") or ctx.ensure_demo_tokens() and ctx.demo_users["admin"]
        now = int(time.time())
        wrong_sig_token = sign_hs256_jwt(
            {
                "sub": admin["id"],
                "username": "admin",
                "full_name": "Fake Admin",
                "role": "admin",
                "iat": now,
                "exp": now + 3600,
            },
            "completely-wrong-secret-key-for-qa-testing-1234",
        )
        resp = ctx.client.request("GET", "/api/auth/me", token=wrong_sig_token)
        assert_status(resp, 401, "wrong-secret JWT")

    def tc_037() -> None:
        if not ctx.jwt_secret:
            raise SkipTest("Cần biết JWT_SECRET (chế độ Spawned)")
        admin = ctx.demo_users.get("admin") or ctx.ensure_demo_tokens() and ctx.demo_users["admin"]
        now = int(time.time())
        expired_token = sign_hs256_jwt(
            {
                "sub": admin["id"],
                "username": "admin",
                "full_name": admin["full_name"],
                "role": "admin",
                "iat": now - 7200,
                "exp": now - 3600,
            },
            ctx.jwt_secret,
        )
        resp = ctx.client.request("GET", "/api/auth/me", token=expired_token)
        assert_status(resp, 401, "expired JWT")

    def tc_038() -> None:
        admin_token = ctx.ensure_demo_tokens()["admin"]
        pw = "RevokeMe#123"
        user = _create_temp_user(ctx, admin_token, label="revoke", password=pw)
        login_resp = ctx.client.request(
            "POST",
            "/api/auth/login",
            json_body={"username": user["username"], "password": pw},
        )
        assert_status(login_resp, 200, "login before lock")
        old_token = login_resp.json_body["token"]

        assert_status(ctx.client.request("GET", "/api/auth/me", token=old_token), 200, "me before lock")
        lock_resp = ctx.client.request(
            "PATCH",
            f"/api/users/{user['id']}/status",
            token=admin_token,
            json_body={"is_active": False},
        )
        assert_status(lock_resp, 200, "lock user")

        for path in ("/api/auth/me", "/api/settings", "/api/dashboard/overview"):
            resp = ctx.client.request("GET", path, token=old_token)
            assert_status(resp, 401, f"old JWT after lock on {path}")

    def tc_039() -> None:
        admin_token = ctx.ensure_demo_tokens()["admin"]
        pw = "RoleSync#123"
        user = _create_temp_user(ctx, admin_token, label="rolesync", role="cashier", password=pw)
        login_resp = ctx.client.request(
            "POST",
            "/api/auth/login",
            json_body={"username": user["username"], "password": pw},
        )
        assert_status(login_resp, 200, "login cashier")
        tok = login_resp.json_body["token"]

        assert_status(ctx.client.request("GET", "/api/users", token=tok), 403, "as cashier")
        assert_status(
            ctx.client.request(
                "PUT", f"/api/users/{user['id']}", token=admin_token, json_body={"role": "manager"}
            ),
            200,
            "promote to manager",
        )
        assert_status(ctx.client.request("GET", "/api/users", token=tok), 200, "existing JWT as manager")
        assert_status(
            ctx.client.request(
                "PUT", f"/api/users/{user['id']}", token=admin_token, json_body={"role": "cashier"}
            ),
            200,
            "demote back to cashier",
        )
        assert_status(ctx.client.request("GET", "/api/users", token=tok), 403, "existing JWT back to cashier")

    def tc_040() -> None:
        token = ctx.ensure_demo_tokens()["barista"]
        resp = ctx.client.request("GET", "/api/auth/me", auth_header=f"bearer {token}")
        assert_status(resp, 200, "lowercase bearer prefix")
        assert_eq(resp.json_body["role"], "barista", "role")

    # Register Password Login cases
    runner.run("TC-P0-010", group_pw, "Đăng nhập username/password hợp lệ cho 4 vai trò", tc_010)
    runner.run("TC-P0-011", group_pw, "Chuẩn hóa username lowercase & trim khi đăng nhập", tc_011)
    runner.run("TC-P0-012", group_pw, "Sai mật khẩu trả 401 + JSON error tiếng Việt", tc_012)
    runner.run("TC-P0-013", group_pw, "User không tồn tại trả 401 đồng nhất thông báo", tc_013)
    runner.run("TC-P0-014", group_pw, "User bị khóa + đúng mật khẩu trả 401", tc_014)
    runner.run("TC-P0-015", group_pw, "User bị khóa + sai mật khẩu không lộ trạng thái khóa", tc_015)
    runner.run("TC-P0-016", group_pw, "username/password trống hoặc khoảng trắng trả 400", tc_016)
    runner.run("TC-P0-017", group_pw, "Thiếu field bắt buộc trả 422/400", tc_017)
    runner.run("TC-P0-018", group_pw, "JSON sai cú pháp trả 400", tc_018)
    runner.run("TC-P0-019", group_pw, "Login response không rò rỉ password_hash/pin_hash", tc_019)
    runner.run("TC-P0-020", group_pw, "Cấu trúc JWT token, expires_in_hours & user chuẩn", tc_020)

    # Register PIN Login cases
    runner.run("TC-P0-021", group_pin, "Đăng nhập PIN 4 số hợp lệ cho 4 vai trò", tc_021)
    runner.run("TC-P0-022", group_pin, "Đăng nhập PIN 6 số hợp lệ & trim khoảng trắng", tc_022)
    runner.run("TC-P0-023", group_pin, "Mã PIN sai trả 401", tc_023)
    runner.run("TC-P0-024", group_pin, "Mã PIN sai độ dài (<4 hoặc >6 ký tự) trả 400", tc_024)
    runner.run("TC-P0-025", group_pin, "Mã PIN chứa chữ/ký tự lạ trả 400", tc_025)
    runner.run("TC-P0-026", group_pin, "Thiếu field pin trả 422/400", tc_026)
    runner.run("TC-P0-027", group_pin, "User bị khóa không dùng được PIN (401)", tc_027)
    runner.run("TC-P0-028", group_pin, "Gỡ PIN (null) vô hiệu hóa đăng nhập PIN (401)", tc_028)
    runner.run("TC-P0-029", group_pin, "Chặn trùng PIN giữa 2 user active (409)", tc_029)
    runner.run("TC-P0-030", group_pin, "Cập nhật lại chính PIN hiện tại của user hợp lệ (200)", tc_030)
    runner.run("TC-P0-031", group_pin, "PIN login response không rò rỉ hash", tc_031)

    # Register JWT & Session cases
    runner.run("TC-P0-032", group_jwt, "GET /api/auth/me hợp lệ trả 200 & không lộ hash", tc_032)
    runner.run("TC-P0-033", group_jwt, "Thiếu header Authorization trả 401", tc_033)
    runner.run("TC-P0-034", group_jwt, "Sai prefix/định dạng Authorization trả 401", tc_034)
    runner.run("TC-P0-035", group_jwt, "Token rác / sửa payload base64 trả 401", tc_035)
    runner.run("TC-P0-036", group_jwt, "Token ký bằng JWT_SECRET khác trả 401", tc_036)
    runner.run("TC-P0-037", group_jwt, "Token đã hết hạn (exp quá khứ) trả 401", tc_037)
    runner.run("TC-P0-038", group_jwt, "Thu hồi tức thì JWT cũ khi user bị khóa (401)", tc_038)
    runner.run("TC-P0-039", group_jwt, "Đồng bộ vai trò tức thì từ DB trên JWT cũ", tc_039)
    runner.run("TC-P0-040", group_jwt, "Prefix 'bearer' chữ thường được chấp nhận", tc_040)
