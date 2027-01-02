"""Release state and compatibility tests. No Docker daemon or network required."""
import importlib.machinery
import importlib.util
import json
import datetime
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
loader = importlib.machinery.SourceFileLoader("release_runner", str(ROOT / "ops/deploy-release.sh"))
spec = importlib.util.spec_from_loader(loader.name, loader)
release = importlib.util.module_from_spec(spec)
loader.exec_module(release)

OLD = "a" * 40
NEW = "b" * 40
MIGRATIONS = [{"name": "001_initial.sql", "sha256": "1" * 64}]
ADDED = MIGRATIONS + [{"name": "002_added.sql", "sha256": "2" * 64}]


def entry(sha, migrations=MIGRATIONS, rollback_from=None):
    return {"commit": sha, "image": {"tag": f"red-letter:{sha}", "id": "sha256:" + "3" * 64},
            "migrations": migrations, "rollback_from": rollback_from}


class SimulatedRunner(release.Runner):
    def __init__(self, root):
        super().__init__(root)
        self.running = OLD
        self.database_schema = MIGRATIONS
        self.events = []
        self.fail_preflight = False
        self.fail_activation = set()
        self.activations = []

    def event(self, kind, **fields):
        self.events.append((kind, fields))

    def verify_config(self, entry):
        pass

    def verify_running(self, entry, allowed_schemas=None):
        if self.running != entry["commit"]:
            raise release.ReleaseError("Wrong running release")
        if self.database_schema not in (allowed_schemas or [entry["migrations"]]):
            raise release.ReleaseError("Wrong database schema")
        return self.database_schema

    def preflight(self, entry):
        if self.fail_preflight:
            raise release.ReleaseError("Bad candidate")

    def activate(self, entry, allowed_schemas=None):
        sha = entry["commit"]
        self.activations.append(sha)
        self.running = sha
        if len(entry["migrations"]) > len(self.database_schema):
            self.database_schema = entry["migrations"]
        if sha in self.fail_activation:
            raise release.ReleaseError("Simulated activation failure")
        return self.verify_running(entry, allowed_schemas)

    def verify_ingress(self):
        pass


class ReleaseStateTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.runner = SimulatedRunner(Path(self.temp.name))
        self.old = entry(OLD)
        self.new = entry(NEW)
        for item in (self.old, self.new):
            sha = item["commit"]
            self.runner.release_dir(sha).mkdir(parents=True)
            release.atomic_json(self.runner.catalog / f"{sha}.json", item)
        self.runner.mark_current(OLD)
        self.runner.record_schema(MIGRATIONS)

    def update_new(self, item):
        self.new = item
        release.atomic_json(self.runner.catalog / f"{NEW}.json", item)

    def test_running_check_requests_pid_for_docker_top(self):
        runner = release.Runner(Path(self.temp.name))
        def command(args, **kwargs):
            if args[:2] == ["docker", "inspect"]:
                return "healthy" if "Health" in args[3] else self.old["image"]["id"]
            if args[:2] == ["docker", "top"]:
                self.assertIn("pid", args[-1])
                return "PID COMMAND\n1 red-letter scheduler\n2 red-letter newsroom-worker"
            return ""
        with patch.object(runner, "container", return_value="container"), \
             patch.object(runner, "image_id", return_value=self.old["image"]["id"]), \
             patch.object(runner, "schema_names", return_value=["001_initial.sql"]), \
             patch.object(release, "run_command", side_effect=command):
            self.assertEqual(runner.verify_running(self.old), MIGRATIONS)

    def test_service_probes_check_all_three_services(self):
        with patch.object(release, "run_command", side_effect=["", None, ""]) as command:
            self.assertFalse(release.services_ready("fixture", timeout=10, optional=True))
            self.assertEqual(command.call_count, 3)
            self.assertIn("http://127.0.0.1:8080/ready", command.call_args_list[0].args[0])
            self.assertIn("http://127.0.0.1:8081/ready", command.call_args_list[1].args[0])
            self.assertIn("http://127.0.0.1:3000/about", command.call_args_list[2].args[0][-1])
        with patch.object(release, "run_command", side_effect=release.ReleaseError("probe failed")):
            with self.assertRaisesRegex(release.ReleaseError, "probe failed"):
                release.services_ready("fixture", timeout=30)

    def test_poll_checks_quarantine_for_local_and_remote_candidates(self):
        self.runner.quarantine_release(NEW, "fixture")
        with patch.object(self.runner, "select") as select:
            with self.assertRaisesRegex(release.ReleaseError, "quarantined"):
                self.runner.poll(NEW)
            select.assert_not_called()
        with patch.object(self.runner, "select", return_value=(NEW, {})):
            with self.assertRaisesRegex(release.ReleaseError, "quarantined"):
                self.runner.poll()
        self.assertIn(("quarantine_hold", {"commit": NEW}), self.runner.events)
        self.assertEqual(self.runner.activations, [])

    def test_schema_change_requires_fresh_complete_backup_for_current_release(self):
        directory = Path(self.temp.name) / "backup"
        directory.mkdir()
        files = {}
        for name in release.BACKUP_PARTS:
            (directory / name).write_bytes(b"encrypted fixture")
            files[name] = release.digest(directory / name)
        manifest = directory / "manifest.json"
        data = {"format": 1, "commit": OLD, "created": datetime.datetime.now(datetime.timezone.utc).isoformat(),
                "files": files}
        release.atomic_json(manifest, data)
        release.verify_backup(manifest, OLD)
        with self.assertRaises(release.ReleaseError):
            release.verify_backup(manifest, NEW)
        (directory / release.BACKUP_PARTS[0]).write_bytes(b"changed")
        with self.assertRaises(release.ReleaseError):
            release.verify_backup(manifest, OLD)

    def test_success_marks_only_after_activation(self):
        self.runner.switch(self.new)
        self.assertEqual(self.runner.current(), NEW)
        self.assertEqual(self.runner.running, NEW)
        self.assertFalse(self.runner.journal.exists())
        self.assertEqual(self.runner.active_schema(self.new), MIGRATIONS)

    def test_failed_activation_rolls_back_and_quarantines(self):
        self.runner.fail_activation.add(NEW)
        with self.assertRaisesRegex(release.ReleaseError, "restored"):
            self.runner.switch(self.new)
        self.assertEqual(self.runner.activations, [NEW, OLD])
        self.assertEqual(self.runner.current(), OLD)
        self.assertFalse(self.runner.journal.exists())
        self.assertTrue((self.runner.quarantine / f"{NEW}.json").exists())

    def test_failed_rollback_is_held_without_repeated_attempts(self):
        self.runner.fail_activation.update([NEW, OLD])
        with self.assertRaisesRegex(release.ReleaseError, "Rollback failed"):
            self.runner.switch(self.new)
        self.assertEqual(release.read_json(self.runner.journal)["phase"], "held")
        with self.assertRaisesRegex(release.ReleaseError, "held"):
            self.runner.recover()
        self.assertEqual(self.runner.activations, [NEW, OLD])

    def test_preflight_failure_never_touches_live_service(self):
        self.runner.fail_preflight = True
        with self.assertRaisesRegex(release.ReleaseError, "preflight"):
            self.runner.switch(self.new)
        self.assertEqual(self.runner.activations, [])
        self.assertEqual(self.runner.current(), OLD)
        self.assertTrue((self.runner.quarantine / f"{NEW}.json").exists())

    def test_unreviewed_schema_change_is_held_before_activation(self):
        self.update_new(entry(NEW, ADDED))
        with self.assertRaisesRegex(release.ReleaseError, "reviewed manual"):
            self.runner.switch(self.new)
        self.assertEqual(self.runner.activations, [])
        self.assertFalse(self.runner.journal.exists())

    def test_explicit_unsafe_change_never_auto_rolls_back(self):
        self.update_new(entry(NEW, ADDED))
        self.runner.fail_activation.add(NEW)
        with self.assertRaisesRegex(release.ReleaseError, "Automatic rollback held"):
            self.runner.switch(self.new, allow_schema_change=True)
        self.assertEqual(self.runner.activations, [NEW])
        self.assertEqual(release.read_json(self.runner.journal)["phase"], "held")

    def test_tested_additive_contract_requires_exact_base(self):
        self.update_new(entry(NEW, ADDED, {"commit": OLD, "migrations": MIGRATIONS}))
        self.assertTrue(release.schema_matches(self.old, self.new))
        self.assertFalse(release.schema_matches(entry("c" * 40), self.new))
        self.runner.switch(self.new)
        self.assertEqual(self.runner.current(), NEW)
        self.assertEqual(self.runner.active_schema(self.new), ADDED)

    def test_additive_rollback_keeps_migrated_schema(self):
        self.update_new(entry(NEW, ADDED, {"commit": OLD, "migrations": MIGRATIONS}))
        self.runner.fail_activation.add(NEW)
        with self.assertRaises(release.ReleaseError):
            self.runner.switch(self.new)
        self.assertEqual(self.runner.current(), OLD)
        self.assertEqual(self.runner.activations, [NEW, OLD])
        self.assertEqual(self.runner.active_schema(self.old), ADDED)
        self.assertEqual(self.runner.database_schema, ADDED)

    def test_interrupted_switch_recovers_once(self):
        release.atomic_json(self.runner.journal, {
            "phase": "switching", "candidate": NEW, "previous": OLD,
            "rollback_allowed": True, "previous_schema": MIGRATIONS,
        })
        self.runner.running = NEW
        self.runner.recover()
        self.assertEqual(self.runner.current(), OLD)
        self.assertEqual(self.runner.activations, [OLD])
        self.assertFalse(self.runner.journal.exists())

    def test_crashed_rollback_attempts_are_bounded(self):
        release.atomic_json(self.runner.journal, {
            "phase": "rolling_back", "candidate": NEW, "previous": OLD,
            "rollback_allowed": True, "previous_schema": MIGRATIONS, "rollback_attempts": 2,
        })
        with self.assertRaisesRegex(release.ReleaseError, "attempt limit"):
            self.runner.recover()
        self.assertEqual(self.runner.activations, [])
        self.assertEqual(release.read_json(self.runner.journal)["phase"], "held")

    def test_shared_lock_rejects_concurrent_operations(self):
        with self.runner.lock():
            with self.assertRaisesRegex(release.ReleaseError, "lock"):
                with self.runner.lock():
                    pass


class ManifestTests(unittest.TestCase):
    def test_generated_manifest_and_tamper_detection(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            output = root / "output"
            output.mkdir()
            migrations = root / "backend/migrations"
            migrations.mkdir(parents=True)
            (migrations / "001_initial.sql").write_text("CREATE TABLE example (id int);\n")
            for name in release.asset_names(NEW):
                (output / name).write_text("fixture " + name)
            (root / "compat.json").write_text("null")
            subprocess.run([
                "python3", str(ROOT / "ops/create-release-manifest.py"),
                "--directory", str(output), "--source", str(root), "--commit", NEW,
                "--source-ref", "refs/heads/prod", "--image-id", "sha256:" + "3" * 64,
                "--run-id", "123", "--run-attempt", "1", "--compatibility", str(root / "compat.json"),
            ], check=True)
            manifest = release.read_json(output / "release-manifest.json")
            release.validate_manifest(manifest, NEW)
            release.verify_files(manifest, output)
            with patch.object(release, "run_command", return_value="") as attest:
                self.assertEqual(release.verified_manifest(output, NEW), manifest)
                args = attest.call_args.args[0]
                self.assertIn("--deny-self-hosted-runners", args)
                self.assertEqual(args[args.index("--source-digest") + 1], NEW)
                self.assertEqual(args[args.index("--source-ref") + 1], "refs/heads/prod")
            with patch.object(release, "run_command", side_effect=release.ReleaseError("attestation failed")):
                with self.assertRaisesRegex(release.ReleaseError, "attestation failed"):
                    release.verified_manifest(output, NEW)
            (output / "pager-gateway.py").write_text("tampered")
            with self.assertRaisesRegex(release.ReleaseError, "pager-gateway"):
                release.verify_files(manifest, output)

    def test_manifest_rejects_wrong_source_and_unproven_rollback(self):
        manifest = {
            "format": 1, "repository": release.REPOSITORY, "workflow": release.WORKFLOW,
            "source_ref": "refs/heads/staging", "commit": NEW,
            "image": {"tag": f"red-letter:{NEW}", "id": "sha256:" + "3" * 64,
                      "archive": f"red-letter-{NEW}.tar.gz"},
            "assets": {name: "4" * 64 for name in release.asset_names(NEW)},
            "migrations": ADDED, "run": {"id": "123", "attempt": "1"},
            "rollback_policy": "same-migrations-or-tested-additive",
            "rollback_from": {"commit": OLD, "migrations": [{"name": "001_initial.sql", "sha256": "0" * 64}]},
        }
        with self.assertRaises(release.ReleaseError):
            release.validate_manifest(manifest, NEW)
        manifest["source_ref"] = "refs/heads/prod"
        with self.assertRaises(release.ReleaseError):
            release.validate_manifest(manifest, NEW)


if __name__ == "__main__":
    unittest.main()
