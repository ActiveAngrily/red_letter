"""Run with python -m unittest discover -s backend/checks -p test_local_editorial.py."""
import unittest

import local_editorial as desk


class StagingTests(unittest.TestCase):
    def test_copied_paragraph_gets_one_rewrite_with_original_evidence(self):
        passage = "The new rail service will open to passengers across the whole city next week"
        source = dict(title="New route", publisher="Agency", images=[], snapshotId="s",
                      blocks=[dict(id="b", text=passage)])
        calls = []

        def write(task, context):
            calls.append(context)
            text = passage if len(calls) == 1 else "City trains start running next week."
            return dict(headline="Rail link opens", summary="Trains begin next week.",
                        paragraphs=[dict(text=text, blocks=[0])])

        result = desk.reporting(write, dict(role="writer", assignment=dict(angle="Rail", sections=["world"]),
                                            sources=[source]))
        self.assertEqual(calls[1]["copiedParagraphsZeroBased"], [0])
        self.assertEqual(result["paragraphs"][0]["text"], "City trains start running next week.")
        self.assertEqual(result["paragraphs"][0]["evidence"], [dict(snapshotId="s", blockIds=["b"])])

    def test_layout_preserves_100_articles_and_handles_bad_ranks(self):
        rows = [dict(id=f"article-{i}", headline=f"Story {i}", sectionSlugs=["world"], image=False)
                for i in range(100)]
        output = desk.edition(lambda *_: {"order": [1, 1, -1, 0, True, 500, [0]]},
                              {"inventory": rows, "sections": ["frontpage", "world"]})
        for groups in output["groupsBySection"].values():
            self.assertEqual([len(g["articleIds"]) for g in groups], [30, 30, 30, 10])
            self.assertEqual(len(set(g["id"] for g in groups)), 4)
            self.assertEqual(len({i for g in groups for i in g["articleIds"]}), 100)
            self.assertEqual(groups[0]["articleIds"][0], "article-1")

    def test_logos_and_stock_photos_do_not_qualify(self):
        for caption in ("Official logo", "File photo", " ", "Issuer wordmark"):
            self.assertFalse(desk.contextual_photo({"caption": caption}))
        self.assertTrue(desk.contextual_photo({"alt": "New solar panels on the hospital roof"}))

    def test_large_restricted_feed_cannot_create_article_commissions(self):
        candidate = {"id": "c1", "snapshotId": "s", "section": "world",
                     "reports": [{"primarySource": False, "eligibleForArticle": False}]}
        def unexpected(*_):
            raise AssertionError("A discovery-only report reached the full-text editor")
        data = dict(priorCoverage=[], candidates=[candidate], remaining=100)
        result = desk.edit(unexpected, data)
        self.assertEqual(result["decisions"][0]["decision"], "defer")

    def test_eligible_desks_are_interleaved(self):
        candidates = []
        for i, section in enumerate(["world", "world", "culture", "india"]):
            report = dict(primarySource=True, eligibleForArticle=True, publisher=f"Agency {i}",
                          headline=f"Item {i}", id=str(i))
            candidates.append(dict(id=str(i), section=section, reports=[report], snapshotId=str(i)))

        def select(task, cards):
            self.assertEqual([card[1] for card in cards["reports"][:2]], ["culture", "india"])
            return {"picks": [{"index": 0, "angle": "New announcement", "scope": "announcement"}]}

        response = desk.edit(select, dict(candidates=candidates, sectionCounts={"world": 9},
                                        priorCoverage=[], remaining=1, sections=["culture","india","world"]))
        self.assertEqual(response["decisions"][0]["sections"], ["culture"])
        self.assertEqual(len(response["decisions"]), 4)

    def test_unsupported_claim_cannot_pass_both_reviews(self):
        draft = {"paragraphs": [], "heroImageId": None}
        source = dict(title="Contract awarded", publisher="Agency", images=[], blocks=[])
        decisions = iter([dict(decision="approve", primaryScopeVerified=True, reasons=[]),
                          dict(supported=False, issues=["Award is a ceiling, not an amount spent."])])
        review = desk.reporting(lambda *_: next(decisions),
                                {"role": "validator", "assignment": {"angle": "Contract", "primaryClaimType": "decision"},
                                 "sources": [source], "draft": draft})
        self.assertEqual(review["decision"], "rewrite")
        self.assertIn("ceiling", review["reasons"][0])


if __name__ == "__main__":
    unittest.main()
