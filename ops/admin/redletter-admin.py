#!/usr/bin/python3
"""Red Letter SSH administration console. The backend owns validation and writes."""
import argparse
import curses
import getpass
import json
import os
import shutil
import subprocess
import sys
import textwrap
import time

CONTAINER = "red-letter-prod-production-1"
TABS = [
    "Overview",
    "Feeds",
    "Settings",
    "Models",
    "Newsroom",
    "Editions",
    "Images",
    "Database",
    "History",
    "System",
    "Access",
]
TABLE_GROUPS = {
    "Newsroom": [
        "discovery_clusters",
        "newsroom_assignments",
        "newsroom_assignment_versions",
        "newsroom_jobs",
        "newsroom_drafts",
        "newsroom_reviews",
        "newsroom_assignment_sources",
        "source_snapshots",
        "source_retrieval_observations",
        "newsroom_events",
        "newsroom_model_calls",
    ],
    "Editions": [
        "newsroom_edition_plans",
        "staged_editions",
        "editions",
        "articles",
        "article_revisions",
    ],
    "Images": ["source_snapshot_images", "media_assets", "article_revision_evidence"],
    "History": ["admin_audit"],
}
FEED_FLAGS = [
    "embedding_allowed",
    "synthesis_allowed",
    "public_reuse",
    "primary_source",
    "feed_brief_allowed",
    "feed_brief_fallback_allowed",
    "body_retrieval_allowed",
    "body_model_allowed",
    "article_evidence_allowed",
    "image_storage_allowed",
    "image_publication_allowed",
    "image_storage_requires_item_grant",
    "image_publication_requires_item_grant",
]


def clean(value):
    return "".join(c if c.isprintable() else " " for c in str(value))


def compact(value):
    return clean(
        value
        if isinstance(value, str)
        else json.dumps(value, ensure_ascii=False, separators=(",", ":"))
    )


def backend(request, token=None, restricted=False):
    # The caller cannot select the container, command or database connection.
    actor = os.environ.get("SUDO_USER") or getpass.getuser()
    payload = dict(request)
    if token:
        payload["token"] = token
    command = [
        "/usr/bin/docker",
        "exec",
        "-i",
        "-e",
        "RED_LETTER_ADMIN_ACTOR=" + actor,
        "-e",
        "RED_LETTER_ADMIN_REQUIRE_TOKEN=" + ("1" if restricted else "0"),
        CONTAINER,
        "/usr/local/bin/red-letter-admin-entry",
    ]
    result = subprocess.run(
        command, input=json.dumps(payload), text=True, capture_output=True, timeout=180
    )
    if result.returncode:
        raise RuntimeError(
            "The production administration service is unavailable. Check the System tab or deployment status."
        )
    response = json.loads(result.stdout)
    if not response.get("ok"):
        raise RuntimeError(response.get("error", "Request failed"))
    return response["data"]


def row_summary(row):
    if not isinstance(row, dict):
        return compact(row)
    keys = [
        "id",
        "key",
        "assignment_id",
        "source_id",
        "headline",
        "status",
        "state",
        "decision",
        "role",
        "event",
        "action",
        "target",
        "label",
        "created_at",
        "updated_at",
        "slot",
        "scheduled_at",
        "outcome",
    ]
    values = [compact(row[k]) for k in keys if k in row and row[k] is not None]
    return "  ·  ".join(values) if values else compact(row)


def field_summary(entry):
    health = entry.get("health") or {}
    evidence = (
        "full+rss" if entry.get("feed_brief_fallback_allowed") else "full"
    ) if all(entry.get(key) for key in (
        "body_retrieval_allowed", "body_model_allowed", "article_evidence_allowed"
    )) else "brief" if entry.get("feed_brief_allowed") else "discovery"
    rights = [
        evidence,
        "approved" if entry.get("permission_basis") == "owner_confirmed" else "",
        "img" if entry.get("image_publication_allowed") else "",
    ]
    return "{:<26} {:<9} {:<5} {}".format(
        entry.get("id", ""),
        health.get("state", "new") if entry.get("enabled") else "disabled",
        str(entry.get("poll_minutes", 20)) + "m",
        "/".join(x for x in rights if x) or "discovery",
    )


class Console:
    def __init__(self, screen, token, restricted):
        self.screen = screen
        self.token = token
        self.restricted = restricted
        self.tab = 0
        self.index = 0
        self.scroll = 0
        self.offset = 0
        self.search = ""
        self.rows = []
        self.status = ""
        self.table = None
        self.more = False
        self.details = None
        self.detail_scroll = 0
        self.last_refresh = 0
        self.identity = self.request("whoami")
        self.role = self.identity["role"]
        self.colors = 0
        curses.curs_set(0)
        screen.keypad(True)
        screen.timeout(1000)
        if curses.has_colors():
            curses.start_color()
            curses.use_default_colors()
            for i, fg, bg in [
                (1, curses.COLOR_WHITE, curses.COLOR_RED),
                (2, curses.COLOR_CYAN, -1),
                (3, curses.COLOR_GREEN, -1),
                (4, curses.COLOR_YELLOW, -1),
                (5, curses.COLOR_WHITE, curses.COLOR_BLUE),
                (6, curses.COLOR_RED, -1),
            ]:
                curses.init_pair(i, fg, bg)
            self.colors = 1
        self.load()

    def color(self, number):
        return curses.color_pair(number) if self.colors else 0

    def request(self, action, **kwargs):
        return backend({"action": action, **kwargs}, self.token, self.restricted)

    def put(self, y, x, value, attr=0, width=None):
        h, w = self.screen.getmaxyx()
        if y < 0 or y >= h or x >= w:
            return
        try:
            self.screen.addnstr(
                y, x, clean(value), max(0, min(w - x - 1, width or w)), attr
            )
        except curses.error:
            pass

    def busy(self, text="Loading…"):
        h, _ = self.screen.getmaxyx()
        self.screen.move(h - 1, 0)
        self.screen.clrtoeol()
        self.put(h - 1, 1, text, self.color(4))
        self.screen.refresh()

    def load(self, keep=True):
        self.busy()
        try:
            name = TABS[self.tab]
            if name == "Overview":
                data = self.request("overview")
                self.rows = [
                    {"label": "Newsroom mode", "value": data["mode"]},
                    *({"label": k, "value": v} for k, v in data["counts"].items()),
                    *(
                        {"label": "Feeds " + k, "value": v}
                        for k, v in data["feeds"].items()
                    ),
                    {"label": "Assignment versions", "value": data["versions"]},
                    {"label": "Jobs", "value": data["jobs"]},
                    {"label": "Reviews", "value": data["reviews"]},
                    {"label": "Edition plans", "value": data["editions"]},
                ]
            elif name == "Feeds":
                self.rows = self.request("feeds")
            elif name in ("Settings", "Models"):
                data = self.request("settings")
                self.rows = [
                    r
                    for r in data
                    if (r["group"] in ("Models", "Prompts")) == (name == "Models")
                ]
            elif name == "Access":
                self.rows = self.request("tokens")
            elif name == "System":
                self.rows = self.system_rows()
            else:
                tables = TABLE_GROUPS.get(name) or self.request("tables")
                if self.table not in tables:
                    self.table = tables[0]
                data = self.request(
                    "table",
                    table=self.table,
                    search=self.search,
                    offset=self.offset,
                    limit=20,
                )
                self.rows, self.more = data["rows"], data["more"]
            if (
                name in ("Overview", "Feeds", "Settings", "Models", "System", "Access")
                and self.search
            ):
                query = self.search.casefold()
                self.rows = [r for r in self.rows if query in compact(r).casefold()]
            self.last_refresh = time.monotonic()
            self.index = min(self.index if keep else 0, max(0, len(self.rows) - 1))
            self.scroll = min(self.scroll, self.index)
        except Exception as error:
            self.rows = []
            self.status = str(error)

    def system_rows(self):
        disk = shutil.disk_usage("/")
        rows = [
            {
                "label": "Disk",
                "value": f"{disk.used // 2**20:,} MiB used / {disk.total // 2**20:,} MiB",
            },
            {"label": "Load average", "value": list(os.getloadavg())},
            {"label": "CPU count", "value": os.cpu_count()},
        ]
        try:
            with open("/proc/meminfo", encoding="utf-8") as f:
                rows.append(
                    {"label": "Memory", "value": "\n".join(f.read().splitlines()[:6])}
                )
        except OSError:
            pass
        if not self.restricted:
            for label, command in [
                (
                    "Container",
                    [
                        "/usr/bin/docker",
                        "ps",
                        "--filter",
                        "name=" + CONTAINER,
                        "--format",
                        "{{.Names}} {{.Status}}",
                    ],
                ),
                (
                    "Container usage",
                    [
                        "/usr/bin/docker",
                        "stats",
                        "--no-stream",
                        "--format",
                        "{{.CPUPerc}} CPU | {{.MemUsage}} memory",
                        CONTAINER,
                    ],
                ),
                (
                    "Recent application logs",
                    ["/usr/bin/docker", "logs", "--tail", "100", CONTAINER],
                ),
            ]:
                result = subprocess.run(
                    command, capture_output=True, text=True, timeout=12
                )
                rows.append(
                    {"label": label, "value": (result.stdout + result.stderr)[-24000:]}
                )
        return rows

    def summary(self, row):
        name = TABS[self.tab]
        if name == "Feeds":
            return field_summary(row)
        if name in ("Settings", "Models"):
            return f"{row['group']:<13} {row['key'].removeprefix('RED_LETTER_'):<36} {compact(row.get('value'))}  [{row.get('origin')}]"
        if name in ("Overview", "System"):
            return f"{row['label']:<26} {compact(row['value'])}"
        return row_summary(row)

    def render(self):
        s = self.screen
        h, w = s.getmaxyx()
        s.erase()
        if h < 14 or w < 52:
            self.put(1, 1, "Red Letter · Enlarge terminal to at least 52 × 14")
            s.refresh()
            return
        self.put(0, 0, " " * w, self.color(1))
        self.put(0, 2, "RED LETTER  /  ADMINISTRATION", self.color(1) | curses.A_BOLD)
        self.put(
            0, max(2, w - 30), "PRODUCTION  /  " + self.role.upper(), self.color(1)
        )
        nav_width = 19
        for i, name in enumerate(TABS):
            self.put(
                i + 3,
                1,
                f"{'›' if i == self.tab else ' '} {i+1 if i<9 else ' '}. {name}",
                (self.color(5) | curses.A_BOLD) if i == self.tab else self.color(2),
                nav_width - 2,
            )
        for y in range(2, h - 3):
            self.put(y, nav_width, "│", self.color(2))
        x = nav_width + 2
        title = TABS[self.tab] + (
            "  /  " + self.table
            if self.table and TABS[self.tab] in (*TABLE_GROUPS, "Database")
            else ""
        )
        self.put(2, x, title, self.color(2) | curses.A_BOLD)
        self.put(
            3,
            x,
            f"{len(self.rows)} rows  •  Page {self.offset//20+1}  •  Search: {self.search or 'all'}",
            curses.A_DIM,
        )
        if self.details is not None:
            self.put(
                4,
                x,
                "DETAIL  |  Esc back · ↑↓ scroll · e edit · f toggle",
                self.color(4),
            )
            lines = []
            raw = (
                json.dumps(self.details, ensure_ascii=False, indent=2)
                if not isinstance(self.details, str)
                else self.details
            )
            for line in raw.splitlines():
                lines.extend(
                    textwrap.wrap(
                        clean(line),
                        width=max(20, w - x - 2),
                        replace_whitespace=False,
                        drop_whitespace=False,
                    )
                    or [""]
                )
            self.detail_scroll = max(
                0, min(self.detail_scroll, max(0, len(lines) - max(1, h - 9)))
            )
            for y, line in enumerate(
                lines[self.detail_scroll : self.detail_scroll + h - 8], 5
            ):
                self.put(y, x, line)
        else:
            visible = max(1, h - 9)
            self.scroll = max(0, min(self.scroll, self.index))
            if self.index >= self.scroll + visible:
                self.scroll = self.index - visible + 1
            for y, i in enumerate(
                range(self.scroll, min(len(self.rows), self.scroll + visible)), 5
            ):
                selected = i == self.index
                row = self.rows[i]
                attr = self.color(5) | curses.A_BOLD if selected else 0
                if not selected and TABS[self.tab] == "Feeds":
                    state = (row.get("health") or {}).get("state")
                    attr = self.color(
                        3 if state == "ok" else 6 if state == "error" else 4
                    )
                self.put(y, x, ("> " if selected else "  ") + self.summary(row), attr)
            if not self.rows:
                self.put(6, x, "No matching records.", curses.A_DIM)
        self.put(
            h - 3,
            1,
            self.status
            or "Tab switch view  •  ↑↓ select  •  Enter inspect  •  / search  •  r refresh",
            self.color(4),
        )
        help_text = {
            "Feeds": "n add  e edit  b approve publisher  f toggle  t test  p poll  a poll all  x reset",
            "Settings": "e edit   n custom   x reset to default",
            "Models": "g rotate Gemini  V verify Gemini  o rotate OpenRouter  v verify OpenRouter  e edit  x unset",
            "Access": "n issue token   x revoke",
            "History": "x restore selected change",
            "Newsroom": "g choose table   j retry error job",
            "Editions": "g choose table   a stage current edition   p publish due",
            "Database": "g choose table   s SQL query   PgUp/PgDn pages",
        }
        self.put(
            h - 2,
            1,
            help_text.get(
                TABS[self.tab], "g choose table   PgUp/PgDn pages   Enter inspect"
            ),
            self.color(2),
        )
        self.put(
            h - 1, 1, "Q quit   Shift-Tab previous   1–9 jump   Esc back", curses.A_DIM
        )
        s.refresh()

    def input(self, label, initial="", secret=False):
        """Single-line editable input; horizontal scroll keeps long JSON values usable."""
        s = self.screen
        value = list(str(initial))
        pos = len(value)
        curses.curs_set(1)
        s.timeout(-1)
        try:
            while True:
                h, w = s.getmaxyx()
                for y in (h - 3, h - 2, h - 1):
                    s.move(y, 0)
                    s.clrtoeol()
                self.put(h - 3, 1, label, self.color(4) | curses.A_BOLD)
                shown = "*" * len(value) if secret else "".join(value)
                start = max(0, pos - (w - 5))
                self.put(h - 2, 1, shown[start:])
                self.put(
                    h - 1, 1, "Enter confirm · Esc cancel · Ctrl-U clear · Home/End"
                )
                s.move(h - 2, min(w - 2, 1 + pos - start))
                s.refresh()
                key = s.get_wch()
                if key in ("\n", "\r", curses.KEY_ENTER):
                    return "".join(value)
                if key == "\x1b":
                    return None
                if key == "\x15":
                    value = []
                    pos = 0
                elif key in (curses.KEY_BACKSPACE, "\x7f", "\b") and pos > 0:
                    pos -= 1
                    value.pop(pos)
                elif key == curses.KEY_DC and pos < len(value):
                    value.pop(pos)
                elif key == curses.KEY_LEFT:
                    pos = max(0, pos - 1)
                elif key == curses.KEY_RIGHT:
                    pos = min(len(value), pos + 1)
                elif key == curses.KEY_HOME:
                    pos = 0
                elif key == curses.KEY_END:
                    pos = len(value)
                elif isinstance(key, str) and key.isprintable():
                    value.insert(pos, key)
                    pos += 1
        finally:
            curses.curs_set(0)
            s.timeout(1000)

    def confirm(self, message):
        return (self.input(message + " — type yes") or "").lower() == "yes"

    def chosen(self):
        if not self.rows:
            raise RuntimeError("No row selected")
        return self.rows[self.index]

    def result(self, data):
        self.details = data
        self.detail_scroll = 0

    def edit_setting(self):
        row = self.chosen()
        key = row["key"]
        kind = row["type"]
        if kind == "secret":
            if key in ("RED_LETTER_OPENROUTER_KEY", "RED_LETTER_GEMINI_KEY"):
                self.status = "Use o for OpenRouter or g for Gemini to verify and replace the key."
                return
            val = self.input("New credential for " + key, secret=True)
            if val is None:
                return
            origin = self.input("Expected HTTPS origin for " + key + " (e.g. https://api.example.com)")
            if origin is None:
                return
        elif kind in ("text", "url", "choice"):
            val = self.input(
                row["description"]
                + (" " + str(row.get("options")) if kind == "choice" else ""),
                row.get("value") or "",
            )
        else:
            raw = self.input(
                row["description"] + " (JSON)", json.dumps(row.get("value"))
            )
            val = None if raw is None else json.loads(raw)
        if val is not None and self.confirm("Save " + key):
            self.request("setting_set", key=key, value=val, **({"origin": origin} if kind == "secret" else {}))
            self.status = (
                "Saved. Workers refresh live configuration within five seconds."
            )
            self.details = None
            self.load()

    def edit_feed(self):
        row = self.chosen()
        entry = {
            k: v for k, v in row.items() if k not in ("health", "override", "enabled")
        }
        self.result(
            {"source": row["id"], "editable fields": entry, "policy flags": FEED_FLAGS}
        )
        self.render()
        field = self.input(
            "Field to edit or add (e.g. poll_minutes, article_hosts, body_model_allowed)"
        )
        if not field or field == "id":
            return
        existing = entry.get(field)
        if field in FEED_FLAGS and existing is None:
            existing = field == "embedding_allowed"
        raw = self.input(
            "New JSON value for " + field + " (null removes optional field)",
            json.dumps(existing, ensure_ascii=False),
        )
        if raw is None:
            return
        value = json.loads(raw)
        if value is None:
            entry.pop(field, None)
        else:
            entry[field] = value
        if self.confirm("Save policy for " + row["id"]):
            self.request("feed_save", id=row["id"], entry=entry, enabled=row["enabled"])
            self.status = "Feed policy saved"
            self.details = None
            self.load()

    def add_feed(self):
        entry = {}
        for key, label in [
            ("id", "Unique source ID"),
            ("publisher", "Publisher name"),
            (
                "section",
                "Section: world, india, politics, business, tech, sports, culture",
            ),
            ("url", "HTTPS RSS or Atom feed URL"),
        ]:
            value = self.input(label)
            if not value:
                return
            entry[key] = value
        entry.update(
            {
                "poll_minutes": 60,
                "min_poll_minutes": 60,
                "embedding_allowed": True,
                "body_retrieval_allowed": False,
                "body_model_allowed": False,
                "article_evidence_allowed": False,
                "image_storage_allowed": False,
                "image_publication_allowed": False,
                "public_reuse": False,
                "synthesis_allowed": False,
            }
        )
        if self.confirm("Add discovery feed " + entry["id"]):
            self.request("feed_create", id=entry["id"], entry=entry, enabled=True)
            self.status = "Feed added"
            self.load()

    def approve_feed(self):
        row = self.chosen()
        if row.get("independence_group") == "aggregator":
            raise RuntimeError("Add the original publisher as its own feed to approve article evidence.")
        entry = {
            k: v for k, v in row.items() if k not in ("health", "override", "enabled")
        }
        raw = self.input(
            "Cleared article hosts (exact HTTPS hostnames as a JSON array)",
            json.dumps(entry.get("article_hosts", [])),
        )
        if raw is None:
            return
        hosts = json.loads(raw)
        if not isinstance(hosts, list) or not hosts:
            raise RuntimeError("At least one exact article host is required.")
        raw = self.input(
            "Cleared image hosts (JSON array, include existing per-item hosts)",
            json.dumps(entry.get("image_hosts") or hosts),
        )
        if raw is None:
            return
        images = json.loads(raw)
        if not isinstance(images, list):
            raise RuntimeError("Image hosts must be a JSON array.")
        fallback = bool(entry.get("feed_brief_allowed") or entry.get("feed_brief_fallback_allowed"))
        entry.update({
            "article_hosts": hosts,
            "image_hosts": images,
            "embedding_allowed": True,
            "synthesis_allowed": True,
            "public_reuse": True,
            "body_retrieval_allowed": True,
            "body_model_allowed": True,
            "article_evidence_allowed": True,
            "feed_brief_allowed": False,
            "feed_brief_fallback_allowed": fallback and not entry.get("primary_source", False),
            "image_storage_allowed": bool(images),
            "image_publication_allowed": bool(images),
            "permission_basis": "owner_confirmed",
            "permission_note": "Publisher permissions confirmed in the newsroom console.",
        })
        if self.confirm("Record the confirmed publisher permissions for " + row["id"]):
            self.request("feed_save", id=row["id"], entry=entry, enabled=row["enabled"])
            self.status = "Approved full-page evidence and configured image hosts."
            self.details = None
            self.load()

    def choose_table(self):
        tables = TABLE_GROUPS.get(TABS[self.tab]) or self.request("tables")
        self.result({str(i + 1): t for i, t in enumerate(tables)})
        self.render()
        value = self.input("Choose table number or exact table name", self.table or "")
        if value:
            if value.isdigit() and 1 <= int(value) <= len(tables):
                value = tables[int(value) - 1]
            if value not in tables:
                raise RuntimeError("Unknown table")
            self.table = value
            self.offset = 0
            self.index = 0
            self.search = ""
            self.details = None
            self.load(False)

    def handle(self, key):
        name = TABS[self.tab]
        if key in ("q", "Q"):
            return False
        if key == "\x1b":
            self.details = None
            return True
        if key in ("\t", curses.KEY_BTAB) or (
            isinstance(key, str) and key in "123456789" and key
        ):
            self.tab = (
                (
                    int(key) - 1
                    if key in "123456789"
                    else (self.tab + (-1 if key == curses.KEY_BTAB else 1)) % len(TABS)
                )
                if isinstance(key, str)
                else (self.tab - 1) % len(TABS)
            )
            self.index = self.scroll = self.offset = 0
            self.search = ""
            self.table = None
            self.details = None
            self.status = ""
            self.load(False)
            return True
        if key in (curses.KEY_UP, curses.KEY_DOWN):
            change = -1 if key == curses.KEY_UP else 1
            if self.details is not None:
                self.detail_scroll = max(0, self.detail_scroll + change)
            else:
                self.index = max(0, min(len(self.rows) - 1, self.index + change))
        elif key in (curses.KEY_NPAGE, curses.KEY_PPAGE):
            delta = 1 if key == curses.KEY_NPAGE else -1
            if self.details is not None:
                self.detail_scroll = max(0, self.detail_scroll + delta * 10)
            elif name in (*TABLE_GROUPS, "Database"):
                if delta < 0 or self.more:
                    self.offset = max(0, self.offset + delta * 20)
                    self.index = self.scroll = 0
                    self.load(False)
            else:
                self.index = max(0, min(len(self.rows) - 1, self.index + delta * 10))
        elif key in ("\n", "\r", curses.KEY_ENTER):
            self.result(self.chosen())
        elif key == "/":
            value = self.input("Filter rows", self.search)
            if value is not None:
                self.search = value
                self.index = self.offset = self.scroll = 0
                self.details = None
                self.load(False)
        elif key == "r":
            self.details = None
            self.load()
            self.status = "Refreshed"
        elif key == "g" and name in (*TABLE_GROUPS, "Database"):
            self.choose_table()
        elif key == "s" and name == "Database":
            query = self.input(
                "Read-only SQL (SELECT / WITH)", "SELECT count(*) FROM feed_reports"
            )
            if query:
                self.result(self.request("sql", query=query))
        elif key == "o" and name == "Models":
            credential = self.input("OpenRouter API key for free Nemotron", secret=True)
            if credential and self.confirm("Verify and replace the OpenRouter key"):
                self.request("openrouter_configure", key=credential)
                self.details = None
                self.load()
                self.status = "OpenRouter key verified and replaced. Model settings are unchanged."
        elif key == "v" and name == "Models":
            self.busy("Verifying OpenRouter key…")
            self.result(self.request("openrouter_verify"))
        elif key == "g" and name == "Models":
            credential = self.input("Gemini API key from the free project", secret=True)
            if credential and self.confirm("Verify and replace the Gemini key"):
                self.busy("Verifying Gemini key…")
                self.request("gemini_configure", key=credential)
                self.details = None
                self.load()
                self.status = "Gemini key verified and replaced. Model settings are unchanged."
        elif key == "V" and name == "Models":
            self.busy("Verifying Gemini key…")
            self.result(self.request("gemini_verify"))
        elif key == "e" and name in ("Settings", "Models"):
            self.edit_setting()
        elif key == "e" and name == "Feeds":
            self.edit_feed()
        elif key == "b" and name == "Feeds":
            self.approve_feed()
        elif key == "n" and name == "Feeds":
            self.add_feed()
        elif key == "n" and name == "Settings":
            key_name = self.input("Custom parameter name (custom.name)", "custom.")
            if key_name:
                raw = self.input(
                    "Value as JSON (string, boolean, number, object or array)", "null"
                )
                if raw is not None and self.confirm("Save custom parameter"):
                    self.request("setting_set", key=key_name, value=json.loads(raw))
                    self.load()
        elif key == "f" and name == "Feeds":
            row = self.chosen()
            action = "feed_disable" if row["enabled"] else "feed_enable"
            if self.confirm(f"{action.replace('_',' ')} {row['id']}"):
                self.request(action, id=row["id"])
                self.details = None
                self.load()
        elif key == "t" and name == "Feeds":
            self.busy("Fetching test feed…")
            self.result(self.request("feed_test", id=self.chosen()["id"]))
        elif key == "a" and name == "Feeds":
            if self.confirm("Fetch all enabled feeds now"):
                self.busy("Polling all sources…")
                self.result(self.request("poll_all"))
        elif key in ("a", "p") and name == "Editions":
            action = "stage_now" if key == "a" else "publish_due"
            if self.confirm(
                "Stage current edition"
                if key == "a"
                else "Publish verified current edition"
            ):
                self.busy()
                self.result(self.request(action))
        elif key == "p" and name == "Feeds":
            self.request("feed_due", id=self.chosen()["id"])
            self.status = "Scheduled for the next polling scan"
        elif key == "x" and name in (
            "Feeds",
            "Settings",
            "Models",
            "Access",
            "History",
        ):
            row = self.chosen()
            if self.confirm("Reset, revoke or restore selected record"):
                if name == "Feeds":
                    self.request("feed_reset", id=row["id"])
                elif name == "Access":
                    self.request("token_revoke", id=row["id"])
                elif name == "History":
                    self.request("restore", id=row["id"])
                else:
                    self.request("setting_reset", key=row["key"])
                self.details = None
                self.load()
                self.status = "Change recorded in History"
        elif key == "j" and name == "Newsroom" and self.table == "newsroom_jobs":
            if self.confirm("Retry selected held processing job"):
                self.request("retry_job", id=self.chosen()["key"])
                self.details = None
                self.load()
        elif key == "n" and name == "Access":
            label = self.input("Token label")
            if label:
                role = self.input("Role: viewer, editor or administrator", "viewer")
                hours = self.input("Lifetime in hours (1–720)", "24")
                if role and hours and self.confirm("Create expiring access token"):
                    self.result(
                        self.request(
                            "token_create", label=label, role=role, hours=int(hours)
                        )
                    )
                    self.status = "Copy the token now. It is shown only once."
        return True

    def run(self):
        while True:
            self.render()
            try:
                key = self.screen.get_wch()
            except curses.error:
                if (
                    TABS[self.tab] == "Overview"
                    and self.details is None
                    and time.monotonic() - self.last_refresh > 15
                ):
                    self.load()
                continue
            try:
                if not self.handle(key):
                    break
            except (
                RuntimeError,
                ValueError,
                KeyError,
                subprocess.TimeoutExpired,
                OSError,
            ) as error:
                self.status = str(error)


def main():
    parser = argparse.ArgumentParser(description="Red Letter administration over SSH")
    parser.add_argument(
        "--restricted", action="store_true", help="require an expiring role token"
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="read a structured request on stdin and print JSON",
    )
    args = parser.parse_args()
    token = getpass.getpass("Red Letter access token: ") if args.restricted else None
    if args.json:
        print(
            json.dumps(
                backend(json.load(sys.stdin), token, args.restricted),
                ensure_ascii=False,
                indent=2,
            )
        )
    else:
        curses.wrapper(lambda screen: Console(screen, token, args.restricted).run())


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, ValueError, OSError, subprocess.TimeoutExpired) as error:
        print(f"Red Letter admin: {error}", file=sys.stderr)
        sys.exit(1)
