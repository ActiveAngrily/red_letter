import importlib.machinery
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
import uuid

ROOT = Path(__file__).resolve().parents[2]


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, str(ROOT / path))
    spec = importlib.util.spec_from_loader(name, loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


pager = load("pager", "ops/pager/red-letter-pager")
gateway = load("gateway", "ops/pager/pager-gateway.py")


class PagerTests(unittest.TestCase):
    def test_gateway_runs_in_isolated_python(self):
        request_id = str(uuid.uuid4())
        request = {"version": 1, "requestId": request_id, "action": "ping", "params": {}}
        result = subprocess.run([sys.executable, "-I", str(ROOT / "ops/pager/pager-gateway.py")],
                                input=json.dumps(request), text=True, capture_output=True, check=True)
        self.assertEqual(json.loads(result.stdout),
                         {"version": 1, "requestId": request_id, "ok": True, "data": {"protocol": 1}})

    def test_web_views_use_read_only_summary_requests(self):
        transport = Mock()
        transport.request.return_value = {"counts": {"reports": 12}, "recentEvents": [{"detail": "private"}]}
        self.assertEqual(pager.web_view_request("Overview", transport), {"counts": {"reports": 12}})
        transport.request.assert_called_once_with("overview")
        transport.reset_mock()
        pager.web_view_request("Models", transport)
        transport.request.assert_called_once_with("analytics_status", hours=24)

    def test_host_is_not_an_ssh_option_or_shell_command(self):
        for host in ("-oProxyCommand=bad", "user@host;id", "host\nother"):
            with self.assertRaises(ValueError):
                pager.Transport(host)
        self.assertEqual(pager.Transport("redletter@redletter.page").host, "redletter@redletter.page")

    def test_repair_reopens_only_the_existing_single_address_rule(self):
        args = SimpleNamespace(resource_group="news", vm="news-vm", nsg="news-nsg",
                               rule="TemporarySetupSSH", ip="8.8.8.8")
        prior = pager.ipaddress.ip_network("1.1.1.1/32")
        scope = ("subscription", ["-g", "news", "--subscription", "subscription"], prior, "deny", "vm-id")
        with patch.object(pager, "ssh_rule", return_value=scope), \
             patch.object(pager, "set_ssh_rule") as update, \
             patch.object(pager.sys.stdin, "isatty", return_value=True), \
             patch("builtins.input", return_value="replace"):
            pager.repair_access(args)
        update.assert_called_once_with(scope[1], pager.ipaddress.ip_network("8.8.8.8/32"), "allow")

    def test_private_ssh_closure_verifies_interface_and_azure_vm_identity(self):
        transport = pager.Transport("red-letter-prod")
        interfaces = json.dumps([{"ifname": "tailscale0", "addr_info": [{"local": "100.64.0.2"}]}])
        output = f"100.64.0.1 54321 100.64.0.2 22\n{interfaces}\nvm-id"
        with patch.object(pager.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, output, "")):
            self.assertTrue(pager.private_ssh_verified(transport, "vm-id"))
            self.assertFalse(pager.private_ssh_verified(transport, "another-vm"))
        public_output = output.replace("100.64.0.1", "8.8.8.8")
        with patch.object(pager.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, public_output, "")):
            self.assertFalse(pager.private_ssh_verified(transport, "vm-id"))

    def test_ssh_rule_requires_attached_nsg_and_single_ipv4(self):
        args = SimpleNamespace(resource_group="news", vm="news-vm", nsg="news-nsg", rule="setup")
        rule = {"direction": "Inbound", "access": "Allow", "protocol": "Tcp",
                "destinationPortRange": "22", "sourceAddressPrefix": "1.1.1.1"}

        def azure(command):
            if command[:2] == ["account", "show"]:
                return {"id": "subscription"}
            if command[:2] == ["vm", "show"]:
                return {"vmId": "vm-id", "networkProfile": {"networkInterfaces": [{"id": "nic"}]}}
            if command[:3] == ["network", "nsg", "show"]:
                return {"id": "nsg-id"}
            if command[:3] == ["network", "nic", "show"]:
                return {"ipConfigurations": [{"subnet": {"id": "subnet"}}]}
            if command[:4] == ["network", "vnet", "subnet", "show"]:
                return {"networkSecurityGroup": {"id": "NSG-ID"}}
            if command[:4] == ["network", "nsg", "rule", "show"]:
                return rule
            self.fail(f"Unexpected Azure command {command}")

        with patch.object(pager, "az_json", side_effect=azure):
            subscription, rule_args, prior, access, vm_id = pager.ssh_rule(args)
            self.assertEqual((subscription, str(prior), access, vm_id),
                             ("subscription", "1.1.1.1/32", "allow", "vm-id"))
            self.assertEqual(rule_args[-2:], ["--subscription", "subscription"])
            for prefix in ("0.0.0.0/0", "2001:db8::1", "*"):
                rule["sourceAddressPrefix"] = prefix
                with self.subTest(prefix=prefix), self.assertRaises(RuntimeError):
                    pager.ssh_rule(args)

    def test_ssh_rule_update_verifies_the_reported_address_and_access(self):
        args = ["-g", "news", "--nsg-name", "nsg", "-n", "setup", "--subscription", "sub"]
        target = pager.ipaddress.ip_network("8.8.8.8/32")
        with patch.object(pager, "az_json", side_effect=[{}, {"sourceAddressPrefix": "8.8.8.8", "access": "Allow"}]) as az:
            pager.set_ssh_rule(args, target, "allow")
        self.assertEqual(az.call_args_list[0].args[0], ["network", "nsg", "rule", "update", *args,
                                                         "--source-address-prefixes", "8.8.8.8/32", "--access", "Allow"])
        self.assertEqual(az.call_args_list[1].args[0], ["network", "nsg", "rule", "show", *args])
        with patch.object(pager, "az_json", side_effect=[{}, {"sourceAddressPrefix": "8.8.8.8/32", "access": "Allow"}]):
            with self.assertRaises(RuntimeError):
                pager.set_ssh_rule(args, target, "deny")

    def test_close_refuses_to_remove_public_access_without_private_connection(self):
        args = SimpleNamespace(resource_group="news", vm="news-vm", nsg="news-nsg",
                               rule="TemporarySetupSSH")
        transport = pager.Transport("red-letter-prod")
        prior = pager.ipaddress.ip_network("1.1.1.1/32")
        scope = ("subscription", ["-g", "news", "--subscription", "subscription"], prior, "allow", "vm-id")
        with patch.object(pager, "ssh_rule", return_value=scope), \
             patch.object(pager, "private_ssh_verified", return_value=False), \
             patch.object(pager, "set_ssh_rule") as update:
            with self.assertRaises(RuntimeError):
                pager.close_access(args, transport)
            update.assert_not_called()
        with patch.object(pager, "ssh_rule", return_value=scope), \
             patch.object(pager, "private_ssh_verified", return_value=True), \
             patch.object(pager, "confirm"), patch.object(pager, "set_ssh_rule") as update:
            pager.close_access(args, transport)
            update.assert_called_once_with(scope[1], prior, "deny")
        with patch.object(pager, "ssh_rule", return_value=scope), \
             patch.object(pager, "private_ssh_verified", side_effect=[True, False]), \
             patch.object(pager, "confirm"), patch.object(pager, "set_ssh_rule") as update:
            with self.assertRaises(RuntimeError):
                pager.close_access(args, transport)
            self.assertEqual([call.args[-1] for call in update.call_args_list], ["deny", "allow"])

    def test_rotation_uses_stdin_and_never_command_arguments(self):
        transport = pager.Transport("redletter@example.test", "identity")
        def invoke(command, **kwargs):
            self.assertNotIn("fixture-credential", " ".join(command))
            envelope = json.loads(kwargs["input"])
            self.assertEqual(envelope["params"]["key"], "fixture-credential")
            result = {"version": 1, "requestId": envelope["requestId"], "ok": True, "data": {"verified": True}}
            return subprocess.CompletedProcess(command, 0, json.dumps(result), "")
        with patch.object(pager.subprocess, "run", side_effect=invoke):
            self.assertTrue(transport.request("gemini_configure", secret=True, key="fixture-credential")["verified"])

    def test_credentials_never_appear_in_transport_errors(self):
        transport = pager.Transport("example.test")
        with patch.object(pager.subprocess, "run", return_value=subprocess.CompletedProcess([], 1, "", "fixture-credential")):
            with self.assertRaises(RuntimeError) as failure:
                transport.request("gemini_configure", secret=True, key="fixture-credential")
        self.assertNotIn("fixture-credential", str(failure.exception))

    def test_gateway_rejects_unknown_fields_and_secret_setting_writes(self):
        with self.assertRaises(ValueError):
            gateway.dispatch("operation", {"id": "x", "command": "anything"})
        with self.assertRaises(ValueError):
            gateway.dispatch("setting_set", {"key": "RED_LETTER_GEMINI_KEY", "value": "fixture"})

    def test_operation_and_credential_commands_parse(self):
        self.assertEqual(pager.parser().parse_args(["operation", "show", "id"]).id, "id")
        self.assertEqual(pager.parser().parse_args(["secret", "rollback", "gemini", "a" * 64]).provider, "gemini")


class DiagnosticsTests(unittest.TestCase):
    def test_weekly_dump_is_private_and_never_replaces_files(self):
        import tempfile
        from unittest.mock import Mock
        transport = Mock()
        transport.request.return_value = {"schemaVersion": 1, "windowHours": 168, "issues": [],
            "server": {"container": "sha256:test running healthy", "releaseTimer": "active",
                       "backup": {"latestAgeSeconds": 60}, "ingressStatus": "200", "services": {"watchdog.timer": "active"}}}
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp) / "week.json"
            args = pager.parser().parse_args(["analytics", "dump", "--output", str(output)])
            result = pager.execute(args, transport)
            transport.request.assert_called_once_with("analytics_dump", hours=168)
            self.assertEqual(result["issues"], [])
            self.assertEqual(output.stat().st_mode & 0o777, 0o600)
            self.assertEqual(json.loads(output.read_text())["windowHours"], 168)
            with self.assertRaises(FileExistsError):
                pager.execute(args, transport)
            link = Path(temp) / "link"
            link.symlink_to(output)
            with self.assertRaises(FileExistsError):
                pager.save_report(transport.request.return_value, link)

    def test_bad_window_and_partial_report_fail_closed(self):
        from unittest.mock import Mock
        transport = Mock()
        for hours in (0, -1, 721):
            with self.assertRaises(ValueError):
                pager.diagnostics(transport, hours)
        transport.request.assert_not_called()
        transport.request.return_value = {"unknown": "response"}
        with self.assertRaises(RuntimeError):
            pager.diagnostics(transport, 168)

    def test_host_problems_reach_the_dashboard(self):
        from unittest.mock import Mock
        transport = Mock()
        transport.request.return_value = {"schemaVersion": 1, "issues": ["held_jobs"],
            "server": {"disk": {"totalBytes": 1000, "freeBytes": 20},
                       "memory": {"totalBytes": 1024**3, "availableBytes": 10 * 1024**2},
                       "containerRuntime": {"oomKilled": True}, "services": {"backup.service": "failed"}}}
        issues = pager.view_request("Analytics", transport)["issues"]
        self.assertIn("held_jobs", issues)
        self.assertIn("low_disk_space", issues)
        self.assertIn("backup.service_unhealthy", issues)
        self.assertIn("container_health_unconfirmed", issues)
        self.assertIn("low_available_memory", issues)
        self.assertIn("container_oom_killed", issues)
        self.assertIn("held_jobs", pager.summary("issues", issues))

    def test_host_resource_projections(self):
        import tempfile
        with tempfile.TemporaryDirectory() as folder:
            meminfo = Path(folder) / "meminfo"
            meminfo.write_text("MemTotal: 1024 kB\nMemAvailable: 512 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\nOther: irrelevant\n")
            with patch.object(gateway, "MEMINFO", meminfo):
                self.assertEqual(gateway.host_memory()["availableBytes"], 512 * 1024)
                meminfo.write_text("MemTotal: bad kB\n")
                self.assertIsNone(gateway.host_memory())
        with patch.object(gateway, "command_result", return_value="3 true 137 2027-01-01T00:00:00.123456789Z"):
            self.assertEqual(gateway.container_runtime()["restartCount"], 3)
            self.assertTrue(gateway.container_runtime()["oomKilled"])


    def test_gateway_preserves_host_diagnostics_when_database_unavailable(self):
        with patch.object(gateway.subprocess, "run", return_value=subprocess.CompletedProcess([], 1, "", "fixture-private-error")), \
             patch.object(gateway, "host_status", return_value={"container": "running"}):
            report = gateway.dispatch("analytics_dump", {"hours": 168})
        self.assertFalse(report["complete"])
        self.assertEqual(report["server"]["container"], "running")
        self.assertIn("database_report_unavailable", report["issues"])
        self.assertNotIn("fixture-private-error", json.dumps(report))
        with self.assertRaises(ValueError):
            gateway.dispatch("analytics_dump", {"hours": True})

    def test_gateway_fallback_and_safe_errors_for_invalid_admin_responses(self):
        responses = [subprocess.CompletedProcess([], 0, "not json", ""),
                     subprocess.CompletedProcess([], 0, '{"schemaVersion": 2}', ""),
                     subprocess.CompletedProcess([], 1, "", "Red Letter admin: private detail")]
        with patch.object(gateway, "host_status", return_value={"release": "fixture"}):
            for response in responses:
                with self.subTest(response=response), patch.object(gateway.subprocess, "run", return_value=response):
                    report = gateway.dispatch("analytics_dump", {"hours": 24})
                    self.assertEqual((report["windowHours"], report["server"]), (24, {"release": "fixture"}))
                    self.assertFalse(report["complete"])
                    self.assertNotIn("private detail", json.dumps(report))
        with patch.object(gateway.subprocess, "run", side_effect=subprocess.TimeoutExpired("admin", 30)), \
             patch.object(gateway, "host_status", return_value={}):
            self.assertFalse(gateway.dispatch("analytics_dump", {})["complete"])
            with self.assertRaisesRegex(ValueError, "Administration service unavailable or timed out"):
                gateway.dispatch("overview", {})
        response = subprocess.CompletedProcess([], 1, "", "Red Letter admin: private detail")
        with patch.object(gateway.subprocess, "run", return_value=response):
            with self.assertRaisesRegex(ValueError, "Credential or setting update failed") as error:
                gateway.dispatch("setting_set", {"key": "CUSTOM_SETTING", "value": "private detail"})
            self.assertNotIn("private detail", str(error.exception))
            with self.assertRaisesRegex(ValueError, "private detail"):
                gateway.dispatch("overview", {})

    def test_backup_manifest_status_ignores_incomplete_snapshot(self):
        import datetime
        import tempfile
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            candidate = root / "20270101T000000Z-aaaaaaaa"
            candidate.mkdir()
            manifest = {"format": 1, "created": datetime.datetime.now(datetime.timezone.utc).isoformat(),
                        "commit": "a" * 40, "files": {part: "b" * 64 for part in gateway.BACKUP_PARTS}}
            (candidate / "manifest.json").write_text(json.dumps(manifest))
            with patch.object(gateway, "BACKUP_DIR", root):
                self.assertEqual(gateway.backup_status()["completeManifests"], 0)
                for part in gateway.BACKUP_PARTS:
                    (candidate / part).write_bytes(b"encrypted fixture")
                result = gateway.backup_status()
            self.assertEqual(result["completeManifests"], 1)
            self.assertIsNotNone(result["latestAgeSeconds"])
