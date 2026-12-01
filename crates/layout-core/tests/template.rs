//! Label template recommendations.

use layout_core::*;

fn req(min_w: f64, max_w: f64, min_h: f64, max_h: f64, ws: Margins) -> TemplateRequest {
    TemplateRequest { min_w, max_w, min_h, max_h, whitespace: ws, ratio: None }
}

/// Independent check, without the validator: every label inside the paper, inside its allowed
/// reach into the margins, and no two closer than the gap.
fn assert_sound(o: &TemplateOption, s: &Settings, ws: Margins) {
    let u = s.usable();
    let e = s.overhang(&ws, o.rotated);
    assert_eq!(o.placements.len() as u32, o.cols * o.rows);
    assert_eq!(o.per_sheet, o.cols * o.rows);
    for p in &o.placements {
        assert!(p.x >= u.x - e.left - 1e-6 && p.y >= u.y - e.top - 1e-6, "{p:?}");
        assert!(p.x + p.w <= u.right() + e.right + 1e-6 && p.y + p.h <= u.bottom() + e.bottom + 1e-6, "{p:?}");
        assert!(p.x >= -1e-6 && p.y >= -1e-6 && p.x + p.w <= s.sheet.width + 1e-6 && p.y + p.h <= s.sheet.height + 1e-6);
        assert_eq!(p.rotated, o.rotated);
        assert!((if o.rotated { (p.h, p.w) } else { (p.w, p.h) }) == (o.width, o.height));
    }
    for (i, a) in o.placements.iter().enumerate() {
        for b in &o.placements[i + 1..] {
            let gx = (b.x - (a.x + a.w)).max(a.x - (b.x + b.w));
            let gy = (b.y - (a.y + a.h)).max(a.y - (b.y + b.h));
            assert!(gx >= s.gap_x() - 1e-6 || gy >= s.gap_y() - 1e-6, "too close: {a:?} {b:?}");
        }
    }
}

#[test]
fn white_space_lets_a_label_grow_by_what_the_margins_give() {
    let s = Settings::default(); // usable 200 x 287, gap 2
    // Two 90..100 mm columns: without white space (200 - 2) / 2 = 99 mm.
    let plain = recommend(&s, &req(90.0, 100.0, 90.0, 100.0, Margins::default())).unwrap();
    let best = &plain.options[0];
    assert_eq!((best.cols, best.width), (2, 99.0));
    // 1 mm of white space on each side lets the outer labels reach 2 mm into the margins: 100 mm.
    let ws = Margins::uniform(1.0);
    let r = recommend(&s, &req(90.0, 100.0, 90.0, 100.0, ws)).unwrap();
    let best = &r.options[0];
    assert_eq!((best.cols, best.width), (2, 100.0));
    assert!(best.paper_utilization > plain.options[0].paper_utilization);
    assert!(best.margin_use.left > 0.9 && best.margin_use.right > 0.9, "{:?}", best.margin_use);
    assert_sound(best, &s, ws);
    // the comparison figure is the no-white-space result
    assert_eq!(r.plain_best_count, plain.options.iter().map(|o| o.per_sheet).max().unwrap());
}

#[test]
fn a_fixed_size_gets_the_most_labels_the_margins_allow() {
    let s = Settings::default();
    // 100 x 100 mm labels: one per row without white space, two with 1 mm each side.
    let none = recommend(&s, &req(100.0, 100.0, 100.0, 100.0, Margins::default())).unwrap();
    assert_eq!(none.options.iter().map(|o| o.per_sheet).max(), Some(2));
    let some = recommend(&s, &req(100.0, 100.0, 100.0, 100.0, Margins::uniform(1.0))).unwrap();
    assert_eq!(some.options.iter().map(|o| o.per_sheet).max(), Some(4));
    assert_eq!(some.plain_best_count, 2);
}

#[test]
fn grids_are_centred_when_no_margin_is_needed() {
    let s = Settings::default();
    let r = recommend(&s, &req(50.0, 50.0, 50.0, 50.0, Margins::default())).unwrap();
    let o = r.options.iter().find(|o| o.cols == 3 && o.rows == 5 && !o.rotated).unwrap();
    // 3 x 50 + 2 x 2 = 154 of 200 mm: no reach into the margin, centred
    assert_eq!(o.margin_use, Margins::default());
    let left = o.placements.iter().map(|p| p.x).fold(f64::MAX, f64::min);
    let right = o.placements.iter().map(|p| p.x + p.w).fold(0.0, f64::max);
    assert!((left - 5.0 - (205.0 - right)).abs() < 1e-9);
    // with 3 mm of white space a fourth column fits (206 = 200 + 3 + 3), reaching 3 mm into each margin
    let r = recommend(&s, &req(50.0, 50.0, 50.0, 50.0, Margins::uniform(3.0))).unwrap();
    let o = r.options.iter().find(|o| o.cols == 4 && !o.rotated).unwrap();
    assert!((o.margin_use.left - 3.0).abs() < 1e-9 && (o.margin_use.right - 3.0).abs() < 1e-9);
}

#[test]
fn white_space_only_counts_for_the_sides_that_have_it() {
    let s = Settings::default();
    let ws = Margins { left: 2.0, ..Margins::default() };
    let r = recommend(&s, &req(99.0, 101.0, 90.0, 100.0, ws)).unwrap();
    let best = &r.options[0];
    // 2 mm available only on the left: (200 + 2 - 2) / 2 = 100
    assert_eq!(best.width, 100.0);
    assert!((best.margin_use.left - 2.0).abs() < 1e-9 && best.margin_use.right == 0.0);
    assert_sound(best, &s, ws);
}

#[test]
fn turned_labels_are_offered_and_use_the_rotated_white_space() {
    let s = Settings::default();
    // 60 wide x 280 high only fits upright; 280 x 60 only fits turned.
    let ws = Margins { left: 1.0, ..Margins::default() };
    let r = recommend(&s, &req(40.0, 60.0, 100.0, 280.0, ws)).unwrap();
    assert!(r.options.iter().any(|o| o.rotated), "turned options exist");
    for o in &r.options { assert_sound(o, &s, ws); }
    let mut no_rot = s.clone();
    no_rot.allow_rotation = false;
    let r2 = recommend(&no_rot, &req(40.0, 60.0, 100.0, 280.0, ws)).unwrap();
    assert!(r2.options.iter().all(|o| !o.rotated));
}

#[test]
fn every_option_is_valid_in_every_cut_mode_and_with_bleed() {
    for mode in [CutMode::None, CutMode::Separators, CutMode::CropMarks, CutMode::FullLines] {
        for bleed in [0.0, 1.5] {
            let mut s = Settings::default();
            s.cut.mode = mode;
            s.bleed = bleed;
            for ws in [Margins::default(), Margins::uniform(2.0), Margins { top: 3.0, right: 0.5, bottom: 0.0, left: 4.0 }, Margins::uniform(30.0)] {
                let r = recommend(&s, &req(30.0, 120.0, 20.0, 150.0, ws)).unwrap();
                assert!(!r.options.is_empty(), "{mode:?} {bleed}");
                assert!(r.warnings.is_empty(), "{mode:?}: {:?}", r.warnings);
                for o in &r.options {
                    assert_sound(o, &s, ws);
                    let spec = LabelSpec { id: 1, width: o.width, height: o.height, quantity: o.per_sheet, can_rotate: true, required: true, max_extra: 0, whitespace: ws };
                    assert!(validate(&o.placements, &[spec], &s).is_empty(), "{mode:?} bleed {bleed} {o:?}");
                }
            }
        }
    }
}

#[test]
fn options_respect_the_requested_ranges_and_are_ranked() {
    let s = Settings::default();
    let r = recommend(&s, &req(35.0, 80.0, 25.0, 60.0, Margins::uniform(1.0))).unwrap();
    assert!(r.options.len() > 3);
    for o in &r.options {
        let (w, h) = (o.width, o.height);
        assert!((35.0 - 1e-9..=80.0 + 1e-9).contains(&w) && (25.0 - 1e-9..=60.0 + 1e-9).contains(&h), "{w} x {h}");
    }
    for pair in r.options.windows(2) {
        assert!(pair[0].paper_utilization >= pair[1].paper_utilization - 1e-9, "ranked by paper used");
    }
    // no two options are the same grid of the same size
    let mut keys: Vec<_> = r.options.iter().map(|o| ((o.width * 100.0) as i64, (o.height * 100.0) as i64, o.cols, o.rows, o.rotated)).collect();
    let n = keys.len();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), n);
}

#[test]
fn bad_input_is_explained() {
    let s = Settings::default();
    assert!(recommend(&s, &req(80.0, 40.0, 30.0, 60.0, Margins::default())).unwrap_err().contains("smallest"));
    assert!(recommend(&s, &req(0.0, 40.0, 30.0, 60.0, Margins::default())).is_err());
    let r = recommend(&s, &req(500.0, 600.0, 500.0, 600.0, Margins::default())).unwrap();
    assert!(r.options.is_empty() && !r.warnings.is_empty());
}

#[test]
fn request_json_from_the_ui_parses_with_defaults() {
    let r: TemplateRequest = serde_json::from_str(r#"{"minW":40,"maxW":80}"#).unwrap();
    assert_eq!((r.min_w, r.max_w, r.min_h), (40.0, 80.0, 30.0));
}

#[test]
fn a_locked_ratio_is_kept_by_every_option_and_stays_in_range() {
    let s = Settings::default();
    for ratio in [1.0, 1.5, 0.5] {
        let r = TemplateRequest { ratio: Some(ratio), ..req(30.0, 100.0, 20.0, 100.0, Margins::uniform(1.0)) };
        let rep = recommend(&s, &r).unwrap();
        assert!(!rep.options.is_empty(), "ratio {ratio}");
        for o in &rep.options {
            assert!((o.width / o.height - ratio).abs() < 0.01 * ratio, "{ratio}: {}x{}", o.width, o.height);
            assert!(o.width >= 30.0 - 1e-6 && o.width <= 100.0 + 1e-6 && o.height >= 20.0 - 1e-6 && o.height <= 100.0 + 1e-6);
            assert_sound(o, &s, Margins::uniform(1.0));
        }
    }
}

#[test]
fn a_locked_ratio_gives_square_labels_even_when_the_ranges_would_not() {
    let s = Settings::default(); // usable 200 x 287
    let free = recommend(&s, &req(40.0, 100.0, 30.0, 100.0, Margins::default())).unwrap();
    assert!(free.options.iter().any(|o| (o.width - o.height).abs() > 1.0));
    let r = TemplateRequest { ratio: Some(1.0), ..req(40.0, 100.0, 30.0, 100.0, Margins::default()) };
    let sq = recommend(&s, &r).unwrap();
    assert!(sq.options.iter().all(|o| (o.width - o.height).abs() < 0.02), "{:?}", sq.options.iter().map(|o| (o.width, o.height)).collect::<Vec<_>>());
    // 2 columns of 99 mm squares are the biggest that fit across 200 mm
    assert!(sq.options.iter().any(|o| o.cols == 2 && o.width == 99.0));
}

#[test]
fn a_locked_ratio_is_validated_and_turned_labels_keep_it() {
    let s = Settings::default();
    let bad = TemplateRequest { ratio: Some(0.0), ..req(40.0, 100.0, 30.0, 100.0, Margins::default()) };
    assert!(recommend(&s, &bad).is_err());
    let wide = TemplateRequest { ratio: Some(2.0), ..req(40.0, 150.0, 20.0, 150.0, Margins::default()) };
    let rep = recommend(&s, &wide).unwrap();
    assert!(rep.options.iter().any(|o| o.rotated), "turned options should be offered");
    for o in &rep.options { assert!((o.width / o.height - 2.0).abs() < 0.02); }
}
