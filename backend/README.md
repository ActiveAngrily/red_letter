# Red Letter Rust backend

The reader, publisher, scheduler, migrator, local CLI, and smoke suite share one Rust binary. Axum serves the versioned REST interface, Tokio runs HTTP and scheduled work, and SQLx connects to PostgreSQL. The containers run the binary as an unprivileged user.

## Start locally

From the repository root, build the backend image and generate credentials on a fresh setup. If you already have a local PostgreSQL volume and its matching .env, use them and skip credential generation.

```sh
docker build -f backend/Dockerfile -t red-letter-backend:local .
(umask 077; set -C; docker run --rm red-letter-backend:local init-env > .env)
docker compose up -d --wait
docker compose exec publisher red-letter seed
```

The credential command refuses to overwrite an existing .env. Use `docker compose up --build -d --wait` after code changes. The local migrator first provisions the database roles through a short-lived administrator connection, then applies migrations with the schema owner. The unchanged PostgreSQL schema recognizes the migration already recorded by the first pilot. For Azure, provision database roles outside the container and leave BOOTSTRAP_DATABASE_URL unset.

The reader API is at http://127.0.0.1:8080/docs and http://127.0.0.1:8080/openapi.json. The publisher API is at http://127.0.0.1:8081/docs and http://127.0.0.1:8081/openapi.json. Its write endpoints require the token from .env. The two OpenAPI documents in [contracts](contracts) define the wire format, with publisher body validation driven by those same schemas.

The sample edition contains fictional data. Inspect it with `curl http://127.0.0.1:8080/v1/editions/current`. Stage an edition based on existing articles by running `red-letter stage edition.json` with the native CLI and local .env or by submitting the JSON to the publisher REST route. The scheduler applies the current slot automatically or runs a single check with `docker compose exec scheduler red-letter scheduler --once`.

## Verify

Run native unit tests with `cargo test --locked --manifest-path backend/Cargo.toml`. For an isolated integration check, use a fresh Compose project name and unused ports:

```sh
READER_PORT=18080 PUBLISHER_PORT=18081 docker compose -p red-letter-rust-check up -d --wait
docker compose -p red-letter-rust-check exec -T publisher red-letter smoke
docker compose -p red-letter-rust-check down
```

Stopping Compose keeps the database volume. Export to a custom-format PostgreSQL backup, bootstrap destination roles, and restore into a fresh destination database with a verified ownership and grant strategy before Azure cutover.

See the [pilot plan](../product-spec/PILOT.md) for the REST contract, operational checks, and reader and Azure phases.

## Run with real RSS feeds

The [pilot registry](feeds.json) covers all seven launch sections. Use a fresh project and skip fictional seeding so reader checks exercise only feed-sourced articles.

```sh
export READER_PORT=18480 PUBLISHER_PORT=18481
export RED_LETTER_PILOT_BACKFILL=true
docker compose -p red-letter-news-pilot --profile news up --build -d --wait db migrate reader publisher scheduler
docker compose -p red-letter-news-pilot --profile news run --rm --no-deps news ingest --once
docker compose -p red-letter-news-pilot --profile news run --rm --no-deps news draft-news --once
docker compose -p red-letter-news-pilot --profile news run --rm --no-deps news news-status
docker compose -p red-letter-news-pilot --profile news run --rm --no-deps news publish-news --once
docker compose -p red-letter-news-pilot exec -T scheduler red-letter scheduler --once
backend/checks/reader-smoke.sh --real http://127.0.0.1:18480
```

`draft-news` clusters newly collected headlines and stores attributable drafts privately. `publish-news` publishes eligible drafts, refreshes catch-up, and stages a complete edition if each launch section has coverage before its cutoff. The scheduler activates the staged edition. A held slot leaves any current edition in place. Article publication times reflect the actual local publication time. For a cold-start demonstration, opt in to `RED_LETTER_PILOT_BACKFILL=true` to use valid publisher timestamps for pre-cutoff evidence. `RED_LETTER_PILOT_BACKFILL_DAYS` defaults to 3 and supports up to 30 for a dated local backfill. Ordinary operation uses discovery time and a three-day evidence window.

Start the continuous service with `docker compose --profile news up -d news`. It checks the registry every five minutes and clusters/drafts on twenty-minute boundaries. It defaults to shadow mode. Set `RED_LETTER_NEWS_MODE=publish` to enable writes to the reader-facing publication. Optional `RED_LETTER_AUTO_LIVE=true` enables conservative live event creation when multiple publishers report an ongoing public-impact development. The private publisher API also supports authored Opinion, live entries, corrections, and withdrawals.

By default the pipeline makes attributed feed briefs without sending source material to a provider. Set `RED_LETTER_SYNTHESIS_URL` to a configured OpenAI-compatible chat-completions endpoint and provide `RED_LETTER_SYNTHESIS_MODEL` and, if required, `RED_LETTER_SYNTHESIS_KEY`. Extractive mode validates selected excerpts. With `RED_LETTER_SYNTHESIS_STYLE=editorial` it instead generates original draft articles with linked evidence and withholds them for review. Use `news-status` to find pending draft IDs, `news-draft <id>` to inspect the article and evidence, and `approve-draft <id>` to authorize the reviewed draft for publication on the next publishing run. Optional `RED_LETTER_RETRIEVE_BODY=true` supplies official GOV.UK Content API evidence in editorial mode while retaining RSS excerpts as fallback. Publisher IDs, source restrictions, evidence windows, and the rollout gates are documented in the [pilot plan](../product-spec/PILOT.md).

## Import a prior export

Use the local `import-legacy <export.json>` command on a saved Appwrite document export. The importer preserves acceptable original article IDs and timestamps, validates source metadata and skips conflicting, withdrawn, or unsupported records. It only reads the file you supply. Run it on a fresh pilot copy before applying it to a database containing reader traffic.

```sh
docker compose run --rm --no-deps -v "$PWD/export.json:/imports/articles.json:ro" publisher import-legacy /imports/articles.json
```

The disposable fixture smoke also covers automatic live admission, duplicate suppression, editorial review, and archive import:

```sh
export READER_PORT=18590 PUBLISHER_PORT=18591
docker compose -p red-letter-check-final --profile news up -d --wait db migrate reader publisher scheduler
backend/checks/pipeline-smoke.sh red-letter-check-final http://127.0.0.1:18590
```

Use a fresh project name beginning with `red-letter-check-` each time.
