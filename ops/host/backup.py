#!/usr/bin/env python3
"""Create an encrypted, coordinated production backup on the trusted host."""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import uuid

ROOT = Path("/home/redletter/.red-letter")
CONTAINER = "red-letter-prod-production-1"
PARTS = ("database.dump.age", "media.tar.age", "credentials.tar.age", "environment.age")


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            result.update(chunk)
    return result.hexdigest()


def encrypt(command, recipient, output):
    with output.open("xb") as destination:
        source = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        try:
            result = subprocess.run(["age", "-r", recipient], stdin=source.stdout,
                                    stdout=destination, stderr=subprocess.DEVNULL, check=False)
        finally:
            source.stdout.close()
        if source.wait() or result.returncode:
            raise RuntimeError("Backup stream failed")
        destination.flush()
        os.fsync(destination.fileno())


def create(root, container, recipient, output):
    commit = (root / "current-release").read_text().strip()
    if not re.fullmatch(r"[0-9a-f]{40}", commit) or output.exists():
        raise ValueError("Invalid release or existing destination")
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.-]*", container):
        raise ValueError("Invalid container")
    staging = Path(tempfile.mkdtemp(prefix=".backup-", dir=output.parent))
    try:
        docker = ["docker", "exec", container]
        # Only a missing directory indicates a legacy install. Docker errors
        # must never silently produce an empty credential archive.
        probe = subprocess.run(
            [*docker, "sh", "-c",
             'if test -e /var/lib/red-letter/credentials; then '
             'test -d /var/lib/red-letter/credentials/database && echo present; '
             'else echo absent; fi'],
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=True,
        )
        if probe.stdout not in (b"present\n", b"absent\n"):
            raise RuntimeError("Cannot determine credential store status")
        has_store = probe.stdout == b"present\n"
        # pg_dump takes a consistent database snapshot. Media objects are
        # immutable and are stored before their database references commit.
        encrypt([*docker, "sh", "-c",
                 'PGPASSWORD="$POSTGRES_PASSWORD" exec pg_dump -h 127.0.0.1 -U postgres -d red_letter -Fc'],
                recipient, staging / PARTS[0])
        encrypt([*docker, "tar", "--exclude=.upload-*", "-C", "/var/lib/red-letter/media", "-cf", "-", "."],
                recipient, staging / PARTS[1])
        if has_store:
            encrypt([*docker, "tar", "-C", "/var/lib/red-letter/credentials", "-cf", "-", "database", "models"],
                    recipient, staging / PARTS[2])
        else:
            # Legacy installations keep credentials in the encrypted database
            # and environment parts. Record an empty credential archive.
            encrypt(["python3", "-c", "import sys,tarfile; tarfile.open(fileobj=sys.stdout.buffer,mode='w|').close()"],
                    recipient, staging / PARTS[2])
        encrypt(["cat", str(root / ".env.production")], recipient, staging / PARTS[3])
        if (root / "current-release").read_text().strip() != commit:
            raise RuntimeError("Release changed during backup")
        manifest = {"format": 1, "commit": commit, "credentialStorePresent": has_store,
                    "created": datetime.datetime.now(datetime.timezone.utc).isoformat(),
                    "files": {name: digest(staging / name) for name in PARTS}}
        with (staging / "manifest.json").open("x") as stream:
            json.dump(manifest, stream, indent=2, sort_keys=True)
            stream.write("\n")
            stream.flush()
            os.fsync(stream.fileno())
        # The parent is root-owned and setgid to the release group. Only
        # encrypted files and their nonsecret manifest are readable there.
        os.chmod(staging, 0o750)
        os.rename(staging, output)
    finally:
        if staging.exists():
            shutil.rmtree(staging)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--recipient", required=True, help="age public recipient")
    destination = parser.add_mutually_exclusive_group(required=True)
    destination.add_argument("--output", type=Path, help="New directory on the backup filesystem")
    destination.add_argument("--backup-directory", type=Path, help="Root-owned backup directory")
    args = parser.parse_args()
    if os.geteuid() != 0:
        parser.error("Run as root on the trusted host")
    os.umask(0o027)
    try:
        output = args.output
        if args.backup_directory:
            stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
            output = args.backup_directory / f"{stamp}-{uuid.uuid4().hex[:8]}"
        create(ROOT, CONTAINER, args.recipient, output)
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError):
        parser.exit(1, "Backup failed. Check disk space, host access and age configuration.\n")
    print("Encrypted backup created. Copy it off the VM and rehearse restoration.")


if __name__ == "__main__":
    main()
