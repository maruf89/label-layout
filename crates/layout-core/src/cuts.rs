//! Cutting marks. Marks are derived purely from placements + settings, so the
//! preview, the exporter and the validator all see exactly the same geometry.
//!
//! Clearance for the marks is already reserved by `Settings::gap_x/gap_y/usable`
//! (invariant 8); this module only draws inside that reserved space.

use crate::model::*;
use std::collections::BTreeMap;

fn overlap(a0: f64, a1: f64, b0: f64, b1: f64) -> f64 { a1.min(b1) - a0.max(b0) }

fn hits(r: &Rect, p: &Placement) -> bool {
    overlap(r.x, r.right(), p.x, p.x + p.w) > EPS && overlap(r.y, r.bottom(), p.y, p.y + p.h) > EPS
}

/// All marks for all sheets. Empty when the mode is `None`.
pub fn marks(placements: &[Placement], settings: &Settings) -> Vec<Mark> {
    marks_and_flags(placements, settings).0
}

/// Marks plus whether every sheet could get true edge-to-edge lines
/// (always `true` for modes other than `FullLines`).
pub fn marks_and_flags(placements: &[Placement], settings: &Settings) -> (Vec<Mark>, bool) {
    let mut by_page: BTreeMap<u32, Vec<&Placement>> = BTreeMap::new();
    for p in placements { by_page.entry(p.page).or_default().push(p); }
    let mut out = vec![];
    let mut all_ok = true;
    for (page, list) in by_page {
        let segs = match settings.cut.mode {
            CutMode::None => vec![],
            CutMode::Separators => separators(&list, settings),
            CutMode::CropMarks => crop_marks(&list, settings),
            CutMode::FullLines => {
                let (s, ok) = full_lines(&list, settings);
                all_ok &= ok;
                s
            }
        };
        let area = settings.sheet.usable();
        out.extend(segs.into_iter()
            .filter_map(|seg| if settings.cut.hide_in_margins { clip_seg(seg, &area) } else { Some(seg) })
            .map(|(x1, y1, x2, y2)| Mark { page, x1, y1, x2, y2 }));
    }
    (out, all_ok)
}

/// True when every sheet can be cut with straight edge-to-edge cuts.
pub fn is_guillotine(placements: &[Placement], settings: &Settings) -> bool {
    let mut by_page: BTreeMap<u32, Vec<&Placement>> = BTreeMap::new();
    for p in placements { by_page.entry(p.page).or_default().push(p); }
    by_page.values().all(|list| {
        let mut sink = vec![];
        let mut ok = true;
        decompose(sheet_rect(settings), list.clone(), [true; 4], settings, &mut sink, &mut ok);
        ok
    })
}

type Seg = (f64, f64, f64, f64);

fn sheet_rect(s: &Settings) -> Rect { Rect { x: 0.0, y: 0.0, w: s.sheet.width, h: s.sheet.height } }

fn crop_marks(list: &[&Placement], s: &Settings) -> Vec<Seg> {
    let d0 = s.bleed_mm() + s.cut.mark_offset.max(0.0);
    let d1 = d0 + s.cut.mark_length.max(0.0);
    let mut segs: Vec<Seg> = vec![];
    let mut push = |a: Seg| {
        let key = |v: f64| (v * 1e5).round() as i64;
        let k = (key(a.0), key(a.1), key(a.2), key(a.3));
        if !segs.iter().any(|b| (key(b.0), key(b.1), key(b.2), key(b.3)) == k) { segs.push(a); }
    };
    for p in list {
        for (cx, dx) in [(p.x, -1.0), (p.x + p.w, 1.0)] {
            for (cy, dy) in [(p.y, -1.0), (p.y + p.h, 1.0)] {
                push((cx + dx * d0, cy, cx + dx * d1, cy));
                push((cx, cy + dy * d0, cx, cy + dy * d1));
            }
        }
    }
    segs
}

fn free_of_labels(r: &Rect, list: &[&Placement]) -> bool { !list.iter().any(|p| hits(r, p)) }

fn separators(list: &[&Placement], s: &Settings) -> Vec<Seg> {
    let (gx, gy) = (s.gap_x(), s.gap_y());
    let slack = 1.5;
    let mut vertical: Vec<Seg> = vec![];
    let mut horizontal: Vec<Seg> = vec![];
    for a in list {
        for b in list {
            // a left of b
            let dx = b.x - (a.x + a.w);
            if dx >= -EPS && dx <= gx + slack {
                let (y0, y1) = (a.y.max(b.y), (a.y + a.h).min(b.y + b.h));
                if y1 - y0 > EPS {
                    let strip = Rect { x: a.x + a.w, y: y0, w: dx.max(0.0), h: y1 - y0 };
                    if dx <= EPS || free_of_labels(&strip, list) {
                        let x = a.x + a.w + dx / 2.0;
                        // Reach into the crossing gaps so lines of neighbouring rows meet.
                        let ext = Rect { x: x - EPS, y: y0 - gy / 2.0, w: 2.0 * EPS, h: y1 - y0 + gy };
                        let e = if free_of_labels(&ext, list) { gy / 2.0 } else { 0.0 };
                        vertical.push((x, (y0 - e).max(0.0), x, (y1 + e).min(s.sheet.height)));
                    }
                }
            }
            // a above b
            let dy = b.y - (a.y + a.h);
            if dy >= -EPS && dy <= gy + slack {
                let (x0, x1) = (a.x.max(b.x), (a.x + a.w).min(b.x + b.w));
                if x1 - x0 > EPS {
                    let strip = Rect { x: x0, y: a.y + a.h, w: x1 - x0, h: dy.max(0.0) };
                    if dy <= EPS || free_of_labels(&strip, list) {
                        let y = a.y + a.h + dy / 2.0;
                        let ext = Rect { x: x0 - gx / 2.0, y: y - EPS, w: x1 - x0 + gx, h: 2.0 * EPS };
                        let e = if free_of_labels(&ext, list) { gx / 2.0 } else { 0.0 };
                        horizontal.push(((x0 - e).max(0.0), y, (x1 + e).min(s.sheet.width), y));
                    }
                }
            }
        }
    }
    let mut out = merge(vertical, true);
    out.extend(merge(horizontal, false));
    out
}

/// Merges collinear, overlapping or touching segments.
fn merge(mut segs: Vec<Seg>, vertical: bool) -> Vec<Seg> {
    let key = |s: &Seg| if vertical { (s.0, s.1.min(s.3), s.1.max(s.3)) } else { (s.1, s.0.min(s.2), s.0.max(s.2)) };
    segs.sort_by(|a, b| {
        let (ka, kb) = (key(a), key(b));
        ka.0.total_cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
    });
    let mut out: Vec<(f64, f64, f64)> = vec![];
    for s in &segs {
        let (f, l, h) = key(s);
        match out.last_mut() {
            Some(last) if (last.0 - f).abs() < 1e-6 && l <= last.2 + 1e-6 => last.2 = last.2.max(h),
            _ => out.push((f, l, h)),
        }
    }
    out.into_iter().map(|(f, l, h)| if vertical { (f, l, f, h) } else { (l, f, h, f) }).collect()
}

fn full_lines(list: &[&Placement], s: &Settings) -> (Vec<Seg>, bool) {
    let mut out = vec![];
    let mut ok = true;
    decompose(sheet_rect(s), list.to_vec(), [true; 4], s, &mut out, &mut ok);
    if !ok {
        // Not cuttable straight through: keep the sheet usable with separator lines.
        out.extend(separators(list, s));
        out = merge_all(out);
    }
    (out, ok)
}

fn merge_all(segs: Vec<Seg>) -> Vec<Seg> {
    let (v, h): (Vec<Seg>, Vec<Seg>) = segs.into_iter().partition(|s| (s.0 - s.2).abs() < 1e-9);
    let mut out = merge(v, true);
    out.extend(merge(h, false));
    out
}

/// Recursive guillotine decomposition. `open` = [top, right, bottom, left]: whether that
/// side of `region` is the scrap edge of the sheet (and so needs its own cut) rather than
/// an earlier cut line.
fn decompose(region: Rect, items: Vec<&Placement>, open: [bool; 4], s: &Settings, out: &mut Vec<Seg>, ok: &mut bool) {
    if items.is_empty() { return; }
    if items.len() == 1 {
        let p = items[0];
        let (gx, gy) = (s.gap_x() / 2.0, s.gap_y() / 2.0);
        let (l, r) = ((p.x - gx).max(region.x), (p.x + p.w + gx).min(region.right()));
        let (t, b) = ((p.y - gy).max(region.y), (p.y + p.h + gy).min(region.bottom()));
        if open[0] { out.push((l, t, r, t)); }
        if open[2] { out.push((l, b, r, b)); }
        if open[3] { out.push((l, t, l, b)); }
        if open[1] { out.push((r, t, r, b)); }
        return;
    }
    for horizontal in [true, false] {
        let key = |p: &Placement| if horizontal { (p.y, p.y + p.h) } else { (p.x, p.x + p.w) };
        let mut sorted = items.clone();
        sorted.sort_by(|a, b| key(a).0.total_cmp(&key(b).0));
        let mut groups: Vec<Vec<&Placement>> = vec![vec![sorted[0]]];
        let mut cuts: Vec<f64> = vec![];
        let mut max_end = key(sorted[0]).1;
        for p in &sorted[1..] {
            let (start, end) = key(p);
            if start >= max_end - EPS {
                cuts.push((max_end + start) / 2.0);
                groups.push(vec![p]);
            } else {
                groups.last_mut().unwrap().push(p);
            }
            max_end = max_end.max(end);
        }
        if cuts.is_empty() { continue; }
        for &c in &cuts {
            if horizontal { out.push((region.x, c, region.right(), c)); } else { out.push((c, region.y, c, region.bottom())); }
        }
        let n = groups.len();
        for (i, g) in groups.into_iter().enumerate() {
            let lo = if i == 0 { if horizontal { region.y } else { region.x } } else { cuts[i - 1] };
            let hi = if i == n - 1 { if horizontal { region.bottom() } else { region.right() } } else { cuts[i] };
            let mut o = open;
            let sub = if horizontal {
                if i > 0 { o[0] = false }
                if i < n - 1 { o[2] = false }
                Rect { x: region.x, y: lo, w: region.w, h: hi - lo }
            } else {
                if i > 0 { o[3] = false }
                if i < n - 1 { o[1] = false }
                Rect { x: lo, y: region.y, w: hi - lo, h: region.h }
            };
            decompose(sub, g, o, s, out, ok);
        }
        return;
    }
    *ok = false;
}

/// The part of an axis-aligned segment inside `area`, if any (a point does not count).
fn clip_seg((x1, y1, x2, y2): Seg, area: &Rect) -> Option<Seg> {
    let (ax0, ay0, ax1, ay1) = (area.x, area.y, area.right(), area.bottom());
    let (a, b, c, d) = if (y1 - y2).abs() < 1e-9 {
        if y1 < ay0 - EPS || y1 > ay1 + EPS { return None; }
        (x1.min(x2).max(ax0), y1, x1.max(x2).min(ax1), y2)
    } else {
        if x1 < ax0 - EPS || x1 > ax1 + EPS { return None; }
        (x1, y1.min(y2).max(ay0), x2, y1.max(y2).min(ay1))
    };
    if c < a - EPS || d < b - EPS || (c - a < EPS && d - b < EPS) { return None; }
    Some((a, b, c, d))
}

/// Border segments along the trim edge of every placement (shared edges appear once).
/// Anything lying in the paper margin (where white space overhangs it) is left out: a printer
/// may shrink the page to fit ink drawn outside its printable area.
pub fn outlines(placements: &[Placement], settings: &Settings) -> Vec<Mark> {
    let area = settings.sheet.usable();
    let key = |v: f64| (v * 1e4).round() as i64;
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for p in placements {
        let (x0, y0, x1, y1) = (p.x, p.y, p.x + p.w, p.y + p.h);
        for edge in [(x0, y0, x1, y0), (x0, y1, x1, y1), (x0, y0, x0, y1), (x1, y0, x1, y1)] {
            let Some((a, b, c, d)) = clip_seg(edge, &area) else { continue };
            if seen.insert((p.page, key(a), key(b), key(c), key(d))) {
                out.push(Mark { page: p.page, x1: a, y1: b, x2: c, y2: d });
            }
        }
    }
    out
}

/// Rectangle a mark occupies (stroke width included, perpendicular to its direction only).
pub fn mark_rect(m: &Mark, thickness: f64) -> Rect {
    let h = thickness / 2.0;
    if (m.y1 - m.y2).abs() < 1e-9 {
        let (x0, x1) = (m.x1.min(m.x2), m.x1.max(m.x2));
        Rect { x: x0, y: m.y1 - h, w: x1 - x0, h: thickness }
    } else {
        let (y0, y1) = (m.y1.min(m.y2), m.y1.max(m.y2));
        Rect { x: m.x1 - h, y: y0, w: thickness, h: y1 - y0 }
    }
}
