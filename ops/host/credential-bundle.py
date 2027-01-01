#!/usr/bin/env python3
"""Encrypt a credential volume backup or restore it into a new private directory."""
import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile

PURPOSES = (
    "OPENROUTER", "GEMINI", "EMBEDDING", "SYNTHESIS",
    "EDITOR", "WRITER", "VALIDATOR", "EDITION",
)
MODEL = re.compile(r"models/RED_LETTER_(?:" + "|".join(PURPOSES) + r")_KEY\.[0-9a-f]{64}\Z")
DATABASE = re.compile(r"database/(?:reader|publisher|worker|scheduler|admin|publisher-token)\Z")


def backup(container, recipient, destination):
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.-]*", container):
        raise ValueError("Invalid container name")
    if destination.exists():
        raise ValueError("Destination already exists")
    fd, temporary = tempfile.mkstemp(prefix=".credentials-", dir=destination.parent)
    try:
        with os.fdopen(fd, "wb") as output:
            source = subprocess.Popen(
                ["docker", "exec", container, "tar", "-C",
                 "/var/lib/red-letter/credentials", "-cf", "-", "database", "models"],
                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            )
            try:
                encrypted = subprocess.run(
                    ["age", "-r", recipient], stdin=source.stdout, stdout=output,
                    stderr=subprocess.DEVNULL, check=False,
                )
            finally:
                source.stdout.close()
            if source.wait() or encrypted.returncode:
                raise RuntimeError("Credential backup failed")
            output.flush()
            os.fsync(output.fileno())
        # Link without replacing an existing backup.
        os.link(temporary, destination)
    finally:
        Path(temporary).unlink(missing_ok=True)


def restore(bundle, identity, destination):
    if destination.exists():
        raise ValueError("Restore destination must not exist")
    staging = Path(tempfile.mkdtemp(prefix=".credential-restore-", dir=destination.parent))
    process = None
    try:
        process = subprocess.Popen(
            ["age", "-d", "-i", str(identity), str(bundle)],
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
        )
        with tarfile.open(fileobj=process.stdout, mode="r|") as archive:
            seen = set()
            for member in archive:
                name = member.name.removeprefix("./")
                if member.isdir() and name in ("database", "models"):
                    continue
                if (not member.isfile() or not (MODEL.fullmatch(name) or DATABASE.fullmatch(name))
                        or name in seen or member.size > 4096):
                    raise ValueError("Unexpected credential archive entry")
                seen.add(name)
                target = staging / name
                target.parent.mkdir(mode=0o700, exist_ok=True)
                fd = os.open(target, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
                with os.fdopen(fd, "wb") as output, archive.extractfile(member) as source:
                    shutil.copyfileobj(source, output)
                    output.flush()
                    os.fsync(output.fileno())
        process.stdout.close()
        if process.wait():
            raise RuntimeError("Credential decryption failed")
        if not seen:
            raise ValueError("Empty credential archive")
        os.rename(staging, destination)
    finally:
        if process is not None and process.poll() is None:
            process.kill()
            process.wait()
        if staging.exists():
            shutil.rmtree(staging)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    create = sub.add_parser("backup")
    create.add_argument("--container", required=True)
    create.add_argument("--recipient", required=True, help="age public recipient")
    create.add_argument("--output", required=True, type=Path)
    recover = sub.add_parser("restore")
    recover.add_argument("--bundle", required=True, type=Path)
    recover.add_argument("--identity", required=True, type=Path, help="Owner-controlled age identity file")
    recover.add_argument("--output", required=True, type=Path, help="New private directory")
    args = parser.parse_args()
    if os.geteuid() != 0:
        parser.error("Run as root on the trusted host")
    try:
        if args.action == "backup":
            backup(args.container, args.recipient, args.output)
        else:
            restore(args.bundle, args.identity, args.output)
    except (OSError, ValueError, RuntimeError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(1, "Credential operation failed. Check paths, permissions and age availability.\n")
    print("Credential operation completed.")


if __name__ == "__main__":
    main()
