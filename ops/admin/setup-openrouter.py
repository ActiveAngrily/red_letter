#!/usr/bin/env python3
"""Send a privately entered OpenRouter key to the production SSH console."""
import argparse
import base64
import hashlib
import getpass
import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


HOST = "redletter.page"
HOST_FINGERPRINT = "SHA256:sx6yrRywqqrJ4AKYcu1wJTAhq1pYBjo1cFFjuHhmSN0"


def server_key():
    scan = subprocess.run(
        ["ssh-keyscan", "-T", "10", "-t", "ed25519", HOST],
        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, timeout=20,
    )
    for row in scan.stdout.splitlines():
        parts = row.split()
        if len(parts) != 3 or parts[:2] != [HOST, "ssh-ed25519"]:
            continue
        digest = hashlib.sha256(base64.b64decode(parts[2], validate=True)).digest()
        if "SHA256:" + base64.b64encode(digest).decode().rstrip("=") == HOST_FINGERPRINT:
            return row
    raise SystemExit("Server host key did not match the production VM.")


def request(identity, known_hosts, action, **fields):
    result = subprocess.run(
        [
            "ssh",
            "-T",
            "-i", str(identity),
            "-o", "IdentitiesOnly=yes",
            "-o", "ConnectTimeout=15",
            "-o", "StrictHostKeyChecking=yes",
            "-o", "UserKnownHostsFile=" + known_hosts,
            "redletter@" + HOST,
            "redletter-admin", "--json",
        ],
        input=json.dumps({"action": action, **fields}),
        text=True,
        stdout=subprocess.PIPE,
        timeout=90,
    )
    if result.returncode:
        raise SystemExit("SSH administration failed. Check the identity and server address.")
    try:
        response = json.loads(result.stdout)
    except ValueError:
        raise SystemExit("Unexpected response from the administration console.") from None
    if isinstance(response, dict) and "ok" in response and ("data" in response or "error" in response):
        if not response["ok"]:
            raise SystemExit(response.get("error", "Administration request failed."))
        return response["data"]
    return response


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("-i", type=Path, default=ROOT / ".deployment/azure-prod")
    parser.add_argument("--verify", action="store_true", help="check the existing key without replacing it")
    args = parser.parse_args()
    with tempfile.NamedTemporaryFile(mode="w") as known_hosts:
        print(server_key(), file=known_hosts, flush=True)
        configure(args, known_hosts.name)


def configure(args, known_hosts):
    if request(args.i, known_hosts, "whoami").get("role") != "administrator":
        raise SystemExit("An administrator SSH identity is required.")
    if not args.verify:
        if not sys.stdin.isatty():
            raise SystemExit("Run setup from an interactive terminal.")
        key = getpass.getpass("OpenRouter API key (hidden): ")
        if not key.startswith("sk-or-") or len(key) < 32 or any(c.isspace() for c in key):
            raise SystemExit("Invalid key format. Copy the full API key from OpenRouter.")
        profile = request(args.i, known_hosts, "openrouter_configure", key=key)
        del key
        if not profile.get("configured"):
            raise SystemExit("OpenRouter configuration failed.")
        print(f"Replaced the verified {profile['model']} key. Model settings are unchanged.")
    result = request(args.i, known_hosts, "openrouter_verify")
    if not result.get("verified"):
        raise SystemExit("Key verification failed. Check the Models tab.")
    print("OpenRouter accepted the key metadata request.")


if __name__ == "__main__":
    main()
