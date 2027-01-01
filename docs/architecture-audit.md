# Architecture audit

This audit covers the production newspaper, its newsroom, PostgreSQL, Pager and the release and recovery infrastructure. Production remains on the existing Azure VM, with the `staging` branch exercising candidate releases and `prod` publishing tested releases. The live pre-change inventory was 270 registered feeds and a 15-minute polling schedule.

## Work plan and gates

1. Inventory the live services, release and migration state, backup history, access controls, and current newspaper output.
2. Review service boundaries, ingestion, model scheduling, evidence and review, edition publication, reader behavior, database access and recovery tooling in parallel.
3. Correct reproducible problems at their owning component. Preserve existing state and make diagnostic schema changes additive so the previous binary remains usable.
4. Exercise backend tests, the administration database fixture, reader integration, isolated image startup, service permissions, and compatibility against the previous release. Promote a validated candidate through the existing production workflow.
5. Verify the installed release, public site, database migrations, scheduled services and a seven-day Pager export. Use [diagnostics](diagnostics.md) for a subsequent week of observation and incident investigation.

## Findings and changes

| Component | Finding | Change |
| --- | --- | --- |
| Feed discovery | Some transient failures lost their typed classification, and host-wide backoff could count as an endpoint failure. Live verification also caught a legacy constraint refusing the extended codes. | Retain structured errors and the queue schedule, respect `Retry-After`, widen the error-code constraint with a regression fixture, and surface persistence failures and reclaimed feed claims. |
| Model dispatch | Quota and provider backoff could interfere with fallback models, accepted decisions could remain unrecorded after interruption, and the half-day window needed to follow the provider day. | Separate per-model usage and retry windows from provider authorization, align Gemini windows to Pacific time, make lifecycle transitions explicit and record denied reservations with their own reason and timestamp. |
| Writer and review | A recovered draft or invalid review could leave the call without a clear outcome. A hold and a recoverable operational failure needed distinct treatment. | Record domain decisions in the job's transaction, validate review shape, retain holds for inspection, and reset the bounded failure budget for a deliberate manual retry. |
| Edition and public reader | A replayed approval needed to bind to the current evidence and draft. Preview card reads and publication revisions needed consistent selection. | Revalidate matching review evidence and approval, keep previews internally consistent and include relevant publication revisions in reader projections. |
| PostgreSQL | The operational ledgers needed time-range indexes and a way to summarize queue, evidence and quota behavior together. | Add targeted range/expression indexes and a separate indexed model-deferral ledger; produce a repeatable-read report with a bounded window and query timeout. Grant only the access needed by each service. |
| Pager | The existing dashboard could expose an instantaneous state without a portable incident timeline. | Add bounded, structured exports, current host and backup status, a seven-day analytics view, limited database paging and more robust refresh, transport and navigation. |
| Backup and release | A failed probe of the active credential version could yield an unusable credential archive. | Require a successful probe before completing the backup. Inspect complete manifests in Pager and continue to use the verified host recovery and release workflow. |
| Reader and branding | The static dark-screen logo and favicon lacked contrast; error and saved-story paths needed verification. | Provide contrast-aware artwork and favicon styling, correct the error-page icon and validate saved story identifiers. |
| Deployment footprint | The legacy Vercel project was connected to the repository while Azure served the production domain. | Pause the legacy project and disconnect its Git integration. Production release and hosting remain on Azure. |

## Production baseline

The database was inspected using read-only queries before the changes. It had 56 public tables, 22 recorded migrations, roughly 330 MiB of data and approximately 18,000 feed reports. No invalid indexes, unvalidated constraints or blocked database connections were observed. The reader role had no write privileges. PostgreSQL had accumulated substantial temporary-file writes, so query costs and the change in temporary-file counters remain important to track during the soak. The host had roughly 53 GB of available disk space, an active release timer, backup timer and watchdog, and two encrypted backups. These are observations at the time of the audit.

Polling was active. The feed registry contained 270 entries, with transient failures and gradually updated per-feed schedules. Gemini's live writer/reviewer activity included some provider availability failures and timeouts. There had been a published edition, but the next edition's eligible coverage remained limited by independent retrieved evidence and completed reviews. The target remains 100 stories. Progress toward it is now measurable without changing the editorial gates.

## Verification and observation

The local audit uses the existing backend, frontend, administration and release-image tests, plus diagnostic fixture checks for the report window, redaction, permissions and partial-report behavior. The production workflow repeats the release checks and compatibility test. See [release and recovery](release-recovery.md) for the deployment and rollback contract.

The following require repeated production observations over the coming week.

- Poll delivery, failed sources, actual scheduling lag, retrieval yield, evidence-independent coverage and edition size.
- Model reservations and dispatch, provider availability and 429 responses, token usage, accepted review yield, held jobs and job age.
- Database connection pressure, rising temporary bytes since statistics reset, table growth, autovacuum, expired leases and stale lifecycle outcomes.
- Backup freshness, an independent recovery copy, actual restore viability, release health, public HTTPS access and disk headroom.

The single-VM topology is a shared failure domain. Encrypted backups, rollback and the watchdog provide recovery mechanisms. An automated off-VM backup copy, independent uptime alerting, provider token-budget calibration and a full production-volume load/soak test remain follow-on work. No paid infrastructure or model usage is required for this audit.
