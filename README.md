<p align="center">
  <img src="frontend/public/wordmark.svg" alt="Red Letter" width="292" />
</p>

<p align="center">An automated, evidence-led newspaper with a twice-daily editorial edition.</p>

<p align="center">
  <a href="https://redletter.page">Read the newspaper</a> ·
  <a href="docs/development.md">Run locally</a> ·
  <a href="docs/operations.md">Operate the newsroom</a>
</p>

Red Letter discovers news from RSS, groups independent reporting about the same event, commissions selected stories, retrieves permitted source evidence and photographs, and prepares articles through a writer and an independent editorial review. A Rust backend owns the newsroom, evidence, publication, and administration. Next.js renders a responsive newspaper with editorially ordered headlines, sections, live coverage, search, and saved stories.

## Newspaper

![Red Letter front page in desktop staging](docs/screenshots/front-page.webp)

| Section coverage | Mobile newspaper |
| --- | --- |
| ![A section with compact headlines and expandable coverage](docs/screenshots/section.webp) | <img src="docs/screenshots/mobile.webp" alt="Red Letter mobile front page" width="250" /> |

Screenshots show the local reviewed-edition preview. The public site begins displaying editions once verified coverage has been published.

## Architecture

```mermaid
flowchart TD
    RSS["RSS sources and aggregators"] --> POLL["Scheduled feed poller"]
    POLL --> REPORTS["Report metadata and rights"]
    REPORTS --> EMBED["MiniLM embeddings and event clustering"]
    EMBED --> EDITOR["Commissioning editor"]
    EDITOR --> QUEUE["Versioned assignments and leased jobs"]
    QUEUE --> RETRIEVE["Permitted source retrieval"]
    RETRIEVE --> EVIDENCE["Immutable evidence and eligible media"]
    EVIDENCE --> WRITER["Article writer"]
    WRITER --> REVIEW["Editorial and deterministic review"]
    REVIEW -->|Rewrite| WRITER
    REVIEW -->|Approved| LAYOUT["Edition planning"]
    REVIEW -->|Hold| QUEUE
    LAYOUT --> SCHEDULER["00:00 / 12:00 UTC publication"]
    SCHEDULER --> DB[("PostgreSQL + pgvector")]
    EVIDENCE --> MEDIA[("Managed media volume")]
    DB --> API["Public reader API"]
    MEDIA --> API
    API --> WEB["Next.js newspaper"]
    PAGER["Red Letter Pager on owner terminal"] --> SSH["Verified SSH"]
    SSH --> GATEWAY["Private administration gateway"]
    GATEWAY --> ADMIN["Typed administration API"]
    ADMIN --> DB
    ADMIN --> QUEUE
    DB --> ANALYTICS["Operational facts and decision history"]
    ANALYTICS --> ADMIN
```

| Layer | Implementation |
| --- | --- |
| Discovery | RSS polling, deduplication, versioned metadata, MiniLM-L6-v2 vectors, and event snapshots |
| Editorial | Supports Nemotron commissioning with Gemini 3.5 Flash-Lite writing and review, an OpenRouter-only profile, or configured local/custom endpoints |
| Evidence | Source snapshots, paragraph citations, captioned image candidates, permissions, and provenance |
| Publication | Verified edition bundles, revisions, corrections, withdrawals, live coverage, and public REST contracts |
| Reader | Next.js, React, TypeScript, Newsreader typography, and responsive editorial layouts |
| Storage | PostgreSQL 17 with pgvector, separate database roles, persistent media volume |
| Operations | Red Letter Pager over SSH, scoped service identities, one application container, Caddy HTTPS, and verified release tooling |

Production polls 270 configured feeds at approximately hourly successful intervals. The planning target supports 100 stories per edition. The combined free profile budgets OpenRouter editor calls and Gemini writer/reviewer calls separately; output still depends on provider availability, verified sources and review decisions. The OpenRouter-only profile targets up to 10 new commissions per 12-hour window.

## Quick start

Use Docker with Compose and Node.js 22 for frontend development. Commands run from the repository root. For a fresh local environment, generate the database and publisher credentials once.

```sh
docker build -f backend/Dockerfile -t red-letter-backend:local .
(umask 077; set -C; docker run --rm red-letter-backend:local init-env > .env)
docker compose -f compose.yaml -f compose.frontend.yaml up -d --build --wait
```

Open [the local reader](http://127.0.0.1:3000). Start a reviewed sample edition or configure the newsroom using the [development guide](docs/development.md).

## Production

The Azure VM runs PostgreSQL, the API roles, the worker, scheduler, embedding runtime and Next.js within one Docker container. Caddy provides HTTPS. Each push to `prod` runs checks and packages a versioned release. The new release runner verifies provenance and checks recovery compatibility before activation. The host requires a one-time [release bootstrap](docs/release-recovery.md) before the new runner and backup timers can operate.

The [Pager guide](docs/pager.md) covers the terminal dashboard, source permissions, configuration, credential rotation, analytics, and Azure commands. The [operations guide](docs/operations.md) covers server workflows. The recommended model profile and private API-key commands are in [model setup](docs/model-setup.md).

After the host bootstrap and deployment, install the workstation command from the repository root.

```sh
mkdir -p "$HOME/.local/bin"
install -m 755 ops/pager/red-letter-pager "$HOME/.local/bin/red-letter-pager"
export PATH="$HOME/.local/bin:$PATH"
export RED_LETTER_SSH_IDENTITY="$PWD/.deployment/azure-prod"
red-letter-pager doctor
red-letter-pager
```

The [production-readiness plan](docs/production-readiness/README.md) and
[implementation status](docs/production-readiness/status.md) distinguish
repository checks from live deployment and operational verification.

## Repository

```text
backend/
  src/              Rust services, newsroom, validation and administration
  config/           Feed registries and local model configuration
  contracts/        Reader and publisher OpenAPI schemas
  migrations/       Ordered PostgreSQL schema history
  embeddings/       CPU embedding runtime and pinned assets installer
  checks/           Unit and integration fixtures
frontend/           Next.js reader, components and static assets
ops/                Deployment, Caddy, systemd and SSH console
docs/               Architecture, setup, operations, source research and brand
.github/workflows/  Continuous integration and production releases
Dockerfile          Unified staging and production image
compose*.yaml       Local, staging and production service definitions
```

## Documentation

- [Architecture and data model](docs/architecture.md)
- [Local development and verification](docs/development.md)
- [OpenRouter and model credentials](docs/model-setup.md)
- [Production and administration](docs/operations.md)
- [Frontend and brand audit](docs/design.md)
- [Source review](docs/source-review.md) and [publisher RSS research](docs/source-candidates.md)
