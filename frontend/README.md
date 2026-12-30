# Red Letter reader

The reader uses the Rust public API for server-rendered editions, sections, articles and live coverage. Catch-up and timelines refresh while the tab is visible. Search covers the current issue. Bookmarks keep IDs in local storage and request current story cards, so readers can see withdrawals and corrections. The frontend receives no publisher credentials.

## Preview a newspaper locally

Use Docker Compose, Python 3 and the root credentials described in [backend setup](../backend/README.md). Run these commands from the repository root. Pick a fresh project name beginning with `red-letter-check-` and unused ports. The sample publisher checks the project, local ports and publication state. It refuses to overwrite a published issue.

```sh
export READER_PORT=18860 PUBLISHER_PORT=18861 FRONTEND_PORT=3000
export COMPOSE_PROJECT_NAME=red-letter-check-paper
docker compose up --build -d --wait db migrate reader publisher
python3 backend/checks/sample-edition.py "$COMPOSE_PROJECT_NAME"
docker compose -f compose.yaml -f compose.frontend.yaml up -d --build --wait --no-deps frontend
```

Visit [the front page](http://127.0.0.1:3000). This local edition uses fictional reports, synthetic illustrations, a live timeline, a catch-up column and a corrected story. Its sources are illustrative placeholders. The script sends its fixtures through the private publisher on loopback. It does not contact a model. The sample runs separately from the normal database. Use the same project and port settings when restarting it. Stop the demo with the following command, which retains the named volumes.

```sh
docker compose -f compose.yaml -f compose.frontend.yaml down
```

## Run the newsroom stack

In a separate terminal with the normal project settings, configure providers and a reviewed source registry following [the newsroom guide](../backend/README.md#run-the-newsroom-pipeline). Then run the stack from the repository root.

```sh
docker compose -f compose.yaml -f compose.frontend.yaml --profile news up --build -d --wait
```

The worker defaults to shadow mode. The reader returns HTTP 503 before the first complete issue is published. The standard edition schedule is 00:00 and 12:00 UTC. An incomplete issue leaves the previous issue visible. The news service and scheduler both need publication mode for automatic activation. Reserve the sample script for a separate disposable project.

## Frontend development

From `frontend/`, use Node 22 or later and run `npm ci` followed by `npm run dev`. By default the reader API is at http://127.0.0.1:8080. For another port or origin, set both server-side values before starting Next.js.

- `READER_API_URL` is the server-to-server origin. Compose uses the reader service on its internal network.
- `READER_MEDIA_ORIGIN` matches the absolute origin used by the publisher for images. Compose derives it from `RED_LETTER_MEDIA_BASE_URL`. Set the same origin on all relevant services.

Managed images pass through the Next.js route at `/v1/media/{asset}?candidate={candidate}`. The route checks both identifiers and fetches JPEGs from the configured reader, with private, no-store responses. For responsive images the browser selects a width from `photoWidths` using `&w=`. Each request rechecks the original candidate before producing a WebP at that width. Withdrawing an article removes public access to its image references. A separately approved use of the same photograph can remain available. Local illustrations in `public/media` are for mirrored static assets and fixtures only. The four sample illustrations were generated specifically for the fictional edition.

## Verification

Run `npm run build`, `npm run typecheck` and `npm run test:integration` from `frontend/`. The HTTP checks start their own fixture API and Next.js server on loopback.

From the repository root, run the complete synthetic test with Docker, Python 3 and jq.

```sh
RED_LETTER_SMOKE_FRONTEND=1 bash backend/checks/newsroom-smoke.sh
```

This creates a disposable Compose project. It exercises private drafts, held and complete editions, source links, managed image bytes and withdrawal through the public website. The model responses and stored evidence are synthetic. The test needs no model credentials.

The reader revalidates on each server request. During an API outage it shows a retry state. Live coverage can retain the last validated data in an open tab and mark delayed updates. An ended event keeps its timeline until reload and checks related stories for withdrawal.
