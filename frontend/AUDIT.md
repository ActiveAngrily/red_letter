# Red Letter reader design audit

## Staging edition

The review used the actual upcoming edition with 91 distinct stories, seven desks and five photographs. The edition changed during testing, so visual comparisons of headline density include different story lengths. The approved wordmark, Newsreader and Manrope, warm paper palette and crimson accents remain the identity.

| Area | Finding | Change |
| --- | --- | --- |
| Front page | A text lead and a photograph belonging to a different report read like one story. Long photo credits determined the height of adjacent rows. | Keep the editor’s lead first, pair each photograph with its own headline and caption, and stack briefs separately from illustrated stories. |
| Section discovery | Repeated generic headings and equal-weight cards made a long issue difficult to scan. | Use named desks, independent columns, a headline rail, a catch-up strip and direct links to the full desk. |
| Navigation | Readers lost the section links after scrolling. Narrow screens required opening a drawer to change desks. | Keep the section bar visible, identify the current desk and bring it into view on narrow screens. Retain the keyboard-operated drawer. |
| Reading | A long opening, small attribution and hard-to-find original reports interrupted short articles. | Group byline, reading time, source count, save and share. Align the source list with the reading column, stack it below the story on narrow screens and link to more coverage from the same desk. |
| Accessibility | Repeated controls needed consistent hit areas. The masthead crowded controls on very small screens. | Use the approved compact mark on small phones, a skip link, visible focus, an active navigation indicator and reduced-motion rules. Keep 44px bookmark targets within story columns. |
| Delivery | Small photographs received the same full-size JPEG as article readers. Every bookmark subscribed separately to storage changes. | Serve width-specific WebP copies after checking the media grant, preload compressed fonts and synchronize bookmarks through one shared provider. |
| Recovery | Unknown addresses reached a generic framework error screen. | Use the same newspaper heading, recovery message and front-page link for unknown routes and missing stories. Next.js 16.5 uses its experimental global not-found switch to serve this page alongside API routes. |

## Verification and limits

The production frontend passed its type check and 16 integration checks. The 100-story fixture includes a repeated story across two groups and verifies complete, unique coverage. Live checks exercised save and removal, search, original source links, keyboard dismissal, focus return, sticky navigation and all five photographs.

The deployed site passed layout checks on 13 routes at 320, 390 and 1440 CSS pixels. These covered the front page, every desk, a story, search, saved stories, About and a missing page. The checks verified HTTP status, one primary heading per page, story uniqueness and horizontal fit within the viewport and story columns.

Chromium checks covered front pages at 320, 390, 768, 1024 and 1440 CSS pixels. The local preview contained nine story headlines within a 1440 × 960 screen and four within a 390 × 844 screen. The prior edition showed eight and two respectively. Every current front-page story appeared once, with the editor's first selection leading.

| Local Lighthouse run | Performance | Accessibility | Best practices | Largest contentful paint | Layout shift |
| --- | ---: | ---: | ---: | ---: | ---: |
| Desktop | 99 | 100 | 100 | 0.9 s | 0.00 |
| Simulated mobile | 91 | 100 | 100 | 3.5 s | 0.00 |

These are lab measurements on staging. Mobile paint time still exceeds the 2.5-second target. Both SEO scores were 63 because the upcoming issue deliberately carries `noindex`. The accessibility scores cover automated checks. Manual screen-reader testing and testing on physical iOS and Android devices remain open.

The issue supplied photographs for World and Politics. Other desks used text-led layouts. One preview article about UK flood defences included an internal reference to evidence blocks in the summary. That wording needs editorial review before publication.

## Pilot implementation audit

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
