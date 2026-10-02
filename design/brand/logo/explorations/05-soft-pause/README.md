# Red Letter — Soft Pause refinement

Open **preview.html** for the complete review. Start with **proposal.png**, then **iteration-contact-sheet.png** and the native PNGs under **previews/**. All work is separate from production branding and previous explorations. **Approved by the user on 2 October 2026.** Reader feedback and production integration are deferred. See [the approval record](APPROVAL.md); earlier boards retain their pre-approval labels.

The recommendation uses actual supplied **Newsreader 600 / optical size 18**, lowercase `red letter`. Two gently curved, oblique faces interrupt the first r's shoulder. The detached part retains a short shoulder section, helping it belong to the letter. Its outer contour, stem and serifs remain native Newsreader. Ordinary letters remain unchanged. Manrope supports the presentation and interface examples.

Compared with the saved Soft Pause, this replaces the blunt vertical crop with drawn curves, reduces the typographic density modestly, gives the double t more air and shortens the word interval. The selected opening balances an attached shoulder with a terminal that still has enough arm. Wider or earlier cuts give the terminal more independence; narrower cuts weaken the monochrome seam. The lowercase voice, confident weight, warmth, rounded forms and one decisive coral accent carry forward from the original references.

One close alternative, **Upright Pause**, uses the same font and optical spacing with a more upright opening. It is included under **alternatives/** for discussion.

## Artwork

- **wordmark-{mono,light,dark}.svg** — outlined, transparent, self-contained wordmarks.
- **compact-{mono,light,dark}.svg** — exact wordmark initial, centered in a 128-unit square.
- **compact-16-{mono,light,dark}.svg** — explicit optical reduction, Newsreader 640/18. Slightly stronger weight, larger footprint, repositioned cut and modestly wider gap. Use below 32px; standard resumes at 32px.
- **contexts/avatar-{square,circle}[-16]-{theme}.svg** — supplied avatar placements. Circle uses an 88% centered inset for clearance. The letter itself is unchanged.
- **previews/** — native 64/32/16px PNGs in every theme, square and circular avatars, exact nearest-neighbor enlargements, wordmarks at 120/160/200/240/320px, transparent previews and a final pixel proof.
- **contexts/** — full-size SVG/PNG mobile headers, desktop masthead, shared-article card and 16px favicon-style tab example.
- **wordmark-editable.svg**, **compact-editable.svg**, **compact-16-editable.svg** — editable r nodes; embedded actual font instance and live ordinary letters in the wordmark. Install the included static TTF if an editor ignores embedded SVG fonts.
- **fonts/** — supplied Newsreader and Manrope with their original OFL licenses, plus actual static 600/18 and 640/18 Newsreader instances under the same license.
- **ITERATIONS.md**, **iterations/** — question, experiment, comparison, outcome and carry-forward decision for all nine passes; useful candidates retained.
- **USAGE.md**, **usage-sheet.svg/png** — palette, clear space, minimum size and optical transition.
- **sources/master.json** — editable construction parameters, font hashes, glyph positions and native r contours.
- **verification.json** — export checks and preservation verification.
- **soft-pause-refinement.zip** — complete reviewable package, including this local presentation.

At 16px, the r remains readable, but the opening becomes a tonal/subpixel seam. Its coral terminal is intentionally restrained; a completely empty pixel column is not promised. The proposed minimum wordmark width is 160px, with 200px preferred in a 390px mobile header. The 120px name is legible, but its custom detail is fragile.

Reader feedback should still test whether the detached piece is read as part of r at first glance, especially in compact monochrome use, and whether the lowercase masthead feels sufficiently assured to the intended audience. No recognition study has been performed or implied.

## Source and checks

The native FontTools workflow is adapted from the project's existing `logos/exploration-02/draw.py`; Sharp renders PNGs from the saved SVG files. No new dependency, raster logo generation or production change is introduced. The original geometry is archived under **originals/**, with comparison canvases cropped without changing paths.

Rebuild inside the project, using its existing Python FontTools/Pillow and Node Sharp installations:

```sh
python3 design/brand/logo/explorations/05-soft-pause/sources/refine.py
python3 design/brand/logo/explorations/05-soft-pause/sources/refine.py --check
```

The check verifies outlined assets without masks or clips, identical theme geometry, exact compact derivation, face tangency, native dimensions, exact nearest-neighbor enlargements, local links and hashes of 307 preserved prior assets. Saved PNGs are always rendered from the delivered vector artwork. The browser presentation works without rebuilding or network access.
