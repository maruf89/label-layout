use layout_core::*;
use std::collections::HashSet;

fn label(id: u32, w: f64, h: f64, qty: u32) -> LabelSpec {
    LabelSpec { id, width: w, height: h, quantity: qty, can_rotate: true, required: true, max_extra: 0, whitespace: Margins::default() }
}

fn settings() -> Settings { Settings::default() }

fn assert_valid(layout: &Layout, labels: &[LabelSpec], s: &Settings) {
    let v = validate(&layout.placements, labels, s);
    assert!(v.is_empty(), "violations: {v:?}");
}

#[test]
fn usable_area_follows_margins_and_printer_area() {
    let mut s = settings();
    let u = s.sheet.usable();
    assert_eq!((u.x, u.y, u.w, u.h), (5.0, 5.0, 200.0, 287.0));
    s.sheet.printer_margins = Margins { top: 8.0, right: 3.0, bottom: 3.0, left: 3.0 };
    assert_eq!(s.sheet.usable().w, 200.0, "printer area ignored while the option is off");
    s.sheet.respect_printer_area = true;
    let u = s.sheet.usable();
    assert_eq!((u.x, u.y, u.w, u.h), (5.0, 8.0, 200.0, 284.0), "larger of the two margins wins per side");
}

#[test]
fn labels_that_exactly_fit_do_fit() {
    // 2 x 2 labels of 99 x 142.5 with 2 mm gaps fill the 200 x 287 usable area exactly.
    let labels = [label(1, 99.0, 142.5, 4)];
    let s = settings();
    let l = optimize(&labels, &s).unwrap();
    assert_eq!(l.pages, 1);
    assert_eq!(l.placements.len(), 4);
    assert_valid(&l, &labels, &s);
    let labels = [label(1, 99.0, 142.5, 5)];
    assert_eq!(optimize(&labels, &s).unwrap().pages, 2);
}

#[test]
fn labels_that_cannot_fit_are_reported_not_scaled() {
    let labels = [label(1, 250.0, 250.0, 3), label(2, 50.0, 50.0, 2)];
    let s = settings();
    let l = optimize(&labels, &s).unwrap();
    assert_eq!(l.unplaced.len(), 3);
    assert_eq!(l.stats.placed_required, 2);
    assert!(l.warnings.iter().any(|w| w.contains("larger than the printable area")));
    assert_valid(&l, &labels, &s);
}

#[test]
fn rotation_is_used_only_when_allowed() {
    let mut s = settings();
    s.sheet.width = 100.0;
    s.sheet.height = 50.0;
    s.sheet.margins = Margins::uniform(0.0);
    let labels = [label(1, 50.0, 100.0, 1)];
    let l = optimize(&labels, &s).unwrap();
    assert_eq!(l.placements.len(), 1);
    let p = &l.placements[0];
    assert!(p.rotated);
    assert_eq!((p.w, p.h), (100.0, 50.0), "rotation swaps the placed size but keeps the label's real size");
    assert_valid(&l, &labels, &s);

    let mut locked = labels.clone();
    locked[0].can_rotate = false;
    assert_eq!(optimize(&locked, &s).unwrap().unplaced.len(), 1);
    s.allow_rotation = false;
    assert_eq!(optimize(&labels, &s).unwrap().unplaced.len(), 1);
}

#[test]
fn landscape_sheets_work() {
    let mut s = settings();
    std::mem::swap(&mut s.sheet.width, &mut s.sheet.height);
    let labels = [label(1, 60.0, 40.0, 30), label(2, 80.0, 50.0, 15), label(3, 40.0, 30.0, 50)];
    let l = optimize(&labels, &s).unwrap();
    assert_eq!(l.stats.placed_required, 95);
    assert_valid(&l, &labels, &s);
}

#[test]
fn mixed_multi_page_job_meets_the_area_lower_bound() {
    let labels = [label(1, 60.0, 40.0, 30), label(2, 80.0, 50.0, 15), label(3, 40.0, 30.0, 50)];
    let s = settings();
    let l = optimize(&labels, &s).unwrap();
    assert_eq!(l.stats.placed_required, 95);
    assert!(l.unplaced.is_empty());
    let total: f64 = labels.iter().map(|l| l.width * l.height * l.quantity as f64).sum();
    let lower = (total / s.sheet.usable().area()).ceil() as u32;
    assert!(l.pages >= lower);
    assert!(l.pages <= lower + 1, "pages {} vs area lower bound {}", l.pages, lower);
    assert_valid(&l, &labels, &s);
    assert_eq!(l.stats.per_page.len() as u32, l.pages);
}

#[test]
fn candidates_are_compared_and_one_is_chosen() {
    let labels = [label(1, 60.0, 40.0, 30), label(2, 80.0, 50.0, 15)];
    let l = optimize(&labels, &settings()).unwrap();
    assert!(l.candidates.len() >= 18);
    assert_eq!(l.candidates.iter().filter(|c| c.chosen).count(), 1);
    let best = l.candidates.iter().map(|c| c.pages).min().unwrap();
    assert_eq!(l.pages, best, "the chosen layout never uses more pages than any candidate");
}

#[test]
fn large_quantities() {
    let labels = [label(1, 30.0, 20.0, 1500), label(2, 45.0, 25.0, 700)];
    let mut s = settings();
    s.effort = Effort::Fast;
    let l = optimize(&labels, &s).unwrap();
    assert_eq!(l.stats.placed_required, 2200);
    assert_valid(&l, &labels, &s);
}

#[test]
fn random_jobs_never_overlap_or_overflow() {
    let mut seed = 0x1234_5678_9abc_def1u64;
    let mut rnd = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % 10_000) as f64 / 10_000.0 };
    for round in 0..25 {
        let n = 1 + (rnd() * 6.0) as u32;
        let labels: Vec<LabelSpec> = (0..n).map(|i| LabelSpec {
            id: i, width: 12.0 + rnd() * 120.0, height: 12.0 + rnd() * 120.0,
            quantity: 1 + (rnd() * 25.0) as u32, can_rotate: rnd() > 0.3, required: true, max_extra: 0, whitespace: Margins::default(),
        }).collect();
        let mut s = settings();
        s.spacing_x = rnd() * 4.0;
        s.spacing_y = rnd() * 4.0;
        s.effort = if round % 2 == 0 { Effort::Fast } else { Effort::Balanced };
        let l = optimize(&labels, &s).unwrap();
        let wanted: u32 = labels.iter().map(|l| l.quantity).sum();
        assert_eq!(l.stats.placed_required + l.unplaced.len() as u32, wanted);
        assert_valid(&l, &labels, &s);
    }
}

#[test]
fn spacing_and_min_distance_are_respected() {
    let mut s = settings();
    s.spacing_x = 1.0;
    s.spacing_y = 1.0;
    s.min_distance = 3.0;
    let labels = [label(1, 33.0, 21.0, 40)];
    let l = optimize(&labels, &s).unwrap();
    assert_valid(&l, &labels, &s);
    let mut tight = s.clone();
    tight.min_distance = 0.0;
    tight.spacing_x = 3.0;
    tight.spacing_y = 3.0;
    assert_eq!(optimize(&labels, &tight).unwrap().pages, l.pages);
}

#[test]
fn optional_fillers_never_displace_required_or_add_pages() {
    let labels = [
        label(1, 100.0, 100.0, 5),
        LabelSpec { id: 2, width: 40.0, height: 30.0, quantity: 500, can_rotate: true, required: false, max_extra: 0, whitespace: Margins::default() },
    ];
    let s = settings();
    let l = optimize(&labels, &s).unwrap();
    let required_only = optimize(&labels[..1], &s).unwrap();
    assert_eq!(l.pages, required_only.pages, "fillers must not create pages");
    assert_eq!(l.stats.placed_required, 5);
    assert!(l.stats.placed_extra > 10);
    assert!(l.placements.iter().all(|p| p.required == (p.label_id == 1)));
    assert_valid(&l, &labels, &s);
    let extras: u32 = l.stats.per_page.iter().flat_map(|p| &p.counts).map(|c| c.extra).sum();
    assert_eq!(extras, l.stats.placed_extra);
}

#[test]
fn unmixed_pages_hold_one_label_type() {
    let mut s = settings();
    s.allow_mixed_pages = false;
    let labels = [label(1, 60.0, 40.0, 7), label(2, 80.0, 50.0, 5), label(3, 40.0, 30.0, 9)];
    let l = optimize(&labels, &s).unwrap();
    for page in 0..l.pages {
        let ids: HashSet<u32> = l.placements.iter().filter(|p| p.page == page).map(|p| p.label_id).collect();
        assert_eq!(ids.len(), 1, "page {page} mixes labels");
    }
    assert_valid(&l, &labels, &s);
}

#[test]
fn practical_cutting_prefers_guillotine_layouts_on_ties() {
    let mut s = settings();
    s.prefer_practical_cutting = true;
    let labels = [label(1, 60.0, 40.0, 12)];
    let l = optimize(&labels, &s).unwrap();
    // Whatever strategy wins, the sheet must really be cuttable edge to edge.
    assert!(layout_core::cuts::is_guillotine(&l.placements, &s), "got {}", l.strategy);
    assert!(l.candidates.iter().find(|c| c.chosen).unwrap().guillotine);
}

#[test]
fn thorough_is_never_worse_than_fast() {
    let labels = [label(1, 61.0, 37.0, 17), label(2, 83.0, 52.0, 9), label(3, 44.0, 29.0, 23), label(4, 95.0, 71.0, 6)];
    let mut s = settings();
    s.effort = Effort::Fast;
    let fast = optimize(&labels, &s).unwrap();
    s.effort = Effort::Thorough;
    let thorough = optimize(&labels, &s).unwrap();
    assert!(thorough.pages <= fast.pages);
    assert_valid(&thorough, &labels, &s);
}

#[test]
fn validator_catches_bad_layouts() {
    let s = settings();
    let labels = [label(1, 50.0, 50.0, 2)];
    let p = |x: f64, y: f64| Placement { label_id: 1, copy: 0, page: 0, x, y, w: 50.0, h: 50.0, rotated: false, required: true };
    assert!(validate(&[p(5.0, 5.0), p(30.0, 30.0)], &labels, &s).iter().any(|v| v.kind == "overlap"));
    assert!(validate(&[p(5.0, 5.0), p(56.0, 5.0)], &labels, &s).iter().any(|v| v.kind == "spacing"));
    assert!(validate(&[p(1.0, 5.0)], &labels, &s).iter().any(|v| v.kind == "out-of-bounds"));
    assert!(validate(&[p(170.0, 5.0)], &labels, &s).iter().any(|v| v.kind == "out-of-bounds"));
    let mut scaled = p(5.0, 5.0);
    scaled.w = 40.0;
    assert!(validate(&[scaled], &labels, &s).iter().any(|v| v.kind == "size-changed"));
    assert!(validate(&[p(5.0, 5.0), p(57.0, 5.0)], &labels, &s).is_empty());
}

#[test]
fn zero_printable_area_is_an_error() {
    let mut s = settings();
    s.sheet.margins = Margins::uniform(110.0);
    assert!(optimize(&[label(1, 10.0, 10.0, 1)], &s).is_err());
}

#[test]
fn the_candidate_marked_chosen_is_the_strategy_used() {
    let labels = vec![label(1, 60.0, 40.0, 10), label(2, 40.0, 30.0, 12)];
    let layout = optimize(&labels, &settings()).unwrap();
    assert_valid(&layout, &labels, &settings());
    let chosen: Vec<&str> = layout.candidates.iter().filter(|c| c.chosen).map(|c| c.name.as_str()).collect();
    assert_eq!(chosen.len(), 1);
    assert!(chosen[0] == layout.strategy || chosen[0].starts_with("Randomised search"), "{chosen:?} vs {}", layout.strategy);
}

/// 100 x 100 sheet, no margins or gaps; the required label leaves a 100 x 40 strip.
fn strip() -> (Settings, LabelSpec) {
    let mut s = settings();
    (s.sheet.width, s.sheet.height) = (100.0, 100.0);
    s.sheet.margins = Margins::uniform(0.0);
    s.sheet.respect_printer_area = false;
    (s.spacing_x, s.spacing_y, s.min_distance) = (0.0, 0.0, 0.0);
    (s.fill_leftover, s.auto_fill) = (true, false);
    (s, label(1, 100.0, 60.0, 1))
}

fn filler(id: u32, w: f64, h: f64, qty: u32) -> LabelSpec { LabelSpec { required: false, can_rotate: false, ..label(id, w, h, qty) } }

fn count(l: &Layout, id: u32) -> usize { l.placements.iter().filter(|p| p.label_id == id).count() }

#[test]
fn list_order_filling_skips_what_does_not_fit_and_tries_the_next() {
    let (s, main) = strip();
    // the big filler is listed first and fits nowhere in the strip; the small ones after it still go in
    let labels = [main, filler(2, 60.0, 60.0, 1), filler(3, 50.0, 40.0, 1), filler(4, 50.0, 40.0, 1)];
    let l = optimize(&labels, &s).unwrap();
    assert_valid(&l, &labels, &s);
    assert_eq!((l.pages, count(&l, 2), count(&l, 3), count(&l, 4)), (1, 0, 1, 1));
}

#[test]
fn fillers_never_add_a_page_and_off_places_none() {
    let (mut s, main) = strip();
    let labels = [main, filler(2, 50.0, 40.0, 50)];
    let l = optimize(&labels, &s).unwrap();
    assert_valid(&l, &labels, &s);
    assert_eq!((l.pages, count(&l, 2)), (1, 2));
    s.fill_leftover = false;
    let l = optimize(&labels, &s).unwrap();
    assert_valid(&l, &labels, &s);
    assert_eq!((l.pages, count(&l, 2), l.placements.len()), (1, 0, 1));
}
