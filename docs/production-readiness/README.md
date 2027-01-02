# Production readiness

Red Letter's goal is an independently operating newspaper on its existing Azure VM. The owner can inspect, configure and recover the newsroom from Pager while automated services continue on the VM. The newspaper is scheduled for 00:00 and 12:00 UTC, with a target of 100 distinct, approved stories per edition.

The [original audit](audit.md) describes the 1 January 2027 production baseline and its findings. [Implementation status](status.md) tracks delivered work and outstanding gates. The original detailed build plan is available in Git at `d01b843:docs/production-readiness/README.md`.

## Architecture and constraints

- Use the existing Azure VM, public domain and approved public IP budget. The initial authorization covers up to $4/month of Azure credit for the public IP. Additional spending requires the owner's approval.
- Keep Rust, PostgreSQL with pgvector, Next.js and Caddy. The production image hosts the database and application services with distinct operating-system users and database roles. Preserve the existing publication, evidence, media and audit records during upgrades.
- Operate within the approved free model profile and conservative provider quotas. Surface changes in capacity and billing policy to the owner through the existing administration tools.
- Keep `staging` and `prod` as the long-lived branches. Tested `prod` commits publish immutable release artifacts for automatic host activation.
- Protect source permissions, independent verification, citation order, photo provenance, draft visibility and credential isolation. Every public revision must have a verifiable editorial and evidence record.

The [architecture guide](../architecture.md) identifies module ownership, data flow, persistent records and publication rules. Staging runs in isolation with its own data and the editorial API and bundled embeddings. See the [development guide](../development.md) for startup and testing.

## Pager and remote access

Pager provides both a terminal dashboard and a private browser workspace. It uses a versioned gateway over authenticated OpenSSH. The public web service and its database role are scoped to reader operations. Credentials and administration remain private.

The workstation connects through the owner's private SSH route. A recovery workflow can reopen the existing public SSH rule for a verified single address. The owner has separate native shell and Azure CLI access for infrastructure work. Delegated administration uses explicit roles and capabilities.

See [Pager](../pager.md) for installation, workspace features, commands, diagnostics and private-network setup.

## Secrets and configuration

Model credentials live in the protected credential volume and are bound to their purpose and verified HTTPS destination. The owner enters a replacement using Pager's masked terminal prompt. Rotation verifies the replacement before activation, records version metadata and supports rollback. An unset credential remains unset after restart.

Runtime settings and source overrides persist in PostgreSQL. Settings changes are validated and audited. Source retrieval, editorial use and image publication permissions remain independently scoped. Publication mode changes share the publication lock with the scheduler.

See [model setup](../model-setup.md), [production operations](../operations.md) and [source review](../source-review.md).

## Newsroom and publication

| Stage | Required behavior |
| --- | --- |
| Polling and discovery | Respect schedules, host backoff and conditional requests. Record observations, model-specific embedding identity and immutable cluster snapshots. |
| Commissioning | Select distinct coverage within capacity, preserving selected and alternate report IDs and editorial reasons. |
| Evidence | Retrieve authorized source content, retain addressable blocks, validate permitted hosts and bounded responses, and evaluate publisher independence. Verify image provenance and item grants independently. |
| Writer and reviewer | Record exact draft and evidence versions, material claims and citation checks. Commit approvals only after independent review. Recover jobs through fenced leases and bounded retries. |
| Edition | Use the approved current-version inventory, avoid overlapping prior coverage and require a nonempty front page. Future slots require every desk. A partial current-slot edition may publish new distinct coverage. |
| Reader | Expose authorized public revisions, ordered citations, available images, current story status and truthful delayed or unavailable states. |

Revalidation and reader-side checks must contain rights changes even when paid or free model requests are unavailable. Publication and correction operations retain the evidence record and stable public article identity.

## Edition throughput and model routing

The 100-story target depends on distinct eligible evidence, available provider capacity, successful writing and review. Track unique candidates, commissions, evidence readiness, drafts, approvals and new published articles separately from attempt totals. The provider calendar and the UTC edition budget are separate dimensions.

Use the [current model profile and quota rules](../model-setup.md). Gemini is the built-in free route. Actual provider limits, token usage and historical model lineage inform capacity decisions. Replacement work stays within configured attempt ceilings. Validate prompt and route changes against the same evidence fixtures and editorial quality checks.

Pager surfaces desk shortfalls, held jobs, retry deadlines, quota deferrals and approval yield. [Diagnostics](../diagnostics.md) explains report fields and the week-long comparison workflow. The remaining metric and retention proposals are in the [analytics design](analytics.md).

## Releases, backups and recovery

A production release includes verified provenance, exact image and deployment assets, migration inventory and compatibility information. One lock coordinates manual and scheduled host actions. Preflight uses disposable storage, and activation is journaled. A compatible failure can recover to the last known good release within a bounded retry budget.

Daily encrypted backups cover persistent data and the credential store. Verify manifests and practice restores in an isolated environment. Keep a copy at an authorized off-VM destination to cover complete VM loss. Host timers and the watchdog operate even when Pager is closed.

[Release and recovery](../release-recovery.md) contains the actual bootstrap, compatibility, backup and rollback commands. Database migrations are additive where possible and retain existing applied filenames and versions.

## Verification and remaining gates

The release workflow checks Rust, administration, reader integration, a disposable newsroom, image startup, service permissions and release compatibility. See [development and verification](../development.md). Production observation is still required for capacity, reliability and recovery objectives.

| Area | Remaining validation |
| --- | --- |
| Access and recovery | Owner recovery drill, independent encrypted backup destination and timed restore |
| Safety and reliability | Concurrent publication/revocation, job crash-injection, bounded automatic recovery |
| Editorial capacity | Actual independent evidence supply, model token budgets, approval yield and 100-story edition load |
| Reader | Production-sized performance, availability, accessibility and withdrawal refresh |
| Observability | Independent uptime monitoring, alert routing, retention policy and 14–30-day production soak |

Candidate service objectives require baseline measurements before adoption. These include 99.5% public availability, 95% of eligible polls starting within 15 minutes of their due time, 95% of eligible embeddings within 20 minutes, timely publication of verified complete editions, immediate rights containment and a recovery point within 24 hours with a timed restore within four hours.
