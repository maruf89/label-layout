# MASTER BUILD PROMPT: Offline PDF Label Layout Optimizer

## 1. Your role

Act as a senior full-stack software engineer, desktop application architect and computational geometry specialist.

Your task is to design and build a polished, cross-platform desktop application that automatically arranges PDF product labels onto printable sheets, maximizing paper usage while maintaining practical cutting layouts and preserving original PDF quality.

The application should be reliable, lightweight, intuitive and completely usable offline.

Do not merely create a UI mockup. Build a functional application with a working PDF processing pipeline, optimization engine, visual preview and PDF export.

Work incrementally, test your implementation and make sensible technical decisions independently. Do not stop at architectural recommendations.

## 2. Product vision

The application allows users to:

1. Import multiple individual PDF label files.
2. Automatically detect each label's physical dimensions.
3. Specify how many copies of each label are required.
4. Choose paper dimensions and printing settings.
5. Automatically calculate the most efficient arrangement of all labels.
6. Rotate labels when beneficial.
7. Distribute labels across multiple pages when necessary.
8. Preview the resulting layouts.
9. Optionally fill unused space with additional labels.
10. Export a print-ready multipage PDF.

The primary objective is to eliminate the tedious manual work of arranging differently sized product labels onto sheets of paper.

The application must be designed for Windows, macOS and Linux.

## 3. Technology architecture

Preferred stack:

- Desktop framework: Tauri.
- Frontend: React + TypeScript.
- Styling: Tailwind CSS or an equivalent maintainable styling system.
- Backend: Rust.
- PDF inspection: PDFium or another reliable PDF library.
- PDF composition: A library capable of embedding original PDF pages without rasterizing them.
- Optimization engine: Rust implementation of rectangle packing algorithms.
- Local persistence: SQLite or local JSON project files.

You may adjust individual technologies if you identify a more reliable solution, but maintain these principles:

- Fully offline operation.
- No mandatory cloud services.
- No external API dependencies.
- No user accounts.
- No subscription infrastructure.
- Original PDFs remain locally stored.
- PDF vector quality must be preserved.

Keep the optimization engine independent of the UI.

## 4. Main application interface

Create a clean, modern, minimalist desktop interface.

Use three primary workspace tabs:

### TAB A: Labels

This is the main working area.

Features:

- Drag-and-drop PDF importing.
- Multi-file selection.
- PDF thumbnail previews.
- Automatic physical dimension detection.
- Display dimensions in millimetres.
- Quantity input for each label.
- Ability to remove labels.
- Ability to replace an uploaded PDF.
- Ability to override detected dimensions.
- Ability to lock or unlock label rotation.
- Ability to designate labels as required or optional fillers.

Each imported PDF represents ONE individual label.

Do not assume that the PDF is A4 or that all labels have identical dimensions.

Read the actual PDF page dimensions and account for PDF page rotation and page boundaries.

Display a warning when the source PDF contains multiple pages, since the initial application is designed around one label per PDF.

Example:

| Label | Dimensions | Quantity | Rotate |
|---|---|---:|---|
| Product A | 60 × 40 mm | 30 | Yes |
| Product B | 80 × 50 mm | 15 | Yes |
| Product C | 40 × 30 mm | 50 | Yes |

### TAB B: Settings

Organize settings into logical sections.

PAPER SETTINGS

- Paper format presets: A4, A3, A5, Letter, Legal.
- Custom paper width and height.
- Portrait and landscape.
- Configurable top, bottom, left and right margins.
- Separate printer non-printable margins.
- Option to account for printer-specific printable area.

SPACING SETTINGS

- Horizontal spacing.
- Vertical spacing.
- Minimum distance between labels.
- Optional bleed settings.

CUTTING SETTINGS

Provide selectable options:

1. No cutting lines.
2. Thin separator lines between labels.
3. Individual crop marks.
4. Full cut lines.
5. Custom line thickness.
6. Custom line colour.
7. Adjustable crop mark length and offset.

Cutting marks must not overlap the label artwork.

OPTIMIZATION SETTINGS

- Allow 90-degree rotation.
- Prefer fewer pages.
- Prefer higher paper utilization.
- Prefer practical cutting arrangements.
- Prefer grouping identical labels together.
- Allow mixed label types on the same page.
- Allow multiple optimization strategies.

Provide a button to restore defaults.

Provide the ability to save and load settings presets.

### TAB C: Preview

This is one of the most important parts of the application.

Display a realistic visual preview of every generated page.

Requirements:

- Show the actual paper dimensions and orientation.
- Display every label in its correct position.
- Display cutting guides.
- Show labels at the correct relative proportions.
- Allow switching between pages.
- Allow zooming and panning.
- Allow fitting the page to the available screen.
- Visually distinguish different label types if useful.

Above or beside the preview, display:

- Total number of pages.
- Total labels required.
- Total labels placed.
- Number of each label type per page.
- Paper utilization percentage.
- Remaining unused area.
- Rotation information.

The preview must represent the actual exported PDF, not an approximate illustration.

## 5. Optimization engine

This is the core functionality and deserves particular attention.

Implement a two-dimensional rectangle packing engine.

Investigate and implement MaxRects as the primary algorithm, with multiple placement heuristics.

Possible strategies include:

- Best Short Side Fit.
- Best Long Side Fit.
- Best Area Fit.
- Bottom Left.
- Contact Point.

Run several strategies and compare the resulting layouts.

The engine must support:

- Different label dimensions.
- Different quantities.
- 90-degree rotation.
- Margins.
- Horizontal and vertical spacing.
- Multiple pages.
- Different paper dimensions.
- Optional labels.

Each label must be treated as a separate rectangle.

All calculations should use millimetres internally, with sufficient precision to avoid cumulative rounding errors.

### Optimization priorities

Use a balanced scoring strategy:

1. Minimize the number of sheets.
2. Maximize usable paper area.
3. Minimize unnecessary gaps.
4. Prefer practical cutting layouts.
5. Avoid unnecessary rotations.
6. Prefer keeping identical labels together when this does not significantly compromise efficiency.

Do not simply maximize area utilization if doing so creates impractical cutting arrangements.

Provide a configurable optimization effort level:

- Fast.
- Balanced.
- Thorough.

The application should return a good solution quickly by default.

Perfect mathematical optimization is not required. Reliable, practical and efficient results are more important.

### Important geometric requirements

- Labels must never overlap.
- Labels must never extend beyond the usable paper area.
- Required spacing must always be respected.
- Rotation must preserve the original label dimensions.
- Never silently scale labels.
- Account for cutting mark geometry.
- Verify every generated placement before export.

Include a validation stage that checks all placements for collisions and boundary violations.

## 6. Intelligent leftover-space filling

This is an important differentiating feature.

After satisfying all required quantities, allow users to fill remaining space with additional labels.

The user should be able to:

- Select additional copies of labels already in the project.
- Select other imported labels as optional fillers.
- Specify which labels are allowed as fillers.
- Set maximum additional quantities.
- Allow automatic selection of whichever labels fit best.

The optimizer should calculate the maximum additional quantity that can fit without compromising the required labels.

Make it clear in the interface which copies are required and which are optional extras.

Do not allow optional filler labels to displace required labels.

The application should report additional quantities separately.

## 7. PDF processing and export

This is a critical requirement.

Preserve the original vector artwork whenever possible.

Do not rasterize the labels as part of the normal export pipeline.

The exported PDF should:

- Use the selected paper dimensions.
- Contain all arranged labels.
- Preserve the original PDF artwork.
- Preserve correct physical dimensions.
- Include configured margins and cutting marks.
- Support multiple pages.
- Be suitable for printing at 100% scale.

Use reliable PDF page composition methods.

Test that the resulting PDFs maintain correct physical dimensions and orientation.

Add an export dialog with:

- Destination folder.
- Filename.
- Export button.
- Option to include a summary page (optional).
- Option to export a preview image (optional).

Never claim that a file is print-ready without validating its dimensions and placement geometry.

## 8. Local projects and persistence

Users should be able to save an entire label arrangement project and reopen it later.

A project should preserve:

- Imported label references.
- Quantities.
- Label dimension overrides.
- Rotation preferences.
- Optional filler selections.
- Paper settings.
- Cutting settings.
- Optimization preferences.

Keep the application self-contained and offline.

Consider allowing users to copy imported PDFs into a project-managed folder so projects remain portable.

## 9. User experience principles

The application should feel like a practical production tool rather than complicated engineering software.

Prioritize:

- Minimal clutter.
- Clear visual hierarchy.
- Fast workflows.
- Useful defaults.
- Responsive interactions.
- Accurate feedback.
- Clear error messages.
- No unnecessary confirmation dialogs.

A typical user workflow should be:

1. Open application.
2. Drag PDFs into the Labels tab.
3. Enter quantities.
4. Check paper and spacing settings.
5. Click Optimize.
6. Review the preview.
7. Export PDF.

The entire workflow should be achievable without technical knowledge.

## 10. Default settings

Use these defaults initially:

- Paper: A4.
- Orientation: Portrait.
- Margins: 5 mm on all sides.
- Horizontal spacing: 2 mm.
- Vertical spacing: 2 mm.
- Rotation: Allowed.
- Scaling: Disabled.
- Cutting guides: None initially.
- Optimization: Balanced.
- Mixed labels: Allowed.
- Fill leftover space: Optional.

All defaults must be configurable.

## 11. Development phases

Build the application in the following order.

### Phase 1: Functional core

Implement:

- Application shell.
- PDF importing.
- PDF dimension detection.
- Label quantity management.
- Paper dimensions and margins.
- Rectangle packing engine.
- Rotation.
- Multiple-page calculation.
- Basic preview.
- PDF export preserving vector artwork.

At the end of this phase, a user must be able to complete the entire basic workflow.

### Phase 2: Production features

Implement:

- Cutting lines.
- Crop marks.
- Advanced spacing settings.
- Saved presets.
- Project persistence.
- Optimization strategy comparison.

### Phase 3: Intelligent optimization

Implement:

- Optional filler labels.
- Automatic leftover-space filling.
- Improved layout scoring.
- Advanced optimization strategies.
- Manual label repositioning.
- Re-optimization after manual changes.

### Phase 4: Desktop distribution

Implement:

- Windows packaging.
- macOS packaging.
- Linux packaging.
- Offline installation.
- Local data management.
- Application icon and metadata.

## 12. Testing requirements

Create automated tests for:

- PDF dimension extraction.
- PDF rotation handling.
- Different label sizes.
- Portrait and landscape sheets.
- Margins and spacing.
- Labels that exactly fit.
- Labels that cannot fit.
- Large quantities.
- Multi-page arrangements.
- Collision detection.
- Boundary validation.
- Cutting mark placement.
- PDF export dimensions.
- Preservation of vector content.
- Optional filler allocation.

Create sample PDF labels of different dimensions for development and testing.

Compare expected physical dimensions with the resulting exported PDF.

Never consider the optimization engine complete simply because its visual preview looks correct.

## 13. Deliverables

Produce:

1. Complete application source code.
2. Clear project structure.
3. Working optimization engine.
4. Functional PDF import and export.
5. Working preview interface.
6. Automated tests.
7. Installation and build instructions.
8. README documenting architecture and limitations.
9. Cross-platform build configuration.

Keep the code modular and maintainable.

Do not leave core functionality as placeholders.

## 14. How to work

Start by inspecting the development environment and selecting the most appropriate implementation approach.

Then:

1. Establish the project architecture.
2. Create the initial application.
3. Implement PDF dimension detection.
4. Implement and test the packing algorithm independently.
5. Connect the optimizer to the interface.
6. Implement PDF composition.
7. Validate exported output.
8. Continue through the development phases.

Do not spend excessive time perfecting the visual interface before the core functionality works.

Make reasonable decisions independently instead of asking the user about every technical detail.

If a technical decision requires changing the proposed architecture, explain why and choose the most robust alternative.

**Ultimate objective: Build a dependable, beautiful, completely offline desktop application that makes arranging product labels for printing almost effortless.**