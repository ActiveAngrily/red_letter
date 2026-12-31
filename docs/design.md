# Reader design and audit

Red Letter uses a newspaper hierarchy built around the approved Soft Pause wordmark, Newsreader headlines and reading text, Manrope UI labels, and a warm paper palette. The public reader supports edition browsing, search, saved stories, article source links, corrections and live coverage.

## Audit and changes

The previous 100-story local edition used long groups of same-sized headline cards, often repeating the same midnight timestamp. Some stories also represented overlapping coverage from separate clusters, and Catch Up repeated links already shown in the edition.

| Area | Revised treatment |
| --- | --- |
| Front page | Preserve the top editorial lead, use an accompanying story's own photograph when available, and give lower-priority headlines a compact rail |
| Desks | Use a feature plus compact headline grid for larger sections; use a short horizontal grid for small desks; include an illustrated companion where the section contains an eligible photo |
| Longer sections | Expandable lists retain the remaining story links and show the count. Dedicated desk pages start with more coverage available |
| Editorial repetition | Coverage comparison during commissioning and edition ranking, reader grouping across all groups, and matching headline/ID checks in the frontend |
| Metadata | Masthead carries the edition date; same-day midnight timestamps are omitted from cards. Meaningful times and older dates are displayed. Full detail retains publication and update timestamps |
| Interaction | Inline save actions, restrained hover effects, sticky navigation with scroll offset, keyboard-focus styling and reduced-motion support |
| Photography | Only eligible article-specific imagery, preserved attribution and captions, responsive variants, lazy loading below the fold |
| Reader | Maintain readable article measure, source rail, correction and withdrawal states, live timelines and saved-story availability |

The number of displayed cards depends on unique verified coverage and available image grants. The editor's ranking controls which story leads a desk. All articles retained in the edition groups remain linkable even when the headline list starts collapsed.

## Brand assets

The approved Soft Pause identity, selected on 2 October 2026, uses lowercase Newsreader lettering with an oblique curved interruption in the first r and a coral terminal. Use the delivered outline exports in [brand/soft-pause](brand/soft-pause/). The editable masters, variants, usage sheet and original font instances remain available. [Manifest](brand/soft-pause/manifest.json) records hashes verified against the approved artwork and fonts.

| Color | Hex |
| --- | --- |
| Warm Paper | `#FAF9F6` |
| Printing Ink | `#242325` |
| Editorial Crimson | `#A32846` |
| Letter Coral | `#FF3962` |
| Soft Blush | `#FFDDDD` |

Full wordmark minimum width is 160px, with 200px preferred for mobile and 320px for a desktop masthead. Keep at least half an r x-height of clear space. The compact icon works at 32px and larger; the explicit small-size variant is supplied for 16–31px. Outlined artwork has fixed shapes and does not require installed fonts. The font originals and OFL licenses are in [brand/fonts](brand/fonts/) and the app's web fonts are in [frontend/public/fonts](../frontend/public/fonts/).

## Screenshots

The images are captured from the revised local reader using the staged reviewed edition.

- [Desktop front page](screenshots/front-page.webp)
- [Section coverage](screenshots/section.webp)
- [Mobile front page](screenshots/mobile.webp)
