"""TC-P6-039..051: Database hot backup (VACUUM INTO), verify (PRAGMA integrity_check), download, path traversal & delete."""

from __future__ import annotations

import shutil
import threading
import uuid
from pathlib import Path
from typing import Any, Dict, List

from common import (
    DEV_BACKUP_DIR,
    SkipTest,
    TestContext,
    TestRunner,
    assert_eq,
    assert_error_json,
    assert_status,
    assert_true,
    http_get_raw,
    list_all_tables,
    open_sqlite_readonly,
    open_sqlite_rw_temp,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "DB Backup & System Info"
    state: Dict[str, Any] = {}

    def tc_039() -> None:
        tokens = ctx.ensure_demo_tokens()
        fake_id = "nonexistent-backup-id"
        endpoints = [
            ("GET", "/api/system/info", None),
            ("GET", "/api/system/backups", None),
            ("POST", "/api/system/backups", {"note": "unauthorized"}),
            ("POST", f"/api/system/backups/{fake_id}/verify", None),
            ("GET", f"/api/system/backups/{fake_id}/download", None),
            ("DELETE", f"/api/system/backups/{fake_id}", None),
        ]
        for method, path, body in endpoints:
            r_unauth = ctx.client.request(method, path, json_body=body)
            assert_status(r_unauth, 401, f"{method} {path} unauth")
            for role in ("manager", "cashier", "barista"):
                r_den = ctx.client.request(method, path, token=tokens[role], json_body=body)
                assert_status(r_den, 403, f"{method} {path} {role} phải bị 403")

    def tc_040() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        r = ctx.client.request("GET", "/api/system/info", token=admin_tok)
        assert_status(r, 200, "GET /api/system/info admin")
        body = r.json_body
        for key in (
            "app_name",
            "version",
            "db_driver",
            "timezone",
            "auth_rate_limit_per_min",
            "backup_dir",
            "total_backups",
            "security_headers_enabled",
        ):
            assert_true(key in body, f"system/info thiếu trường '{key}'")
        assert_eq(body["security_headers_enabled"], True, "security_headers_enabled phải true")
        assert_eq(body["timezone"], "Asia/Ho_Chi_Minh", "timezone mặc định phải Asia/Ho_Chi_Minh")
        if ctx.mode == "spawned" and ctx.backend is not None:
            assert_eq(body["db_driver"], "sqlite", "spawned db_driver phải sqlite")
            assert_eq(body["auth_rate_limit_per_min"], 0, "main spawned instance rate limit phải 0")
            reported_dir = Path(body["backup_dir"]).resolve()
            assert_eq(reported_dir, ctx.backend.backup_dir.resolve(), "backup_dir phải trỏ đúng temp BACKUP_DIR")
            assert_true(reported_dir != DEV_BACKUP_DIR, "backup_dir KHÔNG được là backend/data/backups")
        state["initial_total_backups"] = int(body["total_backups"])

    def tc_041() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        note_raw = f"  Sao lưu QA6 {ctx.run_id}  "
        r = ctx.client.request(
            "POST",
            "/api/system/backups",
            token=admin_tok,
            json_body={"note": note_raw},
        )
        assert_status(r, 201, "POST /api/system/backups")
        rec = r.json_body
        state["primary_backup"] = rec
        assert_true(isinstance(rec.get("id"), str) and len(rec["id"]) > 0, "backup id rỗng")
        assert_true(isinstance(rec.get("filename"), str) and rec["filename"].endswith(".db" if rec["driver"] == "sqlite" else (".sql", ".json")), f"filename bất thường: {rec.get('filename')!r}")
        assert_true(int(rec.get("size_bytes") or 0) > 0, "size_bytes phải > 0")
        assert_eq(rec.get("file_exists"), True, "file_exists phải true")
        assert_eq(rec.get("note"), note_raw.strip(), "note phải được trim")
        if ctx.mode == "spawned" and ctx.backend is not None:
            assert_eq(rec["driver"], "sqlite", "driver phải sqlite")
            assert_true(rec["filename"].endswith(".db"), "SQLite file DB phải tạo .db qua VACUUM INTO")
            disk_path = ctx.backend.backup_dir / rec["filename"]
            assert_true(disk_path.is_file(), f"Thiếu file backup vật lý tại {disk_path}")
            assert_eq(disk_path.stat().st_size, int(rec["size_bytes"]), "size_bytes lệch với file trên đĩa")

    def tc_042() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        primary = state["primary_backup"]
        r_list = ctx.client.request("GET", "/api/system/backups", token=admin_tok)
        assert_status(r_list, 200, "GET /api/system/backups")
        items = r_list.json_body
        assert_true(isinstance(items, list) and len(items) >= 1, "Danh sách backups trống")
        assert_eq(items[0]["id"], primary["id"], "Bản sao lưu mới nhất phải nằm đầu danh sách")
        assert_eq(items[0]["file_exists"], True, "file_exists phải true")
        assert_true(bool(items[0].get("created_by_name")), "created_by_name phải có dữ liệu")

        r_info = ctx.client.request("GET", "/api/system/info", token=admin_tok)
        assert_status(r_info, 200, "GET /api/system/info after create")
        assert_eq(
            int(r_info.json_body["total_backups"]),
            state["initial_total_backups"] + 1,
            "total_backups phải tăng thêm 1",
        )

    def tc_043() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        primary = state["primary_backup"]
        r = ctx.client.request("POST", f"/api/system/backups/{primary['id']}/verify", token=admin_tok)
        assert_status(r, 200, "POST /api/system/backups/{id}/verify")
        body = r.json_body
        assert_eq(body["id"], primary["id"], "verify sai id")
        assert_eq(body["filename"], primary["filename"], "verify sai filename")
        assert_eq(body["ok"], True, f"verify ok phải true: {body}")
        assert_eq(body["file_exists"], True, "verify file_exists phải true")
        assert_true(int(body["size_bytes"]) > 0, "verify size_bytes phải > 0")
        assert_true(
            int(body["table_count"]) >= 28,
            f"verify table_count phải >= 28, thực tế {body['table_count']}",
        )
        if ctx.mode == "spawned" and ctx.db_path is not None:
            conn = open_sqlite_readonly(ctx.db_path)
            try:
                live_tables = int(
                    conn.execute(
                        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'"
                    ).fetchone()[0]
                )
            finally:
                conn.close()
            assert_eq(int(body["table_count"]), live_tables, "verify table_count phải khớp DB SQLite live")
            assert_true(
                "integrity_check = ok" in (body.get("integrity_message") or "").lower(),
                f"integrity_message thiếu 'integrity_check = ok': {body.get('integrity_message')!r}",
            )

    def tc_044() -> None:
        if ctx.mode != "spawned" or ctx.backend is None:
            raise SkipTest("Chỉ chạy ở chế độ spawned để mở trực tiếp file backup SQLite trên đĩa.")
        primary = state["primary_backup"]
        disk_path = ctx.backend.backup_dir / primary["filename"]
        conn = open_sqlite_readonly(disk_path)
        try:
            checks = [row[0] for row in conn.execute("PRAGMA integrity_check").fetchall()]
            assert_eq(checks, ["ok"], f"PRAGMA integrity_check thất bại: {checks}")
            user_count = int(conn.execute("SELECT COUNT(*) FROM users").fetchone()[0])
            table_count = int(conn.execute("SELECT COUNT(*) FROM cafe_tables").fetchone()[0])
            qr_count = int(conn.execute("SELECT COUNT(*) FROM qr_order_requests").fetchone()[0])
            assert_true(user_count >= 4, f"File backup thiếu users seed ({user_count})")
            assert_true(table_count >= 12, f"File backup thiếu cafe_tables seed ({table_count})")
            assert_true(qr_count >= 1, f"File backup thiếu dữ liệu thực qr_order_requests ({qr_count})")
        finally:
            conn.close()

    def tc_045() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        primary = state["primary_backup"]
        status, headers, raw = http_get_raw(
            ctx.client,
            f"/api/system/backups/{primary['id']}/download",
            token=admin_tok,
        )
        assert_eq(status, 200, "download backup phải trả 200")
        disp = headers.get("content-disposition", "")
        assert_true("attachment" in disp and primary["filename"] in disp, f"Content-Disposition sai: {disp!r}")
        assert_eq(headers.get("cache-control"), "no-store", "Cache-Control phải no-store")
        assert_eq(int(headers.get("content-length", "0")), len(raw), "Content-Length lệch với bytes thực")
        assert_eq(len(raw), int(primary["size_bytes"]), "Kích thước tải về lệch size_bytes")

        if ctx.mode == "spawned" and ctx.backend is not None:
            disk_bytes = (ctx.backend.backup_dir / primary["filename"]).read_bytes()
            assert_eq(raw, disk_bytes, "Nội dung tải về phải khớp 100% file backup trên đĩa")
            dl_copy = ctx.backend.temp_dir / f"downloaded_{ctx.run_id}.db"
            dl_copy.write_bytes(raw)
            try:
                conn = open_sqlite_readonly(dl_copy)
                try:
                    checks = [row[0] for row in conn.execute("PRAGMA integrity_check").fetchall()]
                    assert_eq(checks, ["ok"], f"File download mở bằng sqlite3 integrity lỗi: {checks}")
                    assert_true(int(conn.execute("SELECT COUNT(*) FROM users").fetchone()[0]) >= 4, "download DB thiếu users")
                finally:
                    conn.close()
            finally:
                if dl_copy.exists():
                    dl_copy.unlink()

    def tc_046() -> None:
        if ctx.mode != "spawned" or ctx.backend is None:
            raise SkipTest("Chỉ chạy ở chế độ spawned để giả lập file backup bị xóa ngoài đĩa.")
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        r = ctx.client.request(
            "POST",
            "/api/system/backups",
            token=admin_tok,
            json_body={"note": "missing file check"},
        )
        assert_status(r, 201, "create backup for missing file test")
        rec = r.json_body
        disk_path = ctx.backend.backup_dir / rec["filename"]
        disk_path.unlink()
        try:
            r_ver = ctx.client.request("POST", f"/api/system/backups/{rec['id']}/verify", token=admin_tok)
            assert_status(r_ver, 200, "verify missing file returns 200 ok=false")
            assert_eq(r_ver.json_body["ok"], False, "missing file ok phải false")
            assert_eq(r_ver.json_body["file_exists"], False, "missing file file_exists phải false")

            r_dl = ctx.client.request("GET", f"/api/system/backups/{rec['id']}/download", token=admin_tok)
            assert_status(r_dl, 404, "download missing file phải 404")
        finally:
            ctx.client.request("DELETE", f"/api/system/backups/{rec['id']}", token=admin_tok)

    def tc_047() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        # 1) Path traversal attempt via ID parameter
        r_id_trav = ctx.client.request(
            "GET",
            "/api/system/backups/..%2F..%2Fetc%2Fpasswd/download",
            token=admin_tok,
        )
        assert_status(r_id_trav, (400, 404), "path traversal qua ID phải bị từ chối")

        if ctx.mode != "spawned" or ctx.backend is None or ctx.db_path is None:
            raise SkipTest("Chế độ external: đã kiểm path traversal ID; bỏ qua chèn synthetic DB record.")

        # 2) Synthetic DB record with traversal filename '../outside_secret.db'
        outside_file = ctx.backend.temp_dir / "outside_secret.db"
        outside_file.write_bytes(b"SECRET-OUTSIDE-BACKUP-DIR")
        bad_id = f"trav-{uuid.uuid4()}"
        conn = open_sqlite_rw_temp(ctx.db_path)
        try:
            conn.execute(
                "INSERT INTO backup_records (id, filename, driver, size_bytes, note, created_at) "
                "VALUES (?, ?, 'sqlite', 25, 'traversal-test', '2026-12-27T08:00:00Z')",
                (bad_id, "../outside_secret.db"),
            )
            conn.commit()
        finally:
            conn.close()

        try:
            r_dl = ctx.client.request("GET", f"/api/system/backups/{bad_id}/download", token=admin_tok)
            assert_status(r_dl, (400, 403), "path traversal filename '../' phải bị chặn 400/403")
            assert_error_json(r_dl, "path traversal blocked")
            r_ver = ctx.client.request("POST", f"/api/system/backups/{bad_id}/verify", token=admin_tok)
            assert_status(r_ver, 200, "verify traversal record")
            assert_eq(r_ver.json_body["ok"], False, "verify traversal phải ok=false")
            assert_eq(r_ver.json_body["file_exists"], False, "verify traversal phải file_exists=false")
        finally:
            conn2 = open_sqlite_rw_temp(ctx.db_path)
            try:
                conn2.execute("DELETE FROM backup_records WHERE id = ?", (bad_id,))
                conn2.commit()
            finally:
                conn2.close()
            if outside_file.exists():
                outside_file.unlink()

    def tc_048() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        r = ctx.client.request(
            "POST",
            "/api/system/backups",
            token=admin_tok,
            json_body={"note": "to be deleted QA6"},
        )
        assert_status(r, 201, "create backup to delete")
        rec = r.json_body
        state["deleted_backup"] = rec
        if ctx.mode == "spawned" and ctx.backend is not None:
            assert_true((ctx.backend.backup_dir / rec["filename"]).is_file(), "file phải tồn tại trước khi xóa")

        r_del = ctx.client.request("DELETE", f"/api/system/backups/{rec['id']}", token=admin_tok)
        assert_status(r_del, 204, "DELETE /api/system/backups/{id} phải trả 204")
        if ctx.mode == "spawned" and ctx.backend is not None:
            assert_true(
                not (ctx.backend.backup_dir / rec["filename"]).exists(),
                "File vật lý backup phải bị xóa khỏi đĩa",
            )
        assert_status(
            ctx.client.request("DELETE", f"/api/system/backups/{rec['id']}", token=admin_tok),
            404,
            "DELETE lại phải 404",
        )
        assert_status(
            ctx.client.request("POST", f"/api/system/backups/{rec['id']}/verify", token=admin_tok),
            404,
            "verify sau khi xóa phải 404",
        )
        assert_status(
            ctx.client.request("GET", f"/api/system/backups/{rec['id']}/download", token=admin_tok),
            404,
            "download sau khi xóa phải 404",
        )

    def tc_049() -> None:
        if ctx.mode != "spawned" or ctx.backend is None:
            raise SkipTest("Chỉ chạy ở chế độ spawned để ghi hỏng bản sao backup cô lập.")
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        r = ctx.client.request(
            "POST",
            "/api/system/backups",
            token=admin_tok,
            json_body={"note": "corrupt integrity check"},
        )
        assert_status(r, 201, "create backup to corrupt")
        rec = r.json_body
        disk_path = ctx.backend.backup_dir / rec["filename"]
        orig_copy = ctx.backend.temp_dir / f"orig_{rec['filename']}"
        shutil.copy2(disk_path, orig_copy)
        try:
            disk_path.write_bytes(b"NOT A VALID SQLITE DATABASE HEADER" * 50)
            r_ver = ctx.client.request("POST", f"/api/system/backups/{rec['id']}/verify", token=admin_tok)
            assert_status(r_ver, 200, "verify corrupted file")
            assert_eq(r_ver.json_body["ok"], False, "file SQLite hỏng phải ok=false")
            assert_eq(r_ver.json_body["file_exists"], True, "file hỏng vẫn file_exists=true")
            assert_true(bool(r_ver.json_body.get("integrity_message")), "integrity_message không được rỗng")
        finally:
            if orig_copy.exists():
                orig_copy.unlink()
            ctx.client.request("DELETE", f"/api/system/backups/{rec['id']}", token=admin_tok)

    def tc_050() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        tables = list_all_tables(ctx, role="admin", include_inactive=False)
        target_tok = tables[0]["qr_token"]
        menu_resp = ctx.client.request("GET", f"/api/public/qr/{target_tok}/menu")
        assert_status(menu_resp, 200, "get public menu for WAL concurrency")
        # Pick a simple product without required modifiers
        req_gids = {g["id"] for g in menu_resp.json_body["modifier_groups"] if g["is_required"]}
        simple = next(
            p for p in menu_resp.json_body["products"] if not (set(p["modifier_group_ids"]) & req_gids)
        )

        results: List[Any] = []
        errors: List[Exception] = []

        def _do_backup() -> None:
            try:
                rb = ctx.client.request(
                    "POST",
                    "/api/system/backups",
                    token=admin_tok,
                    json_body={"note": "hot wal backup"},
                )
                results.append(rb)
            except Exception as exc:  # noqa: BLE001
                errors.append(exc)

        t = threading.Thread(target=_do_backup)
        t.start()
        rw = ctx.client.request(
            "POST",
            f"/api/public/qr/{target_tok}/orders",
            json_body={
                "customer_name": "Khách WAL Concurrent",
                "items": [{"product_id": simple["id"], "quantity": 1}],
            },
        )
        t.join(timeout=15.0)
        assert_true(not errors, f"Luồng backup song song gặp lỗi: {errors}")
        assert_eq(len(results), 1, "Luồng backup phải hoàn tất")
        assert_status(rw, 201, "Ghi đơn QR song song khi đang backup WAL")
        assert_status(results[0], 201, "Hot backup VACUUM INTO song song")
        hot_id = results[0].json_body["id"]
        try:
            rv = ctx.client.request("POST", f"/api/system/backups/{hot_id}/verify", token=admin_tok)
            assert_status(rv, 200, "verify hot backup")
            assert_eq(rv.json_body["ok"], True, "Hot backup WAL phải toàn vẹn ok=true")
        finally:
            ctx.client.request("DELETE", f"/api/system/backups/{hot_id}", token=admin_tok)

    def tc_051() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        r_empty = ctx.client.request("POST", "/api/system/backups", token=admin_tok, json_body={})
        assert_status(r_empty, 201, "create backup with empty {} body")
        long_note = "G" * 350
        r_long = ctx.client.request(
            "POST",
            "/api/system/backups",
            token=admin_tok,
            json_body={"note": long_note},
        )
        assert_status(r_long, 201, "create backup with >300 char note")
        assert_eq(len(r_long.json_body["note"]), 300, "note phải bị cắt gọn còn tối đa 300 ký tự")
        # Clean up both extra backups
        for rec in (r_empty.json_body, r_long.json_body):
            ctx.client.request("DELETE", f"/api/system/backups/{rec['id']}", token=admin_tok)

    runner.run("TC-P6-039", group, "RBAC admin ONLY trên /api/system/info & /api/system/backups*", tc_039)
    runner.run("TC-P6-040", group, "GET /api/system/info trả đúng metadata & temp BACKUP_DIR", tc_040)
    runner.run("TC-P6-041", group, "POST /api/system/backups tạo file .db nóng (VACUUM INTO)", tc_041)
    runner.run("TC-P6-042", group, "GET /api/system/backups liệt kê mới nhất & cập nhật total_backups", tc_042)
    runner.run("TC-P6-043", group, "POST /verify trả ok=true & table_count >= 28 khớp live DB", tc_043)
    runner.run("TC-P6-044", group, "Mở trực tiếp file backup bằng sqlite3 (integrity_check='ok' & dữ liệu thực)", tc_044)
    runner.run("TC-P6-045", group, "GET /download trả 200, attachment, byte khớp 100% & mở được bằng sqlite3", tc_045)
    runner.run("TC-P6-046", group, "Verify & download khi file vật lý bị xóa ngoài đĩa (Spawned)", tc_046)
    runner.run("TC-P6-047", group, "Chống path traversal '../' trên download & verify (Spawned)", tc_047)
    runner.run("TC-P6-048", group, "DELETE /api/system/backups/{id} xóa cả file đĩa lẫn bản ghi DB (204)", tc_048)
    runner.run("TC-P6-049", group, "Verify phát hiện file .db bị hỏng (ok=false, Spawned)", tc_049)
    runner.run("TC-P6-050", group, "Hot backup VACUUM INTO song song với ghi đơn QR (WAL mode)", tc_050)
    runner.run("TC-P6-051", group, "Backup body rỗng {} & cắt gọn note > 300 ký tự", tc_051)
