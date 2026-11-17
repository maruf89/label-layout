# CLAUDE.md

Context for Claude Code working in this repo. The full product spec is in `docs/SPEC.md`; read it before starting a new phase. The human-facing overview is `README.md`.

## What this is

Offline Tauri 2 desktop app that packs PDF labels onto sheets and exports a vector-preserving, verified PDF. Rust does all the real work; React is a thin UI.

## Commands

```bash
cargo test --workspace                 # all Rust tests (engine + PDF), no GUI deps needed
npm run typecheck                      # tsc --noEmit
npm run tauri dev                      # run the app
npm run tauri build                    # installer for the current OS
cd src-tauri && cargo check            # compile the Tauri shell (needs OS WebView libs)
cargo run --release -p app-core --bin labelctl -- pack out.pdf samples/product-a-60x40mm.pdf:30 samples/product-c-40x30mm.pdf:50
cargo run -p pdf-tools --example make_samples -- samples   # regenerate sample PDFs
```

Run `cargo test --workspace` and `npm run typecheck` before calling any change done.

## Layout

- `crates/layout-core` – geometry only. `model.rs` (types, serde camelCase), `maxrects.rs`, `shelf.rs` (both implement `Packer`), `optimizer.rs` (candidates, scoring, stats), `validate.rs`. Tests: `tests/engine.rs`.
- `crates/pdf-tools` – `geometry.rs` (page boxes, /Rotate, /UserUnit → mm), `compose.rs` (Form XObject export + `verify_export`), `testutil.rs` (generates vector test PDFs, with an optional orientation marker). Tests: `tests/pdf.rs`.
- `crates/app-core` – `inspect`, `optimize`, `export` used by both Tauri and the `labelctl` CLI.
- `src-tauri` – **separate cargo workspace** (its `Cargo.toml` has an empty `[workspace]`), so the core crates test without WebView libraries. Commands: `inspect_pdfs`, `read_pdf_bytes`, `optimize`, `export_pdf`.
- `src/` – `store.ts` (zustand, all app state), `lib/types.ts` (mirrors Rust JSON), `lib/api.ts` (invoke wrappers), `lib/thumbs.ts` (PDF.js), `components/*Tab.tsx`, `ExportDialog.tsx`.

## Invariants (do not break)

1. **Units are millimetres, f64,** top-left origin, y down, everywhere except inside `pdf-tools/compose.rs`, which converts to PDF points (bottom-left origin) at the last moment.
2. **Never scale a label.** Rotation only swaps w/h. A user size override centres and *clips* the artwork. The validator flags `size-changed`; `compose` refuses mismatched placements.
3. **Rotation is 90° clockwise** and must match in three places: `compose.rs` (`0 -1 1 0 x y+cw cm`), `PreviewTab.tsx` (`translate(x+w, y) rotate(90)`), and the expectations in `tests/pdf.rs::rendered_orientation_is_correct`. Change one, change all three.
4. **Every layout is validated** (`layout_core::validate`) before it leaves `optimize`, again in `app_core::export`, and the written file is checked by `pdf_tools::verify_export`. Never weaken or skip these. Never report "print-ready" without them passing.
5. **Optional fillers never open a page** and are placed only after all required labels.
6. **Artwork is copied byte-for-byte** into a Form XObject; no rasterisation in export. `verify_export` asserts this.
7. **`lib/types.ts` mirrors the Rust serde types.** When you add a field in Rust, add it in TS in the same change.
8. **Spacing is modelled by inflating each rect by the gap** on its right/bottom and the bin by the same amount (see `MaxRects::new`, `Shelves::new`). Anything that needs clearance (crop marks, bleed) should extend this mechanism, not add ad-hoc checks.

## Conventions

- Rust errors shown to users are plain sentences (they surface verbatim in the UI).
- Tauri commands stay thin and use `spawn_blocking`; logic goes in `app-core`.
- New engine behaviour gets a test in `tests/engine.rs` plus a `validate` call on the result. New PDF behaviour gets a test in `tests/pdf.rs`; prefer checking geometry from the written file over trusting the writer.
- Pinned on purpose: `lopdf = "0.36"` (newer majors change the API) and `pdfjs-dist = 4.10.38` (legacy build path used in `thumbs.ts`). Upgrade deliberately, with tests.

## Current state

Phase 1 is complete and tested (16 engine tests, 10 PDF tests). The Tauri shell compiles and the frontend builds, but **the GUI has not yet been run interactively.** First task in a new session: `npm run tauri dev`, drag in `samples/*.pdf`, set quantities, Optimize, check the preview, export, and fix whatever turns up (drag-drop events, dialog permissions in `src-tauri/capabilities/default.json`, thumbnail worker loading under the CSP in `tauri.conf.json`).

## Next work, in order (Phase 2 → 3)

1. **Cutting marks** (spec §4 "Cutting settings"). Add `CutSettings` to `Settings` (mode: none / separators / crop marks / full cut lines; thickness; colour; mark length; offset). Draw them in `compose.rs` as vector strokes on the page content after the labels, and in `PreviewTab.tsx`. Marks must not overlap artwork: crop marks need `offset + length` of clearance, so feed that into the gap (invariant 8). Extend `validate` so marks are checked too, and add tests that marks never intersect any placed label.
2. **Bleed.** Per-label or global bleed in mm: the cell grows by bleed on each side, the artwork is not clipped into the bleed, and cut marks sit on the trim line.
3. **Project files.** Save/load JSON (`*.labellayout`) containing labels (path, overrides, qty, rotate, required), settings, and the last layout. Option to copy source PDFs into a `<project>_files/` folder and store relative paths. Use `tauri-plugin-dialog` save/open and add `tauri-plugin-fs` or do file IO in a Rust command.
4. **Settings presets.** Named presets stored as JSON in the app config dir (`app.path().app_config_dir()`).
5. **Export extras.** Optional summary page (counts per label, per sheet) and optional PNG preview export.
6. **Fillers UX** (spec §6): "fill leftover space" toggle; per-label max extra quantity; "auto pick best fit" mode that lets the optimizer choose which fillers to use.
7. **Manual repositioning** in the preview (drag a label, snap, live validation with `validate`), then "re-optimize the rest".

## Gotchas

- `src-tauri` is not in the root workspace: run its cargo commands from inside `src-tauri/`.
- Linux needs `libwebkit2gtk-4.1-dev` and friends (see README) or the shell won't compile.
- The render test needs `pdftoppm`; it skips silently otherwise.
- The preview's artwork is a PDF.js raster thumbnail; positions and sizes come from the same `Placement` data the exporter uses.
