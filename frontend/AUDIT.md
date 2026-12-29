# Pilot implementation audit

Audit checkpoint: 7 December 2026. Branch `frontend-pilot` is based on `backend-pilot`; the separate `feed-expansion` work was still in progress during this audit.

## Fixes

- The reader returns document HTTP 404, 410 and 503 for missing, withdrawn and unavailable content. Server-rendered pages perform one reader API lookup for the relevant resource and do not cache article payloads.
- Catch-up requests time out and retain the last visible briefing on temporary failures. Active live coverage handles removed events and stale data. Ended coverage checks related article IDs while the page is visible so withdrawn stories disappear; keyboard focus is recovered when a focused related story is removed.
- Article images use explicitly configured, project-controlled mirrored paths. Third-party images are not loaded directly into reader pages.
- Revised articles no longer appear in an active edition section they have left. The front page keeps its existing edition order and promotes the first remaining visible article.
- Automatic live processing uses durable, transactional progress so a busy cluster or newer stories do not permanently hide later reports. Pending candidates and published events are bounded to 300 entries. The oldest pre-admission candidates are dropped with a log when the pending limit is reached. Once a published event is full, it is marked saturated and later reports remain unprocessed. A continuation policy is required to cover a longer event.

## Verification

- Rust release build and 18 unit tests passed in the Docker toolchain.
- A disposable backend pipeline smoke covered article replay, edition activation, corrections, withdrawals, live admission, source deduplication, more than 12 reports, cursor pagination, older events, upgrade baseline, rolling admission, saturation, review gating and legacy import replay.
- A separate populated database upgrade from migration 002 to 003 retained an existing membership, granted publisher sequence access, and succeeded on a repeated migration.
- The frontend production build, typecheck and 12 HTTP integration checks passed, including 404, 410, 503, source links, related-article availability and mirrored media.
- A separate Docker Compose stack served a fictional edition. In Chrome, the front page, article and live journey worked; a 390px viewport and section disclosure were checked. A fixture withdrawal removed a focused related story on an ended event and moved focus to the event heading.
- The dependency audit reported zero vulnerabilities after the Next.js and Zod updates.

## Remaining checks and limits

- Stage 3 still needs the real-feed branch integrated and tested, including source reuse permissions, end-to-end correction and withdrawal propagation, and a combined Compose rebuild.
- Full viewport, keyboard, zoom, assistive technology, cold-load and cross-browser checks remain release gates. Automated timing and visibility regressions for the client polling loops are not yet included in the repository.
- The reader does not keep a durable last-verified edition during an outage. A safe fallback needs withdrawal and correction invalidation before it can serve stored content.
- Actual legacy export data and its withdrawal representation have not been supplied; legacy withdrawal behavior cannot be verified without it.
- The Rust live-progress migration and the ongoing RSS branch both add migrations numbered `003` with distinct names. When merging, retain both entries in the migration runner and verify fresh and upgrade databases.
- An isolated audit build changed the local Docker image tag `red-letter-backend:local`. Running containers were unaffected. Rebuild the intended checkout's backend image before recreating its services.
