# Product idea and product spec sheet

Status: **Stage 2 — reviewing and polishing the existing decisions with the user, one topic at a time. Stage 3 has not started.**

This file develops the concrete product idea and will later become the complete product spec sheet. The user has confirmed the newspaper experience, an India section/page, automated AI production, complete editions every 12 hours, live news, and a secondary text catch-up column. The first-release boundary is accepted in DEC-019. Detailed behavior still requires concept review and specification.

## Reviewed foundation — core product identity

The user has asked to understand and polish what is already decided, one topic at a time, before moving to Stage 3 (DEC-011). Confirmed directions remain confirmed; this review checks wording, implications, and consistency without treating unresolved details as decisions.

**Reviewed wording:** “Red Letter is an international English-language digital newspaper, with a front page, distinct news sections, and complete articles.”

The reader experience centers on discovering the lead stories, browsing sections, and reading full newspaper articles. Main's publication structure is the reference. Exact page composition, category taxonomy, article-length rules, and navigation behavior are not settled by this sentence.

The user accepted this description and asked to continue (DEC-012). Item 1 is reviewed. This does not mark the whole concept, release scope, or later specifications reviewed.

## Reviewed direction — audience and sections

The confirmed audience direction is international English readers, primarily under 30. India has its own country page/section within that newspaper. Other country pages are a possible later expansion rather than a first-release commitment.

The reviewed section lineup is **World, India, Politics, Business, Tech, Sports, and Culture** (DEC-013). The user retained main's sections and moved World before India. Main's original India-first order remains a historical reference, not the required product order. Exact section selection rules, routes, and responsive navigation remain for later specification.

Audience and sections are reviewed. Publishing, live news, catch-up, and brand application remain separate review items.

## Article/content review — opinion inclusion confirmed

The established direction is full, AI-produced newspaper articles synthesized from gathered and clustered coverage. A cluster groups source reports about the same event or issue for production; it is not a proposed extra reader-facing section. The reader opens the resulting article. Exact grouping, synthesis, and publication rules remain open.

Working presentation proposal: articles explain the development and relevant context, identify AI production, and provide links to original coverage using actual source metadata. Source links help readers inspect the inputs; they do not establish guaranteed accuracy or consensus. Detailed citation and disagreement rules require later specification.

The user confirmed opinion articles for the first release (DEC-014), clearly distinguished from news reporting. This retains main's capability without adding an Opinion navigation section to the reviewed lineup. Detailed presentation, bylines, and source rules remain for specification; no human authorship or review is implied.

## Reviewed direction — continuous gathering and publishing

The user plans a continuous stream of RSS feeds from hundreds of publishers to monitor and scrape publisher sites. Incoming headlines alone are the intended inputs for clustering every 20 minutes (DEC-015). This interval describes cluster processing, not a guaranteed live publication delay, scraping interval, frontend polling interval, or article-generation interval.

The output includes live coverage of important individual developments between complete newspaper editions every 12 hours. The evolving event-page format and links to full articles are accepted in DEC-016. Importance criteria, detailed lifecycle, and publication timing remain open in Q-014. Retrieval of source bodies and the evidence used for synthesis must be specified: headline-only clustering does not establish headline-only article writing. These are planned capabilities, not verified operational services.

### Reviewed live format — evolving event pages

DEC-016 records the user’s acceptance of one evolving live page per selected important developing event. A concise current summary provides context, followed by short timestamped, source-linked updates with the latest first. Full synthesized newspaper articles remain the fuller reading experience and can link to the related live page; the live page can link back to those articles when available. Ordinary stories do not automatically receive live pages.

The reader can return to one destination and see what changed. The alternative of generating a new full article for each small development risks repetitive articles and fragmented context. This is a product-design judgment, not an established reader-research finding. [The Guardian's World page](https://www.theguardian.com/world/all) illustrates live coverage coexisting with regular articles; it is a reference example, not evidence of Red Letter's implementation or effectiveness.

Only a substantive new development should produce a live update; a clustering run or duplicate headline alone should not. Timestamped updates should use retrieved supporting coverage, not invent details from headline matches. Source sufficiency, update admission, importance criteria, corrections, stale/ended coverage, and refresh behavior remain to specify in later stages. The reader-facing model is accepted; detailed implementation requirements and the complete concept are not yet approved.

## Reviewed direction — secondary text catch-up column

DEC-009 confirms a short text briefing as a secondary newspaper feature. DEC-017 records the accepted compact overview of roughly five important stories across the publication, each with a headline, one or two sentences explaining the development, and a link to the corresponding full article or live page when available. Five is an approximate target, not a fixed requirement; exact limits and shortfalls remain to specify.

The accepted freshness model reflects the latest available important coverage rather than remaining frozen to the twelve-hour edition. Display a truthful last-updated time. The brief answers “what should I know now?” while a live event page records successive developments in one event and the newspaper supplies full reading. A briefing refresh is not promised on every twenty-minute cluster run. Selection rules, source dependencies, partial/stale behavior, and refresh triggers remain open.

On wide screens, the briefing is a side column; on narrow screens it becomes a compact block in the newspaper flow. Exact placement and hierarchy are for the later frontend/brand specification. No audio, personalization, standalone briefing page, or new navigation section is proposed. The user accepted this model after the fictional illustration. It does not alter the agreed edition cadence or approve exact layouts and refresh intervals.

### Illustrative catch-up example — fictional content

This is a content illustration, not a screen design or a factual news report. All events are invented. Times are illustrative, not selected edition clocks or a refresh promise. Three items are shown for brevity; the proposed count remains roughly five.

At 08:00, the newspaper edition leads with a full article titled **“Rail strike talks enter final round.”** Later, an agreement is announced. At 11:15, the catch-up column might read:

> **Catch up**\
> Updated 11:15
>
> **Rail strike called off**\
> The union and rail operator have announced an agreement. Services are expected to resume this afternoon.\
> View live coverage
>
> **Coastal storm approaches land**\
> Authorities have opened shelters and suspended ferry services. The storm is expected to reach the coast tonight.\
> Read the full story
>
> **New student grant announced**\
> The programme will cover part of eligible students' tuition costs. Applications open next month.\
> Read the full story

The link labels are illustrative controls, not actual destinations. The 08:00 edition remains identifiable as that edition, while the catch-up reports newer available developments without waiting for the next edition. Exact edition snapshot/correction rules remain open. Choosing “View live coverage” would open the accepted evolving event page for detailed updates; the catch-up itself stays brief. After this illustration, the user confirmed “yes okay i like”; DEC-017 is accepted at the concept level.

## Visual identity — reviewed and accepted

The approved Soft Pause wordmark and compact marks are inherited assets, not candidates for redesign. Use the supplied exports and canonical usage guidance in [BRAND-SPEC.md](BRAND-SPEC.md). Newsreader is the established face for editorial headlines and reading; Manrope is the established face for interface labels and controls. The existing palette includes Warm Paper, Printing Ink, Letter Coral, Soft Blush, and Editorial Crimson.

This walkthrough explains existing decisions rather than seeking fresh logo approval. Logo artwork, variants, and usage guidance are approved; the complete interface is not. Exact product typography scales, color roles/contrast, spacing, responsive placement, imagery, and theme support remain for Stage 5 after concept settlement. A supplied dark logo export does not itself commit the product to a dark theme.

### Review order

| Order | Topic | Review state |
|---|---|---|
| 1 | Core identity and newspaper reading experience | Reviewed; wording accepted in DEC-012 |
| 2 | Audience and subject/country sections, including India | Reviewed; World before India, remaining lineup retained in DEC-013 |
| 3 | Full articles, sources, and the role of clusters/opinion | Opinion inclusion reviewed in DEC-014; gathering revised in DEC-015; detailed source rules remain open |
| 4 | Automated production and complete editions every 12 hours | Gathering model and cadences confirmed; exact edition clocks/lifecycle remain open for Stage 4 |
| 5 | Live news as new product work | Reviewed; evolving event pages accepted in DEC-016; timing/lifecycle remain open |
| 6 | Secondary short text catch-up column | Reviewed; latest-coverage briefing accepted in DEC-017; exact limits/selection/refresh remain open |
| 7 | Established logo/typography and the boundary of their approval | Reviewed and accepted in DEC-018 |
| 8 | First-release scope, remaining proposals, and open questions | Reviewed and accepted in DEC-019 |

The order is a conversation guide, not a new feature list. Update this review state from actual user feedback; do not advance through several topics in one response or infer agreement from silence.

## Established starting direction

Red Letter is an **international English-language digital newspaper**, primarily for readers under 30. It gathers, clusters, and synthesizes coverage into full newspaper articles and complete editions. India has its own section/page; other country pages are a possible future expansion. DEC-007 clarifies and supersedes the earlier interpretation of India as one special-purpose column in DEC-005. Supporting source evidence is in [README.md](README.md).

The user wants to preserve the existing product direction on `main`. Its section-based newspaper, story hierarchy, full article reading, and source links are the product reference. Its old logo, fonts, unsupported impartiality claims, bugs, and incomplete features are not requirements to reproduce.

The intended process is fully automated and AI-produced. The user plans continuous RSS feeds from hundreds of publishers to monitor and scrape sites, headline-only clustering every 20 minutes, complete newspaper editions every 12 hours, and live coverage of important developments between editions. The source-registry format is unspecified; no Sheets integration is selected. This is confirmed product intention, not proof of an operational pipeline. No human review, guaranteed accuracy, or impartiality is claimed.

## Stage 3 storyboard — reader journeys

All stories, sources, and times below are fictional examples. The edition times illustrate a twelve-hour cadence. The publication timezone and exact schedule are open.

### Journey A — Open the newspaper and follow a developing story

| Screen | What the reader sees and does |
|---|---|
| Front page, 08:00 edition | The Soft Pause masthead sits above the edition label and section navigation. The reader scans the lead stories and chooses India. |
| India section | The section leads with “City begins trial of overnight buses.” The reader opens the headline to read the full report. |
| Full article | The report explains the trial and links to its sources. A related live page gives readers a place to follow developments during the trial. |
| Live event page, 14:20 | A current summary explains that the trial has expanded. Timestamped, source-linked updates show what changed and when. The original report is available under related coverage. |
| Return to the front page | The 08:00 edition is still identifiable. The catch-up includes a short note on the expansion, an updated timestamp, and a link to the live page. |

### Journey B — Open a shared article after the next edition publishes

| Screen | What the reader sees and does |
|---|---|
| Shared article, 20:15 | A reader opens the original story link on a phone and reads immediately. The page gives them the headline, publication time, article body, and source links. |
| Follow the development | The reader can open the related live page to understand how the story developed. |
| Browse the current newspaper | The reader opens the front page and finds the 20:00 edition. The shared link still opens the same article. |

The user approved both reader journeys on 6 December 2026 (DEC-020). The journeys establish how readers move between an edition, a full article, and live coverage. Article corrections, live-page closure, and catch-up refresh rules belong in the detailed specification.

## Stage 4 — Product specification

The edition rollover rule was approved by the user. The remaining rules below are product decisions made under the user's delegation (DEC-021).

### Content and sourcing

- A source report belongs to a publisher and has a canonical URL, headline, and discovery time. Keep the source publication time when supplied. A cluster groups reports about the same development. An article is a durable published story with its own identity, revisions, and supporting sources. An edition is a published layout of article references. Live events and catch-up briefings have independent publication histories.
- Monitor registered publisher RSS feeds continuously and cluster headlines every 20 minutes. Deduplicate repeated URLs and syndicated copies. Use retrieved source material and attributable primary evidence for synthesis. Hold coverage when the available evidence cannot support the claims. Keep developing facts attributed and qualify unresolved claims.
- Assign stories to sections by subject. Include stories in India when India is materially central to the reporting. A story may appear in multiple relevant sections through one URL. Clearly label Opinion in listings and on the article. Use a publication byline and disclose automated AI production without implying a named human writer or reviewer.
- Show the publisher and link for each supporting source. Include source titles and dates when available. Attribute disputed and consequential claims in the article where readers need to evaluate them.

### Editions and recovery

- Schedule editions for **00:00 and 12:00 UTC**. Use the scheduled slot as the normal editorial cutoff. Coverage received after cutoff belongs to the next edition unless it warrants live coverage or corrects a material error. Show the actual publication time, localized for the reader.
- An edition is complete when the front page has a lead story, every launch section has a valid layout with eligible coverage, and every required story reference resolves to a publicly readable article. Previously published stories can fill a section when still relevant. Keep their original timestamps.
- Publish the full edition together. Keep the current edition visible during an incomplete run and retry every 20 minutes until publication succeeds or the next scheduled slot starts. Publish each slot at most once and prevent a delayed run from replacing a newer edition. Show a short delay notice while the current edition is overdue for replacement.
- Keep article URLs stable across editions. Correct material errors on the same URL with a timestamped note explaining what changed. If a story is withdrawn, leave a notice at its URL and remove its references from active layouts and briefings. Apply corrections to affected live entries and summaries too.

### Live coverage and catch-up

- Open a live page when an ongoing event has significant public impact, a verified development, and a reasonable expectation of further substantive developments. Give each event one stable page. Publish source-linked updates when evidence supports a meaningful change. Attribute conflicting accounts and hold unsupported updates.
- Close live coverage when the event resolves or after 24 hours without a verified substantive update. Keep the timeline available with an ended label and the time of the last update. Resume the same page if significant new developments warrant renewed coverage.
- Show up to five distinct catch-up items, ranked by public importance and then recency. Each has a headline, one or two sentences, and a link to related Red Letter coverage when available. Reevaluate when an eligible story or live update publishes or is corrected. Change the briefing timestamp when its content changes.
- Keep the last verified briefing visible during a refresh failure and label it if its data is stale. Render fewer items when coverage is limited and omit the module when there are no verified items. Use a secondary column on wide screens and an in-flow block on narrow screens.

### Access, privacy, and acceptance

- Reading is free and public. Apply the other launch boundaries in DEC-019. Keep measurement to aggregate audience and operational counts, without third-party trackers or persistent reader identifiers. Technical logging, retention, and data contracts belong in Stage 6.
- Verify that a failed edition run preserves a readable front page, a delayed run cannot replace a newer edition, shared story links survive rollover, and corrections propagate to affected public surfaces. Verify that live and catch-up timestamps reflect published changes and that the interface distinguishes delayed, unavailable, and ended states.
- Delivery depends on the upstream pipeline providing stable identities, source metadata, publication states, and timestamps. Stage 6 will establish exact interfaces and deployment validation.

## Working concept

**Core direction confirmed by the user:** a newspaper built for the web, with a recognizable front page, subject and country sections, full stories, complete scheduled editions, and live developments. A short text catch-up column sits alongside the main newspaper experience.

The publication should invite browsing across stories and sections and sustained reading. Catch-up is a secondary convenience. The former catch-up-first proposal in DEC-006 is superseded; its small-release exclusions are withdrawn where they conflict with this direction.

### Continuity with main

The read-only study used local `main` at `3f7f4f2da59d3064112004943f4638c570738b75`, including the active homepage/renderers, section navigation, article pages, models/queries, writer configuration, and relevant commit history. No branch was switched and no legacy utility was run.

| Existing product pattern | Evidence in main | Treatment in the revised concept |
|---|---|---|
| An edition with a date/number and an editorial front page | `src/app/page.tsx`; `FrontpageEdition` | Preserve the publication/edition identity and editorial hierarchy; new cadence is every 12 hours |
| Lead package, briefings, features, opinion, and compact columns | `src/components/BlockRenderer.tsx`; `src/types/article.ts` | Preserve the varied newspaper composition as the reference; exact modules and layouts are specified later |
| India, World, Politics, Business, Tech, Sports, Culture navigation and section layouts | `src/components/Navigation.tsx`; category-keyed `layoutData` in `src/app/page.tsx` | Retain these sections with World before India (DEC-013); India has its own page/section; routes and selection rules remain open |
| Full narrative articles and category-specific AI writer profiles | `src/app/article/[id]/page.tsx`; `src/config/payloadData.json` | Preserve newspaper-style reading and subject-aware writing; actual quality is not established by prompts |
| Opinion writer and opinion presentation | Opinion profile; `OPINION_COLUMN` and `OP_ED` | Retain opinion in the content-model discussion, distinct from news; exact release treatment and bylines still need rules |
| Sources alongside the article | Article page; `ArticleDocument.sources` | Preserve a reader-facing path to original coverage; improve the specification of truthful disclosure and missing metadata |
| Accounts/profile and theme support | Authentication/profile routes; `ThemeProvider` | Carry forward as existing capabilities to review, not automatic exclusions or proof of unimplemented promises |
| Continuous RSS ingestion and live news | Not implemented in the inspected reader tree | New user-confirmed pipeline/product direction; require explicit backend interfaces rather than assumed legacy support |

“Curated editions” describes the automated selection and placement of newspaper stories. It does not require a separate curated feature inside the World section, nor imply human curation.

The user explicitly confirmed that live news is new work in the current product definition (DEC-010). Preserve main's newspaper direction while defining the live experience and its interfaces from the ground up. DEC-016 subsequently settles its evolving event-page format; placement and routes remain open.

### Reader and situation

Confirmed direction: international English readers, primarily under 30, browsing a digital newspaper. India is a country section/page in that publication. An Indian readership percentage is not a coverage quota.

Working reader hypothesis: a reader wants to see the lead stories, explore a subject or country section, read full accounts, and check new developments. Visits can range from a quick scan to a sustained reading session on a phone or larger screen. Familiarity with countries, institutions, and prior developments varies.

The under-30 direction does not justify slang, assumed political views, or a presumption that every reader wants only short content. Comfortable reading and explanation should serve both a brief visit and a longer session.

### Need and research assumptions

The proposed reader need is: **“Give me a newspaper I can browse and read online, with full stories, context, original sources, and a way to see what has developed since the edition.”**

These are hypotheses to investigate, not research findings:

- Overlapping reports can make a story feel repetitive while still leaving important context unclear.
- Editorial hierarchy and familiar sections can help the reader discover a range of stories and choose where to read deeply.
- Scheduled editions can provide a coherent publication while live news serves developments between those editions.
- Explaining terms and circumstances can make international reporting more accessible across countries.
- Source links can help a reader inspect the original reporting, while a source list alone does not prove that every statement is supported.

### Promise and differentiating value

Working promise: **“An international newspaper with readable stories, familiar sections, and live developments.”**

The value being specified is a complete newspaper experience supported by automated gathering, clustering, synthesis, and editorial placement. Full stories provide context and a path to sources; scheduled editions organize the publication; live news covers developments between editions; the optional quick scan is served by a secondary text column. RSS ingestion is a production mechanism, not a reader task.

This is a proposed reader benefit, not a claim of superiority over other publications. Success will need to be judged through reader understanding and usability, rather than assuming that AI synthesis automatically improves reporting.

### How coverage, clusters, stories, editions, and live news relate

The following meanings are proposed so we can discuss one concrete model. Publication/update rules will be specified in Stage 4 after concept settlement.

| Form | Proposed meaning | Relationship and reader role |
|---|---|---|
| Source coverage | Original reports or other identified source material | Inputs to a cluster; original destinations available from the story where supported by actual data |
| Topic cluster | A bounded group of coverage about the same event or developing issue | Intended grouping uses incoming headlines alone every 20 minutes. Retrieval/synthesis rules remain open. A broad category is not itself one cluster. A standalone cluster explorer is not proposed; a live event page, if selected later, is a separate reader experience. |
| Synthesized story | A published, readable article drawing on coverage in a cluster | Explains the development and relevant background. Source disagreements and unresolved points should be represented where the evidence supports them, rather than silently presented as consensus. |
| Complete newspaper edition | A published arrangement of stories across the front page and sections, identified by publication time and edition identity | Intended every 12 hours. Exact clocks/timezone, snapshot rules, story reuse, and missed-run behavior remain to specify. Selection and placement are automated. |
| Subject/country section | A reader-facing newspaper page or section with its own relevant coverage and hierarchy | India has its own page. The existing subject sections are the baseline; future country expansion is deferred. |
| Opinion/editorial article | An explicitly distinguished argument or interpretation rather than a news account | Confirmed for the first release in DEC-014; main supports this content type. The twelve-hour interval refers to complete editions, not an opinion-only schedule. |
| Live news | An evolving page for each selected important developing event | Accepted current summary, latest-first timestamped source-linked updates, and links to full articles when available. Importance criteria, publication latency, and update/correction/ending behavior remain open. |
| Catch-up column | A secondary short text overview of latest important coverage | Accepted roughly-five-story target, headline plus one or two sentences, links to full/live coverage, and a truthful last-updated time. Side column on wide screens, compact block on narrow screens; exact placement, limits, selection, and refresh remain open. |

Production relationship: **continuous RSS discovery and publisher-site monitoring/scraping → headline-only clustering every 20 minutes → article synthesis and automated selection/placement → complete editions every 12 hours**, with live coverage of important developments between editions. This expresses intended relationships, not a settled scraping order or a guarantee that each cluster produces an article. Retrieved evidence, synthesis timing, and exact publishing contracts remain to define; evolving event pages are the accepted live format. Cluster processing and edition publication have separate cadences; live publication has no agreed latency yet.

### Main reader journey

Main journey, following the clarified direction; detailed interactions remain proposed:

1. Enter the newspaper's front page and identify the current edition and lead stories.
2. Browse the editorial composition, move to a subject section or the India page, and choose a story.
3. Read the full article, with its category/content type, publication information, sources, and accurate AI-production disclosure.
4. Return to the newspaper or section and continue reading across its coverage.
5. Check live developments when desired, or use the secondary text catch-up column for a brief overview.

Direct-entry journey: open a public story link, understand the story without prior navigation, inspect its sources, and discover the newspaper or its relevant section for further reading. A story must not depend on having first visited the homepage.

Live-entry journey: inspect the latest developments and their timestamps, then follow the available path to a full story or original coverage. The exact destinations depend on the live-news content contract; a completed synthesized article is not assumed for every incoming item.

### Accepted first-release boundary

Launch with free public reading, a light theme, and durable article links across edition changes. Defer accounts and profiles, a browsable edition archive, site-wide search, subscriptions, paywalls, and ads. Review dark mode during screen design and include it only if it is ready across the reading experience. Stage 3 will review the complete concept through reader journeys.

| Inclusion | Reader purpose | Unresolved dependency |
|---|---|---|
| Front page with newspaper hierarchy and edition identity | Browse the publication and its lead stories | Automated layout/selection contract, every-12-hour schedule details, snapshot/update behavior |
| Subject pages and an India page | Browse the desired section with its own coverage | Section taxonomy, membership, layouts, and destinations |
| Public full newspaper articles, with appropriate news/opinion distinction | Read sustained accounts and share their destinations | Content types, byline rules, source metadata, publication/access rules |
| Live news between editions | Follow recent developments | New live-content pipeline and frontend contract |
| Secondary short text catch-up column | Scan important stories without displacing the newspaper | Selection, length, links, freshness, and responsive placement |
| Source/provenance information and an explanation of how Red Letter works | Inspect source coverage and understand automated production | Metadata and truthful disclosure rules; no human-review claim |

Confirmed future scope: additional country pages are a possibility, not a first-release commitment. New comments, subscriptions, reading-history tools, personalization, native apps, audio, or a cluster explorer are not authorized by this concept. DEC-019 and Q-004 record the launch boundary.

### Working requirement register

These IDs remain stable as the concept develops. Proposed entries are not implementable until their behavior, dependencies, and acceptance checks are completed in later stages.

| ID | Direction or proposed requirement | Status | Evidence/dependency |
|---|---|---|---|
| PRD-001 | Serve an international English-reading audience, primarily under 30 | Confirmed direction | FACT-004; DEC-005 and DEC-007 |
| PRD-002 | Make browsing and reading a digital newspaper the primary experience | Confirmed direction; core description reviewed; detailed journey pending | Q-001 resolved; DEC-007 and DEC-012 |
| PRD-003 | Help readers understand the development, context, and provenance of a story within that newspaper | Proposed reader promise | Reader/content validation; Q-006 |
| PRD-004 | Use RSS discovery/site monitoring and scraping → headline clusters → stories/editions, with important live developments between editions | Intended relationship confirmed; retrieval/synthesis/live rules pending | DEC-008 and DEC-015; Q-005 and Q-014 |
| PRD-005 | Support front-page/section browsing, full reading, direct story entry, and live entry | Reader journeys accepted | DEC-007 and DEC-008; Q-004 and Q-014 |
| PRD-006 | Provide India its own country page/section; defer other countries as possible expansion | Confirmed direction, superseding the column interpretation | DEC-007; Q-002 resolved at concept level |
| PRD-007 | Use the revised release inclusions above and preserve the core main-branch product patterns | First-release boundary accepted | DEC-007–DEC-009; Q-004–Q-006 |
| PRD-008 | Keep reading public and free, preserve article links across editions, and apply the ancillary scope above | Accepted | DEC-019; Q-004 |
| PRD-009 | Keep claims/disclosures consistent with actual production; do not guarantee accuracy or impartiality or imply unconfirmed human review | Inherited constraint | PROC-004; current user instruction |
| PRD-010 | Use fully automated AI production with continuous RSS feeds from hundreds of publishers to monitor and scrape publisher sites | Confirmed intended process; not operationally verified | DEC-008 and DEC-015; source registry/retrieval details in Q-005 |
| PRD-011 | Publish a complete newspaper edition every 12 hours | Cadence confirmed; UTC slots and recovery defined in DEC-021 | DEC-008; Q-005 |
| PRD-012 | Provide evolving live pages for selected important developments between editions: current summary, latest-first timestamped source-linked updates, and related full-article links | Reader-facing model accepted; lifecycle defined; contracts pending | DEC-008, DEC-010, DEC-015, DEC-016; Q-014 |
| PRD-013 | Provide a secondary latest-coverage text briefing: roughly five linked stories, headlines and one or two sentences each, with a truthful last-updated time | Concept accepted; product behavior defined; frontend placement details pending | DEC-009 and DEC-017; Q-012 |
| PRD-014 | Include opinion articles in the first release, clearly distinguished from news reporting | Confirmed inclusion; labeling and byline defined | DEC-014; Q-004 and Q-006 |
| PRD-015 | Cluster incoming coverage using headlines alone every 20 minutes | Confirmed intended input and cadence; lifecycle rules pending | DEC-015; Q-005; no live latency guarantee implied |

### Current discussion and review status

The user's answers resolve the leading newspaper experience, India as its own page, automated production, a complete edition every 12 hours, and text catch-up. The revised concept follows main rather than replacing its direction. Q-014 retains the remaining importance, timing, and lifecycle questions; the evolving live-page form is accepted in DEC-016. Content policies, exact schedule, and interfaces still need discussion at their scheduled stages. The user plans to build the automation pipeline; this phase records frontend integration needs without starting worker/pipeline implementation.

Before Stage 3, finish the user's requested one-topic-at-a-time review and polish of the existing decisions. Stage 3 will then make the refined concept reviewable through a clearly labeled sample storyboard and settle it with the user. No storyboard or full concept approval is claimed yet. Brand application rules and frontend implementation remain in their later stages.

## Full product specification to develop — Stage 4

| Section | Required coverage |
|---|---|
| Product requirements | Stable `PRD-` IDs, scope, rationale, status, and traceability |
| Content entities | Cluster/story/edition relationships, identity, ordering, and lifecycle |
| Publishing model | Actual automation/review responsibilities, selection rules, publication cadence if promised, and failure responsibilities |
| Freshness and changes | Published/updated times, version behavior, corrections, withdrawn material, and edition changes where applicable |
| Sources and provenance | What is shown, what the data supports, how disagreement/uncertainty is represented, and missing-data treatment |
| Reader access | Applicable access, account, sharing, commercial, or subscription rules; explicit inclusion or exclusion |
| Product policies | Voice, privacy, content boundaries, and relevant reader-facing integration rules |
| Release scope | Required, optional, deferred, and excluded capabilities with no implicit features |
| Success and acceptance | Observable product outcomes and links to frontend acceptance checks |
| Dependencies | Upstream capabilities, responsible owners, and blockers |

Details remain unresolved until their scheduled stage. An unresolved feature is neither included nor excluded by this outline.
