import http.client
import json
from pathlib import Path
import sys
import tempfile
from threading import Thread
import unittest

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

    def request(self, path, method="GET", headers=None):
        connection = http.client.HTTPConnection("127.0.0.1", self.port, timeout=3)
        try:
            connection.request(method, path, headers=headers or {})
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


if __name__ == "__main__":
    unittest.main()
