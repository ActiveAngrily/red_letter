import importlib.machinery
import importlib.util
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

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
    def test_host_is_not_an_ssh_option_or_shell_command(self):
        for host in ("-oProxyCommand=bad", "user@host;id", "host\nother"):
            with self.assertRaises(ValueError):
                pager.Transport(host)
        self.assertEqual(pager.Transport("redletter@redletter.page").host, "redletter@redletter.page")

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
