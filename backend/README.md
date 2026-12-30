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

Image storage and publication require `image_storage_allowed`, `image_publication_allowed` and an `image_hosts` allowlist. Set `image_storage_requires_item_grant: true` or `image_publication_requires_item_grant: true` to require explicit item-level grants for storage and publication respectively. `image_item_overrides` is an object keyed by the exact image URL, with optional `storage_allowed`, `publication_allowed`, `credit` and `alt` fields. Overrides can restrict source grants and cannot expand them. Image rights metadata can also prevent publication. Review all grants for the intended use before enabling a source.

PostgreSQL stores extracted text, image provenance and publication references. The media volume holds permitted original files and optimized JPEG copies. The reader serves eligible assets referenced by current published articles. Static extraction can hold inaccessible or incomplete sources for alternate evidence.

### Newsroom verification

Run the isolated end-to-end smoke with Docker, Python 3, jq and curl.

```sh
bash backend/checks/newsroom-smoke.sh
```

It uses fictional source snapshots and a local model fixture to exercise clustering, commissions, writer evidence, image provenance, private staging, publication and withdrawal. Set `RED_LETTER_SMOKE_BUILD=0` to reuse the current image. Set `RED_LETTER_SMOKE_KEEP=1` to retain the disposable project after success.

The earlier RSS preview commands remain available through the `news` service, for example `docker compose --profile news run --rm --no-deps news news-status`. Their settings and output belong to the legacy preview workflow. See the [newsroom architecture](../product-spec/NEWSROOM-ARCHITECTURE.md) for production evaluation criteria.

## Optional local news edition on Apple silicon

The [local configuration](local-news.env) selects a separate Compose project and ports, a [scoped source registry](feeds.local-news.json), and host-based models. Run these commands from the repository root on an Apple silicon Mac with Docker Desktop and Python 3.12. Generate `.env` as described above if it does not exist.

### Prepare the models

Create a virtual environment and install the pinned dependencies.

```sh
python3.12 -m venv backend/.venv
backend/.venv/bin/python -m pip install -r backend/local-models.requirements.txt
```

Download the quantized MiniLM ONNX model and Qwen3 4-bit weights from Hugging Face. The first run resolves each repository to a commit and records it in the ignored model directory. Keep that manifest to reproduce the same downloads on another machine.

```sh
backend/.venv/bin/python - <<'PY'
import json
import shutil
from pathlib import Path
from huggingface_hub import HfApi, hf_hub_download

root = Path("backend/.local-models")
root.mkdir(parents=True, exist_ok=True)
manifest = root / "revisions.json"
repos = ["sentence-transformers/all-MiniLM-L6-v2",
         "mlx-community/Qwen3-4B-Instruct-2507-4bit"]
if manifest.exists():
    revisions = json.loads(manifest.read_text())
else:
    revisions = {repo: HfApi().model_info(repo).sha for repo in repos}
    manifest.write_text(json.dumps(revisions, indent=2) + "\n")
files = {
    repos[0]: {"onnx/model_quint8_avx2.onnx": "mini/model.onnx",
               "tokenizer.json": "mini/tokenizer.json"},
    repos[1]: {name: "qwen/" + name for name in (
        "config.json", "generation_config.json", "chat_template.jinja",
        "model.safetensors", "model.safetensors.index.json",
        "tokenizer.json", "tokenizer_config.json")},
}
for repo, mapping in files.items():
    for remote, local in mapping.items():
        target = root / local
        target.parent.mkdir(parents=True, exist_ok=True)
        source = hf_hub_download(repo, remote, revision=revisions[repo])
        shutil.copyfile(source, target)
PY
```

Start the two loopback services in separate terminals. The first provides embeddings on port 18624 and the second provides editorial inference on port 18625. Keep both running while the newsroom uses them.

```sh
backend/.venv/bin/python backend/checks/local-models.py backend/.local-models 18624 --embedding-only
```

```sh
backend/.venv/bin/python backend/checks/local-models.py backend/.local-models 18625
```

Compose reaches the host through `host.docker.internal`. The HTTP exceptions in the local environment file are for these keyless local endpoints. Use HTTPS and appropriate credentials for remote deployments.

### Review the source grants

The registry contains official [PIB](https://www.pib.gov.in/ViewRss.aspx?lang=1&reg=3), [NASA](https://www.nasa.gov/rss-feeds/), [UK Government](https://www.gov.uk/search/news-and-communications), and [Federal Reserve](https://www.federalreserve.gov/feeds/feeds.htm) feeds. Review the [PIB copyright policy](https://www.pib.gov.in/content/102_2_Copyright-Policy.aspx?lang=1&reg=48), [NASA media guidance](https://www.nasa.gov/nasa-brand-center/images-and-media/), [Open Government Licence](https://www.nationalarchives.gov.uk/doc/open-government-licence/version/3/), and [Federal Reserve disclaimer](https://www.federalreserve.gov/disclaimer.htm) for the intended use. The registry marks these sources for narrowly attributed primary-source coverage with explicit text grants.

Two exact UK Government photo URLs have item-level storage and publication grants, credits and alternative text. `image_storage_requires_item_grant` and `image_publication_requires_item_grant` keep other photos ineligible even when their host is allowed. Check each grant and any third-party rights before expanding the registry.

### Run and review a launch

Use both environment files on every Compose command. This shell function also includes the frontend configuration.

```sh
local_news_compose() {
  docker compose --env-file .env --env-file backend/local-news.env \
    -f compose.yaml -f compose.frontend.yaml --profile news "$@"
}
local_news_compose up --build -d --wait db migrate reader publisher scheduler frontend
local_news_compose run --rm --no-deps news newsroom-poll --force
local_news_compose run --rm --no-deps news newsroom-cluster
local_news_compose run --rm --no-deps news newsroom-editor --launch
local_news_compose run --rm --no-deps news newsroom-writer
local_news_compose run --rm --no-deps news newsroom-status
```

The configuration starts in shadow mode and targets 12 assignments per issue. The compact local model adapter is intended for attributed primary-source coverage. It has limited editorial accuracy, so review draft evidence and editorial decisions before publishing, and configure stronger role-specific endpoints for unattended publication. Inspect approved drafts and their evidence references with the database command below.

```sh
local_news_compose exec -T db psql -U postgres -d red_letter -x -c \
  "SELECT d.id, d.article, d.entry, r.result FROM newsroom_drafts d
   JOIN newsroom_reviews r ON r.draft_id = d.id WHERE r.decision = 'approve'
   ORDER BY d.created_at DESC;"
```

The explicit `--launch` option lets the editor and stage use evidence available during the current UTC slot. Normal worker scheduling keeps its usual cutoff. Launch still requires approved articles and a complete set of seven sections.

After review, enable publication for the scheduler and the staging command, then ask the scheduler to activate the staged edition.

```sh
RED_LETTER_NEWSROOM_MODE=publish local_news_compose up -d --force-recreate scheduler
RED_LETTER_NEWSROOM_MODE=publish local_news_compose run --rm --no-deps news newsroom-stage --launch
RED_LETTER_NEWSROOM_MODE=publish local_news_compose exec scheduler red-letter scheduler --once
curl http://127.0.0.1:18870/v1/editions/current
```

If any section lacks eligible material, staging remains held. Inspect `newsroom-status` and address the missing coverage before retrying. The reader is at http://127.0.0.1:18870 and the frontend at http://127.0.0.1:3000. The launch uses the current 00:00 or 12:00 UTC slot and cannot replace an edition already published for that slot. Run continuous polling, clustering, drafting and review with `local_news_compose up -d news` in shadow mode. To activate automatic publication after editorial evaluation, set publish mode consistently for the worker and scheduler.

## Automated staging edition

Run from the repository root. Staging uses the existing local news database and media volumes, the same root `.env`, and the MiniLM service above on port 18624. Stop the previous Compose project before switching so only one database process uses the volume. For a fresh installation create the external volumes named in [compose.staging.yaml](../compose.staging.yaml) first.

Download the staging weights once using the Python environment above. The tokenizer includes its chat template.

```sh
backend/.venv/bin/python - <<'PY'
from huggingface_hub import snapshot_download
snapshot_download("mlx-community/Qwen3-8B-4bit",
                  revision="545dc4251c05440727734bcd94334791f6ab0192",
                  local_dir="backend/.local-models/editorial",
                  allow_patterns=["config.json", "model.safetensors", "model.safetensors.index.json",
                                  "tokenizer.json", "tokenizer_config.json"])
PY
bash backend/checks/start-staging-models.sh
```

The script starts both local inference services through the Mac session manager. Run it again after logging back in. Start the single container with Docker Desktop running.

```sh
docker compose -f compose.staging.yaml up -d --build --wait
docker compose -f compose.staging.yaml logs --tail 30
```

Open [the reader](http://127.0.0.1:3000). The worker checks for due feeds every 30 seconds, clusters every 20 minutes and commissions up to 100 stories per edition. Staging waits 120 seconds between commissioning batches and lays out the reviewed inventory from editorial priorities, desk coverage and available photographs. This keeps the local model available for writing and review. The scheduler publishes at 00:00 and 12:00 UTC when all seven desks have reviewed coverage. A smaller issue can qualify. Inspect feed errors in `feed_health`, job retries in `newsroom_jobs` and model timings in `newsroom_model_calls`.

The local staging frontend shows the reviewed upcoming edition when `RED_LETTER_PREVIEW_ENABLED` is true. It uses a preview reader on container loopback and rechecks the staged bundle before showing articles or photographs. The published reader API continues to serve the current published edition. Set the flag to false in `compose.staging.yaml` to browse the published edition on the frontend.

The [staging registry](feeds.staging.json) enables headline discovery, publisher-feed briefs, full-text reporting and image publication independently. The editor prioritizes events reported by independent outlets. A single eligible official source can still support its own announcement, decision or result.

Staging polls publisher feeds alongside Google News topic and regional feeds, Bing News and Yahoo News. Google News publisher names are read from the RSS source field, and related-story lists are stored as individual publisher-link observations in the feed revision. Exact headline and outlet matches retain those links as discovery sightings of direct publisher reports. The cluster worker can use a shared Google News story group to suggest corroboration between publisher accounts, while checking their semantic similarity and event context. Bing's explicit destination URL is extracted when present. Aggregator entries remain discovery leads until eligible publisher evidence is available. Feeds returning redirects, errors or rate limits retry through the normal poll schedule.

Entries with `feed_brief_allowed` can supply their own published headline and substantive RSS description for short, independently corroborated briefs. The worker stores these as `publisher_feed` snapshots and labels the evidence scope for the model. Full-text retrieval remains available for sources with explicit body grants. Staging budgets 45,000 characters of source blocks per inference request while retaining the complete snapshots in the database. The writer needs two independent cited accounts for regular news and links each supporting source. Both review passes check that reports concern the same event.

Photo selection uses item grants, captions and a relevance check. For a contextual photo, `reference_images` maps an exact article URL to specific licensed image URLs and the associated item overrides record caption, credit and licence. The dated image description is supplied to both writer and reviewer. The writer and both review passes share the 8B model. Restart both Python processes after reboot and restart the editorial service after changing the adapter.

## Import a prior export

Use the local `import-legacy <export.json>` command on a saved Appwrite document export. The importer preserves acceptable original article IDs and timestamps, validates source metadata and skips conflicting, withdrawn, or unsupported records. It only reads the file you supply. Run it on a fresh pilot copy before applying it to a database containing reader traffic.

```sh
docker compose run --rm --no-deps -v "$PWD/export.json:/imports/articles.json:ro" publisher import-legacy /imports/articles.json
```
