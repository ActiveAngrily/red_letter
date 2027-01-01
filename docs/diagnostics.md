# Newsroom diagnostics

The diagnostic engine joins the newsroom's operational ledgers in a single read-only database snapshot. It is available to an authenticated operator through Red Letter Pager, with a separate live host health snapshot. A portable versioned JSON report helps investigate anomalies across a release, a publication cycle or a full week.

## Export a report

Run the command from a workstation with the verified production SSH identity. From the checkout, the Pager script can discover the existing `.deployment/azure-prod` identity for the production host.

```sh
./ops/pager/red-letter-pager analytics dump --hours 168 --output week.json
```

If you have installed Pager in your PATH, use the shorter form.

```sh
red-letter-pager analytics dump --hours 168 --output week.json
```

Use `--hours 1` for a recent incident, `--hours 24` for a production day, or `--hours 720` for a 30-day overview. Without `--output`, the report is written to standard output. Reports of up to seven days have hourly buckets, and longer reports have 24-hour buckets. Output files use owner-only permissions and an existing file is never overwritten.

The exit status is 0 for a complete report, 2 for a partial report containing host health and a database-unavailable issue, and 1 for an unsuccessful command or transport. Preserve partial reports because they capture some failure modes. Run `red-letter-pager doctor` when the host cannot be reached.

## Investigate by stage

| Report fields | What to inspect |
| --- | --- |
| `stages`, `timeline`, `releases`, `recentStageProblems` | Run outcome, stage duration, release boundary, deferred and failed runs, throughput over time. Use a stage run ID with `analytics trace`. |
| `feeds`, `feedClaims`, `feedHealth`, `feedProblems` | Poll results, expired and reclaimed claim history, successful 15-minute schedules, overdue endpoints, repeated failures and latency. `hostBackoff` counts endpoints temporarily waiting for their shared host's retry deadline. Use `feed list` and `feed test` to investigate. |
| `jobs`, `attempts`, `jobReasons`, `heldJobs`, `leases` | Due and running work, failure budgets, stale leases and bounded reason categories. Use `job explain` for a held job. |
| `evidence`, `reviews`, `inventory`, `editions`, `recentPlans`, `recentPublications`, `publication` | Retrieval outcomes, review decisions and evidence context, missing sections, edition capacity versus the target, publication times and distinct article counts. Use `edition explain` for the current plan. |
| `evidenceHolds`, `publisherPages` | Current evidence-related writer holds by edition, including brief-only evidence and cases requiring independence review, and per-publisher counts of distinct reports retrieved as full pages, feed dispatches or unavailable pages in the requested time window. A report can appear in several publisher-page outcome counts if retrieval changed. |
| `models`, `modelDeferrals`, `httpStatuses`, `quotas` | Actual model attempts, lifecycle outcomes, fallbacks, token usage, HTTP responses and current application quota counters. |
| `database`, `largestOperationalTables` | Migration count, size, connection limits, blocked queries, invalid indexes or constraints, cumulative temporary-file writes, estimated row growth, autovacuum and stale model calls. |
| `server` | Active release, container health, restart count and OOM state, scheduled services, encrypted backup manifest status, recent release events, live ingress, available memory and disk headroom. |

The top-level `issues` array highlights conditions to investigate. Evidence-related holds and short report windows without a published edition need context from the next scheduled slot. For quota issues, `modelDeferrals` counts prevented reservations and `httpStatuses` measures actual provider responses. Provider token limits and other applications sharing the project can affect quota independently of Pager's local counters.

Expired feed claims are counted when a subsequent worker records the expiry. This makes reclaimed work visible even when the original claim started before the requested window.

## Week-long observation

1. Export a baseline before or at the start of the observation period. Keep the export alongside the release SHA and date.
2. Let the production timers, scheduler and 15-minute polling continue. When an anomaly appears, save a short report with the timestamp and inspect the associated traces.
3. At the end of seven days, export a 168-hour report. Compare model/evidence yield, feed failures, publication slots, cumulative database statistics and backup status with the baseline.
4. Investigate recurring failures with specific feed, job and stage commands. Apply changes through `staging` and `prod` and compare the new release's outcomes with the earlier one.

```sh
report="red-letter-$(date -u +%Y%m%dT%H%M%SZ).json"
red-letter-pager analytics dump --hours 168 --output "$report"
python3 -m json.tool "$report" | less
```

The export exposes approved operational dimensions, counts, timestamps, safe public model and source identifiers and limited trace IDs. It omits credential values, raw requests, model responses, raw errors, article bodies and source URLs. The private trace and administration views provide more detailed investigation. Model deferrals, some release attribution and additional classification begin with the upgraded release; legacy data can have missing lineage. PostgreSQL statistics are cumulative from their recorded reset, and current host and queue status reflect the export time. Keep diagnostic files private because they contain operational metadata.
