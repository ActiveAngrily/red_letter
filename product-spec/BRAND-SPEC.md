# Product-facing brand specification

The Stage 5 rules below apply the existing Soft Pause approval and typography direction to the release defined in DEC-019 and DEC-021. Screen treatments are specified for implementation and visual verification in Stage 6.

## Canonical sources

- [Approved Soft Pause package](../design/brand/logo/approved/soft-pause/README.md)
- [Approval record](../design/brand/logo/approved/soft-pause/APPROVAL.md)
- [Usage guidance](../design/brand/logo/approved/soft-pause/USAGE.md)
- [Asset manifest and hashes](../design/brand/logo/approved/soft-pause/manifest.json)
- [Outlined wordmarks](../design/brand/logo/approved/soft-pause/svg/wordmark/)
- [Standard and small-size compact exports](../design/brand/logo/approved/soft-pause/svg/compact/)
- [Supplied avatars](../design/brand/logo/approved/soft-pause/svg/avatars/)
- [Typography direction](../design/brand/TYPOGRAPHY.md)
- [Palette](../design/brand/PALETTE.md)
- [Supplied fonts and licenses](../design/brand/fonts/README.md)

## Masthead and identity

**BR-001.** Use the supplied light wordmark on Warm Paper, centered above edition metadata and navigation on the front page and sections. Use a 320px wordmark on wide screens and 200px on small screens. On articles and live pages, use a 240px wordmark where it fits and 200px on small screens. The masthead links to the current front page. Allow at least 5.7% of the artwork width as clear space on each side and preserve proportional scaling. When the available width cannot fit a 160px wordmark and its clear space, use the compact mark with an accessible Red Letter home label.

**BR-002.** Use the approved standard compact SVG at 32px or larger and the approved small-size SVG from 16px through 31px. Use the supplied avatar exports for square and circular placements. Keep the logo artwork and its internal spacing intact.

## Type and layout

| ID | Role | Narrow screens | Wide screens |
|---|---|---|---|
| BR-003 | Lead and article headlines | Newsreader 600, 36px / 1.07 | Newsreader 600, 56px / 1.05 |
| BR-004 | Section and story headlines | Newsreader 600, 24px / 1.16 | Newsreader 600, 30px / 1.12 |
| BR-005 | Article body and live update text | Newsreader 400, 19px / 1.55 | Newsreader 400, 21px / 1.55 |
| BR-006 | Navigation, controls, metadata, and captions | Manrope, 14–16px / 1.4 | Manrope, 14–16px / 1.4 |

Use responsive interpolation between the type endpoints. Preserve zoom and wrapping. Keep sustained reading to a maximum of 66ch, with left-aligned body text. Use heavier Manrope for controls and active navigation and regular Manrope for dates, captions, and source metadata.

**BR-007.** Use 16px horizontal gutters on small screens and 32px on wide screens, with a maximum 1280px page container. Use 8px spacing increments, 24px between related modules, and 40px between major sections on wide screens. At 1024px and above, the front page can place catch-up alongside the editorial grid. Below that, place catch-up after the lead story group. Stack the article source list after the article body where a side rail cannot fit. Keep reading order consistent with visual and keyboard order.

## Color and states

| Role | Treatment |
|---|---|
| Page background | Warm Paper, #FAF9F6 |
| Primary text | Printing Ink, #242325 |
| Secondary text | #625D60 |
| Links, focus, and important status labels | Editorial Crimson, #A32846 |
| Required control borders | #817A7D on Warm Paper |
| Decorative accent | Letter Coral, #FF3962 |

**BR-008.** Ship the light theme. Revisit dark mode after verifying the complete reading experience and its states. Use underlines for links inside prose and a 2px crimson outline with 2px offset for keyboard focus. Pair status color with text, including Live, Ended, Opinion, Correction, and Edition delayed. All required text and control boundaries must meet their contrast thresholds on the actual rendered background.

**BR-009.** Keep loading placeholders within the expected layout. When coverage is delayed or stale, show the last available content with its timestamp and a plain-language status. Omit empty catch-up modules. Preserve the article title and notice for withdrawals. Provide a descriptive retry action where the reader can recover from an error. Ensure controls have a 44px target where layout allows and that focus remains visible during keyboard navigation.

## Editorial presentation

**BR-010.** Give the front page one visually dominant lead. Keep edition time visible near the masthead and use section headings and rules to group coverage. Style catch-up as a secondary list with its own timestamp. On live pages, place the current summary above the latest-first timeline and preserve source links and timestamps on each update.

**BR-011.** Use relevant images with attribution where available. Give the lead image a 3:2 frame when the crop preserves the subject. Use the original aspect ratio when cropping would lose information. Allow a text-led layout if an appropriate image is unavailable. Place captions and credits directly beneath images. Use concise descriptions, distinguish the publication byline from source attribution, and label uncertainty in plain language.

## Verification

- Review the front page, a section, an article, and a live page at 320px, 390px, 768px, 1024px, and 1440px, including zoom and long headlines. Check masthead spacing, wrapping, reading order, and keyboard access.
- Check Opinion, delayed edition, stale catch-up, corrected and withdrawn article, and ended live states. Confirm each communicates status with text and remains legible.
- Verify the light theme across the complete reading journey before considering dark mode. Check actual font rendering, image crops, and rendered color combinations during implementation.
