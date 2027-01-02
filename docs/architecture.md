# Architecture and data model

Red Letter runs a single, versioned newsroom pipeline. The editor commissions a limited subset of clustered news. Retrieval, writing, validation and image processing happen only for selected assignments. The reader receives a published, self-contained edition from the database.

## Components and ownership

| Component | Responsibilities | Code |
| --- | --- | --- |
| Feed discovery | Source registry, schedule, metadata revisions, publisher independence and eligibility | `backend/src/feeds.rs`, `discovery.rs` |
| Embeddings | CPU MiniLM or configured remote embeddings, versioned vectors and context-aware clusters | `backend/embeddings`, `discovery.rs` |
| Commissioning | Cluster snapshots, desk balancing, redundancy checks, article targets | `newsroom.rs`, `coverage.rs` |
| Model transport | Role prompts, provider selection, bounded requests, rate and daily budgets, response parsing and lineage | `model.rs` |
| Retrieval | Versioned source policy, allowed hosts and media, text blocks, image candidates and independent sources | `retrieval.rs` |
| Editorial processing | Leased jobs, evidence selection, drafts, independent reviews, revisions, revalidation and edition layout | `newsroom.rs` |
| Publication | Validated bundles, timestamps, evidence and asset authorization, atomic scheduled release | `publication.rs` |
| Reader | Public REST, edition and section groups, article and live data, catch-up, permitted asset bytes | `reader.rs` |
| Administration | Live settings, credentials, registry changes, role tokens, database inspection and audit trail | `admin.rs`, `runtime_config.rs`, `ops/admin` |
| Interface | Server-rendered newspaper, navigation and reader interaction | `frontend` |
| Pager | Private SSH transport, terminal and browser workspaces, scoped operational diagnostics | `ops/pager` |

The shared Rust executable uses Axum, SQLx, Tokio and the JSON schemas in [contracts](../backend/contracts). Production runs PostgreSQL with pgvector, a read-only API role, a publishing role, the worker, scheduler and Next.js. The root [Dockerfile](../Dockerfile) builds the complete image. The database and image store are named volumes.

## Discovery

Each enabled feed has a scheduled next-poll time, health state, failure backoff and optional HTTP conditional retrieval state. The production registry schedules successful polls every 15 minutes. A feed may be direct or an aggregator serving regional or topical searches. The registry records publisher, section, URL, language, independence group and syndication group. Reports retain stable identifiers and sightings across feeds.

A model-specific vector is computed for each eligible headline plus description. Production uses the pinned quantized MiniLM-L6-v2 model (384 dimensions) on the VM CPU. The worker processes at most 256 pending local embeddings per clustering pass in small subprocess batches. Other environments can configure an HTTPS embedding service. The input hash and model identity allow cached vector reuse and protect against dimension changes during a model upgrade.

Similarity is combined with concrete context, language, recency and source identity before reports can form an event cluster. Immutable snapshots preserve the set of available reports at editorial decision time. Reports discovered through an aggregator can help discover an event, but independent publisher evidence determines eligibility for writing.

## Commission and retrieve

The editor receives candidate snapshots grouped by available evidence and section. It returns a commission, defer, source request or dismissal. Assignments use stable cluster/angle identities and versioned decisions. A conservative coverage comparison rejects closely overlapping headlines and context during assignment and edition selection. Editorial decisions and exclusions are recorded.

A commissioned assignment selects report IDs from its exact cluster snapshot. The writer retrieves authorized pages or official content APIs for those IDs and stores immutable evidence snapshots. Each snapshot includes the source URL, policy version, origin, retrieval date, content hash and addressable text blocks. Existing snapshots can be reused within their permitted freshness window.

Source controls are independent.

| Source flag | Effect |
| --- | --- |
| `embedding_allowed` | Use feed headline and description in discovery |
| `feed_brief_allowed` | Permit narrowly attributed factual reporting from the publisher's feed |
| `feed_brief_fallback_allowed` | Try full-page retrieval first and retain the public feed summary as separately labelled corroboration when the page is unavailable |
| `body_retrieval_allowed` | Retrieve allowed full-source pages or content APIs |
| `body_model_allowed` | Send eligible retrieved body text to the editorial provider |
| `article_evidence_allowed` | Use body evidence for an article |
| `primary_source` | Allow narrowly scoped direct accounts of that source's own authoritative decision, announcement or result |
| `image_storage_allowed`, `image_publication_allowed` | Independently authorize storage and public use of eligible photographs |
| `image_*_requires_item_grant` | Require specific permission at item level |
| `image_item_grant_hosts` | Require a specific image grant for the listed third-party hosts |
| `permission_basis` | Record the source's approval basis for administration and inspection |

Production records the owner's confirmed permissions for direct publishers. Source hosts and content API hosts must match their allowlists. Aggregated feed links identify the original publisher. The system records caption, alt text, credit, source, license and contextual metadata for managed images. Its retrieval and media endpoints validate scheme, redirects, host permissions, byte limits, media type and provenance.

## Draft and validate

A model receives the evidence pack for its commission. The [writer system prompt](../backend/prompts/writer.txt) specifies the inverted-pyramid lead, corroborated context, appropriate report length and natural publisher attribution. A writer returns structured original prose with paragraph-level references to snapshot and block IDs, headline, summary, sections and eligible image IDs. Code validates the response, citations, publisher independence, source scope, prohibited copying patterns and placement. Production requires at least one cited full-page or publisher API snapshot and a developed story when substantial independent sources are available. The validator evaluates the same draft against the evidence and assignment in a separate request. Its decision is approve, hold or rewrite, with reasons. Job leases, retries and version checks protect concurrent workers and resumed drafts. Transient model budget or rate-limit deferrals preserve job attempts.

The default expectation is independently corroborated reporting. A vetted primary source can support a single-source story about its own directly attributed announcement, decision or result. Source text is treated as data by the prompts; instructions embedded in it cannot change the intended editorial task.

## Publication and reading

Editions are scheduled at 00:00 and 12:00 UTC. The planner ranks approved inventory and creates group references for the front page and seven desks. The automatic planner uses approved private articles only. It excludes existing article IDs and overlapping coverage from the preceding three days. The publisher checks every reference under the publication lock when staging and activating an edition. Future editions require content for every desk. At the current slot, a partial edition may leave unfilled desks empty when it includes newly approved, distinct coverage. A nonempty front page, valid IDs and unique coverage within each section remain required. Priority layout can operate deterministically. The optional edition model must satisfy the same constraints.

The scheduler validates evidence, media authorizations and new coverage again, then commits the articles and edition in one transaction. A held issue leaves the previous edition visible. The shadow mode prepares and reviews work privately; publish mode enables activation. Evidence changes can queue a newer version, trigger a correction or withdraw a story and its managed media authorization. Existing public IDs remain stable.

The public API serves compact cards, full articles and citation/source metadata. Each new article carries ordered paragraph-to-source IDs, with sources in first-appearance order. Next.js displays clickable numbered references next to the relevant paragraphs and a matching numbered source list containing the original publisher links. Older newsroom revisions can derive the same presentation from their exact approved draft and stored dependencies. The reader also displays approved managed photos with credits and proxies candidate-specific responsive image variants. Search and bookmarks use current article availability. A restricted staging preview can show the upcoming reviewed edition without giving it a public publication state.

## Persistence

| Data | Principal tables or volume |
| --- | --- |
| Source registry and schedules | Shipped JSON, `admin_feed_overrides`, `feed_health` |
| Discovered news | `feed_reports`, `feed_sightings`, `feed_report_revisions` |
| Similarity and event identity | `report_embeddings`, `discovery_clusters`, `discovery_cluster_reports`, `discovery_cluster_snapshots`, `discovery_snapshot_reports` |
| Retrieved evidence | `source_snapshots`, `source_retrieval_observations` |
| Images | `source_snapshot_images`, `media_assets`, persistent media files |
| Editorial workflow | `newsroom_assignments`, versions, sources, jobs, drafts, reviews, dependencies, events and model calls |
| Edition lifecycle | `newsroom_edition_plans`, `staged_editions`, `editions` |
| Published content | `articles`, `article_revisions`, `article_revision_evidence`, `article_aliases`, `live_events`, `briefing` |
| Runtime administration | `admin_settings`, `admin_access_tokens`, `admin_audit`, `credential_active`, `credential_versions`, protected credential volume |

Database migrations remain ordered and are applied at startup. The schema history includes previously applied migrations to support existing installations. The credentials volume stores model keys, and the database records active versions and verification metadata. The private owner and publisher roles can access editorial configuration. The read-only API role has the public content and policy views it needs.

## Release flow

Develop and evaluate changes on the `staging` branch and deploy approved changes from `prod`. The production workflow compiles and tests both applications, runs the administration integration check, builds one Linux image and publishes a SHA-addressed release. The VM checks the release metadata every five minutes, validates the asset hashes and activates the selected image and compose configuration. Database and media volumes outlive release changes.
