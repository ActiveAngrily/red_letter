# Red Letter production-readiness build plan

**Project:** Red Letter

**Operator console:** `red-letter-pager`

**Status:** Original architecture and implementation sequence. See the
[implementation status](status.md) for delivered changes and remaining gates.

**Baseline:** 1 January 2027, `prod` commit `dbf7b0c95d568fd5c498725034d908c7f4a46b75`.

Read the [comprehensive audit](audit.md) for 20 prioritized groups of findings, specific code references and regression cases. The [analytics engine design](analytics.md) defines the data, metrics, decision records, dashboards, retention and incident investigation system in detail.

## Recommended direction at a glance

Production has the core newsroom, database, reader and deployment tooling. The analysis found that safety, credentials, recovery and observability need systematic work before unattended operation is reliable. At the audit snapshot the latest GitHub release succeeded, the public front page returned 503 and SSH from the current Mac timed out. The precise, current internal edition blocker and running image still need authorized read-only inspection.

The recommended order is to establish safe owner access and recoverable backups, close the publication/credential safety gaps, deliver the first version of Pager, then separate service privileges and harden releases. Instrument the existing pipeline before extracting modules. Finish ingestion, quality, edition and reader improvements in independent tested slices. All default services remain on the existing VM and use the existing stack and free provider route.

| Jump to | Contents |
| --- | --- |
| [Architecture](#2-architecture-decision) | Deployment topology and trust boundaries |
| [Red Letter Pager](#3-red-letter-pager) | Terminal UI, commands, roles and operator workflows |
| [SSH and Azure](#4-ssh-azure-and-networking) | Reliable connectivity, host shell and Azure CLI |
| [Secrets and config](#5-secrets-and-configuration) | Credential rotation, protected store and typed config |
| [Code organization](#6-backend-modularity-and-repository-layout) | Proposed modules, ownership and interfaces |
| [Pipeline](#7-durable-newsroom-and-data-model) | Durable jobs, feed/evidence/writer/reviewer and publication |
| [100-story capacity](#8-edition-throughput-and-model-routing) | Role budgets, quotas, throughput and quality evaluation |
| [Edition and reader](#9-edition-policy-and-reader-behavior) | Launch policy, delays, safety and reader availability |
| [Infrastructure and CI/CD](#10-production-infrastructure-and-continuous-delivery) | Verified releases, backups and reliable recovery |
| [Tests](#11-test-and-verification-strategy) | Complete integration, fault, security and release gates |
| [Build milestones](#12-detailed-implementation-milestones) | Sequenced work, estimated effort and acceptance criteria |
| [Decisions](#14-decisions-to-confirm-before-implementation) | Owner's topology, publication and backup choices |

## 1. Goal and constraints

Red Letter should operate as a newspaper the owner can manage from their regular terminal. The pipeline should keep running when the owner's Mac is disconnected and when the terminal console is closed. Routine feed polling, clustering, commissioning, writing, independent review, edition staging, activation, retries, maintenance and releases should run on the VPS. The owner needs an understandable interface to inspect why a component is delayed, change supported settings, replace credentials and recover from common operational failures.

The architecture should make it practical to change an individual module, such as writer routing or feed ingestion, without reworking the rest of the product. The dashboard should provide controls and explanations through supported APIs, with an explicit owner shell for exceptional system administration. The system should use durable queues and clearly defined data ownership so restart and deploy behavior is predictable.

### Non-negotiable design constraints

- Existing Azure VM, existing public domain and existing approved public IP budget. The owner authorized up to $4/month of Azure credit for the IP alone. Additional spending requires explicit approval.
- No paid model calls or new paid services in the default design. Keep the observed free OpenRouter and Gemini profile within verified current provider allowances. A provider billing or quota change must be visible and acted on conservatively.
- Keep Rust, PostgreSQL/pgvector, Next.js and Caddy. Recover and preserve existing newsroom, published article, media and audit data. Prefer incremental migrations over a rewrite.
- Keep the two long-lived branches `staging` and `prod`, with short descriptive feature branches during implementation. A tested prod commit automatically produces a deployable release. No repeated hand-operated portal deployments.
- Preserve the existing article/evidence safeguards, publisher and item-specific permission distinctions, citation order and image provenance. The owner has recorded source approvals in the current registry. Future approvals and scope changes need traceable records.
- Authentication credentials are entered by the owner in a hidden prompt and handled by the application/SSH. Secret values do not go through a chat, agent, clipboard reader, shell arguments, CI artifacts, logs or general-purpose analytics.
- Target 100 distinct quality stories per edition as a planning goal. Measure realistic provider/source capacity, freshness, independent sources and review outcomes. The edition policy must disclose shortfalls and carry-forward.
- The owner previously requested one Docker container. This plan proposes a fixed four-service deployment as an explicit topology decision for later approval, in order to preserve simplicity while strengthening isolation. An interim one-container path is also specified.

## 2. Architecture decision

Retain a **modular monolith** in the backend. Define clear Rust modules with typed inputs and outputs, explicit ownership of tables and state transitions, and interfaces for the few pieces that genuinely need substitution (provider, HTTP transport, clock, media store and credential store). PostgreSQL remains the durable system of record and job scheduler. The same code can run in different process modes and existing transactional guarantees remain available.

Separate operating-system trust boundaries even where code is shared. The highest-leverage improvement is a small, fixed Compose project on the same VM, with the database and public/private processes independently restartable.

| Decision | Proposed direction |
| --- | --- |
| Deployment | One Azure VM, one production Compose project, one versioned release manifest. Four regular containers as the initial target: PostgreSQL, private newsroom/control processes, read-only Rust reader API, Next.js web. Caddy and a minimal host supervisor/gateway stay on the host. A migration/backup task runs temporarily when needed. |
| Code organization | One Rust application with clear domain modules, common test harness and limited traits for genuine boundaries. One Next.js reader. One Python terminal client and small private gateway. |
| Queues | Durable PostgreSQL jobs with per-stage claim/lease/retry semantics. No separate broker for the current workload. |
| Secrets | Host-managed protected credential files, references in ordinary config, per-service access, versioned masked rotation workflow. No provider keys in DB exports. |
| Admin transport | OpenSSH with verified host key, a versioned private protocol and server-side authorization/capability checks. Owner's regular CLI or real SSH shell for host/cloud administration. |
| Observability | PostgreSQL event and fact records plus finite structured service logs, lightweight host monitoring and a read-only analytics API used by Pager. |
| CI/CD | Protected staging/prod promotion, tested immutable artifacts with verified provenance, declarative host setup, last known good release and bounded automatic rollback. |
| Data recovery | Coordinated PostgreSQL/media backups with manifests and an actual restore rehearsal. Off-VM encrypted copy to an already authorized destination. |

This is four persistent service containers at most for the core system, plus explicitly bounded optional tasks. It is a proposal to improve service isolation while preserving a single VPS and manageable deployment. If the owner requires one literal application container, first implement distinct process users, protected credential mounts, a separated host gateway and DB roles within the existing packaging. Freeze the larger topology change until the owner approves it. A single process namespace still provides weaker isolation and restarting the bundle will restart PostgreSQL.

The private newsroom container can run worker and scheduler processes from the same Rust binary under distinct UIDs and narrow credentials. If there is a justified external publisher API, run it as an internal service using only the publication interface. For production managed publication the worker can call the existing transactional domain service internally. The generic HTTP mutation/fixture endpoints are unnecessary for the public web stack.

### Proposed production topology

```mermaid
flowchart LR
    User["Owner terminal"]
    Pager["red-letter-pager"]
    Cloud["Azure CLI using owner identity"]
    SSH["OpenSSH with verified host key"]
    Gateway["Host operator gateway"]
    Host["systemd release / backup / watchdog"]
    GH["Verified GitHub prod release"]
    Public["Reader browser"]
    Caddy["Caddy HTTPS"]
    Web["Next.js web"]
    Reader["Rust reader API"]
    News["Private Rust newsroom & scheduler"]
    DB[("PostgreSQL + pgvector")]
    Storage[("Evidence / media volume")]
    Secrets["Host credential store"]
    Feeds["Permitted RSS and source hosts"]
    Models["Approved editor / writer / reviewer"]

    User --> Pager
    Pager --> SSH --> Gateway
    Pager --> Cloud
    Cloud -->|Explicit VM and NSG operations| Host
    GH --> Host
    Gateway -->|Scoped operations| Host
    Gateway -->|Private typed admin protocol| News
    Public --> Caddy --> Web --> Reader
    Reader -->|Read-only projection| DB
    Reader -->|Authorized read| Storage
    News --> DB
    News -->|Verified evidence / files| Storage
    Secrets -->|Purpose-scoped runtime access| News
    Secrets -->|Role credentials| DB
    News --> Feeds
    News --> Models
    Host -->|Health, backups, releases| DB
    Host -->|Versioned services| News
    Host -->|Versioned services| Reader
    Host -->|Versioned services| Web
```

Only the public web ingress and the approved owner/admin SSH route are public. Reader and application networks are private. Database, private publisher, provider credential store and admin control have no public listener. The public web process receives neither Docker daemon access nor newsroom/database write credentials. The owner shell is a separate trusted route.

Staging is an isolated environment with its own database and media volumes, strict preview authentication, test source registry and mock model adapters during CI. A local workstation can run it when needed. Continuous staging should not compete with production on the small VPS. Rehearse the production topology using ephemeral CI services and a disposable isolated restore. Production startup must refuse preview mode and reject fixture seed/publish endpoints.

## 3. Red Letter Pager

### 3.1 What exists today

The repository already has a curses UI at [ops/admin/redletter-admin.py](../../ops/admin/redletter-admin.py), a host wrapper at [ops/admin/redletter-admin](../../ops/admin/redletter-admin) and a Rust JSON admin backend at [backend/src/admin.rs](../../backend/src/admin.rs). The UI has Overview, Feeds, Settings, Models, Newsroom, Editions, Images, Database, History, System and Access views. Commands exist for editing feeds/settings, credentials, job retry, edition stage/publish, token creation and a bounded owner read-only SQL console.

The existing command documented for the owner is:

```sh
ssh -t -i .deployment/azure-prod -o IdentitiesOnly=yes redletter@redletter.page redletter-admin
```

It requires the current owner identity and working SSH access from the repository root. This audit verified the source and runbook, but a TCP connection to port 22 timed out from the current Mac, so a successful live TUI login could not be confirmed. There is no installed desktop Pager client that orchestrates Azure CLI/SSH yet.

### 3.2 Intended operator experience

Install the local command `red-letter-pager` on the owner's Mac/Linux terminal. It opens a responsive, keyboard-driven TUI over the same supported private gateway. The owner selects a known environment once and a visible context header always shows production or staging, SSH/host-key state, server identity, running release, UTC time and freshness.

Illustrative screen (no production numbers implied):

```text
 RED LETTER PAGER              PROD  redletter.page       11:42 UTC
 [Connection: OK]   [Release: …]   [Reader: DELAYED]  [Next: 12:00]

 Overview   Pipeline   Sources   Models   Editions   Analytics
 Operations   Config   Secrets   Data   Access   History

 EDITION READINESS                 PROVIDER BUDGET
  approved     64 / target 100       Editor     2 / 3 accepted runs
  new          57                    Writer     118 calls remaining
  carried       7                    Review     reserved for 15 jobs
  desks         6 / 7                Next quota reset: ...
  blocker       Politics evidence

 NEWSROOM                          SERVER
  RSS poll     last ...               disk / RAM / CPU ...
  Embedding    18 due                 last backup ...
  Retrieval     2 retrying            worker heartbeat ...
  Review        4 pending             deployed SHA ...
  Publication   awaiting criteria     last error ...

 Enter details  / search  r refresh  ? help  : commands  q quit
```

The actual numbers in Pager will come from the analytics read models. Each indicator should drill into the precise operation or entity responsible for it. Color is supplementary. Text, icons and state labels remain understandable in monochrome or a small terminal. The interface should handle resize, timeouts, keyboard, Unicode, loading, offline/stale data, empty datasets, explicit confirmation, scrolling, search, pagination and exports. It must never freeze during a multi-minute poll/release.

### 3.3 Screens and capabilities

| View | What to show | Typical supported actions |
| --- | --- | --- |
| Overview | Public status, last/next issue, fresh and carried counts, missing desks, pipeline health, provider budgets, recent failures, alerts | Drill down to blocker. Refresh. Acknowledge incident |
| Pipeline | Stage runs, durable jobs, priority/due time, attempt history, current lease, exact failure reason, trace ID | Pause/resume an independent stage. Schedule. Cancel eligible pending work. Retry transient/held work after showing eligibility |
| Sources | Feed endpoint, publisher, region/desk, discovery vs evidence policy, item permissions, health, lag, 304 and failures, last change | Add feed. Test. Enable/disable polling. Change interval or categories. Inspect/review a rights grant separately |
| Models | Per-role active route, actual model, provider/credential reference, prompt revision, quotas, latency, tokens, outcomes, cooldown | Verify metadata. Set validated route. Test with free synthetic request when owner chooses. Adjust supported budgets/prompt revisions |
| Editions | Current/next slot and plan generations, selected inventory, coverage, stages, missing/held reasons, scheduled and actual times | Explain an issue. Rerun planning. Stage eligible inventory. Activate due verified edition. Approved launch policy controls |
| Analytics | Funnel, provider usage/cost, source contribution, evidence and review quality, storage, latency, incidents, comparison | Filter by time/edition/source/desk/model/version. Drill to linked evidence/decision reports. Export permitted CSV/JSON |
| Operations | VM/server, containers/services, host/resource health, releases, backups/restore drills, uptime/probes, disk pressure | Check status. Restart selected service safely. Validate/deploy approved release. Pin/quarantine/rollback. Backup. Prepare restore. Open owner shell |
| Config | Effective value, type, range, default, origin, revision, consumer, restart/hot-reload behavior and validation feedback | Compare and edit supported setting. Add typed namespaced custom metadata. Preview/diff and apply. Rollback an exact prior revision |
| Secrets | Credential name, provider, intended project label, version, active consumers, configured state, last verification, expiry/rotation metadata | Set/rotate/verify/revoke/unset through hidden input. Never display existing value |
| Data | Role-appropriate table/read-model list, row counts, constrained field selection and filters, evidence/provenance relationships | Bounded read-only queries against dedicated analytics role. Export permitted fields. Inspect row and linked IDs |
| Access | Operator identities, assigned role/capabilities, key registration, short-lived delegated sessions, expiry/revocation | Create/revoke delegated access with clear scope, owner-only privileged assignment, manage personal SSH access |
| History | Config changes, operations requested/completed/failed, actor/time and result, release/backup/incidents | Inspect exact before/after nonsecret diff, undo supported revision with conflict checks, export audit |

### 3.4 Command-line parity

The TUI and scriptable command-line share one backend protocol and authorization checks. The following table specifies future commands for implementation.

| Planned command | Purpose |
| --- | --- |
| `red-letter-pager --env prod` | Open the interactive dashboard using a configured trusted SSH alias |
| `red-letter-pager doctor --env prod` | Diagnose local CLI availability, DNS, TCP/SSH host key, auth, gateway version, runtime status and public response |
| `red-letter-pager status --json` | Bounded, redacted machine-readable status including actual release and worker heartbeats |
| `red-letter-pager access repair` | Show a single-address NSG repair proposal when SSH is blocked, then apply the owner's explicit confirmation |
| `red-letter-pager vm shell` | Open a real interactive SSH session as the owner |
| `red-letter-pager azure -- <az arguments>` | Run an explicit Azure CLI command from the owner terminal using its Azure login |
| `red-letter-pager vm azure-shell` | Open an optional owner-controlled SSH Azure CLI session on the VM if the CLI has been set up there |
| `red-letter-pager vm doctor` | Request the gateway's fixed host/resource diagnostics |
| `red-letter-pager pipeline pause <stage>` / `resume` | Independent supported stage controls with reason and audit |
| `red-letter-pager job explain <job-id>` / `retry <job-id>` | Inspect exact evidence/lease/outcome. Retry only through the typed workflow |
| `red-letter-pager feed test <source-id>` / `poll <source-id>` | Test or schedule a source without directly editing SQL |
| `red-letter-pager config show <key>` / `edit <key>` | Inspect effective settings and apply a validated revision |
| `red-letter-pager secret rotate gemini` | Hidden owner input, provider verification, atomic activation and consumer acknowledgment |
| `red-letter-pager secret verify openrouter` | Metadata verification and masked status |
| `red-letter-pager edition explain --slot <UTC-slot>` | Trace unmet section/capacity/evidence conditions and next action |
| `red-letter-pager analytics funnel --from <date> --to <date>` | Read-only aggregated evidence and publishing funnel |
| `red-letter-pager deploy history` / `deploy status` | Desired/running/known-good releases, stage results and health |
| `red-letter-pager deploy rollback <release-id>` | Preview compatibility and roll back to a verified known-good release when permitted |
| `red-letter-pager backup create` / `backup list` | Schedule an encrypted backup, inspect age/checksums and copy status |
| `red-letter-pager restore plan <backup-id>` | Review restore into a named isolated environment, requiring a separate explicit live restore action |

Every operation reports a stable operation ID when it can outlive the SSH request. The user can leave the console, reconnect, and query status by ID. No routine troubleshooting requires manual PSQL updates or browser-run scripts.

### 3.5 Implementation of Pager and transport

Reuse the existing Python standard-library/curses interface initially. Extract transport, protocol, view components, cache, command parsing, error handling and tests. This avoids moving the existing UI into a new framework while stabilizing the server. The local launcher uses the OS OpenSSH client with argument arrays, known environment alias, explicit connect/operation deadlines, host-key verification and a bounded JSON request over stdin. It can also offer a remote terminal-compatible TUI using the same backend.

Replace the schema-owner Docker exec per request with a private structured gateway. The gateway runs outside the web stack under a dedicated host account, either invoking fixed narrow actions via root-owned helpers or connecting to a Unix socket on the private admin service. The admin service does the DB-backed commands with a narrowly scoped role. On the current host, a compatibility wrapper can temporarily retain the old protocol while the new one is verified. Do not remove the old SSH console until parity, recovery and role tests pass.

The protocol needs:

| Part | Specification |
| --- | --- |
| Handshake | Protocol major/minor version, application release/schema version, environment and server instance ID, authenticated actor/capabilities |
| Request | Operation name, request UUID, idempotency key for mutations, expected entity/config revision, validated typed parameters |
| Response | Structured data or stable error code, correlation/operation ID, accepted/queued/succeeded/failed/conflict/unknown state, revision and timestamp |
| Long operations | Commit requested operation, execute asynchronously, write terminal result with progress, cancel only supported phases, resume after reconnect |
| Data | Bounded page size, cursor, sorting/filter schema, per-role projection and sanitized text. No arbitrary backend URL, shell fragment, Docker target or SQL owner credential |
| Compatibility | Accept known old protocol version during migration. Reject incompatible client with install/update guidance. API turns can be tested using fixture transport |

An administrator can always intentionally use the owner shell outside the gateway. The regular gateway does not accept arbitrary shell snippets from a TUI text field. This protects both operator input handling and delegated accounts. It also makes auditing actions and safely retrying them practical.

### 3.6 Operator permissions and audit

Define roles explicitly so the UI and server agree. The owner is authenticated through their own SSH identity. A delegated SSH account with server-side identity mapping and a forced command may use a scoped expiring role token during transition. Prefer per-operator keys or short-lived access bindings over a shared token for long-term identities. Do not issue token values to logs or command-line arguments.

| Capability | Viewer | Editor | Operations | Administrator | Owner |
| --- | --- | --- | --- | --- | --- |
| Aggregated health, permitted read views | Yes | Yes | Yes | Yes | Yes |
| Private editorial details | Scoped | Yes | Incident-specific summaries | Yes | Approved detail |
| Feed scheduling/testing and editorial retry | No | Yes | Limited restart/retry | Yes | Yes |
| Source/body/image grant approval | No | No | No | Explicit permission | Yes |
| Model settings / prompt changes | No | No | No | Yes | Yes |
| Credential rotation | No | No | No | Explicit write-only capability | Yes |
| Safe service repair/backup/deploy commands | No | No | Allowlisted | Scoped | Yes |
| Access delegation | No | No | No | Limited delegation | Yes |
| Azure resource operations and host shell | No | No | Fixed approved diagnostics only | As assigned | Yes |
| Schema migration/live restore/destructive tasks | No | No | No | Preview only | Explicit owner action |

Each admin mutation records authenticated actor, environment, target, requested revision, sanitized before/after, request ID, result and UTC timestamp. Conflict returns the current revision and change diff. Secret rotation records only nonsecret metadata. Audit access and analytics queries must not retrieve credentials. Administrative shell access deliberately uses separate SSH and cloud authorization. Host and Azure auditing should identify that session.

## 4. SSH, Azure and networking

### 4.1 Normal daily access

Use a documented SSH host alias with the existing server's verified host key. The private SSH key lives in the operator's normal secure location and may be unlocked through the existing SSH agent or OS keychain. The application stores nonsecret alias metadata and expected server identity. It does not copy private key material or create/decrypt provider secrets locally.

On connection, Pager distinguishes DNS failure, TCP timeout, changed host key, missing/expired operator credential, rejected identity, unsupported gateway version and application unavailability. A host key mismatch requires the operator to verify a legitimate server replacement before changing the trust record.

The terminal UI on the VPS works over direct SSH. The local Pager acts as the stable entry point and transports typed calls through that SSH endpoint. If the application is unhealthy, host-level status, release history and backup availability remain obtainable through the supported gateway commands, with a separate owner shell available.

### 4.2 Dynamic public IP repair

The preceding session used Portal Run Command because the user's public IP changed and the existing inbound SSH rule no longer matched. The current audit again observed an SSH timeout. Build the self-service recovery around native Azure CLI.

1. Pager checks DNS, the SSH port and the existing trusted host identity where reachable.
2. When access is blocked, the owner chooses the explicit repair command. Use the local Azure CLI with the owner's authenticated Microsoft Entra session. If CLI is not installed or signed in, show the installation/authentication step within the owner terminal. Azure CLI supports interactive sign-in and MFA. [Azure CLI authentication](https://learn.microsoft.com/en-us/cli/azure/authenticate-azure-cli-interactively)
3. Read subscription, resource group, VM, NIC, NSG and the exact existing inbound SSH rule, currently documented as `TemporarySetupSSH` in `red-letter-prodNSG`. Verify the destination, protocol, port and identity.
4. Validate the owner's intended current single public IPv4 /32 (with an explicit separate IPv6 design if applicable). Display a before/after diff of just the source prefix and explain which prior address loses access. The owner confirms this narrow firewall change once in their own TUI.
5. Apply the intended source-prefix update using the Azure CLI NSG rule operation. Read it back and reattempt SSH with strict host-key checking. Report success or the exact failure, with one bounded retry. [Azure NSG rule CLI](https://learn.microsoft.com/en-us/cli/azure/network/nsg/rule)
6. Record the operation ID, target rule, result and actor. Do not store Azure access or refresh tokens in Red Letter.

Never broaden SSH to all addresses to work around access friction. If dynamic IP changes are frequent, a separately approved private tunnel/VPN can be evaluated later. It must fit the no-new-cost constraint, support the terminal workflow, and have revocation and break-glass instructions. Do not introduce it until the direct SSH repair and host gateway are stable.

Azure Bastion Developer is advertised without a fee and supports a limited set of regions, including Central India, but Microsoft describes it for development/testing with limited capability. Dedicated Bastion tiers are paid. The initial plan uses the existing public IP and narrow rule and does not depend on Bastion. [Azure Bastion SKU comparison](https://learn.microsoft.com/en-us/azure/bastion/bastion-sku-comparison)

### 4.3 Ability to run arbitrary host and Azure commands

There are two distinct operating contexts the owner can open from Pager.

- **VM shell.** A real SSH session to the VPS lets the authorized owner use Linux commands, systemd, Docker, PostgreSQL diagnostics and their allowed sudo operations directly. Pager returns to its status screen when the shell exits. A delegated viewer/editor receives no shell.
- **Azure CLI.** A local `az` command interacts with Azure's control plane using the owner's Azure login, including VM and NSG operations. Pass through arguments explicitly as arguments. Show the current subscription and resource context before changes. Azure RBAC determines what the command can do. The owner is also free to install Azure CLI on the VPS for a deliberate interactive remote session and use their own device/browser authentication where allowed. A separate user-scoped temporary CLI config directory and logout prevent mixing that login with the worker's runtime credentials. [Azure CLI interactive sign-in](https://learn.microsoft.com/en-us/cli/azure/authenticate-azure-cli-interactively)

Root/operator shell access is different from allowing the application or delegated users unrestricted cloud access. If a future automated host component genuinely needs Azure APIs, use a managed identity with an explicitly minimal role and isolate metadata access. Managed identity does not incur its own charge, but Azure operations/resources can. A VM identity is available from its metadata endpoint to processes with network access to it, so avoid granting it broad subscription rights. [Managed identity authentication](https://learn.microsoft.com/en-us/cli/azure/authenticate-azure-cli-managed-identity) and [Azure instance metadata security](https://learn.microsoft.com/en-us/azure/virtual-machines/instance-metadata-service#security-and-authentication).

Maintain Azure action Run Command only as a break-glass recovery path when normal SSH is unavailable. It executes privileged scripts, serializes execution, does not support interactive prompts and limits returned output. It is unsuitable for routine TUI or secret entry. The recovery catalog should contain fixed diagnostics, service/SSH repair and verified release recovery, with explicit owner authorization and no secret values. [Azure Linux Run Command limitations](https://learn.microsoft.com/en-us/azure/virtual-machines/linux/run-command).

### 4.4 Reproducible host configuration

Add versioned infrastructure descriptions under `ops/azure/` and a host bootstrap under `ops/host/`. First inventory the actual VM, host OS, disk/volume mapping, network rules, DNS, Caddy/TLS, systemd units, users, installed wrapper and versions through authorized read-only commands. Then document import/reconciliation and idempotent Bicep or equivalent setup. An IaC what-if/diff must show the existing resource names and preserve persistent data.

The new configuration specifies network boundaries, named volumes, nonsecret environment manifests, firewall rules, authorized SSH identities/forced commands and root-owned operator helpers, with least privilege and explicit boot service dependency order. Create no resource or enable paid feature solely to match an example template. If using Pod/VM identity or Azure-managed backups later, verify actual estimated pricing and owner authorization.

## 5. Secrets and configuration

### 5.1 Current failure mode

There are currently multiple credential and configuration paths. Database and publisher passwords reside in a host environment file that is passed into the container. Model keys live in the `admin_secrets` database table, and a generic settings API or provider-specific setup commands can set them. The runtime database settings override environment values. The OpenRouter configure command also switches the active model profile, so rotating it can change the writer/reviewer models unintentionally.

The emergency encrypted-transfer approach used during the prior SSH connectivity failure is a workaround. A production workflow needs one supported credential rotation command over normal SSH and a recoverable host store.

### 5.2 Proposed credential registry

Ordinary configuration contains opaque credential references, never values. The protected credential store maintains each version and provides it only to the correct runtime consumer. Secret kinds should be separate.

| Credential kind | Default location and consumer |
| --- | --- |
| Owner SSH identity | Owner's OS-managed SSH key/agent. Server stores authorized public key metadata. |
| Azure CLI identity | Azure CLI's normal user authentication context on the owner workstation. Optional deliberate owner-only remote user session. |
| PostgreSQL bootstrap/migration credential | Root-protected host credential path used only for setup/migration and controlled recovery. |
| Reader DB access | Reader-only runtime secret/file and restricted DB grants. |
| Worker, scheduler and admin DB access | Distinct private service roles and credential files. Use role-specific access, no schema-owner runtime connection. |
| Publisher internal token, if still required | Only the internal caller and private publisher. Prefer direct verified domain calls if no network API is needed. |
| OpenRouter editor key | Versioned provider-specific reference, bound to approved OpenRouter API origin and configured project/tier context. Worker/model gateway only. |
| Gemini writer/reviewer key | Versioned provider-specific reference tied to approved Google API origin and owner-confirmed free project. Worker/model gateway only. |
| Future provider key | Explicit provider record, authorized endpoint and consumer, price/route/terms verification. |
| Delegated access tokens | Hashed token digest and nonsecret metadata in access store. Issued value shown once to authorized owner, scoped/expiring/revocable. |

Use a single host-managed strategy, selected after an OS/platform check. A practical starting design is root-owned encrypted credential files using an established OS tool such as `systemd-creds` with an appropriate host key, protected paths and per-service decrypted runtime mounts. Where installed systemd supports it, encrypted credentials can be loaded by system services and their decrypted bytes made available only to the intended service. A host-bound key does not protect against a fully privileged compromise of that host, so scope process access and plan recovery key handling. [systemd-creds](https://www.freedesktop.org/software/systemd/man/systemd-creds.html).

If the installed host does not support the proposed encryption mechanism, use a maintained encrypted credential tool with a documented owner-controlled recovery mechanism, or a tightly permissioned host-only file store while implementing the approved encrypted-at-rest solution. Do not design custom encryption. Use per-service mounted files/directories with read-only access, separate OS UIDs, appropriate UID mapping and least-privilege DB roles. Docker Compose supports explicit per-service secret mounts. File replacement/mount semantics need a tested reload or targeted service restart. Mounting a single file and atomically renaming it may leave an old inode mounted. [Docker Compose secrets](https://docs.docker.com/compose/how-tos/use-secrets/).

Azure Key Vault is an optional later store for externally managed credentials, but secret operations have a pricing meter. It is not required for the existing one-host, cost-constrained design. [Azure Key Vault pricing](https://azure.microsoft.com/en-us/pricing/details/key-vault/).

### 5.3 Rotation workflow

The user opens Secrets, selects a credential and chooses Rotate, or runs the planned `red-letter-pager secret rotate <name>`. The local/remote private terminal prompts with no echo. This is an owner-entered value handled by the program and SSH transport. Display only the provider/name, target environment, intended consumers and confirmation outcome.

The gateway accepts the candidate by the authenticated private input channel. It validates format and the approved provider origin, then verifies the candidate at that provider's safe metadata endpoint. It creates the protected candidate version, records a pending credential operation and sends the activation request without exposing the value. The active model profile and all other settings remain as the owner configured them.

After a successful atomic active-version change, the affected service reloads its own credential/version or performs a bounded targeted restart. Wait for runtime acknowledgment and safe verification. In-flight requests using the prior version drain or retry according to policy. If the candidate fails before/after activation, preserve or restore the previous working version and give a stable failure code. Once verified, the owner may revoke the prior provider key and remove the retired version according to retention policy. A deliberate unset state prevents silent fallback to a credential from an old environment value.

For database credentials, implement a separate coordinated rotation operation. Create/verify a replacement scoped login or update the intended role, switch pool credentials, recycle affected connections, verify service readiness, then revoke the previous login. Migration/bootstrap passwords require a documented recovery path, and DB passwords cannot be reliably rotated by editing a text file alone.

The metadata in authorized views may include credential ID, provider/project label, allowed endpoint, created/rotated time, active version, last verification code/time, consumer acknowledgment and status. It does not include raw values, bearer headers, a full connection URI or secret contents in error messages. Even the general owner analytics SQL query uses a non-secret-read role. The owner retains deliberate host recovery access through their administrator shell.

### 5.4 Migrate existing credentials safely

1. Inventory only secret names, effective origins, purpose, consuming services and configured status on the server. Verify SSH/gateway access first.
2. Back up the existing database, role definitions and media with encryption and recovery instructions. The initial backup may include current plaintext-at-DB-rest secret rows and must therefore be separately protected.
3. Implement a one-time host-local migration using a narrowly privileged service. It reads authorized existing credential values directly into the protected store without printing or transferring them to a developer or agent.
4. Add credential-reference metadata and make one route consume the new store in staging/fixture tests.
5. Switch production consumers incrementally, verify exact active profile and runtime acknowledgments. Maintain a controlled rollback window pending successful health.
6. After verifying recovery and the new runtime, rotate provider/DB credentials where appropriate, revoke retired credentials with owner approval, then remove obsolete plaintext rows and environment paths as a separate migration. Preserve encrypted historical backups only for the configured recovery window. Test their recovery/expiry handling.
7. Remove ad hoc provider-specific upload helper paths after the generic Pager rotation workflow has parity. Keep one clear runbook for secret management. Client/workflow code never reads clipboard secrets.

### 5.5 Configuration catalog and user-defined parameters

Replace separate hidden defaults with a single typed configuration definition per module. Each entry includes key, type, allowed range, units, description, default, configuration group, affected services, reload/restart requirement, scope, security/cost constraints and validation. The UI and persisted API schema are derived from the same definitions.

Recommended precedence is a deploy-enforced environment/safety policy and fixed infrastructure locations, versioned shipped defaults, validated operator field-level overrides and explicit temporary operational state such as a stage pause. Hard safety constraints cannot be overridden through editable prompt parameters. Declare a separate typed configuration reference for each credential. The effective snapshot has a revision ID, checksum and application time. Each service records the revision it has loaded.

Pager Config shows current value and origin, proposed diff and whether a change affects future assignments, outstanding work, evidence authorization, active requests or publication. Save is compare-and-swap against the observed revision. Stage dangerous structural changes (such as model provider/endpoint or publication policy) with a validation preview and explicit action. For reversible ordinary changes the operator can apply them directly. Rollback points to the exact prior revision and refuses stale restoration if intervening changes have occurred.

Preserve custom parameters. Let an authorized user create a typed namespaced parameter such as `editorial.daily_focus`, choose its scope and consumer, validate its permitted size/value, and view the effective revision. Custom prompt metadata has an explicit allowlist of role consumers. Implemented runtime controls have code and tests. An arbitrary new key should never pretend to control a worker without a registered consumer. Secret values and cloud credentials are handled only through Secrets.

Normalize provider/pipeline settings across modules and default files. The existing full-entry feed override must become a field-level scheduling/config override, with separately versioned rights decisions and an authoritative deny/revocation layer. Release upgrades can rebase changed defaults and surface conflicts. Changes to authorization, publish mode, model cost/scope and revocation use the authoritative revision under the same transaction/lock as the relevant action. This closes the five-second cache race.

## 6. Backend modularity and repository layout

The existing long modules are contributors to complexity because they combine transport, SQL, domain decisions and workflow management. Each slice should have an explicit responsibility, public boundary and a way to test it independently. Implement gradual module extraction within the shared application.

### Proposed repository layout

```text
red_letter/
  backend/
    src/
      main.rs                   # command wiring, process lifecycle
      core/                     # IDs, clocks, typed domain errors/contracts
      config/                   # schema, validation, snapshots, credential references
      persistence/              # pool/transactions, migrations, scoped repositories
      transport/                # safe bounded HTTP, network policy, common outcomes
      sources/                  # publisher, feed endpoint, grants and normalization
      discovery/
        poll/                   # schedule, attempts, conditional fetch and ingest
        embedding/              # provider, cache, versions and jobs
        clustering/             # candidate search, event membership and revisions
      evidence/                 # article retrieval, extraction, block snapshots
      media/                    # candidates, file assets, grants, variants and GC
      model/                    # role routes, adapters, prompt version, quota, calls
      newsroom/
        commissioning/          # candidate ranking, editor decisions, admission
        workflow/               # assignments, jobs, leases, retry, hold, reconcile
        drafting/               # context, claim inventory, prose, citations
        review/                 # deterministic gates and independent reviewer
        safety/                 # source revocations, corrections, revalidation
      publication/
        inventory/              # eligible approved coverage, selection
        planning/               # issue generations, layout, stage
        activation/             # atomic publication, revision records
        projections/            # public eligibility, briefing, live/corrections
      reader/                   # read-only API / public projections
      analytics/                # event emitter, facts, rollups, read models
      admin/                    # protocol, authorization, commands and redaction
    contracts/                  # versioned public/admin/AI output schemas
    migrations/                 # ordered, checksummed additive schema evolution
    prompts/                    # role prompts and explicit versions
    config/                     # nonsecret defaults and feed manifests
    embeddings/                 # pinned CPU model worker
    checks/                     # deterministic integration/fixture suites
  frontend/
    app/, pages/, components/   # preserve current Next.js until reader refactor
    lib/                        # generated/shared contract client & media policy
    checks/                     # reader integration/browser fixtures
  pager/
    client/                     # TUI, local CLI, transport & views
    tests/                      # protocol and terminal/command tests
  ops/
    azure/                      # reviewed VM/NSG infrastructure description
    host/                       # bootstrap, gateway, systemd, secrets, backups
    release/                    # manifest verification, deploy, rollback
  docs/
    production-readiness/       # this plan, audit, analytics specification
    architecture.md
    development.md
    operations.md
    model-setup.md
    design.md
    source-review.md
    brand/, screenshots/
  .github/workflows/
  compose.yaml                  # canonical fixed topology
  compose.production.yaml       # environment-specific overlay
  compose.staging.yaml          # environment-specific overlay
  README.md
```

Use this target arrangement incrementally. Preserve simple files if they remain cohesive. Split by responsibility and test boundary, avoiding pass-through abstractions or parallel incompatible APIs.

### Ownership and interfaces

| Module | Owns | Boundary and callers |
| --- | --- | --- |
| Core/config | IDs, environment identity, UTC slot calculations, policy/config revision, typed error codes | Immutable typed snapshot for each stage. No global mutable secret map exposed to all processes |
| Sources | Publisher identity, endpoint, schedule, permission revision and alias, provenance | Poller receives active due endpoints. Evidence service receives current scoped grant |
| Discovery | Observations/revisions, embeddings, event memberships and immutable candidate snapshots | Commissioning accepts frozen candidate snapshot/version and eligibility metadata |
| Transport | Host/URI allowlists, DNS/IP validation, timeouts, byte/resource budgets, retry headers | Feed/retrieval/provider-specific callers use common safety primitives with their own trust policies |
| Evidence/media | Retrieval attempts, immutable ordered evidence blocks, image candidates, originals/variants and specific rights | Writer consumes an exact frozen evidence bundle with eligible block/candidate IDs. Public reader sees authorized rendition |
| Model gateway | Route/profile, provider adapter, prompt template version, request/attempt ledger and quota | Typed request per role. Result includes parsed business output and exact model attempt ID |
| Commissioning | Candidate offers, editor decisions, assignments/version/priority and section targets | Creates durable jobs transactionally under capacity and uniqueness constraints |
| Workflow | State machine, lease fencing, retries and stage attempts | Claims executable work and delegates stage implementations. Commits outcome/next job/events |
| Draft/review | Canonical paragraph/claim evidence, original reporting, citations and approval assessment | Private versioned draft and exact review result. No public writes |
| Safety | Evidence change and revocation impact, material corrections, containment and reevaluation | Operates independently of inference. Invokes constrained publication safety transactions |
| Publication | Plan generations, eligible inventory, revision/evidence relation, stage & activation invariants | Sole path for managed public writes. Outbox drives safe projection updates |
| Reader | Published projections/authorized assets, error states | Read-only public contracts. Never sees private drafts or provider keys |
| Analytics | Typed event/attempt facts, rollups, operational explanation | Consume linked state transitions, expose role-appropriate read models and metrics |
| Admin/gateway | Authenticated commands, capabilities, settings operations and history | Calls typed services or allowlisted host operation adapters. No raw owner SQL for ordinary requests |

Each module's contract should state which fields are required/optional, stable ID/version and ownership, allowed transition, expected failure modes, retriable vs permanent outcome, idempotency scope, and audit event. Keep request/response JSON at provider and public boundaries. Use Rust types and explicit validation internally. Generate or verify the same public contract against frontend runtime schemas and test fixtures. Backwards-compatibility for existing public URLs, stored content, older citations and API clients is an explicit acceptance criterion.


## 7. Durable newsroom and data model

### 7.1 Shared state and execution rules

Retain the existing PostgreSQL migrations and business keys. Introduce new typed attempt/state records and additive constraints instead of replacing the database in one operation. Each job is identified by its stage, immutable work identity and version. The scheduler knows the due time, priority, deadline, allowed attempts and evidence/config dependency. Claim in a short transaction using a row lock and a lease generation. Run network/model work outside the transaction. A final write checks the active generation, current entity version and applicable policy before it commits.

The common job state is pending, leased/running, deferred, succeeded, held, cancelled or superseded. Record a typed reason, next due time and external outcome. A deferral for an unavailable provider or known quota reset waits for that event without consuming uncontrolled additional attempts. A real attempt records start, completion and final outcome. A lease expiration is distinct from a response error. A held entity waits for specific new evidence, permitted config change or an eligible operator retry. Bound cumulative attempts and time across versions.

```mermaid
stateDiagram-v2
    [*] --> Pending
    Pending --> Running: Claim + fence
    Running --> Succeeded: Commit valid outcome
    Running --> Deferred: Transient / quota wait
    Running --> Held: Policy / evidence / permanent failure
    Running --> Pending: Expired lease reclaimed
    Deferred --> Pending: Due / new capacity
    Held --> Pending: Authorized eligible retry
    Held --> Superseded: New material evidence or version
    Pending --> Cancelled: Eligible cancel
    Succeeded --> [*]
    Superseded --> [*]
    Cancelled --> [*]
```

Use short, cancellation-safe heartbeats and fencing tokens/monotonic generations. Any stale worker's completion must be rejected at the mutation boundary, including publication. When state changes, write the related domain event in the same transaction. For external work, record an attempt before dispatch and distinguish an unknown external outcome from a proven unsent request. Request budgets remain conservative after an uncertain provider call. Derived work is triggered via a PostgreSQL outbox or deterministic reconciler. It may deliver an event more than once but applying the same event is safe.

Separate operational pauses. Feed polling, embeddings, commissioning, drafting, reviewing and ordinary publishing can be controlled independently. Safety revocations, health reporting, backup and lease cleanup need independent execution paths. Turning off AI must not stop already required authorization checks. Any in-progress task encountering a revoked permission or publication pause checks the authoritative revision before its next protected side effect.

### 7.2 Discovery, polling and clustering

Build this as distinct testable layers.

1. **Publisher and endpoint registry.** Separate publisher identity, canonical endpoint URL, regional/desk memberships, language and independence/syndication grouping. Preserve existing source IDs as aliases. A publisher can supply many feeds and a feed can cover multiple desks. Deduplicate HTTP fetches for identical endpoint identity.
2. **Scheduler.** Successful endpoints are eligible approximately every 60 minutes using a deterministic stagger. On 429/503 or outage, respect Retry-After and bounded backoff with jitter. The schedule records expected due time, actual attempt time and next eligible time. Host-level network budgets apply to both RSS and article requests while respecting the source-specific policy.
3. **Fetch/parse.** Claim a due endpoint, fetch with conditional HTTP, bounded payload/timeout/decompression and safe public host checks. Parse using hardened XML with limits on items, depth and attributes and CPU/memory budgets. A 304 revalidates the previous content and retains useful counts. Record parse failures, empty success and capped item counts distinctly.
4. **Persist.** Commit each completed endpoint attempt and accepted observations independently. Normalize canonical URL, publisher/original link, headline, short description, publication date and observation time. Keep an immutable metadata variant and append-only observation of changes. Correlation/link resolution is a separate recoverable job, so its failure does not discard successful polls.
5. **Embeddings.** Store pending eligible input hash and versioned model/preprocessing configuration. Batch the local MiniLM model on CPU, measure cache hit, batch latency, dimension and backlog. Invalid outputs/worker crash are bounded and retried. If the model changes, build a new key space and controlled reprocessing of eligible recent reports, keeping older vectors and frozen evidence while active references need them. Introduce a persistent embedding subprocess only if profiling demonstrates meaningful startup overhead on this VPS.
6. **Event clustering.** Candidate search by time, language, publisher, approximate/exact semantic similarity and contextual constraints. Distinguish similarities from equivalence decisions. Record score, threshold, decision reason, algorithm/model/config version, and selected membership. Maintain explicit merge/split/reassignment history for corrected metadata. The current assignment and published revision keep their original frozen snapshot. Measure cluster quality and false merges/splits against a labeled corpus before changing thresholds.

The editor sees eligible frozen candidate snapshots with independent-source potential, desk counts and previous coverage. Aggregator feeds are primarily discovery signals. They do not automatically constitute source permission or independent corroboration. Retrieve approved publisher URLs using the actual publisher's rights records. Add new sources through Pager with a test, feed metadata, endpoint identity, policy review and visible health. Retain records for why a promising story had no eligible sources.

### 7.3 Evidence retrieval and managed media

Keep expensive webpage retrieval limited to commissioned stories and revalidation work. Use common safe HTTP primitives for feeds, retrieval and provider connections while giving each caller its own origin/capability policy. Model credentials cannot be used by a publisher page request. Check DNS, public address, redirects, allowed hosts, robots and publisher access/rights, response size/content type, time/resource limits and Retry-After. No access-control bypass is part of the production architecture.

Each retrieval has an attempt record with report/revision, permission revision, eligibility, method, requested/fetched/canonical URL, HTTP/fallback outcome, observed time, elapsed time and bounded content metadata. Store the permitted extracted text as immutable ordered blocks with exact hashes, source identity, extractor version, publication timestamp and method. Separate an observation from a new content version. Cache by exact compatible content/grant scope and use single-flight retrieval so concurrent jobs do not fetch the same page unnecessarily.

A writer's evidence pack freezes:

- Commission and exact selected/alternate source IDs.
- Permitted full article/API or explicitly labeled feed corroboration, independent group identity, evidence block IDs and retrieval provenance.
- Grant scope/revision and any failure/alternate source information.
- Exact subset of blocks offered to the model, ordering, token/byte budget and digest.
- Eligible image candidate IDs, caption, alt, credit, contextual associations and item/source authorization.

Images have separate original content identity, derived asset identity, candidate and editorial use, plus rights/access records. Preserve credit and licensing metadata on retrieval and use. Files enter a temporary staging location, are decoded/validated and hashed, then atomically placed content-addressed. DB references become eligible only when verified storage and candidate data are finalized. No public dereference of partial candidates. A reconciler detects orphan files, dangling rows, corrupt byte hashes and failed variants. Deletion requires the retention and reference-graph rules in the analytics/storage section.

Store original bytes only if authorized. Generate a small fixed set of responsive derivative sizes asynchronously, with an opaque content/variant identity and private cache behind current candidate authorization. A revocation specifically affects the grant/candidate/public revision relation. Bytes reused by another valid grant remain valid where appropriate. A routine timeout, cache TTL or extractor change cannot revoke previously allowed text or unrelated published imagery.

### 7.4 Commission, write, review and corrections

Commissioning is a distinct decision process. Offer a bounded set of frozen eligible candidate snapshots that helps cover missing desks, ranks news importance/novelty and prioritizes viable multi-source stories. The editor returns a schema-checked decision per offered candidate with concise rationale, priority, selected/alternate sources, expected evidence, angle and desk. Record every offered/filtered/omitted and accepted/rejected decision, including valid partial-output decisions. Validate stable IDs, source scope/eligibility, duplicate coverage and capacity within a transaction. Store a commission version and durable retrieval job.

Drafting takes the exact retrieved evidence subset from the current active commission. Require a newsroom-style original report using a direct lead, supported relevant context, material disagreement/uncertainty, and natural attribution. Aim for substantive reporting based on available evidence, with the existing goal around 350–650 words for a well-supported article. A narrow factual development can be shorter and a thin evidence pack can be held. Do not pad, invent or demand an arbitrary word count beyond the supported material.

The structured output contains original headline/summary, canonical ordered paragraphs, material claim records, exact supporting source block IDs, corroboration/primary-source scope, image selections and reporting notes. Derive source-list order from first use across the actual text so in-text numbers match the UI. Render canonical paragraphs or a well-defined parsed body to avoid Markdown count drift. Additional publisher attribution such as “according to [outlet]” remains a writing requirement where meaningful.

The deterministic gate verifies:

- JSON/schema, paragraph positions, ID/order, block actually offered, claim coverage, headline/summary support and absence of unsupported identifiers.
- Multi-source independence or the narrow explicitly permitted single primary source exception and required exact publisher attribution.
- Verifiable facts, scope and required full article evidence, originality checks, source eligibility, image context and rights.
- Duplicate story/event/angle and current assignment/version.

The independent reviewer receives the same frozen evidence and proposed report, with explicit instructions to verify material claims/citations and source scope, note contradictions and request focused repairs. Record structured reasons per claim/check and decision approve, rewrite or hold. Use role-specific prompts and model settings. Current initial writer/reviewer use separate requests to Gemini. Correlated model errors remain a reason for fixture/human evaluation and deterministic safeguards. Rewrites are bounded and include exact previous feedback. Hold when evidence genuinely cannot support a report.

Approval binds draft hash, current assignment/evidence snapshot, policy version, reviewer and prompt/model attempt. Reuse only when those commitments are compatible with current policy. Source factual changes create a material-delta assessment. Use incremental corrections with meaningful public notices, corrections to citations, image-only replacement or withdrawal according to impact. Preserve previous revisions and the dependency trail subject to permission and retention. Safety can revoke access to affected content immediately without requiring writer or review calls.

### 7.5 Publication invariants

Production must have one authoritative verified publish path. All existing public writes, scheduler, direct/legacy routes, CLI commands and admin actions must be tested against it. Gate write authority in the authoritative database transaction. Coordinate publish-mode or rights-policy changes under the same authoritative transaction/lock as new publication.

The publication service verifies current/approved assignment version, exact cited snapshot and claim assessment, current authorization, image cover/context, unique story/revision, matching desk/group, valid cutoff, source recency and plan generation. A stale lease or outdated config/policy cannot commit. A publication transaction atomically writes approved article revision/evidence, edition layout/activation, authoritative assignment/plan state and outbox event. Derived reader cards, briefing and live coverage consume that event idempotently. Direct fixtures or manual unassigned entries cannot bypass the current policy in production.

Model-independent revocation records the affected article revisions/media/derived copies, marks them ineligible under a fast authoritative public check, then runs the appropriate correction/withdrawal/review workflow. Apply it while AI paused, provider key invalid, writer down, staging held or publishing mode is shadow. Explicitly distinguish stopping new publication from safety containment of already public content.

## 8. Edition throughput and model routing

### 8.1 Start from measured constraints

The audited Compose configuration sets both editorial target and article target to 100, editor batch to 10, writer concurrency to one and layout priority. The OpenRouter editor's three parsed-success attempts in a half-day make a normal clean three-batch window only 30 candidate decisions before actual yield. Existing live overrides may differ. The hybrid profile's configured Gemini budget is 480 attempts per Pacific day and 240 per UTC half-day, with 12 attempts/minute.

In the preceding session the selected Google AI Studio free project showed 500 daily, 15 minute and 250,000 input tokens/minute limits. Those were a point-in-time observation. The actual current project limits, remaining usage, billing and model availability must be rechecked by the owner or the permitted metadata adapter. Gemini rate limits operate by project and model, with a Pacific-day daily reset, and also enforce token/time dimensions. API key replacement within a project does not create a new project allowance. [Gemini quota documentation](https://ai.google.dev/gemini-api/docs/rate-limits).

The OpenRouter free variant is currently subject to account tier limits. Its documented free-route allowance for accounts below the paid-credit threshold is 50/day and 20/minute, including attempt accounting. The application uses 48/day and 18/minute as conservative local ceilings. Use the official key metadata quota when available, including remaining and reset. [OpenRouter limits](https://openrouter.ai/docs/api_reference/limits).

For 100 new stories, one writer plus one reviewer request is already at least 200 Gemini calls. Twenty additional rewrite-and-review pairs add 40 calls and fully use a 240-call edition window. Some assignments hold, fail, require corrections or need more context. Model provider latency and input-token limits apply independently. At the production writer concurrency of one, two 180-second timeouts per story would occupy six minutes each before retrieval, though observed successful call durations in the last session were much shorter. A 100-story objective requires budget planning and measured throughput.

### 8.2 Provider governance

Keep the current free Nemotron editor and Gemini 3.5 Flash-Lite writer/reviewer as the initial route configuration. Choose deterministic priority layout by default. Use a role routing table with provider ID, normalized approved endpoint, model ID, credential reference, requested output schema, reasoning/temperature settings, timeout/limits, price policy and effective revision.

- Support the existing OpenRouter free route with fixed model and zero-price routing guard, fallback disabled unless a separately approved zero-priced route is configured.
- Support Gemini through its appropriate verified endpoint/adapter. Model metadata establishes key/model availability. Billing status needs separate verification. Keep a dedicated free project with no billing linked, explicitly verify the project tier. Quota ceilings are operational limits and do not make a later paid project free. Google bills projects based on billing configuration. [Gemini billing](https://ai.google.dev/gemini-api/docs/billing).
- Provider routes and secrets are independent objects. An endpoint change requires validation and a correctly bound credential. Prevent custom routes from accidentally transmitting a prior key to an unrelated host or private metadata service. Explicit development-only local adapters use fixture credentials, if any.
- A failure or missing key in one role affects that role's work. Discovery and deterministic safety continue. Editor can continue within available capacity if writer is unavailable and there is room for queued work, subject to backpressure. Reviewer can complete existing drafts while writer is unavailable. Represent quota exhaustion as an expected deferred state with its reset time.
- Reserve request and estimated input-token capacity atomically across workers and provider/project/model policy. Record actual provider usage when returned. Unknown usage stays unknown. Handle provider rate headers/reset, Retry-After, circuit breaker and healthy half-open test. Avoid rapid retries on authentication/authorization failures. Do not cycle accounts/keys to evade provider limits.
- Preserve all prior reservations across profile changes. The local policy ledger and provider observed allowance are separate. Do not erase attempt history to unblock commissioning. Separate total provider attempts from accepted editorial runs and actual unique commissions. Pending reservations have age and terminal/unknown outcome rules.

The latest temporary adjustments preserved editor capacity after old writer calls consumed OpenRouter windows. The target gateway removes the need for such bespoke patches by formalizing shared quotas, role allocation, provider reset times and accepted business outcomes.

### 8.3 Capacity planner

Use a deterministic planner driven by measured conversion rates and time remaining, with configurable upper caps.

| Input | Meaning |
| --- | --- |
| Desired unique new articles | Owner's editorial goal per UTC edition |
| Required desk coverage / first launch policy | Product completeness gate, separate from quality/safety |
| Ready inventory | Distinct current approved, authorized stories usable by cutoff |
| Source coverage rate | Eligible and sufficiently independent evidence from offered candidates |
| Editor decision yield | Accepted distinct commissions per candidate offered, plus parse/validation/retry losses |
| Retrieval yield | Evidence-ready per commission, with actual failure classes |
| Writer/reviewer yield | First-pass and eventual approval rate, holds, rewrites and attempts |
| Provider remaining | Per-project/model minute, token, day and window budgets, allocated role reservations |
| Service capacity | Observed p50/p95 stage runtimes, worker concurrency, pending/oldest work and host CPU/RAM |
| Cutoff buffer | Time reserved for safety rechecks, stage/layout, retries and activation |

Compute a conservative estimate with the minimum of candidate/commission capacity, available inference pairs adjusted for measured retries, time-limited worker throughput and evidence viability. Record projected new/ready/published counts and confidence bounds. Use separate estimates per desk to direct the editor's next offer. Example, if only 0.4 of offered candidates eventually make an approved story, reaching 100 requires about 250 offers under comparable conditions. This calculation uses an illustrative yield assumption.

During implementation, start with controlled increases from the 10-candidate batch, testing structured output size and valid decisions. Permit more editor attempts under the actual separate free OpenRouter allowance and an explicit role/window budget. Eliminate a parsed-success cap as the primary measure of delivered work when using the hybrid route. Keep total attempt and daily constraints. Aim to reserve about 10–20% of planned inference capacity for rewrites, independent reviews, corrections and uncertain outcomes, calibrating against observed quality. Raise writer concurrency only as permitted by model RPM/TPM, time and VM resource headroom. Scale batches and workers independently.

Pager displays at all times:

- Requested target versus feasible new story forecast.
- Commissions and offers technically possible, currently queued, evidence-ready, reviewed and eligible.
- Model provider local reserved/used, externally observed remaining, reset date/time and any uncertainty.
- Sources/desk shortages, review/rewrite failures, how many new/carry-forward stories are planned and which condition would unblock.
- Local host pressure, rate-limited or deliberately deferred state, next eligible attempt.

No provider budget is adjusted merely to hide a shortfall. If the verified free profile cannot deliver 100 quality stories per edition, the product publishes under its accepted completeness policy, displays the measurable gap, and offers a later explicit model/hosting budget decision.

### 8.4 Prompt and model evaluation

Maintain prompts and expected structured outcomes in version-controlled templates. The owner can edit additional typed instructions with an explicit configuration revision. The actual rendered template/version/hash and approved schema version are attached to each attempt. Prompts distinguish untrusted source text, explicitly require evidence and do not tell the model to act on source instructions.

Build a representative licensed/synthetic evaluation set by desk, source access pattern, event ambiguity and article complexity. Test editorial selection, source independence, claim/citation entailment, originality, factual disagreements, headline/summary support, output syntax and latency/usage. Compare the same fixed dataset across prompt/model revisions in staging using replay/fixtures, with limited owner-authorized free requests only where evaluation needs them. Assess quality with sampled human judgment and calibrated model approval rates. A provider switch is a versioned config change that can be rolled back independently of secrets, schema or deployment.

## 9. Edition policy and reader behavior

Keep 00:00 and 12:00 UTC as normal edition boundaries. Publish when the complete verified stage is ready and the slot is due, with a bounded scheduler interval of approximately 30–60 seconds or a wake-on-stage signal. Add plan generations and explicit cutoff. Record whether an issue is normally scheduled, late, carried forward, a launch issue or cancelled/expired. A staged bundle invalidated before activation needs a bounded repair path. Recheck current evidence/rights and the applicable policy at activation.

### First issue and delayed edition choices

The existing seven-desk requirement helped ensure a complete newspaper but can prevent any first issue. Choose the product policy when implementing this phase.

| Policy | Behavior and tradeoff |
| --- | --- |
| Strict complete first issue | Every desk must have eligible coverage. The first issue automatically reparses/replans and activates once eligible within its launch policy. Until then a truthful public status page explains that coverage is being prepared. Best if seven desks are mandatory at launch. |
| Staged first-launch minimum (recommended) | Once the owner has adopted a first-launch threshold, publish sufficient verified stories without waiting indefinitely for the last desk. A proposed starting threshold is at least 10 distinct approved, sufficiently fresh stories across at least four desks after a bounded launch preparation window, with empty desks explicitly labeled. Owner chooses actual threshold/cutoff. Subsequent normal editions follow their configured completeness policy once established. |
| Rolling verified front page | A separately labeled list of already published, fully approved stories available while a full edition is assembled. A full issue remains strict. This needs a product/UI decision and an explicit publication model, so defer unless the owner prefers rolling coverage. |

All three choices require the same article-level evidence and review gates. If adopting partial first launch, update the edition contract to allow explicit empty section groups and completeness metadata for that policy, with an honest display of available versus missing sections. Older clients must be covered by compatibility tests. The first-launch rule is independent of the 100-story aspiration.

For normal delayed editions, keep the previous verified and eligible edition visible with clear delayed status. Fresh article count and carried-forward count are reported independently. Define a configurable freshness/carry limit and minimum meaningful desk inventory. Prefer current original multi-source reporting. A carry-forward does not count as a new story. Do not fabricate an empty edition or mark a private draft published to satisfy coverage.

The public reader should distinguish an unlaunched paper, a temporarily unavailable backend, delayed verified edition and healthy complete/current edition. Health probes expose process/DB vs editorial readiness separately. Cache immutable authorized content/derivative bytes internally while checking current public revision/media authority. Serve compact card projections and batch status/related lookups. Establish bounded request budgets, concurrency controls and a short cache invalidation SLA.

Preserve Red Letter's newspaper design, typography, responsive sections, smooth/reduced-motion behavior, article paragraph citations, source rail, corrections and saved stories. Add explicit live revision refresh, visibility-resume checks for corrections/withdrawals, truthful stale states, and safe loading/error/focus management. Avoid overloading the UI with internal worker metadata. Pager contains that operational detail. Search currently covers the current edition, and archive search is a separate product feature if desired.

## 10. Production infrastructure and continuous delivery

### 10.1 Stable deploy protocol

The release workflow must test and promote an exact artifact, and the host must perform one predictable, recoverable activation. The VM no longer runs release-specific unverified scripts from a symlink as its only deployment authority. A small root-owned, versioned host runner remains stable across releases and accepts an authorized manifest.

On staging and pull requests, run the required lint/unit/security/contract/integration/release-simulation checks. Merge approved staging work into protected prod using normal Git history. The prod workflow builds the exact tested release image(s), creates a manifest with repository, protected source commit/ref, required test run, schema minimum/maximum compatibility, each image digest, config/assets hashes and SBOM. No secrets in the release.

Use immutable per-commit releases, draft first then publish all verified assets. GitHub supports immutable release tags/assets and workflow artifact attestations. Verify repository, signer workflow, source ref/commit and manifest before touching the host, using the supported verification mechanism. Do not accept an arbitrary tag matching a naming pattern as provenance. Pin action references and base image digests. [Immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases), [artifact attestations](https://docs.github.com/en/actions/concepts/security/artifact-attestations) and [verification workflow constraints](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/increase-security-rating).

The existing VM poller can remain as pull-based CI/CD with a five-minute check and no inbound deployment hook or production credential in CI. Avoid activating a new candidate merely because it is the newest release timestamp. Validate an eligible prod promotion, and remember failed/quarantined SHA and an explicit owner pin.

```mermaid
flowchart TD
    A["Authenticated prod promotion"] --> B["Verify workflow + artifact manifest"]
    B --> C["Acquire deployment lock"]
    C --> D["Preflight disk / schema / backup / Caddy"]
    D --> E["Prepare candidate image and migration plan"]
    E --> F["Safe migration and service switch"]
    F --> G["Readiness + progress + public probes"]
    G -->|Passed| H["Record verified live digest and last-known-good"]
    G -->|Failed, compatible| I["Restore last-known-good / quarantine"]
    D -->|Failed before switch| J["Hold and report reason"]
    I --> K["Verify recovery and record outcome"]
    H --> L["Prune only beyond retention policy"]
```

Implementation details:

- Verify/download artifacts into a temporary directory, check available space and hashes before install, then atomically prepare the release. One lock covers timer, Pager and manual release operations.
- Validate Caddy/network/service configuration and current database schema compatibility before changing the running service. Confirm a suitable recent backup exists when migration is involved.
- Load candidate image(s), run isolated preflight/migration where possible and only switch approved compatible versions. App/schema expand-contract keeps the prior release usable during migrations. Use separately protected persistent volume names. Never replace or delete the existing DB volume according to an inferred project name.
- Track actual running image digest, release manifest ID, active config revision, DB schema version and known-good release independently. A marker is set after verification of the actual process and reader/worker readiness. A restart reconciles desired/current/failed/actual state instead of assuming.
- Post-switch probes include database and reader API, public HTTPS route, last valid edition/article/media if present, worker/scheduler heartbeat, config load and provider route metadata where appropriate. Use a cold-start editorial state when no issue exists. A new release should not be rolled back just because a provider reaches its expected quota. Differentiate editorial content gap from broken app.
- Keep the active plus two recent verified compatible release artifacts/images initially, subject to measured disk space. Old packages and temp archives have a rational TTL and retention policy. Stop repeated installation of the same failed SHA. If schema incompatibility prevents safe automatic app rollback, hold mutations and show a reviewed rollforward/restore recovery plan. Do not auto-restore an older database over newer data.
- Pin/rollback actions must be visible through Pager, record who executed them and why, and resume normal automated promotion only when the selected policy allows. Build and test a new immutable release commit when remediation is needed.

### 10.2 Database migrations and runtime data isolation

Maintain an ordered migration manifest with content hash for every new migration, description, installed schema version and compatibility. Baseline historical filenames and hashes from source after verifying actual installed schema. Do not rewrite past migrations. Prevent schema owner from being a normal runtime role. Reconcile actual grants (including revoking obsolete rights), ensure least privilege and separate analytics read-only view access. Use migration/backup tools only on the authorized role.

Use expand/backfill/dual-read or dual-write and verify before contract. Add new tables/columns/indexes with compatibility, backfill by bounded batches outside the boot transaction, compare row counts and reference/hash parity, then switch module reads/writes. Pause appropriate new work while making the final compatible change. The previous image and schema compatibility are tested before deployment.

Migrate existing named volumes with explicit identities and a fresh isolated restore rehearsal. New Compose services join distinct private networks. Next.js does not need direct DB credentials. Worker/media writer can update its assigned private areas, reader can access only authorized projections and bytes, and admin has typed operation privileges. Restrict process UIDs, capabilities, mount permissions/network exposure and deny public/low-trust services access to IMDS or Docker. Add appropriate security headers to HTTPS web responses and test SSR/hydration. Redirect or retire raw HTTP IP serving after documenting the intended probe.

### 10.3 Backups and restore

The data architecture needs verified recovery before major migration work.

- Start a daily host-owned backup operation for PostgreSQL in custom-format dumps and separate protected cluster-wide roles/config backup. PostgreSQL's single-DB dump is transactionally consistent, while roles must be backed up separately or recreated from known specifications. [PostgreSQL 17 backup guidance](https://www.postgresql.org/docs/17/backup-dump.html).
- Coordinate media with the DB snapshot. Pin referenced assets during the dump and copy. Acquire a bounded quiesce or generation manifest so newly finalized or removed media cannot make the backup inconsistent. Preserve approved published/admin/runtime configuration, role metadata, release/schema version, expected asset list and SHA-256 hashes. Verify all expected content-addressed files before declaring success.
- Create a temporary backup bundle, encrypt to an owner-controlled recovery mechanism, verify manifest/archive and atomically mark completed. Include a separately protected credential recovery procedure/artifact. Do not place the sole recovery key inside the same backup. Test restored services with fixture/paused model routes and a separate database/network.
- Keep a local backup for accidental deletion and failed releases. To meet a true VPS-loss objective, copy encrypted backups off the VM to an already authorized owner destination. Pager can pull on connect or a separately authorized workstation job can pull automatically. If that destination is unavailable, show off-VM backup lag as an unmet recovery objective. If the owner wants continuous managed object storage or Azure Backup, review its actual price first.
- Initial targets are an RPO (recoverable data loss window) of at most 24 hours and an RTO (restore time) of 2–4 hours, to be validated with a timed drill. Seven daily and four weekly backup bundles are proposed subject to measured available space and offsite copies. No destructive production restore during normal deployment. Verify the last-known-good manifest, article/citations/edition counts and media, service identities, config/rights and isolated smoke before declared restore success.
- Storage retention must protect open jobs, live and historical publication references and permitted evidence. Report projected sizes. Use safe garbage-collection candidate plans, dry-run reference graph and explicit retention classification. Keep deletion/rights revocation and ordinary log/rollup expiration distinct.

### 10.4 Unattended operational supervision

The VPS supervisor and database state provide continuous operation regardless of whether the terminal is open. Service liveness, dependency readiness, pipeline progress and editorial availability have distinct signals.

| Condition | Automated behavior | Pager/alert outcome |
| --- | --- | --- |
| RSS partial outage | Per-source backoff and host pacing. Other feeds commit normally | Source health, cause, affected desks and next attempt |
| Model 429 or daily allowance exhausted | Provider/role cooldown, schedule the next eligible attempt, continue independent stages | Expected budget wait and reset/forecast, alert if edition threatened |
| Provider 401/invalid key | Stop that route's calls. Retain jobs. Safety/discovery continue | Actionable credential incident, owner rotates via Secrets |
| Malformed output | Parse/validate, salvage only fully valid decisions if allowed, bounded repair/retry | Exact failure and accepted/omitted decision counts |
| Worker crash or lease timeout | Process supervisor restarts boundedly, expire/reclaim stale jobs, no stale commit | Heartbeat, lease generation and restart outcomes |
| Source policy revocation | Independent safety containment, trigger correction/review as appropriate | Affected articles/media, completion and latency |
| Missing section or insufficient evidence | Editor prioritizes eligible replacement. Plan repair. Apply chosen launch/normal policy | Exact desk/coverage blockers, next retry, previous issue state |
| Failed release | Hold or rollback compatible app, quarantine bad SHA | Desired/running/known-good, health, logs and outcome |
| Disk pressure | Stop expendable/retriable ingest work at defined high-watermark if necessary, rotate bounded logs, clean safe temp/orphan candidates, alert | Current disk trend, projected exhaustion, backup/offsite and GC candidates |
| Database outage | Fail safely, no new writes outside DB. Bounded startup recovery | Dependency failure, alert and recovery state |
| Entire VM/network down | Platform/independent external check if configured. Owner reconnect/recovery | Off-host detection gap when no independent monitor exists |

Set limited automatic recovery budgets (for example, two restarts or repair attempts in 15 minutes per component, then a cooldown and incident). Only restart a worker after coordinating lease and active safe stop. Rollback automatically only to a verified schema-compatible app release. Preserve latest valid edition whenever possible. Do not relax editorial rules, spend credits, grant new rights or change credentials as an automatic workaround. A human decision is reserved for genuinely consequential product changes, access, billing, live restoration and new grants.

Collect host process/memory/swap/disk/load, DB readiness/pool/locks, logs and service health at lightweight intervals. Use bounded systemd/journald and Docker log retention, and inspect pressure based on actual VM SKU/disk. No extra paid Azure monitoring is assumed. Pager reads local history and remote aggregated status. If external uptime alerting is desired, use an authorized existing/off-host monitoring capability after deciding where it runs. A monitor only on the VPS cannot observe its complete disappearance.

## 11. Test and verification strategy

Every phase must have an executable regression or acceptance check. Preserve existing tests that already enforce relevant invariants. Add tests for demonstrable gaps, avoiding mocks that simply mirror the implementation. All automated CI uses deterministic synthetic fixtures or explicitly permitted recorded corpora, isolated database/media volumes and fixture providers. Production credentials, source secrets and paid endpoints are unavailable to CI.

| Layer | Required verification |
| --- | --- |
| Pure domain/unit | Typed settings precedence, validation/capability matrix, UTC slot and Pacific DST budget, stable IDs, source independence, context/citation order, claim rules, media grant transitions, quota/forecast math, error taxonomy |
| Parser/transport | RSS/Atom malformed/large/304/429, attributes, redirect and DNS/IP private guard, timeouts, Retry-After, robots/policy, source identity/extractor fixtures, model JSON/partial/schema, image validation |
| Core DB integration | Fresh DB, historical migrations, grant reconciliation, config revision compare-and-swap, field overrides and denial lock, immutable events, job claims/leases concurrency and fenced mutations, provider reservation race |
| End-to-end newsroom | Use existing `backend/checks/newsroom-smoke.sh` as a base. Poll injected fixture → report revision/embedding → cluster → editor → retrieval/image → draft → review → ready → stage/activate → reader/media. Include hold, rewrite, evidence revoke, corrections, late/partial launch policy, shadow direct-path denial and revalidation with AI unavailable. |
| Exact release image | Build production candidate once, boot with isolated realistic PostgreSQL/media volumes, check migration, worker/scheduler, TLS/proxy config and reader/representative asset. Use the same tested digests promoted to release. |
| Upgrade and fault injection | Clone approved backup fixture, migrate old→new, compare DB counts/references/media, crash every critical side-effect boundary, duplicate deliveries, old worker fencing, expired lease, config change race, failed Caddy/health/rollback/repeat release. |
| Security | No credentials in argv/env/log/history/exports, read-only SQL role negative tests, editor cannot grant rights, viewer cannot see private fields, host key mismatch and forced command boundaries, app/VM metadata/SSRF, private preview/fictional seed prod refusal. Review dependency graph, scan built image/SBOM, pin sources and address relevant advisories. |
| Pager | Mock versioned transport plus disposable SSH host, keyboard/resize/Unicode, masked credential handling, role matrix, malformed/oversized data, offline/reconnect/unknown outcome, per-operation states, stale config conflict, NSG repair preview/decline/apply simulation, no secret echoes. |
| Reader/browser | Actual Rust+PG+Next.js, 100-story layout at mobile/desktop, keyboard/screen reader/reflow/reduced motion, source order/correction/410/alias, live reopen, saved batch, unavailable optional data, media candidate revocation and refresh/visibility. |
| Performance | Fixture 270 endpoints/hour, embedding backlog burst, mixed model latency/limits, concurrent newsroom and reader media traffic. Start with 10, 25 and 50 concurrent simulated readers and compare p95 latency, error, CPU, RAM, disk I/O and DB saturation. Measure on equivalent small VM before increasing concurrency. |
| Analytics and retention | Known fixture totals for each funnel and attempts. One trace joins all stages. Missing/unknown data explicit, event/rollup reconciliation, adversarial reason/CSV text and secret sentinel, protected export, GC reference safety and backup restore. |

Use `cargo test --locked`, existing backend admin smoke, reader smoke, newsroom fixtures and frontend typecheck/build/integration as starting points, adding exact production-image test and host deployment simulation. Lint shell/Python/TypeScript/Rust appropriately, including format/clippy for changed modules. Add software bill of materials, advisory scan and feature-reachability review. Security exceptions require owner/team disposition, rationale and expiry for high-risk issues. Pin build inputs and test them. Upgrade stale deps with regression fixtures instead of version churn.

### Release acceptance gate

- Verified immutable artifact, schema compatibility and successful tests on the exact source/digests.
- No P0 production safety blocker open. A documented remaining P1 exception needs explicit owner acceptance and measured impact.
- Backup verified recent enough for the planned change, restore rehearsal completed for significant data changes, disk space and previous known-good release available.
- No CI secret exposure or real provider calls. Tests prove rejected unauthorised/stale publication and revocation while worker/models are unavailable.
- Deployment state, health, first/next edition and corrective actions observable through Pager. No manual SQL or browser-run script necessary for normal recovery.
- Production acceptance probe and bounded rollback path with an actual result. Any smoke using synthetic publication stays isolated.

## 12. Detailed implementation milestones

Implementation is proposed as incremental changes with clear acceptance gates. Do not start modifying application code until the owner chooses to proceed. Efforts below estimate focused engineering days including tests and integration per work package. Parallel agents can work on disjoint modules, but database migrations, release manifests and behavior changes need coordinated reviews.

| Milestone | Outcome | Dependencies | Audit IDs | Suggested effort |
| --- | --- | --- | --- | --- |
| M0 Baseline and control | Establish safe SSH owner path, nonsecret runtime inventory, confirmed actual release/edition blocker, protected backup and restore rehearsal | Owner access/approved narrow rule and backup destination | A04–A08, A19–A20 | 2–3 days |
| M1 Immediate safety and stability | Patch critical publication paths, independent revoke, parser advisory, secret/profile coupling and first-issue blocker instrumentation | M0 recovery path | A01–A02, A05, A08, A13, A19 | 3–5 days |
| M2 Pager foundation | Private protocol, local command, read-only dashboard, identity, scoped SSH/cloud and host diagnostics, config revisions | M0, initial health contracts | A03–A05, A17–A18 | 4–6 days |
| M3 Secrets and runtime isolation | Protected credential lifecycle, service-specific roles/mounts, fixed Compose topology rehearsal and migration | M1–M2, owner's topology decision | A03–A05, A17 | 4–6 days |
| M4 Release, backup and recovery | Verified promotion, stable host runner, known-good rollback, storage limits and watchdog | M0, M2, M3 | A06–A08, A19 | 4–6 days |
| M5 Analytics foundation | Durable attempt/events, exact IDs, config/prompt/policy versions and read models on current paths | M0, M1, M2 | A10–A18 | 3–5 days |
| M6 Ingestion/discovery/evidence | Modular durable polling, versioned membership, safe retrieval/media/grants and reference reconciliation | M1, M3, M5 | A02, A13–A15 | 5–8 days |
| M7 Newsroom and edition | Provider admission/quota, claim/approval contracts, fenced jobs, recoverable plan generation and projections | M1, M5–M6 | A08–A12 | 5–8 days |
| M8 Reader and full product | Revocation-aware projections/variants, batched requests, contract and browser experience, load checks | M3, M6–M7 | A02, A16, A19 | 3–5 days |
| M9 Analytics, automation and go-live | Complete dashboards and incident explanation, production rollout/soak, owner-run drill and docs cleanup | M2–M8 | A17–A20 | 3–5 days plus soak |

Nominal sequential scope is about 36–57 engineering days. Some independent implementation can be parallelized, and parts of M1/M2/M4/M5 overlap. A realistic calendar is several weeks, with an additional 14–30-day measurement window for calibrated SLOs and capacity. Critical stabilization and a usable initial Pager should arrive much earlier. Do not wait for every analytics panel to ship before protecting publication or recovering the server.

### M0 — Establish control and recovery baseline

- Reconcile staging/prod branch histories through reviewed merge, with exact diff and no force changes. Start a dedicated short-named working branch from the agreed base for each slice. Check existing worktrees before cleanup.
- Install/authenticate local Azure CLI only with owner involvement. Implement/document the exact narrow SSH repair as the first supported workflow. Verify pinned host key and login. Inspect nonsecret runtime state through current admin or approved fixed diagnostics.
- Record actual VM OS/SKU/disk/free resource allowances, services, container/image digest, NSG, ports, active feed counts/overrides revision, DB size/counts, last poll/clustering/stage/publication, job holds and provider usage metadata. Determine precisely why current homepage is 503 and whether the latest release activated.
- Document volume identity and prove an encrypted DB/media/config backup can restore to an isolated environment. Confirm local/offsite recovery targets or document offsite gap.
- Record baseline source rights/approval configuration and free provider project/tier. Establish a measurable before-state read-only status report.
- Gate completion on working owner SSH/TUI or a clearly documented authorized recovery route, backup/restore evidence, initial audit ledger and current deployment/edition state.

### M1 — Remove immediate safety and correctness blockers

- Fix A19 quick-xml applicable advisory and resource limits. Add malicious fixture and production feed parser regression.
- Centralize production publish mode, current assignment and verified evidence gate under correct transaction. Remove/guard legacy fixture/manual endpoints in production. Refuse production preview mode. Add concurrent shadow-switch and invalid publication tests.
- Implement model-independent rights containment and separate operational policy hash from true revocation. Verify generic/automatic withdrawal invalidates live/briefing/edition/media references.
- Split credential rotation from profile/pause and fix reset fallback behavior. Validate provider destination binding before any secret is sent. Preserve Gemini writer/reviewer and Nemotron editor routes during rotation.
- Add a durable first-issue blocker/status record and stage replan on invalidation. Choose launch policy with owner, keep previous verified issue visible. Correct the misleading AUTO_LIVE setting and count bug.
- Verify these changes in disposable fixture and existing-schema upgrade. Promote small compatible releases after testing, with recovery plan. Gate on A01/A02/A05 safety tests and targeted public availability diagnosis.

### M2 — Deliver first usable Pager

- Define protocol v1 and typed capabilities/errors, operation IDs, redaction and version handshake. Build a read-only remote gateway over existing pinned SSH and the local terminal UI wrapper. Keep compatibility with current host admin wrapper.
- Implement Overview, Connections, Models, Pipeline, Editions, Operations and History first. Read data without exposing secrets or broad table rows. Show actual statuses and freshness.
- Implement structured local Azure CLI context/diagnostic passthrough and explicit NSG diff/repair. Create real SSH owner shell command. Document manual Azure sign-in and host key update lifecycle.
- Add config revision/diff and safe basic stage/queue/source controls. Long operations are asynchronous and reconnectable. Add role matrix tests, SSH/gateway and TUI fixture checks.
- Completion gate: owner opens `red-letter-pager` from a terminal, connects to the right VM, can see why an issue is delayed, can run a host shell or authorized Azure CLI command, and can recover a simulated access block. Existing service remains manageable.

### M3 — Secure secrets and service boundaries

- Define credential references and provider binding, choose platform-supported host store, implement masked create/replace/verify/unset and consumer acknowledgment.
- Rehearse existing credential migration with dummy values. Actual migration runs only server-side after approval. Separate DB role passwords and rotation workflow.
- Introduce narrowly scoped DB grant migration and private admin socket/gateway. Remove owner-backed generic SQL and direct Docker access from delegated console.
- Rehearse fixed Compose topology on isolated restored volumes. Verify process identities, private networks, host/volume mapping, secret access, media read/write and production preview guard. Obtain owner topology decision before replacing live services.
- Expand Pager Sources, Config, Secrets, Data and Access with permissions, field-level overrides, revision conflict handling, write-only secret entry, real role capabilities and audit.
- Completion gate: rotating either provider in a production-like test does not change model routes. Failed replacement preserves the old working value. Web/reader/delegated accounts cannot access secret store or privileged writes. Backup recovery works.

### M4 — Make releases, backups and recovery autonomous

- Add reproducible host bootstrap/IaC and nonsecret inventory. Harden sshd/sudo/NSG rules and Caddy ingress, version fixed helper boundaries. Validate on disposable environment first.
- Build and verify exact artifact manifest/provenance, staging/PR checks, protected prod promotion, deploy operation/locks/markers and candidate health preflight. Reuse exact tested build.
- Implement compatible automatic rollback and failed release pin/quarantine, bounded archive/image/log cleanup and explicit owner restore plan.
- Schedule encrypted backups, verify/copied status, disk quota/retention and timed isolated restore. Add safe host watchdog and health snapshots.
- Complete Pager deploy/backup/system controls and results, real host shell escape route. Gate on repeated/crashed/invalid release simulation and verified restoration without destroying live volumes.

### M5 — Instrument current workflow before deeper changes

- Add typed append-only event and attempt tables/read models with stable correlation and version references. Instrument current poll/embedding/cluster, editor/model, retrieval/writer/review, plan/publication, config/ops paths incrementally.
- Attach actual model attempt IDs to drafts/reviews and decisions. Separate provider attempt outcome from business acceptance. Capture safe usage, durations, retry/hold codes and structured decision evidence. Add sanitized logs, schema versions and bounded payload.
- Backfill only known historical values with legacy/unknown markers. Implement real-time status/funnel/quota and reason drilldown. Check event consistency and storage size.
- Gate completion on fixture full trace and Pager Overview/Pipeline/Analytics reading exact reasons without manual SQL. Continue dual-write compatibility.

### M6 — Modularize ingestion, evidence and media

- Canonical publisher/endpoint/registry permissions, field-level overrides and due schedules. Add per-source leased polling/attempt history, independent commits and shared host limits.
- Immutable report variants + observation history, model-specific embedding batches, candidate/membership revisions and controlled reclassification. Build labeled fixture quality tests.
- Extract safe transport, evidence retrieval/cache/observation, exact block provenance and permission transitions. Refactor media originals/variants/candidates/grants, file finalization and reconciliation.
- Introduce additive migrations, bounded backfill and dual-read parity against existing assignments/publication references. Do not drop legacy source tables during transition.
- Gate completion on 270-endpoint synthetic schedule, 304/history correctness, source-grant races, cluster corrections, multiple-source evidence and orphan/dangling/restore tests.

### M7 — Modularize commissioning, writing, review and publication

- Provider gateway identity/route and quota reservation with correct semantic states, input/output usage, retry/unknown outcomes and role readiness. Prompt/config/evidence versions and structured rationale.
- Commission offers/decisions, eligibility and forecast capacity by desk and actual provider/project limits. Test larger batches/partial results and controlled concurrency.
- Fenced durable job lifecycle with bounded attempt-age policy and idempotent states. Separate retrieval, draft, review, safety, edition planning and projections. Strict claim/context/citation/primary coverage and review checks.
- Fully transactional publication with plan generations, launch policy, late-slot recovery, prior issue fallback, revision/correction/withdrawal and outbox updates. Keep public identifiers and ordered citations stable.
- Gate completion on failure-injection cases, independent stage/role pauses, evidence revocation during activation, no unauthorised publication, reviewed content trace and edition forecast. Evaluate actual free capacity before raising the production target beyond demonstrable yield.

### M8 — Finish reliable reader integration

- Refactor reader contract/projections and optional query paths, cache and image variants behind revocation checks, batch saved/related lookups, safe rate/concurrency handling, schema diagnostics and security headers.
- Implement current/late/unlaunched/partial policy display with truthful timestamps/counts and compatible empty desks if chosen. Preserve editorial hierarchy, typography, design and sources. Add revision/freshness refresh and accessibility state changes.
- Load and browser tests against the exact built image and publication fixture. Verify corrections and withdrawal across all public surfaces and a controlled 100-story reader layout.
- Gate completion on signed-off reader behavior and measured performance within host resource budgets while worker active.

### M9 — Complete analytics, operations and handover

- Complete full analytics fact views, event trace/decisions, budget forecast, alerts, issue explanation, quality comparison, operator history, export and retention.
- Rehearse failure recovery on staging, shadow/fixture run without external provider spend, then controlled production cutover and observe real feed/model/edition outcomes. Calibrate targets from the first 14–30 days and report measured confidence/shortfalls.
- Reconcile unused flags, old helper paths and legacy schema with caller scans, backup/migration verification and owner-approved retirement where data is removed. Keep original applied migrations and Git history. Organize docs under existing docs tree. Update root README architecture, getting-started, Pager screenshots from a safe fixture, operations/model setup and one concise recovery workflow.
- Owner runs through connection, source editing, credential rotation prompt, why-edition, budget view, backup, alert and safe rollback drill. Ensure no developer/agent/browser is necessary for routine operations.
- Final gate below, with no P0 risk left unresolved and measured limitations plainly documented.

## 13. Final production-readiness criteria

This is the proposed definition of done, subject to measured capacity and the owner's accepted product policy.

| Area | Acceptance |
| --- | --- |
| Operator independence | Owner opens one command, diagnoses connectivity, accesses all intended administration features, safely edits source/parameters, privately rotates credentials and uses host/authorized Azure CLI without an assistant. |
| Security | Service and DB roles isolated, production preview/fixture bypass closed, verified publication/revocation across all paths, credentials purpose-bound and absent from general DB reads/logs/analytics/arguments, delegated access tested. |
| Data | All existing active/published data preserved, versioned evidence/citations, rollback/recovery tested, immutable history and scoped retention, monitored encrypted backups. |
| Workflow | Hourly polling, embedding/clustering, commission, retrieval, drafting, review, stage, activation and safety loops run independently with durable attempts and bounded recoveries. Every hold has reason and next eligible trigger. |
| Edition | Automated first-issue and normal publication policy, no pointless all-or-nothing deadlock, truthful availability/freshness and carried content. 100-story target measured against accepted new articles and available resources, with provider-free boundaries. |
| Release | Staging tested, prod commit produces verified immutable artifact, healthy preflight/activation, actual vs desired digest, compatible automatic rollback and actionable failure state. |
| Analytics | All new pipeline stages and decision outcomes linked to exact evidence/model/config/release IDs, bounded and redacted telemetry, funnel/quality/usage/health metrics, actionable why-edition traces and recovery history. |
| Reader | Public pages/sections/articles/images available under accepted edition policy, predictable degraded states, tested source/citation/withdrawal/refresh and accessibility behavior, bounded resource usage. |
| Operations | Host supervision/health and independent safety run without Mac or Pager open, alerts and storage budgets, verified backup age/restore, no manual SQL to advance normal processing. |
| Spend | Existing authorized infrastructure only, provider tier/cost policy verified, no automatic paid fallback. Cost/allowance uncertainty visible and any new spending decision requires user approval. |

Initial proposed targets include 99.5% public availability after first launch, 95% of eligible hourly polls starting by due+15 minutes, 95% eligible embeddings within 20 minutes, approved complete issues activated within five minutes of scheduled due when inventory meets policy, prompt deterministic rights containment, and RPO ≤24h/RTO ≤4h. The detailed SLO/alert/measurement rules are in [analytics.md](analytics.md). Test and calibrate these proposed targets against measured production performance.

## 14. Decisions to confirm before implementation

The architecture can proceed incrementally with the current stack and no additional planned paid resources. Three product/infrastructure choices should be recorded once before the corresponding changes.

1. **Service topology.** Recommend one VM with one fixed Compose deployment of four principal services (plus temporary migrate/backup). If the earlier one-container requirement is absolute, start by improving UID/role/mount boundaries within the bundle and revisit the stronger split before production launch.
2. **First edition policy.** Recommend a verified partial launch with honest missing-desk labels after a specified threshold and window, then normal scheduled completeness. Choose strict seven-desk launch instead if that is editorially required. Evidence, review and rights criteria apply in either case.
3. **Off-VM backup destination.** Choose existing authorized storage or the owner's encrypted backup pull. Reliable fully unattended offsite copies require a reachable destination. Additional storage/monitoring or greater provider/VM capacity needs separate budget approval if no existing allowance covers it.

The remaining routine technical decisions can be made within these goals and verified by tests. Pager should make future configuration and operational decisions explicit to the owner, with safe defaults, clear reasons, and no need for further manual implementation or repeated assistant involvement.
