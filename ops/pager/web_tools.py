"""Bounded SQL samples and authenticated terminal commands for Pager.

Database requests use the existing owner gateway's named, sanitized table views.
SQL executes in a disposable in-memory SQLite connection on the user's machine.
"""
import json
import os
import re
import shlex
import signal
import secrets
from threading import Event, Lock, Thread
import sqlite3
import subprocess
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing

# Deliberately exclude credential metadata, audit records, and private tables.
SQL_TABLES = frozenset("""
feed_reports feed_health feed_sightings feed_report_revisions
 discovery_clusters discovery_cluster_snapshots discovery_cluster_reports discovery_snapshot_reports
 source_snapshots source_retrieval_observations source_snapshot_images media_assets
 newsroom_assignments newsroom_assignment_versions newsroom_assignment_sources newsroom_jobs
 newsroom_drafts newsroom_reviews newsroom_events newsroom_dependencies newsroom_model_calls
 newsroom_edition_plans staged_editions editions articles article_revisions article_revision_evidence
 live_events briefing ops_stage_runs ops_pipeline_events ops_feed_poll_attempts ops_model_deferrals
 newsroom_job_attempts ops_admin_operations feed_poll_jobs feed_poll_attempts feed_report_observations
 discovery_membership_events report_embeddings article_aliases schema_migrations
""".split())
ROW_LIMIT = 100
MAX_TABLES = 6
RESULT_LIMIT = 100
MAX_QUERY = 10000
MAX_RESULT_BYTES = 256 * 1024
MAX_SAMPLE_BYTES = 8 * 1024 * 1024
MAX_CELL_BYTES = 1024 * 1024
MAX_RESULT_COLUMNS = 64
MAX_COMMAND_OUTPUT = 128 * 1024
COMMAND_TIMEOUT = 45
AZURE_ENV = {"AZURE_CORE_COLLECT_TELEMETRY": "0", "AZURE_CORE_NO_COLOR": "1",
             "AZURE_EXTENSION_USE_DYNAMIC_INSTALL": "no", "AZURE_CORE_DISABLE_CONFIRM_PROMPT": "true"}

# Functions with no filesystem, extension-loading, or connection side effects.
SQL_FUNCTIONS = frozenset("""
abs avg coalesce count date datetime dense_rank first_value glob ifnull iif instr
json_array_length json_extract json_type json_valid julianday lag last_value lead
length like lower ltrim max min nth_value ntile nullif percent_rank rank round
row_number rtrim strftime substr substring sum time total trim typeof unicode
unixepoch upper
""".split())


def sql_capabilities(transport):
    available = transport.request("tables")
    if not isinstance(available, list) or not all(isinstance(t, str) for t in available):
        raise RuntimeError("The server returned an invalid table list.")
    return {"tables": sorted(SQL_TABLES.intersection(available)), "dialect": "sqlite",
            "rowLimit": ROW_LIMIT, "maxTables": MAX_TABLES, "resultLimit": RESULT_LIMIT,
            "functions": sorted(SQL_FUNCTIONS)}


def _quote_identifier(name):
    if not isinstance(name, str) or not name or len(name) > 256 or "\x00" in name:
        raise RuntimeError("The server returned an invalid column name.")
    return '"' + name.replace('"', '""') + '"'


def sql_schema(transport, table):
    if table not in SQL_TABLES:
        raise ValueError("Unknown or protected table.")
    result = transport.request("table", table=table, limit=1, offset=0)
    rows = result.get("rows") if isinstance(result, dict) else None
    if not isinstance(rows, list) or len(rows) > 1 or not all(isinstance(row, dict) for row in rows):
        raise RuntimeError("Invalid table schema response.")
    columns = list(rows[0]) if rows else []
    if len(columns) > 256:
        raise ValueError("Too many columns.")
    return {"table": table, "columns": columns}


def lint_sql(request):
    """Prepare against schema-only SQLite tables; never execute a user query."""
    if not isinstance(request, dict) or set(request) != {"query", "schemas"}:
        raise ValueError("Provide a query and schemas.")
    query, schemas = request["query"], request["schemas"]
    if not isinstance(query, str) or len(query) > MAX_QUERY or not isinstance(schemas, dict) or len(schemas) > MAX_TABLES:
        raise ValueError("Invalid query or schema list.")
    if not query.strip():
        return {"valid": False, "message": "Enter a SELECT or WITH query."}
    if "||" in query or not re.match(r"^\s*(select|with)\b", query, flags=re.IGNORECASE):
        return {"valid": False, "message": "Enter one SQLite SELECT or WITH query."}
    with closing(sqlite3.connect(":memory:")) as conn:
        for table, columns in schemas.items():
            if table not in SQL_TABLES or not isinstance(columns, list) or len(columns) > 256 or not all(isinstance(column, str) for column in columns):
                raise ValueError("Invalid schema.")
            names = ", ".join(_quote_identifier(column) for column in columns) or "__empty_sample__"
            try:
                conn.execute(f"CREATE TABLE {_quote_identifier(table)} ({names})")
            except sqlite3.Error:
                raise ValueError("Invalid schema columns.") from None
        conn.execute("PRAGMA query_only=ON")
        if hasattr(conn, "setlimit"):
            conn.setlimit(sqlite3.SQLITE_LIMIT_SQL_LENGTH, MAX_QUERY + 32)
            conn.setlimit(sqlite3.SQLITE_LIMIT_EXPR_DEPTH, 60)
            conn.setlimit(sqlite3.SQLITE_LIMIT_COMPOUND_SELECT, 20)
            conn.setlimit(sqlite3.SQLITE_LIMIT_VDBE_OP, 100000)
        def authorize(action, first, second, database, trigger):
            if action == sqlite3.SQLITE_SELECT:
                return sqlite3.SQLITE_OK
            if action == sqlite3.SQLITE_READ and first in schemas:
                return sqlite3.SQLITE_OK
            if action == sqlite3.SQLITE_FUNCTION and (second or "").lower() in SQL_FUNCTIONS:
                return sqlite3.SQLITE_OK
            return sqlite3.SQLITE_DENY
        conn.set_authorizer(authorize)
        try:
            conn.execute("EXPLAIN " + query)
            plan = [{"step": row[0], "parent": row[1], "operation": row[3]}
                    for row in conn.execute("EXPLAIN QUERY PLAN " + query).fetchmany(40)]
            return {"valid": True, "message": "SQL syntax and sampled schema validated.", "plan": plan}
        except (sqlite3.Error, sqlite3.Warning, MemoryError) as error:
            return {"valid": False, "message": str(error)[:200] or "SQL validation failed."}


def _fetch_sample(transport, table):
    rows = []
    more, size = False, 0
    while len(rows) < ROW_LIMIT:
        result = transport.request("table", table=table, limit=min(50, ROW_LIMIT - len(rows)), offset=len(rows))
        if not isinstance(result, dict) or not isinstance(result.get("rows"), list):
            raise RuntimeError("The server returned an invalid table sample.")
        page = result["rows"]
        if len(page) > min(50, ROW_LIMIT - len(rows)) or not all(isinstance(row, dict) for row in page):
            raise RuntimeError("The server returned an invalid table sample.")
        size += len(json.dumps(page, ensure_ascii=True, allow_nan=False).encode("utf-8"))
        if size > MAX_SAMPLE_BYTES:
            raise RuntimeError("This table sample exceeds the workspace size limit.")
        rows.extend(page)
        more = result.get("more") is True
        if not page or not more:
            break
    return rows, more


def _value(value):
    if isinstance(value, (dict, list)):
        value = json.dumps(value, ensure_ascii=True, separators=(",", ":"), allow_nan=False)
    if isinstance(value, bool):
        return int(value)
    if isinstance(value, str) and len(value.encode("utf-8")) > MAX_CELL_BYTES:
        raise ValueError("A sampled value exceeds the workspace cell size limit.")
    if value is None or isinstance(value, (str, int, float)):
        return value
    raise RuntimeError("The server returned an unsupported value.")


def run_sql(transport, request):
    if not isinstance(request, dict) or set(request) != {"query", "tables"}:
        raise ValueError("Provide a query and a list of tables.")
    query, tables = request["query"], request["tables"]
    if (not isinstance(query, str) or not query.strip() or len(query) > MAX_QUERY or "||" in query
            or not re.match(r"^\s*(select|with)\b", query, flags=re.IGNORECASE)):
        raise ValueError("Enter one SQLite SELECT or WITH query.")
    if (not isinstance(tables, list) or not 1 <= len(tables) <= MAX_TABLES
            or not all(isinstance(t, str) and t in SQL_TABLES for t in tables)
            or len(set(tables)) != len(tables)):
        raise ValueError(f"Select 1 to {MAX_TABLES} distinct available tables.")

    # Fetch only tables explicitly selected by the user. Each page is limited by
    # the gateway as well. No SQL text is sent over SSH.
    with ThreadPoolExecutor(max_workers=min(3, len(tables))) as pool:
        samples = dict(zip(tables, pool.map(lambda table: _fetch_sample(transport, table), tables)))
    loaded = {}
    with closing(sqlite3.connect(":memory:")) as connection, closing(sqlite3.connect(":memory:")) as json_connection:
        json_budget = 32 * 1024 * 1024
        def extract_json(*args):
            nonlocal json_budget
            # SQLite's variadic json_extract can concatenate an arbitrarily
            # large number of values on older Python/SQLite installations.
            # Use a fixed, parameterized operation with one path per call.
            if len(args) != 2:
                raise ValueError("Use one JSON path per extraction.")
            json_budget -= len(args[0]) if isinstance(args[0], (str, bytes)) else 0
            if json_budget < 0:
                raise ValueError("JSON extraction exceeds the workspace size limit.")
            result = json_connection.execute("SELECT json_extract(?, ?)", args).fetchone()[0]
            if isinstance(result, (str, bytes)) and len(result) > MAX_CELL_BYTES:
                raise ValueError("JSON result exceeds the workspace size limit.")
            return result

        connection.create_function("json_extract", -1, extract_json, deterministic=True)
        for table, (rows, more) in samples.items():
            columns = list(dict.fromkeys(key for row in rows for key in row))
            if len(columns) > 256:
                raise RuntimeError("A table sample has too many columns.")
            # An empty table has no columns in the gateway response. It still
            # supports COUNT(*), and the result metadata identifies this case.
            if columns:
                names = ", ".join(_quote_identifier(column) for column in columns)
                connection.execute(f"CREATE TABLE {_quote_identifier(table)} ({names})")
                placeholders = ",".join("?" for _ in columns)
                connection.executemany(
                    f"INSERT INTO {_quote_identifier(table)} ({names}) VALUES ({placeholders})",
                    [tuple(_value(row.get(column)) for column in columns) for row in rows],
                )
            else:
                connection.execute(f"CREATE TABLE {_quote_identifier(table)} (__empty_sample__)")
            loaded[table] = {"rows": len(rows), "more": more, "columnsAvailable": bool(columns)}
        connection.commit()
        connection.execute("PRAGMA query_only=ON")
        # Python 3.11 exposes SQLite's per-connection limits. On Python 3.10,
        # the authorizer, query length, time and result limits still apply.
        if hasattr(connection, "setlimit"):
            for limit, amount in (
                (sqlite3.SQLITE_LIMIT_LENGTH, 2 * 1024 * 1024),
                (sqlite3.SQLITE_LIMIT_SQL_LENGTH, MAX_QUERY + 32),
                (sqlite3.SQLITE_LIMIT_COLUMN, 256),
                (sqlite3.SQLITE_LIMIT_EXPR_DEPTH, 60),
                (sqlite3.SQLITE_LIMIT_COMPOUND_SELECT, 20),
                (sqlite3.SQLITE_LIMIT_VDBE_OP, 100000),
                (sqlite3.SQLITE_LIMIT_ATTACHED, 0),
            ):
                connection.setlimit(limit, amount)

        def authorize(action, first, second, database, trigger):
            if action == sqlite3.SQLITE_SELECT:
                return sqlite3.SQLITE_OK
            # SQLite reports no database name for COUNT(*) and SELECT 1 FROM
            # table. The table must still be one of the selected samples.
            if action == sqlite3.SQLITE_READ and first in samples and (
                    database == "main" or (database is None and second == "")):
                return sqlite3.SQLITE_OK
            if action == sqlite3.SQLITE_FUNCTION and (second or "").lower() in SQL_FUNCTIONS:
                return sqlite3.SQLITE_OK
            return sqlite3.SQLITE_DENY

        connection.set_authorizer(authorize)
        deadline = time.monotonic() + 3
        steps = 0

        def progress():
            nonlocal steps
            steps += 1
            return int(steps > 10000 or time.monotonic() > deadline)

        connection.set_progress_handler(progress, 100)
        try:
            cursor = connection.execute(query)
            if cursor.description is None:
                raise ValueError("Only SELECT queries are available.")
            if len(cursor.description) > MAX_RESULT_COLUMNS:
                raise ValueError(f"Select no more than {MAX_RESULT_COLUMNS} columns.")
            columns = [column[0] for column in cursor.description]
            rows, size, truncated = [], 0, False
            for row in cursor:
                value = [item.hex() if isinstance(item, bytes) else item for item in row]
                encoded = json.dumps(value, ensure_ascii=True, allow_nan=False).encode("utf-8")
                if len(rows) >= RESULT_LIMIT or size + len(encoded) > MAX_RESULT_BYTES:
                    truncated = True
                    break
                rows.append(value)
                size += len(encoded)
        except (sqlite3.Error, sqlite3.Warning, OverflowError, MemoryError, ValueError) as error:
            # SQLite error text may include user SQL or sampled data. It is safe
            # to show a bounded message in this local owner session.
            message = str(error)[:200] or "Query exceeds resource limits"
            raise ValueError("SQLite query failed: " + message) from None
        return {"columns": columns, "rows": rows, "truncated": truncated,
                "source": {"type": "sampled", "dialect": "sqlite", "rowsPerTable": ROW_LIMIT,
                           "loaded": loaded}}


# Commands are selected by their entire command path. Flags and values are
# validated separately, and no shell evaluates local commands.
AZURE_PATHS = frozenset(tuple(path.split()) for path in (
    "account show", "account list", "group show", "group list",
    "vm show", "vm list", "vm get-instance-view",
    "network nsg show", "network nsg list", "network nsg rule show", "network nsg rule list",
    "network nic show", "network nic list", "network vnet show", "network vnet list",
    "network vnet subnet show", "network vnet subnet list",
    "resource list", "monitor activity-log list",
))
AZURE_FLAGS = {
    "-g": "--resource-group", "--resource-group": "--resource-group",
    "-n": "--name", "--name": "--name",
    "--subscription": "--subscription", "--ids": "--ids", "--location": "--location",
}
SSH_COMMANDS = {
    "uptime": ["uptime"],
    "hostname": ["hostname"],
    "uname -a": ["uname", "-a"],
    "df -h": ["df", "-h"],
    "free -h": ["free", "-h"],
    "docker ps": ["docker", "ps", "--format", "table {{.Names}}\t{{.Status}}\t{{.Image}}"],
    "release status": ["systemctl", "show", "red-letter-release-poll.timer", "--property=ActiveState", "--value"],
    "backup status": ["systemctl", "show", "red-letter-backup.service", "--property=Result", "--value"],
    "watchdog status": ["systemctl", "show", "red-letter-watchdog.service", "--property=Result", "--value"],
}


def terminal_capabilities(owner=False):
    return {"azure": True, "ssh": True, "remoteAzure": True, "owner": owner,
            "azureCommands": ["az " + " ".join(path) for path in sorted(AZURE_PATHS)],
            "azureOptions": list(AZURE_FLAGS), "sshCommands": sorted(SSH_COMMANDS)}


def _azure_args(words):
    if words == ["az", "--version"]:
        return words
    if not words or words[0] != "az":
        raise ValueError("Start the command with az.")
    words = words[1:]
    path = next((path for path in sorted(AZURE_PATHS, key=len, reverse=True)
                 if tuple(words[:len(path)]) == path), None)
    if path is None:
        raise ValueError("That Azure command is not available in the read-only terminal.")
    tail = words[len(path):]
    if len(tail) % 2:
        raise ValueError("Azure options require a separate value.")
    seen, options = set(), []
    for index in range(0, len(tail), 2):
        flag, value = tail[index:index+2]
        canonical = AZURE_FLAGS.get(flag)
        if canonical is None or canonical in seen:
            raise ValueError("That Azure option is unavailable or repeated.")
        pattern = r"/subscriptions/[A-Za-z0-9_./()@ -]{1,500}" if canonical == "--ids" else r"[A-Za-z0-9][A-Za-z0-9_.() -]{0,179}"
        if not re.fullmatch(pattern, value) or value != value.strip():
            raise ValueError("Invalid Azure option value.")
        seen.add(canonical)
        options.extend((canonical, value))
    return ["az", *path, *options, "--output", "json", "--only-show-errors"]


def _clean_output(raw):
    text = raw.decode("utf-8", errors="replace")
    text = re.sub(r"\x1b\[[0-?]*[ -/]*[@-~]", "", text)
    return "".join(c for c in text if c in "\n\t" or c.isprintable())


def _run_bounded(args, env=None, *, timeout=None, progress=None, cancel=None):
    # A selector drains both pipes concurrently and caps memory even for a
    # misbehaving subprocess. No stdin is available to command-line tools.
    import selectors
    try:
        process = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                   stderr=subprocess.PIPE, start_new_session=True, env=env)
    except OSError:
        return {"stdout": "", "stderr": "The requested command is unavailable.", "exitCode": 127,
                "truncated": False}
    buffers = {"stdout": bytearray(), "stderr": bytearray()}
    deadline, total, truncated, timed_out = time.monotonic() + (timeout or COMMAND_TIMEOUT), 0, False, False
    cancelled = False
    try:
        with selectors.DefaultSelector() as selector:
            selector.register(process.stdout, selectors.EVENT_READ, "stdout")
            selector.register(process.stderr, selectors.EVENT_READ, "stderr")
            while selector.get_map():
                if cancel is not None and cancel.is_set():
                    cancelled = True
                    break
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    timed_out = True
                    break
                for key, _ in selector.select(min(remaining, 0.5)):
                    data = os.read(key.fd, 8192)
                    if not data:
                        selector.unregister(key.fileobj)
                        continue
                    room = MAX_COMMAND_OUTPUT - total
                    buffers[key.data].extend(data[:room])
                    total += min(room, len(data))
                    if progress is not None:
                        progress({name: _clean_output(buffer) for name, buffer in buffers.items()})
                    if len(data) > room:
                        truncated = True
                        break
                if truncated:
                    break
        if not timed_out and not truncated and not cancelled:
            while process.poll() is None:
                if cancel is not None and cancel.is_set():
                    cancelled = True
                    break
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    timed_out = True
                    break
                try:
                    process.wait(timeout=min(remaining, 0.5))
                except subprocess.TimeoutExpired:
                    pass
            code = process.returncode
        if timed_out or truncated or cancelled:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            code = process.wait(timeout=3)
    finally:
        process.stdout.close()
        process.stderr.close()
        if process.poll() is None:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            process.wait()
    stderr = _clean_output(buffers["stderr"])
    if timed_out:
        stderr += "\nCommand timed out."
    if cancelled:
        stderr += "\nCommand cancelled."
    return {"stdout": _clean_output(buffers["stdout"]), "stderr": stderr,
            "exitCode": 130 if cancelled else 124 if timed_out else code, "truncated": truncated}


def run_terminal(transport, request):
    if not isinstance(request, dict) or set(request) != {"target", "command"}:
        raise ValueError("Provide a terminal target and command.")
    target, command = request["target"], request["command"]
    if (target not in ("azure", "ssh", "remote-azure") or not isinstance(command, str)
            or not command.strip() or len(command) > 512 or any(ord(c) < 32 for c in command)):
        raise ValueError("Invalid terminal target or command.")
    try:
        words = shlex.split(command)
    except ValueError:
        raise ValueError("Invalid command quoting.") from None
    if target == "ssh":
        argv = SSH_COMMANDS.get(" ".join(words))
        if argv is None:
            raise ValueError("That SSH command is not available in the read-only terminal.")
        # OpenSSH sends a command string to the remote shell. All arguments
        # here are constants, never user-provided shell syntax.
        return _run_bounded(transport.ssh() + [shlex.join(argv)])
    argv = _azure_args(words)
    if target == "remote-azure":
        # The remote command contains only validated arguments, shell-quoted
        # as separate words. No generic SSH command or shell escape is exposed.
        remote = ["env", *(f"{key}={value}" for key, value in AZURE_ENV.items()), *argv]
        return _run_bounded(transport.ssh() + [shlex.join(remote)])
    env = dict(os.environ)
    env.update(AZURE_ENV)
    return _run_bounded(argv, env=env)


def owner_command(transport, request):
    if not isinstance(request, dict) or set(request) != {"target", "command", "confirmed"} or request["confirmed"] is not True:
        raise ValueError("Confirm the command before executing in owner mode.")
    target, command = request["target"], request["command"]
    if target not in ("azure", "remote-azure", "ssh") or not isinstance(command, str) or not command.strip() or len(command) > 4096 or any(ord(c) < 32 for c in command):
        raise ValueError("Invalid command or target.")
    try:
        words = shlex.split(command)
    except ValueError:
        raise ValueError("Invalid command quoting.") from None
    if not words:
        raise ValueError("Provide a command.")
    if target == "ssh":
        if words[0].startswith("-"):
            raise ValueError("Begin with an SSH command name.")
        argv = SSH_COMMANDS.get(" ".join(words), words)
        return transport.ssh() + [shlex.join(argv)], None
    if words[0] != "az":
        raise ValueError("Start Azure CLI commands with az.")
    env = dict(AZURE_ENV)
    env["AZURE_CORE_DISABLE_CONFIRM_PROMPT"] = "false"
    if words[:2] == ["az", "login"]:
        # Keep the interactive subscription picker out of the pipe-based runner.
        env["AZURE_CORE_LOGIN_EXPERIENCE_V2"] = "off"
        if target == "remote-azure" and "--use-device-code" not in words:
            words.append("--use-device-code")
    if target == "remote-azure":
        argv = ["env", *(f"{key}={value}" for key, value in env.items()), *words]
        return transport.ssh() + [shlex.join(argv)], None
    return words, {**os.environ, **env}


class TerminalJobs:
    """One owner command at a time, with bounded output held only in memory."""
    def __init__(self):
        self.lock = Lock()
        self.job = None
        self.thread = None
        self.closed = False

    def start(self, transport, request):
        argv, env = owner_command(transport, request)
        with self.lock:
            if self.closed:
                raise ValueError("The terminal session has stopped.")
            if self.job and self.job["status"] == "running":
                raise ValueError("A command is already running. Wait or cancel it.")
            identifier = secrets.token_urlsafe(24)
            cancel = Event()
            job = {"id": identifier, "status": "running", "stdout": "", "stderr": "",
                   "exitCode": None, "truncated": False, "cancel": cancel}
            self.job = job

        def progress(output):
            with self.lock:
                job.update(output)

        def execute():
            try:
                result = _run_bounded(argv, env=env, timeout=600, progress=progress, cancel=cancel)
            except Exception:
                result = {"stdout": "", "stderr": "Command execution failed.", "exitCode": 1, "truncated": False}
            with self.lock:
                job.update(result, status="completed")

        with self.lock:
            if self.closed:
                job["cancel"].set()
                raise ValueError("The terminal session has stopped.")
            self.thread = Thread(target=execute, daemon=True)
            self.thread.start()
        return {"id": identifier, "status": "running"}

    def poll(self, identifier):
        with self.lock:
            if self.job is None or self.job["id"] != identifier:
                raise ValueError("This command session is no longer available.")
            return {key: value for key, value in self.job.items() if key != "cancel"}

    def cancel(self, identifier):
        with self.lock:
            if self.job is None or self.job["id"] != identifier:
                raise ValueError("This command session is no longer available.")
            self.job["cancel"].set()
            return {"cancelled": True}

    def close(self):
        with self.lock:
            self.closed = True
            if self.job:
                self.job["cancel"].set()
            thread = self.thread
        if thread:
            thread.join(timeout=5)


# Browser administration uses the existing typed, audited SSH gateway.
ADMIN_FEED_ACTIONS = frozenset(("feed_test", "feed_due", "feed_enable", "feed_disable", "feed_reset", "feed_save", "feed_create"))

def admin_settings(transport):
    return [row for row in transport.request("settings") if row.get("type") != "secret"]

def run_admin(transport, request):
    if not isinstance(request, dict) or set(request) != {"action", "params", "confirmed"} or request["confirmed"] is not True:
        raise ValueError("Confirm the administration action.")
    action, params = request["action"], request["params"]
    if not isinstance(params, dict):
        raise ValueError("Provide action parameters.")
    if action in ADMIN_FEED_ACTIONS:
        expected = {"id", "entry", "enabled"} if action in ("feed_save", "feed_create") else {"id"}
        if set(params) != expected or not isinstance(params["id"], str):
            raise ValueError("Invalid feed action parameters.")
    elif action in ("setting_set", "setting_reset"):
        if set(params) != ({"key", "value"} if action == "setting_set" else {"key"}):
            raise ValueError("Invalid setting parameters.")
        if params["key"] not in {row["key"] for row in admin_settings(transport)}:
            raise ValueError("Unknown or protected setting. Use the native credential workflow.")
    elif action in ("retry_job",):
        if set(params) != {"id"} or not isinstance(params["id"], str):
            raise ValueError("Provide a job ID.")
    else:
        raise ValueError("Unknown administration action.")
    return transport.request(action, **params)
