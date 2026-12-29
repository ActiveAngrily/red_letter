# Red Letter Rust backend

The reader, publisher, scheduler, migrator, newsroom worker, local CLI, and smoke suite share one Rust binary. Axum serves the versioned REST interface, Tokio runs HTTP and scheduled work, and SQLx connects to PostgreSQL with pgvector. The containers run the binary as an unprivileged user.

## Start locally

From the repository root, build the backend image and generate credentials on a fresh setup. If you already have a local PostgreSQL volume and its matching .env, use them and skip credential generation.

```sh
docker build -f backend/Dockerfile -t red-letter-backend:local .
(umask 077; set -C; docker run --rm red-letter-backend:local init-env > .env)
docker compose up -d --wait
```

The credential command refuses to overwrite an existing .env. Use `docker compose up --build -d --wait` after code changes. The local migrator provisions database roles and installs the pgvector extension through a short-lived administrator connection, then applies ordered migrations with the schema owner. For Azure, provision the extension and database roles outside the container and leave BOOTSTRAP_DATABASE_URL unset.

The reader API is at http://127.0.0.1:8080/docs and http://127.0.0.1:8080/openapi.json. The publisher API is at http://127.0.0.1:8081/docs and http://127.0.0.1:8081/openapi.json. Its write endpoints require the token from .env. The two OpenAPI documents in [contracts](contracts) define the wire format, with publisher body validation driven by those same schemas.

The reader returns 503 until an edition is published. For a disposable fictional sample, start the publisher and scheduler with `RED_LETTER_NEWSROOM_MODE=publish`, then run `docker compose exec publisher red-letter seed`. Inspect it with `curl http://127.0.0.1:8080/v1/editions/current`. The scheduler applies staged editions at the current slot or runs a single check with `docker compose exec scheduler red-letter scheduler --once`.

## Verify

Run native unit tests with `cargo test --locked --manifest-path backend/Cargo.toml`. For an isolated integration check, use a fresh Compose project name and unused ports:

```sh
RED_LETTER_NEWSROOM_MODE=publish READER_PORT=18080 PUBLISHER_PORT=18081 docker compose -p red-letter-rust-check up -d --wait
docker compose -p red-letter-rust-check exec -T publisher red-letter smoke
docker compose -p red-letter-rust-check down
```

Stopping Compose keeps the database and media volumes. Back up PostgreSQL and its referenced media files together, bootstrap destination roles and pgvector, and restore into a fresh destination with a verified ownership and grant strategy before Azure cutover.

See the [pilot plan](../product-spec/PILOT.md) for the REST contract, operational checks, and reader and Azure phases.

## Run the newsroom pipeline

The optional `news` Compose profile runs the newsroom worker. It polls feeds independently, embeds discovery metadata, clusters events on 20-minute UTC boundaries, commissions assignments, retrieves selected sources, writes and validates drafts, and plans editions. The default `shadow` mode keeps newsroom output private. In `publish` mode, verified urgent articles and corrections can publish between editions. Ordinary articles are staged with the complete edition for activation by the scheduler at 00:00 or 12:00 UTC. Incomplete editions remain held.

Configure the models and review the source registry before running the worker. For example, set the following in the private `.env` file or the shell, using your own endpoints, models and credentials.

```sh
RED_LETTER_EMBEDDING_URL=https://provider.example/v1/embeddings
RED_LETTER_EMBEDDING_MODEL=your-embedding-model
RED_LETTER_EMBEDDING_KEY=your-key
RED_LETTER_SYNTHESIS_URL=https://provider.example/v1/chat/completions
RED_LETTER_SYNTHESIS_MODEL=your-editorial-model
RED_LETTER_SYNTHESIS_KEY=your-key
```

The embedding URL can also be a base such as `https://provider.example/v1`, which receives `/embeddings`. It must return an OpenAI-compatible embeddings response with indexed `data` entries. Set `RED_LETTER_EMBEDDING_VERSION` when the model's vector space changes. The worker rejects dimension changes under an existing model version.

The editorial URL is the full chat-completions endpoint. It must support JSON-object responses in `choices[0].message.content`. Each role can override the shared URL, MODEL and KEY independently using `RED_LETTER_EDITOR_*`, `RED_LETTER_WRITER_*`, `RED_LETTER_VALIDATOR_*` and `RED_LETTER_EDITION_*`. Keys are optional for keyless endpoints. HTTPS is the default. For local test endpoints, `RED_LETTER_EMBEDDING_ALLOW_HTTP=1` and `RED_LETTER_MODEL_ALLOW_HTTP=1` permit keyless HTTP to other hosts. Embedding HTTP always requires a blank key. Keep provider keys out of source control.

| Setting | Default and purpose |
| --- | --- |
| `RED_LETTER_NEWSROOM_MODE` | `shadow`. Set `publish` on the worker and scheduler to enable newsroom publication. `RED_LETTER_NEWS_MODE` is the fallback when the newsroom setting is empty. |
| `RED_LETTER_ARTICLE_TARGET`, `RED_LETTER_EDITOR_TARGET` | 100 ordinary assignments per issue. The editor target overrides the article target. |
| `RED_LETTER_URGENT_TARGET` | 5 urgent assignments per issue. |
| `RED_LETTER_EDITOR_BATCH` | 40 candidates per editor pass. |
| `RED_LETTER_WRITER_CONCURRENCY`, `RED_LETTER_WRITER_BATCH` | 4 concurrent jobs and up to 1,000 jobs per pass. |
| `RED_LETTER_WRITER_DRAFTS` | 3 draft attempts per assignment version. |
| `RED_LETTER_MODEL_DAILY_CALLS`, `RED_LETTER_MODEL_TIMEOUT_SECONDS` | 10,000 editorial model calls per UTC day and 90 seconds per request. |
| `RED_LETTER_MODEL_SOURCE_CHARS` | 300,000 characters for source material supplied to the model. |
| `RED_LETTER_REVALIDATE_HOURS` | 24 hours before an active source is due for a freshness check. |
| `RED_LETTER_CLUSTER_SIMILARITY`, `RED_LETTER_DISCOVERY_HOURS` | 0.84 cosine threshold and a 72-hour editor candidate window. Clustering also checks event context and recency. |
| `RED_LETTER_FEED_REGISTRY_FILE` | Host path to a reviewed JSON registry. Compose mounts it read-only as `/etc/red-letter/feeds.json`. |
| `RED_LETTER_MEDIA_BASE_URL` | Public HTTP origin for managed images, default `http://127.0.0.1:<READER_PORT>`. |

Start in shadow mode and inspect the status.

```sh
docker compose --profile news up --build -d --wait
docker compose --profile news exec news red-letter newsroom-status
```

For a controlled cycle, start the core services and run individual stages. `newsroom-run` performs one cycle and accepts `--skip-poll`. The editor and stage commands target the upcoming issue by default. Use `--current` to target the current slot.

```sh
docker compose up --build -d --wait db migrate reader publisher scheduler
docker compose --profile news run --rm --no-deps news newsroom-poll --force
docker compose --profile news run --rm --no-deps news newsroom-cluster
docker compose --profile news run --rm --no-deps news newsroom-editor
docker compose --profile news run --rm --no-deps news newsroom-writer
docker compose --profile news run --rm --no-deps news newsroom-status
```

After reviewing the workflow and source grants, set `RED_LETTER_NEWSROOM_MODE=publish` in the environment or `.env` and recreate the worker and scheduler with Compose. The worker plans the current and next editions in publish mode. A one-off `newsroom-stage --current` attempts the current slot. The scheduler activates a staged bundle at its slot. Keep shadow mode until the configured source and model policies have been reviewed.

### Source permissions and media

The bundled registry supports headline and description discovery. Metadata embeddings are enabled by default; set `embedding_allowed: false` to opt out. Each source can set `poll_minutes` from 5 to 1,440. An optional `min_poll_minutes` permits faster polling down to that floor. Without it, the configured interval is the minimum. Polling respects backoff and HTTP Retry-After responses. Optional `independence_group` and `syndication_group` help identify shared reporting.

Full-source work requires explicit `body_retrieval_allowed`, `body_model_allowed` and `article_evidence_allowed` grants and an `article_hosts` allowlist. Missing grants default to false. An optional `content_api_url_template` may use `{url}` for the encoded article URL and `{path}` for its path. API hosts must also be allowed. `request_interval_seconds` defaults to 2 and `snapshot_max_age_seconds` defaults to 1,200. Set `primary_source: true` only for vetted sources suitable for a narrowly attributed primary-source story. Discovery rights and legacy `public_reuse` and `synthesis_allowed` flags do not grant full-body evidence permission.

Image storage and publication require `image_storage_allowed`, `image_publication_allowed` and an `image_hosts` allowlist. Set `image_publication_requires_item_grant: true` to require an item-level grant. `image_item_overrides` is an object keyed by the exact image URL, with optional `storage_allowed`, `publication_allowed` and `credit` fields. Overrides can restrict source grants and cannot expand them. Image rights metadata can also prevent publication. Review all grants for the intended use before enabling a source.

PostgreSQL stores extracted text, image provenance and publication references. The media volume holds permitted original files and optimized JPEG copies. The reader serves eligible assets referenced by current published articles. Static extraction can hold inaccessible or incomplete sources for alternate evidence.

### Newsroom verification

Run the isolated end-to-end smoke with Docker, Python 3, jq and curl.

```sh
bash backend/checks/newsroom-smoke.sh
```

It uses fictional source snapshots and a local model fixture to exercise clustering, commissions, writer evidence, image provenance, private staging, publication and withdrawal. Set `RED_LETTER_SMOKE_BUILD=0` to reuse the current image. Set `RED_LETTER_SMOKE_KEEP=1` to retain the disposable project after success.

The earlier RSS preview commands remain available through the `news` service, for example `docker compose --profile news run --rm --no-deps news news-status`. Their settings and output belong to the legacy preview workflow. See the [newsroom architecture](../product-spec/NEWSROOM-ARCHITECTURE.md) for production evaluation criteria.

## Import a prior export

Use the local `import-legacy <export.json>` command on a saved Appwrite document export. The importer preserves acceptable original article IDs and timestamps, validates source metadata and skips conflicting, withdrawn, or unsupported records. It only reads the file you supply. Run it on a fresh pilot copy before applying it to a database containing reader traffic.

```sh
docker compose run --rm --no-deps -v "$PWD/export.json:/imports/articles.json:ro" publisher import-legacy /imports/articles.json
```
