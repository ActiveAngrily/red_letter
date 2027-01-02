import json
from pathlib import Path
import sys
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "ops/pager"))
import web_tools


class SampleTransport:
    def __init__(self):
        self.calls = []
        self.data = {
            "feed_reports": [{"id": i, "category": "science" if i % 2 else "world",
                              "metadata": {"value": i}} for i in range(125)],
            "feed_health": [{"id": 1, "status": "healthy"}, {"id": 2, "status": "failing"}],
            "articles": [],
        }

    def request(self, action, **params):
        self.calls.append((action, params))
        if action == "tables":
            return [*self.data, "admin_secrets", "credential_versions", "admin_audit"]
        if action != "table":
            raise AssertionError("Unexpected remote action")
        rows = self.data[params["table"]]
        offset, limit = params["offset"], params["limit"]
        return {"rows": rows[offset:offset + limit], "more": offset + limit < len(rows)}

    def ssh(self):
        return ["ssh", "-T", "example.test"]


class SqlTests(unittest.TestCase):
    def setUp(self):
        self.transport = SampleTransport()

    def query(self, query, tables=None):
        return web_tools.run_sql(self.transport, {"query": query, "tables": tables or ["feed_reports"]})

    def test_samples_are_bounded_and_aggregates_and_joins_are_local(self):
        result = self.query(
            "WITH r AS (SELECT * FROM feed_reports WHERE id < 3) "
            "SELECT r.id,h.status,json_extract(r.metadata,'$.value') AS value "
            "FROM r JOIN feed_health h ON h.id=r.id ORDER BY r.id",
            ["feed_reports", "feed_health"],
        )
        self.assertEqual(result["columns"], ["id", "status", "value"])
        self.assertEqual(result["rows"], [[1, "healthy", 1], [2, "failing", 2]])
        self.assertEqual(result["source"]["loaded"]["feed_reports"], {"rows": 100, "more": True, "columnsAvailable": True})
        self.assertFalse(result["source"]["loaded"]["feed_health"]["more"])
        self.assertTrue(all(action == "table" for action, _ in self.transport.calls))
        self.assertEqual(self.query("SELECT count(*) FROM feed_reports")["rows"], [[100]])
        self.assertTrue(all(params["limit"] <= 50 for _, params in self.transport.calls))

    def test_sensitive_tables_are_excluded_from_list_and_query(self):
        capabilities = web_tools.sql_capabilities(self.transport)
        self.assertNotIn("admin_secrets", capabilities["tables"])
        self.assertNotIn("credential_versions", capabilities["tables"])
        self.assertNotIn("admin_audit", capabilities["tables"])
        for name in ("admin_secrets", "admin_access_tokens", "credential_versions", "admin_audit",
                     "feed_reports;DROP TABLE x"):
            with self.assertRaises(ValueError):
                self.query("SELECT 1", [name])

    def test_sql_cannot_write_access_sqlite_metadata_or_load_extensions(self):
        for query in (
            "DELETE FROM feed_reports",
            "SELECT * FROM sqlite_master",
            "SELECT * FROM sqlite_schema",
            "SELECT load_extension('/tmp/fixture')",
            "SELECT randomblob(999999999)",
            "SELECT json_extract(metadata, '$.value', '$.value') FROM feed_reports",
            "SELECT 'x' || 'y'",
            "SELECT * FROM feed_health",
            "SELECT id FROM feed_reports; DELETE FROM feed_reports",
            "WITH RECURSIVE a(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM a) SELECT * FROM a",
            "WITH a AS (SELECT 1) DELETE FROM feed_reports",
        ):
            with self.subTest(query=query), self.assertRaises(ValueError):
                self.query(query)

    def test_result_limit_and_empty_tables_are_explicit(self):
        result = self.query("SELECT * FROM feed_reports")
        self.assertEqual(len(result["rows"]), 100)
        self.assertFalse(result["truncated"])
        result = self.query("SELECT a.id FROM feed_reports a CROSS JOIN feed_reports b")
        self.assertEqual(len(result["rows"]), 100)
        self.assertTrue(result["truncated"])
        empty = self.query("SELECT count(*) FROM articles", ["articles"])
        self.assertEqual(empty["rows"], [[0]])
        self.assertFalse(empty["source"]["loaded"]["articles"]["columnsAvailable"])

    def test_validation_precedes_remote_requests(self):
        for request in (
            {"query": "SELECT 1", "tables": []},
            {"query": "SELECT 1", "tables": ["feed_reports", "feed_reports"]},
            {"query": "SELECT 1", "tables": ["feed_reports"], "extra": True},
            {"query": "UPDATE feed_reports SET id=1", "tables": ["feed_reports"]},
            {"query": "SELECT " + "a" * 10000, "tables": ["feed_reports"]},
        ):
            with self.subTest(request=str(request)[:80]), self.assertRaises(ValueError):
                web_tools.run_sql(self.transport, request)
        self.assertEqual(self.transport.calls, [])

    def test_linter_validates_sql_without_executing_or_fetching_data(self):
        schemas = {"feed_reports": ["id", "category"], "feed_health": ["id", "status"]}
        for query in ("SELECT id FROM feed_reports", "SELECT r.id FROM feed_reports r JOIN feed_health h ON h.id=r.id",
                      "WITH r AS (SELECT id FROM feed_reports) SELECT * FROM r"):
            with self.subTest(query=query):
                self.assertTrue(web_tools.lint_sql({"query": query, "schemas": schemas})["valid"])
        for query in ("SELEC id FROM feed_reports", "SELECT missing FROM feed_reports",
                      "SELECT * FROM unavailable", "DELETE FROM feed_reports",
                      "SELECT id FROM feed_reports; DELETE FROM feed_reports",
                      "WITH r AS (SELECT id FROM feed_reports) DELETE FROM feed_reports",
                      "SELECT load_extension('/tmp/fixture')"):
            with self.subTest(query=query):
                self.assertFalse(web_tools.lint_sql({"query": query, "schemas": schemas})["valid"])
        self.assertEqual(self.transport.calls, [])

    def test_schema_returns_only_column_names(self):
        schema = web_tools.sql_schema(self.transport, "feed_reports")
        self.assertEqual(schema, {"table": "feed_reports", "columns": ["id", "category", "metadata"]})
        self.assertEqual(self.transport.calls, [("table", {"table": "feed_reports", "limit": 1, "offset": 0})])
        with self.assertRaises(ValueError):
            web_tools.sql_schema(self.transport, "admin_secrets")

    def test_connection_is_closed_if_json_connection_cannot_open(self):
        connection = Mock()
        with patch.object(web_tools.sqlite3, "connect", side_effect=[connection, web_tools.sqlite3.OperationalError("failed")]):
            with self.assertRaises(web_tools.sqlite3.OperationalError):
                self.query("SELECT count(*) FROM feed_reports")
        connection.close.assert_called_once_with()


class TerminalTests(unittest.TestCase):
    def setUp(self):
        self.transport = SampleTransport()

    def test_commands_use_fixed_argv_and_never_a_local_shell(self):
        with patch.object(web_tools, "_run_bounded", return_value={"exitCode": 0}) as run:
            web_tools.run_terminal(self.transport, {"target": "ssh", "command": "docker ps"})
            argv = run.call_args.args[0]
            self.assertEqual(argv[:3], self.transport.ssh())
            self.assertEqual(argv[3], "docker ps --format 'table {{.Names}}\t{{.Status}}\t{{.Image}}'")
            web_tools.run_terminal(self.transport, {"target": "azure", "command": "az vm list -g news"})
            self.assertEqual(run.call_args.args[0],
                             ["az", "vm", "list", "--resource-group", "news", "--output", "json", "--only-show-errors"])
            self.assertEqual(run.call_args.kwargs["env"]["AZURE_EXTENSION_USE_DYNAMIC_INSTALL"], "no")
            web_tools.run_terminal(self.transport, {"target": "remote-azure", "command": "az account show"})
            self.assertEqual(run.call_args.args[0][:3], self.transport.ssh())
            command = run.call_args.args[0][3]
            self.assertTrue(command.startswith("env AZURE_CORE_COLLECT_TELEMETRY=0 "))
            self.assertIn("AZURE_EXTENSION_USE_DYNAMIC_INSTALL=no", command)
            self.assertTrue(command.endswith("az account show --output json --only-show-errors"))

    def test_rejects_shell_escapes_mutations_and_credential_commands(self):
        commands = (
            ("ssh", "uptime; id"), ("ssh", "cat /etc/shadow"), ("ssh", "bash"),
            ("ssh", "docker exec foo sh"), ("ssh", "sudo uptime"),
            ("azure", "az account get-access-token"), ("azure", "az vm run-command invoke"),
            ("azure", "az vm delete -g news -n prod"), ("azure", "az vm list --debug x"),
            ("azure", "az vm list -g 'news;id'"), ("remote-azure", "az account show $(id)"),
            ("remote-azure", "az vm list -g news --resource-group another"),
            ("azure", "az vm list -g --subscription"), ("azure", "az vm list\nwhoami"),
        )
        with patch.object(web_tools, "_run_bounded") as run:
            for target, command in commands:
                with self.subTest(command=command), self.assertRaises(ValueError):
                    web_tools.run_terminal(self.transport, {"target": target, "command": command})
            run.assert_not_called()

    def test_owner_commands_require_confirmation_and_use_quoted_arguments(self):
        request = {"target": "remote-azure", "command": "az login", "confirmed": True}
        argv, env = web_tools.owner_command(self.transport, request)
        self.assertEqual(argv[:3], self.transport.ssh())
        self.assertTrue(argv[-1].endswith("az login --use-device-code"))
        self.assertIn("AZURE_CORE_LOGIN_EXPERIENCE_V2=off", argv[-1])
        self.assertIsNone(env)
        with self.assertRaises(ValueError):
            web_tools.owner_command(self.transport, {**request, "confirmed": False})
        local, _ = web_tools.owner_command(self.transport,
            {"target": "azure", "command": "az account set --subscription 'My subscription'", "confirmed": True})
        self.assertEqual(local, ["az", "account", "set", "--subscription", "My subscription"])
        remote, _ = web_tools.owner_command(self.transport,
            {"target": "ssh", "command": "echo 'hello;world'", "confirmed": True})
        self.assertEqual(remote[-1], "echo 'hello;world'")

    def test_owner_actions_reuse_gateway_and_exclude_protected_settings(self):
        transport = Mock()
        transport.request.side_effect = lambda action, **params: (
            [{"key": "target", "type": "integer"}, {"key": "secret", "type": "secret"}]
            if action == "settings" else {"ok": True})
        self.assertEqual(web_tools.admin_settings(transport), [{"key": "target", "type": "integer"}])
        self.assertEqual(web_tools.run_admin(transport,
            {"action": "setting_set", "params": {"key": "target", "value": 100}, "confirmed": True}), {"ok": True})
        transport.request.assert_called_with("setting_set", key="target", value=100)
        with self.assertRaises(ValueError):
            web_tools.run_admin(transport, {"action": "setting_set", "params": {"key": "secret", "value": "fixture"}, "confirmed": True})

    def test_owner_run_streams_output_and_can_be_cancelled(self):
        import time
        jobs = web_tools.TerminalJobs()
        self.addCleanup(jobs.close)
        with patch.object(web_tools, "owner_command", return_value=(
            [sys.executable, "-u", "-c", "import time; print('ready', flush=True); time.sleep(10)"], None)):
            job = jobs.start(self.transport, {})
        for _ in range(40):
            if "ready" in jobs.poll(job["id"])["stdout"]:
                break
            time.sleep(.05)
        self.assertIn("ready", jobs.poll(job["id"])["stdout"])
        jobs.cancel(job["id"])
        for _ in range(40):
            if jobs.poll(job["id"])["status"] == "completed":
                break
            time.sleep(.05)
        self.assertEqual(jobs.poll(job["id"])["exitCode"], 130)

    def test_subprocess_output_and_time_are_bounded(self):
        with patch.object(web_tools, "MAX_COMMAND_OUTPUT", 64):
            result = web_tools._run_bounded([sys.executable, "-c", "print('x' * 10000)"])
        self.assertTrue(result["truncated"])
        self.assertLessEqual(len(result["stdout"]), 64)
        with patch.object(web_tools, "COMMAND_TIMEOUT", 0.05):
            result = web_tools._run_bounded([sys.executable, "-c", "import time; time.sleep(2)"])
        self.assertEqual(result["exitCode"], 124)
        self.assertIn("timed out", result["stderr"])


if __name__ == "__main__":
    unittest.main()
