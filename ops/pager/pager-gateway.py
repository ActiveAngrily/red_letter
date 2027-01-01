#!/usr/bin/env python3
"""Versioned, owner-SSH-only interface to the Red Letter administration API."""
import datetime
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
    "analytics_status": {"hours"}, "analytics_dump": {"hours"}, "analytics_trace": {"id"},
    "edition_explain": {"slot"}, "job_explain": {"id"},
    "operation": {"id"}, "credential_history": {"key"}, "credential_rollback": {"key", "version"},
    "feed_test": {"id"}, "feed_due": {"id"},
    "feed_save": {"id", "entry", "enabled"}, "feed_create": {"id", "entry", "enabled"},
    "feed_enable": {"id"}, "feed_disable": {"id"}, "feed_reset": {"id"},
    "setting_set": {"key", "value", "origin"}, "setting_reset": {"key"},
    "gemini_configure": {"key"}, "gemini_verify": set(),
    "retry_job": {"id"}, "stage_now": set(), "publish_due": set(),
}
SECRET_ACTIONS = {"gemini_configure", "gemini_verify", "setting_set", "setting_reset", "credential_rollback"}


def command_result(command):
    try:
        result = subprocess.run(command, capture_output=True, text=True, timeout=5, check=False)
        return result.stdout.strip()[:300] if result.returncode == 0 else None
    except (OSError, subprocess.TimeoutExpired):
        return None


BACKUP_DIR = Path("/var/backups/red-letter")
BACKUP_PARTS = ("database.dump.age", "media.tar.age", "credentials.tar.age", "environment.age")
MEMINFO = Path("/proc/meminfo")


def host_memory():
    fields = {"MemTotal": "totalBytes", "MemAvailable": "availableBytes",
              "SwapTotal": "swapTotalBytes", "SwapFree": "swapFreeBytes"}
    try:
        result = {}
        for line in MEMINFO.read_text(encoding="ascii").splitlines():
            key, _, value = line.partition(":")
            if key in fields:
                amount, unit = value.split()
                if unit != "kB" or not amount.isdigit():
                    return None
                result[fields[key]] = int(amount) * 1024
        return result if len(result) == len(fields) else None
    except (OSError, ValueError):
        return None


def container_runtime():
    result = command_result(["docker", "inspect", "--format",
        "{{.RestartCount}} {{.State.OOMKilled}} {{.State.ExitCode}} {{.State.StartedAt}}", CONTAINER])
    try:
        restarts, oom, exit_code, started = (result or "").split()
        stamp = re.fullmatch(r"(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})(?:\.\d{1,9})?Z", started)
        if oom not in ("true", "false") or stamp is None:
            return None
        return {"restartCount": int(restarts), "oomKilled": oom == "true", "exitCode": int(exit_code),
                "startedAt": datetime.datetime.fromisoformat(stamp[1] + "+00:00").isoformat()}
    except ValueError:
        return None


def backup_status():
    now = datetime.datetime.now(datetime.timezone.utc)
    completed = []
    try:
        for entry in BACKUP_DIR.iterdir():
            if not re.fullmatch(r"[0-9]{8}T[0-9]{6}Z-[a-f0-9]{8}", entry.name) or entry.is_symlink():
                continue
            try:
                manifest = entry / "manifest.json"
                if manifest.is_symlink() or manifest.stat().st_size > 8192:
                    continue
                data = json.loads(manifest.read_text(encoding="utf-8"))
                created = datetime.datetime.fromisoformat(data["created"])
                if (data["format"] != 1 or not re.fullmatch(r"[a-f0-9]{40}", data["commit"])
                        or created.tzinfo is None or created > now
                        or set(data["files"]) != set(BACKUP_PARTS)
                        or not all(re.fullmatch(r"[a-f0-9]{64}", value) for value in data["files"].values())
                        or not all((entry / part).is_file() and not (entry / part).is_symlink()
                                   and (entry / part).stat().st_size > 0 for part in BACKUP_PARTS)):
                    continue
                completed.append((created, data["commit"]))
            except (OSError, TypeError, ValueError, KeyError):
                continue
    except OSError:
        return {"completeManifests": None, "latestAgeSeconds": None}
    if not completed:
        return {"completeManifests": 0, "latestAgeSeconds": None}
    created, commit = max(completed)
    return {"completeManifests": len(completed), "latestAgeSeconds": int((now-created).total_seconds()),
            "latestCreatedAt": created.isoformat(), "latestRelease": commit}


def release_events():
    path = RELEASE_DIR / "release-state" / "history.jsonl"
    try:
        with path.open("rb") as stream:
            stream.seek(max(0, path.stat().st_size - 65536))
            lines = stream.read(65536).splitlines()
    except OSError:
        return []
    observed = []
    for line in lines[-150:]:
        try:
            item = json.loads(line)
            kind = item.get("event", "")
            if kind not in ("activated", "activation_failed", "quarantined", "schema_review_required",
                            "switching", "rolled_back", "rollback_failed", "cleanup_deferred"):
                continue
            stamp = datetime.datetime.fromisoformat(item["time"])
            commit = item.get("commit")
            observed.append({"event": kind, "time": stamp.isoformat(),
                "commit": commit if isinstance(commit, str) and re.fullmatch(r"[a-f0-9]{40}", commit) else None})
        except (ValueError, TypeError, KeyError, AttributeError):
            continue
    return observed[-30:]


def partial_diagnostics(hours):
    return {"schemaVersion": 1, "windowHours": hours,
            "generatedAt": datetime.datetime.now(datetime.timezone.utc).isoformat(),
            "complete": False, "issues": ["database_report_unavailable"], "database": None,
            "server": host_status()}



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
        "containerRuntime": container_runtime(),
        "releaseTimer": command_result(["systemctl", "show", "red-letter-release-poll.timer",
            "--property=ActiveState", "--value"]),
        "services": {unit: command_result(["systemctl", "show", "red-letter-" + unit,
            "--property=ActiveState" if unit.endswith(".timer") else "--property=Result", "--value"])
            for unit in ("release-poll.service", "backup.timer", "backup.service", "watchdog.timer", "watchdog.service")},
        "backup": backup_status(),
        "releaseEvents": release_events(),
        "ingressStatus": command_result(["curl", "--noproxy", "*", "--silent", "--output", "/dev/null",
            "--max-time", "4", "--write-out", "%{http_code}", "--resolve",
            "redletter.page:443:127.0.0.1", "https://redletter.page/about"]),
        "lastBackupRun": command_result(["systemctl", "show", "red-letter-backup.service",
            "--property=ExecMainExitTimestamp", "--value"]),
        "loadAverage": list(os.getloadavg()) if hasattr(os, "getloadavg") else None,
        "memory": host_memory(),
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
    if action == "analytics_dump":
        hours = params.get("hours", 168)
        if type(hours) is not int or not 1 <= hours <= 720:
            raise ValueError("Diagnostic window must be between 1 and 720 hours")
    request = json.dumps({"action": action, **params}, ensure_ascii=False)
    try:
        result = subprocess.run(["redletter-admin", "--json"], input=request, text=True,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=30 if action == "analytics_dump" else 200, check=False)
    except (OSError, subprocess.TimeoutExpired):
        if action == "analytics_dump":
            return partial_diagnostics(hours)
        raise ValueError("Administration service unavailable or timed out") from None
    if result.returncode or len(result.stdout.encode()) > MAX_RESPONSE:
        if action == "analytics_dump":
            return partial_diagnostics(hours)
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
        data = json.loads(result.stdout)
        if action == "analytics_dump":
            if not isinstance(data, dict) or data.get("schemaVersion") != 1:
                return partial_diagnostics(hours)
            data["server"] = host_status()
        return data
    except ValueError:
        if action == "analytics_dump":
            return partial_diagnostics(hours)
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
