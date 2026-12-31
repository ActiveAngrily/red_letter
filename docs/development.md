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

Configure the intended provider and rights in the private environment or the administration console. The optional `news` profile runs the active newsroom worker. The separate Docker backend image uses an OpenAI-compatible remote embedding endpoint; local embeddings come bundled in the unified staging/production image.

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

## Staging on Apple silicon

The existing single-container staging setup uses external database and media volumes named `red-letter-local-news_database` and `red-letter-local-news_media`. It uses the reviewed staging feed registry and local host models. For an isolated fresh setup, create the named volumes first. Stop any other Compose project that is using them before starting staging.

The local host model tools are optional. On an Apple silicon Mac, use Python 3.12 or a compatible version of the existing local development environment.

```sh
python3 -m venv backend/.venv
backend/.venv/bin/pip install -r backend/config/local-models.requirements.txt
```

Download the two model folders from the approved model repositories if they are absent. The staging script expects the MiniLM tokenizer and ONNX model at `backend/.local-models/mini` and Qwen3-8B-4bit weights at `backend/.local-models/editorial`. The production container installs a separately pinned MiniLM automatically during its build.

```sh
backend/.venv/bin/python - <<'PY'
from pathlib import Path
from huggingface_hub import hf_hub_download, snapshot_download
directory = Path("backend/.local-models/mini")
directory.mkdir(parents=True, exist_ok=True)
repo = "sentence-transformers/all-MiniLM-L6-v2"
revision = "1110a243fdf4706b3f48f1d95db1a4f5529b4d41"
hf_hub_download(repo, "tokenizer.json", revision=revision, local_dir=directory)
model = Path(hf_hub_download(repo, "onnx/model_qint8_arm64.onnx",
                            revision=revision, local_dir=directory))
(directory / "model.onnx").write_bytes(model.read_bytes())
snapshot_download("mlx-community/Qwen3-8B-4bit",
                  revision="545dc4251c05440727734bcd94334791f6ab0192",
                  local_dir="backend/.local-models/editorial",
                  allow_patterns=["config.json", "model.safetensors",
                                  "model.safetensors.index.json", "tokenizer.json",
                                  "tokenizer_config.json"])
PY
bash backend/checks/start-staging-models.sh
docker compose -f compose.staging.yaml up -d --build --wait
```

The staging frontend is at [127.0.0.1:3000](http://127.0.0.1:3000). It can render approved upcoming coverage from the internal preview API. Staging Compose loads `backend/config/local-news.env` and overrides the editorial endpoint for the staging model. The local model services run in the Mac login session.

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
(cd frontend && npm ci && npm run typecheck && npm run build && npm run test:integration)
RED_LETTER_SMOKE_FRONTEND=1 bash backend/checks/newsroom-smoke.sh
```

The integration check uses a disposable database, synthetic source evidence and local fixture model responses. It exercises discovery, assignments, drafts, validation, complete edition staging and publication, the public reader, and image provenance through withdrawal. The SSH check covers settings, credentials, access controls, feed overrides and audit persistence.

## Feed registries

`backend/config/feeds/` contains the default discovery-only registry, the reviewed local and staging configurations, and the production registry. The [source review](source-review.md) and [candidate research](source-candidates.md) provide the earlier publisher-term notes. Runtime production source changes can be made through SSH administration, where they are persisted independently of the shipped files.
