# Frontend spec sheet

Stage 6 defines the frontend and the interface the replacement publishing backend must implement. The launch boundary is DEC-019, publishing rules are DEC-021, and visual rules are in [BRAND-SPEC.md](BRAND-SPEC.md).

## Architecture and routes

Use Next.js App Router, React, and TypeScript, following the existing reader stack. Render public pages on the server for fast entry and shareable metadata. Use client code for navigation controls and live refresh. Place publishing access behind a server-only adapter. The adapter reads from the replacement backend. DEC-022 selects Docker Compose locally and Azure migration after local validation.

### Local backend and Azure migration

The Compose pilot runs separate Rust reader REST API, publisher REST API, and scheduler services, with PostgreSQL and a one-shot Rust migrator. The future Next.js proxy calls the reader API from a server-only adapter. Publish reader and publisher HTTP ports on loopback for development and keep PostgreSQL private. See [PILOT.md](PILOT.md) for the route contract, bootstrap steps, and pilot gates.

Appwrite remains a legacy export source for data worth retaining. Preserve imported public article IDs or record aliases and validate representative old URLs against the local stack. The new runtime has no Appwrite dependency.

For Azure, reuse the web and worker images and restore the PostgreSQL data to the selected Azure-hosted database. Validate available student credit, service eligibility, region, quotas, and estimated recurring cost before provisioning. Keep the local stack as the reference environment until the Azure smoke checks pass.

| Screen | Canonical route | Behavior |
|---|---|---|
| SCR-01 Front page | / | Show current edition, lead, grouped stories, delay state and independent catch-up. |
| SCR-02 Section | /section/{section} | Show the selected section from the current edition. Supported slugs in navigation order are world, india, politics, business, tech, sports, culture. Redirect known legacy category queries to the corresponding route. Unknown section slugs return 404. |
| SCR-03 Article | /article/{id} | Keep legacy article paths and preserve durable IDs. Show headline, summary when supplied, byline, date, full story, sources, correction history, and related live entry when available. |
| SCR-04 Live event | /live/{id} | Show status, summary, last substantive update, newest-first timeline, and related articles. |
| SCR-05 About | /about | Explain automated AI production, sourcing, and corrections in plain language. Link from the footer. |
| SCR-06 Unavailable | Requested URL | Return 404 for confirmed missing public content, 410 with a public notice for withdrawn articles, or 503 for temporary service failure when no verified cached view is available. |

Use the masthead as a link to the current front page. Use visible section navigation on wide screens and a keyboard-operable disclosure on narrow screens. Expose the active section and indicate Opinion in listings and article headings. Accounts, search, edition archives, and commercial flows are deferred.

**JRN-01.** Front page → section → article → related live event. The reader can return via the masthead or use browser Back. Preserve scroll on ordinary back navigation where supported.

**JRN-02.** Shared article → sources or related live event → current front page. Edition rollover leaves the article URL intact. A withdrawn article retains its URL and notice.

## Shared components

| ID | Component | Inputs and behavior |
|---|---|---|
| CMP-01 | Masthead and navigation | Current route, optional edition time and delay status. Implements BR-001, BR-002, BR-006. |
| CMP-02 | Edition grid and story card | Ordered groups of article cards from one edition. Lead appears first in both DOM and visual order. Image and summary are optional. |
| CMP-03 | Article and source list | Article detail, ordered source metadata, correction notices, related live reference. Render restricted Markdown without raw HTML. Omit invalid optional links and media. |
| CMP-04 | Live timeline | Live event, current summary, updates, source links and related articles. A refresh updates the summary and offers a labeled control for new entries while the reader is below the newest entries. Preserve focus and reading position. |
| CMP-05 | Catch-up | Optional briefing and freshness state. Show up to five items after the lead group on narrow screens and alongside the grid at 1024px and wider. |
| CMP-06 | Publication notice | Kind, message, optional timestamp and retry action. Cover delayed, stale, ended, error and withdrawn states with visible text. |

## Publishing data contract

These are frontend-facing shapes. The adapter maps verified upstream data to them and can use fixtures before integration. IDs are nonempty opaque strings, stable across revisions. Timestamps are ISO 8601 UTC strings. Serialize them in time elements and localize for display. Arrays are present even when empty. Fields marked optional may be omitted. Links and images accept validated HTTP or HTTPS URLs. Internal destinations are generated from typed IDs.

| ID | Record | Required fields and optional fields |
|---|---|---|
| DATA-01 | Edition | id, scheduledAt, publishedAt, groupsBySection. Keys include frontpage and all seven section slugs. Each value is an ordered list of groups with id, optional heading, and ordered article cards. Frontpage has a lead card. Active edition response includes isDelayed, computed against the latest scheduled slot. |
| DATA-02 | Article card and detail | Card has id, headline, kind as news or opinion, publishedAt, optional summary and image. Detail extends card with sectionSlugs, bodyMarkdown, publicationByline, positive integer revision, updatedAt, sources, corrections and optional relatedLiveId. |
| DATA-03 | Source, image and correction | Source has id, publisher and URL, with optional title and publishedAt. Image has URL and alt, with optional caption and credit. Correction has id, publishedAt and plain-text note. |
| DATA-04 | Live event | id, headline, summary, status as active or ended, publishedAt, updatedAt, positive integer revision, updates and related article cards. Each update has id, publishedAt, text and supporting sources. Order updates newest first, with ID as tie-breaker. |
| DATA-05 | Catch-up | id, updatedAt and up to five ordered items. Each item has id, headline, summary and optional target with kind as article or live and an ID. Retain upstream editorial order. |
| DATA-06 | Read result | A tagged result with kind as ok, missing, withdrawn, or unavailable. Ok carries validated data and fetchedAt. Withdrawn carries headline, withdrawnAt and public notice. Unavailable may carry last validated data, its fetchedAt and retryAfterSeconds. A definitive withdrawal takes precedence over cached content. |

Fixture examples should include a published slot delayed past cutoff, a corrected article, a withdrawal, an ended event, and a partial briefing. Treat a missing required record as an upstream error where a valid publication is expected. An absent optional briefing is a legitimate empty state. Legacy bare source URLs lack publisher and revision metadata. Validate the legacy export mapping and source backfill before cutover.

## Fetching, caching and states

- Provide independent adapter reads for active edition, article by ID, live event by ID, and current catch-up. A page can render when an optional read fails. Preserve the last validated edition as a unit. Validate atomic completeness, prevent version rollback, and purge affected cached content on correction or withdrawal.
- Use a 60-second server revalidation interval as a fallback. Prefer explicit upstream invalidation for publication, correction, and withdrawal. Confirm that capability before launch. Keep all service credentials and publishing settings server-side. Use read-only access for the reader. The legacy browser config route is outside the launch route set.
- On visible pages, refresh active live coverage and catch-up at 60-second intervals and on return to the tab. Stop polling for ended events until the reader reloads. On temporary failure, retain the current data and label it when it exceeds two refresh intervals since the last successful validation. Preserve original editorial timestamps. Stop polling hidden tabs.
- During initial loading, reserve space for the lead and text. An optional image, list, or related link can be omitted. For a confirmed missing record show recovery links to the current front page. For a temporary error offer retry. While an edition is overdue, display the previous edition and a delay notice.

## Accessibility, performance and privacy

- Implement BR-003 through BR-011. Use semantic landmarks, a skip link, one page-level heading, visible focus, keyboard disclosure controls, accessible image alternatives, and text status labels. Announce newly available live entries without moving focus. Verify reflow at 320px and 200% zoom, reduced motion, reading order, and keyboard navigation.
- Preload only fonts needed above the fold, render image dimensions to reserve space, and lazy-load below-the-fold images. Check a cold-cache mobile run on the front page and article. Target LCP ≤2.5s and CLS ≤0.1. After launch, evaluate INP ≤200ms at the 75th percentile where measurement is available without persistent identifiers.
- Use same-origin reader requests, self-hosted fonts, and image hosting or proxying under project control. Source pages open when the reader chooses a link. Use aggregate measurement only. Confirm operational log fields, retention and production configuration before cutover.

## Requirements and acceptance

| Requirement | Coverage | Acceptance check |
|---|---|---|
| FE-01 Present a complete current newspaper | PRD-002, PRD-011 · JRN-01 · SCR-01–02 · CMP-01–02 · DATA-01 | AC-01 Simulate incomplete, delayed and out-of-order editions. The current valid edition remains intact until its complete successor publishes. |
| FE-02 Preserve article identity and provenance | PRD-005, PRD-008, PRD-009, PRD-014 · JRN-01–02 · SCR-03, SCR-05–06 · CMP-03, CMP-06 · DATA-02–03, DATA-06 | AC-02 Open a shared link before and after rollover. Check Opinion, corrections, sources, withdrawal, missing and transient failure separately. |
| FE-03 Follow developing news | PRD-012 · JRN-01–02 · SCR-04 · CMP-04 · DATA-04 | AC-03 Add a verified update during reading. Preserve focus, display new content and timestamps, then verify ended and stale states. |
| FE-04 Keep catch-up secondary | PRD-013 · SCR-01 · CMP-05 · DATA-05 | AC-04 Check narrow and wide placement, zero to five items, and refresh failure with existing content. |
| FE-05 Verify the reading experience | BR-001–011 · all screens · CMP-01–06 | AC-05 Check keyboard, zoom, long headlines, responsive widths, and performance budgets. Confirm browser payloads exclude publishing credentials. |

## Coordinated implementation handoff — Stage 7

Use the design branch as the build base. Start with fixture data in the shared reader interface and retain the approved assets. Use legacy main as a source reference. The paths below assign ownership for the proposed build. The frontend integrator owns shared contracts, route conventions, and integration changes. Contributors propose contract changes to the integrator before changing dependent code.

| Task and owner | File boundaries | Dependencies and acceptance |
|---|---|---|
| TASK-01 Frontend integrator | Root framework config and package files, src/app/layout.tsx, src/lib/reader/contracts.ts, src/lib/reader/fixtures.ts | First. Establish the shell, shared types, fixture adapter and CI verification. Cover success, missing, unavailable with and without cached data, withdrawal, delay, correction, ended live and partial catch-up. |
| TASK-02 Brand and layout | src/app/globals.css, src/components/shell/, src/components/notices/ | TASK-01. Implement BR-001–009, CMP-01 and CMP-06. Verify keyboard, responsive masthead and text status treatments in AC-05. |
| TASK-03 Edition and section | src/app/page.tsx, src/app/section/, src/components/edition/, src/components/catch-up/ | TASK-01. Implement PRD-002, PRD-006, PRD-011 and PRD-013 through FE-01 and FE-04. Cover JRN-01, SCR-01–02, CMP-02 and CMP-05 with DATA-01, DATA-05 and DATA-06. Run AC-01, AC-04 and the responsive portion of AC-05. |
| TASK-04 Articles and provenance | src/app/article/, src/app/about/, src/components/article/ | TASK-01. Implement PRD-005, PRD-008, PRD-009 and PRD-014 through FE-02. Cover JRN-01–02, SCR-03 and SCR-05–06, CMP-03 and CMP-06, DATA-02–03 and DATA-06. Run AC-02 and AC-05. |
| TASK-05 Live coverage | src/app/live/, src/components/live/, src/app/api/live/ | TASK-01. Implement PRD-012 and FE-03 for JRN-01–02, SCR-04, CMP-04 and DATA-04. Run AC-03 and AC-05. |
| TASK-06 Backend and reader integration | compose.yaml, service Dockerfiles, backend/, backend/migrations/, src/lib/reader/server/, src/app/api/catch-up/ | TASK-01. Build and boot the local stack, implement DATA-01–06, ingest fixtures, exercise publication and cache invalidation, and verify AC-01–05. |
| TASK-07 Release verification | Acceptance fixtures and checks under tests/ and the release checklist in this specification | After TASK-02–06. Verify launch scope, BR-001–011, all journeys, and expected HTTP outcomes at the deployment edge. Record evidence and obtain sign-off before cutover. |

TASK-02–05 can proceed against TASK-01 fixtures. TASK-06 implements the replacement publishing backend against DATA-01–06. TASK-07 owns integrated validation, with the frontend integrator resolving conflicts. These roles identify ownership for later assignment.

### Legacy import and integration verification

| Area | Legacy evidence | Integration requirement |
|---|---|---|
| Article identity | /article/{id} reads the Appwrite document by its ID. | Preserve that ID for migrated stories or resolve it through a stable legacy-to-canonical mapping. Compare a representative set of existing public links before cutover. |
| Edition publication | Legacy queries select one edition document and render a category-keyed layout. | Verify one atomic active pointer, all required section groups, scheduled and actual timestamps, and protection against delayed runs replacing newer editions. |
| Source attribution and revisions | Legacy article sources are URL strings. Reader queries can collapse backend errors into missing content. | Map or backfill publisher and revision data, and distinguish missing, withdrawal, and temporary failure. Confirm authoritative correction and withdrawal signals. |
| Live and catch-up | The inspected reader provides no corresponding upstream contract. | Confirm event and briefing reads, revisions, update timestamps and freshness against DATA-04–06. |
| Security and invalidation | Q-013 records legacy credential-handling concerns. | Use read-only server credentials. Confirm invalidation propagates to the page cache and edge. Exercise correction and withdrawal with a previously cached story. |

### Release gate

Run build, lint and type checks, then route and acceptance checks with fixtures and a staging publisher. Verify the latest stable Chrome, Safari and Firefox on desktop and Safari and Chrome on mobile. Exercise the brand viewport checklist, keyboard navigation, zoom, and the performance targets. Verify HTTP status and cache behavior on the deployed staging path, including legacy URL resolution and removal of withdrawn text from cached public views. Check that no publishing secrets or persistent reader identifiers reach the browser. Record outstanding failures and upstream confirmation before an Azure cutover.

## Implementation-readiness checklist

- [x] Concept reviewed and settled with the user.
- [x] Complete product requirements and brand application rules.
- [x] Every core screen, journey, interaction, and applicable state specified.
- [ ] Shared interfaces and exact data contracts complete; upstream gaps resolved.
- [x] Responsive, accessibility, performance, privacy, and integration requirements testable.
- [x] Core reader requirements traced to acceptance checks.
- [x] Tasks, dependencies, owner roles, file boundaries, and integration responsibilities drafted.
- [ ] Optional/deferred scope explicit; no implementation-blocking questions remain.
- [x] Validation plan and release criteria recorded.
- [ ] User has reviewed the implementation-ready specification.
