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
    let usable = settings.sheet.usable();
    let (gx, gy) = (settings.gap_x(), settings.gap_y());
    let by_id: HashMap<u32, &LabelSpec> = labels.iter().map(|l| (l.id, l)).collect();
    let mut counts: HashMap<u32, u32> = HashMap::new();

    for p in placements {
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
                *counts.entry(p.label_id).or_default() += 1;
            }
        }
        if p.x < usable.x - EPS || p.y < usable.y - EPS || p.x + p.w > usable.right() + EPS || p.y + p.h > usable.bottom() + EPS {
            out.push(v("out-of-bounds", p.page, format!(
                "label {} copy {} at ({:.3},{:.3}) {:.3}×{:.3} leaves the usable area", p.label_id, p.copy, p.x, p.y, p.w, p.h)));
        }
    }
    for l in labels {
        let n = counts.get(&l.id).copied().unwrap_or(0);
        if n > l.quantity {
            out.push(v("too-many", 0, format!("label {} placed {} times but quantity is {}", l.id, n, l.quantity)));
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
    out
}
