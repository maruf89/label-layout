//! Cutting marks, bleed, fillers and pinned (manual) placements.

use layout_core::cuts::{is_guillotine, mark_rect, marks, marks_and_flags};
use layout_core::*;

fn label(id: u32, w: f64, h: f64, qty: u32) -> LabelSpec {
    LabelSpec { id, width: w, height: h, quantity: qty, can_rotate: true, required: true, max_extra: 0, whitespace: Margins::default() }
}

fn with(mode: CutMode, bleed: f64) -> Settings {
    let mut s = Settings::default();
    s.cut.mode = mode;
    s.bleed = bleed;
    s
}

/// Independent check, written without using the validator: no mark may touch a label's trim
/// (crop marks: its bleed either), and every mark must lie on the paper.
fn assert_marks_clear(l: &Layout, s: &Settings) {
    let t = s.cut.thickness;
    let g = if s.cut.mode == CutMode::CropMarks { s.bleed } else { 0.0 };
    for m in &l.marks {
        let r = mark_rect(m, t);
        assert!(r.x >= -1e-6 && r.y >= -1e-6 && r.right() <= s.sheet.width + 1e-6 && r.bottom() <= s.sheet.height + 1e-6, "mark off sheet {m:?}");
        for p in l.placements.iter().filter(|p| p.page == m.page) {
            let (x0, x1, y0, y1) = (p.x - g, p.x + p.w + g, p.y - g, p.y + p.h + g);
            let hit = r.x < x1 - 1e-6 && r.right() > x0 + 1e-6 && r.y < y1 - 1e-6 && r.bottom() > y0 + 1e-6;
            assert!(!hit, "mark {m:?} touches label {}#{}", p.label_id, p.copy);
        }
    }
}

#[test]
fn no_marks_by_default() {
    let s = Settings::default();
    assert_eq!(s.cut.mode, CutMode::None);
    let l = optimize(&[label(1, 60.0, 40.0, 6)], &s).unwrap();
    assert!(l.marks.is_empty());
}

#[test]
fn crop_marks_grow_the_gap_and_margins() {
    let s = with(CutMode::CropMarks, 0.0);
    // default spacing 2 mm, but offset 1 + length 3 needs 4 mm between trims
    assert_eq!(s.gap_x(), 4.0);
    assert_eq!(s.gap_y(), 4.0);
    let l = optimize(&[label(1, 60.0, 40.0, 6)], &s).unwrap();
    assert!(l.warnings.iter().any(|w| w.contains("spacing")), "{:?}", l.warnings);
    assert_eq!(l.gap_x, 4.0);
    // margins are 5 mm, marks need 4 mm: no widening
    assert_eq!(l.usable.x, 5.0);
    // 8 mm marks on a 5 mm margin do need it
    let mut s2 = s.clone();
    s2.cut.mark_length = 8.0;
    let l2 = optimize(&[label(1, 60.0, 40.0, 6)], &s2).unwrap();
    assert_eq!(l2.usable.x, 9.0);
    assert!(l2.warnings.iter().any(|w| w.contains("Margins were widened")));
    assert_marks_clear(&l2, &s2);
}

#[test]
fn every_mode_keeps_marks_off_the_artwork() {
    let labels = [label(1, 61.0, 37.0, 17), label(2, 83.0, 52.0, 9), label(3, 44.0, 29.0, 23), label(4, 95.0, 71.0, 6)];
    for mode in [CutMode::Separators, CutMode::CropMarks, CutMode::FullLines] {
        for bleed in [0.0, 1.5, 3.0] {
            let mut s = with(mode, bleed);
            s.effort = Effort::Fast;
            let l = optimize(&labels, &s).unwrap();
            assert!(validate(&l.placements, &labels, &s).is_empty(), "{mode:?} bleed {bleed}");
            assert!(!l.marks.is_empty(), "{mode:?} produced no marks");
            assert_marks_clear(&l, &s);
            // trims are at least `bleed` from the paper edge and 2*bleed apart
            for p in &l.placements {
                assert!(p.x >= bleed - 1e-6 && p.y >= bleed - 1e-6);
            }
        }
    }
}

#[test]
fn crop_marks_sit_on_the_trim_line_outside_the_bleed() {
    let mut s = with(CutMode::CropMarks, 2.0);
    s.sheet.margins = Margins::uniform(5.0);
    let labels = [label(1, 50.0, 30.0, 1)];
    let l = optimize(&labels, &s).unwrap();
    let p = &l.placements[0];
    // 8 ticks, each starting offset (1) + bleed (2) away from the trim corner and 3 mm long
    assert_eq!(l.marks.len(), 8);
    let top_left_h = l.marks.iter().find(|m| (m.y1 - p.y).abs() < 1e-9 && m.x2 < p.x).unwrap();
    assert!((top_left_h.x1 - (p.x - 3.0)).abs() < 1e-9 && (top_left_h.x2 - (p.x - 6.0)).abs() < 1e-9);
    assert_marks_clear(&l, &s);
}

#[test]
fn bleed_enlarges_cells_but_not_labels() {
    let s = with(CutMode::None, 3.0);
    assert_eq!(s.gap_x(), 2.0 + 6.0);
    let labels = [label(1, 60.0, 40.0, 8)];
    let l = optimize(&labels, &s).unwrap();
    for p in &l.placements { assert_eq!((p.w, p.h) == (60.0, 40.0) || (p.w, p.h) == (40.0, 60.0), true); }
    assert!(validate(&l.placements, &labels, &s).is_empty());
    assert!(l.usable.x >= 5.0);
    // a bleed larger than the margin pushes the labels in
    let s = with(CutMode::None, 7.0);
    assert_eq!(s.usable().x, 7.0);
}

#[test]
fn separators_run_through_the_middle_of_each_gap() {
    let mut s = with(CutMode::Separators, 0.0);
    s.sheet.margins = Margins::uniform(0.0);
    s.sheet.width = 126.0;
    s.sheet.height = 82.0;
    let labels = [label(1, 60.0, 40.0, 4)];
    let l = optimize(&labels, &s).unwrap();
    assert_eq!(l.placements.len(), 4);
    let (v, h): (Vec<&Mark>, Vec<&Mark>) = l.marks.iter().partition(|m| (m.x1 - m.x2).abs() < 1e-9);
    assert_eq!((v.len(), h.len()), (1, 1), "{:?}", l.marks);
    assert!((v[0].x1 - 61.0).abs() < 1e-6 && (h[0].y1 - 41.0).abs() < 1e-6);
    assert_marks_clear(&l, &s);
}

#[test]
fn full_lines_cut_edge_to_edge_on_grids() {
    let mut s = with(CutMode::FullLines, 0.0);
    s.sheet.margins = Margins::uniform(5.0);
    let labels = [label(1, 60.0, 40.0, 6)];
    let l = optimize(&labels, &s).unwrap();
    assert!(!l.warnings.iter().any(|w| w.contains("cannot be")), "{:?}", l.warnings);
    assert!(is_guillotine(&l.placements, &s));
    assert_marks_clear(&l, &s);
    // at least one line crosses the whole sheet width or height
    assert!(l.marks.iter().any(|m| (m.x2 - m.x1).abs() >= s.sheet.width - 1e-6 || (m.y2 - m.y1).abs() >= s.sheet.height - 1e-6));
}

fn pl(id: u32, copy: u32, x: f64, y: f64, w: f64, h: f64) -> Placement {
    Placement { label_id: id, copy, page: 0, x, y, w, h, rotated: false, required: true }
}

#[test]
fn pinwheel_layouts_are_flagged_not_guillotine() {
    let mut s = with(CutMode::FullLines, 0.0);
    s.spacing_x = 2.0;
    s.spacing_y = 2.0;
    // classic pinwheel: no straight cut passes through the whole arrangement
    let ps = vec![
        pl(1, 0, 10.0, 10.0, 40.0, 20.0), pl(1, 1, 52.0, 10.0, 20.0, 40.0),
        pl(1, 2, 32.0, 52.0, 40.0, 20.0), pl(1, 3, 10.0, 32.0, 20.0, 40.0),
        pl(1, 4, 32.0, 32.0, 18.0, 18.0),
    ];
    assert!(!is_guillotine(&ps, &s));
    let (m, ok) = marks_and_flags(&ps, &s);
    assert!(!ok);
    assert!(!m.is_empty(), "falls back to separator lines");
}

#[test]
fn validator_flags_marks_on_artwork() {
    // 0.5 mm gap cannot hold a 3 mm crop mark: forced placement must be rejected
    let s = with(CutMode::CropMarks, 0.0);
    let labels = [label(1, 40.0, 40.0, 2)];
    let bad = vec![pl(1, 0, 20.0, 20.0, 40.0, 40.0), pl(1, 1, 60.5, 20.0, 40.0, 40.0)];
    let v = validate(&bad, &labels, &s);
    assert!(v.iter().any(|x| x.kind == "spacing" || x.kind == "mark-overlap"), "{v:?}");
    assert!(!marks(&bad, &s).is_empty());
    let off = vec![pl(1, 0, 1.0, 1.0, 40.0, 40.0)];
    assert!(validate(&off, &labels, &s).iter().any(|x| x.kind == "mark-off-sheet" || x.kind == "out-of-bounds"));
}

// ---- fillers --------------------------------------------------------------------------

#[test]
fn extra_copies_of_required_labels_fill_leftover_space_only() {
    let mut a = label(1, 60.0, 40.0, 5);
    a.max_extra = 100;
    let labels = [a];
    let s = Settings::default();
    let l = optimize(&labels, &s).unwrap();
    assert_eq!(l.pages, 1, "extras never open a page");
    assert_eq!(l.stats.placed_required, 5);
    assert!(l.stats.placed_extra > 0);
    assert!(l.placements.len() as u32 <= 105);
    assert!(validate(&l.placements, &labels, &s).is_empty());
    assert!(l.placements.iter().filter(|p| p.required).all(|p| p.copy < 5));
    assert!(l.placements.iter().filter(|p| !p.required).all(|p| p.copy >= 5));
}

#[test]
fn max_extra_is_a_cap() {
    let mut a = label(1, 60.0, 40.0, 2);
    a.max_extra = 3;
    let l = optimize(&[a.clone()], &Settings::default()).unwrap();
    assert_eq!(l.stats.placed_extra, 3);
    let mut b = label(2, 30.0, 30.0, 4);
    b.required = false;
    let l = optimize(&[a, b], &Settings::default()).unwrap();
    assert!(l.placements.iter().filter(|p| p.label_id == 2).count() <= 4);
}

#[test]
fn fill_leftover_off_places_no_extras() {
    let mut a = label(1, 60.0, 40.0, 2);
    a.max_extra = 50;
    let mut b = label(2, 30.0, 30.0, 10);
    b.required = false;
    let mut s = Settings::default();
    s.fill_leftover = false;
    let l = optimize(&[a, b], &s).unwrap();
    assert_eq!(l.stats.placed_extra, 0);
    assert_eq!(l.placements.len(), 2);
}

#[test]
fn auto_fill_never_fills_less_area_than_list_order() {
    let a = label(1, 90.0, 60.0, 3);
    let mut big = label(2, 70.0, 50.0, 20);
    big.required = false;
    let mut small = label(3, 20.0, 15.0, 400);
    small.required = false;
    let labels = [a, big, small];
    let mut s = Settings::default();
    let manual = optimize(&labels, &s).unwrap();
    s.auto_fill = true;
    let auto = optimize(&labels, &s).unwrap();
    let area = |l: &Layout| l.placements.iter().filter(|p| !p.required).map(|p| p.w * p.h).sum::<f64>();
    assert!(area(&auto) >= area(&manual) - 1e-6, "{} vs {}", area(&auto), area(&manual));
    assert!(validate(&auto.placements, &labels, &s).is_empty());
    assert_eq!(auto.stats.placed_required, 3);
}

// ---- manual placement -------------------------------------------------------------------

#[test]
fn pinned_labels_stay_and_the_rest_is_packed_around_them() {
    let labels = [label(1, 60.0, 40.0, 12)];
    let s = Settings::default();
    let first = optimize(&labels, &s).unwrap();
    // pin one label at an unusual spot in the middle of the sheet
    let pin = Placement { label_id: 1, copy: 0, page: 0, x: 75.0, y: 120.0, w: 60.0, h: 40.0, rotated: false, required: true };
    let l = optimize_with_pins(&labels, &s, &[pin.clone()]).unwrap();
    assert!(l.placements.iter().any(|p| *p == pin));
    assert_eq!(l.placements.len(), 12);
    assert!(validate(&l.placements, &labels, &s).is_empty());
    assert!(l.pages >= 1 && first.pages >= 1);
    // all copies are unique
    let mut copies: Vec<u32> = l.placements.iter().map(|p| p.copy).collect();
    copies.sort();
    copies.dedup();
    assert_eq!(copies.len(), 12);
}

#[test]
fn invalid_pins_are_rejected() {
    let labels = [label(1, 60.0, 40.0, 2)];
    let a = pl(1, 0, 10.0, 10.0, 60.0, 40.0);
    let b = pl(1, 1, 30.0, 20.0, 60.0, 40.0);
    assert!(optimize_with_pins(&labels, &Settings::default(), &[a, b]).is_err());
}

#[test]
fn analyze_reports_problems_of_hand_edited_layouts() {
    let labels = [label(1, 60.0, 40.0, 2)];
    let s = Settings::default();
    let ok = analyze(&labels, &[pl(1, 0, 5.0, 5.0, 60.0, 40.0), pl(1, 1, 67.0, 5.0, 60.0, 40.0)], &s);
    assert!(ok.violations.is_empty());
    let bad = analyze(&labels, &[pl(1, 0, 5.0, 5.0, 60.0, 40.0), pl(1, 1, 40.0, 5.0, 60.0, 40.0)], &s);
    assert!(bad.violations.iter().any(|v| v.kind == "overlap"));
    assert_eq!(bad.pages, 1);
}

#[test]
fn outlines_cover_every_label_edge_and_shared_edges_appear_once() {
    let s = Settings { sheet: Sheet { margins: Margins::uniform(0.0), ..Sheet::a4() }, ..Settings::default() };
    let p = |x: f64| Placement { label_id: 1, copy: 0, page: 0, x, y: 0.0, w: 10.0, h: 10.0, rotated: false, required: true };
    let two_touching = layout_core::cuts::outlines(&[p(0.0), p(10.0)], &s);
    // 2 * 4 edges minus the one shared vertical edge
    assert_eq!(two_touching.len(), 7);
    let apart = layout_core::cuts::outlines(&[p(0.0), p(20.0)], &s);
    assert_eq!(apart.len(), 8);
}

// ---- white space overlapping the paper margin ---------------------------------------------

fn ws_label(id: u32, w: f64, h: f64, qty: u32, ws: Margins) -> LabelSpec {
    LabelSpec { whitespace: ws, ..label(id, w, h, qty) }
}

#[test]
fn label_white_space_may_overlap_the_margin_and_saves_a_sheet() {
    let s = Settings::default(); // 5 mm margins, 2 mm gaps: usable 200 x 287
    // Without white space 100 mm labels fit one per row (2 * 100 + 2 > 200).
    let plain = [label(1, 100.0, 100.0, 6)];
    let a = optimize(&plain, &s).unwrap();
    assert_eq!(a.pages, 3);
    // With 1 mm of blank space per side two fit across (202 = 200 + 1 + 1) and four per sheet.
    let roomy = [ws_label(1, 100.0, 100.0, 6, Margins::uniform(1.0))];
    let b = optimize(&roomy, &s).unwrap();
    assert_eq!(b.pages, 2, "{:?}", b.placements);
    assert!(validate(&b.placements, &roomy, &s).is_empty());
    let u = b.usable;
    assert!(b.placements.iter().any(|p| p.x < u.x - 0.5), "some label should use the left margin");
    for p in &b.placements {
        assert!(p.x >= u.x - 1.0 - 1e-6 && p.right_edge() <= u.right() + 1.0 + 1e-6);
        assert!(p.y >= u.y - 1.0 - 1e-6 && p.y + p.h <= u.bottom() + 1.0 + 1e-6);
    }
}

trait Edge { fn right_edge(&self) -> f64; }
impl Edge for Placement { fn right_edge(&self) -> f64 { self.x + self.w } }

#[test]
fn white_space_never_pushes_a_label_off_the_paper() {
    let s = Settings::default();
    let labels = [ws_label(1, 100.0, 100.0, 6, Margins::uniform(30.0))];
    let l = optimize(&labels, &s).unwrap();
    assert_eq!(l.overhang_limit, Margins::uniform(5.0));
    for p in &l.placements {
        assert!(p.x >= -1e-6 && p.y >= -1e-6 && p.x + p.w <= s.sheet.width + 1e-6 && p.y + p.h <= s.sheet.height + 1e-6);
    }
    assert!(validate(&l.placements, &labels, &s).is_empty());
}

#[test]
fn bleed_and_crop_marks_limit_the_overlap() {
    let mut s = Settings::default();
    s.bleed = 2.0;
    assert_eq!(s.overhang_limit(), Margins::uniform(3.0), "5 mm margin minus the 2 mm bleed that must stay on paper");
    s.bleed = 0.0;
    s.cut.mode = CutMode::CropMarks; // offset 1 + length 3 = 4 mm must stay on paper
    assert_eq!(s.overhang_limit(), Margins::uniform(1.0));
    s.cut.mode = CutMode::None;
    assert_eq!(s.overhang_limit(), Margins::uniform(5.0));
}

#[test]
fn white_space_follows_the_label_when_it_is_rotated() {
    let s = Settings::default();
    // Blank space only on the label's left side.
    let l = ws_label(1, 100.0, 50.0, 1, Margins { left: 3.0, ..Margins::default() });
    let labels = [l];
    let upright = |x: f64, y: f64| Placement { label_id: 1, copy: 0, page: 0, x, y, w: 100.0, h: 50.0, rotated: false, required: true };
    assert!(validate(&[upright(2.0, 5.0)], &labels, &s).is_empty(), "left side may reach 3 mm into the margin");
    assert!(!validate(&[upright(5.0, 2.0)], &labels, &s).is_empty(), "but not the top");
    // Turned 90° clockwise, the label's left side faces the top of the page.
    let turned = |x: f64, y: f64| Placement { label_id: 1, copy: 0, page: 0, x, y, w: 50.0, h: 100.0, rotated: true, required: true };
    assert!(validate(&[turned(5.0, 2.0)], &labels, &s).is_empty());
    assert!(!validate(&[turned(2.0, 5.0)], &labels, &s).is_empty());
    // Never beyond what the label really has.
    assert!(!validate(&[upright(1.9, 5.0)], &labels, &s).is_empty());
}

#[test]
fn a_label_that_only_fits_thanks_to_its_white_space_is_placed() {
    let s = Settings::default();
    let labels = [LabelSpec { can_rotate: false, ..ws_label(1, 205.0, 100.0, 2, Margins { left: 3.0, right: 3.0, ..Margins::default() }) }];
    let l = optimize(&labels, &s).unwrap();
    assert_eq!(l.placements.len(), 2);
    assert!(l.unplaced.is_empty());
    assert!(validate(&l.placements, &labels, &s).is_empty());
    // Without it the same label is too large.
    let plain = [LabelSpec { can_rotate: false, ..label(1, 205.0, 100.0, 2) }];
    assert_eq!(optimize(&plain, &s).unwrap().unplaced.len(), 2);
}

#[test]
fn full_cut_lines_and_overlap_work_together() {
    let mut s = with(CutMode::FullLines, 0.0);
    s.cut.thickness = 0.3;
    let labels = [ws_label(1, 98.0, 60.0, 8, Margins::uniform(10.0)), ws_label(2, 50.0, 30.0, 12, Margins::uniform(2.0))];
    let l = optimize(&labels, &s).unwrap();
    assert!(validate(&l.placements, &labels, &s).is_empty());
    assert_marks_clear(&l, &s);
}

#[test]
fn pinned_labels_may_sit_in_the_margin_and_are_kept() {
    let s = Settings::default();
    let labels = [ws_label(1, 100.0, 100.0, 4, Margins::uniform(1.0))];
    let pin = Placement { label_id: 1, copy: 0, page: 0, x: 4.0, y: 4.0, w: 100.0, h: 100.0, rotated: false, required: true };
    let l = optimize_with_pins(&labels, &s, &[pin.clone()]).unwrap();
    assert!(l.placements.iter().any(|p| p.label_id == 1 && p.copy == 0 && (p.x - 4.0).abs() < 1e-9 && (p.y - 4.0).abs() < 1e-9));
    assert!(validate(&l.placements, &labels, &s).is_empty());
    // A pin that reaches further than the label's white space is refused.
    let bad = Placement { x: 3.0, ..pin };
    assert!(optimize_with_pins(&labels, &s, &[bad]).is_err());
}

#[test]
fn old_label_json_without_white_space_still_loads() {
    let l: LabelSpec = serde_json::from_str(r#"{"id":1,"width":10,"height":10,"quantity":1,"canRotate":true,"required":true}"#).unwrap();
    assert_eq!(l.whitespace, Margins::default());
}

#[test]
fn outlines_are_not_drawn_in_the_paper_margin() {
    let s = Settings::default(); // 5 mm margins
    let u = s.sheet.usable();
    let pl = |x: f64, y: f64| Placement { label_id: 1, copy: 0, page: 0, x, y, w: 100.0, h: 100.0, rotated: false, required: true };
    // top-left label reaches 1 mm into the left and top margins
    let marks = layout_core::cuts::outlines(&[pl(u.x - 1.0, u.y - 1.0)], &s);
    for m in &marks {
        for (x, y) in [(m.x1, m.y1), (m.x2, m.y2)] {
            assert!(x >= u.x - 1e-6 && x <= u.right() + 1e-6 && y >= u.y - 1e-6 && y <= u.bottom() + 1e-6, "{m:?} leaves the margin box");
        }
    }
    // its left and top edges lie wholly in the margin: gone; right and bottom edges remain, trimmed to the box
    assert_eq!(marks.len(), 2, "{marks:?}");
    assert!(marks.iter().any(|m| m.y1 == m.y2 && (m.x1 - u.x).abs() < 1e-6));
    assert!(marks.iter().any(|m| m.x1 == m.x2 && (m.y1 - u.y).abs() < 1e-6));
    // a label inside the margins keeps all four edges
    assert_eq!(layout_core::cuts::outlines(&[pl(u.x + 10.0, u.y + 10.0)], &s).len(), 4);
    // a label flush with the margin line keeps its edge on that line
    assert_eq!(layout_core::cuts::outlines(&[pl(u.x, u.y)], &s).len(), 4);
}

#[test]
fn hide_in_margins_clips_cut_lines_and_crop_marks_to_the_printable_box() {
    let mut s = Settings::default();
    s.sheet.margins = Margins::uniform(2.0);
    s.sheet.printer_margins = Margins::uniform(6.0);
    s.sheet.respect_printer_area = true; // printable box starts at 6 mm
    let area = s.sheet.usable();
    let pl = |x: f64, y: f64, c: u32| Placement { label_id: 1, copy: c, page: 0, x, y, w: 60.0, h: 40.0, rotated: false, required: true };
    let placements = [pl(area.x, area.y, 0), pl(area.x + 62.0, area.y, 1)];
    for mode in [CutMode::Separators, CutMode::CropMarks, CutMode::FullLines] {
        s.cut.mode = mode;
        s.cut.hide_in_margins = false;
        let all = marks(&placements, &s);
        assert!(all.iter().any(|m| m.x1.min(m.x2) < area.x - 0.01 || m.y1.min(m.y2) < area.y - 0.01), "{mode:?}: the unclipped marks should reach the margin");
        s.cut.hide_in_margins = true;
        let clipped = marks(&placements, &s);
        assert!(!clipped.is_empty(), "{mode:?}");
        for m in &clipped {
            for (x, y) in [(m.x1, m.y1), (m.x2, m.y2)] {
                assert!(x >= area.x - 1e-6 && x <= area.right() + 1e-6 && y >= area.y - 1e-6 && y <= area.bottom() + 1e-6, "{mode:?}: {m:?}");
            }
        }
    }
}
