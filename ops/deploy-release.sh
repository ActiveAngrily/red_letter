#!/usr/bin/env python3
"""Stable host release runner.

The .sh filename is retained for the installed systemd unit and older releases.
The implementation uses Python's standard library for locking and atomic state.
Install a reviewed copy outside current/ before enabling automated promotion.
"""
import argparse
import contextlib
import datetime
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import secrets
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import uuid

REPOSITORY = "ActiveAngrily/red_letter"
WORKFLOW = ".github/workflows/production.yml"
LIVE_DIR = Path("/home/redletter/.red-letter")
SHA = re.compile(r"[0-9a-f]{40}\Z")
DIGEST = re.compile(r"sha256:[0-9a-f]{64}\Z")
MIGRATION = re.compile(r"[0-9]+_[a-z0-9_]+\.sql\Z")
CONFIG_FILES = ("compose.production.yaml", "feeds.production.json", "Caddyfile.production")
RESERVE = 512 * 1024 * 1024
BACKUP_PARTS = ("database.dump.age", "media.tar.age", "credentials.tar.age", "environment.age")


class ReleaseError(RuntimeError):
    """Safe, nonsecret error suitable for the operation history."""


def utc():
    return datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds")


def digest(path):
    value = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            value.update(chunk)
    return value.hexdigest()


def read_json(path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise ReleaseError(f"Cannot read {path.name}") from error


def verify_backup(path, commit):
    """Check the integrity and freshness of an owner-selected encrypted backup."""
    if path.is_symlink() or not path.is_file():
        raise ReleaseError("Backup manifest must be a regular file")
    data = read_json(path)
    try:
        created = datetime.datetime.fromisoformat(data["created"])
        age = datetime.datetime.now(datetime.timezone.utc) - created
        if (data["format"] != 1 or data["commit"] != commit
                or not datetime.timedelta(0) <= age <= datetime.timedelta(hours=24)
                or set(data["files"]) != set(BACKUP_PARTS)):
            raise ValueError()
        for name in BACKUP_PARTS:
            part = path.parent / name
            if part.is_symlink() or not part.is_file() or digest(part) != data["files"][name]:
                raise ValueError()
    except (KeyError, TypeError, ValueError, OSError) as error:
        raise ReleaseError("Backup is incomplete, stale, or does not match the current release") from error


def atomic_text(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    descriptor, temporary = tempfile.mkstemp(prefix=".pending-", dir=path.parent)
    try:
        with os.fdopen(descriptor, "w", encoding="utf-8") as stream:
            stream.write(value)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, path)
        directory = os.open(path.parent, os.O_RDONLY)
        try:
            os.fsync(directory)
        finally:
            os.close(directory)
    finally:
        with contextlib.suppress(FileNotFoundError):
            os.unlink(temporary)


def atomic_json(path, data):
    atomic_text(path, json.dumps(data, sort_keys=True, indent=2) + "\n")


def asset_names(sha):
    return (
        f"red-letter-{sha}.tar.gz", *CONFIG_FILES,
        "deploy-release.sh", "redletter-admin.py", "pager-gateway.py", "release.spdx.json",
    )


def validate_manifest(manifest, sha):
    if not isinstance(manifest, dict) or manifest.get("format") != 1:
        raise ReleaseError("Unsupported manifest format")
    if (manifest.get("repository") != REPOSITORY or manifest.get("workflow") != WORKFLOW
            or manifest.get("source_ref") != "refs/heads/prod" or manifest.get("commit") != sha
            or manifest.get("rollback_policy") != "same-migrations-or-tested-additive"):
        raise ReleaseError("Manifest does not match the production release")
    image = manifest.get("image", {})
    if (image.get("tag") != f"red-letter:{sha}" or not DIGEST.fullmatch(image.get("id", ""))
            or image.get("archive") != f"red-letter-{sha}.tar.gz"):
        raise ReleaseError("Invalid manifest image")
    assets = manifest.get("assets", {})
    if (not isinstance(assets, dict) or set(assets) != set(asset_names(sha))
            or any(not re.fullmatch(r"[0-9a-f]{64}", str(value)) for value in assets.values())):
        raise ReleaseError("Invalid manifest assets")
    migrations = manifest.get("migrations")
    if not isinstance(migrations, list) or not migrations:
        raise ReleaseError("Missing migration inventory")
    names = []
    for entry in migrations:
        if (not isinstance(entry, dict) or not MIGRATION.fullmatch(entry.get("name", ""))
                or not re.fullmatch(r"[0-9a-f]{64}", entry.get("sha256", ""))):
            raise ReleaseError("Invalid migration inventory")
        names.append(entry["name"])
    if names != sorted(set(names)):
        raise ReleaseError("Migration inventory must be unique and sorted")
    run = manifest.get("run", {})
    if not str(run.get("id", "")).isdigit() or not str(run.get("attempt", "")).isdigit():
        raise ReleaseError("Missing workflow run identity")
    rollback = manifest.get("rollback_from")
    if rollback is not None:
        if (not isinstance(rollback, dict) or not SHA.fullmatch(rollback.get("commit", ""))
                or not isinstance(rollback.get("migrations"), list)
                or not rollback["migrations"]
                or migrations[:len(rollback["migrations"])] != rollback["migrations"]
                or len(rollback["migrations"]) >= len(migrations)):
            raise ReleaseError("Invalid tested rollback contract")


def verify_files(manifest, directory):
    for name, expected in manifest["assets"].items():
        path = directory / name
        if path.is_symlink() or not path.is_file() or digest(path) != expected:
            raise ReleaseError(f"Release asset failed verification: {name}")


def schema_matches(previous, candidate):
    if previous["migrations"] == candidate["migrations"]:
        return True
    tested = candidate.get("rollback_from")
    return bool(tested and tested.get("commit") == previous["commit"]
                and tested.get("migrations") == previous["migrations"]
                and candidate["migrations"][:len(previous["migrations"])] == previous["migrations"])


def run_command(args, *, env=None, timeout=180, optional=False):
    """Do not log process output: Compose and applications can include secrets."""
    try:
        result = subprocess.run(
            [str(arg) for arg in args], env=env, text=True, capture_output=True, timeout=timeout
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        if optional:
            return None
        raise ReleaseError(f"{Path(str(args[0])).name} unavailable or timed out") from error
    if result.returncode:
        if optional:
            return None
        raise ReleaseError(f"{Path(str(args[0])).name} failed (exit {result.returncode})")
    return result.stdout.strip()


class Runner:
    def __init__(self, root=LIVE_DIR):
        self.root = root
        self.state = root / "release-state"
        self.catalog = self.state / "catalog"
        self.quarantine = self.state / "quarantine"
        self.journal = self.state / "operation.json"

    def event(self, kind, **fields):
        self.state.mkdir(parents=True, exist_ok=True, mode=0o700)
        entry = {"time": utc(), "event": kind, **fields}
        line = json.dumps(entry, sort_keys=True) + "\n"
        history = self.state / "history.jsonl"
        if history.exists() and history.stat().st_size >= 1024 * 1024:
            previous = self.state / "history.previous.jsonl"
            os.replace(history, previous)
        with history.open("a", encoding="utf-8") as stream:
            stream.write(line)
        print(line, end="", flush=True)

    @contextlib.contextmanager
    def lock(self):
        self.state.mkdir(parents=True, exist_ok=True, mode=0o700)
        with (self.state / "deploy.lock").open("a") as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError as error:
                raise ReleaseError("Another release operation holds the lock") from error
            yield

    def release_dir(self, sha):
        if not SHA.fullmatch(sha):
            raise ReleaseError("Invalid release identifier")
        return self.root / "releases" / sha

    def current(self):
        marker = self.root / "current-release"
        if not marker.is_file():
            raise ReleaseError("No current release marker. Bootstrap and adopt the current release first")
        sha = marker.read_text(encoding="utf-8").strip()
        if not SHA.fullmatch(sha):
            raise ReleaseError("Invalid current release marker")
        if (self.root / "current").resolve() != self.release_dir(sha).resolve():
            raise ReleaseError("Current symlink and release marker disagree")
        return sha

    def high_water(self):
        path = self.state / "high-water"
        if not path.exists():
            raise ReleaseError("Promotion baseline is missing. Adopt the current release first")
        sha = path.read_text(encoding="utf-8").strip()
        if not SHA.fullmatch(sha):
            raise ReleaseError("Invalid promotion baseline")
        return sha

    def advances(self, baseline, candidate):
        if baseline == candidate:
            return True
        comparison = self.http_json(
            f"https://api.github.com/repos/{REPOSITORY}/compare/{baseline}...{candidate}")
        return (comparison.get("status") == "ahead"
                and comparison.get("merge_base_commit", {}).get("sha") == baseline
                and comparison.get("base_commit", {}).get("sha") == baseline)

    def known(self, sha):
        if not SHA.fullmatch(sha):
            raise ReleaseError("Invalid release identifier")
        path = self.catalog / f"{sha}.json"
        if not path.is_file():
            raise ReleaseError("No verified or explicitly adopted catalog entry for current release")
        entry = read_json(path)
        if entry.get("commit") != sha:
            raise ReleaseError("Catalog entry does not match release")
        return entry

    def quarantine_release(self, sha, reason):
        atomic_json(self.quarantine / f"{sha}.json", {"commit": sha, "reason": reason, "time": utc()})
        self.event("quarantined", commit=sha, reason=reason)

    def compose(self, sha, *args, timeout=240):
        directory = self.release_dir(sha)
        env = dict(os.environ, RED_LETTER_IMAGE=f"red-letter:{sha}")
        return run_command(
            ["docker", "compose", "-f", directory / "compose.production.yaml", *args],
            env=env, timeout=timeout,
        )

    def container(self, sha):
        ids = self.compose(sha, "ps", "-q", "production").splitlines()
        if len(ids) != 1:
            raise ReleaseError("Expected exactly one production container")
        return ids[0]

    def image_id(self, tag):
        return run_command(["docker", "image", "inspect", "--format", "{{.Id}}", tag])

    def active_schema(self, entry):
        path = self.state / "active-schema.json"
        if not path.exists():
            return entry["migrations"]
        data = read_json(path)
        if not isinstance(data.get("migrations"), list) or not data["migrations"]:
            raise ReleaseError("Invalid active schema record")
        return data["migrations"]

    def record_schema(self, migrations):
        atomic_json(self.state / "active-schema.json", {"migrations": migrations})

    def schema_names(self, container):
        command = ('PGPASSWORD="$POSTGRES_PASSWORD" psql -h 127.0.0.1 -U postgres '
                   '-d red_letter -Atqc "SELECT name FROM schema_migrations ORDER BY name"')
        return run_command(["docker", "exec", container, "sh", "-c", command], timeout=30).splitlines()

    def verify_running(self, entry, allowed_schemas=None):
        sha = entry["commit"]
        container = self.container(sha)
        actual = run_command(["docker", "inspect", "--format", "{{.Image}}", container])
        if actual != entry["image"]["id"] or self.image_id(f"red-letter:{sha}") != actual:
            raise ReleaseError("Running image ID does not match the catalog")
        status = run_command(["docker", "inspect", "--format",
                              "{{if .State.Health}}{{.State.Health.Status}}{{else}}none{{end}}", container])
        if status != "healthy":
            raise ReleaseError("Production container is not healthy")
        schemas = allowed_schemas or [entry["migrations"]]
        names = self.schema_names(container)
        actual_schema = next((schema for schema in schemas
                              if names == [item["name"] for item in schema]), None)
        if actual_schema is None:
            raise ReleaseError("Database migration names do not match the catalog")
        processes = run_command(["docker", "top", container, "-eo", "pid,args"])
        if "red-letter scheduler" not in processes or "red-letter newsroom-worker" not in processes:
            raise ReleaseError("Scheduler or newsroom worker process is missing")
        run_command(["docker", "exec", container, "red-letter", "probe", "http://127.0.0.1:8080/ready"], timeout=30)
        run_command(["docker", "exec", container, "red-letter", "probe", "http://127.0.0.1:8081/ready"], timeout=30)
        run_command(["docker", "exec", container, "node", "-e",
                     "fetch('http://127.0.0.1:3000/about').then(r=>process.exit(r.ok?0:1)).catch(()=>process.exit(1))"],
                    timeout=30)
        return actual_schema

    def verify_config(self, entry):
        directory = self.release_dir(entry["commit"])
        # Legacy adoption records only the live configuration assets.
        files = list(CONFIG_FILES)
        if entry.get("provenance") != "local-adoption":
            files += ["deploy-release.sh", "redletter-admin.py", "pager-gateway.py"]
        for name in files:
            path = directory / name
            if path.is_symlink() or not path.is_file() or digest(path) != entry["assets"][name]:
                raise ReleaseError(f"Installed configuration changed: {name}")
        secret = self.root / ".env.production"
        linked = directory / ".env.production"
        if (not secret.is_file() or secret.stat().st_mode & 0o077
                or linked.resolve() != secret.resolve()):
            raise ReleaseError("Production environment file or link is missing or permissions are unsafe")
        self.compose(entry["commit"], "config", "--quiet", timeout=60)
        run_command(["caddy", "validate", "--config", directory / "Caddyfile.production",
                     "--adapter", "caddyfile"], timeout=60)

    def preflight(self, entry):
        """Boot a disconnected candidate with fresh disposable data and credentials."""
        sha = entry["commit"]
        container = "red-letter-preflight-" + uuid.uuid4().hex
        incoming = self.root / "incoming"
        incoming.mkdir(parents=True, exist_ok=True, mode=0o700)
        with tempfile.TemporaryDirectory(prefix="preflight-", dir=incoming) as temporary:
            env_file = Path(temporary) / "test.env"
            keys = ("POSTGRES_PASSWORD", "DB_OWNER_PASSWORD", "DB_READER_PASSWORD",
                    "DB_PUBLISHER_PASSWORD", "PUBLISHER_TOKEN")
            atomic_text(env_file, "".join(f"{key}={secrets.token_hex(32)}\n" for key in keys))
            try:
                run_command([
                    "docker", "run", "-d", "--network", "none", "--name", container,
                    "--env-file", env_file, "-e", "RED_LETTER_NEWSROOM_MODE=shadow",
                    "-e", "RED_LETTER_MEDIA_BASE_URL=https://redletter.page",
                    "-e", "RED_LETTER_ENVIRONMENT=production",
                    "-e", "RED_LETTER_POLL_PAUSED=true", "-e", "RED_LETTER_EMBEDDING_PAUSED=true",
                    "-e", "RED_LETTER_MODEL_PAUSED=true", "-e", "RED_LETTER_PREVIEW_ENABLED=false",
                    "-e", "RED_LETTER_FEED_REGISTRY=/etc/red-letter/feeds.json",
                    "--mount", f"type=volume,src={container}-credentials,dst=/var/lib/red-letter/credentials",
                    "--mount", f"type=bind,src={self.release_dir(sha) / 'feeds.production.json'},"
                               "dst=/etc/red-letter/feeds.json,readonly",
                    entry["image"]["tag"],
                ], timeout=60)
                deadline = time.monotonic() + 180
                while time.monotonic() < deadline:
                    running = run_command(["docker", "inspect", "--format", "{{.State.Running}}", container],
                                          timeout=10, optional=True)
                    if running != "true":
                        raise ReleaseError("Candidate preflight container exited")
                    reader = run_command(["docker", "exec", container, "red-letter", "probe",
                                          "http://127.0.0.1:8080/ready"], timeout=10, optional=True)
                    publisher = run_command(["docker", "exec", container, "red-letter", "probe",
                                             "http://127.0.0.1:8081/ready"], timeout=10, optional=True)
                    web = run_command(["docker", "exec", container, "node", "-e",
                                       "fetch('http://127.0.0.1:3000/about').then(r=>process.exit(r.ok?0:1)).catch(()=>process.exit(1))"],
                                      timeout=10, optional=True)
                    if reader is not None and publisher is not None and web is not None:
                        if self.schema_names(container) != [item["name"] for item in entry["migrations"]]:
                            raise ReleaseError("Candidate preflight migration inventory differs")
                        return
                    time.sleep(2)
                raise ReleaseError("Candidate preflight timed out")
            finally:
                run_command(["docker", "rm", "-f", "-v", container], timeout=60, optional=True)
                run_command(["docker", "volume", "rm", f"{container}-credentials"], timeout=60, optional=True)

    def reload_caddy(self, sha):
        run_command(["caddy", "reload", "--config", self.release_dir(sha) / "Caddyfile.production",
                     "--adapter", "caddyfile"], timeout=60)

    def verify_ingress(self):
        # Exercise the host's Caddy and TLS using the real site name.
        run_command(["curl", "--noproxy", "*", "--fail", "--silent", "--show-error", "--max-time", "15",
                     "--resolve", "redletter.page:443:127.0.0.1",
                     "https://redletter.page/about"], timeout=20)

    def activate(self, entry, allowed_schemas=None):
        sha = entry["commit"]
        self.verify_config(entry)
        if self.image_id(f"red-letter:{sha}") != entry["image"]["id"]:
            raise ReleaseError("Activation image ID does not match the catalog")
        self.compose(sha, "up", "-d", "--no-build", "--wait", "--wait-timeout", "180", timeout=260)
        actual_schema = self.verify_running(entry, allowed_schemas)
        self.reload_caddy(sha)
        self.verify_ingress()
        return actual_schema

    def mark_current(self, sha):
        next_link = self.root / "current.next"
        with contextlib.suppress(FileNotFoundError):
            next_link.unlink()
        next_link.symlink_to(self.release_dir(sha))
        os.replace(next_link, self.root / "current")
        atomic_text(self.root / "current-release", sha + "\n")

    def rollback(self, operation, reason):
        candidate = operation["candidate"]
        previous = operation["previous"]
        self.quarantine_release(candidate, reason)
        if not operation["rollback_allowed"]:
            operation["phase"] = "held"
            atomic_json(self.journal, operation)
            self.event("recovery_held", commit=candidate, reason="schema-change-requires-owner")
            raise ReleaseError("Automatic rollback held because migrations differ. Follow the recovery runbook")
        attempts = operation.get("rollback_attempts", 0)
        if not isinstance(attempts, int) or attempts >= 2:
            operation["phase"] = "held"
            atomic_json(self.journal, operation)
            raise ReleaseError("Rollback attempt limit reached. Owner recovery is required")
        operation.update(phase="rolling_back", rollback_attempts=attempts + 1)
        atomic_json(self.journal, operation)
        try:
            entry = self.known(previous)
            candidate_entry = self.known(candidate)
            original_schema = operation.get("previous_schema")
            if not isinstance(original_schema, list) or not original_schema:
                raise ReleaseError("Operation is missing its original schema")
            if (entry["migrations"] != original_schema
                    and candidate_entry["migrations"] != original_schema
                    and not (original_schema == entry["migrations"]
                             and schema_matches(entry, candidate_entry))):
                raise ReleaseError("Rollback contract does not match the original schema")
            schemas = [original_schema]
            if schema_matches(entry, candidate_entry) and len(candidate_entry["migrations"]) > len(original_schema):
                schemas.append(candidate_entry["migrations"])
            actual_schema = self.activate(entry, schemas)
            self.record_schema(actual_schema)
            self.mark_current(previous)
        except ReleaseError:
            operation["phase"] = "held"
            atomic_json(self.journal, operation)
            self.event("rollback_failed", commit=candidate, previous=previous)
            raise ReleaseError("Rollback failed. Operation journal retained for owner recovery")
        self.journal.unlink(missing_ok=True)
        self.event("rolled_back", commit=candidate, previous=previous)

    def recover(self):
        if not self.journal.exists():
            return
        operation = read_json(self.journal)
        if operation.get("phase") == "held":
            raise ReleaseError("Recovery is held. Follow the runbook and resolve the operation explicitly")
        if operation.get("phase") not in ("switching", "rolling_back"):
            raise ReleaseError("Unrecognized operation journal. Owner review is required")
        for field in ("candidate", "previous"):
            if not SHA.fullmatch(operation.get(field, "")):
                raise ReleaseError("Invalid operation journal")
        if not isinstance(operation.get("rollback_allowed"), bool):
            raise ReleaseError("Invalid operation journal")
        self.event("interrupted", commit=operation["candidate"])
        self.rollback(operation, "interrupted-switch")

    def resolve_held(self, sha):
        if not SHA.fullmatch(sha) or not self.journal.exists():
            raise ReleaseError("A held operation and a valid release are required")
        operation = read_json(self.journal)
        if operation.get("phase") != "held" or sha not in (
                operation.get("candidate"), operation.get("previous")):
            raise ReleaseError("Choose the candidate or previous release from the held operation")
        entry = self.known(sha)
        self.verify_config(entry)
        candidate = self.known(operation["candidate"])
        schemas = [entry["migrations"]] if sha == operation["candidate"] else [
            operation.get("previous_schema", entry["migrations"])]
        if sha == operation["previous"] and operation.get("rollback_allowed"):
            schemas.append(candidate["migrations"])
        actual_schema = self.verify_running(entry, schemas)
        self.verify_ingress()
        self.record_schema(actual_schema)
        self.mark_current(sha)
        self.journal.unlink()
        self.event("recovery_resolved", commit=sha)

    def switch(self, candidate, allow_schema_change=False, owner_rollback=False):
        sha = candidate["commit"]
        previous = self.current()
        prior = self.known(previous)
        original_schema = self.active_schema(prior)
        self.verify_running(prior, [original_schema])
        self.verify_config(prior)
        if sha == previous:
            self.event("already_current", commit=sha)
            return
        # A tested additive upgrade is permitted only from the exact deployed
        # base and its actual schema. After rollback, the additive schema stays
        # installed, so only a candidate with that schema can proceed automatically.
        compatible = (candidate["migrations"] == original_schema
                      or (original_schema == prior["migrations"] and schema_matches(prior, candidate)))
        tested_reverse = (owner_rollback and original_schema == prior["migrations"]
                          and schema_matches(candidate, prior))
        if tested_reverse:
            compatible = True
        if not compatible and not allow_schema_change:
            atomic_json(self.state / "review" / f"{sha}.json",
                        {"commit": sha, "previous": previous, "reason": "schema-review", "time": utc()})
            self.event("schema_review_required", commit=sha, previous=previous)
            raise ReleaseError("Migration changes require a reviewed manual deployment and backup")
        try:
            self.verify_config(candidate)
            self.preflight(candidate)
        except ReleaseError as error:
            self.quarantine_release(sha, "preflight-failed")
            raise ReleaseError("Candidate preflight failed. Live services were not changed") from error
        operation = {"phase": "switching", "candidate": sha, "previous": previous,
                     "rollback_allowed": compatible, "previous_schema": original_schema, "started": utc()}
        atomic_json(self.journal, operation)
        self.event("switching", commit=sha, previous=previous, rollback_allowed=compatible)
        try:
            target_schema = original_schema if tested_reverse else candidate["migrations"]
            actual_schema = self.activate(candidate, [target_schema])
            self.record_schema(actual_schema)
            self.mark_current(sha)
        except ReleaseError as error:
            self.event("activation_failed", commit=sha, reason=str(error))
            self.rollback(operation, "activation-failed")
            raise ReleaseError("Activation failed and the previous release was restored") from error
        self.journal.unlink(missing_ok=True)
        (self.state / "review" / f"{sha}.json").unlink(missing_ok=True)
        self.event("activated", commit=sha, previous=previous)

    def rollback_to(self, sha):
        if self.journal.exists():
            raise ReleaseError("Resolve the pending operation before an owner rollback")
        if not SHA.fullmatch(sha):
            raise ReleaseError("Invalid rollback identifier")
        target = self.known(sha)
        self.switch(target, owner_rollback=True)
        atomic_text(self.state / "pin", sha + "\n")
        self.event("owner_rollback_pinned", commit=sha)

    def adopt(self, source):
        """Explicit owner assertion for an existing, unattested installation."""
        sha = self.current()
        if (self.catalog / f"{sha}.json").exists() and (self.state / "high-water").exists():
            raise ReleaseError("This release already has a catalog entry")
        if run_command(["git", "-C", source, "rev-parse", "HEAD"]) != sha:
            raise ReleaseError("The reviewed checkout must be at the current release commit")
        dirty = run_command(["git", "-C", source, "status", "--porcelain", "--untracked-files=all",
                             "--", "backend/migrations"])
        if dirty:
            raise ReleaseError("The reviewed migration checkout has uncommitted changes")
        files = sorted((source / "backend/migrations").glob("*.sql"))
        if not files or any(not MIGRATION.fullmatch(path.name) for path in files):
            raise ReleaseError("Invalid reviewed migration inventory")
        directory = self.release_dir(sha)
        entry = {"format": 1, "provenance": "local-adoption", "commit": sha,
                 "image": {"tag": f"red-letter:{sha}", "id": self.image_id(f"red-letter:{sha}")},
                 "assets": {name: digest(directory / name) for name in CONFIG_FILES},
                 "migrations": [{"name": path.name, "sha256": digest(path)} for path in files]}
        self.verify_config(entry)
        self.verify_running(entry)
        atomic_json(self.catalog / f"{sha}.json", entry)
        self.record_schema(entry["migrations"])
        atomic_text(self.state / "high-water", sha + "\n")
        self.event("adopted", commit=sha, provenance="local-adoption")

    def cleanup(self, keep=3):
        # Only remove releases recorded in the catalog. Preserve current, any pin
        # and the most recently installed catalog entries. Never remove volumes.
        current = self.current()
        pin_path = self.state / "pin"
        pin = pin_path.read_text(encoding="utf-8").strip() if pin_path.exists() else ""
        entries = sorted(self.catalog.glob("*.json"), key=lambda p: p.stat().st_mtime, reverse=True)
        protected = {current, pin, *(path.stem for path in entries[:keep])}
        for entry in entries:
            sha = entry.stem
            if not SHA.fullmatch(sha) or sha in protected:
                continue
            directory = self.release_dir(sha)
            if directory.is_symlink():
                continue
            # Removing a tag does not remove an in-use image.
            if run_command(["docker", "image", "rm", f"red-letter:{sha}"], optional=True) is None:
                continue
            if directory.is_dir():
                shutil.rmtree(directory)
            entry.unlink(missing_ok=True)
            self.event("pruned", commit=sha)

    def http_json(self, url):
        request = urllib.request.Request(url, headers={
            "Accept": "application/vnd.github+json",
            "User-Agent": "red-letter-release-runner",
            "X-GitHub-Api-Version": "2022-11-28",
        })
        try:
            with urllib.request.urlopen(request, timeout=60) as response:
                data = response.read(8 * 1024 * 1024 + 1)
            if len(data) > 8 * 1024 * 1024:
                raise ReleaseError("Release metadata is too large")
            return json.loads(data)
        except (OSError, ValueError) as error:
            raise ReleaseError("Cannot fetch GitHub release metadata") from error

    def select(self, requested=None):
        base = f"https://api.github.com/repos/{REPOSITORY}/releases"
        if requested:
            if not SHA.fullmatch(requested):
                raise ReleaseError("Invalid requested release")
            release = self.http_json(f"{base}/tags/prod-{requested}")
            releases = [release]
        else:
            releases = self.http_json(base + "?per_page=100")
        valid = [release for release in releases
                 if not release.get("draft") and not release.get("prerelease")
                 and re.fullmatch(r"prod-[0-9a-f]{40}", release.get("tag_name", ""))]
        if not valid:
            raise ReleaseError("No published production release available")
        release = max(valid, key=lambda item: item.get("published_at", ""))
        sha = release["tag_name"][5:]
        if requested and requested != sha:
            raise ReleaseError("Requested release does not match metadata")
        names = [asset.get("name") for asset in release.get("assets", [])]
        required = {*asset_names(sha), "release-manifest.json", "provenance.jsonl"}
        if any(names.count(name) != 1 for name in required):
            raise ReleaseError("Release lacks a complete, unique attested asset set")
        sizes = {asset["name"]: asset.get("size", 0) for asset in release["assets"]
                 if asset.get("name") in required}
        if any(type(size) is not int or size <= 0 or size > 20 * 1024**3 for size in sizes.values()):
            raise ReleaseError("Release contains an invalid asset size")
        return sha, sizes

    def download(self, sha, name, target, expected_size):
        if not isinstance(expected_size, int) or expected_size <= 0:
            raise ReleaseError("Release asset has an invalid size")
        url = f"https://github.com/{REPOSITORY}/releases/download/prod-{sha}/{name}"
        request = urllib.request.Request(url, headers={"User-Agent": "red-letter-release-runner"})
        try:
            with urllib.request.urlopen(request, timeout=120) as response, target.open("wb") as output:
                remaining = expected_size
                while chunk := response.read(min(1024 * 1024, remaining + 1)):
                    remaining -= len(chunk)
                    if remaining < 0:
                        raise ReleaseError("Release asset exceeded its advertised size")
                    output.write(chunk)
                if remaining:
                    raise ReleaseError("Release asset download was incomplete")
        except (OSError, urllib.error.URLError) as error:
            raise ReleaseError(f"Cannot download {name}") from error

    def check_capacity(self, incoming, sizes, sha):
        download = sum(sizes.values())
        expanded = sizes[f"red-letter-{sha}.tar.gz"] * 3
        download_free = shutil.disk_usage(incoming).free
        docker_root = run_command(["docker", "info", "--format", "{{.DockerRootDir}}"])
        try:
            docker_stat = os.stat(docker_root)
            docker_free = shutil.disk_usage(docker_root).free
            same_filesystem = docker_stat.st_dev == incoming.stat().st_dev
        except OSError:
            # The Docker data directory is often root-only. Query the
            # daemon's backing filesystem from the already-running image.
            current = self.known(self.current())["image"]["id"]
            output = run_command(["docker", "run", "--rm", "--network", "none", "--pull=never",
                                  "--read-only", "--entrypoint", "/bin/df", current, "-Pk", "/"])
            try:
                docker_free = int(output.splitlines()[-1].split()[3]) * 1024
            except (IndexError, ValueError) as error:
                raise ReleaseError("Cannot inspect Docker storage capacity") from error
            # Without a host device identity, assume both allocations share
            # storage and use the smaller free-space reading.
            same_filesystem = True
        if same_filesystem:
            if min(download_free, docker_free) < download + expanded + RESERVE:
                raise ReleaseError("Insufficient shared storage for download, image load and reserve")
        elif download_free < download + RESERVE or docker_free < expanded + RESERVE:
            raise ReleaseError("Insufficient storage for release download or image load and reserve")

    def stage(self, sha, sizes):
        existing = self.release_dir(sha)
        if (self.catalog / f"{sha}.json").exists() and existing.is_dir():
            run_command(["gh", "attestation", "verify", existing / "release-manifest.json",
                         "--bundle", existing / "provenance.jsonl", "--repo", REPOSITORY,
                         "--signer-workflow", f"{REPOSITORY}/{WORKFLOW}",
                         "--source-ref", "refs/heads/prod", "--source-digest", sha,
                         "--deny-self-hosted-runners"], timeout=120)
            manifest = read_json(existing / "release-manifest.json")
            validate_manifest(manifest, sha)
            verify_files(manifest, existing)
            if self.image_id(manifest["image"]["tag"]) != manifest["image"]["id"]:
                raise ReleaseError("Existing image ID differs from the signed manifest")
            return manifest
        incoming = self.root / "incoming"
        incoming.mkdir(parents=True, exist_ok=True, mode=0o700)
        self.check_capacity(incoming, sizes, sha)
        with tempfile.TemporaryDirectory(prefix="release-", dir=incoming) as temporary:
            directory = Path(temporary)
            for name in ("release-manifest.json", "provenance.jsonl"):
                if sizes[name] > 10 * 1024 * 1024:
                    raise ReleaseError("Manifest or provenance bundle is too large")
                self.download(sha, name, directory / name, sizes[name])
            run_command(["gh", "attestation", "verify", directory / "release-manifest.json",
                         "--bundle", directory / "provenance.jsonl", "--repo", REPOSITORY,
                         "--signer-workflow", f"{REPOSITORY}/{WORKFLOW}",
                         "--source-ref", "refs/heads/prod", "--source-digest", sha,
                         "--deny-self-hosted-runners"], timeout=120)
            manifest = read_json(directory / "release-manifest.json")
            validate_manifest(manifest, sha)
            for name in asset_names(sha):
                self.download(sha, name, directory / name, sizes[name])
            verify_files(manifest, directory)
            release_dir = self.release_dir(sha)
            release_dir.parent.mkdir(parents=True, exist_ok=True)
            if release_dir.exists():
                # A prior stage may be reused only when its signed content matches.
                verify_files(manifest, release_dir)
                if read_json(release_dir / "release-manifest.json") != manifest:
                    raise ReleaseError("An existing release directory differs from the signed manifest")
            run_command(["docker", "image", "load", "--input", directory / manifest["image"]["archive"]],
                        timeout=900)
            if self.image_id(manifest["image"]["tag"]) != manifest["image"]["id"]:
                raise ReleaseError("Loaded Docker image ID differs from the signed manifest")
            if not release_dir.exists():
                # Rename a child of the temporary directory so its cleanup remains safe.
                staged = directory / "staged"
                staged.mkdir()
                for name in (*asset_names(sha), "release-manifest.json", "provenance.jsonl"):
                    os.replace(directory / name, staged / name)
                (staged / "deploy-release.sh").chmod(0o700)
                (staged / ".env.production").symlink_to(self.root / ".env.production")
                os.replace(staged, release_dir)
            atomic_json(self.catalog / f"{sha}.json", manifest)
            return manifest

    def poll(self, requested=None, allow_schema_change=False):
        self.recover()
        pin_path = self.state / "pin"
        if requested is None and pin_path.exists():
            requested = pin_path.read_text(encoding="utf-8").strip()
        owner_selected = requested is not None
        if requested and not SHA.fullmatch(requested):
            raise ReleaseError("Invalid requested release")
        # An explicitly selected, locally cataloged release can be recovered
        # without GitHub access. Its image and configuration are checked again.
        if requested and (self.catalog / f"{requested}.json").exists():
            if (self.quarantine / f"{requested}.json").exists():
                raise ReleaseError("Release is quarantined. Review it before clearing quarantine")
            if (self.state / "review" / f"{requested}.json").exists() and not allow_schema_change:
                raise ReleaseError("Release is held for schema review. Follow the recovery runbook")
            self.switch(self.known(requested), allow_schema_change=allow_schema_change, owner_rollback=True)
            return
        sha, sizes = self.select(requested)
        if (self.quarantine / f"{sha}.json").exists():
            self.event("quarantine_hold", commit=sha)
            raise ReleaseError("Release is quarantined. Review it before clearing quarantine")
        if (self.state / "review" / f"{sha}.json").exists() and not allow_schema_change:
            raise ReleaseError("Release is held for schema review. Follow the recovery runbook")
        current = self.current()
        baseline = self.high_water()
        is_forward = self.advances(baseline, sha)
        if not is_forward and not owner_selected:
            raise ReleaseError("Automatic promotion would replay or diverge from the high-water release")
        if sha == current:
            entry = self.known(current)
            self.verify_running(entry, [self.active_schema(entry)])
            self.event("already_current", commit=sha)
            return
        # Establish the rollback point before downloading or changing the host.
        entry = self.known(current)
        self.verify_running(entry, [self.active_schema(entry)])
        manifest = self.stage(sha, sizes)
        self.switch(manifest, allow_schema_change=allow_schema_change, owner_rollback=owner_selected)
        if is_forward:
            atomic_text(self.state / "high-water", sha + "\n")
        try:
            self.cleanup()
        except (ReleaseError, OSError):
            self.event("cleanup_deferred", commit=sha)

    def status(self):
        container_ids = run_command([
            "docker", "ps", "-a", "--filter", "label=com.docker.compose.project=red-letter-prod",
            "--filter", "label=com.docker.compose.service=production", "--format", "{{.ID}}",
        ], timeout=15, optional=True)
        actual = None
        if container_ids and len(container_ids.splitlines()) == 1:
            actual = run_command(["docker", "inspect", "--format",
                '{"image":{{json .Image}},"status":{{json .State.Status}},'
                '"health":{{if .State.Health}}{{json .State.Health.Status}}{{else}}null{{end}}}',
                container_ids], timeout=15, optional=True)
            if actual:
                with contextlib.suppress(ValueError):
                    actual = json.loads(actual)
        result = {"current": None, "running": actual, "verified_ready": False,
                  "operation": read_json(self.journal) if self.journal.exists() else None,
                  "pin": (self.state / "pin").read_text().strip() if (self.state / "pin").exists() else None,
                  "high_water": (self.state / "high-water").read_text().strip()
                                if (self.state / "high-water").exists() else None,
                  "quarantined": sorted(path.stem for path in self.quarantine.glob("*.json"))}
        try:
            result["current"] = self.current()
            entry = self.known(result["current"])
            result["expected_image"] = entry["image"]["id"]
            self.verify_running(entry, [self.active_schema(entry)])
            self.verify_ingress()
            result["verified_ready"] = True
        except ReleaseError as error:
            result["readiness_error"] = str(error)
        return result


def main():
    parser = argparse.ArgumentParser(description="Verify and activate a Red Letter production release")
    actions = parser.add_mutually_exclusive_group()
    actions.add_argument("--status", action="store_true")
    actions.add_argument("--check", action="store_true", help="Exit unsuccessfully when production is not verified ready")
    actions.add_argument("--adopt-current", type=Path, metavar="REVIEWED_CHECKOUT")
    actions.add_argument("--pin", metavar="SHA")
    actions.add_argument("--unpin", action="store_true")
    actions.add_argument("--clear-quarantine", metavar="SHA")
    actions.add_argument("--deploy", metavar="SHA")
    actions.add_argument("--resolve-held", metavar="SHA")
    actions.add_argument("--rollback", metavar="SHA", help="Activate and pin a locally cataloged release")
    parser.add_argument("--allow-schema-change", action="store_true",
                        help="Explicitly authorize a reviewed schema change; automatic rollback is disabled")
    parser.add_argument("--backup-manifest", type=Path,
                        help="Verified encrypted backup manifest for a schema-changing deployment")
    args = parser.parse_args()
    if args.allow_schema_change and not args.deploy:
        parser.error("--allow-schema-change requires an explicit --deploy SHA")
    if bool(args.backup_manifest) != args.allow_schema_change:
        parser.error("--allow-schema-change and --backup-manifest must be supplied together")
    runner = Runner()
    try:
        with runner.lock():
            if args.status or args.check:
                status = runner.status()
                print(json.dumps(status, indent=2))
                if args.check and not status["verified_ready"]:
                    raise ReleaseError("Production readiness verification failed")
            elif args.adopt_current:
                if runner.journal.exists():
                    raise ReleaseError("Resolve the pending operation before adoption")
                runner.adopt(args.adopt_current.resolve())
            elif args.pin:
                if not SHA.fullmatch(args.pin):
                    raise ReleaseError("Invalid pin")
                atomic_text(runner.state / "pin", args.pin + "\n")
                runner.event("pinned", commit=args.pin)
            elif args.unpin:
                (runner.state / "pin").unlink(missing_ok=True)
                runner.event("unpinned")
            elif args.resolve_held:
                runner.resolve_held(args.resolve_held)
            elif args.rollback:
                runner.rollback_to(args.rollback)
            elif args.clear_quarantine:
                if not SHA.fullmatch(args.clear_quarantine):
                    raise ReleaseError("Invalid quarantine identifier")
                if runner.journal.exists():
                    raise ReleaseError("Resolve the pending operation before clearing quarantine")
                (runner.quarantine / f"{args.clear_quarantine}.json").unlink(missing_ok=True)
                runner.event("quarantine_cleared", commit=args.clear_quarantine)
            else:
                if args.deploy and not SHA.fullmatch(args.deploy):
                    raise ReleaseError("Invalid requested release")
                if args.allow_schema_change:
                    verify_backup(args.backup_manifest, runner.current())
                runner.poll(args.deploy, args.allow_schema_change)
    except (ReleaseError, OSError) as error:
        print(f"Release runner: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
