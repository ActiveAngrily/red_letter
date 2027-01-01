# Implementation status

The production release runs on the existing Azure VM. The live newsroom uses
the `openrouter-gemini-free` profile, hourly feed polling and scheduled editions.
Pager connects over the owner’s SSH identity. Release, backup and watchdog
timers are enabled.

| Milestone | Delivered | Remaining work |
| --- | --- | --- |
| M0 | Baseline, recovery runbook and verified encrypted backup | Repeat the owner recovery drill periodically |
| M1 | Publication and evidence checks, rights containment, credential binding and XML limits | Exercise concurrent revocation and publication under sustained load |
| M2 | Pager terminal UI, private protocol, source and configuration controls, credential history and queued operations | Continue checking owner access after SSH network changes |
| M3 | Versioned protected credential files, separate process users and PostgreSQL roles | Repeat credential rotation and recovery rehearsals as needed |
| M4 | Signed release manifests, isolated preflight, journaled rollback, encrypted daily backup and watchdog | Configure automatic off-VM backup copies and external monitoring |
| M5 | Stage and feed facts, job and model lifecycle records, usage and bounded operational summaries | Add historical rollups, alert routing, retention and quality comparisons |
| M6 | Durable feed claims, observation history and evidence permission checks | Measure feed and media performance under sustained production load |
| M7 | Fenced jobs, bounded retries, claim-level checks, citation normalization and edition capacity summaries | Calibrate provider yield and token budgets, and complete crash-injection checks |
| M8 | Rights-aware reader projections and batched saved-story lookups | Run 100-story load and browser checks against production-sized data |
| M9 | Reader, backend and release integration checks and operator documentation | Complete an owner recovery drill, external alerting and production soak |

The free model profile has request ceilings and records available usage. It does
not yet enforce an estimated token budget. The target of 100 stories depends on
source eligibility, model capacity and review outcomes. The system retains
explicit editorial reasons and evidence references. Private model reasoning is
not collected.

At the current slot, an edition can publish approved new coverage before all
desks are filled. Future editions still require every desk. A plan with only
previously published or overlapping coverage remains held.
The live article count and the reason an upcoming edition is held are available
in Pager. The release checks and live production checks provide different
evidence. A successful build alone does not establish a 100-story production
edition or a completed soak.

## Local checks

```sh
cargo test --locked --manifest-path backend/Cargo.toml
python3 -m unittest discover -s ops/tests -v
cd frontend
npm run typecheck
npm run build
npm run test:integration
```

The release build boots the exact image in an isolated network, verifies restart
and service permissions, and runs disposable newsroom fixtures. Host recovery
procedures are in [release recovery](../release-recovery.md).
