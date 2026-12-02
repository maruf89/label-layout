# Label Layout

An offline desktop app that arranges PDF product labels onto printable sheets, using as few sheets as possible, and exports a print-ready PDF with the original vector artwork intact.

Built with Tauri 2 (Rust) and React + TypeScript. No accounts, no cloud, no network access needed at runtime.

## Status

**Phase 1 (functional core) is complete.** The whole basic workflow works: import PDFs, enter quantities, set paper and spacing, optimize, preview, export a verified PDF.

| Area | State |
|---|---|
| PDF import, size detection (MediaBox / CropBox / TrimBox, `/Rotate`, `/UserUnit`) | Done, tested |
| Packing engine: MaxRects (5 heuristics) + shelf packer, rotation, margins, spacing, multi-page | Done, tested |
| Optional filler labels (never add sheets, never displace required labels) | Done, tested |
| Independent geometric validator (overlap, spacing, bounds, size, rotation) | Done, tested |
| Vector-preserving PDF export with post-write verification | Done, tested |
| Labels / Settings / Preview tabs, export dialog | Done, typechecks and builds; **not yet clicked through in a running window** |
| Cutting marks, bleed, presets, project files | Phase 2, not started |
| Manual repositioning | Phase 3, not started |
| Installers | Phase 4: config is in place, not yet built on each OS |

## 1. Set up your machine (one time)

You need **Rust**, **Node.js**, and your OS's native build tools.

### All platforms

1. **Rust (stable):** install from <https://rustup.rs>, then check with `cargo --version`.
2. **Node.js 20 or 22 (LTS):** from <https://nodejs.org>, then check with `node --version`.

### Windows 10/11

1. Install **Microsoft C++ Build Tools** from <https://visualstudio.microsoft.com/visual-cpp-build-tools/> and tick **"Desktop development with C++"**.
2. **WebView2** is already part of Windows 10 (recent updates) and 11. If the app window opens blank, install the Evergreen runtime from Microsoft.

### macOS

```bash
xcode-select --install
```

### Linux (Debian / Ubuntu)

```bash
sudo apt update
sudo apt install build-essential curl wget file libwebkit2gtk-4.1-dev \
  libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev libxdo-dev
```

Fedora, Arch and others: see <https://tauri.app/start/prerequisites/>.

### Optional

**Poppler** (`pdftoppm`) enables one extra test that renders an exported PDF and checks label orientation pixel by pixel. Without it that test skips itself.

- macOS: `brew install poppler`
- Ubuntu: `sudo apt install poppler-utils`
- Windows: `winget install oschwartz10612.Poppler` or skip it

## 2. Run it

From the project folder:

```bash
npm install            # first time only
npm run tauri dev      # opens the app with hot reload
```

The first Rust build takes a few minutes; later ones are fast.

Sample labels to drag into the app are in `samples/` (60×40, 80×50, 40×30, 100×70 mm, plus one stored with `/Rotate 90`).

## 3. Test it

```bash
cargo test --workspace     # engine + PDF tests (no GUI needed)
npm run typecheck          # frontend types
```

There is also a command-line tool that runs the exact same pipeline, handy for checking results without the GUI:

```bash
cargo run --release -p app-core --bin labelctl -- inspect samples/*.pdf
cargo run --release -p app-core --bin labelctl -- pack out.pdf \
  samples/product-a-60x40mm.pdf:30 samples/product-b-80x50mm.pdf:15 samples/product-c-40x30mm.pdf:50
```

That example job (the one from the spec) fits on 4 A4 sheets, which is the theoretical minimum for its total label area.

## 4. Build an installer

```bash
npm run tauri build
```

Output lands in `src-tauri/target/release/bundle/` (`.msi`/`.exe` on Windows, `.dmg`/`.app` on macOS, `.deb`/`.AppImage`/`.rpm` on Linux). Each OS builds its own installer; cross-compiling is not set up. Code signing is not configured yet, so macOS and Windows will show an "unidentified developer" warning.

## Architecture

```
crates/
  layout-core/   Pure geometry. Packing engine, scoring, validator. No PDF, no UI.
  pdf-tools/     Reads label PDFs, composes output PDFs, verifies them. Uses lopdf.
  app-core/      Glue used by both front ends; also the `labelctl` CLI.
src-tauri/       Thin Tauri shell: 4 commands that call app-core.
src/             React UI (Vite, Tailwind 4, zustand). PDF.js for thumbnails only.
samples/         Generated test labels.
```

Data flow: **UI** → Tauri command → **app-core** → **layout-core** (optimize) → back to the UI as JSON → user exports → **app-core** re-validates → **pdf-tools** composes → **pdf-tools** re-opens and verifies the file → report shown in the UI.

### How export keeps vectors

Each label's first page is copied into the output as a PDF *Form XObject* (the same mechanism Acrobat uses to place one PDF inside another). Its content stream is copied byte for byte; the page is only positioned with a transform matrix. Nothing is rasterised, and each label's artwork is stored once no matter how many copies are placed.

After writing, the exporter re-opens the file and independently checks: page count and size, the actual on-page rectangle of every label (by interpreting the content stream), that each label's artwork bytes match the source, and that no images were added. If any check fails, the file is deleted and the user sees the error.

### How the optimizer chooses

It runs many strategies in parallel (5 MaxRects heuristics and a shelf packer, each with 3 orderings, plus randomised orderings: 60 on Balanced, 600 on Thorough, 4-second cap) and picks the best by, in order:

1. fewest sheets
2. most optional fillers placed
3. cuttable with straight edge-to-edge cuts (if "prefer practical cutting" is on)
4. identical labels kept together (if "keep together" is on)
5. fewest rotations
6. largest leftover free block on the last sheet

Every returned layout passes the validator; a failure is reported as an internal error instead of being shown or exported.

## Known limitations

- One label per PDF: only page 1 is used (a warning appears for multi-page files).
- Encrypted PDFs open only if they have no user password.
- Overriding a label's size centres and **crops** the artwork to the new size; it never scales.
- The preview draws labels from PDF.js thumbnails at their exact exported positions and sizes; the artwork in the preview is a raster image, the exported PDF is not.
- No cutting marks, bleed, presets or saved projects yet (Phase 2).

## Web version

The same app in a browser, for your own server: `cp .env.example .env`, set a password,
`docker compose up -d --build`. See [deploy/README.md](deploy/README.md) for HTTPS and security.
