import curses
import importlib.util
from pathlib import Path
import unittest
from unittest.mock import Mock


PATH = Path(__file__).resolve().parents[1] / "admin/redletter-admin.py"
spec = importlib.util.spec_from_file_location("redletter_admin", PATH)
admin = importlib.util.module_from_spec(spec)
spec.loader.exec_module(admin)


class ConsoleTests(unittest.TestCase):
    def test_tab_navigation_resets_view_state(self):
        console = admin.Console.__new__(admin.Console)
        console.tab = 0
        console.load = Mock()
        console.index = console.scroll = console.offset = 3
        console.search = "fixture"
        console.table = "newsroom_jobs"
        console.details = {}
        console.status = "Selected"

        self.assertTrue(console.handle(curses.KEY_BTAB))
        self.assertEqual(console.tab, len(admin.TABS) - 1)
        self.assertTrue(console.handle("\t"))
        self.assertEqual(console.tab, 0)
        self.assertTrue(console.handle("5"))
        self.assertEqual(admin.TABS[console.tab], "Newsroom")
        self.assertEqual((console.index, console.scroll, console.offset), (0, 0, 0))
        self.assertEqual(console.search, "")
        self.assertIsNone(console.table)
        self.assertIsNone(console.details)
        self.assertEqual(console.status, "")
        self.assertEqual(console.load.call_count, 3)

    def test_feed_entry_keeps_rights_and_excludes_display_metadata(self):
        row = {"id": "fixture", "health": {}, "override": True, "enabled": True,
               "body_model_allowed": False, "article_hosts": ["example.org"]}
        self.assertEqual(admin.feed_entry(row), {
            "id": "fixture", "body_model_allowed": False, "article_hosts": ["example.org"],
        })


if __name__ == "__main__":
    unittest.main()
