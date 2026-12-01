use serde::{Deserialize, Serialize};

/// Geometric tolerance in mm. Far below any printable precision, but large
/// enough to absorb f64 noise so "exactly fits" cases really fit.
pub const EPS: f64 = 1e-6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Margins {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Margins {
    pub fn uniform(v: f64) -> Self {
        Margins { top: v, right: v, bottom: v, left: v }
    }

    /// The same sides after the label is turned 90° clockwise: its left edge becomes the
    /// top, its top the right, its right the bottom and its bottom the left.
    pub fn rotated_cw(&self) -> Margins {
        Margins { top: self.left, right: self.top, bottom: self.right, left: self.bottom }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn right(&self) -> f64 { self.x + self.w }
    pub fn bottom(&self) -> f64 { self.y + self.h }
    pub fn area(&self) -> f64 { self.w * self.h }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sheet {
    pub width: f64,
    pub height: f64,
    /// Margins the user wants to keep clear.
    pub margins: Margins,
    /// Non-printable area of the printer.
    pub printer_margins: Margins,
    /// When true, the printer's non-printable area is enforced on top of `margins`
    /// (the larger of the two wins on each side).
    pub respect_printer_area: bool,
}

impl Sheet {
    pub fn a4() -> Self {
        Sheet {
            width: 210.0,
            height: 297.0,
            margins: Margins::uniform(5.0),
            printer_margins: Margins::uniform(4.0),
            respect_printer_area: false,
        }
    }

    /// The area in which label artwork may be placed.
    pub fn usable(&self) -> Rect {
        let eff = |m: f64, p: f64| if self.respect_printer_area { m.max(p) } else { m };
        let l = eff(self.margins.left, self.printer_margins.left);
        let r = eff(self.margins.right, self.printer_margins.right);
        let t = eff(self.margins.top, self.printer_margins.top);
        let b = eff(self.margins.bottom, self.printer_margins.bottom);
        Rect { x: l, y: t, w: (self.width - l - r).max(0.0), h: (self.height - t - b).max(0.0) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Fast,
    Balanced,
    Thorough,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CutMode {
    /// No marks at all.
    #[default]
    None,
    /// Thin lines in the middle of the gap between neighbouring labels.
    Separators,
    /// Four corner ticks per label, drawn outside the label (and its bleed).
    CropMarks,
    /// Straight edge-to-edge lines through the gaps, only for guillotine-cuttable sheets.
    FullLines,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CutSettings {
    pub mode: CutMode,
    /// Line thickness, mm.
    pub thickness: f64,
    /// `#rrggbb`.
    pub color: String,
    /// Crop mark length, mm.
    pub mark_length: f64,
    /// Distance between the label's bleed edge and the start of a crop mark, mm.
    pub mark_offset: f64,
    /// Draw a thin border on the trim edge of every label (uses `thickness` and `color`),
    /// independent of `mode`. It is a visual aid and is drawn over the artwork's edge.
    pub outline: bool,
    /// Leave out every cut line, crop mark and border (or part of one) that lies in the paper
    /// margin, i.e. outside `Sheet::usable()` (which includes the printer's non-printable area
    /// when that is respected). Stops a printer shrinking the page to fit ink out there.
    pub hide_in_margins: bool,
}

impl Default for CutSettings {
    fn default() -> Self {
        CutSettings { mode: CutMode::None, thickness: 0.15, color: "#000000".into(), mark_length: 3.0, mark_offset: 1.0, outline: false, hide_in_margins: false }
    }
}

impl CutSettings {
    /// `#rrggbb` as 0..1 components; falls back to black on bad input.
    pub fn rgb(&self) -> [f64; 3] {
        let h = self.color.trim_start_matches('#');
        if h.len() == 6 {
            if let Ok(v) = u32::from_str_radix(h, 16) {
                return [((v >> 16) & 255) as f64 / 255.0, ((v >> 8) & 255) as f64 / 255.0, (v & 255) as f64 / 255.0];
            }
        }
        [0.0, 0.0, 0.0]
    }
}

/// One straight cutting mark on a sheet, mm, top-left origin.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub page: u32,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub sheet: Sheet,
    pub spacing_x: f64,
    pub spacing_y: f64,
    /// Hard floor on the gap between any two labels (applies to both axes).
    pub min_distance: f64,
    pub allow_rotation: bool,
    pub effort: Effort,
    /// Prefer layouts that can be cut with straight edge-to-edge (guillotine) cuts.
    pub prefer_practical_cutting: bool,
    /// Prefer keeping copies of the same label on as few pages as possible.
    pub prefer_grouping: bool,
    /// If false, every page holds one label type only.
    pub allow_mixed_pages: bool,
    pub cut: CutSettings,
    /// Global bleed, mm. Each label's cell grows by this on every side; the artwork is
    /// not clipped at the trim line but at the bleed line, and marks sit on the trim.
    pub bleed: f64,
    /// Place optional fillers (and extra copies) in leftover space.
    pub fill_leftover: bool,
    /// Let the optimizer choose which fillers to use (best fit) instead of list order.
    pub auto_fill: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            sheet: Sheet::a4(),
            spacing_x: 2.0,
            spacing_y: 2.0,
            min_distance: 0.0,
            allow_rotation: true,
            effort: Effort::Balanced,
            prefer_practical_cutting: true,
            prefer_grouping: true,
            allow_mixed_pages: true,
            cut: CutSettings::default(),
            bleed: 0.0,
            fill_leftover: true,
            auto_fill: false,
        }
    }
}

impl Settings {
    pub fn bleed_mm(&self) -> f64 { self.bleed.max(0.0) }

    /// Trim-to-trim distance that the cutting marks need (before the user's own spacing).
    /// Invariant 8: marks and bleed are modelled by growing the gap, not by ad-hoc checks.
    pub fn cut_clearance(&self) -> f64 {
        let (b, c) = (self.bleed_mm(), &self.cut);
        match c.mode {
            CutMode::None => 0.0,
            CutMode::Separators | CutMode::FullLines => c.thickness.max(0.0),
            CutMode::CropMarks => 2.0 * b + c.mark_offset.max(0.0) + c.mark_length.max(0.0),
        }
    }

    /// How far (per side, page orientation) a label's trim edge may reach past `usable()`
    /// into the margin when the label has blank white space there. It never gets closer to
    /// the paper edge than the bleed, crop marks or full cut lines need.
    pub fn overhang_limit(&self) -> Margins {
        let u = self.usable();
        let sh = &self.sheet;
        let b = self.bleed_mm();
        let marks = if self.cut.mode == CutMode::CropMarks { b + self.cut.mark_offset.max(0.0) + self.cut.mark_length.max(0.0) } else { b };
        // Full cut lines along the outermost labels sit half a gap outside them (plus half the
        // line's own width), and must stay on the paper.
        let line = if self.cut.mode == CutMode::FullLines { self.cut.thickness.max(0.0) / 2.0 } else { 0.0 };
        let lines = self.cut.mode == CutMode::FullLines;
        let (fx, fy) = (marks.max(if lines { self.gap_x() / 2.0 + line } else { 0.0 }), marks.max(if lines { self.gap_y() / 2.0 + line } else { 0.0 }));
        Margins {
            top: (u.y - fy).max(0.0),
            left: (u.x - fx).max(0.0),
            right: (sh.width - u.right() - fx).max(0.0),
            bottom: (sh.height - u.bottom() - fy).max(0.0),
        }
    }

    /// The part of its own margin a label with `whitespace` (given in the label's own
    /// orientation) may overlap with the paper margin when placed `rotated` or not.
    pub fn overhang(&self, whitespace: &Margins, rotated: bool) -> Margins {
        let ws = if rotated { whitespace.rotated_cw() } else { *whitespace };
        let lim = self.overhang_limit();
        Margins {
            top: ws.top.max(0.0).min(lim.top),
            right: ws.right.max(0.0).min(lim.right),
            bottom: ws.bottom.max(0.0).min(lim.bottom),
            left: ws.left.max(0.0).min(lim.left),
        }
    }

    fn gap(&self, spacing: f64) -> f64 {
        (spacing.max(self.min_distance).max(0.0) + 2.0 * self.bleed_mm()).max(self.cut_clearance())
    }
    /// Required distance between two label trims, horizontally / vertically.
    pub fn gap_x(&self) -> f64 { self.gap(self.spacing_x) }
    pub fn gap_y(&self) -> f64 { self.gap(self.spacing_y) }

    /// Area in which label *trim* rectangles may be placed: the margins, grown where the
    /// bleed or crop marks would otherwise run off the paper (or into the printer's dead zone).
    pub fn usable(&self) -> Rect {
        let sh = &self.sheet;
        let b = self.bleed_mm();
        let marks = if self.cut.mode == CutMode::CropMarks {
            b + self.cut.mark_offset.max(0.0) + self.cut.mark_length.max(0.0)
        } else { 0.0 };
        let edge = |m: f64, p: f64| {
            let printer = if sh.respect_printer_area { p } else { 0.0 };
            m.max(printer).max(b + printer).max(if marks > 0.0 { marks + printer } else { 0.0 })
        };
        let l = edge(sh.margins.left, sh.printer_margins.left);
        let r = edge(sh.margins.right, sh.printer_margins.right);
        let t = edge(sh.margins.top, sh.printer_margins.top);
        let bt = edge(sh.margins.bottom, sh.printer_margins.bottom);
        Rect { x: l, y: t, w: (sh.width - l - r).max(0.0), h: (sh.height - t - bt).max(0.0) }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelSpec {
    pub id: u32,
    pub width: f64,
    pub height: f64,
    pub quantity: u32,
    /// Per-label rotation lock (false = never rotate this label).
    pub can_rotate: bool,
    /// false = optional filler: only placed in leftover space, never creates a page.
    pub required: bool,
    /// Required labels only: how many additional copies may be used as fillers.
    /// (For optional labels `quantity` already is the cap.)
    #[serde(default)]
    pub max_extra: u32,
    /// Blank space inside the trim on each side (label orientation), mm. A label on the edge
    /// of the sheet may overlap its white space with the paper margin: nothing prints there.
    #[serde(default)]
    pub whitespace: Margins,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    pub label_id: u32,
    pub copy: u32,
    pub page: u32,
    /// Top-left of the placed (already rotated) rectangle, mm.
    pub x: f64,
    pub y: f64,
    /// Placed size, mm (swapped relative to the label when `rotated`).
    pub w: f64,
    pub h: f64,
    /// True when the label is turned 90 degrees clockwise.
    pub rotated: bool,
    pub required: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unplaced {
    pub label_id: u32,
    pub copy: u32,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelCount {
    pub label_id: u32,
    pub required: u32,
    pub extra: u32,
    pub rotated: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageStats {
    pub page: u32,
    pub counts: Vec<LabelCount>,
    pub label_area: f64,
    /// Label area / usable area, percent.
    pub utilization: f64,
    /// Label area / full paper area, percent.
    pub paper_utilization: f64,
    pub remaining_area: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total_required: u32,
    pub placed_required: u32,
    pub placed_extra: u32,
    pub rotated_count: u32,
    pub usable_area_per_page: f64,
    pub overall_utilization: f64,
    pub per_page: Vec<PageStats>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateSummary {
    pub name: String,
    pub pages: u32,
    pub rotations: u32,
    pub guillotine: bool,
    pub chosen: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    #[serde(default)]
    pub marks: Vec<Mark>,
    /// Area available for label trims after margins, bleed and marks, mm.
    #[serde(default)]
    pub usable: Rect,
    /// How far a label's white space may reach into the margin on each side, mm.
    #[serde(default)]
    pub overhang_limit: Margins,
    /// Effective trim-to-trim gaps, mm.
    #[serde(default)]
    pub gap_x: f64,
    #[serde(default)]
    pub gap_y: f64,
    pub pages: u32,
    pub placements: Vec<Placement>,
    pub unplaced: Vec<Unplaced>,
    pub stats: Stats,
    pub strategy: String,
    pub candidates: Vec<CandidateSummary>,
    pub warnings: Vec<String>,
}

/// Portrait paper sizes in mm.
pub fn paper_preset(name: &str) -> Option<(f64, f64)> {
    match name.to_ascii_lowercase().as_str() {
        "a3" => Some((297.0, 420.0)),
        "a4" => Some((210.0, 297.0)),
        "a5" => Some((148.0, 210.0)),
        "letter" => Some((215.9, 279.4)),
        "legal" => Some((215.9, 355.6)),
        _ => None,
    }
}
