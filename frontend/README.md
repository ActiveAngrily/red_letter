# Red Letter reader

The reader is a Next.js application backed by the Rust reader API. It reads the API on the server without publishing credentials and requests current data without caching article payloads.

## Run the complete local stack

From the repository root, follow `backend/README.md` to build the backend image and create the `.env` credentials for a fresh setup. Use an existing `.env` with its matching PostgreSQL volume if one is already available. Then run:

```sh
docker compose -f compose.yaml -f compose.frontend.yaml up --build -d --wait
docker compose -f compose.yaml -f compose.frontend.yaml exec publisher red-letter seed
```

Open http://127.0.0.1:3000. The seeded edition is fictional. The frontend reaches the reader at `http://reader:8080` inside the Compose network. The browser does not need direct access to the API. Set `FRONTEND_PORT` before starting Compose to use another loopback port. To run the real-feed worker in shadow mode, follow the instructions in `backend/README.md` and include the frontend override and `frontend` service when starting that stack.

To stop the stack while retaining its PostgreSQL data:

```sh
docker compose -f compose.yaml -f compose.frontend.yaml down
```

## Run the frontend directly

With the backend reader listening on port 8080, run:

```sh
cd frontend
npm ci
npm run dev
```

The API defaults to `http://127.0.0.1:8080`; set the server-side `READER_API_URL` if the reader is elsewhere. Use `npm run typecheck`, `npm run build`, and `npm run test:integration` for local checks. The integration check starts a local mock API and server on loopback.

## Pilot limits

The combined Compose stack passed fixture checks for edition rollover, corrections, withdrawals, catch-up invalidation and live article links. The real-feed worker produced private drafts in the same stack. A real-news edition requires approved public reuse and complete coverage. The reader does not persist article payloads between requests, so a reader API outage can make a requested page unavailable. See [pilot verification](../product-spec/PILOT.md).

Ended live timelines do not update automatically. While an ended event is visible and has related stories, the reader checks the live record every 60 seconds and when returning to the tab, using only its related article IDs to remove stories that are no longer public. The timeline remains unchanged until reload.

## Remaining pilot work

- Media must be mirrored to project-controlled storage and explicitly configured before images appear.
- Exercise open-tab refresh and recovery, keyboard navigation, mobile breakpoints, accessibility and performance during the Chrome checkpoint. A durable last-verified edition cache is still pending.
- Automatic live events are capped at 300 updates. A full event stops accepting updates and requires a future continuation policy; pre-admission candidates are limited to the 300 most recent items, with dropped older candidates logged.

## Local media

Only project-hosted images are displayed. Place approved image files in `public/media` and set `READER_MEDIA_ORIGIN` to the exact origin used by their absolute URLs in the publisher API (for example, `https://media.example.org`). An article image such as `https://media.example.org/media/photo.jpg` then loads from this reader's `/media/photo.jpg`; other origins, query strings and non-media paths are ignored. Keep publisher captions, credits and reuse permissions with the asset. Mount `public/media` read-only in the container when files must be added after building the image.
