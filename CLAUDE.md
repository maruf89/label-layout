# CLAUDE.md

Context for Claude Code working in this repo. The full product spec is in `docs/SPEC.md`; read it before starting a new phase. The human-facing overview is `README.md`.

## What this is

Offline Tauri 2 desktop app that packs PDF labels onto sheets and exports a vector-preserving, verified PDF. Rust does all the real work; React is a thin UI.

## Commands

```bash
cargo test --workspace                 # all Rust tests (engine + PDF), no GUI deps needed
npm run typecheck                      # tsc --noEmit
npm test                               # vitest: store, listeners, dialogs (src/**/*.test.ts[x])
npm run tauri dev                      # run the app
npm run tauri build                    # installer for the current OS
npm run build:web                      # screens for the web version (then: cargo run -p web-server, needs LABEL_PASSWORD)
docker compose up -d --build           # web version in a container, see deploy/README.md
cd src-tauri && cargo check            # compile the Tauri shell (needs OS WebView libs)
cargo run --release -p app-core --bin labelctl -- pack out.pdf samples/product-a-60x40mm.pdf:30 samples/product-c-40x30mm.pdf:50
cargo run -p pdf-tools --example make_samples -- samples   # regenerate sample PDFs
```

Run `cargo test --workspace`, `npm test` and `npm run typecheck` before calling any change done. **Every bug fix gets a regression test that fails without the fix, added before committing.** Register async Tauri listeners only through `lib/subscribe.ts` (a plain `.then(un => ...)` cleanup leaks under React StrictMode and doubles every event).

## Layout

- `crates/layout-core` – geometry only. `model.rs` (types, serde camelCase), `maxrects.rs`, `shelf.rs` (both implement `Packer`), `optimizer.rs` (candidates, scoring, stats), `template.rs` (label-size recommender), `validate.rs`. Tests: `tests/engine.rs`.
- `crates/pdf-tools` – `geometry.rs` (page boxes, /Rotate, /UserUnit → mm), `compose.rs` (Form XObject export + `verify_export`), `testutil.rs` (generates vector test PDFs, with an optional orientation marker). Tests: `tests/pdf.rs`.
- `crates/app-core` – `inspect`, `optimize`, `export` used by both Tauri and the `labelctl` CLI; `project.rs`, `presets.rs`, and `library.rs` (label library in the app data dir: `library.json` + a private PDF copy per entry in `files/`).
- `src-tauri` – **separate cargo workspace** (its `Cargo.toml` has an empty `[workspace]`), so the core crates test without WebView libraries. Commands: `inspect_pdfs`, `read_pdf_bytes`, `optimize`, `export_pdf`.
- `crates/app-core/src/job.rs` – a job as another program describes it (artwork id + SKU + variables) and `preview_label`. `pdf-tools/layers.rs` holds the layer vocabulary (see `docs/PLUGIN.md`): constants (`visible`/`hidden`) are fixed, which other layers are variables is chosen **per artwork** (`LibraryEntry.variable_layers`, defaulted from the plugin-wide `library::settings`), the rest are products/SKUs. A label carries `variable_layers` so compose can hide unfilled variables.
- `crates/web-server` – the web version (axum), two sides on two ports: `public.rs` (screens + browser calls, session by one-time link or password, relative-address friendly so it can be mounted at any path) and `private.rs` (`/v1` backend API behind a key, own port, never proxied); `state.rs` shared; `commands.rs` the same commands as `src-tauri`. `plugin/` holds the single-file client (`client.mjs`) and page helper (`embed.js`) a host copies; `docs/PLUGIN.md` is the contract.  **Add every new command to both shells**, and confine every client path with `commands::within`. `src/web/` replaces the Tauri JS APIs when built with `--mode web` (`vite.config.ts`).
- `src/` – `store.ts` (zustand, all app state incl. library and undo/redo history), `lib/types.ts` (mirrors Rust JSON), `lib/api.ts` (invoke wrappers), `lib/thumbs.ts` (PDF.js), `lib/templateSvg.ts` (SVG label template + sheet layout), `lib/settings.ts` (defaults), `lib/whitespace.ts` (white-space helpers, mirrors the Rust overhang maths; artwork-edge detection), `components/*Tab.tsx` (Labels, Library, Settings, Preview), `LibraryPicker.tsx`, `WhitespaceEditor.tsx`, `ExportDialog.tsx`.

## Invariants (do not break)

1. **Units are millimetres, f64,** top-left origin, y down, everywhere except inside `pdf-tools/compose.rs`, which converts to PDF points (bottom-left origin) at the last moment.
2. **Never scale a label.** Rotation only swaps w/h. A user size override centres and *clips* the artwork. The validator flags `size-changed`; `compose` refuses mismatched placements.
3. **Rotation is 90° clockwise** and must match in three places: `compose.rs` (`0 -1 1 0 x y+cw cm`), `PreviewTab.tsx` (`translate(x+w, y) rotate(90)`), and the expectations in `tests/pdf.rs::rendered_orientation_is_correct`. Change one, change all three.
4. **Every layout is validated** (`layout_core::validate`) before it leaves `optimize`, again in `app_core::export`, and the written file is checked by `pdf_tools::verify_export`. Never weaken or skip these. Never report "print-ready" without them passing.
5. **Optional fillers never open a page** and are placed only after all required labels.
6. **Artwork is copied byte-for-byte** into a Form XObject; no rasterisation in the PDF export (the optional 300 dpi JPGs are rendered from the finished PDF, `lib/jpg.ts`). `verify_export` asserts this. Two exceptions: hidden layers have their painting removed (`layers::strip_hidden`, because older macOS ignores layer visibility), and `pdf-tools/layers.rs`: for text layers named in `ComposeLabel.texts` (e.g. `batch-date`, `batch-ref`) only the show-text operators are replaced, using the sample text's font (which must already contain every character). With `ComposeLabel.layer` set, only that product layer, `visible` and the text layers are switched on; the output's `/OCProperties` still carries visibility.
7. **`lib/types.ts` mirrors the Rust serde types.** When you add a field in Rust, add it in TS in the same change.
8. **Spacing is modelled by inflating each rect by the gap** on its right/bottom and the bin by the same amount (see `MaxRects::new`, `Shelves::new`). Anything that needs clearance (crop marks, bleed) should extend this mechanism, not add ad-hoc checks.
9. **Label white space may overlap the paper margin, and nothing else may.** `LabelSpec.whitespace` (label orientation, mm) lets a trim edge reach past `Settings::usable()` by `min(whitespace side, Settings::overhang_limit())`; the limit keeps bleed, crop marks and full-cut-line edges on the paper. It is applied in three places that must agree: `MaxRects::insert` (bin grown by the limit, per-label bounds; `Shelves` ignores it, and a required label that only fits through it makes that candidate `failed`), `validate` (`out-of-bounds`), and the TS mirror in `lib/whitespace.ts` (preview snapping). Label outlines (`cuts::outlines`, mirrored by `outlineSegments` in `lib/whitespace.ts`) are clipped to `Sheet::usable()` so no ink lands in the paper margin. With `cut.hideInMargins`, `cuts::marks` clips every mark the same way and `compose` wraps each sheet in a clip to `Sheet::usable()` (`ComposeInput.clip_mm`, checked by `verify_export`), which also hides lines inside the label artwork; the preview and PNG clip the same box. The preview fetches marks for the current settings (`checkLayout`), not the ones saved at Optimize. Rotation maps sides with `Margins::rotated_cw` (left to top, top to right, right to bottom, bottom to left).

## Conventions

- Rust errors shown to users are plain sentences (they surface verbatim in the UI).
- Tauri commands stay thin and use `spawn_blocking`; logic goes in `app-core`.
- New engine behaviour gets a test in `tests/engine.rs` plus a `validate` call on the result. New PDF behaviour gets a test in `tests/pdf.rs`; prefer checking geometry from the written file over trusting the writer.
- Pinned on purpose: `lopdf = "0.36"` (newer majors change the API) and `pdfjs-dist = 4.10.38` (legacy build path used in `thumbs.ts`). Upgrade deliberately, with tests.

## Current state

Phase 1 and rounds 2 and 3 (through Phase 3, plus the label library) are implemented and tested (counts below). The app compiles and launches under `npm run tauri dev`, but **the GUI has not been exercised by hand** (nobody has clicked through drag-drop, dialogs, drag-to-move, PNG export). First task in a new session: do that and fix whatever turns up.

Round 2 added:
- `layout-core/cuts.rs`: marks (separators, crop marks, full lines via guillotine decomposition, fallback to separators with a warning). `Settings::{cut_clearance, gap_x, gap_y, usable}` carry the clearance for bleed and marks (invariant 8). `validate` checks `mark-overlap` / `mark-off-sheet`.
- Bleed is global (`Settings.bleed`): it only widens gaps and margins. Placements stay *trim* rectangles; `compose` grows the Form XObject BBox by the bleed (artwork past the trim line is kept) and `verify_export` expects that.
- Fillers: `LabelSpec.max_extra` (extra copies of required labels), `Settings.fill_leftover`, `Settings.auto_fill` (best-fit by filler area vs list order).
- Manual edits: `optimize_with_pins` / `analyze`; Tauri commands `reoptimize`, `check_layout`. Pins need `Packer::reserve`, so only MaxRects is used when pins exist.
- `app-core/project.rs` (`*.labellayout`, optional `<name>_files/` copy, relative paths) and `presets.rs` (JSON files in the app config dir).
- Export: optional summary page (`ComposeInput.summary`, last page, not a sheet) and optional PNG proofs rendered in the frontend (`lib/png.ts`, `write_png` command).

Round 3 added:
- Label white space (`LabelSpec.whitespace`, invariant 9): typed, dragged on a thumbnail, or detected from the artwork (`detectWhitespace`, rounds down and refuses PDFs whose thumbnail shape does not match the detected size). Edited in `WhitespaceEditor` from the Labels tab or the Library.
- Library (`app-core/library.rs`, Tauri `library_*` commands, Library tab, `LibraryPicker`): private PDF copies, tags (case-insensitive, bulk add/remove), per-entry defaults (quantity, required/filler, rotation, size override, white space, notes). Job labels are copies of the entry's details (`Label.libraryId` only links them; "Update library" writes back). Edits are debounced (500 ms) before they hit disk.
- Preview: Cmd/Ctrl+Z undo, Shift+Cmd/Ctrl+Z (or Ctrl+Y) redo (`store.past/future`, 100 steps, arrow-key nudges coalesce, reset on Optimize/open/new; Re-optimize the rest is undoable), and Shift while dragging locks to the dominant axis (latches after 6 screen px, released with Shift).

Frontend tests (vitest, jsdom): import de-duplication, listener cleanup, white-space dialog cancel/apply, white-space maths.

- Template maker (`layout-core/template.rs`, Tauri `recommend_templates` / `write_svg`, Template tab): given min/max label width and height plus a blank border (and an optional locked width/height `ratio`, which couples the axes: `ratio_candidates`), enumerates cols x rows grids per orientation, sizes rounded down to 0.1 mm, outer labels reaching into the margins by `Settings::overhang` (grid centred when no reach is needed), and **validates every option with `validate`** before offering it. `plainBestCount` is the same search without white space, for the comparison line. SVGs are real size (`mm` width/height + mm viewBox) with layers `artwork`, `whitespace` (shaded zone + dashed border), `bleed`, `trim`.

Tests: 16 engine + 25 round-2 layout-core, 15 PDF, 7 + 7 app-core (library has its own file).

Remaining ideas: dragging labels between sheets, a per-label bleed override, white-space overlap for the shelf packer, Windows/Linux checks (Phase 4).

## Gotchas

- `src-tauri` is not in the root workspace: run its cargo commands from inside `src-tauri/`.
- Linux needs `libwebkit2gtk-4.1-dev` and friends (see README) or the shell won't compile.
- The render tests (`rendered_orientation_is_correct`, `marks_render_where_planned_and_not_over_the_artwork`) need `pdftoppm` (`brew install poppler`); they skip silently otherwise, so without it pixel-level checks are NOT running.
- The preview's artwork is a PDF.js raster thumbnail; positions and sizes come from the same `Placement` data the exporter uses.
