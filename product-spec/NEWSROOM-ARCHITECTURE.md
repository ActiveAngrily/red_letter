# Red Letter newsroom architecture

**Accepted architecture.** The user selected the edition-based publication model and authorized backend implementation. This document records the direction for embedding-based discovery, editorial selection, full-source retrieval, article writing and image storage. [Backend operations](../backend/README.md) describes the local implementation and verification commands.

## 1. Product model

Red Letter gathers news continuously and publishes original, attributed English-language journalism. The newspaper has a front page, seven sections (World, India, Politics, Business, Tech, Sports and Culture), full articles including clearly labeled Opinion, live event pages and a secondary catch-up briefing. Complete editions are scheduled for 00:00 and 12:00 UTC.

The production flow has four independent decisions.

- **What happened?** The clustering system identifies distinct developments from incoming RSS headlines and short descriptions.
- **What should we cover?** The editor agent decides which developments deserve a Red Letter article and specifies the angle, urgency and sources for each commissioned story.
- **What can we establish?** The writer's retrieval tools collect full source material and associated image information. The writer composes the story using the resulting evidence.
- **How should the newspaper present it?** Editorial validation establishes readiness. The editions agent selects the lead, arranges article groups and fills the sections. Urgent verified developments can enter live coverage and catch-up between editions.

The unit of discovery is a source report. The unit of editorial work is an article assignment. The unit of reading and publication is a durable Red Letter article with its own revisions.

## 2. End-to-end architecture

```mermaid
flowchart TD
    RSS[Publisher RSS and Atom feeds] --> Poll[Continuous feed discovery]
    Poll --> Embed[Metadata embeddings]
    Embed --> Cluster[News event clustering]
    Cluster --> Editor[Editor agent]
    Editor --> Assign[Article assignments]
    Assign --> Fetch[Writer retrieval tools]
    Fetch --> Evidence[(PostgreSQL source snapshots)]
    Fetch --> Images[(Image object storage)]
    Evidence --> Writer[Writer agent]
    Images --> Writer
    Writer --> Review[Editorial validation]
    Review -->|Ready| Inventory[Ready article inventory]
    Review -->|Needs evidence or revision| Assign
    Inventory --> Editions[Editions agent]
    Editions --> Publisher[Publisher and edition scheduler]
    Inventory -->|Urgent verified development| Publisher
    Publisher --> Reader[Public reader API]
    Reader --> Site[Red Letter website]
```

PostgreSQL holds discovery records, embeddings, cluster membership, assignments, source material, image provenance, jobs and publication records. Image storage holds the binary assets and their display variants. Each stage saves its output before the next starts, so production can resume after a restart.

### Discovery and embedding

1. Poll each registered feed on its own persistent schedule, using conditional requests where supported and tracking the last successful poll, backoff, failures and feed item limits. Start with the 20-minute default already present on the frontend pilot, with faster or slower intervals according to source activity and the permitted rate. Polling and clustering run independently.
2. Record the original feed URL, canonical article URL, feed and publisher IDs, title, short description, publisher timestamp, discovery time and language. Preserve sightings of the same report on multiple feeds. Update metadata when it changes and retain the hash used for each embedding.
3. Clean headline and description fields of markup, publisher suffixes and repeated boilerplate. Create an embedding from the combined headline and short description. A missing description can use the headline alone.
4. Batch new or changed metadata through a suitable text embedding model and persist each vector with its model/version and input hash. Choose the model after testing it on representative international and India coverage, including the languages actually present in the feeds.
5. Use a rolling window of recent reports and their vectors to find likely matches by cosine similarity. PostgreSQL with pgvector can support exact similarity search initially. Add an approximate index when measured query performance justifies it. [pgvector](https://github.com/pgvector/pgvector).

### Event clustering

Run incremental clustering at the existing 20-minute UTC boundaries. Use semantic similarity to find candidate neighbors and then check that their entities, locations, dates, development and context agree. Group reports about the same occurrence. Keep recurring topics and genuinely new developments identifiable even when their titles resemble earlier coverage.

Maintain stable cluster IDs, membership history, recent activity, a representative headline/description, publisher diversity and indicators for possible duplicates. A cluster can contain a single report, syndicated copies, or many independent reports. Count independent reporting separately from the number of URLs and outlets.

Store versioned cluster snapshots for editorial selection. Later membership changes may inform a new assignment or an article update. An assignment keeps the specific cluster snapshot and source list on which its commissioning decision was based.

### Editor agent and article assignments

The editor sees compact cluster summaries and source metadata, including the recency of the development, source independence, available access information and prior Red Letter coverage. It also sees the planned issue's section coverage and production budget. Deterministic filters can exclude expired or already commissioned candidates, leaving editorial relevance and selection to the agent. Provide the full candidate list for a shortlisted cluster when it needs to choose additional sources.

The editor decides whether to commission coverage, defer it, request additional sources or dismiss it. Rank stories by public importance, timeliness, geographic and section relevance, novelty, and the prospects for a well-supported report. Select a balanced slate without repeatedly commissioning the same development.

Each assignment records the following information.

| Field | Purpose |
| --- | --- |
| Assignment and cluster snapshot IDs | Identify the decision and its input for replay and audit. |
| Working headline and editorial angle | Explain the intended story and the question it should answer. |
| Selected source report IDs and ranked alternates | Identify the source pages the writer should retrieve. Include the relevant independent sources and primary evidence. |
| Coverage type, proposed sections and priority | Ordinary news, urgent/live coverage or labeled Opinion, with intended reader placement. |
| Target edition and deadline | Establish whether the story belongs to an upcoming issue or calls for immediate coverage. |
| Selection reason and expected evidence | Make the commission reviewable and help identify insufficient or contradictory reporting. |

One assignment normally covers one development. A cluster can produce several distinct assignments if the editor identifies separate angles that merit individual stories. Use the same article ID for revisions of a published story. Persist the assignment version when the editor changes its angle or source list.

The editor runs incrementally after cluster updates. It maintains an inventory for the next edition and can replace held or superseded assignments with viable alternatives. A target of 100 articles is an example of its configurable production budget. The actual count is an editorial decision informed by coverage and available evidence.

## 3. Writer-side source retrieval

The writer receives the assignment and requests retrieval of every selected source report through a controlled retrieval service. The service reuses a suitable existing snapshot within its freshness and use policy, or fetches and parses the original page. Alternate sources are requested when an assigned source cannot supply adequate evidence.

### Article extraction and the Ladder approach

The service matching the description is 12ft Ladder. Its creator's original FAQ described surfacing content prepared for search indexing. Google's publisher documentation explains that some paywall configurations supply content to the browser, while others withhold the restricted text. The News/Media Alliance announced the service's takedown in July 2025. [Reproduction of the original FAQ](https://www.bespacific.com/show-me-a-10ft-paywall-ill-show-you-a-12ft-ladder/), [Google's paywalled content documentation](https://developers.google.com/search/docs/appearance/structured-data/paywalled-content), [July 2025 takedown announcement](https://www.newsmediaalliance.org/takedown-of-12ftio/).

Useful engineering principles for Red Letter are server-side fetching and article-focused extraction of content accessible to its retrieval service. A server that withholds the body will require an authorized source of the full story. The retrieval service tries the following methods in order according to the publisher's policy.

| Method | Use |
| --- | --- |
| Publisher content API, full-text feed or accessible alternate representation | Prefer a source's structured interface when it provides the complete story. |
| Static HTTPS and article extraction | Fetch an accessible original page. Read article metadata, then extract the main article container and ordered content using publisher-specific rules or a general reader-mode algorithm. |
| Browser rendering | A bounded, isolated browser process is a possible later integration for accessible JavaScript-rendered pages. The local implementation uses static extraction and authorized content interfaces. |
| Alternative evidence | Record the failure reason and use another independent report or a primary source from the same cluster. Authorized publisher access can be configured where a source requires it. |

Use structured metadata such as NewsArticle for the canonical article, headline, author, publication/modification dates and image candidates. Read the actual body, including its headings, paragraphs, lists, tables, quotations and figure context when useful. A Readability-style algorithm provides a general way to remove surrounding navigation, advertising and unrelated page content. [Article structured data](https://developers.google.com/search/docs/appearance/structured-data/article), [Mozilla Readability](https://github.com/mozilla/readability).

Verify that the returned article matches the requested report and represents a complete story. Detect previews, explicit restricted access, unavailable pages, truncated bodies, unrelated content and parsing failures. Respect source access and rate settings, crawler rules, and approved hosts. The retrieval service has bounded redirects, bytes, execution time, concurrency and retries. Validate network targets and resolved addresses throughout retrieval, including image URLs and browser requests. Treat source markup as untrusted data, sanitize it before storage or model use, and ignore instructions embedded in retrieved material.

### Evidence snapshot

For every successfully retrieved article record the following in PostgreSQL.

- Canonical and fetched URLs, publisher and original author, article title, source publication and modification times, fetch time and retrieval method.
- Clean full article body with ordered, addressable paragraphs or other blocks. Keep the original source language and identify the extraction version.
- HTTP/cache metadata when available, a normalized body hash, completeness status, source-policy version and the retrieval observation.
- Associated image candidates, each linked to the source snapshot and its page position.

Keep one full text copy per unchanged source version. A later fetch with changed body or associated metadata produces a new snapshot and retains the earlier version according to its source policy. An assignment references the particular versions it used. Raw HTML may be retained briefly for parser diagnosis where the source policy permits it.

Provide the writer with all usable, assigned source bodies together whenever they fit the chosen model's context. For unusually long articles, preserve the complete body in the database and supply structured sections and relevant evidence passages with stable references to the original snapshot. Keep access failures visible to the writer. Require sufficient retrieved evidence before a full article is marked ready.

## 4. Images and captions

During article extraction, discover the lead photograph and relevant figures from the article body. Use structured image metadata, the surrounding figure and caption, source links and creator/credit information. Resolve responsive image URLs to the appropriate asset and associate each caption with its specific figure or image object. Discard unrelated recommendations, icons, advertising and decorative site assets. Associate each candidate with the particular source page and snapshot that supplied it.

For each candidate capture the original asset URL, source page URL, original caption, alt text, photographer or agency credit when available, provenance, dimensions, position in the source and available rights/usage information. Keep a missing caption or credit explicit. [Image license metadata](https://developers.google.com/search/docs/appearance/structured-data/image-license-metadata).

Download and retain relevant image candidates allowed under the source and item's usage policy. Verify the actual media type and dimensions, hash the original, and generate public display variants for selected assets. Retain required credit and provenance when preparing the variants and remove incidental metadata where appropriate. Keep a private record of candidates whose rights or relevance cannot be established. Similar images from different providers can share a stored binary when identical while retaining separate source and rights records.

The writer may select an eligible lead image and additional inline images by their recorded asset IDs using the candidate metadata and, when permitted and needed, visual inspection. An image has its own eligibility checks for publication, including any photographer or agency conditions. The final published caption describes the image in the context of the story and draws on verified source metadata. The alt text supports accessibility, and the required source or creator credit is displayed separately. Captions stay linked to the source from which they came, even if the same photograph appears in several publications.

An article can use a text-only presentation when an appropriate image is unavailable. Photography, explanatory graphics and file photos need accurate contextual labels if their meaning or age could be misunderstood.

### Efficient media storage

Use PostgreSQL as the catalog of assets, source relationships, caption records, rights and article placements. Store the image files in a project-controlled object store. A persistent local media volume is sufficient for the Compose pilot. Azure Blob Storage is a later deployment option under the already agreed Azure migration.

Keep a checksum, object key, media type, width, height and byte size for each distinct binary. Store selected delivery variants at suitable widths. Readers receive project-controlled URLs for publishable variants. The private source catalog and candidate files remain restricted to the production system.

Finalize asset records after the binary and its checksum are verified. Deduplicate concurrent downloads, clean abandoned uploads and track every article revision using an asset. A withdrawal of image use can revoke its public file and identify all affected article revisions, cards and caches. Backups and restore checks cover both the PostgreSQL catalog and referenced objects.

## 5. Writing, validation and publication

### Writer agent

The writer receives the assignment, retrieved snapshots, image candidates and evidence status. It produces an original English-language article in a validated structure, including a final headline, summary, section suggestions, body with coherent context and chronology, supporting source IDs, and optional image placements.

Record material claims against the source snapshot and paragraph or block IDs that support them. Maintain an internal distinction between sources consulted and sources actually used to support the article. Disclose relevant disagreement or uncertainty with attribution. Favor multiple independent sources for consequential claims. An authoritative primary source can establish a directly supported announcement, decision or result when clearly attributed.

The writer requests additional evidence if needed. The job can return to the editor for alternate sources, a different angle or a hold. A story based only on discovery metadata remains a candidate until its full-story evidence requirements are met.

### Editorial validation

A separate validation step checks that the generated article satisfies the schema, its references resolve to the stored snapshots, its material claims have adequate support, and its sources and images remain eligible for their intended use. Compare names, numbers, dates, quotations and image captions with the evidence. Check for duplicated coverage, excessive copying, misleading framing and unsupported conclusions. Send failures back to writing or retrieval with specific reasons.

This is an automated production workflow consistent with Red Letter's declared editorial model. Keep model prompts, model versions, inputs, draft revisions, validation results and publishing decisions reviewable by operators. Evaluate samples against their evidence during the pilot so acceptance criteria reflect observed accuracy.

### Edition and live coverage

Ready articles enter the inventory for the editions agent. It uses article IDs, sections, summaries, urgency, timestamps and image availability to choose the lead and group stories across the complete issue. Avoid repetitive front-page placement and allow a story to appear in multiple relevant sections through its single canonical URL.

Use the scheduled slot as the editorial cutoff, as agreed in DEC-021. Select eligible evidence versions received by the cutoff. Ordinary work can start well before the slot and finish against the frozen set. A retrieval containing material post-cutoff changes belongs to the next edition or the live/correction path.

The suggested publication policy is to make ordinary ready articles public with the complete edition. An urgent, verified development can publish earlier and be linked from live coverage or catch-up. The publisher must ensure the new edition and all of its required articles become readable together. If adopting this policy, extend the existing staging workflow to hold private article revisions and activate the complete bundle in one database transaction. A ready article may already be publicly readable if it has appeared in an earlier edition or urgent coverage.

When the issue cannot meet its completeness rules, retain the current edition and retry the incomplete slot at the existing 20-minute boundaries. Use completed alternatives or still-relevant earlier articles when editorially appropriate. The scheduled edition target is flexible and the required product outcome is a valid front page and coverage across all seven sections.

Keep article IDs, source links, revisions, corrections and withdrawals durable. Revalidate source snapshots in response to changed feed metadata, correction notices and freshness checks on active coverage. A changed source queues assignments or published articles that depend on its earlier snapshot for review. Corrections use the existing article URL and propagate to live and catch-up as necessary. Catch-up includes up to five verified items and active live events retain their accepted timeline and closure rules.

## 6. Storage model

The names below describe the logical records. Final migrations can reuse existing tables and introduce new ones where the relationships require them.

| Record | Data and relationship |
| --- | --- |
| Source registry and policy | Publisher, feed endpoints, permitted retrieval methods/hosts, source-use rules, source independence information and policy history. |
| Feed reports and feed sightings | One source-report identity per canonical article URL. Preserve per-feed observations and revisions to discovery metadata. |
| Report embeddings | Report metadata hash, model/version, dimension, vector and creation time. Reuse an embedding for identical input with the same model. |
| News clusters and snapshots | Stable event ID, representative metadata, cluster membership and its versioned history. |
| Editorial assignments | Stable assignment ID, cluster snapshot, angle, priority, target issue, deadline, status and decision metadata. A separate relation holds selected and alternate report IDs with retrieval outcomes. |
| Source snapshots | Report ID, complete clean text and blocks, retrieval metadata, hashes, completeness and policy version. Multiple assignments can reference one snapshot. |
| Source image candidates | Source snapshot ID, original image URL and original caption, alt, credit, position and source-specific usage record. |
| Media assets and variants | Content hash, object key, dimensions, size, media type, processing state and eligible delivery variants. Multiple source candidates and articles may reference the same binary. |
| Article drafts and revisions | Assignment ID, article ID, headline, summary, body, sections, timestamps, model information and review state. Keep the existing article/revision publication identity. |
| Article evidence and media placements | Link each article revision to its source snapshots, specific claim evidence and chosen asset IDs. A media placement records lead or inline position and its own display caption, alt and credit. |
| Editions, live and catch-up | Ordered article references, issue slot and publication times, independent live timeline revisions and catch-up history. Reuse the published-content model. |
| Jobs and run events | Task type, stable key, state, priority, due time, attempt count, lease, completion or failure reason and measured cost. |

Use unique identifiers and hashes to prevent duplicate records without merging independent provenance. Index canonical URLs, new sightings, recent clusters, pending jobs, edition assignments, article dependencies and body hashes. Keep embeddings separate from source bodies and index them according to the chosen model.

The relationships allow many source reports to support one Red Letter article, one source snapshot to support several distinct assignments, and one image asset to appear in multiple article revisions with different contextual captions and credits. Retention policy distinguishes private full-source evidence, short-lived diagnostic artifacts and long-lived published revisions. Preserve the evidence required to trace published claims within the applicable source retention rules.

### Access and usage rules

The registry distinguishes metadata embedding, body retrieval, body model processing, article evidence, image storage and image publication. Metadata embeddings are enabled by default and can be disabled per source. Full-source and image grants default to false. Review source-specific permissions and item overrides before using them for public articles. Legacy extractive synthesis and public reuse flags remain separate from full-source evidence permission.

Clustering may retain discoverable reports with different access policies. Decide evidence eligibility per selected report and snapshot. A restricted report can remain useful for detecting a development while the editor finds eligible supporting evidence, and an unavailable image should have its own recorded outcome. Respecting the distinct uses keeps the metadata discovery corpus broad and the published article evidence traceable.

## 7. Reader contract and delivery

Build on the Rust publisher and reader APIs, the existing Next.js reader, and the approved visual identity. The private production data has its own database access roles. The reader uses the publication records and public media.

- Keep the existing `Article` and `ArticleCard` hero-image fields (`url`, `alt`, `caption`, `credit`). For the article detail experience, support optional ordered inline media placements through a coordinated publisher/reader/frontend contract extension, including image dimensions and delivery variants. The private database can store multiple images from the start.
- Article pages present Red Letter's full body, a publication byline with AI-production transparency, actual publication/update dates, the selected lead and inline images with captions and credits, and the supporting publisher names, titles, dates and links. Attribute consequential or disputed facts within the article.
- Section and front-page cards use the eligible lead image and editorial order supplied by the edition. Missing image data has a valid text-only layout.
- Live pages and catch-up show verified developments and link to durable Red Letter articles. Source withdrawals and corrections retain the public status semantics already specified in DEC-021 and the v1 routes.

## 8. Operating design and illustrative capacity

Keep the existing Rust runtime, PostgreSQL, Docker Compose, private publisher and edition scheduler. Add the pipeline stages as roles of the news worker with independent concurrency and persistent job state. A local PostgreSQL job queue with leases and unique task keys can coordinate work across restarts. Add worker replicas when the measured backlog justifies them.

An ordinary assignment moves from commissioned through retrieval, evidence ready, drafting, validation, ready, staged and published. A hold records the specific impediment, and the editor can request changes or supersede that version. Each stage has a retry policy and a recorded result. Continue RSS polling during embedding, browser, model or publication failures. Share successful source fetches and image downloads across assignments, honor per-publisher rate limits, and limit concurrent rendering, model requests and media processing independently. Editorial model calls have request timeouts and a daily call-count budget. Provider spend controls require separate configuration. Reuse saved outputs on retry and atomically commit publication decisions through the publisher.

For an illustrative batch of 100 assignments with three source reports each, the system creates 300 source references. Overlapping assignments and existing fresh snapshots reduce the number of distinct page fetches, while failed sources may require alternates. Every unique new headline/description receives an embedding, and the writer runs once per assignment plus necessary revision attempts. Image bytes and delivery variants are deduplicated independently.

At two issues per day, a target of 100 new stories per issue would mean 200 ready new articles and about 600 source references per day at the three-source average. Replacement assignments, failed sources, revisions and live coverage can increase that work. The actual production target remains an editorial decision. Size concurrency from observed feed arrival rate, extraction success, model latency and rate limits, and measure source, text and media storage separately.

As a storage example, 600 unique bodies averaging 30 KB of cleaned text would occupy about 18 MB per day before database and index overhead. One 500 KB image per article for 200 articles would add 100 MB per day for that representation, or about 3 GB over 30 days. Original files, additional figures, thumbnails and candidate assets will affect actual media storage. Shared snapshots, binary deduplication, variants and retention policies control growth.

Track feed freshness and gaps, embedding backlog, cluster accuracy, editor selection and holds, assigned-to-retrieved source ratio, usable-body yield, source independence, eligible image yield, writer/validation success, model spend and time until the issue is ready. Use the same records for investigation and performance testing.

## 9. Implementation and verification boundary

The local Rust and Compose implementation follows DEC-025. It includes persistent feed polling and sightings, metadata embeddings through a configured endpoint, event clusters and snapshots, an editorial assignment queue, selected-source extraction, media storage, writing and validation, and edition staging and activation. The earlier RSS preview remains available for comparison.

The newsroom smoke suite uses fictional source snapshots and a deterministic local model fixture. It exercises clustering, commissioning, evidence and image provenance, private staging, activation and withdrawal. Unit tests cover additional parsing and decision rules. These checks establish local behavior for the tested cases. They do not establish production model quality, source permissions, live publisher coverage, deployment readiness or throughput.

The local retrieval implementation supports static extraction and configured content interfaces. A managed browser renderer and Azure deployment remain future integrations. Evaluate real source permissions, representative extraction and clustering accuracy, model quality, operational cost and a realistic edition workload before production use.

## 10. Operating decisions

| Topic | Accepted direction |
| --- | --- |
| RSS and clustering cadence | Continuous independent feed polling, with semantic clustering every 20 minutes. |
| Editorial workflow | Editor selects a slate incrementally. A writer-side retrieval service fetches selected sources, and a separate validation step evaluates the finished article. |
| Articles per edition | Configurable editorial target, with 100 assignments as the initial sizing example. |
| Article publication timing | Ordinary stories publish with the twelve-hour edition. Urgent verified coverage and corrections may publish between editions. |
| Media presentation | Lead and optional inline images with verified captions, credits and alt text. Store binary assets once and retain provenance per source and article use. |
| Model providers and thresholds | Configure providers and thresholds for the local pilot, then evaluate them against representative evidence and clustering tests. |
