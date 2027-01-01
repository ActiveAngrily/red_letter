"""Loopback-only, read-only HTTP interface for the Pager dashboard."""
import json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import BoundedSemaphore
import webbrowser


VIEWS = {
    "overview": "Overview",
    "pipeline": "Pipeline",
    "sources": "Sources",
    "models": "Models",
    "editions": "Editions",
    "analytics": "Analytics",
    "operations": "Operations",
}
ASSETS = {
    "/": ("index.html", "text/html; charset=utf-8"),
    "/app.js": ("app.js", "text/javascript; charset=utf-8"),
    "/views.js": ("views.js", "text/javascript; charset=utf-8"),
    "/icons.js": ("icons.js", "text/javascript; charset=utf-8"),
    "/style.css": ("style.css", "text/css; charset=utf-8"),
}
WEB_ROOT = Path(__file__).resolve().parent / "web"
CONTENT_SECURITY_POLICY = (
    "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; "
    "connect-src 'self'; img-src 'self' data:; font-src 'self'; "
    "object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'"
)


class PagerHTTPServer(ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = True

    def __init__(self, port, load_view, web_root=WEB_ROOT):
        if not 0 <= port <= 65535:
            raise ValueError("Port must be between 0 and 65535.")
        self.load_view = load_view
        self.web_root = Path(web_root).resolve()
        self.view_slots = BoundedSemaphore(4)
        # Never accept a caller-supplied bind address.
        super().__init__(("127.0.0.1", port), PagerHandler)


class PagerHandler(BaseHTTPRequestHandler):
    server_version = "RedLetterPager"
    sys_version = ""

    def setup(self):
        super().setup()
        self.connection.settimeout(15)

    def log_message(self, format, *args):
        # Request paths and headers can contain private data.
        pass

    def _trusted_request(self):
        port = self.server.server_address[1]
        authority = f"127.0.0.1:{port}"
        hosts = self.headers.get_all("Host", [])
        if hosts != [authority] and not (port == 80 and hosts == ["127.0.0.1"]):
            return False
        origins = self.headers.get_all("Origin", [])
        if origins and origins != [f"http://{authority}"] and not (
            port == 80 and origins == ["http://127.0.0.1"]
        ):
            return False
        sites = self.headers.get_all("Sec-Fetch-Site", [])
        return not sites or sites in (["same-origin"], ["none"])

    def _send(self, status, content, content_type, extra_headers=()):
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(content)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Security-Policy", CONTENT_SECURITY_POLICY)
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("X-Frame-Options", "DENY")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.send_header("Permissions-Policy", "camera=(), microphone=(), geolocation=()")
        for name, value in extra_headers:
            self.send_header(name, value)
        self.end_headers()
        try:
            self.wfile.write(content)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def _json(self, status, data, extra_headers=()):
        content = json.dumps(data, ensure_ascii=True, allow_nan=False).encode("utf-8")
        self._send(status, content, "application/json; charset=utf-8", extra_headers)

    def do_GET(self):
        if not self._trusted_request():
            self._json(403, {"error": "Request origin is not allowed."})
            return
        prefix = "/api/views/"
        if self.path.startswith(prefix):
            name = self.path[len(prefix):]
            view = VIEWS.get(name)
            if view is None:
                self._json(404, {"error": "View not found."})
                return
            if not self.server.view_slots.acquire(blocking=False):
                self._json(503, {"error": "Too many views are loading. Try again shortly."})
                return
            try:
                data = self.server.load_view(view)
                self._json(200, {"data": data})
            except (ValueError, RuntimeError, OSError):
                self._json(502, {"error": "Unable to load this view. Check the SSH connection and try again."})
            finally:
                self.server.view_slots.release()
            return
        asset = ASSETS.get(self.path)
        if asset is None:
            self._json(404, {"error": "Not found."})
            return
        filename, content_type = asset
        path = self.server.web_root / filename
        try:
            # Refuse symlinks that would serve a file outside the asset directory.
            if path.resolve().parent != self.server.web_root:
                raise OSError("Invalid asset")
            content = path.read_bytes()
        except OSError:
            self._json(404, {"error": "Asset not found."})
            return
        self._send(200, content, content_type)

    def _method_not_allowed(self):
        self._json(405, {"error": "Only GET is supported."}, (("Allow", "GET"),))

    do_HEAD = do_POST = do_PUT = do_PATCH = do_DELETE = do_OPTIONS = do_TRACE = do_CONNECT = _method_not_allowed


def serve(load_view, port=8765, open_browser=True):
    with PagerHTTPServer(port, load_view) as server:
        address = f"http://127.0.0.1:{server.server_address[1]}/"
        print(f"Red Letter Pager is available at {address}", flush=True)
        print("Press Ctrl+C to stop.", flush=True)
        if open_browser:
            try:
                webbrowser.open(address)
            except webbrowser.Error:
                pass
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
    return 0
