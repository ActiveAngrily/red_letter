# Decisions

Existing approvals, process instructions, user clarifications, and superseded proposals are recorded below. The core newspaper direction and intended automated publishing model are confirmed; complete release scope, detailed contracts, and full concept review remain pending.

## DEC-001 — Develop one specification in stages

- **Date:** 2026-10-02
- **Status:** instructed by the user
- **Context:** The intended outcome is a complete product spec sheet and frontend spec sheet suitable for coordinated implementation.
- **Alternatives:** Begin concept choices immediately; start building from the existing direction; establish the workspace and stages first.
- **Outcome:** Initialize the eight Markdown documents, record the starting point, and proceed through the stages in [FLOW.md](FLOW.md).
- **Rationale:** The user clarified that this pass should establish the plan before making product decisions.
- **Affected requirements:** PROC-001, PROC-002, PROC-005; all specification documents.

## DEC-002 — Preserve the existing logo approval boundary

- **Date:** 2026-10-02
- **Status:** existing user approval and current instruction
- **Context:** The refined oblique Soft Pause identity has a canonical approval record and supplied exports.
- **Alternatives:** Reopen the logo; infer whole-product approval from it; preserve its approved scope.
- **Outcome:** Use the canonical package and guidance; preserve approved assets. Product brand applications require their own specification and review.
- **Rationale:** The user explicitly separates logo approval from product/interface decisions.
- **Affected requirements:** PROC-003; future `BR-` requirements. Source: [APPROVAL.md](../design/brand/logo/approved/soft-pause/APPROVAL.md).

## DEC-003 — Carry forward the established typography direction

- **Date:** 2026-10-02
- **Status:** existing direction confirmed by the user
- **Context:** Current typography documentation specifies Newsreader and Manrope and supplies their fonts/licenses.
- **Alternatives:** Carry forward this direction; reopen typography selection.
- **Outcome:** Retain the direction as the starting constraint. Product scales and interface treatments remain to be specified.
- **Rationale:** The user identified this as established, and the current documentation confirms it.
- **Affected requirements:** Future `BR-` typography requirements; [BRAND-SPEC.md](BRAND-SPEC.md). Source: [TYPOGRAPHY.md](../design/brand/TYPOGRAPHY.md).

## DEC-004 — Defer the earlier concept questions

- **Date:** 2026-10-02
- **Status:** instructed by the user
- **Context:** Questions about the main reading model, geographic emphasis, and publishing process were raised before the user wanted to discuss choices.
- **Alternatives:** Require answers now; adopt defaults; defer them until concept development.
- **Outcome:** Defer those questions. No default answers, concept approval, or implied first-release scope are recorded.
- **Rationale:** The user asked to initialize the folder and plan first.
- **Affected requirements:** PROC-002; Q-001–Q-003; [PRODUCT-IDEA.md](PRODUCT-IDEA.md).

## DEC-005 — International audience with one column for Indian readers

- **Date:** 2026-10-02
- **Status:** international audience confirmed; the special-column interpretation is superseded by DEC-007
- **Context:** The starting-point summary emphasized substantial Indian readership alongside international English readers. The user clarified: “ideally international, but we will have only column for indians.”
- **Alternatives:** Retain the earlier audience emphasis; adopt the user's clarified international direction with one dedicated column for Indian readers.
- **Outcome:** Red Letter's intended audience is international English readers, with one dedicated column for Indian readers. The established primarily-under-30 direction remains. The column's remit, format, placement, and publication rhythm are deferred to concept/product development.
- **Rationale:** Reflect the user's stated audience direction without inventing the column's implementation or coverage rules.
- **Affected requirements:** FACT-004; Q-002; established direction in [PRODUCT-IDEA.md](PRODUCT-IDEA.md); future product and frontend requirements for the column.

## DEC-006 — Proposed edition entry point and short catch-up

- **Date:** 2026-10-02
- **Status:** superseded by DEC-007; never accepted
- **Context:** The user has authorized Stage 2. The documented direction includes articles and curated editions, but the primary reader situation has not been chosen.
- **Alternatives:** A short catch-up through an edition; deeper reading of a few stories; frequent visits to follow developing news. Each could be supported secondarily, but the leading situation changes the product's emphasis.
- **Outcome at proposal time:** The first draft explored a finite edition as the main entry point, with deeper and directly linked stories. The user subsequently clarified a complete digital newspaper with secondary catch-up; use DEC-007 and the revised PRODUCT-IDEA.md. The former live-news exclusion is withdrawn.
- **Rationale:** This is a concrete way to explore the documented edition/story relationship and give the reader a useful starting point and stopping point. It remains a hypothesis until discussed with the user.
- **Affected requirements:** PRD-002, PRD-004, PRD-005, PRD-007, PRD-008; Q-001 and Q-004.

## DEC-007 — Preserve the digital newspaper direction from main

- **Date:** 2026-10-02
- **Status:** confirmed by the user
- **Context:** The first draft emphasized a short catch-up and a dedicated Indian column. The user described an actual digital newspaper, asked us to study main, and said they did not want to change much of the existing product direction.
- **Alternatives:** The former digest-led proposal; a newspaper with a front page, subject/country pages, full articles, and secondary catch-up.
- **Outcome:** Use local main's newspaper structure as the product reference. India has its own country page/section, with other countries possible later. No separate specially curated India feature inside World is required. Preserve the editorial hierarchy, section-based browsing, and full article/source experience. Review peripheral capabilities explicitly rather than automatically excluding them.
- **Rationale:** Matches the user's clarified intent and the inspected main homepage, navigation, layout blocks, article pages, and writer profiles. This sets product direction, not automatic approval to copy code, defects, old assets, or unsupported copy.
- **Affected requirements:** PRD-001–PRD-008; Q-001 and Q-002. Supersedes DEC-006 and the special-column interpretation of DEC-005. Exact routes/layouts and the complete release boundary remain to specify.

## DEC-008 — Fully automated production, twelve-hour editions, and live news

- **Date:** 2026-10-02
- **Status:** confirmed intended product/process; implementation not verified
- **Context:** The user plans an automated pipeline that continuously ingests RSS-based news and publishes complete newspaper editions every 12 hours, while also providing live news. A follow-up answer confirms that “editorials every 12 hours” means complete editions rather than opinion-only articles.
- **Alternatives:** Automatic AI publication; AI-assisted publication requiring human review; an undecided process. For the interval: complete editions versus opinion-only publication.
- **Outcome:** Specify AI-produced, fully automated publishing and a complete newspaper edition every 12 hours, with live news between editions. Treat the RSS/live pipeline as planned upstream work; the inspected main tree does not establish these capabilities. Exact run times/timezone, ingestion configuration, live-item semantics, and failure/recovery behavior remain open.
- **Rationale:** Reflects the user's explicit process and cadence without claiming a functioning pipeline, human oversight, guaranteed accuracy, or impartiality.
- **Affected requirements:** PRD-004, PRD-005, PRD-007, PRD-009–PRD-012; Q-003 resolved at the intended-process level; Q-005, Q-006, and Q-014 remain necessary.

## DEC-009 — Secondary short text catch-up column

- **Date:** 2026-10-02
- **Status:** confirmed direction and format; detailed release behavior pending
- **Context:** The user suggested a catch-up column alongside the primary newspaper experience and clarified that it is a short text briefing.
- **Alternatives:** Catch-up as the primary product; a secondary text column; audio playback; both text and audio.
- **Outcome:** Develop a short text briefing of important stories as a secondary column alongside the newspaper. Do not add audio playback to this concept. Placement on smaller screens, story selection, length, and freshness rules remain for specification.
- **Rationale:** Offers quick scanning while preserving the user's primary newspaper direction.
- **Affected requirements:** PRD-002, PRD-005, PRD-007, PRD-013; Q-012 resolved at the concept/format level.

## DEC-010 — Treat live news as new product work

- **Date:** 2026-10-02
- **Status:** confirmed by the user
- **Context:** The main-branch study found no distinct live-news experience, and the user confirmed that it is a new factor in the current work.
- **Alternatives:** Treat existing edition/article rendering as a complete live capability; define the new live experience explicitly.
- **Outcome:** Track live news as new product and frontend specification work alongside preservation of the existing newspaper direction. Its format, placement, interactions, and upstream contracts remain unresolved in Q-014.
- **Rationale:** Existing newspaper patterns provide a reference for the publication, while live behavior needs its own requirements and validation.
- **Affected requirements:** PRD-012; Q-014; future frontend/live integration requirements. No new route, live-blog format, or implementation is approved by this decision.

## DEC-011 — Polish existing decisions one topic at a time

- **Date:** 2026-10-02
- **Status:** instructed by the user
- **Context:** The user wants a slow walkthrough of everything already decided and to polish those points before moving to the next stage.
- **Alternatives:** Present all decisions at once; proceed to the next stage; review and refine one topic at a time.
- **Outcome:** Stay in Stage 2. Start with the core product identity, then review the remaining topics individually using the progress guide in PRODUCT-IDEA.md. Keep confirmed directions distinct from proposals/open details; do not imply full concept approval or reopen the approved logo.
- **Rationale:** Follows the user's requested pace and makes the product direction easier to assess and refine.
- **Affected requirements:** PROC-006; Stage 2 exit gate; current concept review state. No additional product features are decided by this process instruction.

## DEC-012 — Core identity wording reviewed

- **Date:** 2026-10-02
- **Status:** reviewed and accepted by the user
- **Context:** In the one-topic-at-a-time review, the user accepted the core identity description with “nah all good, let's continue.”
- **Alternatives:** Keep the presented description; further revise it before proceeding.
- **Outcome:** The reviewed description is: “Red Letter is an international English-language digital newspaper, with a front page, distinct news sections, and complete articles.” Move the conversation to audience and sections within Stage 2.
- **Rationale:** Matches the newspaper direction the user requested and preserves main's product foundation.
- **Affected requirements:** PRD-002; review item 1. No approval of the complete concept, section taxonomy, release scope, or implementation is inferred.

## DEC-013 — Review section lineup with World before India

- **Date:** 2026-10-02
- **Status:** reviewed and accepted with the user's ordering change
- **Context:** The audience/sections walkthrough proposed retaining main's seven sections. The user replied, “nah, just put in world before india.”
- **Alternatives:** Keep main's India-first order; move World before India while retaining the remaining sections.
- **Outcome:** Use World, India, Politics, Business, Tech, Sports, Culture in that order. Retain the international English-reading audience, primarily under 30, and India as its own page/section. Review item 2 is complete.
- **Rationale:** Applies the user's sole requested change to the presented lineup and places World first in the international publication.
- **Affected requirements:** PRD-001, PRD-006, PRD-007; review item 2; Q-004 section lineup. Routes, section selection, responsive navigation, and the remaining release boundary are still open. No implementation approval is inferred.

## DEC-014 — Include opinion in the first release

- **Date:** 2026-10-02
- **Status:** confirmed by the user
- **Context:** Asked whether opinion should be included in the first release, the user answered “yes.”
- **Alternatives:** Include the existing opinion capability; defer it.
- **Outcome:** Include opinion articles, clearly distinguished from news reporting. No additional navigation section is selected.
- **Rationale:** Retains main's capability in accordance with the user's answer.
- **Affected requirements:** PRD-014; PRD-007; Q-004 opinion inclusion. Detailed presentation, bylines, and provenance remain to specify.

## DEC-015 — Continuous RSS gathering and twenty-minute headline clustering

- **Date:** 2026-10-02
- **Status:** confirmed intended pipeline; runtime not verified
- **Context:** The user revised gathering to a continuous stream of RSS feeds from hundreds of publishers, used to monitor and scrape sites, with clustering based on headlines alone every 20 minutes and live coverage of important news.
- **Alternatives:** Earlier unspecified RSS gathering/clustering; revised continuous feed monitoring and headline-only clustering. No algorithm or live presentation alternative has been chosen.
- **Outcome:** Specify the revised inputs and clustering interval. Support live coverage of important individual developments alongside complete editions every 12 hours. Keep retrieval order, synthesis evidence, importance criteria, live format/latency, and failure behavior open. Do not interpret the processing cadence as a frontend refresh interval or guarantee of instant live publication.
- **Rationale:** Reflects the user's updated intended production model while separating clustering from article synthesis and publishing.
- **Affected requirements:** PRD-004, PRD-010–PRD-012, PRD-015; Q-005 and Q-014; future upstream contracts. Refines DEC-008 and DEC-010 without replacing the twelve-hour edition cadence. No pipeline or frontend implementation is authorized yet.

## DEC-016 — Accept evolving event pages for live coverage

- **Date:** 2026-10-02
- **Status:** reviewed and accepted by the user
- **Context:** The user asked which live format would be better. After the recommendation of evolving event pages alongside full articles, the user answered “yes” to settling on that model.
- **Alternatives:** An evolving event page with timestamped updates; separate full articles for each development; a general stream alone.
- **Outcome:** Use one evolving page per selected important developing event, with a current summary and short timestamped, source-linked updates, newest first, alongside and linked to related full newspaper articles when available. Do not generate an update merely because a cluster cycle ran or a duplicate headline arrived.
- **Rationale:** Preserves a stable destination and event context while letting full articles provide sustained newspaper reading. This is a design recommendation, not verified user-research evidence. The Guardian's World page shows coexistence of live coverage and regular articles: https://www.theguardian.com/world/all (inspected 2026-10-02).
- **Affected requirements:** PRD-004, PRD-005, PRD-012; Q-014 is resolved for the reader-facing format; its detailed behavior remains open. Importance criteria, evidence sufficiency, publication timing, lifecycle, refresh behavior, routes, and placement remain open. No implementation is authorized.

## DEC-017 — Accept a compact catch-up reflecting latest coverage

- **Date:** 2026-10-02
- **Status:** reviewed and accepted by the user
- **Context:** The user reviewed the proposed catch-up model, requested a fictional illustration, and then confirmed “yes okay i like.”
- **Alternatives:** A briefing frozen to each twelve-hour edition; a briefing reflecting latest important coverage.
- **Outcome:** Reflect latest important coverage rather than freeze the briefing to an edition. Use roughly five important stories, each with a headline, one or two explanatory sentences, and a related full-article/live link when available, plus a truthful updated timestamp. Use a side column on wide screens and a compact in-flow block on narrow screens; exact layout is not settled.
- **Rationale:** Gives a quick overview across the publication while live event pages provide event-specific chronology and full articles provide sustained reading. The count and length are draft targets, not researched optimal values.
- **Affected requirements:** PRD-013; Q-012. Selection, exact limits, update triggers, availability/recovery behavior, and placement remain open. No fixed refresh interval, audio, personalization, standalone page, or implementation is approved.

## DEC-018 — Carry the established visual identity into the redesign

- **Date:** 2026-12-06
- **Status:** Reviewed and accepted by the user
- **Outcome:** Use the approved Soft Pause wordmark for the masthead and its compact mark where space is tight. Use Newsreader for headlines and article text and Manrope for navigation, labels, and controls. Use Warm Paper and Printing Ink as the light palette direction, with Letter Coral as a restrained accent.
- **Approval scope:** The existing logo approval covers artwork, variants, and usage guidance. Specify masthead sizing and placement, type scales, accessible color combinations, and dark mode in Stage 5.
- **Next review:** First-release scope (Q-004).

## DEC-019 — Set first-release scope

- **Date:** 2026-12-06
- **Status:** Reviewed and accepted by the user
- **Core release:** Front page and twelve-hour editions, agreed sections, full news and opinion articles with source links, live event pages, and the secondary text catch-up.
- **Access and ancillary scope:** Launch with free public reading, a light theme, and durable article links across edition changes. Defer accounts and profiles, a browsable edition archive, site-wide search, subscriptions, paywalls, and ads. Review dark mode during screen design and include it only if it is ready across the reading experience.
- **Next stage:** Review the complete concept through a storyboard covering the main reader journey and direct entry to a story.

## DEC-020 — Approve the Stage 3 reader journeys

- **Date:** 2026-12-06
- **Status:** Reviewed and accepted by the user
- **Outcome:** Readers can browse from the edition through a section to a full article and related live coverage. A shared article link opens the same article after an edition change, with sources, related live coverage where available, and a path to the current front page.
- **Next stage:** Specify edition publishing, corrections, and live coverage rules. The fictional scenario and times are examples.

## DEC-021 — Set detailed product rules

- **Date:** 2026-12-06
- **Approval:** The user accepted keeping the current edition visible until its replacement is complete and delegated the remaining Stage 4 decisions.
- **Outcome:** Use 00:00 and 12:00 UTC edition slots, retry incomplete editions every 20 minutes within the slot, and retain stable article links with visible correction or withdrawal notices. The product spec defines sourcing, section assignment, opinion labeling, live lifecycle, catch-up, privacy, and acceptance checks.
- **Next stage:** Apply the identity across the agreed screens and states. Technical contracts and operational validation belong in Stage 6.

## DEC-022 — Replace Appwrite with a local container stack

- **Decision:** The user chose a full backend replacement using local Docker containers, followed by a later migration to Azure using their student account.
- **Implementation direction:** Docker Compose runs the Next.js reader, publishing worker, and PostgreSQL. Preserve imported article IDs or aliases and keep legacy Appwrite outside the new runtime.
- **Deployment:** Validate the local stack and database restore first. Confirm Azure student-account eligibility and costs before provisioning.

## DEC-023 — Standardize the backend runtime on Rust

- **Direction:** The user selected Rust for the backend infrastructure. Use one binary for Axum REST services, the edition scheduler, migrations, local tooling, and integration checks.
- **Compatibility:** Keep the PostgreSQL schema and durable IDs. Keep the v1 HTTP paths and response shapes. Retain Compose and PostgreSQL as deployment and storage infrastructure.
- **Follow-through:** Connect RSS, synthesis, and Azure in the later pilot phases using Rust components and the existing publishing API.

## DEC-025 — Adopt the editor-led newsroom and edition-based publication

The user approved continuous RSS metadata discovery, headline and description embeddings, editorial selection of article assignments, full retrieval of their selected source pages and relevant images, attributed writing, and automated validation. This develops the selective full-story retrieval direction recorded as DEC-024 on the frontend pilot branch.

Ordinary articles become public with the complete twelve-hour issue. Urgent verified coverage and corrections can publish between issues. Store reusable source snapshots and image provenance in PostgreSQL, with managed media files in persistent storage. Article count is a configurable editorial target. The user's 100-article example is a production sizing scenario.

The [newsroom architecture](NEWSROOM-ARCHITECTURE.md) records the agreed workflow, storage model, publication behavior and acceptance criteria.
