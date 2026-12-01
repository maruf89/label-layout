//! Label template recommendations: given a range of acceptable label sizes and how much blank
//! border the artwork will keep, find the label sizes (and grids) that use the sheet best.
//!
//! The geometry is one-dimensional per axis: `n` labels of size `s` with gap `g` need
//! `n*s + (n-1)*g`, and may span the usable length plus whatever the outer labels' white space
//! can overlap with the margins (`Settings::overhang`). Every option is turned into real
//! placements and re-checked with `validate` before it is offered.

use crate::model::*;
use crate::validate::validate;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TemplateRequest {
    pub min_w: f64,
    pub max_w: f64,
    pub min_h: f64,
    pub max_h: f64,
    /// Blank border the artwork will keep inside the trim, in the label's own orientation, mm.
    pub whitespace: Margins,
    /// Locked width / height of the label (its own orientation). Sizes then follow this ratio
    /// and still stay inside both ranges.
    pub ratio: Option<f64>,
}

impl Default for TemplateRequest {
    fn default() -> Self {
        TemplateRequest { min_w: 40.0, max_w: 100.0, min_h: 30.0, max_h: 100.0, whitespace: Margins::default(), ratio: None }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateOption {
    pub cols: u32,
    pub rows: u32,
    pub per_sheet: u32,
    /// True when the label is printed turned 90° clockwise on the sheet.
    pub rotated: bool,
    /// Label size in its own orientation (the size to design), mm.
    pub width: f64,
    pub height: f64,
    /// Label area / paper area, percent.
    pub paper_utilization: f64,
    /// Label area / printable area, percent.
    pub printable_utilization: f64,
    /// How far the outer labels reach into each margin of the page (page orientation), mm.
    pub margin_use: Margins,
    /// The whole grid on sheet 1, ready for the preview and for export.
    pub placements: Vec<Placement>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateReport {
    /// Best first (most paper used).
    pub options: Vec<TemplateOption>,
    /// Best the same ranges could do with no white space overlap, for comparison.
    pub plain_best_count: u32,
    pub plain_best_utilization: f64,
    pub warnings: Vec<String>,
}

/// Sizes along one axis that make sense: one per label count, as large as the range allows.
/// Returns `(count, size)`; sizes are rounded down to 0.1 mm so the result is practical to design.
fn axis_options(avail: f64, gap: f64, min: f64, max: f64) -> Vec<(u32, f64)> {
    let mut out: Vec<(u32, f64, bool)> = vec![];
    for n in 1..=400u32 {
        let exact = (avail - (n as f64 - 1.0) * gap) / n as f64;
        if exact < min - 1e-9 { break; }
        let mut s = ((exact.min(max)) * 10.0 + 1e-7).floor() / 10.0;
        if s < min - 1e-9 { if min <= exact + 1e-9 { s = min } else { continue } }
        out.push((n, s, s >= max - 1e-9));
    }
    // Among sizes already at the maximum only the highest count is worth offering.
    let last_capped = out.iter().filter(|o| o.2).map(|o| o.0).max();
    out.into_iter().filter(|o| !o.2 || Some(o.0) == last_capped).map(|o| (o.0, o.1)).collect()
}

/// With a locked ratio the two axes are no longer independent: for each grid (cols x rows) the
/// label is the largest one of that ratio that fits both, within both ranges.
/// Returns `(cols, rows, page width, page height)` for one orientation.
fn ratio_candidates(ratio: f64, rotated: bool, avail: (f64, f64), gap: (f64, f64), w_range: (f64, f64), h_range: (f64, f64)) -> Vec<(u32, u32, f64, f64)> {
    let exact = |n: u32, len: f64, g: f64| (len - (n as f64 - 1.0) * g) / n as f64;
    let mut out = vec![];
    for n in 1..=60u32 {
        let across = exact(n, avail.0, gap.0); // room for one label's page width
        if across < 1.0 { break; }
        for m in 1..=60u32 {
            let down = exact(m, avail.1, gap.1);
            if down < 1.0 { break; }
            // label-orientation caps
            let (w_cap, h_cap) = if rotated { (down.min(w_range.1), across.min(h_range.1)) } else { (across.min(w_range.1), down.min(h_range.1)) };
            let w = ((w_cap.min(h_cap * ratio)) * 10.0 + 1e-7).floor() / 10.0;
            let h = ((w / ratio) * 100.0 + 1e-7).floor() / 100.0;
            if w < w_range.0 - 1e-9 || h < h_range.0 - 1e-9 || w > w_range.1 + 1e-9 || h > h_range.1 + 1e-9 { continue; }
            out.push(if rotated { (n, m, h, w) } else { (n, m, w, h) });
        }
    }
    out
}

/// Where a run of `n` items of `size` starts, and how far it reaches into the start/end margins.
fn run(start: f64, len: f64, n: u32, size: f64, gap: f64, room_a: f64, room_b: f64) -> (f64, f64, f64) {
    let span = n as f64 * size + (n as f64 - 1.0) * gap;
    let needed = span - len;
    if needed <= 1e-9 { return (start + (len - span) / 2.0, 0.0, 0.0) }
    let total = room_a + room_b;
    let a = if total > 0.0 { (needed * room_a / total).min(room_a) } else { 0.0 };
    let b = (needed - a).min(room_b).max(0.0);
    (start - a, a, b)
}

fn enumerate(settings: &Settings, req: &TemplateRequest, with_validation: bool, dropped: &mut u32) -> Vec<TemplateOption> {
    let usable = settings.usable();
    let (gx, gy) = (settings.gap_x(), settings.gap_y());
    let paper = settings.sheet.width * settings.sheet.height;
    let mut out: Vec<TemplateOption> = vec![];
    let mut seen = std::collections::HashSet::new();
    let orientations: &[bool] = if settings.allow_rotation { &[false, true] } else { &[false] };
    for &rotated in orientations {
        // Page-facing ranges: turned labels face their height across the sheet.
        let ((pw_min, pw_max), (ph_min, ph_max)) = if rotated { ((req.min_h, req.max_h), (req.min_w, req.max_w)) } else { ((req.min_w, req.max_w), (req.min_h, req.max_h)) };
        let e = settings.overhang(&req.whitespace, rotated);
        let avail = (usable.w + e.left + e.right, usable.h + e.top + e.bottom);
        let cands: Vec<(u32, u32, f64, f64)> = match req.ratio {
            Some(r) => ratio_candidates(r, rotated, avail, (gx, gy), (req.min_w, req.max_w), (req.min_h, req.max_h)),
            None => {
                let cols = axis_options(avail.0, gx, pw_min, pw_max);
                let rows = axis_options(avail.1, gy, ph_min, ph_max);
                cols.iter().flat_map(|&(n, pw)| rows.iter().map(move |&(m, ph)| (n, m, pw, ph))).collect()
            }
        };
        for (n, m, pw, ph) in cands {
            {
                let key = ((pw * 100.0).round() as i64, (ph * 100.0).round() as i64, n, m);
                if !seen.insert(key) { continue; }
                let (x0, ml, mr) = run(usable.x, usable.w, n, pw, gx, e.left, e.right);
                let (y0, mt, mb) = run(usable.y, usable.h, m, ph, gy, e.top, e.bottom);
                let mut placements = Vec::with_capacity((n * m) as usize);
                for r in 0..m {
                    for c in 0..n {
                        placements.push(Placement {
                            label_id: 1, copy: r * n + c, page: 0,
                            x: x0 + c as f64 * (pw + gx), y: y0 + r as f64 * (ph + gy),
                            w: pw, h: ph, rotated, required: true,
                        });
                    }
                }
                let count = n * m;
                let (width, height) = if rotated { (ph, pw) } else { (pw, ph) };
                if with_validation {
                    let spec = LabelSpec { id: 1, width, height, quantity: count, can_rotate: true, required: true, max_extra: 0, whitespace: req.whitespace };
                    if !validate(&placements, &[spec], settings).is_empty() { *dropped += 1; continue; }
                }
                let area = count as f64 * pw * ph;
                out.push(TemplateOption {
                    cols: n, rows: m, per_sheet: count, rotated, width, height,
                    paper_utilization: area / paper * 100.0,
                    printable_utilization: if usable.area() > 0.0 { area / usable.area() * 100.0 } else { 0.0 },
                    margin_use: Margins { top: mt, right: mr, bottom: mb, left: ml },
                    placements,
                });
            }
        }
    }
    out
}

pub fn recommend(settings: &Settings, req: &TemplateRequest) -> Result<TemplateReport, String> {
    let ok = |v: f64| v.is_finite() && v >= 1.0 && v <= 5000.0;
    if !(ok(req.min_w) && ok(req.max_w) && ok(req.min_h) && ok(req.max_h)) {
        return Err("Sizes must be between 1 and 5000 mm.".into());
    }
    if let Some(r) = req.ratio {
        if !(r.is_finite() && (0.05..=20.0).contains(&r)) { return Err("The locked ratio must be between 1:20 and 20:1.".into()); }
    }
    if req.min_w > req.max_w || req.min_h > req.max_h {
        return Err("The smallest size cannot be larger than the largest size.".into());
    }
    let usable = settings.usable();
    if usable.w <= EPS || usable.h <= EPS { return Err("The margins leave no printable area on this paper.".into()); }

    let mut dropped = 0;
    let mut options = enumerate(settings, req, true, &mut dropped);
    let plain_req = TemplateRequest { whitespace: Margins::default(), ..req.clone() };
    let plain = enumerate(settings, &plain_req, false, &mut 0);
    let plain_best_count = plain.iter().map(|o| o.per_sheet).max().unwrap_or(0);
    let plain_best_utilization = plain.iter().map(|o| o.paper_utilization).fold(0.0, f64::max);

    let by_use = |a: &TemplateOption, b: &TemplateOption| b.paper_utilization.total_cmp(&a.paper_utilization)
        .then(b.per_sheet.cmp(&a.per_sheet)).then((b.width * b.height).total_cmp(&(a.width * a.height)));
    options.sort_by(by_use);
    // Keep the best by paper used and the best by label count, so either ranking has enough to show.
    let mut by_count: Vec<usize> = (0..options.len()).collect();
    by_count.sort_by(|&a, &b| options[b].per_sheet.cmp(&options[a].per_sheet).then(by_use(&options[a], &options[b])));
    let mut keep = vec![false; options.len()];
    for i in 0..options.len().min(60) { keep[i] = true; }
    for &i in by_count.iter().take(60) { keep[i] = true; }
    let mut k = keep.into_iter();
    options.retain(|_| k.next().unwrap());

    let mut warnings = vec![];
    if dropped > 0 { warnings.push(format!("{dropped} option(s) were left out because they failed the layout check.")); }
    if options.is_empty() {
        warnings.push("No label size in this range fits the printable area. Allow larger labels, smaller margins or a bigger sheet.".into());
    }
    Ok(TemplateReport { options, plain_best_count, plain_best_utilization, warnings })
}
