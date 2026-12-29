# Red Letter product specification

Last updated: **6 December 2026**.

This folder is the working source of truth for defining Red Letter before frontend implementation. We will develop the product and its specifications in stages, updating these same files as decisions are made.

## Current status

**Stages 1 and 2 complete. First-release scope is accepted in DEC-019. Stage 3 reader journeys are approved in DEC-020. Stage 4 product rules are complete in DEC-021. Stage 5 brand rules are documented. Stages 6 and 7 define frontend requirements and the implementation handoff. DEC-022 selects a local Docker Compose backend with PostgreSQL and a publishing worker, followed by Azure migration. The local REST backend and staged edition scheduler use Rust (DEC-023). The Rust ingestion and publication pilot reads real RSS feeds. The [pilot plan](PILOT.md) tracks frontend integration and Azure migration.**

The product concept has not been settled. Product-facing brand rules and the frontend specification are not complete or approved for implementation. No frontend build work or build delegation has started.

The user has confirmed an international digital newspaper preserving main's product direction: section pages including India, fully automated AI production, complete editions every 12 hours, live news, and secondary text catch-up. DEC-007–DEC-009 and PRODUCT-IDEA.md record these directions. Detailed behaviors remain open.

DEC-010 confirms live news as new product/specification work alongside the established newspaper direction. DEC-016 settles the reader-facing format: evolving event pages with a current summary, timestamped source-linked updates, and related full articles. Exact timing, lifecycle, placement, and routes remain open.

The one-topic review is complete. PRODUCT-IDEA.md records the accepted direction and the remaining questions for concept review.

The latest intended pipeline uses continuous RSS feeds from hundreds of publishers for monitoring/scraping and headline-only clustering every 20 minutes (DEC-015). Complete editions remain every 12 hours. Live coverage of important developments is confirmed; its evolving event-page format is accepted in DEC-016, while publication latency remains unresolved. Opinion is included in the first release (DEC-014). These updates are user intentions, not verified changes to main.

## Stage 1 — Starting-point brief

We have a documented publication direction, an approved logo, an established typography direction, and an older application available as a technical reference. The product concept and build-ready requirements still need to be developed.

| Area | Starting point | Still to establish |
|---|---|---|
| Publication | International digital newspaper; gathering, clustering, AI-produced full articles, section pages, twelve-hour editions, and live news | Detailed content/lifecycle rules, release boundary, and validation of the reader promise |
| Audience | Intended international English readership, primarily under 30; India has its own page/section; mobile use appears in the historical brief | Detailed section selection rules and reader research |
| Identity | Refined oblique Soft Pause is approved, with supplied exports and usage guidance | How the identity applies to the product's screens and states |
| Typography | Newsreader for editorial reading/headlines; Manrope for the interface | Product type scales, hierarchy, reading measure, and responsive rules |
| Current checkout | Design foundation plus the eight specification documents; no initialized frontend | Architecture and implementation structure after the product is specified |
| Main-branch application | User-designated product reference for newspaper editions, sections, full articles, and sources; accounts/themes also exist | Exact code reuse and ancillary release scope; unsupported copy and defects are not requirements |
| Publishing and data | User intends fully automated RSS-based ingestion, complete editions every 12 hours, and live news; existing reader code has article and edition queries | Exact contracts, schedule clocks/timezone, live semantics, and actual operational service state |

### Audit outcome

- Current branch and inspected legacy commit are unchanged from initialization.
- The approved design integrity check passed again: 814 relocated files, 69 approved exports, and 8 presentations verified.
- `product-spec/` is currently untracked in Git; no existing tracked files were changed.
- Legacy source establishes that a reader frontend was built, but does not establish a functioning end-to-end publishing service today.
- The audit selected no complete concept, first-release scope, framework, or implementation contract. Subsequent user clarifications are recorded in DEC-005 and DEC-007–DEC-009.

Stage 1's deliverable is this baseline and its evidence below. Stage 2 is now developing the product idea from it; the proposed experience is separate from the verified starting facts.

## Documents

| Document | Purpose | Current state |
|---|---|---|
| [FLOW.md](FLOW.md) | Stages, deliverables, review gates, and completion criteria | Plan recorded |
| [PRODUCT-IDEA.md](PRODUCT-IDEA.md) | Develop the idea, then expand it into the complete product specification | Revised newspaper concept; full review pending |
| [BRAND-SPEC.md](BRAND-SPEC.md) | Apply the approved identity to the settled product | Canonical references recorded; application rules pending |
| [FRONTEND-SPEC.md](FRONTEND-SPEC.md) | Complete frontend behavior and implementation handoff | Outline only |
| [NEWSROOM-ARCHITECTURE.md](NEWSROOM-ARCHITECTURE.md) | Editorial discovery, source retrieval, writing, image storage and publication | Architecture accepted for backend implementation |
| [DECISIONS.md](DECISIONS.md) | Dated decisions, alternatives, rationale, and affected requirements | Newspaper/process directions confirmed; superseded proposals marked |
| [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) | Questions to resolve at the appropriate stage | Initial questions resolved at direction level; scope/live details remain |
| [CHANGELOG.md](CHANGELOG.md) | Concise changes to this specification | Main study and Stage 2 revision recorded |

`PRODUCT-IDEA.md` will hold both the developed idea and the final product spec sheet. `FRONTEND-SPEC.md` will hold the final frontend spec sheet. Additional competing specifications are not planned.

## Verified starting point

Inspection date: 2 October 2026, rechecked during Stage 1. Evidence below describes local repository snapshots; it does not establish the state of a deployed service.

| ID | Verified fact | Evidence |
|---|---|---|
| FACT-001 | The current branch is `frontend-redesign`, at `bb05ef0caa2ba6b500fc853be7169d4e2bbe497a`. It was clean before this folder was created. | Local Git inspection |
| FACT-002 | This checkout contains a design foundation, assets, archived explorations, and verification tools. No frontend framework, application source, or package manifest is initialized in this checkout. | Repository file inventory; [design README](../design/README.md) |
| FACT-003 | The documented direction is an English-language digital news service that gathers, clusters, and synthesizes coverage into readable articles and curated editions. | [Brand README](../design/brand/README.md) |
| FACT-004 | The intended audience is international English readers, primarily under 30. The user clarified India as its own country page/section, superseding the earlier special-column interpretation. Other countries are possible future expansion. Casual mobile use appears in the historical brief; its estimate that around 40% may be Indian is historical planning context, not measured readership or a current target. | Current user clarification; DEC-007; [historical design brief](../design/brand/logo/explorations/02-five-directions/design-brief.md) |
| FACT-005 | Newsreader for editorial headlines/reading and Manrope for interface labels/controls are the established typography direction. Fonts and licenses are supplied locally. | [Typography](../design/brand/TYPOGRAPHY.md); [fonts](../design/brand/fonts/README.md) |
| FACT-006 | Refined oblique Soft Pause was approved on 2 October 2026. Its approval covers specified logo exports and usage guidance; audience feedback and production integration were deferred. | [Approval record](../design/brand/logo/approved/soft-pause/APPROVAL.md); [usage](../design/brand/logo/approved/soft-pause/USAGE.md) |
| FACT-007 | The existing integrity check passed: 814 relocated files, 69 approved exports, 8 presentations, and folder-guide links verified. | `python3 -B design/verify.py` |
| FACT-008 | Local `main`, `3f7f4f2da59d3064112004943f4638c570738b75`, contains a Next.js/React newspaper reader, Appwrite queries, editorial edition layouts, article/source display, section navigation, authentication/profile routes, and theme support. The user has designated its newspaper direction as the product reference; exact code reuse and ancillary scope are not yet settled. | DEC-007; read-only source inspection described below |
| FACT-009 | Main's README describes a separate worker and Gemini synthesis, but its admin/webhook setup is outdated. Commit `b776e0a` removed the admin page and pipeline workflows and introduced pull-model configuration. The current reader tree has `/api/config`, article queries, and edition queries, not proof of the full worker pipeline. Persisted articles expose source URL arrays without structured source titles, claim citations, cluster IDs, or revisions. | `main:README.md`; `main:src/app/api/config/route.ts`; `main:src/lib/server/queries.ts`; commit `b776e0a` |
| FACT-010 | No `AGENTS.md` is present in the current checkout or the inspected ancestor directories. Local `main:AGENTS.md` contains Next.js guidance for that branch, including reading its installed framework documentation before coding. | File search; read-only Git inspection. Recheck instructions if the implementation checkout changes. |
| FACT-011 | The homepage uses category-keyed edition compositions and an editorial block renderer. Navigation offers India, World, Politics, Business, Tech, Sports, and Culture; opinion has its own writer profile and rendering modes. | `main:src/app/page.tsx`; `main:src/components/Navigation.tsx`; `main:src/components/BlockRenderer.tsx`; `main:src/types/article.ts` |
| FACT-012 | Main's source config has 22 publishers, 48 source entry points, and 8 category/opinion AI writer profiles. Prompts favor flowing newspaper paragraphs. The checked-in cluster sample has 31 clusters with source URLs, publisher IDs, titles, content, timestamps, and optional image data. These are configurations/sample data, not verified current ingestion results. | `main:src/config/payloadData.json`; `main:staging_clusters.json` |
| FACT-013 | The inspected current reader source/configuration does not establish RSS ingestion, a twelve-hour publishing scheduler, or a distinct live-news model/interface. The user plans these capabilities as part of the automated pipeline. | Current main source inventory/configuration; DEC-008 |

The older application was inspected as source, not executed. Its backend, worker repository, credentials, live data, and production deployment were not tested. No branch was switched or merged.

## Stage 2 — Main-branch product study

The user asked to preserve the actual newspaper direction rather than replace it with the earlier digest proposal. The study traced the active reader flow and supporting configuration on local main; these observations establish the product patterns to work from.

| Area | Observed design and flow | Implication for this specification |
|---|---|---|
| Front page | Reads an active edition, parses its layout, resolves article IDs, assigns display modes, and renders varied blocks in a responsive newspaper grid | Preserve lead-story hierarchy and mixed newspaper modules; exact layout/data interfaces still need to be defined |
| Sections | Navigation changes the category; the edition JSON supports `frontpage` and category-keyed layouts | A section is its own newspaper view. India is not an extra curated widget inside World. Final route paths remain undecided. |
| Article reading | Public article destination renders a headline, summary, byline, time, full Markdown body, images/captions, and a source sidebar | Preserve sustained reading and source access. Do not turn every article into a short bullet briefing. |
| Editorial writing | Category-specific AI profiles include India and an explicit Opinion writer; the layout has opinion modes | Preserve the content breadth. Define news/opinion labeling and truthful AI bylines rather than implying real human writers. |
| Publisher/cluster data | Scraper-oriented publisher entry points and source selectors; samples group source reports into clusters | RSS ingestion is a planned evolution of the upstream collection mechanism. Preserve coverage→cluster→article intent, but do not assume the old scraper contract already supports RSS/live news. |
| Pipeline history | The pull-model commit removed reader-side trigger/admin workflows. Historical `5c5ddf0^:HANDOFF.md` describes synthesis moving into the separate worker and a source-field integration mismatch. | Historical notes explain intent and contract risks; they are not active instructions, proof of a fixed pipeline, or authorization to edit the worker. |
| Ancillary features | Email sign-up/login/logout, profile name editing, and themes have source implementations | Review these for continuity rather than exclude them automatically. Login/signup copy also mentions histories, preferences, subscriptions, and archives without corresponding implemented flows in this tree. |
| Live/briefing additions | Compact/briefing layout modules exist; a continuously updated live-news contract and RSS schedule are not established | Keep the secondary text catch-up feature and live news distinct from full edition generation; specify each integration explicitly. |

Source review also found legacy credential-handling concerns recorded in Q-013. No live access or credential validity checks were performed, and no credential values are copied into these documents.

## Assumptions and gaps

The core product direction is clarified in DEC-007–DEC-009. Reader hypotheses and detailed behavior still need review and validation.

- Newspaper reading is primary, India has its own page, and catch-up is a secondary text column. Exact section/briefing selection and live eligibility/lifecycle remain to specify; the evolving live-page model is accepted in DEC-016.
- Intended publishing is fully automated, with complete editions every 12 hours. Exact schedule, live freshness, corrections, and missed-run rules remain open; operation is not verified.
- Edition lifecycle, source/provenance detail, and live interfaces remain open.
- Main's newspaper patterns are the product reference. Exact code, stack, and backend reuse remain open.
- No product research, usability results, or audience recognition results are claimed.
- Legacy claims of unbiased output or computational bias removal are not evidence and must not enter the new product promise.

Questions and their deadlines live in [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md).

## Progress

- [x] Inspect the current checkout, documentation, instructions, and available legacy snapshot.
- [x] Verify the approved logo assets with the existing repository check.
- [x] Initialize the eight documents and record the staged plan.
- [x] Recheck and present the Stage 1 starting-point audit.
- [x] Prepare the first Stage 2 concept draft and label proposals/research assumptions.
- [x] Study main's newspaper direction and revise the concept from the user's answers.
- [x] Review and polish the core product identity with the user (item 1).
- [x] Define and review the concrete product concept through both storyboard journeys.
- [x] Complete the product spec sheet.
- [x] Draft the product-facing brand rules for implementation and visual verification.
- [ ] Complete the frontend spec sheet and coordinated implementation handoff.
- [ ] Review the implementation-ready specification with the user.
