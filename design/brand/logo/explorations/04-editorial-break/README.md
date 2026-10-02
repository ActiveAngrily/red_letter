# Red Letter — Editorial Break drafts

Four exploratory directions. No logo, capitalization, weight, symbol or layout has been selected. The website’s existing branding and earlier explorations are preserved.

Open [preview.html](preview.html) for theme switching, all four presentations, design rationales, original-reference connections, strengths, remaining questions and individual downloads. [comparison.png](comparison.png) shows the four directions at a common type scale in one color, light and dark.

| Draft | Development of Editorial Break | Original qualities retained | What needs refinement |
| --- | --- | --- | --- |
| **01 Open Joint** | Title-case Newsreader 650 / optical size 24; the upright stays intact while a transparent opening separates the coral leg. | Confident lettering and a single decisive coral accent. | Distinctiveness of the R cut and the character of its curved leg. |
| **02 Soft Pause** | Lowercase Newsreader 610 / optical size 20; a detached terminal interrupts the first r. | Lowercase voice, warmth and a rounded coral detail. | Whether the terminal reads as part of r quickly enough, particularly at 16px. |
| **03 Stepped Edition** | Newsreader 640 / optical size 18; Red sits over the right edge of Letter, with the cut in its upper R. | The originals’ staggered two-line silhouette. This is an explicit heritage link. | Mobile-header height and the stepped RL compact mark at 32px. |
| **04 Counterpoint** | Newsreader 650 / optical size 24; the open R is knocked out through two overlapping circles and continues into ed Letter. | The larger lower-left circle, smaller upper-right coral circle and their overlap. This is an explicit heritage link. | Reading the reversed initial as part of Red, balancing its visual weight, and the internal detail at 16px. |

The common comparison scale is a 76px em, with two equal-size lines for the stacked draft. Optical spacing is applied to the initial-to-e pair, L-to-e, the paired t letters and the word interval. Manrope supports the boards and illustrative website contexts.

## Artwork

For each prefix `01`–`04`:

- `NN-mono.svg`, `NN-light.svg`, `NN-dark.svg`: self-contained vector wordmarks with outlined lettering and transparent backgrounds. PNG counterparts use plain white, Warm Paper or Printing Ink backgrounds.
- `NN-icon-{mono,light,dark}.svg`: square compact artwork for 64px and 32px applications.
- `NN-icon-16-{mono,light,dark}.svg`: the explicit 16px optical alternative.
- `NN-icon-{mono,light,dark}-{64,32,16}.png`: native-size raster exports, with transparency.
- `NN-editable.svg` and `NN-icon-editable.svg`: live lettering with the actual static Newsreader font instances embedded. Custom cuts, clips and circle geometry remain editable vectors. The full supplied fonts and their licenses are in `fonts/`.
- `NN-mobile-header.svg` / `.png`: a 390px mobile header and illustrative edition.
- `NN-article-card.svg` / `.png`: a shared article card with the related compact mark.
- `NN-board.svg` / `.png`: the complete draft presentation.
- `NN-notes.json`: design premise, construction, original connection, strengths, questions and the small-size decision.

`references.svg` / `.png` reproduces all six supplied originals at their complete viewBoxes. `references.json` records their SHA-256 checksums. `small-size-proof.png` shows native-size compact marks alongside nearest-neighbor enlargements of the actual 16px rasters. `editorial-break-drafts.zip` contains the complete package, including font licenses.

## Small-size decisions

Open Joint uses a heavier R, a slightly larger optical footprint and a wider cut at 16px. Soft Pause uses a heavier lowercase r and a wider terminal separation. Stepped Edition deliberately drops the second initial at 16px and retains the open R. Counterpoint keeps both circles and strengthens the inset R; its circular silhouette reads more clearly than its internal interruption at the smallest size.

These are visual draft assessments. The lowercase terminal still needs a recognition check with readers, and the heritage draft’s inset R is softer at 16px. External uniqueness and audience preference have not been established.

## Rebuild and check

From the project root:

```sh
python3 logos/editorial-break-drafts/build.py
python3 logos/editorial-break-drafts/build.py --check
```

The builder reuses `logos/exploration-02/draw.py`, Python fontTools and the already installed Sharp package. It checks that exported logos contain outlined vectors, light/dark/mono variants have identical geometry, editable sources embed the actual font instances, local presentation links resolve, and original reference assets retain their checksums. The preview and SVG exports work without the builder.

To browse through a local server, run `python3 -m http.server 8765 --bind 127.0.0.1` from the project root and visit `/logos/editorial-break-drafts/preview.html`.

The palette stays Letter Coral `#FF3962`, Printing Ink `#242325`, Soft Blush `#FFDDDD`, Editorial Crimson `#A32846` and Warm Paper `#FAF9F6`. Neutral gray and white are evaluation surfaces. Counterpoint uses true transparent R knockouts, so it inherits whichever plain background it is placed on. Light and dark artwork preserve identical geometry.
