# Work stages and gates

Last updated: **2 October 2026**.

This plan follows the user's required sequence. We begin by establishing where the project stands and finish with complete, consistent product and frontend spec sheets. Stage 1 is complete; the user has authorized Stage 2, which is active. The detailed stage plan can be adjusted together.

## Working rules

- **PROC-001:** Update this folder throughout the work. Mark verified facts, assumptions, proposals, accepted decisions, and unresolved details distinctly.
- **PROC-002:** Discuss choices when their stage needs them. Do not treat unanswered questions, recommendations, old features, or draft text as agreement.
- **PROC-003:** Use the canonical Soft Pause exports and guidance. Preserve approved assets. Logo approval does not approve the product concept, interface, or visual system.
- **PROC-004:** Keep claims about accuracy, impartiality, and review consistent with demonstrable capabilities. Do not promise guarantees or imply human oversight without an established process.
- **PROC-005:** Do not implement the frontend or delegate build work before the concept is settled, the frontend specification is complete, and the user has reviewed the implementation-ready specification.
- **PROC-006:** During the current Stage 2 review, explain and polish existing decisions with the user one topic at a time. Keep confirmed decisions distinct from proposals and unresolved details. Finish this review before moving to Stage 3; do not reopen the approved logo.

## Stage 1 — Establish the starting point

**Status: complete; baseline documented.**

Record what exists, what is already approved, what is missing, and which older material is only historical evidence. Initialize the specification folder and plan the remaining stages without making new product choices.

Deliverables:

- Repository and instruction inventory, with evidence and inspection limits.
- Existing product direction, audience direction, typography, and logo approval boundaries.
- The eight working documents, a deferred question backlog, and the stage plan.

**Exit gate:** the starting point is documented, canonical assets are identified, and unconfirmed capabilities are not presented as established requirements.

The [starting-point brief and evidence](README.md) are the Stage 1 deliverable. The repository and logo integrity were rechecked when the user asked to start this stage. The audit introduced no product choices; the user's subsequent audience clarification is recorded in DEC-005.

## Stage 2 — Define the concrete product idea

**Status: complete. The one-topic review ended with acceptance of first-release scope in DEC-019.**

Develop the primary reader, their situation, the need Red Letter serves, its promise, and its differentiating value. Work through a few consequential choices at a time.

Deliverables in [PRODUCT-IDEA.md](PRODUCT-IDEA.md):

- Primary reader and reading situation, with research assumptions labeled.
- Clear need, promise, and value relative to the reader's existing habits.
- The relationship between topic clusters, synthesized stories, and curated editions.
- Main reader journey and a proposed first-release boundary with non-goals.

**Exit gate:** there is a concrete draft to react to, the user-requested one-topic-at-a-time review of existing decisions is finished, and important choices/questions are logged. Major alternatives and remaining proposals are explicit. This is not full concept approval yet.

## Stage 3 — Make the concept reviewable and settle it

**Status: complete. The user approved both storyboard journeys in DEC-020. Detailed live eligibility and publishing rules are tracked in Stage 4.**

Test the draft through a concise storyboard or low-fidelity screen sequence. Use clearly labeled sample content, with no fictional material presented as real reporting. Refine the idea with the user.

Deliverables:

- A reviewable sequence for the main journey and direct entry to a story.
- A settled reader, promise, content model, experience, and first-release boundary.
- Decisions with rationale, and an explicit record of concept review.

**Exit gate:** the user has reviewed and settled the concept. Concept-blocking questions are resolved. Only then proceed to detailed product, brand, and frontend specifications.

## Stage 4 — Complete the product spec sheet

**Status: complete. DEC-021 records the delegated product rules. Stage 5 is next.**

Expand the settled idea within [PRODUCT-IDEA.md](PRODUCT-IDEA.md) into a complete product specification. Establish the rules the frontend will express before prescribing its screens.

Deliverables:

- Stable product requirements covering readers, experience, release scope, and non-goals.
- Content entities and their relationships; edition selection, publication, freshness, updates, and correction behavior where applicable.
- Publishing responsibilities and truthful process/provenance disclosures.
- Access, business, privacy, and integration policies where they affect the release.
- Success criteria and operational dependencies; unsupported capabilities clearly identified.

**Exit gate:** product behavior is coherent and reviewable. Scope and product rules that affect the frontend are settled; remaining technical questions have owners and deadlines in later stages.

## Stage 5 — Complete product-facing brand rules

**Status: specification drafted. Visual verification is pending implementation.**

Translate the existing approved identity into the settled product in [BRAND-SPEC.md](BRAND-SPEC.md).

Deliverables:

- Exact approved asset choices and placements, respecting supplied usage guidance.
- Newsreader/Manrope roles, responsive type scales, spacing, color roles, and any supported themes.
- Voice, content hierarchy, image treatment, controls, focus/error treatments, and accessible combinations.
- Product examples and observable brand acceptance checks.

**Exit gate:** the brand rules are reviewed for the agreed screens and states. Every rule is distinguishable from the pre-existing logo approval, and the logo remains unchanged.

## Stage 6 — Complete the frontend spec sheet

**Status: drafted. Upstream compatibility, legacy URL mapping, and production validation remain open for the handoff.**

Specify the complete frontend in [FRONTEND-SPEC.md](FRONTEND-SPEC.md), using the settled product and brand rules.

Deliverables:

- Information architecture, routes, journeys, screens, components, interactions, and navigation.
- Observable behavior for loading, empty, success, partial, stale, error, unavailable, and recovery states where relevant; explicit reasons for states that do not apply.
- Exact content/data contracts, shared interfaces, provenance display, validation, timestamps, revisions, and integration behavior.
- Responsive layouts, accessibility, performance targets, privacy behavior, and applicable integrations.
- Stable frontend requirements traced to product requirements, screens, components, contracts, and acceptance checks.

**Exit gate:** every in-scope journey can be implemented and checked without guessing. All implementation-blocking questions are resolved. Optional details have explicit treatment rather than hidden defaults.

## Stage 7 — Reconcile, prepare the handoff, and review

**Status: handoff drafted. Fixture-based build tasks are defined. DEC-022 defines the local backend replacement. Local verification and implementation sign-off are open.**

Check the documents together and prepare them for coordinated multi-agent implementation. Planning the handoff does not start build work.

Deliverables:

- A complete product spec sheet, brand application specification, and frontend spec sheet with matching scope and terminology.
- Requirement traceability and an acceptance/validation matrix.
- Task dependencies, order, ownership, exact file boundaries, integration responsibilities, and shared contracts.
- Explicitly identified parallel work and sequential work; shared-file changes assigned to one owner.
- Definition of done, integration validation, and a record of user review of the implementation-ready specification.

**Final exit gate:** the user has reviewed the implementation-ready spec; there are no unresolved implementation blockers, missing core states, conflicting requirements, or unowned shared interfaces.

Frontend implementation is a subsequent phase. Until the final gate is satisfied, work remains specification work.

## Specification conventions

Use these stable ID prefixes as the relevant stage produces entries:

| Prefix | Meaning | Authoritative document |
|---|---|---|
| `FACT-` | Verified starting facts | README.md |
| `PROC-` | Process constraints | FLOW.md |
| `PRD-` | Product requirements | PRODUCT-IDEA.md |
| `BR-` | Brand application requirements | BRAND-SPEC.md |
| `FE-` | Frontend requirements | FRONTEND-SPEC.md |
| `JRN-`, `SCR-`, `CMP-`, `DATA-` | Journeys, screens, components, data contracts | FRONTEND-SPEC.md |
| `AC-`, `TASK-` | Acceptance checks and implementation tasks | FRONTEND-SPEC.md |
| `DEC-` | Decisions | DECISIONS.md |
| `Q-` | Open questions | OPEN-QUESTIONS.md |

Define each item once and reference it elsewhere. Preserve IDs across revisions; retire removed items rather than reassigning their IDs. Requirements will carry a status, scope, dependencies, and acceptance links. An outline or `TBD` is not an implementable requirement.

At each stage, update the affected document, decision/question logs, README progress, and changelog. Record review outcomes explicitly; do not infer approval from silence.
