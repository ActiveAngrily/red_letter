# Specification changelog

## 2026-12-06 — Build the real-feed backend pilot

- Added scheduled Rust RSS intake, headline clustering, grounded drafts, editorial review, and automated reader publication with source metadata. Added real-reader integration checks.

## 2026-12-06 — Port the pilot backend to Rust

- Replaced the Python backend with one Rust binary for reading, publishing, scheduling, role provisioning, migrations, and local tools. Preserved the REST paths and PostgreSQL schema.

- DEC-022 replaces Appwrite with a local Docker Compose stack and defers Azure deployment until local validation.

## 2026-12-06 — Draft the implementation handoff

- Assigned build boundaries and dependencies, documented legacy migration gaps, and added staging release checks.

## 2026-12-06 — Draft frontend requirements

- Specified launch routes, screen behavior, publishing shapes, refresh, accessibility, and acceptance checks. Upstream compatibility remains to confirm.

## 2026-12-06 — Specify brand application

- Added screen rules for masthead placement, responsive type and layout, colors, editorial presentation, and verification.

## 2026-12-06 — Complete the product specification

- Recorded the approved rollover rule and delegated Stage 4 product decisions in DEC-021.

## 2026-12-06 — Approve the reader journeys

- Recorded approval of both storyboard journeys in DEC-020 and drafted edition publishing rules for Stage 4 review.

## 2026-12-06 — Set first-release scope

- Recorded the accepted launch boundary in DEC-019 and completed the Stage 2 walkthrough.

## 2026-12-06 — Settle the visual identity direction

- Recorded the accepted masthead, typography, and palette direction in DEC-018.
- Advanced the Stage 2 review to first-release scope.

## 2026-10-02 — Explain the established visual foundation

- Rechecked the canonical Soft Pause approval/usage guidance, typography direction, and palette for review item 7.
- Recorded inherited identity roles separately from pending product application rules; no approved artwork was modified or reopened.
- Kept full brand application in Stage 5 and Stage 2's release-boundary reconciliation pending.

## 2026-10-02 — Accept the catch-up model

- Marked DEC-017 and PRD-013 accepted after the user's response to the fictional illustration.
- Aligned the product, frontend outline, Q-012, and progress around latest-coverage briefings with linked stories and an updated timestamp.
- Kept exact limits, selection, refresh rules, states, and placement open; established identity/typography is next in the Stage 2 review.

## 2026-10-02 — Illustrate the catch-up proposal

- Added a clearly fictional content example showing an edition's earlier headline alongside newer catch-up coverage and links to deeper reading.
- Kept example times, item count, and link labels illustrative; DEC-017 remains pending while the user clarifies their understanding.

## 2026-10-02 — Begin catch-up review

- Activated review item 6 and recorded DEC-017 as a proposal: a compact linked briefing reflecting latest important coverage.
- Kept count, length, selection, refresh behavior, and responsive placement tentative; Q-012 tracks the review.
- Updated review status without advancing to Stage 3 or approving new behavior.

## 2026-10-02 — Accept the evolving live-page model

- Marked DEC-016 and PRD-012 accepted after the user's confirmation.
- Aligned the product, frontend outline, progress, and Q-014 around evolving event pages with summaries, timestamped source-linked updates, and related full articles.
- Kept importance criteria, timing, lifecycle, refresh behavior, and contracts open; secondary text catch-up is next in the Stage 2 review.

## 2026-10-02 — Propose the live-reading model

- Added DEC-016: recommend an evolving event page with short timestamped updates alongside full newspaper articles.
- Recorded the rationale and a primary publication reference; kept the recommendation pending user review and Q-014 unresolved.
- Distinguished substantive new developments from duplicate headlines or routine cluster cycles; deferred exact publication and lifecycle rules.

## 2026-10-02 — Confirm opinion and revise gathering

- Recorded first-release opinion inclusion in DEC-014/PRD-014.
- Recorded continuous RSS feeds from hundreds of publishers, site monitoring/scraping, and headline-only clustering every 20 minutes in DEC-015/PRD-015.
- Preserved twelve-hour editions; kept live format, importance criteria, publication latency, source-body retrieval, and synthesis rules open.
- Updated the product, frontend outline, progress, and questions without implementing either pipeline or frontend.

## 2026-10-02 — Begin article/content review

- Activated review item 3 after the user asked to continue.
- Distinguished the established full-article/cluster direction from proposed source presentation and pending opinion release scope.
- Kept Stage 2 active; no new content behavior is marked approved.

## 2026-10-02 — Review section lineup; put World first

- Recorded World, India, Politics, Business, Tech, Sports, Culture as the reviewed lineup in DEC-013.
- Marked review item 2 complete and identified articles/sources/clusters/opinion as the next topic; Stage 2 remains active.
- Preserved main's original order in historical evidence; left section behavior and remaining release scope open.

## 2026-10-02 — Review item 1 accepted; begin item 2

- Recorded the user's acceptance of the core identity description in DEC-012 and marked only that review item complete.
- Advanced the Stage 2 conversation to audience and sections, with main's existing lineup presented as a proposed starting set rather than a finalized taxonomy.
- Kept Stage 3 and implementation unstarted.

## 2026-10-02 — Begin the one-topic-at-a-time polish

- Recorded the user's review pace and Stage 2 boundary in DEC-011 and PROC-006.
- Added a review progress guide in PRODUCT-IDEA.md, starting with the core newspaper identity; no other topic is marked reviewed.
- Prepared concise working wording for the first item without treating it as approved final copy or advancing stages.

## 2026-10-02 — Confirm live news as new work

- Recorded the user's confirmation in DEC-010 and updated PRD-012 and the frontend outline.
- Kept live format, placement, and contracts unresolved in Q-014; did not infer a live-feed or live-blog design.

## 2026-10-02 — Restore the main-branch newspaper direction

- Studied local main's active reader paths, section/layout model, writer configuration, source display, ancillary features, and relevant Git history as the requested product reference.
- Replaced the catch-up-first proposal with the user's digital newspaper direction, including India as its own country page/section and other countries as possible later expansion.
- Recorded fully automated AI production, planned continuous RSS ingestion, complete newspaper editions every 12 hours, and live news. Confirmed the secondary catch-up column is text.
- Preserved product IDs while revising the concept and scope; marked superseded decisions and resolved Q-001–Q-003/Q-012 at their stated levels.
- Withdrew the proposed exclusions of live news, accounts/profile, and themes. Recorded remaining scope/live-contract questions and legacy integration concerns without running the application or credential-bearing utilities.

## 2026-10-02 — Begin Stage 2 concept development

- Drafted the reader situation, need, promise, content relationship, reader journeys, and proposed first-release boundary in PRODUCT-IDEA.md.
- Added stable product IDs, separating confirmed directions and inherited constraints from proposed behavior and unvalidated reader hypotheses.
- Activated three questions about the leading reading situation, Indian readers' column remit, and publishing process; recorded the edition experience as a proposal in DEC-006.
- Kept concept settlement/storyboarding, brand application, frontend specification, and implementation in their later stages.

## 2026-10-02 — Clarify the audience direction

- Recorded the user's international audience direction with one dedicated column for Indian readers in DEC-005.
- Updated the baseline, product direction, and Q-002 consistently; retained the established primarily-under-30 direction.
- Kept the column's remit, format, placement, and publication rhythm open for later stages. Historical audience-share estimates are not current targets.

## 2026-10-02 — Stage 1 starting-point audit

- Rechecked the current branch, working tree, canonical documentation, approved exports, and local legacy source/model evidence.
- Added a readable starting-point brief separating established directions from unresolved product and technical details.
- Recorded the limits of legacy pipeline evidence and the current untracked specification folder.
- Marked the Stage 1 audit complete. Kept Stage 2 unstarted and concept questions deferred.

## 2026-10-02 — Initialize the staged specification workspace

- Created the eight Markdown documents in `product-spec/`.
- Recorded the verified design-only checkout, local legacy application evidence, instruction inventory, and inspection limits.
- Confirmed the documented news-product direction, audience direction, Newsreader/Manrope typography, and canonical Soft Pause approval boundary.
- Ran the existing design integrity check successfully.
- Established seven stages from the starting-point inventory to complete product/frontend spec sheets and user review of the implementation-ready handoff.
- Deferred concept questions following the user's clarification. Left product, brand application, and frontend details as explicit outlines.
- Started no frontend implementation or build delegation; changed no approved brand assets.
