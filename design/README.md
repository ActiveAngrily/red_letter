# Red Letter design

`frontend-redesign` is a design-only branch. No website framework has been chosen or initialized. This folder holds the brand foundation for designing Red Letter from scratch. [Open the visual index](index.html), then start with the [approved Soft Pause logo](brand/logo/approved/soft-pause/README.md).

```text
design/
├── brand/
│   ├── fonts/                         Supplied fonts, static instances and licenses
│   ├── logo/
│   │   ├── approved/soft-pause/        Selected identity and ready-to-use exports
│   │   ├── explorations/01–05/        Original concepts through nine refinement passes
│   │   ├── references/legacy-identity/ Original website logo references
│   │   └── HISTORY.md                 Decisions, status and links to every round
│   ├── PALETTE.md
│   └── TYPOGRAPHY.md
├── index.html                         Browsable entry point
├── migration.json                     Old paths, new paths and preservation hashes
└── verify.py                          Archive, approved asset and link checks
```

The approved folder is the source for future integration. Numbered explorations retain their original filenames, presentations, comparison sheets, notes, source tools and downloadable packages so the design trail remains reviewable. Their earlier proposal labels describe their status at the time; [the approval record](brand/logo/approved/soft-pause/APPROVAL.md) records the final decision on 2 October 2026.

The logo artwork was relocated without changing its vectors, rasters or fonts. Active tool paths and presentation font links were adjusted for this structure. `migration.json` records those changes; the original pre-migration preservation manifest is retained in the Soft Pause source folder.

Run `python3 -B design/verify.py` from the repository root. The saved presentations work without rebuilding or installing dependencies. Rebuilding historical artwork requires the original tooling: Python FontTools/Pillow and Node Sharp.
