# Soft Pause — proposed usage

| Color | Value | Role |
|---|---|---|
| Letter Coral | #FF3962 | First r terminal |
| Printing Ink | #242325 | Light lettering / dark background |
| Soft Blush | #FFDDDD | Dark lettering |
| Editorial Crimson | #A32846 | Supporting presentation / interface accents |
| Warm Paper | #FAF9F6 | Light background |

**Clear space:** at least half the lowercase r x-height on every side of the drawn wordmark. This is 22.118 units at a 100-unit em, approximately 5.7% of the wordmark width. At a 200px width it is about 11px. The SVG canvas is tight; add this space in placement.

**Full name:** proposed minimum width 160px. Use 200px for a 390px mobile header, 240px for the shared article example and 320px for the desktop masthead. At 120px the name remains readable, but the tiny pause is fragile. Keep the two words and their supplied spacing.

**Compact:** minimum 16px. At 32px and above use the standard compact, which contains the wordmark's exact r contours. Below 32px use the explicit 640/18 small-size SVG. Its stroke is slightly stronger, footprint larger, cut repositioned with the heavier shoulder and nominal gap 3.0 rather than 2.6. It remains the same two-piece r idea. At 16px, antialiasing reduces the opening to a subtle seam; do not recreate it with an oversized dot or a background-colored stripe.

**Avatar:** use the supplied square or circular placement. Circular crops use a centered 88% inset of the corresponding compact frame. This retains the same letter and avoids clipping its upper corners. Leave the supplied internal space intact.

**Themes:** light uses Printing Ink and coral on Warm Paper. Dark uses Soft Blush and coral on Printing Ink. Mono uses one solid fill for both pieces. Geometry remains identical within each design across themes. Scale uniformly. The coral accent is confined to the initial's actual terminal.

**Status:** approved by the user on 2 October 2026. Reader feedback and production integration are deferred. See [APPROVAL.md](APPROVAL.md).
