import json
import os
from pathlib import Path
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "ops/pager"))
from web_diagnostics import (CliFailure, DiagnosticsService, analytics_summary, article_quality,
                             build_report, canonical_slot)

SLOT = "2026-12-29T12:00:00Z"
OLD = "2026-12-29T06:00:00Z"


def fixture():
    return {
        "plans": [
            {"slot": SLOT, "state": "held", "id": "secret-plan-id",
             "detail": {"reason": "missing_eligible_sections",
                        "missingSections": ["tech", "sports", "private-section"],
                        "internal": "secret-text",
                        "capacity": {"requested": 10, "approvedNew": 4, "distinctApproved": 4,
                                     "shortfall": 6, "commissioned": 7,
                                     "desks": [{"section": "world", "approved": 4},
                                               {"section": "tech", "approved": 0},
                                               {"section": "private-section", "approved": 1}]}}},
            {"slot": OLD, "state": "published", "detail": {"capacity": {"requested": 3,
             "approvedNew": 3, "distinctApproved": 3, "shortfall": 0}}}],
        "inventory": [{"edition_slot": SLOT, "status": "held", "stories": 2},
                      {"edition_slot": SLOT, "status": "ready", "stories": 4},
                      {"edition_slot": OLD, "status": "published", "stories": 3},
                      {"edition_slot": SLOT, "status": "private-status", "stories": 999}],
    }


class ReportTests(unittest.TestCase):
    def test_global_analytics_is_bounded_and_sanitized(self):
        raw = {"schemaVersion": 1, "complete": True, "windowHours": 6,
               "timeline": [{"bucket": SLOT, "counts": {"reports": 4, "secret": "private"}}],
               "stages": [{"stage": "writer", "outcome": "failed", "runs": 3},
                          {"stage": "secret-stage", "outcome": "failed", "runs": 1}],
               "feedProblems": [{"source_id": "example-feed", "state": "error", "current_reason": "timeout",
                                 "last_error": "private detail"},
                                {"source_id": "secret with spaces", "state": "error"}],
               "quotas": [{"model": "gemini-3.8-flash", "last_minute": 4, "retry_until": SLOT}],
               "server": {"container": "private-image running healthy", "secret": "private"}}
        result = analytics_summary(raw)
        self.assertEqual(result["timeline"][0]["counts"]["reports"], 4)
        self.assertEqual(result["stages"], [{"stage": "writer", "outcome": "failed", "runs": 3}])
        self.assertEqual(result["feedProblems"][0]["source"], "example-feed")
        self.assertEqual(result["quotas"][0]["retry_until"], SLOT)
        self.assertNotIn("private", json.dumps(result))
        fallback = analytics_summary({"schemaVersion": 1, "complete": False},
                                     {"counts": {"reports": 42, "secret": "private"},
                                      "feeds": {"healthy": 3}, "jobs": {"held": 2}})
        self.assertEqual(fallback["overviewFallback"]["counts"]["reports"], 42)
        self.assertEqual(fallback["overviewFallback"]["jobs"]["held"], 2)
        self.assertNotIn("private", json.dumps(fallback))

    def test_safe_cli_errors(self):
        self.assertEqual(CliFailure("Operation not permitted: secret").category, "permission")
        self.assertEqual(CliFailure("HTTP 401: secret").category, "auth")
        self.assertEqual(CliFailure("HTTP 429: secret").category, "limit")
        self.assertNotIn("secret", str(CliFailure("private secret")))

    def test_article_quality_uses_only_matching_published_records(self):
        class Transport:
            def __init__(self):
                self.calls = []
            def request(self, action, **params):
                self.calls.append((action, params))
                if params["table"] == "editions":
                    return {"rows": [{"scheduled_at": SLOT, "published_at": SLOT,
                        "groups": {"world": [{"articleIds": ["a", "b", "c"]}],
                                   "frontpage": [{"articleIds": ["a"]}]}}]}
                return {"rows": [
                    {"id": "a", "content": {"headline": "A headline", "bodyMarkdown": "One two.\n\nThree four.",
                        "sources": [{"id": "s"}], "paragraphCitations": [{"paragraph": 1, "sourceIds": ["s"]}],
                        "image": {"url": "private-image"}}},
                    {"id": "b", "content": {"headline": "A headline!", "bodyMarkdown": "Short story.",
                        "sources": [], "paragraphCitations": [], "image": None}},
                    {"id": "c", "withdrawal": {"notice": "withdrawn"}, "content": {}},
                    {"id": "outside", "content": {"headline": "Other"}},
                ], "more": False}
        transport = Transport()
        quality = article_quality(transport, SLOT)
        self.assertEqual(quality["status"], "partial")
        self.assertEqual(quality["editionArticles"], 3)
        self.assertEqual(quality["sampledArticles"], 2)
        self.assertEqual(quality["duplicateHeadlines"], 1)
        self.assertEqual(quality["sourceArticles"], 1)
        self.assertEqual(quality["citedParagraphs"], 1)
        self.assertEqual(quality["paragraphsMeasured"], 3)
        self.assertEqual(quality["imageArticles"], 1)
        self.assertEqual(quality["wordDistribution"]["under 150"], 2)
        self.assertEqual(len(transport.calls), 2)
        self.assertNotIn("private-image", json.dumps(quality))

    def test_citation_integrity_and_distinct_sources(self):
        class Transport:
            def request(self, action, **params):
                if params["table"] == "editions":
                    return {"rows": [{"scheduled_at": SLOT, "published_at": SLOT,
                        "groups": {"world": [{"articleIds": ["a", "b", "c"]}]}}]}
                def content(refs):
                    return {"bodyMarkdown": "Paragraph", "sources": [{"id": "x"}, {"id": "y"}],
                            "paragraphCitations": [{"paragraph": 1, "sourceIds": refs}]}
                return {"rows": [{"id": "a", "content": content(["x", "y"])},
                                 {"id": "b", "content": content(["y", "x"])},
                                 {"id": "c", "content": content(["x", "missing"])}]}
        quality = article_quality(Transport(), SLOT)
        self.assertEqual(quality["status"], "complete")
        self.assertEqual(quality["multiSourceArticles"], 3)
        self.assertEqual(quality["citationIntegrityAvailable"], 3)
        self.assertEqual(quality["unknownCitationArticles"], 1)
        self.assertEqual(quality["citationOrderMismatchArticles"], 1)

    def test_article_quality_caps_search_and_deduplicates_ids(self):
        class Transport:
            def __init__(self):
                self.offsets = []

            def request(self, action, **params):
                if params["table"] == "editions":
                    ids = [str(i) for i in range(205)]
                    return {"rows": [{"scheduled_at": SLOT, "published_at": SLOT,
                                      "groups": {"world": [{"articleIds": ids}],
                                                 "frontpage": [{"articleIds": ids[:2]}]}}]}
                offset = params["offset"]
                self.offsets.append(offset)
                return {"rows": [{"id": str(i), "content": {"headline": str(i)}}
                                 for i in range(offset, min(offset + 50, 205))], "more": True}

        transport = Transport()
        quality = article_quality(transport, SLOT)
        self.assertEqual(transport.offsets, [0, 50, 100, 150])
        self.assertEqual((quality["status"], quality["editionArticles"], quality["sampledArticles"]),
                         ("partial", 205, 200))

    def test_report_is_scoped_and_allowlisted(self):
        report = build_report(fixture(), {"inventory": [{"status": "held", "stories": 200}]}, SLOT)
        self.assertEqual(report["edition"]["inventory"], {"held": 2, "ready": 4})
        self.assertEqual(report["metrics"]["inventoryStories"], 6)
        self.assertEqual(report["metrics"]["heldStories"], 2)
        self.assertEqual(report["edition"]["desks"], {"world": 4, "tech": 0})
        self.assertEqual(report["edition"]["missingSections"], ["tech", "sports"])
        self.assertEqual({f["code"] for f in report["flags"]},
                         {"held_plan", "capacity_shortfall", "missing_sections", "held_inventory"})
        encoded = json.dumps(report)
        for value in ("secret-plan-id", "secret-text", "private-section", "private-status"):
            self.assertNotIn(value, encoded)

    def test_selected_edition_and_missing_measurements(self):
        report = build_report(fixture(), slot=OLD)
        self.assertEqual(report["edition"]["state"], "published")
        self.assertEqual(report["metrics"]["inventoryStories"], 3)
        self.assertIsNone(report["metrics"]["commissioned"])
        self.assertEqual([f["code"] for f in report["flags"]], ["capacity_met"])
        report = build_report({"plans": [{"slot": SLOT, "state": "held"}]},
                              {"inventory": [{"status": "held", "stories": 12}]})
        self.assertIsNone(report["edition"]["inventory"])
        self.assertIn("inventory_unavailable", [f["code"] for f in report["flags"]])

    def test_evidence_holds_are_attributed_to_the_selected_edition(self):
        analytics = {"evidenceHolds": [
            {"edition_slot": OLD, "held": 8, "no_usable_reports": 8},
            {"edition_slot": SLOT, "held": 2, "briefs_only": 2, "private": "secret"},
        ]}
        report = build_report(fixture(), analytics, SLOT)
        self.assertEqual(report["edition"]["evidenceHolds"]["briefs_only"], 2)
        self.assertIn("briefs_only", [f["code"] for f in report["flags"]])
        self.assertNotIn("no_usable_reports", [f["code"] for f in report["flags"]])
        self.assertNotIn("secret", json.dumps(report))

    def test_dates_and_unrecognized_plans(self):
        self.assertEqual(canonical_slot("2026-12-29T13:00:00+01:00"), SLOT)
        for invalid in ("2026-12-29", "2026-13-99T12:00:00Z", "x", [], 0, None):
            with self.assertRaises(ValueError):
                canonical_slot(invalid)
        with self.assertRaises(ValueError):
            build_report(fixture(), slot="2026-12-29T00:00:00Z")
        self.assertIsNone(build_report({})["edition"])

    def test_historic_loader_and_partial_analytics(self):
        seen = []
        def view(name):
            if name == "Analytics":
                raise RuntimeError("unavailable")
            return fixture()
        def edition(slot):
            seen.append(slot)
            return fixture()
        service = DiagnosticsService(view, edition)
        with patch.object(service, "status", return_value={"authenticated": False}):
            result = service.report(OLD)
        self.assertEqual(seen, [OLD])
        self.assertEqual(result["edition"]["slot"], OLD)
        self.assertFalse(result["codex"]["authenticated"])


class CliTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name)
        self.log = self.directory / "invocations.jsonl"
        executable = self.directory / "codex"
        executable.write_text(
            "#!/usr/bin/env python3\n"
            "import json, os, sys\n"
            "if sys.argv[1:] == ['login', 'status']:\n"
            "    print('Logged in using ChatGPT'); sys.exit(0)\n"
            "prompt = sys.stdin.read()\n"
            f"with open({str(self.log)!r}, 'a') as out:\n"
            "    out.write(json.dumps({'args':sys.argv[1:], 'prompt':prompt, 'cwd':os.getcwd(), 'env':list(os.environ)})+'\\n')\n"
            "print(json.dumps({'type':'item.completed','item':{'type':'agent_message','text':'Review the held assignments.'}}), flush=True)\n"
            "print(json.dumps({'type':'turn.completed'}), flush=True)\n",
            encoding="utf-8")
        executable.chmod(0o755)
        environment = {"PATH": self.temp.name + os.pathsep + os.environ.get("PATH", ""),
                       "TEST_PRIVATE_SECRET": "never forward", "OPENAI_API_KEY": "never forward"}
        self.env = patch.dict(os.environ, environment)
        self.env.start()
        self.addCleanup(self.env.stop)
        self.service = DiagnosticsService(lambda name: fixture())

    def completed(self, job):
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            result = self.service.poll_chat(job["jobId"])
            if result["status"] != "running":
                return result
            time.sleep(.02)
        self.fail("Diagnostic worker did not finish")

    def test_cli_boundary_thread_and_checkpoint(self):
        self.assertTrue(self.service.status()["authenticated"])
        first = self.service.start_chat("Why is it held? password=private123", slot=SLOT)
        result = self.completed(first)
        self.assertEqual(result["status"], "completed")
        self.assertIn("held assignments", result["answer"])
        self.assertEqual(result["trace"][-1], "Response received")
        event = json.loads(self.log.read_text().splitlines()[0])
        args = event["args"]
        self.assertIn("--ignore-user-config", args)
        self.assertIn("--ephemeral", args)
        self.assertEqual(args[args.index("--sandbox") + 1], "read-only")
        self.assertIn("shell_tool", args)
        self.assertIn("unified_exec", args)
        self.assertNotEqual(event["cwd"], str(ROOT))
        self.assertNotIn("OPENAI_API_KEY", event["env"])
        for secret in ("secret-plan-id", "secret-text", "private123", "private-section"):
            self.assertNotIn(secret, event["prompt"])
        second = self.service.start_chat("What should change?", first["sessionId"], SLOT)
        self.assertEqual(self.completed(second)["status"], "completed")
        fork = self.service.restore_checkpoint(first["jobId"])
        self.assertNotEqual(fork["sessionId"], first["sessionId"])
        self.assertEqual(len(fork["messages"]), 2)
        third = self.service.start_chat("Explain further", fork["sessionId"], SLOT)
        self.assertEqual(self.completed(third)["status"], "completed")
        last = json.loads(self.log.read_text().splitlines()[-1])
        self.assertIn('"role": "user"', last["prompt"])
        with self.assertRaises(ValueError):
            self.service.start_chat("Other edition", first["sessionId"], OLD)

    def test_invalid_inputs_and_failure_release(self):
        for question in ("", " " * 10, "a" * 1501, None):
            with self.assertRaises(ValueError):
                self.service.start_chat(question, slot=SLOT)
        with self.assertRaises(ValueError):
            self.service.poll_chat("../../secret")
        with self.assertRaises(ValueError):
            self.service.restore_checkpoint("bad")
        with patch.object(self.service, "_invoke_cli", side_effect=RuntimeError("private error")):
            job = self.service.start_chat("Explain", slot=SLOT)
            result = self.completed(job)
        self.assertEqual(result["status"], "failed")
        self.assertNotIn("private error", str(result))
        retry = self.service.start_chat("Retry", job["sessionId"], SLOT)
        self.assertEqual(self.completed(retry)["status"], "completed")

    def test_bounded_concurrency(self):
        import threading
        gate = threading.Event()
        def slow(*args):
            gate.wait(3)
            return "Answer"
        with patch.object(self.service, "_invoke_cli", side_effect=slow):
            first = self.service.start_chat("One", slot=SLOT)
            second = self.service.start_chat("Two", slot=SLOT)
            try:
                with self.assertRaises(ValueError):
                    self.service.start_chat("Three", slot=SLOT)
                with self.assertRaises(ValueError):
                    self.service.start_chat("Again", first["sessionId"], SLOT)
            finally:
                gate.set()
            self.assertEqual(self.completed(first)["status"], "completed")
            self.assertEqual(self.completed(second)["status"], "completed")

    def test_full_job_cache_does_not_allocate_a_session_and_running_jobs_are_pinned(self):
        import threading
        gate = threading.Event()
        with patch("web_diagnostics.MAX_JOBS", 1), \
             patch.object(self.service, "_invoke_cli", side_effect=lambda *args: gate.wait(3) and "Answer"):
            first = self.service.start_chat("One", slot=SLOT)
            try:
                with self.service._lock:
                    self.service._sessions[first["sessionId"]]["updated"] = 0
                    self.service._jobs[first["jobId"]]["updated"] = 0
                self.assertEqual(self.service.poll_chat(first["jobId"])["status"], "running")
                with self.assertRaisesRegex(ValueError, "Too many diagnostic requests"):
                    self.service.start_chat("Two", slot=SLOT)
                self.assertEqual(set(self.service._sessions), {first["sessionId"]})
                self.assertEqual(set(self.service._jobs), {first["jobId"]})
            finally:
                gate.set()
            self.assertEqual(self.completed(first)["status"], "completed")

    def test_worker_start_failure_releases_new_and_existing_sessions(self):
        with patch("web_diagnostics.threading.Thread.start", side_effect=RuntimeError("cannot start")):
            with self.assertRaises(RuntimeError):
                self.service.start_chat("One", slot=SLOT)
        self.assertEqual(self.service._sessions, {})
        self.assertEqual(self.service._jobs, {})
        first = self.service.start_chat("One", slot=SLOT)
        self.assertEqual(self.completed(first)["status"], "completed")
        with patch("web_diagnostics.threading.Thread.start", side_effect=RuntimeError("cannot start")):
            with self.assertRaises(RuntimeError):
                self.service.start_chat("Two", first["sessionId"], SLOT)
        self.assertEqual(set(self.service._jobs), {first["jobId"]})
        retry = self.service.start_chat("Two", first["sessionId"], SLOT)
        self.assertEqual(self.completed(retry)["status"], "completed")

    def test_thread_turn_limit_and_session_lru_preserve_checkpoints(self):
        with patch.object(self.service, "status", return_value={"authenticated": True}), \
             patch.object(self.service, "_invoke_cli", return_value="Answer"), \
             patch("web_diagnostics.MAX_SESSIONS", 2):
            first = self.service.start_chat("One", slot=SLOT)
            self.assertEqual(self.completed(first)["status"], "completed")
            second = self.service.start_chat("Two", slot=SLOT)
            self.assertEqual(self.completed(second)["status"], "completed")
            for _ in range(5):
                turn = self.service.start_chat("Follow up", first["sessionId"], SLOT)
                self.assertEqual(self.completed(turn)["status"], "completed")
            with self.assertRaisesRegex(ValueError, "thread is full"):
                self.service.start_chat("One too many", first["sessionId"], SLOT)
            third = self.service.start_chat("Three", slot=SLOT)
            self.assertEqual(self.completed(third)["status"], "completed")
            self.assertNotIn(second["sessionId"], self.service._sessions)
            checkpoint = self.service.restore_checkpoint(second["jobId"])
            self.assertEqual(len(checkpoint["messages"]), 2)

    def test_unavailable_cli_never_starts_a_job(self):
        with patch("web_diagnostics.shutil.which", return_value=None):
            self.assertFalse(self.service.status()["available"])
            with self.assertRaises(ValueError):
                self.service.start_chat("Explain", slot=SLOT)

    def test_chat_without_an_edition_uses_global_analytics(self):
        def view(name):
            if name == "Editions":
                return {}
            return {"schemaVersion": 1, "complete": True, "feedHealth": {"healthy": 7}}
        self.service = DiagnosticsService(view)
        with patch.object(self.service, "_invoke_cli", return_value="Seven healthy feeds") as invoke:
            job = self.service.start_chat("How many feeds are healthy?")
            result = self.completed(job)
        self.assertEqual(result["status"], "completed")
        context = invoke.call_args.args[0]
        self.assertIsNone(context["edition"])
        self.assertEqual(context["analytics"]["feedHealth"]["healthy"], 7)


if __name__ == "__main__":
    unittest.main()
