use crate::maxrects::{Heuristic, MaxRects, Packer};
use crate::model::*;
use crate::shelf::Shelves;
use crate::validate::validate;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
struct Item {
    label_id: u32,
    copy: u32,
    w: f64,
    h: f64,
    can_rotate: bool,
    required: bool,
    /// Blank space per side (label orientation) that may overlap the paper margin.
    whitespace: Margins,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Max(Heuristic),
    Shelf,
}

#[derive(Clone, Copy, Debug)]
enum Order {
    Area,
    LongSide,
    Grouped,
    /// Perturbed ordering used by the randomised search. Even seeds jitter per
    /// label (keeps groups together), odd seeds per item.
    Random(u64),
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    kind: Kind,
    order: Order,
}

impl Candidate {
    fn name(&self) -> String {
        let k = match self.kind {
            Kind::Max(h) => h.name(),
            Kind::Shelf => "Shelf rows",
        };
        let o = match self.order {
            Order::Area => "by area".to_string(),
            Order::LongSide => "by long side".to_string(),
            Order::Grouped => "grouped by label".to_string(),
            Order::Random(s) => format!("randomised #{s}"),
        };
        format!("{k} · {o}")
    }
}

struct Outcome {
    placements: Vec<Placement>,
    unplaced_optional: u32,
    pages: u32,
    guillotine: bool,
    rotations: u32,
    extra_area: f64,
    group_splits: u32,
    last_free: f64,
    /// A required label found no room on an empty page (a packer that cannot use a label's
    /// white space). Such a candidate is never chosen.
    failed: bool,
}

struct PageState {
    packer: Box<dyn Packer>,
    scope: Option<u32>,
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        // xorshift64*, deterministic for a given seed
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545F4914F6CDD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn order_items(items: &[Item], order: Order) -> Vec<Item> {
    let mut v = items.to_vec();
    let area = |i: &Item| i.w * i.h;
    let long = |i: &Item| i.w.max(i.h);
    let short = |i: &Item| i.w.min(i.h);
    let tie = |a: &Item, b: &Item| (a.label_id, a.copy).cmp(&(b.label_id, b.copy));
    match order {
        Order::Area => v.sort_by(|a, b| area(b).total_cmp(&area(a)).then(tie(a, b))),
        Order::LongSide => v.sort_by(|a, b| {
            long(b).total_cmp(&long(a)).then(short(b).total_cmp(&short(a))).then(tie(a, b))
        }),
        Order::Grouped => {
            let mut label_area: HashMap<u32, f64> = HashMap::new();
            for i in &v { label_area.insert(i.label_id, area(i)); }
            v.sort_by(|a, b| {
                label_area[&b.label_id].total_cmp(&label_area[&a.label_id])
                    .then(a.label_id.cmp(&b.label_id)).then(a.copy.cmp(&b.copy))
            });
        }
        Order::Random(seed) => {
            let mut rng = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
            for _ in 0..4 { rng.next(); }
            let mut key: HashMap<u32, f64> = HashMap::new();
            if seed % 2 == 0 {
                for i in &v { key.entry(i.label_id).or_insert_with(|| area(i) * (0.4 + 1.2 * rng.next())); }
                v.sort_by(|a, b| key[&b.label_id].total_cmp(&key[&a.label_id])
                    .then(a.label_id.cmp(&b.label_id)).then(a.copy.cmp(&b.copy)));
            } else {
                let keys: Vec<f64> = v.iter().map(|i| area(i) * (0.6 + 0.8 * rng.next())).collect();
                let mut idx: Vec<usize> = (0..v.len()).collect();
                idx.sort_by(|&a, &b| keys[b].total_cmp(&keys[a]).then(tie(&v[a], &v[b])));
                v = idx.into_iter().map(|i| v[i].clone()).collect();
            }
        }
    }
    v
}

fn new_packer(kind: Kind, usable: Rect, gx: f64, gy: f64, lim: Margins) -> Box<dyn Packer> {
    match kind {
        Kind::Max(h) => Box::new(MaxRects::new(usable.w, usable.h, gx, gy, h).with_overhang(lim)),
        Kind::Shelf => Box::new(Shelves::new(usable.w, usable.h, gx, gy)),
    }
}

fn run(c: Candidate, required: &[Item], optional: &[Item], s: &Settings, pins: &[Placement]) -> Outcome {
    let usable = s.usable();
    let (gx, gy) = (s.gap_x(), s.gap_y());
    let lim = s.overhang_limit();
    let mut failed = false;
    let mut pages: Vec<PageState> = vec![];
    let mut placements: Vec<Placement> = vec![];
    let mut unplaced_optional = 0u32;

    // Manually fixed placements are reserved first; everything else is packed around them.
    let n_pages = pins.iter().map(|p| p.page + 1).max().unwrap_or(0);
    for pg in 0..n_pages {
        let mut st = PageState { packer: new_packer(c.kind, usable, gx, gy, lim), scope: None };
        let mut ids = std::collections::BTreeSet::new();
        for p in pins.iter().filter(|p| p.page == pg) {
            st.packer.reserve(Rect { x: p.x - usable.x, y: p.y - usable.y, w: p.w, h: p.h });
            ids.insert(p.label_id);
        }
        if !s.allow_mixed_pages {
            st.scope = Some(if ids.len() == 1 { *ids.iter().next().unwrap() } else { u32::MAX });
        }
        pages.push(st);
    }
    placements.extend(pins.iter().cloned());

    // Optional fillers keep the list order unless the user let the optimizer choose.
    let optional_order = if s.auto_fill {
        order_items(optional, c.order)
    } else {
        let mut v = optional.to_vec();
        v.sort_by_key(|i| (i.label_id, i.copy));
        v
    };
    // Required labels first (may open pages), then optional fillers (never open pages).
    for (phase_required, list) in [(true, order_items(required, c.order)), (false, optional_order)] {
        for it in list {
            let can_rot = it.can_rotate && s.allow_rotation;
            let mut done = false;
            for (pi, p) in pages.iter_mut().enumerate() {
                if let Some(scope) = p.scope { if scope != it.label_id { continue; } }
                if let Some(pl) = p.packer.insert(it.w, it.h, can_rot, it.whitespace) {
                    placements.push(to_placement(&it, pi as u32, pl.rect, pl.rotated, usable));
                    done = true;
                    break;
                }
            }
            if !done && phase_required {
                // Every item was pre-checked to fit an empty page, so this always succeeds.
                let mut st = PageState {
                    packer: new_packer(c.kind, usable, gx, gy, lim),
                    scope: if s.allow_mixed_pages { None } else { Some(it.label_id) },
                };
                if let Some(pl) = st.packer.insert(it.w, it.h, can_rot, it.whitespace) {
                    let pi = pages.len() as u32;
                    placements.push(to_placement(&it, pi, pl.rect, pl.rotated, usable));
                    pages.push(st);
                    done = true;
                } else {
                    failed = true;
                }
            }
            if !done && !phase_required { unplaced_optional += 1; }
        }
    }

    let mut spans: HashMap<u32, std::collections::BTreeSet<u32>> = HashMap::new();
    for p in placements.iter().filter(|p| p.required) { spans.entry(p.label_id).or_default().insert(p.page); }
    let group_splits = spans.values().map(|set| set.len() as u32 - 1).sum();

    let guillotine = pages.iter().all(|p| p.packer.guillotine()) || crate::cuts::is_guillotine(&placements, s);
    Outcome {
        rotations: placements.iter().filter(|p| p.rotated).count() as u32,
        extra_area: placements.iter().filter(|p| !p.required).map(|p| p.w * p.h).sum(),
        pages: pages.len() as u32,
        guillotine,
        last_free: pages.last().map_or(0.0, |p| p.packer.largest_free_area()),
        placements,
        unplaced_optional,
        group_splits,
        failed,
    }
}

fn to_placement(it: &Item, page: u32, r: Rect, rotated: bool, usable: Rect) -> Placement {
    Placement {
        label_id: it.label_id,
        copy: it.copy,
        page,
        x: usable.x + r.x,
        y: usable.y + r.y,
        w: r.w,
        h: r.h,
        rotated,
        required: it.required,
    }
}

/// Lexicographic score, lower is better. Priority follows the product spec:
/// fewest sheets, then most optional extras, practical cutting, grouping,
/// fewest rotations, and finally the largest reusable free block.
fn score(o: &Outcome, s: &Settings) -> [f64; 6] {
    [
        o.pages as f64,
        -o.extra_area,
        if (s.prefer_practical_cutting || s.cut.mode == CutMode::FullLines) && !o.guillotine { 1.0 } else { 0.0 },
        if s.prefer_grouping { o.group_splits as f64 } else { 0.0 },
        o.rotations as f64,
        -o.last_free,
    ]
}

fn cmp_scores(a: &[f64; 6], b: &[f64; 6]) -> std::cmp::Ordering {
    for i in 0..6 {
        let c = a[i].total_cmp(&b[i]);
        if c != std::cmp::Ordering::Equal && (a[i] - b[i]).abs() > 1e-9 { return c; }
    }
    std::cmp::Ordering::Equal
}

fn k_is_shelf(k: Kind) -> bool { matches!(k, Kind::Shelf) }

/// Returns the candidate list and how many randomised candidates are at its end.
fn candidates(effort: Effort, allow_shelf: bool) -> (Vec<Candidate>, u64) {
    let mut v = vec![];
    match effort {
        Effort::Fast => {
            for k in [Kind::Max(Heuristic::BestShortSideFit), Kind::Max(Heuristic::BestAreaFit), Kind::Shelf] {
                if k_is_shelf(k) && !allow_shelf { continue; }
                for o in [Order::Area, Order::Grouped] { v.push(Candidate { kind: k, order: o }); }
            }
            (v, 0)
        }
        _ => {
            let kinds: Vec<Kind> = Heuristic::ALL.iter().map(|h| Kind::Max(*h)).chain(allow_shelf.then_some(Kind::Shelf)).collect();
            for k in &kinds {
                for o in [Order::Area, Order::LongSide, Order::Grouped] { v.push(Candidate { kind: *k, order: o }); }
            }
            let randoms = if effort == Effort::Thorough { 600 } else { 60 };
            for seed in 0..randoms {
                let k = kinds[(seed as usize) % kinds.len()];
                v.push(Candidate { kind: k, order: Order::Random(seed + 1) });
            }
            (v, randoms)
        }
    }
}

/// Packs all labels and returns the best layout found, already validated.
pub fn optimize(labels: &[LabelSpec], settings: &Settings) -> Result<Layout, String> {
    optimize_with_pins(labels, settings, &[])
}

/// Like [`optimize`], but `pins` (for example labels the user placed by hand) stay exactly
/// where they are and only the remaining copies are packed around them.
pub fn optimize_with_pins(labels: &[LabelSpec], settings: &Settings, pins: &[Placement]) -> Result<Layout, String> {
    let usable = settings.usable();
    if usable.w <= EPS || usable.h <= EPS {
        return Err("The margins leave no printable area on this paper.".into());
    }
    if !pins.is_empty() {
        let v = validate(pins, labels, settings);
        if let Some(first) = v.first() {
            return Err(format!("The fixed labels are not valid ({}: {}).", first.kind, first.detail));
        }
    }

    let mut warnings = vec![];
    let sh = &settings.sheet;
    let raw = |m: f64, p: f64| if sh.respect_printer_area { m.max(p) } else { m };
    let widened = usable.x > raw(sh.margins.left, sh.printer_margins.left) + 1e-6
        || usable.y > raw(sh.margins.top, sh.printer_margins.top) + 1e-6
        || sh.width - usable.right() > raw(sh.margins.right, sh.printer_margins.right) + 1e-6
        || sh.height - usable.bottom() > raw(sh.margins.bottom, sh.printer_margins.bottom) + 1e-6;
    let eff_changed = widened;
    if eff_changed {
        warnings.push(format!(
            "Margins were widened (to {:.1} / {:.1} / {:.1} / {:.1} mm: top / right / bottom / left) so that {} stay on the paper.",
            usable.y, settings.sheet.width - usable.right(), settings.sheet.height - usable.bottom(), usable.x,
            if settings.cut.mode == CutMode::CropMarks { "crop marks and bleed" } else { "the bleed" }));
    }
    if (settings.gap_x() > settings.spacing_x.max(settings.min_distance) + 1e-6 || settings.gap_y() > settings.spacing_y.max(settings.min_distance) + 1e-6)
        && (settings.bleed_mm() > 0.0 || settings.cut.mode != CutMode::None)
    {
        warnings.push(format!(
            "Label spacing is {:.1} × {:.1} mm (trim to trim) to make room for {}.",
            settings.gap_x(), settings.gap_y(),
            match (settings.bleed_mm() > 0.0, settings.cut.mode) {
                (true, CutMode::None) => "the bleed",
                (true, _) => "the bleed and cutting marks",
                (false, _) => "the cutting marks",
            }));
    }

    let mut unplaced = vec![];
    let (mut req, mut opt) = (vec![], vec![]);
    let pinned_copies: std::collections::HashSet<(u32, u32)> = pins.iter().map(|p| (p.label_id, p.copy)).collect();
    for l in labels {
        if l.width <= EPS || l.height <= EPS {
            return Err(format!("Label {} has a zero or negative size.", l.id));
        }
        let can_rot = l.can_rotate && settings.allow_rotation;
        // A label may reach into the margin with its own white space, so it can be a little
        // larger than the usable area.
        let fits = |w: f64, h: f64, rotated: bool| {
            let o = settings.overhang(&l.whitespace, rotated);
            w <= usable.w + o.left + o.right + EPS && h <= usable.h + o.top + o.bottom + EPS
        };
        let fit_ok = fits(l.width, l.height, false) || (can_rot && fits(l.height, l.width, true));
        // Required copies, then extra copies of required labels, or the optional label's own copies.
        let extras = if !settings.fill_leftover { 0 } else if l.required { l.max_extra } else { l.quantity };
        let (first_extra, total) = if l.required { (l.quantity, l.quantity + extras) } else { (0, extras) };
        for copy in 0..total {
            let is_req = l.required && copy < first_extra;
            if !fit_ok {
                if is_req {
                    if copy == 0 {
                        warnings.push(format!(
                            "Label {} ({:.1}×{:.1} mm) is larger than the printable area ({:.1}×{:.1} mm){}.",
                            l.id, l.width, l.height, usable.w, usable.h,
                            if can_rot { "" } else { "; rotation is off for it" }));
                    }
                    unplaced.push(Unplaced { label_id: l.id, copy, reason: "larger than the printable area".into() });
                }
                continue;
            }
            if pinned_copies.contains(&(l.id, copy)) { continue; }
            let it = Item { label_id: l.id, copy, w: l.width, h: l.height, can_rotate: l.can_rotate, required: is_req, whitespace: l.whitespace };
            if is_req { req.push(it) } else { opt.push(it) }
        }
    }

    let (cands, randoms) = candidates(settings.effort, pins.is_empty());
    let deadline = Instant::now() + Duration::from_millis(4000);
    let n_det = cands.len() - randoms as usize;

    let results: Vec<Option<Outcome>> = cands.par_iter().enumerate().map(|(i, c)| {
        // The first candidate always runs; the rest stop when the time budget is gone.
        if i > 0 && Instant::now() > deadline { return None; }
        Some(run(*c, &req, &opt, settings, pins))
    }).collect();

    let mut best: Option<usize> = None;
    for (i, r) in results.iter().enumerate() {
        let Some(o) = r else { continue };
        if o.failed { continue; }
        if best.map_or(true, |b| cmp_scores(&score(o, settings), &score(results[b].as_ref().unwrap(), settings)).is_lt()) {
            best = Some(i);
        }
    }

    if best.is_none() && !req.is_empty() {
        return Err("The labels could not be packed with these settings. Try allowing rotation or a larger margin overlap.".into());
    }
    let mut placements = vec![];
    let mut pages = 0;
    let mut strategy = "none".to_string();
    let mut summaries: Vec<CandidateSummary> = results.iter().zip(&cands).enumerate().take(n_det)
        .filter_map(|(i, (r, c))| r.as_ref().filter(|o| !o.failed).map(|o| CandidateSummary {
            name: c.name(), pages: o.pages, rotations: o.rotations, guillotine: o.guillotine, chosen: best == Some(i),
        })).collect();
    if let Some(b) = best {
        let o = results[b].as_ref().unwrap();
        placements = o.placements.clone();
        pages = o.pages;
        strategy = cands[b].name();
        if b >= n_det {
            summaries.push(CandidateSummary {
                name: format!("Randomised search (best of {randoms})"),
                pages: o.pages, rotations: o.rotations, guillotine: o.guillotine, chosen: true,
            });
        }
        if o.unplaced_optional > 0 {
            warnings.push(format!("{} optional filler label(s) did not fit in the leftover space.", o.unplaced_optional));
        }
    }

    // Defence in depth: never return a geometrically invalid layout.
    let violations = validate(&placements, labels, settings);
    if let Some(first) = violations.first() {
        return Err(format!("Internal error: generated layout failed validation ({}: {}). Please report this.", first.kind, first.detail));
    }

    let (marks, lines_ok) = crate::cuts::marks_and_flags(&placements, settings);
    if !lines_ok {
        warnings.push("Full cut lines need a layout that can be cut straight through. Some labels on this sheet cannot be, so separator lines are drawn between them instead.".into());
    }

    let stats = compute_stats(labels, &placements, pages, usable, settings);
    Ok(Layout {
        marks, usable, overhang_limit: settings.overhang_limit(), gap_x: settings.gap_x(), gap_y: settings.gap_y(),
        pages, placements, unplaced, stats, strategy, candidates: summaries, warnings,
    })
}

/// Result of re-checking a (possibly hand-edited) set of placements.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub violations: Vec<crate::validate::Violation>,
    pub marks: Vec<Mark>,
    pub stats: Stats,
    pub pages: u32,
}

pub fn analyze(labels: &[LabelSpec], placements: &[Placement], settings: &Settings) -> Analysis {
    let pages = placements.iter().map(|p| p.page + 1).max().unwrap_or(0);
    Analysis {
        violations: validate(placements, labels, settings),
        marks: crate::cuts::marks(placements, settings),
        stats: compute_stats(labels, placements, pages, settings.usable(), settings),
        pages,
    }
}

pub fn compute_stats(labels: &[LabelSpec], placements: &[Placement], pages: u32, usable: Rect, s: &Settings) -> Stats {
    let usable_area = usable.area();
    let paper_area = s.sheet.width * s.sheet.height;
    let mut per_page = vec![];
    let mut total_area = 0.0;
    for page in 0..pages {
        let mut counts: BTreeMap<u32, LabelCount> = BTreeMap::new();
        let mut area = 0.0;
        for p in placements.iter().filter(|p| p.page == page) {
            area += p.w * p.h;
            let c = counts.entry(p.label_id).or_insert(LabelCount { label_id: p.label_id, required: 0, extra: 0, rotated: 0 });
            if p.required { c.required += 1 } else { c.extra += 1 }
            if p.rotated { c.rotated += 1 }
        }
        total_area += area;
        per_page.push(PageStats {
            page,
            counts: counts.into_values().collect(),
            label_area: area,
            utilization: if usable_area > 0.0 { area / usable_area * 100.0 } else { 0.0 },
            paper_utilization: area / paper_area * 100.0,
            remaining_area: (usable_area - area).max(0.0),
        });
    }
    Stats {
        total_required: labels.iter().filter(|l| l.required).map(|l| l.quantity).sum(),
        placed_required: placements.iter().filter(|p| p.required).count() as u32,
        placed_extra: placements.iter().filter(|p| !p.required).count() as u32,
        rotated_count: placements.iter().filter(|p| p.rotated).count() as u32,
        usable_area_per_page: usable_area,
        overall_utilization: if pages > 0 { total_area / (usable_area * pages as f64) * 100.0 } else { 0.0 },
        per_page,
    }
}
