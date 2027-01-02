# Development and verification

Commands below run from the repository root unless specified. Docker with Compose, Python 3 and Node.js 22 are sufficient for the container-based workflow. Rust 1.93 or later can run the native backend checks.

## Local services

For a fresh local database, initialize the environment once.

```sh
docker build -f backend/Dockerfile -t red-letter-backend:local .
(umask 077; set -C; docker run --rm red-letter-backend:local init-env > .env)
docker compose -f compose.yaml -f compose.frontend.yaml up -d --build --wait
```

This starts the database, migrator, reader, publisher, scheduler and frontend. Existing volumes must keep their matching environment credentials. The reader is available at [port 3000](http://127.0.0.1:3000), its API at [port 8080](http://127.0.0.1:8080/docs), and the private publisher at [port 8081](http://127.0.0.1:8081/docs). The OpenAPI files live in [backend/contracts](../backend/contracts/).

For a fictional paper in a separate project, use unused ports and a fresh project whose name starts with `red-letter-check-`.

```sh
export READER_PORT=18860 PUBLISHER_PORT=18861 FRONTEND_PORT=3000
export COMPOSE_PROJECT_NAME=red-letter-check-paper
docker compose up --build -d --wait db migrate reader publisher
python3 backend/checks/sample-edition.py "$COMPOSE_PROJECT_NAME"
docker compose -f compose.yaml -f compose.frontend.yaml up -d --build --wait --no-deps frontend
```

The sample has explicitly fictional articles, illustrations, live timeline and source fixtures. It does not require an AI provider. To stop the project and retain the named volumes, use `docker compose -f compose.yaml -f compose.frontend.yaml down` with the same project and ports.

## Continuous newsroom

Set `RED_LETTER_MODEL_PROFILE=gemini-free` and supply `RED_LETTER_GEMINI_KEY` privately to use the editorial API. The custom profile accepts a shared synthesis endpoint or a separate endpoint per role. The optional `news` profile runs the active newsroom worker. The separate Docker backend image uses an OpenAI-compatible remote embedding endpoint; local embeddings come bundled in the unified staging/production image.

```sh
docker compose -f compose.yaml -f compose.frontend.yaml --profile news up --build -d --wait
docker compose --profile news exec news red-letter newsroom-status
```

The worker starts in shadow mode by default. For controlled passes, stop the continuous worker and invoke individual stages.

```sh
docker compose --profile news run --rm --no-deps news newsroom-poll --force
docker compose --profile news run --rm --no-deps news newsroom-cluster
docker compose --profile news run --rm --no-deps news newsroom-editor
docker compose --profile news run --rm --no-deps news newsroom-writer
docker compose --profile news run --rm --no-deps news newsroom-status
```

A one-off `newsroom-run --skip-poll` executes the downstream stages. The editor and stage normally target the upcoming issue; `--current` chooses the current UTC slot and `--launch` supports a first edition using evidence available during that slot. The scheduler still applies verified bundle and cutoff checks. See [architecture](architecture.md) and [model setup](model-setup.md) for the profile and rights.

## Staging with the editorial API

The [staging container](../compose.staging.yaml) uses the same Gemini API profile as production for commissioning, writing and review. Discovery runs the pinned MiniLM embedding model bundled in the image. Both stages run without a host model server.

Use a private staging `.env` with the database credentials for the named volumes. On first startup, the credential store can import `RED_LETTER_GEMINI_KEY` from that file. Existing stored versions and explicit resets take precedence. Use a separate provider project to keep staging calls within their own quota. See [model setup](model-setup.md) for credential handling and role limits.

The existing project uses external volumes `red-letter-local-news_database` and `red-letter-local-news_media`. Stop any other project using them first. For a fresh installation, create the two volumes before starting Compose.

```sh
docker compose -f compose.staging.yaml up -d --build --wait
```

Open [the staging reader](http://127.0.0.1:3000) to preview reviewed upcoming articles. Staging uses the [staging feed registry](../backend/config/feeds/staging.json) and publishes to its own database. Use the disposable newsroom check below for offline editorial fixtures.

## Develop the reader

```sh
cd frontend
npm ci
READER_API_URL=http://127.0.0.1:8080 npm run dev
```

Set `READER_API_URL` to the actual API origin. Set `READER_MEDIA_ORIGIN` to the same absolute base origin used when the publisher creates managed image URLs. Image requests are proxied through candidate-specific paths, rechecking publication authority before producing resized WebP output.

## Verification

```sh
cargo test --locked --manifest-path backend/Cargo.toml
docker build --target test -f backend/Dockerfile -t red-letter-admin-tests:local .
python3 backend/checks/admin-smoke.py
python3 -m unittest discover -s ops/tests
(cd frontend && npm ci && npm run typecheck && npm run build && npm run test:integration)
RED_LETTER_SMOKE_FRONTEND=1 bash backend/checks/newsroom-smoke.sh
```

The integration check uses a disposable database, synthetic source evidence and local fixture model responses. It exercises discovery, assignments, drafts, validation, complete edition staging and publication, the public reader, and image provenance through withdrawal. The SSH check covers settings, credentials, access controls, feed overrides and audit persistence.

## Feed registries

`backend/config/feeds/` contains the default discovery-only registry, the reviewed local and staging configurations, and the production registry. The [source review](source-review.md) and [candidate research](source-candidates.md) provide the earlier publisher-term notes. Runtime production source changes can be made through SSH administration, where they are persisted independently of the shipped files.
