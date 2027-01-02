"""Loopback-only Pager workspace with same-origin, token-protected actions."""
import hmac
import json
import re
import secrets
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import BoundedSemaphore
from urllib.parse import parse_qs, urlsplit
import webbrowser

import web_diagnostics
import web_tools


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
    "/ui.js.LEGAL.txt": ("ui.js.LEGAL.txt", "text/plain; charset=utf-8"),
    **{"/" + name: (name, "text/javascript; charset=utf-8") for name in (
        "app.js", "views.js", "icons.js", "overview.js", "tools.js", "diagnostics.js", "session.js", "sql_editor.js", "ui.js")},
    **{"/" + name: (name, "text/css; charset=utf-8") for name in (
        "style.css", "views.css", "tools.css", "diagnostics.css", "ui.css")},
    **{"/" + name: (name, "image/svg+xml") for name in ("pager-logo.svg", "pager-logo-dark.svg")},
}
WEB_ROOT = Path(__file__).resolve().parent / "web"
CONTENT_SECURITY_POLICY = (
    "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; "
    "connect-src 'self'; img-src 'self' data:; font-src 'self'; "
    "object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'"
)
MAX_BODY = 16 * 1024
POST_ROUTES = frozenset(("/api/sql", "/api/terminal", "/api/diagnostics/chat",
                         "/api/diagnostics/chat/checkpoint", "/api/terminal/start", "/api/terminal/cancel", "/api/admin", "/api/sql/lint"))


class PagerHTTPServer(ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = True

    def __init__(self, port, load_view, web_root=WEB_ROOT, *, transport=None, workspace=None, load_edition=None, owner=False):
        if not 0 <= port <= 65535:
            raise ValueError("Port must be between 0 and 65535.")
        self.load_view = load_view
        self.web_root = Path(web_root).resolve()
        self.transport = transport
        self.workspace = workspace or {}
        self.owner = owner
        self.terminal_jobs = web_tools.TerminalJobs()
        self.diagnostics = web_diagnostics.DiagnosticsService(
            load_view, load_edition, (lambda slot: web_diagnostics.article_quality(transport, slot)) if transport else None)
        self.auth_token = secrets.token_urlsafe(32)
        self.csrf_token = secrets.token_urlsafe(32)
        self.view_slots = BoundedSemaphore(4)
        self.sql_slots = BoundedSemaphore(1)
        self.terminal_slots = BoundedSemaphore(2)
        # Never accept a caller-supplied bind address.
        super().__init__(("127.0.0.1", port), PagerHandler)


    def server_close(self):
        self.terminal_jobs.close()
        super().server_close()


class PagerHandler(BaseHTTPRequestHandler):
    server_version = "RedLetterPager"
    sys_version = ""

    def setup(self):
        super().setup()
        self.connection.settimeout(15)

    def log_message(self, format, *args):
        # Request paths and headers can contain private data.
        pass

    def _authority(self):
        return f"127.0.0.1:{self.server.server_address[1]}"

    def _trusted_request(self):
        authority = self._authority()
        hosts = self.headers.get_all("Host", [])
        if hosts != [authority] and not (self.server.server_address[1] == 80 and hosts == ["127.0.0.1"]):
            return False
        allowed = [f"http://{authority}"]
        if self.server.server_address[1] == 80:
            allowed.append("http://127.0.0.1")
        origins = self.headers.get_all("Origin", [])
        if origins and (len(origins) != 1 or origins[0] not in allowed):
            return False
        sites = self.headers.get_all("Sec-Fetch-Site", [])
        return not sites or sites in (["same-origin"], ["none"])

    def _trusted_post(self):
        if not self._trusted_request():
            return False
        origin = self.headers.get_all("Origin", [])
        if len(origin) != 1:
            return False
        tokens = self.headers.get_all("X-Pager-CSRF", [])
        return (len(tokens) == 1 and tokens[0].isascii()
                and hmac.compare_digest(tokens[0], self.server.csrf_token))

    def _authenticated(self):
        values = self.headers.get_all("Authorization", [])
        return (len(values) == 1 and values[0].isascii()
                and hmac.compare_digest(values[0], "Bearer " + self.server.auth_token))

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

    def _path(self):
        # Reject absolute-form request targets, fragments and authority changes.
        if not self.path.startswith("/") or self.path.startswith("//") or "#" in self.path:
            return None
        return urlsplit(self.path)

    def _call(self, callback, slots=None, remote=False):
        if slots is not None and not slots.acquire(blocking=False):
            self._json(503, {"error": "This workspace is busy. Try again shortly."})
            return
        try:
            self._json(200, {"data": callback()})
        except ValueError as error:
            # Validation errors are generated locally. Remote failures are hidden.
            if remote:
                self._json(502, {"error": "Unable to load this view. Check the SSH connection and try again."})
            else:
                self._json(400, {"error": str(error)[:240]})
        except (RuntimeError, OSError, TimeoutError):
            self._json(502, {"error": "Unable to complete this request. Check the connection and try again."})
        except Exception:
            # Handler exceptions can contain command arguments or SQL text.
            # Do not let the HTTP server print them to the terminal.
            self._json(500, {"error": "Unable to complete this request."})
        finally:
            if slots is not None:
                slots.release()

    def do_GET(self):
        if not self._trusted_request():
            self._json(403, {"error": "Request origin is not allowed."})
            return
        path = self._path()
        if path is None:
            self._json(400, {"error": "Invalid request path."})
            return
        if path.path.startswith("/api/") and not self._authenticated():
            self._json(401, {"error": "Open Pager using the private launch link."})
            return
        if path.path == "/api/diagnostics":
            try:
                query = (parse_qs(path.query, keep_blank_values=True, strict_parsing=True, max_num_fields=1)
                         if path.query else {})
                if set(query) - {"slot"} or any(len(v) != 1 for v in query.values()):
                    raise ValueError
            except ValueError:
                self._json(400, {"error": "Invalid diagnostic parameters."})
                return
            slot = query.get("slot", [None])[0]
            self._call(lambda: self.server.diagnostics.report(slot), self.server.view_slots)
            return
        if path.query:
            self._json(404, {"error": "Not found."})
            return
        if path.path == "/api/session":
            self._json(200, {"data": {"csrfToken": self.server.csrf_token}})
            return
        if path.path == "/api/workspace":
            data = {**self.server.workspace, "terminal": web_tools.terminal_capabilities(self.server.owner),
                    "owner": self.server.owner,
                    "sql": {"dialect": "sqlite", "rowLimit": web_tools.ROW_LIMIT,
                            "maxTables": web_tools.MAX_TABLES, "resultLimit": web_tools.RESULT_LIMIT,
                            "source": "sampled"}}
            self._json(200, {"data": data})
            return
        if path.path == "/api/admin/settings":
            if self.server.transport is None:
                self._json(503, {"error": "SSH transport is unavailable."})
            else:
                self._call(lambda: web_tools.admin_settings(self.server.transport), self.server.view_slots, remote=True)
            return
        terminal = re.fullmatch(r"/api/terminal/([A-Za-z0-9_-]{32})", path.path)
        if terminal:
            if not self.server.owner:
                self._json(403, {"error": "Launch Pager with --write to use owner commands."})
            else:
                self._call(lambda: self.server.terminal_jobs.poll(terminal[1]))
            return
        schema = re.fullmatch(r"/api/sql/schema/([a-z_]{1,80})", path.path)
        if schema and self.server.transport is not None:
            self._call(lambda: web_tools.sql_schema(self.server.transport, schema[1]), self.server.view_slots, remote=True)
            return
        if path.path == "/api/sql/tables" and self.server.transport is not None:
            self._call(lambda: web_tools.sql_capabilities(self.server.transport), self.server.sql_slots, remote=True)
            return
        if path.path == "/api/diagnostics/status":
            self._call(self.server.diagnostics.status, self.server.view_slots)
            return
        match = re.fullmatch(r"/api/diagnostics/chat/([A-Za-z0-9_-]{32})", path.path)
        if match:
            self._call(lambda: self.server.diagnostics.poll_chat(match[1]))
            return
        prefix = "/api/views/"
        if path.path.startswith(prefix):
            name = path.path[len(prefix):]
            view = VIEWS.get(name)
            if view is None:
                self._json(404, {"error": "View not found."})
                return
            self._call(lambda: self.server.load_view(view), self.server.view_slots, remote=True)
            return
        asset = ASSETS.get(path.path)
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

    def _read_json(self):
        if self.headers.get_all("Transfer-Encoding"):
            raise ValueError("Transfer encoding is not supported.")
        lengths = self.headers.get_all("Content-Length", [])
        types = self.headers.get_all("Content-Type", [])
        if len(lengths) != 1 or not re.fullmatch(r"[0-9]{1,6}", lengths[0]):
            raise ValueError("A valid content length is required.")
        size = int(lengths[0])
        if not 1 <= size <= MAX_BODY:
            raise ValueError("Request exceeds the size limit.")
        if len(types) != 1 or types[0].split(";", 1)[0].strip().lower() != "application/json":
            raise ValueError("Use application/json.")
        body = self.rfile.read(size)
        if len(body) != size:
            raise ValueError("Incomplete request body.")
        try:
            def invalid_constant(_):
                raise ValueError
            data = json.loads(body.decode("utf-8"), parse_constant=invalid_constant)
        except (ValueError, UnicodeDecodeError, RecursionError):
            raise ValueError("Invalid JSON request.") from None
        if not isinstance(data, dict):
            raise ValueError("Provide a JSON object.")
        return data

    def do_POST(self):
        path = self._path()
        if path is None or path.query or path.path not in POST_ROUTES:
            self._method_not_allowed()
            return
        if not self._authenticated():
            self._json(401, {"error": "Open Pager using the private launch link."})
            return
        if not self._trusted_post():
            self._json(403, {"error": "Request origin or session token is not allowed."})
            return
        try:
            body = self._read_json()
        except (ValueError, OSError) as error:
            self._json(400, {"error": str(error)[:240]})
            return
        if path.path in ("/api/sql", "/api/terminal") and self.server.transport is None:
            self._json(503, {"error": "The workspace transport is unavailable."})
            return
        if path.path in ("/api/terminal/start", "/api/terminal/cancel", "/api/admin"):
            if not self.server.owner:
                self._json(403, {"error": "Launch Pager with --write to enable owner administration."})
                return
            if self.server.transport is None:
                self._json(503, {"error": "SSH transport is unavailable."})
                return
            if path.path == "/api/terminal/start":
                self._call(lambda: self.server.terminal_jobs.start(self.server.transport, body))
            elif path.path == "/api/terminal/cancel":
                if set(body) != {"id"} or not isinstance(body["id"], str):
                    self._json(400, {"error": "Provide the command session ID."})
                else:
                    self._call(lambda: self.server.terminal_jobs.cancel(body["id"]))
            else:
                self._call(lambda: web_tools.run_admin(self.server.transport, body), self.server.terminal_slots)
            return
        if path.path == "/api/sql/lint":
            self._call(lambda: web_tools.lint_sql(body), self.server.sql_slots)
        elif path.path == "/api/sql":
            self._call(lambda: web_tools.run_sql(self.server.transport, body), self.server.sql_slots)
        elif path.path == "/api/terminal":
            self._call(lambda: web_tools.run_terminal(self.server.transport, body), self.server.terminal_slots)
        elif path.path == "/api/diagnostics/chat":
            if set(body) - {"message", "sessionId", "slot"} or "message" not in body:
                self._json(400, {"error": "Invalid diagnostic chat request."})
                return
            self._call(lambda: self.server.diagnostics.start_chat(body["message"], body.get("sessionId"), body.get("slot")),
                       self.server.view_slots)
        else:
            if set(body) != {"jobId"}:
                self._json(400, {"error": "Invalid checkpoint request."})
                return
            self._call(lambda: self.server.diagnostics.restore_checkpoint(body["jobId"]))

    def _method_not_allowed(self):
        self._json(405, {"error": "Method not allowed."}, (("Allow", "GET, POST"),))

    do_HEAD = do_PUT = do_PATCH = do_DELETE = do_OPTIONS = do_TRACE = do_CONNECT = _method_not_allowed


def serve(load_view, port=8765, open_browser=True, *, transport=None, workspace=None, load_edition=None, owner=False):
    with PagerHTTPServer(port, load_view, transport=transport, workspace=workspace, load_edition=load_edition, owner=owner) as server:
        address = f"http://127.0.0.1:{server.server_address[1]}/#pager-key={server.auth_token}"
        print("Open the private launch link below. It grants access until Pager stops. Do not share it.", flush=True)
        print(address, flush=True)
        print("Owner administration enabled." if owner else "Read-only workspace. Add --write for owner administration.", flush=True)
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
