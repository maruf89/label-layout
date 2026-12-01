//! Independent geometric validation. The optimizer's own bookkeeping is never
//! trusted: every layout is re-checked from the raw placements before it is
//! returned, and again before export.

use crate::model::*;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Violation {
    pub kind: &'static str,
    pub page: u32,
    pub detail: String,
}

fn v(kind: &'static str, page: u32, detail: String) -> Violation {
    Violation { kind, page, detail }
}

pub fn validate(placements: &[Placement], labels: &[LabelSpec], settings: &Settings) -> Vec<Violation> {
    let mut out = vec![];
    let usable = settings.usable();
    let (gx, gy) = (settings.gap_x(), settings.gap_y());
    let by_id: HashMap<u32, &LabelSpec> = labels.iter().map(|l| (l.id, l)).collect();
    let mut counts: HashMap<u32, u32> = HashMap::new();

    for p in placements {
        // How far this label may reach into the margin (its own white space, never more).
        let mut ov = Margins::default();
        // Dimensions are preserved (never scaled), rotation only swaps them.
        match by_id.get(&p.label_id) {
            None => out.push(v("unknown-label", p.page, format!("placement references unknown label {}", p.label_id))),
            Some(l) => {
                let (ew, eh) = if p.rotated { (l.height, l.width) } else { (l.width, l.height) };
                if (p.w - ew).abs() > EPS || (p.h - eh).abs() > EPS {
                    out.push(v("size-changed", p.page, format!(
                        "label {} placed as {:.3}×{:.3} but is {:.3}×{:.3}", p.label_id, p.w, p.h, ew, eh)));
                }
                if p.rotated && !(l.can_rotate && settings.allow_rotation) {
                    out.push(v("rotation-forbidden", p.page, format!("label {} is rotated but rotation is not allowed", p.label_id)));
                }
                ov = settings.overhang(&l.whitespace, p.rotated);
                *counts.entry(p.label_id).or_default() += 1;
            }
        }
        if p.x < usable.x - ov.left - EPS || p.y < usable.y - ov.top - EPS
            || p.x + p.w > usable.right() + ov.right + EPS || p.y + p.h > usable.bottom() + ov.bottom + EPS
        {
            out.push(v("out-of-bounds", p.page, format!(
                "label {} copy {} at ({:.3},{:.3}) {:.3}×{:.3} leaves the usable area", p.label_id, p.copy, p.x, p.y, p.w, p.h)));
        }
    }
    for l in labels {
        let n = counts.get(&l.id).copied().unwrap_or(0);
        let allowed = match (l.required, settings.fill_leftover) {
            (true, true) => l.quantity + l.max_extra,
            (true, false) => l.quantity,
            (false, true) => l.quantity,
            (false, false) => 0,
        };
        if n > allowed {
            out.push(v("too-many", 0, format!("label {} placed {} times but at most {} are allowed", l.id, n, allowed)));
        }
    }

    let mut by_page: HashMap<u32, Vec<&Placement>> = HashMap::new();
    for p in placements { by_page.entry(p.page).or_default().push(p); }
    for (page, list) in by_page {
        for i in 0..list.len() {
            for j in (i + 1)..list.len() {
                let (a, b) = (list[i], list[j]);
                let gap_x = (b.x - (a.x + a.w)).max(a.x - (b.x + b.w));
                let gap_y = (b.y - (a.y + a.h)).max(a.y - (b.y + b.h));
                if gap_x < -EPS && gap_y < -EPS {
                    out.push(v("overlap", page, format!(
                        "label {}#{} overlaps label {}#{}", a.label_id, a.copy, b.label_id, b.copy)));
                } else if gap_x < gx - EPS && gap_y < gy - EPS {
                    out.push(v("spacing", page, format!(
                        "label {}#{} and {}#{} are closer than the required spacing", a.label_id, a.copy, b.label_id, b.copy)));
                }
            }
        }
    }

    // Cutting marks: on the paper, and never touching any label's artwork.
    let bleed = settings.bleed_mm();
    let t = settings.cut.thickness.max(0.0);
    let crop = settings.cut.mode == CutMode::CropMarks;
    let marks = crate::cuts::marks(placements, settings);
    for m in &marks {
        let r = crate::cuts::mark_rect(m, t);
        if r.x < -EPS || r.y < -EPS || r.right() > settings.sheet.width + EPS || r.bottom() > settings.sheet.height + EPS {
            out.push(v("mark-off-sheet", m.page, format!("a cutting mark at ({:.2},{:.2}) leaves the paper", m.x1, m.y1)));
            continue;
        }
        for p in placements.iter().filter(|p| p.page == m.page) {
            // Crop marks must also stay out of the bleed; lines in gaps only avoid the trim.
            let g = if crop { bleed } else { 0.0 };
            let cell = Rect { x: p.x - g, y: p.y - g, w: p.w + 2.0 * g, h: p.h + 2.0 * g };
            if r.x < cell.right() - EPS && r.right() > cell.x + EPS && r.y < cell.bottom() - EPS && r.bottom() > cell.y + EPS {
                out.push(v("mark-overlap", m.page, format!(
                    "a cutting mark at ({:.2},{:.2}) touches label {}#{}", m.x1, m.y1, p.label_id, p.copy)));
                break;
            }
        }
    }
    out
}
