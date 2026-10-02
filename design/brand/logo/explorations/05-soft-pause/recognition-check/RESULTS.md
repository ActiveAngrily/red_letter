# Soft Pause — matched monochrome check

Status: designer inspection and export validation. The reader exercise is prepared; no audience results are claimed. The user approved the refined direction on 2 October 2026, with reader feedback and integration deferred. See ../APPROVAL.md.

The control uses the actual Newsreader 600 / optical size 18 font instance, restoring only the first r's native shoulder. Every ordinary letter outline, glyph position, word interval, canvas and scale matches the saved recommendation. Compact controls use the same standard or 640/18 small instance and the same frame placement. Monochrome avoids using coral to identify the tip.

The native-size proof tests the name at 160px and 200px, with 120px as a stress case, then compares the two at 200px inside matching 390px mobile headers. It also shows compact marks at 64px, 32px and 16px, plus exact nearest-neighbor enlargements of the 16px rasters.

**Recommendation: retain the refined pause.** In my inspection, the intact r's continuous shoulder is slightly smoother, while the two curved faces give Soft Pause a quiet interruption without disturbing the sequence of letters. The stem and retained shoulder carry the initial; the terminal stays close to the shoulder rather than occupying the interval before e.

| Specimen | Observation | Decision |
|---|---|---|
| 160px full name, mono | The name reads clearly in this inspection. The opening is approximately 1.07px horizontally, so the signature is restrained. | Retain as proposed minimum. |
| 200px full name, mono | The opening is approximately 1.34px. Its relationship to the shoulder is easier to see. In the 390px header the name has sufficient presence beside the controls. | Keep as preferred mobile width. |
| 120px full name, mono | The opening is approximately 0.80px; antialiasing weakens the pause. The intact control and custom initial look increasingly alike. | Keep below recommended minimum. |
| 64px / 32px compact | The exact wordmark initial remains readable as r in my inspection. At 64px the detached piece is conspicuous; its interpretation needs fresh readers. | Keep the derived standard artwork. |
| 16px compact | Both specimens hold a readable r silhouette in this inspection. The custom opening is a subtle seam in the exact nearest-neighbor enlargement, with little distinction at native size. | Keep the existing 640/18 reduction. Do not enlarge the separation for novelty. |

Pixel widths above are nominal horizontal construction measurements, not claims of an entirely blank raster column. On a high-density screen, the SVG renders with more device pixels; the supplied 1× PNGs are a stricter reduction check.

`checks.json` verifies matching canvas, glyph geometry and positions, unchanged earlier proposal files, exact agreement with delivered native recommendation PNGs, and exact nearest-neighbor enlargement. These checks do not measure human recognition. Browser inspection at a 390px viewport confirmed native 160px and 200px image widths, an intentionally scrollable comparison proof, no page-level horizontal overflow, timed hiding before the response fields, the look-again step, and the untimed control option.

The remaining question is whether a fresh reader spontaneously sees the separated piece as the end of r, or as punctuation or an added decoration. The two-second exercise asks for the name and unprompted observations before mentioning an unfinished or added detail. No audience test has occurred and no logo approval is inferred.

The check is separate from the polished proposal; no production or recommended logo asset is replaced. To rebuild from the project, run `python3 design/brand/logo/explorations/05-soft-pause/recognition-check/build.py`. The downloaded check can be viewed without rebuilding; rebuilding uses the lettering source and fonts in the full refinement package.
