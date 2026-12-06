# Open questions

Status: **Stage 2 revised — the primary experience, India page, automated process, edition interval, and text catch-up format are clarified. Remaining details are scheduled below.**

Remaining questions identify future work. Explicitly resolved direction is linked to its decision record. Discuss only the consequential questions needed for the active stage. Do not infer answers from historical features or silence.

| ID | Topic to resolve | Impact | Resolve by | Status |
|---|---|---|---|---|
| Q-001 | The primary experience is browsing and reading a digital newspaper, with short catch-up secondary. | PRD-002, PRD-003, PRD-005 | Resolved at concept-direction level | Resolved by DEC-007 |
| Q-002 | India is its own country page/section within an international newspaper; other countries are possible later. The former special-column remit question is superseded. | PRD-006; country-section role | Resolved at concept-direction level; exact selection rules in Stage 4 | Resolved by DEC-007 |
| Q-003 | Production is intended to be fully automated and AI-produced; no human-review process is required or claimed. Complete editions are intended every 12 hours. | PRD-007, PRD-009–PRD-012 | Resolved intended process; operational details in Q-005/Q-006/Q-014 | Resolved by DEC-008 |
| Q-004 | First-release scope accepted in DEC-019. Specify section selection, opinion presentation, and durable article-link behavior in Stage 4. Review dark-mode readiness in Stage 5. | PRD-007, PRD-008, PRD-014 | Stages 4–5 for detailed rules | Launch boundary resolved |
| Q-005 | Edition cutoff, completeness, retry, correction, and withdrawal rules are specified in DEC-021 and the product spec. Validate ingestion and publication contracts in Stage 6. | PRD-004, PRD-010, PRD-011, PRD-015; processing and publication lifecycle | Stage 6 | Product rules settled |
| Q-006 | Attribution and minimum reader-facing source information are specified in DEC-021. Confirm available fields and integration contracts in Stage 6. | Credible source display and exact data contracts | Stage 6 | Product rules settled |
| Q-007 | Replace Appwrite with Docker Compose, PostgreSQL, and a publishing worker under DEC-022. Verify legacy article URL import and Azure migration separately. | TASK-06–07; DATA-01–06 | Local implementation and later cloud migration | Architecture decided |
| Q-008 | Launch measurement is aggregate only. Specify logging, retention, and technical data flows in Stage 6. | Reader-facing policy and implementation constraints | Stage 6 | Product rules settled |
| Q-009 | Product visual rules, theme scope, and accessible brand combinations | Consistent visual system beyond the approved logo | Stage 5 | Deferred |
| Q-010 | Supported environments, performance budgets, and validation conditions | Observable frontend acceptance criteria | Stage 6 | Deferred |
| Q-011 | The frontend handoff defines owner roles, shared boundaries, and dependency order. Assign individuals when implementation starts. | TASK-01–07 | Before implementation assignment | Handoff drafted |
| Q-012 | Catch-up selection, limit, refresh, and fallback are defined by DEC-021. Specify component and data behavior in Stage 6. | PRD-013; briefing versus edition/live role | Stage 6 | Product rules settled |
| Q-013 | Before legacy integration reuse, resolve service credential handling: an inspected utility contains an embedded Appwrite key and the config response contains worker auth material when configured. Do not execute credential-bearing utilities or copy these patterns into browser contracts. | Integration security and validation; no credential values belong in the spec | Before integration in Stage 6 | Source concern recorded; validity/deployment not tested |
| Q-014 | Live eligibility, evidence, updates, closure, and reopening are specified in DEC-021. Specify frontend refresh and data contracts in Stage 6. | PRD-004, PRD-005, PRD-012, PRD-015; live journey and upstream contract | Stage 6 | Product rules settled |

When a question is resolved, retain its ID, record the outcome in [DECISIONS.md](DECISIONS.md), link affected requirements, and update its status here. Later questions may be added as the concept becomes concrete.

Before implementation, every blocker must be resolved. Optional questions must have an explicit release treatment and a deadline if they remain open; agents must not choose answers themselves.
