use serde::{Deserialize, Serialize};

/// Geometric tolerance in mm. Far below any printable precision, but large
/// enough to absorb f64 noise so "exactly fits" cases really fit.
pub const EPS: f64 = 1e-6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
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
}

#[derive(Clone, Copy, Debug, PartialEq)]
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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
        }
    }
}

impl Settings {
    pub fn gap_x(&self) -> f64 { self.spacing_x.max(self.min_distance).max(0.0) }
    pub fn gap_y(&self) -> f64 { self.spacing_y.max(self.min_distance).max(0.0) }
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
