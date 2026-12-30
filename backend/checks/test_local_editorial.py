"""Run with python -m unittest discover -s backend/checks -p test_local_editorial.py."""
import unittest

import local_editorial as desk


class StagingTests(unittest.TestCase):
    def test_editor_bundles_independent_outlets_and_skips_wire_reprints(self):
        reports = [dict(id=str(i), publisher=pub, headline="Council approves new rail line",
                        primarySource=False, eligibleForArticle=True, syndicationGroup=wire)
                   for i, (pub, wire) in enumerate([("City News", "agency"), ("Daily", "agency"),
                                                   ("Post", None), ("Post", None)])]
        data = dict(candidates=[dict(id="c", snapshotId="s", section="world", reports=reports)],
                    priorCoverage=[], remaining=1, sections=["world"], sectionCounts={})
        def choose(task, cards):
            return {"picks": [dict(index=0, angle="Rail approval", scope="event")]}
        result = desk.edit(choose, data)["decisions"][0]
        self.assertEqual(result["selectedReportIds"], ["0", "2"])
        self.assertIsNone(result["primaryReportId"])
        self.assertIsNone(result["primaryClaimType"])

    def test_unreviewed_cards_remain_available(self):
        reports = []
        for i in range(2):
            r = dict(id=str(i), publisher="Agency", headline="Agency announcement",
                     primarySource=True, eligibleForArticle=True)
            reports.append(dict(id=str(i), snapshotId=str(i), section="world", reports=[r]))
        data = dict(candidates=reports, priorCoverage=[], remaining=100, sections=["world"], sectionCounts={})
        output = desk.edit(lambda *_: {"picks":[[0,"Agency decision","announcement"]]}, data)
        self.assertEqual([d["clusterId"] for d in output["decisions"]], ["0"])

    def test_writer_preserves_distinct_block_ownership(self):
        sources = [dict(publisher=title, title=title, snapshotId=title, images=[],
                        blocks=[dict(id="b", text="Rail service begins.")]) for title in ("Post", "Daily")]
        def write(task, context):
            self.assertIn("two distinct publishers", task)
            return dict(headline="Rail opens", summary="Trains begin service.",
                        paragraphs=[dict(text="The Post reports new trains.", blocks=[0]),
                                    dict(text="Daily reports a launch.", blocks=[1])])
        draft = desk.reporting(write, dict(role="writer", assignment=dict(angle="Rail", sections=["world"]),
                                          sources=sources))
        self.assertEqual([p["evidence"][0]["snapshotId"] for p in draft["paragraphs"]], ["Post", "Daily"])

    def test_brief_uses_numbered_facts_and_keeps_original_block_ids(self):
        sources = [
            dict(publisher="Post", title="Rail line approved", snapshotId="post", images=[],
                 evidenceMode="publisher_feed", blocks=[dict(id="headline", text="Rail line approved")]),
            dict(publisher="Daily", title="Council vote", snapshotId="daily", images=[],
                 evidenceMode="static_html", blocks=[dict(id="dispatch", text="The city council voted on Monday.")]),
        ]
        calls = []

        def model(task, context):
            calls.append(context)
            if len(calls) == 1:
                return {"facts": [[1, "Monday vote"], [0, "Approval of rail plans"]]}
            self.assertEqual(context["evidence"], [[1, "Daily", "Monday vote"],
                                                   [0, "Post", "Approval of rail plans"]])
            return dict(headline="Council backs rail plans", summary="Two outlets reported a council decision.",
                        paragraphs=[dict(text="Daily placed the decision on Monday.", blocks=[1]),
                                    dict(text="The Post reported approval for the rail project.", blocks=[0])])

        draft = desk.reporting(model, dict(role="writer", assignment=dict(angle="Rail", sections=["world"]),
                                           sources=sources))
        self.assertEqual([p["evidence"][0]["blockIds"] for p in draft["paragraphs"]],
                         [["dispatch"], ["headline"]])

    def test_dispatch_brief_keeps_each_publisher_separate(self):
        sources = [
            dict(publisher="Post", title="Rail plans", snapshotId="post", evidenceMode="publisher_feed",
                 images=[dict(id="image", assetId="asset", eligible=True,
                              caption="Station in 2025 (archive photograph).")],
                 blocks=[dict(id="a", text="The council approved the new rail route.")]),
            dict(publisher="Daily", title="Rail link", snapshotId="daily", evidenceMode="publisher_feed",
                 images=[], blocks=[dict(id="b", text="The rail line received a council vote on Monday.")]),
        ]
        calls = []

        def model(task, context):
            calls.append(context)
            if len(calls) == 1:
                self.assertEqual(context["publisher"], "Post")
                return {"text": "the council backed plans for a railway."}
            if len(calls) == 2:
                self.assertEqual(context["publisher"], "Daily")
                return {"text": "councillors voted in favour of the link on Monday."}
            return dict(headline="Council backs railway", summary="The council backed a new rail route.",
                        photo=None)

        result = desk.reporting(model, dict(role="writer", assignment=dict(angle="Rail", sections=["world"]),
                                             sources=sources))
        self.assertEqual([p["evidence"][0]["snapshotId"] for p in result["paragraphs"]],
                         ["post", "daily"])
        self.assertTrue(result["paragraphs"][0]["text"].startswith("According to Post"))
        self.assertEqual(result["heroImageId"], "image")

    def test_dispatch_brief_rephrases_long_copy_and_uses_two_remaining_sources(self):
        passage = "The rail service will open to passengers across the entire city for the first time next week"
        sources = [
            dict(publisher="Post", snapshotId="post", blocks=[dict(id="a", text=passage)]),
            dict(publisher="Daily", snapshotId="daily", blocks=[dict(id="b", text="The council confirmed the route will open next week.")]),
            dict(publisher="Third", snapshotId="third", blocks=[dict(id="c", text="Rail news")]),
        ]
        blocks = [(s, s["blocks"][0]) for s in sources]
        context = {"evidence": [[i, s["publisher"], b["text"]] for i, (s, b) in enumerate(blocks)], "photos": []}
        picks = iter([{"text": passage}, {"text": "City trains begin service next week."},
                      {"text": "The council confirmed next week's launch."},
                      {"holdReason": "no detail"},
                      {"headline": "New rail link opens", "summary": "Two accounts describe the launch.", "photo": None}])
        result = desk.dispatch_brief(lambda *_: next(picks), context, sources, blocks)
        self.assertEqual(len(result["paragraphs"]), 2)
        self.assertEqual([p["blocks"] for p in result["paragraphs"]], [[0], [1]])
        self.assertIn("City trains", result["paragraphs"][0]["text"])

    def test_validator_receives_only_the_selected_image_and_reporting_date(self):
        photo = dict(id="photo", assetId="asset", caption="Archive photograph of the station.",
                     eligible=True)
        sources = [dict(publisher="Post", title="Rail news", snapshotId="post", images=[photo],
                        fetchedAt="2026-12-30T12:00:00Z", blocks=[dict(id="b", text="Rail route opens.")]),
                   dict(publisher="Daily", title="Rail news", snapshotId="daily", images=[],
                        blocks=[dict(id="b", text="The new station has opened.")])]
        draft = dict(paragraphs=[], heroImageId=None)

        def review(task, context):
            self.assertEqual(context["photos"], [])
            self.assertEqual(context["evidenceAsOf"], "2026-12-30T12:00:00Z")
            return {"decision": "rewrite", "primaryScopeVerified": False,
                    "reasons": ["Needs a cited paragraph."]}

        desk.reporting(review, dict(role="validator", assignment=dict(angle="Rail"),
                                    sources=sources, draft=draft))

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
            return {"picks": [{"index": 0, "angle": "New announcement", "scope": "announcement"}], "defer": [1, 2, 3]}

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
