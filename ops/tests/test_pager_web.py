import http.client
import json
from pathlib import Path
import sys
import tempfile
from threading import Thread
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "ops/pager"))
import web_server


class PagerWebTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        (self.root / "index.html").write_text("<h1>Pager</h1>", encoding="utf-8")
        self.views = []

        def load_view(view):
            self.views.append(view)
            return {"view": view}

        self.server = web_server.PagerHTTPServer(0, load_view, self.root)
        self.thread = Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()
        self.addCleanup(self.stop_server)
        self.port = self.server.server_address[1]

    def stop_server(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join()

    def request(self, path, method="GET", headers=None, authenticated=True, body=None):
        connection = http.client.HTTPConnection("127.0.0.1", self.port, timeout=3)
        try:
            request_headers = dict(headers or {})
            if authenticated:
                request_headers.setdefault("Authorization", "Bearer " + self.server.auth_token)
            connection.request(method, path, body=body, headers=request_headers)
            response = connection.getresponse()
            return response.status, dict(response.getheaders()), response.read()
        finally:
            connection.close()

    def test_only_named_read_views_are_available(self):
        self.assertEqual(self.server.server_address[0], "127.0.0.1")
        for slug, view in web_server.VIEWS.items():
            status, headers, body = self.request("/api/views/" + slug)
            self.assertEqual(status, 200)
            self.assertEqual(json.loads(body), {"data": {"view": view}})
            self.assertEqual(headers["Cache-Control"], "no-store")
            self.assertEqual(headers["X-Content-Type-Options"], "nosniff")
            self.assertIn("frame-ancestors 'none'", headers["Content-Security-Policy"])
            self.assertNotIn("Access-Control-Allow-Origin", headers)
        self.assertEqual(len(self.views), 7)
        for path in ("/api/views/config", "/api/views/overview?action=write", "/api/trace", "/../index.html"):
            self.assertEqual(self.request(path)[0], 404)
        for method in ("POST", "PUT", "DELETE", "PATCH", "OPTIONS", "HEAD"):
            self.assertEqual(self.request("/api/views/overview", method)[0], 405)
        self.assertEqual(len(self.views), 7)

    def test_origin_host_and_fetch_metadata_are_checked_before_loading(self):
        authority = f"127.0.0.1:{self.port}"
        for headers in (
            {"Host": f"attacker.example:{self.port}"},
            {"Origin": "https://attacker.example"},
            {"Origin": "null"},
            {"Sec-Fetch-Site": "cross-site"},
            {"Sec-Fetch-Site": "same-site"},
        ):
            self.assertEqual(self.request("/api/views/overview", headers=headers)[0], 403)
            self.assertEqual(self.request("/", headers=headers)[0], 403)
        self.assertEqual(self.views, [])
        self.assertEqual(self.request("/api/views/overview", headers={
            "Origin": f"http://{authority}", "Sec-Fetch-Site": "same-origin"
        })[0], 200)

    def test_assets_are_allowlisted_and_cannot_escape_web_root(self):
        status, headers, body = self.request("/")
        self.assertEqual((status, body), (200, b"<h1>Pager</h1>"))
        self.assertEqual(headers["Content-Type"], "text/html; charset=utf-8")
        (self.root / "private.txt").write_text("private", encoding="utf-8")
        self.assertEqual(self.request("/private.txt")[0], 404)
        with tempfile.TemporaryDirectory() as outside:
            target = Path(outside) / "private.js"
            target.write_text("private", encoding="utf-8")
            (self.root / "app.js").symlink_to(target)
            self.assertEqual(self.request("/app.js")[0], 404)

    def test_failed_remote_requests_do_not_disclose_errors(self):
        def fail(_):
            raise RuntimeError("private remote error")

        self.server.load_view = fail
        status, _, body = self.request("/api/views/overview")
        self.assertEqual(status, 502)
        self.assertNotIn(b"private remote error", body)
        self.assertIn("error", json.loads(body))

    def test_concurrent_remote_requests_are_bounded(self):
        for _ in range(4):
            self.assertTrue(self.server.view_slots.acquire(blocking=False))
        try:
            self.assertEqual(self.request("/api/views/overview")[0], 503)
            self.assertEqual(self.views, [])
        finally:
            for _ in range(4):
                self.server.view_slots.release()

    def test_api_requires_private_launch_capability(self):
        for path in ("/api/session", "/api/workspace", "/api/views/overview", "/api/diagnostics"):
            status, _, body = self.request(path, authenticated=False)
            self.assertEqual(status, 401)
            self.assertNotIn(self.server.csrf_token.encode(), body)
        self.assertEqual(self.request("/api/views/overview", headers={"Authorization": "Bearer incorrect"})[0], 401)
        self.assertEqual(self.views, [])
        status, _, body = self.request("/api/session")
        self.assertEqual(status, 200)
        self.assertEqual(json.loads(body)["data"]["csrfToken"], self.server.csrf_token)

    def test_post_requires_capability_origin_csrf_and_json(self):
        authority = f"http://127.0.0.1:{self.port}"
        valid = {"Origin": authority, "X-Pager-CSRF": self.server.csrf_token, "Content-Type": "application/json"}
        body = json.dumps({"target": "ssh", "command": "rm -rf /"})
        for headers, authenticated, status in (
            (valid, False, 401),
            ({"Content-Type": "application/json"}, True, 403),
            ({**valid, "Origin": "https://attacker.example"}, True, 403),
            ({**valid, "X-Pager-CSRF": "invalid"}, True, 403),
            ({**valid, "Content-Type": "text/plain"}, True, 400),
        ):
            self.assertEqual(self.request("/api/terminal", "POST", headers, authenticated, body)[0], status)
        self.assertEqual(self.request("/api/terminal", "POST", valid, True, "{invalid")[0], 400)
        self.assertEqual(self.request("/api/terminal", "POST", valid, True, "x" * (web_server.MAX_BODY + 1))[0], 400)

    def test_post_actions_are_explicit_and_do_not_execute_rejected_commands(self):
        self.server.transport = object()
        headers = {"Origin": f"http://127.0.0.1:{self.port}", "X-Pager-CSRF": self.server.csrf_token,
                   "Content-Type": "application/json"}
        body = json.dumps({"target": "ssh", "command": "uptime; cat /etc/shadow"})
        status, _, response = self.request("/api/terminal", "POST", headers, True, body)
        self.assertEqual(status, 400)
        self.assertNotIn(b"/etc/shadow", response)
        self.assertEqual(self.request("/api/terminal", "POST", headers, True,
                                      json.dumps({"target": "ssh", "command": "uptime", "extra": 1}))[0], 400)

    def test_workspace_and_sql_routes_return_scoped_data(self):
        transport = Mock()
        def request(action, **params):
            if action == "tables":
                return ["feed_reports", "admin_secrets"]
            if action == "table":
                return {"rows": [{"id": 1}, {"id": 2}], "more": False}
            raise AssertionError("Unexpected action")
        transport.request.side_effect = request
        self.server.transport = transport
        self.server.workspace = {"host": "example.test", "environment": "staging"}
        status, _, response = self.request("/api/workspace")
        workspace = json.loads(response)["data"]
        self.assertEqual(status, 200)
        self.assertEqual(workspace["environment"], "staging")
        self.assertEqual(workspace["sql"]["source"], "sampled")
        status, _, response = self.request("/api/sql/tables")
        self.assertEqual(json.loads(response)["data"]["tables"], ["feed_reports"])
        headers = {"Origin": f"http://127.0.0.1:{self.port}", "X-Pager-CSRF": self.server.csrf_token,
                   "Content-Type": "application/json"}
        body = json.dumps({"query": "SELECT count(*) AS n FROM feed_reports", "tables": ["feed_reports"]})
        status, _, response = self.request("/api/sql", "POST", headers, True, body)
        result = json.loads(response)["data"]
        self.assertEqual(status, 200)
        self.assertEqual((result["columns"], result["rows"]), (["n"], [[2]]))
        self.assertEqual(result["source"]["loaded"]["feed_reports"]["rows"], 2)

    def test_owner_routes_require_launch_permission_and_authentication(self):
        self.server.transport = Mock()
        headers = {"Origin": f"http://127.0.0.1:{self.port}", "X-Pager-CSRF": self.server.csrf_token,
                   "Content-Type": "application/json"}
        request = json.dumps({"target": "azure", "command": "az login", "confirmed": True})
        self.assertEqual(self.request("/api/terminal/start", "POST", headers, True, request)[0], 403)
        self.server.owner = True
        self.assertEqual(self.request("/api/terminal/start", "POST", headers, False, request)[0], 401)
        with patch.object(self.server.terminal_jobs, "start", return_value={"id": "x" * 32}) as start:
            self.assertEqual(self.request("/api/terminal/start", "POST", headers, True, request)[0], 200)
            start.assert_called_once_with(self.server.transport, json.loads(request))

    def test_diagnostics_routes_use_only_typed_requests(self):
        service = Mock()
        service.report.return_value = {"slot": "example"}
        service.start_chat.return_value = {"jobId": "a" * 32, "status": "running"}
        service.poll_chat.return_value = {"status": "completed"}
        service.restore_checkpoint.return_value = {"sessionId": "b" * 32}
        self.server.diagnostics = service
        self.assertEqual(self.request("/api/diagnostics")[0], 200)
        service.report.assert_called_once_with(None)
        service.report.reset_mock()
        status, _, _ = self.request("/api/diagnostics?slot=2027-01-02T00%3A00%3A00Z")
        self.assertEqual(status, 200)
        service.report.assert_called_once_with("2027-01-02T00:00:00Z")
        self.assertEqual(self.request("/api/diagnostics?slot=x&slot=y")[0], 400)
        headers = {"Origin": f"http://127.0.0.1:{self.port}", "X-Pager-CSRF": self.server.csrf_token,
                   "Content-Type": "application/json"}
        self.assertEqual(self.request("/api/diagnostics/chat", "POST", headers, True,
                                      json.dumps({"message": "Why?"}))[0], 200)
        service.start_chat.assert_called_once_with("Why?", None, None)
        self.assertEqual(self.request("/api/diagnostics/chat/" + "a" * 32)[0], 200)
        service.poll_chat.assert_called_once_with("a" * 32)
        self.assertEqual(self.request("/api/diagnostics/chat/checkpoint", "POST", headers, True,
                                      json.dumps({"jobId": "a" * 32}))[0], 200)
        service.restore_checkpoint.assert_called_once_with("a" * 32)
        self.assertEqual(self.request("/api/diagnostics/chat", "POST", headers, True,
                                      json.dumps({"message": "Why?", "command": "anything"}))[0], 400)


if __name__ == "__main__":
    unittest.main()
