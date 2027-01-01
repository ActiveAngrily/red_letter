#!/usr/bin/env python3
"""Versioned, owner-SSH-only interface to the Red Letter administration API."""
import json
import os
import re
import shutil
import subprocess
import sys
import uuid
from pathlib import Path

MAX_REQUEST = 64 * 1024
MAX_RESPONSE = 4 * 1024 * 1024
RELEASE_DIR = Path("/home/redletter/.red-letter")
CONTAINER = "red-letter-prod-production-1"

# The backend performs its own permission and value validation. Keep the
# transport narrow as well, especially for SQL, tokens and credential values.
ACTIONS = {
    "whoami": set(), "overview": set(), "feeds": set(), "settings": set(),
    "tables": set(), "table": {"table", "search", "offset", "limit"},
    "analytics_status": {"hours"}, "analytics_trace": {"id"},
    "edition_explain": {"slot"}, "job_explain": {"id"},
    "operation": {"id"}, "credential_history": {"key"}, "credential_rollback": {"key", "version"},
    "feed_test": {"id"}, "feed_due": {"id"},
    "feed_save": {"id", "entry", "enabled"}, "feed_create": {"id", "entry", "enabled"},
    "feed_enable": {"id"}, "feed_disable": {"id"}, "feed_reset": {"id"},
    "setting_set": {"key", "value", "origin"}, "setting_reset": {"key"},
    "openrouter_configure": {"key"}, "openrouter_verify": set(),
    "gemini_configure": {"key"}, "gemini_verify": set(),
    "retry_job": {"id"}, "stage_now": set(), "publish_due": set(),
}
SECRET_ACTIONS = {"openrouter_configure", "gemini_configure", "setting_set", "credential_rollback"}


def command_result(command):
    try:
        result = subprocess.run(command, capture_output=True, text=True, timeout=5, check=False)
        return result.stdout.strip()[:300] if result.returncode == 0 else None
    except (OSError, subprocess.TimeoutExpired):
        return None


def host_status():
    try:
        release = (RELEASE_DIR / "current-release").read_text(encoding="utf-8").strip()
        release = release if re.fullmatch(r"[0-9a-f]{40}", release) else None
    except OSError:
        release = None
    try:
        disk = shutil.disk_usage(RELEASE_DIR)
        disk_info = {"totalBytes": disk.total, "freeBytes": disk.free}
    except OSError:
        disk_info = None
    return {
        "release": release,
        "container": command_result(["docker", "inspect", "--format",
            "{{.Image}} {{.State.Status}} {{if .State.Health}}{{.State.Health.Status}}{{end}}", CONTAINER]),
        "releaseTimer": command_result(["systemctl", "show", "red-letter-release-poll.timer",
            "--property=ActiveState", "--value"]),
        "loadAverage": list(os.getloadavg()) if hasattr(os, "getloadavg") else None,
        "disk": disk_info,
    }


def dispatch(action, params):
    if action == "ping" and params == {}:
        return {"protocol": 1}
    if action == "host_status" and params == {}:
        return host_status()
    if action not in ACTIONS or not isinstance(params, dict) or not set(params) <= ACTIONS[action]:
        raise ValueError("Unsupported action or fields")
    if action == "setting_set" and re.search(r"(?:_KEY|_PASSWORD|_TOKEN)$", str(params.get("key", ""))):
        raise ValueError("Use the credential rotation command")
    request = json.dumps({"action": action, **params}, ensure_ascii=False)
    try:
        result = subprocess.run(["redletter-admin", "--json"], input=request, text=True,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=200, check=False)
    except (OSError, subprocess.TimeoutExpired):
        raise ValueError("Administration service unavailable or timed out") from None
    if result.returncode or len(result.stdout.encode()) > MAX_RESPONSE:
        # Provider and setting requests may contain credentials. Never relay their output on failure.
        if action in SECRET_ACTIONS:
            raise ValueError("Credential or setting update failed. Check the configured destination and retry.")
        message = "Administration request failed"
        if result.stderr:
            line = result.stderr.splitlines()[-1]
            if line.startswith("Red Letter admin: "):
                message = "".join(c for c in line.removeprefix("Red Letter admin: ") if c.isprintable())[:300]
        raise ValueError(message)
    try:
        return json.loads(result.stdout)
    except ValueError:
        raise ValueError("Invalid administration response") from None


def main():
    request_id = None
    try:
        raw = sys.stdin.buffer.read(MAX_REQUEST + 1)
        if len(raw) > MAX_REQUEST:
            raise ValueError("Request exceeds the size limit")
        request = json.loads(raw)
        if not isinstance(request, dict) or set(request) != {"version", "requestId", "action", "params"}:
            raise ValueError("Invalid request envelope")
        request_id = str(uuid.UUID(request["requestId"]))
        if request["version"] != 1 or not isinstance(request["action"], str):
            raise ValueError("Unsupported protocol version")
        data = dispatch(request["action"], request["params"])
        response = {"version": 1, "requestId": request_id, "ok": True, "data": data}
    except (ValueError, TypeError, KeyError, AttributeError) as error:
        response = {"version": 1, "requestId": request_id, "ok": False, "error": str(error)[:300]}
    print(json.dumps(response, ensure_ascii=False))


if __name__ == "__main__":
    main()
