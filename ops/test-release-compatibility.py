#!/usr/bin/env python3
"""Test declared additive migrations against the previous production image.

The result is included in the signed manifest only after both images boot
against the same disposable database. Unknown or changed historical
migrations produce no automatic rollback authorization.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]
SHA = re.compile(r"[0-9a-f]{40}\Z")
MARKER = b"-- red-letter: additive-rollback"


def command(*args, timeout=180, optional=False):
    result = subprocess.run([str(arg) for arg in args], cwd=ROOT, capture_output=True, timeout=timeout)
    if result.returncode:
        if optional:
            return None
        raise RuntimeError(f"{args[0]} failed (exit {result.returncode})")
    return result.stdout


def inventory(base=None):
    if base:
        names = command("git", "ls-tree", "-r", "--name-only", base, "backend/migrations").decode().splitlines()
        return [(Path(name).name, command("git", "show", f"{base}:{name}"))
                for name in sorted(names) if name.endswith(".sql")]
    return [(path.name, path.read_bytes()) for path in sorted((ROOT / "backend/migrations").glob("*.sql"))]


def hashes(files):
    return [{"name": name, "sha256": hashlib.sha256(data).hexdigest()} for name, data in files]


def test_upgrade(image, base, old, new):
    identifier = uuid.uuid4().hex[:16]
    volume = "red-letter-compat-" + identifier
    container = "red-letter-compat-" + identifier
    old_image = "red-letter-compat-base:" + base
    with tempfile.TemporaryDirectory(prefix="red-letter-compat-") as temporary:
        env = Path(temporary) / "test.env"
        os.close(os.open(env, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600))
        env.write_bytes(command("docker", "run", "--rm", "--network", "none", "--entrypoint",
                                "red-letter", image, "init-env"))
        # Build the actual base commit, avoiding an unverified downloaded image.
        archive = subprocess.Popen(["git", "archive", base], cwd=ROOT, stdout=subprocess.PIPE)
        try:
            build = subprocess.run(["docker", "build", "-f", "Dockerfile", "-t", old_image, "-"],
                                   cwd=ROOT, stdin=archive.stdout, capture_output=True, timeout=3600)
            archive.stdout.close()
            if archive.wait() or build.returncode:
                raise RuntimeError("Base image build failed")
            command("docker", "volume", "create", volume)
            feed = ROOT / "backend/config/feeds/production.json"

            def boot(current_image):
                command("docker", "run", "-d", "--network", "none", "--name", container,
                        "--env-file", env, "-e", "RED_LETTER_NEWSROOM_MODE=shadow",
                        "-e", "RED_LETTER_MEDIA_BASE_URL=https://redletter.page",
                        "-e", "RED_LETTER_ENVIRONMENT=production",
                        "-e", "RED_LETTER_POLL_PAUSED=true", "-e", "RED_LETTER_EMBEDDING_PAUSED=true",
                        "-e", "RED_LETTER_MODEL_PAUSED=true", "-e", "RED_LETTER_PREVIEW_ENABLED=false",
                        "-e", "RED_LETTER_FEED_REGISTRY=/etc/red-letter/feeds.json",
                        "--mount", f"type=volume,src={volume},dst=/var/lib/postgresql/data",
                        "--mount", f"type=volume,src={volume}-credentials,dst=/var/lib/red-letter/credentials",
                        "--mount", f"type=bind,src={feed},dst=/etc/red-letter/feeds.json,readonly",
                        current_image)
                deadline = time.monotonic() + 180
                while time.monotonic() < deadline:
                    ready = command("docker", "exec", container, "red-letter", "probe",
                                    "http://127.0.0.1:8080/ready", timeout=15, optional=True)
                    publisher = command("docker", "exec", container, "red-letter", "probe",
                                        "http://127.0.0.1:8081/ready", timeout=15, optional=True)
                    web = command("docker", "exec", container, "node", "-e",
                                  "fetch('http://127.0.0.1:3000/about').then(r=>process.exit(r.ok?0:1)).catch(()=>process.exit(1))",
                                  timeout=15, optional=True)
                    if ready is not None and publisher is not None and web is not None:
                        return
                    if command("docker", "inspect", "-f", "{{.State.Running}}", container,
                               timeout=15, optional=True) != b"true\n":
                        raise RuntimeError("Compatibility container exited")
                    time.sleep(2)
                raise RuntimeError("Compatibility boot timed out")

            def sql(query):
                return command("docker", "exec", container, "sh", "-c",
                               'PGPASSWORD="$POSTGRES_PASSWORD" psql -h 127.0.0.1 -U postgres '
                               '-d red_letter -v ON_ERROR_STOP=1 -Atqc "$1"', "sh", query).decode().strip()

            def remove():
                command("docker", "rm", "-f", "-v", container)

            def check_schema(expected):
                names = sql("SELECT name FROM schema_migrations ORDER BY name").splitlines()
                if names != [item["name"] for item in expected]:
                    raise RuntimeError("Unexpected migration inventory")

            boot(old_image)
            check_schema(old)
            sql("CREATE TABLE release_compatibility_probe (id integer PRIMARY KEY, value text NOT NULL)")
            sql("INSERT INTO release_compatibility_probe VALUES (1, 'preserved')")
            remove()
            boot(image)
            check_schema(new)
            if sql("SELECT value FROM release_compatibility_probe WHERE id=1") != "preserved":
                raise RuntimeError("Upgrade did not preserve the test record")
            remove()
            boot(old_image)
            # The old application must start against the upgraded database.
            check_schema(new)
            if sql("SELECT value FROM release_compatibility_probe WHERE id=1") != "preserved":
                raise RuntimeError("Rollback did not preserve the test record")
            remove()
        finally:
            command("docker", "rm", "-f", "-v", container, optional=True)
            command("docker", "volume", "rm", volume, optional=True)
            command("docker", "volume", "rm", volume + "-credentials", optional=True)
            command("docker", "image", "rm", old_image, optional=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--image", required=True)
    parser.add_argument("--base", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    # No authorization is issued for an unavailable or unreviewable base.
    result = None
    if SHA.fullmatch(args.base) and args.base != "0" * 40:
        old = inventory(args.base)
        new = inventory()
        additions = new[len(old):]
        if old and additions and new[:len(old)] == old and all(
                data.splitlines() and data.splitlines()[0].strip() == MARKER for _, data in additions):
            test_upgrade(args.image, args.base, hashes(old), hashes(new))
            result = {"commit": args.base, "migrations": hashes(old)}
    args.output.write_text(json.dumps(result, sort_keys=True) + "\n", encoding="utf-8")
    print("Tested additive rollback compatibility." if result else
          "No additive rollback authorization was issued.")


if __name__ == "__main__":
    main()
