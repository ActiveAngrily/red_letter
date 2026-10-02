# Red Letter — five logo directions

Exploratory concepts based on the supplied design brief. No direction, wordmark treatment, symbol, or logo weight has been selected. Newsreader and Manrope remain the website typography context.

Open `preview.html` for the neutral comparison sheet, expandable concept presentations, design reasoning, and vector downloads. `comparison.png` gives the five directions equal presentation areas in monochrome, light, and dark themes.

## Concepts

| Direction | Emphasis | Strongest quality | Further consideration |
| --- | --- | --- | --- |
| 01 Editorial Break | Name-led editorial masthead | A custom open joint in the serif R becomes the compact signature | The identifying cut becomes subtle at 16px; the serif category needs a distinctive, consistent application |
| 02 Signal Merge | Gathering coverage into a useful view | A bold three-to-one silhouette is recognizable in one color | It can suggest an arrow or routing symbol when seen without the name |
| 03 Insertion | Adding useful editorial context | A low insertion caret returns into a broad horizontal endpoint | Its isolated form can suggest a roof; keep the wide proportions and use it beside explanatory additions |
| 04 Open R | A contemporary letterform identity | A substantial open R remains clear at small sizes | Single-initial ownership depends on repeated association with Red Letter |
| 05 Shared Ground | Room for different perspectives | Two opposing forms create a generous shared reading space | The rotational structure can suggest refresh or exchange |

## Qualitative assessment

These are design judgments from viewing the generated artwork and context previews. Recognition and audience preference have not been measured with readers, and external uniqueness has not been established.

| Criterion | Assessment across the exploration |
| --- | --- |
| Recognition | 01 carries its signature in the initial; 02 uses convergence; 03 uses a returning insertion gesture; 04 uses an open R; 05 uses opposing curves. The associations are hypotheses to discuss. |
| Readability | The full name is legible in the rendered masthead and article-card examples. 01 prioritizes the name most strongly; the companion symbols occupy more visual weight in 02–05. |
| Relevance | 01 and 03 connect directly to publishing. 02 connects to gathering and synthesis. 04 gives the name a compact initial. 05 explores space for perspectives. None guarantees accuracy, neutrality, or human oversight. |
| Distinctiveness | Each direction has its own construction and emphasis. Their category associations remain visible and are recorded in the concept notes. |
| Editorial fit | Actual Newsreader and Manrope glyphs are used throughout the logos and sample contexts. Serif and sans wordmarks deliberately explore different editorial/product balances. |
| Scalability | Broad geometric marks remain recognizable in the displayed 32px and 16px examples. The finer identifying break of 01 is less apparent at the smallest size. The wide silhouette of 03 has less vertical presence in a square avatar. |
| Consistency | Each direction retains its geometry in monochrome, light, dark, and reduced applications. 01's compact mark is the custom initial from the masthead; 02–05 reuse their companion symbol. |

## Files

For each number `01`–`05`:

- `NN-light.svg`, `NN-dark.svg`, `NN-mono.svg`: transparent primary logos with outlined glyphs; no installed font is needed to render them.
- `NN-icon-light.svg`, `NN-icon-dark.svg`, `NN-icon-mono.svg`: square compact versions.
- `NN-editable.svg`: lettering source with the real static font instances embedded. Custom symbol and letter modifications remain vector paths.
- `NN-board.svg` and `NN-board.png`: one color, light/dark applications, a light mobile masthead, a dark shared article card, and compact examples.
- `NN-notes.json`: design premise, typography, detail, strengths, and unresolved risks.
- `NN-master.svg` and `NN-icon.svg`: construction sources for the optional build script. The master source text uses the included font files.

The article text is illustrative presentation copy. These assets have not been integrated into the production website.

## Fonts and rebuilding

The package includes Newsreader, Manrope, and their SIL Open Font License files under `logos/fonts/`. Their use in the concepts does not finalize logo typography or weights.

The optional build script uses Python's fontTools and the project's existing Sharp dependency. From the project root, `python3 logos/exploration-02/build.py` rebuilds the outlined artwork, font-embedded lettering sources, comparison sheet, presentation PNGs, and preview. The previews and SVGs can be opened without running the build script.
