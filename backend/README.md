# Red Letter pilot backend

From the repository root, with Docker running:

```sh
python3 -m backend.local_env
docker compose up --build -d --wait
python3 -m backend.pilot_cli seed
```

Reader API and OpenAPI at http://127.0.0.1:8080/docs and http://127.0.0.1:8080/openapi.json. Publisher API and OpenAPI at http://127.0.0.1:8081/docs and http://127.0.0.1:8081/openapi.json. Publisher operations require the generated token in the local .env file. Keep that file paired with its initialized PostgreSQL volume.

The sample edition is fictional. Inspect it with `curl http://127.0.0.1:8080/v1/editions/current`. The CLI seeds a fresh database. To stage an edition built from existing articles, use `python3 -m backend.pilot_cli stage edition.json`. The scheduler processes the slot automatically or runs one check with `docker compose exec scheduler python -m backend.scheduler --once`.

## Verification

Use a new Compose project name each time you need a fresh regression database.

```sh
READER_PORT=18080 PUBLISHER_PORT=18081 docker compose -p red-letter-check up -d --wait
python3 -m backend.tests.smoke --scheduler-project red-letter-check
docker compose -p red-letter-check down
```

Stopping Compose keeps the database volume. Use a custom-format PostgreSQL backup for migration. Back up over an authorized administrative connection, bootstrap roles and migrations for the destination, then restore into a fresh database with a verified ownership and grant strategy. Rehearse the restore before cutting over.

The REST shapes and integration phases are documented in the [pilot plan](../product-spec/PILOT.md). The Next.js application, live RSS ingestion and synthesis provider integration, legacy data import, and Azure deployment are pilot follow-through work.
