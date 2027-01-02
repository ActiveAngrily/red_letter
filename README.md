<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="frontend/public/wordmark-dark.svg" /><img src="frontend/public/wordmark.svg" alt="Red Letter" width="292" /></picture>
</p>

<p align="center">An automated newspaper with editions at 00:00 and 12:00 UTC.</p>

<p align="center">
  <a href="https://redletter.page">Read the paper</a> ·
  <a href="#run-a-sample-edition">Run locally</a> ·
  <a href="#how-a-story-reaches-the-front-page">Architecture</a> ·
  <a href="#operate-the-newsroom">Operations</a>
</p>

![Desktop preview of the Red Letter front page](docs/screenshots/front-page.webp)

Red Letter groups reports from independent publishers around the same event. A commissioning editor selects stories for the next edition. A writer drafts each article from permitted source material, and a separate reviewer checks the draft against the evidence before publication.

<details>
<summary>See section coverage and the mobile front page from the local preview</summary>

| Section coverage | Mobile front page |
| --- | --- |
| ![Section headlines and expandable coverage](docs/screenshots/section.webp) | <img src="docs/screenshots/mobile.webp" alt="Mobile front page" width="250" /> |

</details>

## Run a sample edition

Use Docker with Compose and Python 3 from the repository root. This preview uses fictional articles, illustrations and live updates. It runs without a model API key.

For a fresh checkout, generate credentials once. Keep the same `.env` when reusing database volumes.

```sh
docker build -f backend/Dockerfile -t red-letter-backend:local .
(umask 077; set -C; docker run --rm red-letter-backend:local init-env > .env)
```

Start a fresh sample project on available ports. The fixture script requires an empty database.

```sh
export READER_PORT=18860 PUBLISHER_PORT=18861 FRONTEND_PORT=3000
export COMPOSE_PROJECT_NAME=red-letter-check-paper
docker compose up --build -d --wait db migrate reader publisher
python3 backend/checks/sample-edition.py "$COMPOSE_PROJECT_NAME"
docker compose -f compose.yaml -f compose.frontend.yaml up -d --build --wait --no-deps frontend
```

Open the [newspaper](http://127.0.0.1:3000) or explore the [reader API](http://127.0.0.1:18860/docs). To stop the preview and retain its data, run this in the same shell.

```sh
docker compose -f compose.yaml -f compose.frontend.yaml down
```

The [development guide](docs/development.md) covers the full newsroom, staging and verification. For live reporting, configure [model providers and credentials](docs/model-setup.md) and review [publisher permissions](docs/source-review.md).

## How a story reaches the front page

```mermaid
flowchart LR
    A[RSS reports] --> B[Event clusters] --> C[Commission]
    C --> D[Source evidence] --> E[Draft] --> F[Review]
    F -->|Rewrite| E
    F -->|Approve| G[Edition plan]
    G --> H[Scheduled release] --> I[Reader API]
```

| Stage | What happens |
| --- | --- |
| Discovery | The [Rust backend](backend/src/) deduplicates reports and combines MiniLM embeddings with timing and publisher identity to group coverage. PostgreSQL with pgvector stores the reports and vectors. |
| Reporting | Each assignment records the reports available when the editor commissioned it. Source permissions govern text retrieval, model use and image publication. The writer cites passages from stored snapshots. |
| Publication | The scheduler verifies the edition and releases it atomically. The [Next.js reader](frontend/) uses the [public API](backend/contracts/) to display headlines, sections, live coverage and search results. |

See the [architecture and data model](docs/architecture.md) for component ownership and the [architecture audit](docs/architecture-audit.md) for the implementation review.

## Operate the newsroom

Production runs PostgreSQL, the Rust services, the embedding runtime and Next.js in one container behind Caddy. Red Letter Pager connects to a private administration gateway over SSH.

After [host bootstrap and deployment](docs/release-recovery.md), verify the host key and run these commands from the repository root on your workstation. Adjust the identity path if you use a different SSH key.

```sh
mkdir -p "$HOME/.local/bin"
ln -sfn "$PWD/ops/pager/red-letter-pager" "$HOME/.local/bin/red-letter-pager"
export PATH="$HOME/.local/bin:$PATH"
export RED_LETTER_SSH_IDENTITY="$PWD/.deployment/azure-prod"
red-letter-pager doctor
red-letter-pager status --json
```

Run `red-letter-pager` for the terminal dashboard or `red-letter-pager web` for the private browser workspace. Pager includes light and dark appearance, searchable operational tables, a read-only SQL sample editor, Azure/SSH command runner, edition diagnostics and a persistent local Codex assistant. To inspect the latest edition and save seven days of diagnostics to `week.json`, run the following commands.

```sh
red-letter-pager edition explain
red-letter-pager analytics dump --hours 168 --output week.json
```

[Pager commands](docs/pager.md) · [Diagnostics](docs/diagnostics.md) · [Server operations](docs/operations.md) · [Production readiness](docs/production-readiness/status.md)
