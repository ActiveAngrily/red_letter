# Pass 1 — saved Soft Pause

The saved SVGs were inspected, not reconstructed from the brief. Their monochrome, light and dark versions share geometry. Newsreader is instanced at 610 / opsz 20. The main artwork uses the original `r` twice behind rectangular clips at x=29.3 and x=32, in a 100-unit em. Its compact mark scales the same clipped initial by 2.12 into a 128-unit square. The saved 16px artwork changes the font to 700 / opsz 14 and the clips to x=28.5 and x=32.3.

**Observed in the vectors and rasters**

- Both separation faces are straight, vertical cuts. The surviving detached tip has a nearly vertical back and rounded front: a D-like fragment.
- The attached shoulder remains visible. The initial reads as `r` at large size. The cut removes 2.7 em-scaled units from that shoulder.
- The entire name is readable in monochrome at the inspected 200px mobile placement. The 64px and 32px compact versions retain a visible interruption. At 16px, the tip occupies only a few raster pixels and feels further removed from the thin shoulder.
- The native font's x-height and round e counters support a warm lowercase voice. The initial is not unusually dark relative to the other letters. The word space is legible; the double t forms a denser central block.
- The first e starts at x=39.75, so the terminal's right extreme overlaps the e's advance region, while the e's drawn left edge remains clear. Numeric advances alone do not describe this relationship.

**Hypotheses requiring comparison or reader feedback**

- The tip's short, rounded silhouette may be perceived as a dot or an accent. This is a visual concern, not a measured audience finding.
- A little more shoulder in the detached piece, curved facing edges and a slightly oblique opening may bind the two pieces more convincingly.
- A smaller optical size may keep the e counter open with modestly stronger stroke contrast at header widths.

**Refinement approach**

Keep the actual Newsreader stem, serifs and exterior shoulder curves. Split the shoulder into explicit closed contours, shape only the two new faces, and compare a narrower vertical opening, a curved oblique opening and an earlier shoulder cut in one color. Carry the best into actual font-instance, spacing and native-raster studies. The full name remains the primary judge.

No logo-design skill is installed in this session. Construction uses the existing FontTools outline workflow and Sharp rasterizer, with no new dependency or image generation.
