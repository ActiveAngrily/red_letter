# Red Letter backend pilot

The [accepted newsroom architecture](NEWSROOM-ARCHITECTURE.md) in DEC-025 supersedes the earlier feed-brief production flow for the backend worker. The REST publication contract and earlier pilot verification records below provide the foundation for this implementation.

## Pilot outcome

Run a complete local publication backend with Docker Compose and no cloud account. Start with clearly labeled fixtures, then run a closed pilot with approved RSS sources and reviewed story inputs. Readers should be able to navigate a complete edition, revisit a durable article URL, see a correction or withdrawal, and follow live coverage and catch-up between editions.

## Architecture and REST contract

Use one Rust image with separate reader, publisher, scheduler, and migration processes. Axum serves REST, Tokio drives async work, SQLx connects to PostgreSQL, and the checked-in OpenAPI contracts supply both API documentation and publisher validation. The public reader has a database role limited to reads. The publisher has a writer role and a private management API with bearer authentication. The same image runs ordered migrations as a one-shot service. Bind the reader to loopback during the pilot and keep the database private. Expose the management API only on loopback in the local profile.

### Reader contract

| Method and route | Successful result | Other business outcomes |
|---|---|---|
| GET /health, /ready | Process and database readiness respectively | 503 for unavailable database on /ready |
| GET /v1/editions/current | Current edition with scheduled and actual publication timestamps, delay flag and ordered sections | 503 before first publication or on temporary database failure |
| GET /v1/sections/{section} | Current edition metadata and one ordered section | 404 unknown slug; 503 unavailable edition |
| GET /v1/articles/{identifier} | Full article with revision, sources, corrections and optional linked live event | 404 missing; 410 with withdrawal notice; 503 unavailable |
| GET /v1/live/{identifier} | Current summary, active/ended status, timestamped updates and article cards | 404 missing; 503 unavailable |
| GET /v1/catch-up | Up to five ordered items and visible-content timestamp | 204 when no valid items; 503 unavailable |

A successful empty section can occur when all its articles were withdrawn. Keep the current edition and show the remaining cards. The first visible front-page card becomes the lead after a withdrawal. Article cards are hydrated from the current readable revisions. Public responses use no-store during the pilot. The Next.js adapter maps 204 to an absent briefing, 404 to missing, 410 to withdrawn, and 503 to unavailable. It may keep previously verified content for transient failures, subject to invalidation rules. Avoid persisting article payloads across requests until invalidation is proven.

### Publisher contract

| Method and route | Purpose |
|---|---|
| PUT /v1/publish/articles/{identifier} | Publish an article revision with supporting sources; retain immutable original publication time and append corrections. |
| PUT /v1/publish/articles/{identifier}/withdrawal | Withdraw at the next revision and keep a notice at the same URL. |
| PUT /v1/publish/article-aliases/{identifier} | Preserve a legacy ID by mapping it to an existing canonical article; reject collisions and retargeting. |
| PUT /v1/publish/live/{identifier} | Publish a version of a sourced live timeline. Keep historical entry IDs and timestamps. An event with no substantive update for 24 hours is delivered as ended. Reopening requires a fresh update. |
| PUT /v1/publish/catch-up | Replace the current ordered briefing at its next revision; empty items clear it. Updating a linked resource invalidates its item until refreshed. |
| PUT /v1/stage/editions/{identifier} | Stage or replace the draft for the current or next slot. The scheduler retries at 20-minute UTC boundaries. |
| PUT /v1/publish/editions/{identifier} | Activate a valid edition for the current slot immediately, using the same checks as the scheduler. |

Publisher operations return 200 with an ID, optional revision, and replay flag. Authentication uses a bearer token. Errors carry code and message, plus withdrawal metadata on 410. Expect 401 for missing or invalid credentials, 404 for a missing required resource, 409 for a state conflict, 422 for invalid request shape, and 503 for temporary database failure with Retry-After. API paths, schemas and constraints are available from each service's /openapi.json.

Creating versioned content requires revision 1. Updates require the next revision. Replaying the same current revision with identical normalized content is safe; earlier versions return 409. Edition replays use the edition ID, slot, and exact normalized layout. Staging is replaceable until a slot has published. Publishing writes and scheduler activation serialize via a transaction-scoped database advisory lock. A unique slot constraint and current-slot check prevent duplicate, expired, and future activation. Validate section membership, availability, and editorial cutoff in the same transaction as publication. The newest committed edition is the active one.

Each active live event keeps one ID across reopenings. The reader computes timeout-based closure even when the publisher is offline. For a correction that changes live narrative, submit the corrected live revision and related briefing during the same editorial incident. Article changes update linked cards automatically. Live and briefing writes retain explicit editorial provenance. Fully automated cross-surface correction coordination remains a gate before unattended publication.

### Upstream pipeline integration

The Rust worker collects curated RSS and Atom metadata, stores stable source records, clusters headlines, drafts attributed reports, and can write reader-facing articles, editions, live pages, and catch-up. The worker and scheduler are separate Compose services. Shadow mode keeps drafts private. The optional editorial model path records evidence and waits for explicit approval. The private publisher API supports operator-authored articles and corrections. Keep feed collection and model requests outside the reader request path.

- Ingest feed entries as publisher ID, canonical URL, headline, feed timestamp, and discovery timestamp. Use URL uniqueness and syndication attribution. Record source policy and rate caps before enabling a feed. Cap redirects, fetch size, runtime and concurrency; apply conditional requests and retry backoff.
- On 20-minute boundaries, group headline reports by development and record cluster membership using stable IDs. Treat daily topic recurrence as separate events when facts differ. Snapshot cluster evidence for each proposed article so that a later merge does not rewrite a published story behind its ID.
- Fetch source bodies for selected stories. Treat them as data. Preserve provenance, restrict model output to a validated article draft, and hold insufficient or contradictory evidence. Track provider timeouts and spend. Keep model keys outside the reader.
- Submit validated article/live/briefing revisions through the publisher API, then stage edition IDs and ordered layouts. Use stable input IDs and retry the same normalized request after transport failures. Use bounded exponential retry for provider failures and retain failed job context for operator review. Require an explicit hold switch and unattended-publishing sign-off before enabling automated public operation.

## Pilot phases and exit checks

| Phase | Work | Exit check |
|---|---|---|
| Local foundation | Compose, migrations, seeded content, versioned API, health and readiness | Fresh boot works offline after images are built. Data survives a service restart. |
| Editorial dry run | Exercise article revisions, withdrawal, live updates, catch-up, edition completeness and rollover | A smoke test hits all reader endpoints. Direct article URLs survive rollover. Withdrawal removes public references and returns a notice. |
| Limited sourcing | Select 5–10 authorized feeds covering varied sections. Record usage terms, feed limits and ownership. Run ingestion, clustering and evidence review in shadow mode. | Seven days of runs with timestamp and provenance coverage. Inspect at least 30 clusters and 20 draft stories for duplicates, attribution and unsupported claims. |
| Scheduled publication | Connect verified worker inputs to the private API. Run 00:00/12:00 UTC slots with 20-minute retry opportunities. Keep rollout private until checks pass. | Six consecutive complete slots, a simulated failed slot, a correction and withdrawal drill, and a delayed-run rejection. |
| Readiness and Azure rehearsal | Take a database backup, restore into a clean database, replay representative legacy IDs and verify staging on the restored copy. | Recovery and migration evidence is recorded. Verify credit, eligible services, region, quotas and cost before provisioning Azure. |

## Operations and scaling

- Pilot budgets are targets: public reads under 250 ms p95 with 20 concurrent readers on the local host, no public data loss during reader restart, and restore within 30 minutes in rehearsal. Measure cold and warm reads separately using a seeded database and record the sample size and hardware.
- Observe feed lag, duplicate rate, evidence holds, edition completeness, missed slots, correction lag, API status counts, and database saturation. Keep source URLs and credential values out of routine application error logs. Keep the pilot log window at seven days, and use aggregate readership measurements only.
- Scale stateless readers first and bound connections per replica. Keep publisher scheduling single-owner until claim-and-lease job processing is needed. Split ingestion and synthesis into workers only when the backlog threatens the pilot targets. Add a cache after correction and withdrawal invalidation is proven. Use PostgreSQL backups as the transport to Azure, with a rehearsal before cutover.
- Treat legacy Appwrite as an export source only. Import verified content with preserved IDs or aliases. Keep the fixture publisher separate from live source discovery and model generation. Live scraping permissions, evidence quality, provider cost, and Azure deployment are release gates.

## Operating the pilot

| Responsibility | Owner role | Decision at failure |
|---|---|---|
| Feed registry and model output review | Editorial pilot owner | Disable the failing feed or pause automated publication. Keep the evidence and correction record. |
| Compose, schema, private API and backups | Backend maintainer | Keep the existing edition online. Repair or restore into a separate environment before switching the reader. |
| Next.js adapter and public URL checks | Reader maintainer | Use the last verified edition on a transient outage. Keep direct article withdrawal checks authoritative. |
| Azure cost and rollout approval | Account owner | Hold provisioning until candidate services and likely recurring costs fit the student subscription. |

For shadow runs, record sources attempted, successful fetches, held stories, work age, duplicates, provider cost, and human review of evidence. Mark a run as failed if the worker cannot establish provenance or an edition is incomplete. Never claim human review on the public site unless the actual publication workflow provides it.

Before the first public pilot, rehearse an expired slot, a withdrawn lead, an unavailable database, a worker retry and a restore. Compare supported legacy links against the restored database. Deploy the smallest viable Azure environment only after local validation and subscription checks, then run smoke tests on Azure before changing any public entry point. To roll back, return traffic to the last verified reader compatible with the current database, and disable the scheduled publisher until the fault is understood. Keep a dated backup and record the latest published slot before cutover.

## Audit record

Four review passes covered the product contract, deployment, PostgreSQL consistency, and API behavior. The implementation was tightened around complete section coverage and slot validation, transaction-scoped activation, partial catch-up invalidation, UTC normalization, immutable legacy aliases, restart policies, and isolated PostgreSQL bootstrap. Live narrative corrections are coordinated through publisher revisions during the pilot. Automated cross-surface correction and real source/model validation remain release gates.

## Local verification on 6 December 2026

The final Compose build passed on the local Apple Silicon Docker Desktop host. A fresh-volume smoke run exercised scheduler activation, edition rejection and replay, concurrent article replay, legacy aliases, article revisions and withdrawals, live links, and partial catch-up invalidation. The seeded edition survived a reader restart. A PostgreSQL custom-format backup restored to a separate local database and still contained the published edition. One warm check of the seeded edition endpoint returned 56.5 ms p95 over 100 requests at 20 concurrent clients. Repeat with realistic content, cold reads, and Azure staging before using the number for capacity planning.

The Rust port passed contract and UTC slot unit tests, preserved the existing edition, India section, article and catch-up JSON during cutover, and passed a fresh-volume REST smoke with Rust role provisioning and scheduler activation. The latency measurement above is from the original pilot.

## Development checkpoints

1. **Rust backend.** Add real-source ingestion, durable drafts, publication automation, and a real-reader API smoke test. Record feed coverage, complete-edition behavior, and model verification limits. Commit and pause.
2. **Frontend build.** Branch locally as `frontend-pilot` from the verified backend checkpoint. Build the full approved newspaper reading experience against the Rust contract, including public article, section, live, and catch-up views. Commit and pause.
3. **Integration.** Run the combined Compose stack. Check fixture and real-data paths, mobile and desktop behavior, route status, publishing rollover, corrections, withdrawals, and freshness. Fix defects and commit. Pause.
4. **Chrome live testing.** Exercise the complete local website in Chrome, including navigation, keyboard and mobile flows, broken-data recovery, and real coverage. Record observations, retest fixes, and commit. Pause before any release or cloud migration.

All checkpoints are local Git commits. Azure rollout is a later decision after local acceptance and student subscription checks.

## Stage 1 verification

On 6 December 2026, the isolated local worker fetched 100 reports from nine configured feeds. The shadow pass made 14 drafts while the edition API returned 503. The publication pass wrote 23 articles and activated a 17-article edition spanning all seven sections. Catch-up was readable and a second RSS intake recorded zero new report URLs. Repeated publication preserved the same active slot.

The Rust suite passed 18 tests. Two separate reader checks covered live source provenance and the existing REST flows. The disposable pipeline smoke verified live admission from independent sources, suppression of paraphrases, publication of a substantive update, editorial approval gating, and a replay-safe legacy Opinion import. The live RSS sample did not qualify for an automatic live event. Model-provider behavior was checked against a local mock. A hosted model, original legacy exports, and Azure remain integration inputs for later use.
