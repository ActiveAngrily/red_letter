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

See the [pilot plan](../product-spec/PILOT.md) for the REST contract, operational checks, and future RSS, AI provider, reader integration, and Azure phases.
