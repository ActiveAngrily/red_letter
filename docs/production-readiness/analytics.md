# Newsroom analytics design

Pager combines current business state, durable operational facts and bounded aggregate reports. The aim is to explain an edition hold, trace a published story to its actual evidence and review, and measure whether changes improve throughput and editorial quality.

[Diagnostics](../diagnostics.md) documents implemented exports and fields. [Implementation status](status.md) identifies completed instrumentation and remaining gates. This design includes proposed metrics, service objectives and retention policies that still require measurement or implementation. The original detailed design is available in Git at `d01b843:docs/production-readiness/analytics.md`.

## Data ownership and lineage

Use the existing PostgreSQL instance. The newsroom's business tables hold canonical evidence and publication state. Operational attempts and events record transitions and observed results. Pager reads bounded projections from both.

| Records | Purpose |
| --- | --- |
| `feed_health`, feed poll attempts, report observations and metadata revisions | Scheduled and actual polling, failure or retry reason, original publisher and observed report version |
| Embeddings, discovery membership events and immutable cluster snapshots | Model/input identity, contextual clustering and the exact evidence available to the editor |
| Assignments, versions, sources, jobs and job attempts | Commission decisions, selected/alternate reports, leases, priority, failures and retries |
| Source snapshots and retrieval observations, image candidates and assets | Authorized evidence blocks, extraction method and version, fallback and image rights/provenance |
| Newsroom model calls and model deferrals | Actual provider/model/role, local quota reservation, dispatch, response, parse and committed decision |
| Drafts, reviews, dependencies and citations | Exact context, editorial reasons, deterministic checks, per-claim evidence and reviewer decisions |
| Edition plans, staged bundles, articles, revisions and editions | Eligible inventory, missing desks, distinct new coverage, activation, public revision and correction history |
| Stage runs, pipeline events, admin operations and audit, host and release records | Correlated run/operation outcome, configuration change, resource health, deployment and recovery |

Use stable report, cluster, article and job identities and immutable version IDs for exact joins. Execution IDs identify actual stage runs, job attempts and model calls. Link a model result to its downstream decision or draft using the recorded ID. Record event times in UTC, source publication times separately and elapsed durations from monotonic clocks where available. Provider quota reset calendars remain explicit.

State transitions and associated business outcomes commit together. Reserve long-running work before dispatch, persist the observed result and fence completion to the active job and version. Expired and unknown outcomes remain visible for recovery. Derive counters from unique fact rows. Keep late or missing measurements distinguishable from recorded failure, and expose report cutoff, coverage and freshness.

## Metric catalogue

| Metric group | Definitions |
| --- | --- |
| Polling | Eligible due attempts completed within grace / eligible expected attempts. Successful modified responses plus valid 304 responses / completed non-skipped polls. Report schedule lag, latency, overdue age, unique metadata yield and source freshness. |
| Discovery | Eligible unique inputs processed / eligible inputs, cache hits, backlog age and observation-to-cluster delay. Measure precision, recall, false merges and splits against labeled fixtures. |
| Evidence and images | Full authorized page/API successes / fresh attempts, separate cache and feed-brief fallback counts, distinct eligible publisher groups, image grant/credit failures and asset integrity. |
| Editorial funnel | Distinct eligible snapshots, offered candidates, explicit decisions, assignments, sufficient evidence, drafts, checks, reviews, approvals, staged and published new stories. Count attempts separately. |
| Editorial yield | Accepted commissions / offered eligible candidates, sufficient evidence / commissions, first-pass approvals / first drafts reviewed, eventual approvals / reviewed current versions. Report rewrite and hold rates and reasons. |
| Editorial quality | Claims with approved evidence / claims checked, paragraph citation integrity, headline and summary support, independence, justified primary-source exceptions, corrections and withdrawals. Compare against human-reviewed samples. |
| Provider capacity | Per-model and role reservations, local remaining allowance, actual dispatches, unknown outcomes, token usage, errors, cooldown and provider reset. Compute attempts and tokens per approved story with linked failed and rewrite work. |
| Publication | Expected edition slots, distinct approved and published stories, desk coverage, shortfall, stage rejects, activation delay and previous issue duration. |
| Reader and host | Public probe availability, route latency, worker liveness, queue age, DB connections and locks, temporary-file and storage growth, release outcomes, backup age/copy and measured restore duration. |

Report measurement units, time window, dimension, counts and denominator. Use an unknown value when required data is missing or the denominator is zero. Compare cohorts by edition slot, desk, source, model/prompt, release and policy where available. Provider pricing and billing need independent confirmation before estimating cost.

## Investigation and editorial evidence

Use an edition slot to inspect the current inventory, desk coverage, blockers, holds and available provider capacity. Drill from an assignment and job to its immutable cluster snapshot, exact authorized retrieved blocks, draft and independent review, approved revision, edition and later revalidation. The operator can investigate observed decision reasons and evidence when those records exist.

Structured rationale includes the offered candidate, source and novelty decisions, retrieval failure reason, material claims with exact snapshot/block references, deterministic checks, reviewer findings and the accepted or held result. Retain concise business rationale and verified state changes. Private model reasoning is excluded from the analytics contract. Restrict access to raw evidence, prompts and model outputs.

Use the [Pager commands](../pager.md) and [diagnostics report guide](../diagnostics.md) for available investigations and exports. Current report data comes from bounded private gateway requests.

## Service objectives to calibrate

These are proposed starting thresholds. Measure a 14–30-day baseline and adjust using actual workload, rights, source availability and host capacity. Record coverage and authorized exclusions.

| Signal | Candidate target |
| --- | --- |
| Public availability | At least 99.5% successful probes on a rolling 30-day window, with an independently observed outage signal when available |
| Polling | At least 95% of eligible polls start by due time plus 15 minutes, and at least 90% of direct-source completed attempts healthy over seven days |
| Discovery | At least 95% of eligible inputs embedded within 20 minutes and clustered within 30 minutes |
| Stage and job liveness | Unpaused heartbeat within twice the stage interval plus timeout, expired claims reclaimed within two minutes of eligibility |
| Model attempts | Unknown or expired in-flight reservations classified within timeout plus 60 seconds |
| Edition activation | At least 95% of verified complete scheduled issues activated within five minutes of the slot, across a cohort of at least 60 slots |
| Rights containment | Effective immediately in authoritative state or within a tested five-second propagation bound regardless of model/worker availability |
| Recovery | Local and off-VM recovery point within 24 hours where available, timed isolated restore within four hours |
| Storage and spend | Maintain measured safe disk reserves, initially 20% headroom, and stay within approved operational budgets |

An alert should identify the affected stage or entity, evidence, current state, next eligible action and any recovery outcome. Deduplicate repeated incidents by rule and scope. Authorized pauses and expected retry/reset windows remain visible. Route persistent service, safety, disk, release and backup failures to the owner even when Pager is closed, using an approved notification destination.

## Retention, safety and performance

The initial proposals below require sizing and policy checks before deletion. Active assignments, staged editions, retained public revisions and required correction trails retain their permitted evidence and dependencies. Test retention with dependency checks, dry runs and isolated restores.

| Records | Proposed initial retention |
| --- | --- |
| Operational fact and attempt details | 90 days hot, hourly or daily summaries for 12–24 months |
| Administration, release and backup history | At least 12 months, with critical manifest and revision references retained |
| Protected debug and rejected diagnostic payloads | 14–30 days after retry and recovery needs expire |
| Unreferenced metadata, embeddings, evidence and assets | 30–90 days after policy and reference validation |
| Reader telemetry | Bounded aggregate history and daily summaries |
| Encrypted backups | Seven daily and four weekly bundles if measured storage permits |

Limit query windows, pages, row counts and statement durations. Track table/index sizes, WAL, temporary writes and aggregate query costs. Use ordinary indexed tables and bounded SQL reads until measured load justifies additional rollups. Keep business decisions and safety updates authoritative even if diagnostics are temporarily unavailable.

Exports contain approved dimensions, counts, time ranges and safe identifiers. Protect credential values, raw authorization headers, unrestricted source bodies and sensitive model payloads. Sanitize control characters and spreadsheet formulas. Apply role-specific access, output limits and audit scope at the gateway.

## Acceptance checks

- Exercise concurrent workers, retries, partial model answers, quota deferrals, stale leases, recovered attempts and duplicate operations. Business outcomes and their history must agree.
- Verify known fixture cohorts for distinct versus attempt counts, unknown measurements, missing slots, late events, citation/evidence integrity and reasons for held, excluded and published stories.
- Change rights while models are paused and during staging. Validate public content and asset access, correction/withdrawal effects and their timestamps.
- Exercise interrupted releases and backups, compatible rollback and isolated restore with persistent IDs and state.
- Stress bounded diagnostics alongside ingestion and reader traffic. Check redaction against synthetic secrets, untrusted input and export formats. Check timeouts, storage growth and the ability to rebuild derived views.
