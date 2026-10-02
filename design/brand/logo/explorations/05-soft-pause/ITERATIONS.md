# Soft Pause — iteration record

Each plate is a saved SVG and a PNG rendered from it. Measurements use a 100-unit em unless stated otherwise. The original and earlier candidates remain available under `originals/` and `iterations/`.

## 01 — Diagnose the saved design

**Question:** Where does the separation actually occur, and does the name survive reduction?

**Experiment:** `01-diagnosis.png`: saved full mono wordmark, actual saved r–e paths, native compact marks at 64 / 32 / 16px and a 390px mobile viewport with the saved wordmark at 200px. Also inspected the supplied board, pixel proof and all six original logo references.

**Comparison / outcome:** Starting benchmark. Large-name readability is good. Two straight cut faces and a short D-like terminal are visible. The 16px shoulder is much less convincing than the 64px mark. Dot recognition remains a hypothesis.

**Carry forward:** Lowercase Newsreader, single coral tip, untouched ordinary letters. Replace clipping with explicit native vector contours; retain this diagnosis as the benchmark.

## 02 — Refine the interruption

**Question:** Can the terminal look more like the end of the shoulder while keeping an attached arm on the stem?

**Experiment:** `02-interruption.png`: original, narrower vertical cut, curved oblique cut, earlier shoulder-led cut; same font and spacing, in one color, isolated and in the name.

**Comparison / outcome:** A reduces the hole but keeps the flat D back. B introduces tangent-following curved faces and includes a short shoulder section in the detached piece. C gives the terminal more arm, but leaves too little attached to the stem and makes the initial feel interrupted too early. B gives the most convincing balance beside e.

**Carry forward:** B provisionally: upper body exit x=29, lower x=27.8, nominal offset 2.65, 0.6-unit curve handles. Native exterior curves and serifs remain untouched.

## 03 — Find the typographic color

**Question:** Can the name be a little less dense while preserving the round counters and header presence?

**Experiment:** `03-font-color.png`: actual instances 580/20, 610/20, 620/14, 620/28 and 640/20 at matched r x-height, with native 160px and 200px words. `03b-font-decision.png` compares the carried 610/20 with a middle choice, 600/18, in mono and light.

**Comparison / outcome:** 580 is quieter but loses some assuredness; 640 fills in the paired t block. Opsz 28 sharpens the serifs and makes the thin parts more delicate. Opsz 14 adds width and a squatter text character. 600/18 makes a modest change: slightly less heavy stems, round e counters still open, enough density at 160–200px. The custom r remains consistent with the unmodified final r.

**Carry forward:** Newsreader 600 / opsz 18. No ordinary letter is redrawn.

## 04 — Space the whole name

**Question:** Does the modified opening disturb r–e, and is the double t too packed?

**Experiment:** `04-spacing.png`: inherited spacing, tighter complete sequence, and targeted optical rhythm. All adjacent relationships were inspected: r–e, e–d, d–space–l, l–e, e–t, t–t, t–e and e–r.

**Comparison / outcome:** Tightening everything makes the t crossbars cluster and narrows the two-word interval too far. Targeted rhythm reduces the inherited word gap by 1.4 units, tightens r–e by only 0.35, and gives e–t and t–t more air. The two words remain separate, with a more continuous name silhouette. The l–e and final e–r changes are small; no extra tracking is introduced.

**Carry forward:** Targeted optical deltas in `sources/spacing-study.json`, added to the supplied font's GPOS kerning. All positions are reproducible; no manual transforms are omitted from the source.

## 05 — Polish the letter drawing

**Question:** Are the two new faces convincing curves, and would a little more terminal shoulder help?

**Experiment:** `05-drawing.png`: carried 0.6-unit handles, 0.95-unit handles, and a slightly earlier cut with 0.75-unit handles. Isolated r, enlarged facing contours, and full words shown together. The Bézier tangents were checked at each subdivision and new face.

**Comparison / outcome:** Longer handles round the joins but begin to pinch the center of the slot. A modestly earlier cut (top 28.6, bottom 27.5) gives the tip more arm, and 0.75-unit handles soften the joins with less pinching. The attached shoulder still rises from the stem; the serif and native thick/thin transition remain intact. The full word keeps a quiet interruption.

**Carry forward:** Top 28.6 / bottom 27.5 / nominal gap 2.6 / handle 0.75. This is the best-so-far master. Only the two closure curves are newly drawn; all exterior r curves and ordinary glyph contours come from the actual font.

## 06 — Compact and 16px reduction

**Question:** Can the wordmark's exact initial work as an avatar, and what actually survives in sixteen pixels?

**Experiment:** `06-reduction.png` shows native 64/32/16px rasters plus the same 16px PNGs enlarged with nearest-neighbor sampling. Four candidates test weight, opsz, footprint and gap. `06b-small-decision.png` narrows an overly detached opening. `06c-proportions.png` corrects the cut for the font's wider shoulder and compares a milder weight-only adjustment. Square and circular placements are checked in all themes in the final compact proof.

**Comparison / outcome:** The standard initial works at 64 and 32px and remains a readable r at 16, but its slot collapses into antialiasing. 650/14 with unchanged cut coordinates makes a larger detached blob: changing the font requires repositioning the cut. Correcting that cut improves it. 640/18 keeps the established optical character and holds a closer terminal/shoulder relationship, with a stronger stem. Wider gaps make the tip feel too independent; a fully empty pixel column is not the goal.

**Carry forward:** Standard compact is the exact wordmark r, centered with uniform scale 2.04 in a 128-unit frame. Explicit small version: Newsreader 640/18, body exits 29.6 and 28.4, nominal gap 3.0, handles 0.75, scale 2.2. Use at 16–24px; standard resumes at 32px. At 16px the pause is a tonal/subpixel seam, not a reliably empty column; the r silhouette and local coral survive. No extra dot, stroke or background-colored cover is introduced.

## 07 — Real applications

**Question:** Does the refined name carry a header and fit beside the established website typography?

**Experiment:** `07-widths.png` tests 120/160/200/240/320px in three themes at native pixel widths. `07-contexts.png` and the full-size `contexts/` SVG/PNG files show 390px mobile headers, 1440px desktop masthead, dark shared article, square/circular avatars and a favicon-style 16px tab placement. Headlines use the supplied Newsreader; UI uses supplied Manrope.

**Comparison / outcome:** The full name remains legible at 120px, but the tiny terminal and interruption have little presence. At 160px the word and initial hold up; 200px gives the mobile header stronger, calm presence beside menu and search. The modest spacing changes avoid a central t block. Dark geometry is identical and looks coherent, though luminous coral is slightly more noticeable on ink. The compact initial matches the name's opening letter.

**Carry forward:** Proposed minimum full-wordmark width 160px, preferred mobile width 200px. Compact minimum 16px with its explicit small version. Simple flat backgrounds, the original palette and one coral terminal.

## 08 — Critique and stabilize

**Question:** Would a final gap change improve mono distinction without making the tip more independent?

**Experiment:** `08-final-critique.png` compares nominal gaps 2.35, 2.60 and 2.90 at native 160px mono / 200px light / 320px dark. The mono initial is a crop of that exact 160px PNG, enlarged ten times with nearest-neighbor sampling. Rechecked the r silhouette, terminal mass, complete spacing, header presence and compact relationship.

**Comparison / outcome:** 2.35 weakens the tiny mono seam. 2.90 adds separation but leaves less shoulder in the terminal and encourages a more independent dot reading. The carried 2.60 is the better balance. The small mark has already been corrected in pass 6. No further contour or spacing change improves the full name. A circular-clearance measurement does expose a placement issue with the small footprint, which becomes the next focused pass.

**Carry forward:** Stabilize the wordmark and square compact geometry. Keep the opening subtle; the publication name leads recognition. Reader feedback still needs to establish whether the localized terminal is perceived as part of r, and whether a lowercase masthead carries enough authority for the audience. These are not claimed as user-tested findings.

## 09 — Resolve circular clearance

**Question:** Does the enlarged small-size footprint remain safely inside a real circular avatar crop?

**Experiment:** `09-avatar-clearance.png` compares the square-frame placement in a circular crop with a centered 88% uniform inset, using native 16px PNGs and exact nearest-neighbor enlargements. Geometry sampling finds the original small silhouette reaching radius 64.403 in a 64-radius circle; it must not be used there without extra clearance.

**Comparison / outcome:** The uniform inset keeps the entire drawn initial within the circle. The letter and interruption do not change. The standard circle retains at least 11.9 units of radial clearance in the 128-unit frame; the small circle retains at least 7.3. Square avatars and favicon geometry keep their original optical footprint. Actual-size circular proofs are re-rendered in all themes and sizes.

**Carry forward:** Use the supplied circular avatar assets, or place the corresponding compact SVG at 88% centered within a circular frame. The final proposal stops here: remaining choices concern reader recognition, not an unresolved drawing defect.
