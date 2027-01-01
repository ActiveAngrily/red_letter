# Implementation status

The changes on `production-readiness` implement the repository side of the
production-readiness plan. The live VM remains on its previous release until
the release bootstrap, backup and promotion have been completed.

| Milestone | Repository work | Remaining verification |
| --- | --- | --- |
| M0 | Existing baseline and recovery runbook recorded | Verify the live image, owner access and a recoverable off-VM backup |
| M1 | Publication mode and evidence checks, rights containment, credential binding and XML limits | Exercise concurrent revocation and publication on the live schema |
| M2 | Pager terminal UI, private protocol, source/configuration controls, credential history and queued operations | Verify owner SSH and the deployed gateway |
| M3 | Versioned protected credential files, separate process users and PostgreSQL roles in the existing container | Verify migration and credential rotation against a restored production copy |
| M4 | Signed release manifest checks, isolated preflight, journaled rollback, encrypted backup and watchdog tools | Bootstrap the host runner, configure a backup recipient and off-VM copy, and rehearse restoration |
| M5 | Stage/feed facts, job and model lifecycle records, usage and bounded operational summaries | Add historical rollups, alert routing, retention and quality comparisons |
| M6 | Durable feed claims, observation history and evidence permission checks | Measure feed and media performance under production load |
| M7 | Fenced newsroom jobs, bounded retries, claim-level draft and review checks, edition capacity summaries | Calibrate provider yield and token budgets, and run crash-injection and live-provider checks |
| M8 | Rights-aware reader projections and batched saved-story lookups | Run 100-story load and browser checks against production-sized data |
| M9 | Reader, backend and release integration checks and operator documentation | Complete host rollout, owner recovery drill, external alerting and production soak |

The free model profile has request ceilings and records available usage. It
does not yet enforce an estimated token budget. The target of 100 stories
remains dependent on source eligibility, model capacity and review outcomes.
The system retains explicit editorial reasons and evidence references.
Private model reasoning is not collected.

## Local checks

```sh
cargo test --locked --manifest-path backend/Cargo.toml
python3 -m unittest discover -s ops/tests -v
cd frontend
npm run typecheck
npm run build
npm run test:integration
```

The release build also boots the exact image in an isolated network, verifies
restart and service permissions, and runs disposable newsroom fixtures.
The host bootstrap and actual production release require separate checks
described in [release recovery](../release-recovery.md).
