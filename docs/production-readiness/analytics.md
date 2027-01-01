# Red Letter analytics engine and decision trace

**Status:** Original design. The implementation includes stage and feed facts,
job attempts, model lifecycle and usage, and bounded Pager summaries. The
remaining analytics and operational gates are tracked in [status](status.md).

This document specifies the analytics layer for [Red Letter Pager and the production-readiness plan](README.md). See findings [A10–A18 in the audit](audit.md#should-fix) for the underlying instrumentation gaps.

## 1. What the engine must explain

An operator should be able to open `red-letter-pager` and answer, without manually joining tables or reading multiple logs:

- Is Red Letter polling, embedding, clustering, commissioning, retrieving, drafting, independently reviewing and publishing at the expected rate?
- Why did an item enter or fail to enter a cluster, and which eligible independent sources and reporting signals drove the decision?
- What did the commissioning editor decide for a particular candidate, and why was its decision accepted, rejected, deferred or rediscovered by the system?
- For each published story, which source blocks support the headline, summary and material paragraphs, which reporting notes and reviewer findings were considered, which rights were in force, and when did each step complete?
- Why did a provider request fail, what model/prompt/configuration was used, how many attempts and tokens did it consume, what was ultimately accepted, and what is the next permitted action?
- Why is an edition held or smaller than the target, which exact desk, evidence condition, queue, quality gate or budget is limiting it, and when can the system reassess?
- Does a change to feed, model, prompt, policy, release or runtime settings improve independent source coverage, approval yield, completeness, cost, latency or accuracy?
- Which service or deployed release caused an operational incident, and did an automatic or operator recovery succeed?

The analytics system must be useful for both immediate diagnosis and historical comparison. It should retain explicit editorial reasons, evidence references, deterministic checks, source selection and model business output, plus measured operational data. It cannot invent an explanation for an old or failed operation when the required event was never recorded.

## 2. Guiding architecture

Use the existing PostgreSQL instance and local indexed read models. At this scale a second analytics database, queue, hosted telemetry subscription or distributed tracing cluster would increase maintenance without a demonstrated need. Establish an event and fact model that can be exported to standard telemetry tools later if workload warrants it.

```mermaid
flowchart TD
    A["Each pipeline stage"] --> B["Attempt lifecycle / typed domain events"]
    C["Admin / deploy / backup / host probes"] --> B
    D["Public reader telemetry"] --> E["Bounded route aggregates"]
    B --> F[("PostgreSQL durable facts")]
    G["Immutable reports / evidence / drafts / approvals / editions"] --> F
    F --> H["Incremental rollups and current readiness views"]
    E --> H
    H --> I["Pager analytics and alerts"]
    F --> J["Authorized trace inspector / exports"]
    J --> I
```

Three complementary data layers are sufficient:

1. **Business state and immutable evidence**, already largely present. These remain canonical for source snapshots, assignments, published stories and article revisions. The analytics system references them instead of copying text.
2. **Operational and decision facts**, durable row-level attempts and outcome events. They explain changes and external calls, carry exact entity/version identities and are written as part of normal state transitions.
3. **Read models and rollups**, the bounded current-status and historical aggregates used by Pager. These are derived, can rebuild from available facts, and must never be the authoritative quota, job, rights or publication state.

A diagnostic logger emits short structured JSON to existing host/container logging with trace and operation identifiers. Metrics in the database are selected operational facts and predictable aggregates. For high-frequency reader requests/host samples, record bounded aggregate data instead of creating a heavyweight row for every byte or UI interaction.

## 3. Inventory of what exists

| Current records | Useful today | Missing or ambiguous |
| --- | --- | --- |
| `feed_health`, `feed_sightings`, `feed_report_revisions` | Last polling state and report/source association | Per-attempt outcome, actual schedule lag/duration/bytes, first vs last observation, immutable A→B→A transitions, 304 semantics |
| `report_embeddings`, `discovery_clusters`, snapshots and snapshot reports | Embedding model/hash and immutable candidate snapshots | Batch attempt/failure history, candidate scores & decisions, membership split/merge/reassignment events, correlation to poll runs |
| `source_snapshots`, `source_retrieval_observations`, `source_snapshot_images`, `media_assets` | Evidence, observed retrieval outcomes and image candidates | Full observation method/version lineage, grant/access lifecycle, timed retries, file reconciliation and publication usage metrics |
| `newsroom_assignments`, `newsroom_assignment_versions`, sources and jobs | Current version, priority, next due, reason and status | Complete attempt lifecycle, exact fencing generation, cumulative retry/rollover, stage residence and terminal outcome |
| `newsroom_events` | Some assignments/jobs and free JSON details | Run/trace/version/model attempt references, normalized reasons and complete disposition for all candidates/transitions |
| `newsroom_model_calls` | Model lineage, context/output, errors, elapsed time | Reserved vs sent vs abandoned vs accepted/committed, actual provider/model/usage/finish, prompt revision, job/version and exact downstream decision |
| `newsroom_drafts`, `newsroom_reviews`, `newsroom_dependencies` | Full draft outputs, reviews and dependencies | Claim-by-claim evidence and deterministic gate results, exact model attempts and configuration/approval versions |
| `newsroom_edition_plans`, `staged_editions`, `editions` | Current plan, staged bundle and published issue | Historical plan generations, inventory decisions, missing desks by cause, skipped/missed slots, new vs carried and activation delay |
| `article_revisions`, `article_revision_evidence`, citations and live/briefing | Public revision/evidence trail | Classified material change, transitive invalidation, affected surfaces, recheck and correction latency |
| `admin_audit`, settings and access | Basic before/after change and actor | Request/operation UUID, revision/concurrency/result, credential metadata without secrets, authorization failures and scope |
| Release marker, systemd/docker logs, API health | Basic host state | Desired/actual/last-good digest, release stage outcomes, backup/restore, readiness/freshness, bounded system and public-reader history |

Primary migration references: [discovery schema](../../backend/migrations/006_semantic_discovery.sql), [source evidence](../../backend/migrations/007_source_evidence.sql), [newsroom](../../backend/migrations/008_newsroom.sql), [administration](../../backend/migrations/012_administration.sql) and [citations](../../backend/migrations/014_article_citations.sql).

Migrate additively. Extend canonical existing ledgers where the facts already belong, migrating to a typed shape with compatibility views. Avoid building a parallel copy of every business table or rewriting existing IDs.

## 4. Identifiers, time and trace semantics

Use stable business identity and separate execution identity. A report can participate in multiple processing passes, a cluster can merge/split, a story can be re-commissioned, and one edition includes many stories.

| Identity | Meaning and propagation |
| --- | --- |
| `run_id` (UUID) | One actual scheduled, manual or retry execution of a stage/batch. Carry through all stage attempts produced by that run. |
| `trace_id` and `span_id` | Technical correlation for one processing flow and its nested operations. Use standard trace/span ID shapes and propagate across processes. |
| `causation_event_id` / trace links | The known event or referenced operations that caused a new event, including multi-parent links where one cluster derives from several feed observations. |
| `work_key`, `attempt_id`, `attempt_no` | Stable logical job identity plus real execution attempts. Exactly one durable reservation/key per attempt, with independently recorded fencing generation. |
| `report_id`, `metadata_revision_id`, `observation_id` | Source report and exact immutable metadata variant observed in a particular poll. |
| `cluster_id`, `cluster_snapshot_id`, membership revision | Stable event/cluster and exact decision context at commissioning. |
| `assignment_id`, `assignment_version` | Versioned commissioned article angle. |
| `source_snapshot_id`, `block_id`, `image_candidate_id`, grant revision | Immutable retrieved evidence and image context/permission identity. |
| `model_call_id`, `provider_request_id` | Exact local attempt and optional sanitized provider-issued identifier. Never infer a provider call from a nearby timestamp. |
| `draft_id`, `review_id`, `claim_id`, `check_id` | Exact generated report, reviewer evaluation and material claim checks. |
| `article_id`, `article_revision`, `edition_slot`, plan generation/issue ID | Stable public artifact and precise publication/edition context. |
| `config_revision`, `policy_revision`, `prompt_version`, embedding/extractor version | Explain which rules and input actually applied. |
| `release_id`, commit SHA, image digest, service instance | Explain which build and worker owned an operation. |
| `operation_id`, actor identity/capability | One admin/host/cloud/release/restore action, requested and completed states. |

Use UTC instants for event occurrence/observation, queue deadlines, edition scheduling and database times. Preserve source-reported date and timezone separately if available. Compute actual elapsed duration from a monotonic timer when possible. Never assume external event timestamps are ordered. Provider reset calendars are separate explicit dimensions (such as Pacific daily Gemini quota and UTC planned edition slots). Each fact can record scheduled/started/finished time, actual observation and ingestion time, all of which serve different measures.

Technical trace IDs follow a convention such as OpenTelemetry's trace/span context so future exporters can map them naturally. Domain IDs are the persistent joins between traces and historical business records. [OpenTelemetry trace data model](https://opentelemetry.io/docs/specs/otel/trace/data-model/).

Do not assign every operation for twelve hours a single giant trace. Root a trace at an actual run, request or job, and link related durable domain entities through explicit relations. A story inspector can traverse those links, including causal relationships between an editor's batch and multiple downstream stories.

## 5. Proposed schema and ownership

Create a private schema (for example `ops` or `analytics`) for operational facts. Keep the existing principal business tables and evolve them with additive migrations. Below are conceptual table specifications for implementation.

**Initial schema scope.** Begin with the run/event/operation tables, the missing per-endpoint poll attempt history, editor offer/decision records and a small health-sample table. Extend the current model-call, retrieval, job, draft/review and edition-plan records before introducing new parallel ledgers. Expand the normalized domain facts as their modules are refactored. Many of the views in this design are projections or aggregate queries over those records. A separate physical table for every metric or UI screen is unnecessary. Each field has one canonical writer and the shared event stream contains references and concise outcome information.

### 5.1 Core event and attempt records

| Record | Key and important fields | Constraints and indexes |
| --- | --- | --- |
| `ops.stage_runs` | `run_id` UUID PK, stage/operation, trigger, work_key, attempt_no, scheduled_at, started_at, heartbeat_at, finished_at, outcome, reason_code, worker_instance, release_id, config_revision, policy_revision, concise counters | Unique (stage,work_key,attempt_no). Terminal state requires finish time. Indexes stage/time, outcome/due, instance/heartbeat |
| `ops.pipeline_events` | ID bigint PK, event_key, occurred_at, observed_at, run_id FK, trace_id, span_id, causation_event_id optional, event_type, stage, outcome, reason_code, schema_version, related entity IDs/versions/scope, duration_ms, bounded detail JSON | Unique event_key per transition/attempt. Index run, trace, assignment+version+time, edition slot+time, stage+time and reason+time |
| `ops.operation_attempts` | Common durable job attempt ID, run/event, work_key, attempt number, job/version, fence generation, scheduled/due/claimed/sent/completed timestamps, previous/new state, failure class, retry_at, result reference | Unique (work_key,attempt_no). Stage facts link to this attempt where applicable and hold specialized fields. One terminal outcome per attempt or explicit unknown |
| `ops.admin_operations` | Operation ID, actor/capability/environment, request ID/idempotency key, requested state/expected revision, redacted diff, start/end/outcome/result code, release/target reference | Unique actor+idempotency. Status progression. Before/after only permitted nonsecret fields |
| Event outbox delivery | Immutable domain event ID and consumer state/cursor, derived from `ops.pipeline_events` or a narrowly scoped transactional outbox | Idempotent by event/consumer, bounded retry, terminal failure/alert, persistent reconciliation. No second full copy of events |
| `ops.trace_links` | Source event/run/entity and target event/run/entity, relation type | Typed, unique causal links. Use entity FKs in domain facts where appropriate |

Use explicit enums/check constraints or a validated taxonomy catalog for outcomes and reasons. Keep foreign keys to stable business entity versions where retained. Design retention so deleting a short-lived technical event does not destroy required publication/decision references. Use long-lived correlation summaries/tombstones when data is legitimately expired.

Start with ordinary indexed PostgreSQL tables and measured query plans. Monthly partitioning may help high-volume time-series facts/retention later. It complicates global uniqueness and FKs, so introduce it only when sizing proves beneficial. Maintain a compact event key and typed indexes. Avoid GIN indexes on every large JSON payload.

### 5.2 Stage-specific facts

The current health, attempt and result stores can be augmented or normalized.

| Fact | Essential fields / links | What it explains |
| --- | --- | --- |
| `feed_poll_attempts` | Run/endpoint/source ID, registry version, scheduled/due/start/end, attempt, modified/not_modified/failed/skipped, HTTP/status/reason, bytes, returned count, accepted/new/revised/duplicate/rejected/capped counts, conditional validators presence, next due, retry-after | Whether each endpoint was polled on time and whether it produced new usable metadata |
| `report_observations` | Poll attempt, source/report ID, exact metadata revision/hash, observed_at, source publication date, original/canonical publisher link, normalized outcome | Complete report observation history and provenance, including repeated metadata or aggregation |
| `embedding_batches` + item outcome | Run, model/preprocessing/version/dimensions, offered and completed unique inputs, cache hits, failures, duration, resource counters, vector/input hash references | Backlog, throughput, error, cache/recompute impact |
| `cluster_membership_decisions` | Run/report+metadata revision, candidate cluster/snapshot, embedding version, selected outcome (join/new/split/reassign/merge), similarity & threshold, recency/entity/language/syndication signals, rule version, reason, prior/new membership | Why two headlines were grouped or separated. Frozen snapshots remain immutable |
| `editor_candidate_offers` | Batch/model attempt, candidate cluster snapshot, edition slot, desk, eligible source and independence counts, candidate status filtered/eligible/offered/omitted, filter reason, rank/target/remaining budget | Which potential stories the editor saw and why others were filtered or missed |
| `editor_decisions` | Exact offer, editor attempt, proposed action, accepted disposition, selected/alternate IDs, priority/desk/angle, expected evidence, concise rationale, rejection reason, assignment/version if created, policy/config revision | What the editor chose, how the domain validator interpreted it and which decision committed |
| Retrieval observations extended | Report/source snapshot/version, run/assignment/version, policy revision, requested/fetched/canonical identity, method, fresh/cache/304/fallback, failure class, HTTP/status, bytes/duration, extraction block count/hash | Why a source was available/ineligible, why evidence was incomplete and how expensive retrieval was |
| Media candidate/asset observations | Snapshot/candidate ID, origin/provenance, asset original and derivative hashes/sizes, grant/license/credit revisions, stage outcome, eligibility reason, variant time/bytes, checksum/reconciliation outcome | Why an image was selected, rejected, unavailable, revoked or regenerated |
| `model_attempts` / extend `newsroom_model_calls` | Exact model call, role, provider/project/route/profile/credential ref version, attempt/run/job/assignment/draft, prompt and schema revisions, input-context manifest/hash, provider request ID, lifecycle timestamps, actual model/usage/finish, reservation/window, response reference, outcome/error code | Request, rate/price policy, parsed output, semantic acceptance and committed downstream outcome |
| Draft/claim/check facts | Assignment/version, draft ID, writer model call, offered evidence manifest, article/draft hash, claim and citation structure, word/paragraph length, deterministic rule version/results, validation timestamps | Grounding, narrative depth, citation order and why a proposed draft passed or failed |
| Review facts | Draft ID, reviewer model call, evidence/policy/version, reviewer verdict, per-claim/check results, reasons, rewrite/hold/approval, attempt and duration | Whether and why the review accepted/rejected individual material claims |
| Edition plan generations/inventory | Slot/issue ID/generation, plan request, cutoff, criteria revision, eligible/current snapshot inventory, excluded items and reason, desk metrics, ranking/layout source, state, stage/activation outcomes | Edition readiness and missing desk/blocking conditions across attempts |
| Publication revision/impact facts | Article/revision, approved draft and claim assessment, actual evidence/media IDs/grants, issue/slot, transaction/event ID, correction/withdrawal classification, affected reader references/latency | Complete published provenance, corrections, rights containment and carry-forward |
| Service/host probes | Instance/version, process start/heartbeat, dependency status, route template, sampled response time/status, CPU/RAM/disk/DB/WAL/pool/resource counters | Liveness, readiness, freshness, saturation, public availability |
| Deployment/recovery facts | Release manifest/image digest, desired/running/known-good, operation attempt/phase, migrations/pre/post-probe status, rollback/quarantine, backup/restore manifest hash/time/size/copy/verify | What happened during deployment or recovery, whether data remains restorable |
| Provider quota snapshots | Provider/project/model/route, observed and configured limits, dimension and calendar reset, external remaining if known, local reserved/sent/finalized counts, estimated/actual tokens, observed time, free/cost status | Budget forecast, provider vs app limit, possible external usage |
| Alert incident facts | Rule/scope/fingerprint, severity/state, first/last/ack/snooze/resolved times, evidence/event links, recovery operations/result | Incident history and automatic remediation effectiveness |

Keep high-cardinality IDs in facts and indexes used for drilldown. Aggregate metric dimensions should use a bounded catalog such as source, publisher, desk, stage, role, provider/model/profile, outcome/reason, release and time bucket. Do not put URLs, headlines, user IDs, arbitrary error strings or raw context in metric label values.

### 5.3 Model attempt state and quota accounting

Do not create a second contradictory source of usage truth. Extend `newsroom_model_calls` (or migrate it with a compatibility view) so the authoritative attempt ledger has a typed lifecycle:

```text
reserved → sent → response_received → parsed/schema_validated
                                     → semantic_accepted → committed
         → unsent_cancelled
         → failed / rate_limited / invalid_response / partial
         → outcome_unknown
```

The exact allowed transitions and whether a partial response yields accepted business decisions are explicit. A request that may have been dispatched is counted conservatively once in the provider/window budget even after a crash. Only a proven unsent cancellation can release reservation under policy. Later accepted decisions reference the original attempt ID, preventing double counting. Keep the provider-level result separate from the semantic and domain result.

Record model call metrics with nullable fields for actual provider model, provider request ID, request time, HTTP class, response latency/bytes, finish/truncation status, prompt/input/output/cached/total/reasoning token counts if legitimately reported, token units/estimate basis, budget policy, route and quote/actual charge metadata. Token **counts** are useful for planning. Do not expose a provider's internal reasoning content. Where usage is unavailable, mark unknown. Never report unknown cost as a verified zero.

Input context is a protected, reconstructable manifest of exact source snapshot IDs, block IDs and hashes, prompt/schema revision, effective allowed custom configuration revision, selection order, document limits and context digest. Keep the appropriate prompt template version and approved business response. Do not duplicate source bodies for every model call. This permits investigation and fixture replay of inputs, but external model output is not necessarily deterministic.

Audit the outcome by kind:

- Transport accepted.
- Response parse valid/invalid or truncated partial.
- Schema valid/invalid.
- Candidate or claim validation: accepted, rejected, held, omitted, stale, duplicate, insufficient, capacity limit.
- Committed decision/draft/review/plan with exact downstream ID.

Pager distinguishes provider errors from a valid response that led to no commissioned articles. The editor's successful outcome count uses committed/accepted business meaning, while the provider's free attempt ledger remains conservative.

### 5.4 Explicit reasoning, review and evidence records

The owner asked to keep reasoning behind editorial decisions. Capture the system's actual inputs and outputs and structured business rationale. The following records make that useful and reviewable.

| Decision | Record |
| --- | --- |
| Feed/source eligibility | Endpoint, source scope/permission revision, filter/test result, reason codes and measured source evidence availability |
| Cluster membership | Candidate IDs, similarity/threshold and contextual features, chosen/new membership, rejection reason and version |
| Commission | Candidate offered, model's concise selection/defer/dismiss reason, expected evidence, source choice, novelty/priority/desk rationale, validation and commit disposition |
| Retrieval | Selected/alternate sources, permission/result, fallback reason, evidence completeness, block/candidate manifest |
| Writer | Structured reporting notes and material claim IDs with fact text or digest appropriate to the stored draft, cited evidence/block IDs, attribution/uncertainty, source order and contextual image choices |
| Reviewer | Per-claim and deterministic gate verdict, concise reason/evidence link, required repair, confidence/uncertainty if provided, final verdict approve/hold/rewrite |
| Editorial policy | Policy version and each deterministic rule input/result, exact criterion that blocked or allowed continuation |
| Layout/edition | Eligible inventory, selection/ranking/rules, duplicates excluded, source/freshness/desk conditions, reason for plan or exclusion |
| Correction/revocation | Material changed claim, old/new evidence hash, reason classification, public impact and action, containment/validation outcome |
| Operator action | Actor, intended effect and nonsecret change diff, authorized execution result and any automatic recovery |

Proposed claim records link `claim_id`, draft ID, claim location (headline/summary/paragraph number), materiality and category (fact, allegation, estimate, quotation/paraphrase, primary announcement, context), cited source snapshot+block IDs, attribution and corroboration requirements, actual independent groups, conflict/uncertainty label and review result. One claim can have multiple evidence edges, with relations supports, contradicts, insufficient, context or attribution. Use exact block references and digest of offered context. A reviewer finding identifies which claim/evidence pair is affected and a bounded human-readable reason.

The stored rationale is a concise model-supplied editorial decision output or deterministic rule outcome. If the chosen provider legitimately exposes separate summary fields, those can be evaluated as optional diagnostics with bounded retention and permission, but they are not required for the editorial contract. Unexposed internal chains of reasoning cannot be retrieved, and collecting unrestricted internal deliberation does not establish whether a factual claim was true. The useful source of truth remains the actual evidence, decision and checked outcome. [Gemini's documented thinking summary interface](https://ai.google.dev/gemini-api/docs/thinking).

Avoid adding excessive text just to claim explainability. Reasons should answer a concrete operational question and link to supporting evidence. A confidence field is a model estimate unless independently calibrated. For analytics use separate measured validation/approval outcomes and human evaluation labels.

## 6. Event taxonomy and reliability

Use a controlled reason/outcome catalog with versioned fields and bounded text for unexpected errors. Examples:

| Family | Events | Representative reason codes |
| --- | --- | --- |
| Source/ingestion | feed_due, poll_started, poll_finished, report_observed, metadata_revised | not_modified, endpoint_duplicate, feed_timeout, rate_limited, invalid_xml, response_cap, source_disabled |
| Discovery | embedding_reserved/finished, membership_decided, cluster_snapshot_created | cache_hit, invalid_vector, cluster_new, cluster_join, contextual_mismatch, stale_snapshot, duplicate_event |
| Editor | candidate_filtered/offered, model_response, editor_decision_recorded, assignment_committed | insufficient_independent_sources, duplicate_coverage, invalid_ids, omitted_partial_response, dismissed, deferred, capacity_exhausted |
| Evidence and media | retrieve_attempted/finished, evidence_pack_created, candidate_evaluated, asset_finalized, permission_changed | robots_denied, unapproved_host, paywall_or_partial, content_mismatch, snapshot_cache_hit, feed_corroboration, media_ineligible, checksum_mismatch |
| Draft/review | draft_attempted/saved, claim_checked, review_completed, rewrite_scheduled, story_ready/held | malformed_output, unseen_block, unsupported_claim, wrong_citation_order, primary_attribution, insufficient_context, reviewer_hold, approved |
| Queue | job_claimed, job_deferred, lease_expired/reclaimed, job_transition, retry_scheduled | provider_quota, provider_auth, transient_network, stale_fence, cutoff_expired, cumulative_attempt_limit, new_evidence_required |
| Model | model_reserved, request_sent, response_received, parsed, semantic_accepted, committed | token_limit, rate_limit, provider_unavailable, unknown_outcome, partial_response, schema_error, quota_deferral |
| Edition | plan_created/held/invalidated/staged, activation_attempted/published, slot_missed | desk_missing, insufficient_eligible_inventory, cutoff, rights_changed, stale_approval, conflict, prior_issue_serving |
| Public/rights | article_revision_published, grant_revoked, article_withdrawn, projection_invalidated, correction_applied | text_rights_revoked, image_grant_revoked, fact_changed, metadata_only, source_unavailable |
| Operator/system | config_committed/loaded, operation_requested/finished, credential_verified/rotated, service_stale/recovered, deploy_state, backup_state | unauthorized, revision_conflict, previous_version_active, incompatible_release, disk_pressure, backup_stale, restore_hash_failure |

Record event timestamps, linked IDs and meaningful measured values at the point the change is known. A scheduler should emit both a due expectation and a completed/missed outcome so its absence is detectable. A model quota refusal before sending is a recorded deferral, with no external request. A failed parse never counts as an accepted editorial decision.

### Atomicity and idempotence

- State mutation and its business event commit together. Example, commission acceptance and assignment/job creation are one transaction, with editor decision ID. An article publication transaction includes verified article evidence, edition/readiness state and publication event.
- Long-running I/O creates an attempt/reservation before external work. Persist the actual observed result in a short transaction, then commit downstream state fenced by active job/version. On timeout/crash, mark an explicit unknown or stale attempt when justified. A completed valid response may be recovered for the exact input/context. Reuse its attempt ID.
- Use deterministic event keys per state transition/version/real attempt, and unique operation idempotency keys. Request retry sees prior operation/result. Reload/replay existing action does not append a fabricated duplicate business event.
- Outbox delivery can be retried. Consumers persist last processed event/target revision and apply changes idempotently. Record projection lag and reconciliation. Derive counters from unique fact rows.
- Late events can update a historical aggregate. Rollup jobs record watermark and recompute bounded affected buckets. Record an explicit coverage watermark/lag for each dashboard metric.
- Database outage logs can remain in protected local bounded logs until DB is restored. The heartbeat/watchdog detects the gap. Do not block protected safety writes on an optional metrics exporter.

## 7. Metrics catalogue and calculations

The UI should report exact metric definitions and units, selected date/time zone, denominator, observation coverage and source. Avoid silent division by zero. Use null/unknown (display “N/A”) where no valid denominator or usage is known.

### 7.1 Pipeline, discovery and source supply

| Metric | Definition | Dimensions |
| --- | --- | --- |
| Due polling coverage | Completed scheduled eligible attempts by `due_at + grace` divided by due attempts in window, with configured pauses/backoff exclusions displayed | Endpoint/source, publisher, desk, hour/day |
| HTTP success rate | (200 modified + valid 304 success) / completed non-skipped attempts | Source, host, HTTP and reason class |
| Poll latency | p50/p95/p99 completed attempt ms, and p95 actual start minus scheduled time | Endpoint, host, outcome |
| Feed freshness | Time since last successful validation. Source data freshness also measures time since newest eligible source-published article | Source, desk, publisher |
| Metadata yield | Accepted unique new report revisions / successful modified polls. Track observed/new/repeated/revised/duplicate/rejected/capped separately | Feed endpoint, aggregator/direct, desk |
| Discovery lag | Timestamp of first observation minus valid source publication time when available | Publisher, desk, language. Missing/invalid timestamp count separate |
| Embedding completion | Unique eligible input hash/model processed / eligible input hashes in cohort. Cache hit / eligible requests | Model version, processor, outcome |
| Embedding/cluster backlog | Number of eligible pending inputs/reports and age of oldest due. P95 discovery→embedding→cluster latency | Stage, model, desk |
| Clustering quality | Precision/recall, cluster purity, false merges and splits from labeled corpus. Live merge/reassign and duplicate event counts separately | Algorithm/model/config version, language/desk |
| Source eligibility | Distinct eligible publisher groups in candidate snapshots, and candidate fraction with independent eligible evidence | Desk, publisher type, policy revision |
| Retrieval | Full HTML/API success / fresh authorized attempts, cache/304 separately, brief fallback, denial/error by reason, p95 bytes/duration | Source, host, method, rights version |
| Image eligibility | Eligible candidates/attempted, used distinct candidates/approved stories, match/credit/grant failures, cache hit and variant latency | Source, grant, size/format |
| Media integrity | Orphan/dangling/corrupt counts and bytes, asset reconciliation lag, grant revocation exposure latency | Asset class, outcome, release |

### 7.2 Editorial funnel and quality

Define cohorts by intended edition slot and assignment version. Show **unique entities** at each stage separately from **attempt volumes**. Repeated attempts increase attempt volumes while distinct entity counts remain stable.

```text
Discovered candidates
  → Eligible snapshots
  → Offered to editor
  → Valid editorial decisions
  → Distinct assignments commissioned
  → Sufficient authorized evidence
  → Drafted
  → Deterministic checks pass
  → Reviewed
  → Approved (ready)
  → Staged in plan
  → Published new / carried forward separately
```

| Metric | Definition |
| --- | --- |
| Candidate admission yield | Unique accepted commissions / unique offered eligible snapshots |
| Decision coverage | Offered candidates with explicit disposition (accepted, dismissed, deferred, requested sources, rejected or omitted) / offered |
| Evidence readiness yield | Distinct assignments attaining sufficient current authorized evidence / commissioned assignments |
| First-pass draft acceptance | Assignments whose first draft receives approval / assignments with a first draft reviewed |
| Eventual approval yield | Unique approved current assignment versions / reviewed assignment versions in the cohort |
| Rewrite/hold rate | Assignment attempts with rewrite/hold divided by review attempts, plus unique assignment rates separately |
| Draft depth | Distribution of body words/paragraphs/context coverage for substantial vs narrow evidence groups (use sanity checks, no blanket length score) |
| Citation evidence coverage | Material claims with approved exact block evidence / material claims checked. Paragraph citation integrity. Headline and summary coverage separately |
| Independence | Cited independent publisher groups per story. Multi-source story share. Explicitly verified primary-source-only exception share |
| Review quality | Per-claim supported/contradicted/insufficient outcomes, rule failures, disagreement, reviewer false acceptance/rejection on human-labeled fixtures |
| Duplicate coverage | Proposed and committed duplicate angle/event decisions, suppressed front-page duplicates and distinct current stories |
| Factual correction/withdrawal | Distinct corrected or withdrawn article revisions per published revision/article cohort and reason. Report separate media-only/policy changes |
| Time to correction | Observation/detection of material change to containment/corrected publication, with p50/p95 and oldest unresolved |
| Story yield cost | See provider usage section. Link each approved or published story to all relevant attempts including failed and rewrite work |

Filter by desk, intended slot, publisher/independence, selected model/profile, prompt and schema version, editor/review revision, release and policy revision. Compare cohorts on the same time/evidence mix and show sample size. A rise in approval rate alone is not proof of improved accuracy. Pair it with a reviewed evaluation corpus/manual quality sample.

### 7.3 Provider, token and spend

| Metric | Definition |
| --- | --- |
| Daily and minute local allowance | Conservative reserved/sent/terminal/unknown attempts across the relevant provider account/project/model/calendar. Remaining = configured eligible ceiling minus consumed/reserved under policy |
| Edition window | UTC 12-hour policy allocation and remaining per role, cross-provider separated. Show the actual external reset date/time separately. |
| Observed external allowance | Provider metadata where available, timestamp, scope, limit, remaining, reset. If provider cannot report a dimension, show unknown. |
| Reservation lifecycle | Reserved, dispatched, outcome unknown, transport complete, parsed, domain accepted, committed. Unknown sent may count in budget but not success. |
| Requests/usage | Per-role count, latency percentiles, token counts per input/output/cached/reasoning/total where provider reports them, estimated token budget where used, truncation/429/5xx/auth |
| Words/context efficiency | Approved stories per model attempt and tokens per approved story. Context manifest size, offered evidence blocks, review rewrite pair costs |
| Cost | Provider-reported usage charge when available, otherwise estimate with explicit price revision/currency and confidence. Free-constrained route may be zero-priced only when confirmed. Uncertain remains unknown. Never derive a statement of spend solely from local request cap. |
| Cost/attempts per published story | Include writer/reviewer attempts linked to assignment/version, including retries. Allocate shared editor batch overhead separately/clearly by cohort. Distinguish new publication from reuse. |
| Capacity forecast | Minimum of remaining editor/candidate yield, inference-pair capacity adjusted for actual retries/holds, retrieval inventory readiness, time to cutoff, worker throughput and desk constraints. Show confidence/assumptions and update after each run. |
| Unexpected quota divergence | Difference between local conservative usage and provider-observed usage/remaining under same scope/reset, including possible external project calls. Not a reason to reset counters |

The model gateway enforces policy using the canonical attempt ledger in real time. The read models reconstruct provider budget, remaining time and next retry opportunity for the operator. Handle provider quota windows and daylight-saving reset tests explicitly.

### 7.4 Editions, reader and reliability

| Metric | Definition |
| --- | --- |
| Edition calendar | Generate expected 00:00/12:00 UTC slots independently of published rows. Record scheduled, staged, activated, missed, expired, held and launch statuses. |
| Publication completeness | Count distinct eligible published article IDs for each slot, fresh new versus carried forward (and separately urgent/correction), target attainment and required desk coverage. |
| Publication timeliness | Actual activation minus scheduled due for issues meeting policy, proportion within grace, count missed or delayed. Missing rows must remain visible in denominator. |
| Readiness forecast | Per desk: candidate/eligible/commissioned/evidence-ready/approved staged counts, missing gate, oldest and next eligible attempt, estimated ready time. |
| Edition freshness | Age distribution from source reporting/evidence time and prior-publication age. Carry-forward max and stale inventory count. |
| Job reliability | Queue oldest/due count, stage residence time, attempts per completion, held and deferred by typed reason, expired/reclaimed leases, unknown external result, duplicate side-effect preventions, outbox/projection lag. |
| Safety latency | Time from grant revocation/detection to authoritative ineligible public response and linked projection invalidation. Remaining exposed candidates and oldest pending safety job. |
| Public availability | Successful HTTPS public edition route and representative article/media probe after launch. Separate cold-start/intentional prelaunch and backend-outage states. Compute over expected samples. Show probe coverage. |
| Reader response performance | p50/p95/p99 duration and status counts per route template. Dependency error class, cache hit, page/media variant response size, concurrent saturation. |
| Reader quality | Schema mismatch, broken assets, citation display integrity fixture checks, accessibility/UX errors verified in testing. Optional real browser metrics are aggregated and privacy-reviewed. |
| Resources | Host CPU/load/memory/swap, disk headroom/write errors/forecast, database size/table growth, WAL, locks, pool timeouts, autovacuum status, service restarts and heartbeat. |
| Releases/backups | Release age/actual vs desired digest, failed deployment/rollback counts, deployment duration, backup creation/copy/verification age, restore drill age/duration and recovery result. |

Record only normalized reader route templates such as `article_detail` and `edition`. Saved-story identifiers should not enter server metrics or permanent proxy logs. User engagement analytics (views, retention) would be a separate product scope. Optional privacy-preserving aggregate counts can be enabled deliberately. No individual click history, cookies, IP tracking, reader profiles or third-party trackers are needed to diagnose the newsroom. Rate limiting may use ephemeral IP scope at the ingress under an appropriate retention policy without adding it to newsroom analytics.

## 8. Pager analytics views and incident workflow

Build screens from bounded queries/view models. Use hourly/daily rollups for histories and current facts for live status. In each list, selecting a row opens the linked trace, policy/config version and operational action (if authorized).

| Screen | Initial charts/tables | Drill-down |
| --- | --- | --- |
| Now | Service readiness, stage heartbeat age, expected/latest poll, queue age, active provider allowance, current/next edition | Unhealthy stage or alert → exact attempt/history |
| Edition readiness | Desk grid, cohort funnel, current and predicted count, criteria state, next deadline | Missing desk → candidate offers and retrieval/review reasons |
| Source health | Feed success/stale/outcome table, per-source lag/new report rate, evidence/image eligibility, independent diversity | Source → poll attempts, normalized revisions, grants and retrieval traces |
| Discovery | Embedding backlog/cache and cluster classifier outcomes, labeled duplicates/merge quality | Cluster snapshot → report memberships and decision scores |
| Models | Provider/project/model/role attempts and usage, reset/remaining, p50/p95 latency, 429/auth/parse, accepted decision yield, cost per story | Model call → context manifest, prompt/config revision, business result, exact draft/review/decision |
| Editorial quality | First-pass approval, rewrite/hold reasons, citations/claims, independent sources, word-depth, corrections/withdrawals, quality by prompt/version | Draft → claim graph, evidence and review findings |
| Workflow | Queue by stage/state/priority, oldest due, retries/lease ages, event outcomes | Job and attempt → retry eligibility and fence/unknown states |
| Operations | Storage/CPU/RAM/DB, actual release and deployment attempts, backup age/copy/restore, public probe histories | Incident → release/config operation result |
| History | Configuration/authorization changes, before/after nonsecret columns, actor/time, operations/alerts | Exact affected stages or scope |
| Exports | Aggregated CSV/JSON or authorized subset of a trace, filters/metric definitions/sample coverage | Download through authenticated terminal. Export itself audited |

Use text tables, sparklines, compact bars and status labels in the initial terminal client. Every chart has an accessible textual value and explanatory definition. Where the terminal cannot display a chart, present the same values as rows. For a later analytics UI, the same read-only API can power a graph without modifying the pipeline.

### Example edition incident investigation

Illustrative scenario using synthetic data

```text
Edition: 2027-01-02 12:00 UTC     Plan generation 3
State: HELD                      Policy: complete seven desks
Eligible ready: 61               Target: 100 new
Missing desk: Politics

Politics candidate funnel
  Eligible snapshots        14
  Offered                   10
  Commissioned               3
  Evidence ready             1
  Written                    1
  Review approved            0
  Held                       1
  Awaiting alternate         2

Blocking reasons
  Review: unsupported headline claim (review/claim IDs)
  Retrieval: insufficient independent full-page evidence (2 assignments)
  Quota: enough reviewer capacity for next eligible story
  Next eligible trigger: source availability + editor retry at 11:47 UTC

Last successful stage: Retrieval
Current release: [verified release ID]
Effective config: [revision ID]
Suggested supported action: inspect evidence and schedule eligible retry.
```

The actual UI should automatically derive these counts and blockers from the edition inventory, source/review and model/queue facts. A "retry" button only allows valid state transitions. A model cooldown or unchanged source hold sets a clear condition and time for the next eligible action.

A story trace should show:

```text
Report observations → frozen cluster snapshot → editor offer + rationale
    → accepted commission v2
    → source retrieval attempts and exact authorized block manifest
    → writer request / response / reporting notes / citations / claim IDs
    → deterministic checks and reviewer claim findings
    → approved draft + evidence/policy version
    → plan generation and activation
    → public article revision / source list / managed image
    → any later revalidation, correction or withdrawal
```

The operator can select a material claim, see its allowed supporting source block(s), the explicit reviewer result and the exact model/config version. Reason summaries are visible at appropriate roles. Restricted source material is never implicitly exposed to a general analytics viewer.

## 9. Service objectives, alerts and automation

### 9.1 Candidate objectives

Use these as starting targets after the first operational baseline. They are not verified present behavior. Calculate using explicit expected-sample windows and report excluded planned pauses/backoff separately.

| Signal | Initial proposed target | How to measure |
| --- | --- | --- |
| Public reader after first launch | ≥99.5% successful public probes over rolling 30 days | 60-second probe from host and independent authorized source if available. Distinguish no-edition/prelaunch and outage, report coverage |
| Feed scheduling | ≥95% eligible hourly endpoints polled by due+15 min (attributed SLO) | Expected due schedule vs actual attempts, skipped/outage and Retry-After shown separately |
| Feed health | ≥90% completed direct-source attempts healthy over rolling 7 days, adjust for actual source availability | HTTP/feed parse results and source health |
| Discovery | ≥95% eligible inputs embedded within 20 min and clustered within 30 min from eligible observation | Unique input/report cohort, stage times and oldest backlog |
| Stage liveness | No unpaused stage heartbeat older than roughly 2× its configured interval + bounded timeout | Worker/run heartbeat, process state, due queue |
| Job recovery | Expired job reclaimed within agreed 2 min after eligibility. No stale completions | Lease generation and recovery facts |
| Model reservation | No expired in-flight/unknown reservation age beyond timeout + 60 seconds without classification | Attempt lifecycle and watchdog |
| Edition activation | ≥95% verified complete scheduled issues published within +5 min after faster scheduler rollout, evaluated over a rolling cohort of at least 60 slots | Expected slot calendar vs activation, missing/held/previous issue and meaningful readiness counts all visible. Separate quality/source shortfalls |
| Rights containment | Public access to revoked revision/candidate disabled in same authoritative transaction or within tested ≤5s propagation, regardless of worker/model pause | Revocation event to public read/projection check. Previously loaded or offline clients have an explicit refresh policy. |
| Backups | Local and off-VM recovery point ≤24h when destination available. Timed isolated RTO ≤4h initially. | Verified backup/copy manifests and periodic timed restore drill |
| Storage | Maintain ≥20% headroom or empirically safe reserve for DB/WAL, one release and backup. Cap safe data/log growth | Host disk trend, relation sizes, media bytes, artifact/backup inventory |
| Cost | No unapproved paid provider route or infrastructure spending. Local reservations ≤ approved conservative quotas. | Provider metadata/price flags, usage/attempt ledger, actual cloud account billing/allowance checked by owner |

These should be adjusted after realistic fixture load and real operations over 14–30 days. For a 30-day window a 99.5% availability target allows roughly 216 minutes of failed availability. If only a host-local probe exists, host/network-down periods have incomplete observation. Do not silently count them as successful.

### 9.2 Alerts with typed actionability

A lightweight host/service alert evaluator reads current facts, authoritative state and recent rollups. It writes a rule/scope fingerprint with severity, first and last seen time, repeated count, evidence/event links, acknowledged/snoozed/resolved, and associated recovery operation ID. Apply consecutive-window thresholds and hysteresis. Changing the displayed alert state never changes actual health/evidence. Maintain one evolving incident record with a deduplicated notification stream.

| Severity | Initial trigger examples | Expected action |
| --- | --- | --- |
| Critical | Actual public service failure for three consecutive sampled checks after launch. Unsafe public evidence detected. DB inaccessible. Disk >90% or predicted full within 24 hours. Incompatible release failure or suspected unrecoverable data loss | Contain safely, verify last known good/service recovery. Create critical incident with direct evidence. Escalate if recovery is exhausted. |
| High | Required desk missing near cutoff. Ready issue delayed or slot missed. >5% eligible feeds past two windows. Oldest unpaused queued work beyond target. Provider budget threat to edition. Backup >26h. Configured/actual credential/profile mismatch | Replan or prioritize eligible work, schedule next capacity/evidence, fix role-specific outage through Pager, notify owner in configured channel or dashboard |
| Warning | Repeated long-tail source errors, lower approval or cluster/source diversity, increasing token use, reduced disk headroom, stale noncritical derived view | Trend/drilldown, apply measured configuration or maintenance change when appropriate |
| Expected/deferred | Normal provider reset wait, authorized pauses, known source backoff, scheduled issue waiting for a permitted time with healthy progress | Show state, next due and forecast. Alert only if it threatens the publication or safety objective. |

Automated responses operate through the same typed operation interface as Pager, with clear scope, finite attempt budget and recorded result. Examples include requeuing expired work, retrying transient requests when due, repairing a stale projection, regenerating an eligible derivative, restaging an invalid bundle when replacement evidence is valid, restarting an unhealthy service after coordination, or rolling back a schema-compatible bad release. A held source with permanently absent evidence is a meaningful business result. A credential or billing problem is an authorized owner task. The system cannot resolve it by routing around limits.

Pager shows the incident history, latest measurement, actual affected service/entity and recovery attempts. It may notify the owner when open. The background evaluator and safe recovery must run independently on the VPS. For off-host notifications during total host failure choose an authorized separate monitoring channel and confirm cost/recipient later. The plan does not enroll or send messages to anyone.

## 10. Storage, privacy, retention and performance

### 10.1 Rough sizing

Estimate before committing to retention or adding additional databases. These figures are illustrative for planning and do not describe actual VPS utilization.

- 270 hourly registrations imply up to 6,480 scheduled polls per day or 194,400 per 30 days before retry/dedup adjustments. At roughly 400 bytes inclusive of modest index overhead per attempt fact, a 90-day poll history is around 233 MB. Three approximately 1 KiB events per poll over 90 days would be about 1.7 GiB of event payload before additional indexes/metadata. Deduplicate repeated outcomes and measure actual row sizes.
- Current local embedding pass up to 256 inputs every 10 minutes would cap theoretical successful throughput around 36,864 inputs/day if it never fell behind. A 384-dimensional float32 vector alone is roughly 1.5 KB. Actual report/vector/dedup/index/TOAST/WAL growth needs measurement.
- If 2,000 distinct report revisions/day were retained with an average 2 KB metadata and 1.5 KB vector for each, 90-day payload alone would be hundreds of MB each. Cached vectors and retained referenced evidence vary.
- Thirty newly stored media assets/day at 0.5 MiB each for 90 days is about 1.3 GiB before variants or other assets. Large source page/media payloads and verbose model JSON can dominate operational metrics.
- Budget a bounded 1–2 GiB hot analytics target only if actual disk capacity permits, then tune using PostgreSQL table/index sizes, compressed backups, WAL and traffic. Record fact counts and byte growth. Keep at least the proven reserve for DB health, a compatible rollback image and backup generation.

Avoid storing complete raw prompts, repeated source bodies, model hidden reasoning, unbounded event JSON, per-reader request payloads or binary images in event rows. Exact business records and authorized blob references are retained according to use. Derived metrics can be recreated from existing facts.

### 10.2 Proposed retention schedule

| Category | Initial policy proposal |
| --- | --- |
| Stage/run/attempt events and feed/model operational facts | 90 days hot, daily/hourly summarized metrics for 12–24 months subject to size and rights. Keep needed incident/audit references |
| Admin/security/production release and backup history | At least 12 months initially or explicit owner policy, redact values, retain critical revision/manifest linkage |
| Service structured debug logs | 14–30 days or bounded size/rotation, with sensitive fields omitted ahead of writing |
| Rejected/unused raw business model output and verbose diagnostic payload | Up to 14–30 days after retry/recovery needs expire, with access restrictions and permission checks |
| Active/open assignments, approved/staged/public revisions and required correction trail | Retain their necessary permitted evidence, claims, review/approval records, IDs and hashes throughout active and historical publication retention |
| Unreferenced report metadata, vector, snapshots, candidates, assets | Proposed 30–90 day cleanup after dry-run dependency graph, policy and reference verification. Retain minimal non-sensitive disposition/hash/tombstone and summaries when details expire |
| Reader aggregate telemetry | Short hot history and daily counts/latency summaries. No reader-specific raw log/payload archive in the analytics engine. |
| Encrypted recovery data | Seven daily/four weekly initial backup bundles if storage supports. Exact retention and separate recovery key recorded in owner recovery policy |

Retain all source permission obligations and active data references. Do not remove evidence or original files shared by active or retained public revisions/open assignments/staged bundles or correction/revalidation jobs simply according to row age. If a source revocation/expiration requires access removal or deletion, record it as a scoped operation and retain safe minimal audit facts where permitted. A retention worker computes candidates, checks all reference and policy constraints, logs expected bytes/outcomes, supports dry run and operates idempotently. Irreversible cleanup of previously referenced material has an owner-approved policy and a recoverable procedure where authorized.

Use role-specific views and restricted raw decision/evidence payload. Analytics users should not access secret values, raw authentication headers or arbitrary private source data through general SQL. Secrets stay in protected credential store. The database stores safe references and rotation metadata. Explicit output filters sanitize untrusted publisher/model strings and remove control/ANSI characters in a terminal. CSV exports protect against spreadsheet formula injection and contain authorized fields only. Record export operation and scope. Redact credentials before data enters capture and storage, as well as on output.

### 10.3 Performance implementation

Use an analytics reader role and separate bounded pool, statement timeout, maximum date range/page size and row count. The public web process does not run analytical scans. Start with ordinary SQL views and incrementally refreshed/materialized hour/day facts. Cache current status response for a short window (for example 5–15 seconds) while exposing watermark. Recompute recent buckets when delayed events arrive. Limit heavy aggregate work near the edition deadline and bound database I/O.

Use a benchmark on a production-like anonymized fixture seeded with expected scale before adopting extra indexes or partitioning. Measure overhead of event writes, indexes, rollup latency, DB locks, backup time and public response/worker throughput. Instrument collection drops/lag and set bounded processing batches. The system should retain mandatory business/decision/audit events transactionally while sampling or aggregating expensive optional high-frequency observations.

## 11. Migration and implementation sequence

1. **Baseline read views.** Reuse current fact tables for a bounded read-only Pager status and known limitation flags. Record baseline release/config/queue/source/edition data without pretending missing historical attempts exist.
2. **Add core traces/attempts.** Versioned migrations for stage runs, pipeline events, admin operations and typed model lifecycle additions. Install redacted event emitter and role-scoped reads. Instrument worker scheduling and terminal outcomes before moving code.
3. **Add source/discovery facts.** Per-poll attempt history, observation/revision keys, embedding batch stats and membership decisions. Dual-write existing state and facts during migration. Verify counts/schedule and immutable identities match.
4. **Add editorial evidence facts.** Attach exact editor/writer/reviewer/edition model attempt IDs, offer/decision, explicit rationale, context manifests, claim/block and review checks. Implement approval policy version and edition plan generation. Preserve older accepted draft/evidence read compatibility.
5. **Add publication and safety facts.** Atomic event and projection update, cutoff/slot outcomes and new/carried counts, explicit revocation/correction/action.
6. **Add host operations and reliability.** Service/probe samples, release/backup/restore, admin operation states, watchdog and bounded incident evaluator. Build current readiness view independent of model availability.
7. **Rollups and Pager.** Current-state/readiness, source and embedding trends, editorial funnel, provider quota/cost and quality, reliability/public probes/disk/backups, trace inspector, controlled exports.
8. **Replay/backfill and retention.** Historical data only when provable from existing records. Label origin/coverage and unknown outcomes. Compare projected facts against canonical business tables in staging. Add safe storage reference checks, rollup watermark, retention and reconciliation after backups. Baseline metrics and tune alert thresholds during production soak.

Keep an owner-run documented dashboard command for checking instrumentation status and event lag. All implementation changes come through staging/prod review and tested release, with additive migrations compatible with current volume data.

## 12. Analytics-specific acceptance tests

- One deterministic synthetic report can be observed from poll attempt through normalization, embedding, cluster decision, offer/commission, evidence retrieval, writer call, claim/draft, reviewer decision, stage and published revision. Each link is exact, with source policy and effective versions.
- A dismissed, deferred, invalid, duplicate or omitted candidate has a durable reason. No fabricated commission. A 304 has valid revalidation outcome with prior content counts, and a failed feed does not affect unrelated attempt history.
- Quota and provider failure cases reconcile local reservation, sent/unknown/terminal counts and actual accepted decisions. Tests include concurrent workers, process crash after reservation/send/response, retry, 429, 503, auth failure, local/provider limit, UTC and Pacific reset/DST.
- Writer draft, reviewer per-claim verdict, deterministic failures and subsequent rewrites link precise model attempts and evidence. Invalid/unoffered block, unsupported proposition, contradictory evidence and source grant changes produce specific hold reasons. Fixture quality evaluation supplies true denominators.
- Edition expected calendar includes missed slots even when no edition row exists. Plan generations, stage rejection, recovery/replan and final published/new/carried counts remain historically correct after crash/replay.
- Withdrawal and correction fully trace affected article/image/live/briefing/public state, safety containment timestamps and pending/recovered projection. Tests with models disabled verify safety outcome.
- Admin change/release/backup request may be accepted asynchronously, disconnected and repeated. Unique operation ID and status preserve the single outcome, including failure/rollback/unknown recovery. Stale restore rejected.
- Test exact expected counts with a known fixture dataset: unique vs attempts, success/hold, latency percentiles, zero denominators, slot misses, missing/legacy usage and late-event rollup recalculation. Metric views match canonical tables at their watermark.
- Inject fake credential sentinel, untrusted HTML/control sequences, malformed JSON, provider private reasoning-like metadata and arbitrary reader URL/query identifiers. Verify redaction, bounded schema, terminal/CSV safety and no unintended sensitive content in analytics/logs/exports. Only authorized business reasoning fields remain.
- Stress analytics with 270-endpoint synthetic attempts and concurrent reader traffic. Confirm query timeouts/limits, acceptable storage overhead and no starvation of rights/publishing work. Exercise GC/retention dry run and restore with active publication references and required audit history.
- Restore a backup of the expanded DB/media into isolated services and rebuild read models. Verify chronological trace, canonical published IDs, data coverage flags and quota accounting. Test missing telemetry periods and external probe outage. Pager labels those periods unknown or unobserved.

By completion, the owner can inspect a failed edition or a single article and follow its actual evidence-supported decisions, provider attempts, operations and corrective actions from the terminal. The ledger should explain what happened and enable measured improvements while retaining original newsroom data according to the approved policy.
