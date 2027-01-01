"""Exercise backup publication without Docker, encryption keys or live data."""
import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("backup", Path(__file__).resolve().parents[1] / "host/backup.py")
backup = importlib.util.module_from_spec(spec)
spec.loader.exec_module(backup)


class BackupTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        (self.root / "current-release").write_text("a" * 40)
        self.output = self.root / "snapshot"

    def test_failed_store_probe_aborts_before_publishing(self):
        failure = subprocess.CalledProcessError(125, "docker")
        with patch.object(subprocess, "run", side_effect=failure), patch.object(backup, "encrypt") as encrypt:
            with self.assertRaises(subprocess.CalledProcessError):
                backup.create(self.root, "fixture", "recipient", self.output)
            encrypt.assert_not_called()
        self.assertFalse(self.output.exists())
        self.assertFalse(list(self.root.glob(".backup-*")))

    def test_current_and_legacy_archives(self):
        def encrypt(command, recipient, path):
            path.write_bytes(b"fixture")

        for status in (b"present\n", b"absent\n"):
            with self.subTest(status=status), patch.object(subprocess, "run") as probe, \
                    patch.object(backup, "encrypt", side_effect=encrypt) as stream:
                probe.return_value.stdout = status
                output = self.root / status.decode().strip()
                backup.create(self.root, "fixture", "recipient", output)
                probe.assert_called_once()
                self.assertTrue(probe.call_args.kwargs["check"])
                manifest = json.loads((output / "manifest.json").read_text())
                present = status == b"present\n"
                self.assertEqual(manifest["credentialStorePresent"], present)
                self.assertEqual("database" in stream.call_args_list[2].args[0], present)
                self.assertEqual(set(manifest["files"]), set(backup.PARTS))
