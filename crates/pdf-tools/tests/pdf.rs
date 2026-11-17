use lopdf::Document;
use pdf_tools::testutil::{make_label_pdf, SampleSpec};
use pdf_tools::*;
use std::path::{Path, PathBuf};
use std::process::Command;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("labellayout-tests-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

fn write(spec: &SampleSpec, name: &str) -> PathBuf {
    let p = tmp(name);
    make_label_pdf(spec).save(&p).unwrap();
    p
}

fn near(a: f64, b: f64) { assert!((a - b).abs() < 0.01, "{a} vs {b}"); }

fn blue() -> (f32, f32, f32) { (0.2, 0.6, 0.9) }

/// Lays placements out on a non-overlapping 3-column grid of 68 mm cells.
fn grid(n: usize) -> (f64, f64) { (5.0 + 68.0 * (n % 3) as f64, 5.0 + 68.0 * (n / 3) as f64) }

#[test]
fn detects_physical_size_in_mm() {
    for (i, (w, h)) in [(60.0, 40.0), (80.0, 50.0), (40.0, 30.0), (100.0, 148.0)].into_iter().enumerate() {
        let info = inspect_file(&write(&SampleSpec::new("a", w, h, blue()), &format!("size{i}.pdf"))).unwrap();
        near(info.width_mm, w);
        near(info.height_mm, h);
        assert_eq!(info.page_count, 1);
        assert!(info.warnings.is_empty());
    }
}

#[test]
fn page_rotation_swaps_dimensions() {
    for (rot, swapped) in [(0, false), (90, true), (180, false), (270, true), (-90, true), (450, true)] {
        let mut s = SampleSpec::new("r", 60.0, 40.0, blue());
        s.rotate = rot;
        let info = inspect_file(&write(&s, &format!("rot-dim{rot}.pdf"))).unwrap();
        let (w, h) = if swapped { (40.0, 60.0) } else { (60.0, 40.0) };
        near(info.width_mm, w);
        near(info.height_mm, h);
        assert_eq!(info.rotation as i64, rot.rem_euclid(360));
    }
}

#[test]
fn cropbox_and_userunit_are_respected() {
    let mut s = SampleSpec::new("c", 100.0, 80.0, blue());
    s.crop_pt = Some([10.0, 10.0, 10.0 + 60.0 * 72.0 / 25.4, 10.0 + 40.0 * 72.0 / 25.4]);
    let info = inspect_file(&write(&s, "crop.pdf")).unwrap();
    near(info.width_mm, 60.0);
    near(info.height_mm, 40.0);
    assert_eq!(info.box_source, "CropBox");

    let mut u = SampleSpec::new("u", 60.0, 40.0, blue());
    u.user_unit = Some(2.0);
    let info = inspect_file(&write(&u, "uu.pdf")).unwrap();
    near(info.width_mm, 120.0);
    assert!(info.warnings.iter().any(|w| w.contains("UserUnit")));
}

#[test]
fn multipage_pdfs_warn_and_bad_files_error() {
    let mut s = SampleSpec::new("m", 60.0, 40.0, blue());
    s.extra_pages = 2;
    let info = inspect_file(&write(&s, "multi.pdf")).unwrap();
    assert_eq!(info.page_count, 3);
    assert!(info.warnings.iter().any(|w| w.contains("3 pages")));

    let bad = tmp("bad.pdf");
    std::fs::write(&bad, b"definitely not a pdf").unwrap();
    assert!(inspect_file(&bad).is_err());
    assert!(inspect_file(Path::new("/no/such/file.pdf")).is_err());
}

fn a4_input(labels: Vec<ComposeLabel>, placements: Vec<PlacementIn>, pages: u32) -> ComposeInput {
    ComposeInput { sheet_w_mm: 210.0, sheet_h_mm: 297.0, pages, labels, placements }
}

fn label(id: u32, path: PathBuf, w: f64, h: f64) -> ComposeLabel {
    ComposeLabel { id, path, cell_w_mm: w, cell_h_mm: h }
}

fn subtype_count(doc: &Document, name: &[u8]) -> usize {
    doc.objects.values().filter(|o| matches!(o, lopdf::Object::Stream(s) if s.dict.get(b"Subtype").ok().and_then(|v| v.as_name().ok()) == Some(name))).count()
}

#[test]
fn export_has_correct_sheet_size_labels_and_vector_content() {
    let a = write(&SampleSpec::new("A", 60.0, 40.0, (0.9, 0.3, 0.3)), "a.pdf");
    let b = write(&SampleSpec::new("B", 80.0, 50.0, (0.3, 0.9, 0.3)), "b.pdf");
    let input = a4_input(
        vec![label(1, a, 60.0, 40.0), label(2, b, 80.0, 50.0)],
        vec![
            PlacementIn { label_id: 1, page: 0, x: 5.0, y: 5.0, w: 60.0, h: 40.0, rotated: false },
            PlacementIn { label_id: 1, page: 0, x: 67.0, y: 5.0, w: 40.0, h: 60.0, rotated: true },
            PlacementIn { label_id: 2, page: 0, x: 5.0, y: 67.0, w: 80.0, h: 50.0, rotated: false },
            PlacementIn { label_id: 2, page: 1, x: 125.0, y: 240.0, w: 80.0, h: 50.0, rotated: false },
        ],
        2,
    );
    let out = tmp("out.pdf");
    let report = compose(&input, &out).unwrap();
    assert_eq!((report.pages, report.placements), (2, 4));
    assert!(report.checks.iter().any(|c| c.contains("byte-identical")));

    let doc = Document::load(&out).unwrap();
    assert_eq!(doc.get_pages().len(), 2);
    let info = inspect_file(&out).unwrap();
    near(info.width_mm, 210.0);
    near(info.height_mm, 297.0);
    assert_eq!(subtype_count(&doc, b"Image"), 0, "no raster images introduced");
    assert_eq!(subtype_count(&doc, b"Form"), 2, "one shared form per label");
}

#[test]
fn every_source_rotation_and_placement_rotation_is_placed_exactly() {
    let mut labels = vec![];
    let mut placements = vec![];
    for (i, rot) in [0i64, 90, 180, 270].into_iter().enumerate() {
        let mut s = SampleSpec::new("R", 60.0, 40.0, blue());
        s.rotate = rot;
        let (lw, lh) = if rot % 180 == 90 { (40.0, 60.0) } else { (60.0, 40.0) };
        labels.push(label(i as u32, write(&s, &format!("rot{rot}.pdf")), lw, lh));
        for rotated in [false, true] {
            let (w, h) = if rotated { (lh, lw) } else { (lw, lh) };
            let (x, y) = grid(placements.len());
            placements.push(PlacementIn { label_id: i as u32, page: 0, x, y, w, h, rotated });
        }
    }
    let report = compose(&a4_input(labels, placements, 1), &tmp("rots.pdf")).unwrap();
    assert_eq!(report.placements, 8);
}

#[test]
fn mismatched_placements_are_refused_not_scaled() {
    let a = write(&SampleSpec::new("A", 60.0, 40.0, blue()), "scale.pdf");
    let input = a4_input(
        vec![label(1, a, 60.0, 40.0)],
        vec![PlacementIn { label_id: 1, page: 0, x: 5.0, y: 5.0, w: 50.0, h: 40.0, rotated: false }],
        1,
    );
    assert!(matches!(compose(&input, &tmp("refused.pdf")), Err(PdfError::Invalid(_))));
}

#[test]
fn verification_detects_a_wrong_layout() {
    let a = write(&SampleSpec::new("A", 60.0, 40.0, blue()), "v.pdf");
    let mut input = a4_input(
        vec![label(1, a, 60.0, 40.0)],
        vec![PlacementIn { label_id: 1, page: 0, x: 5.0, y: 5.0, w: 60.0, h: 40.0, rotated: false }],
        1,
    );
    let out = tmp("v-out.pdf");
    compose(&input, &out).unwrap();
    assert!(verify_export(&out, &input).is_ok());
    input.placements[0].x = 6.0; // the file no longer matches this claimed layout
    assert!(matches!(verify_export(&out, &input), Err(PdfError::Verification(_))));
    input.placements[0].x = 5.0;
    input.sheet_w_mm = 200.0;
    assert!(matches!(verify_export(&out, &input), Err(PdfError::Verification(_))));
}

#[test]
fn size_override_centres_and_clips_without_scaling() {
    let a = write(&SampleSpec::new("A", 70.0, 50.0, blue()), "ovr.pdf");
    // The user says the real label is 60x40: 5 mm of bleed is cropped on each side.
    let input = a4_input(
        vec![label(1, a, 60.0, 40.0)],
        vec![PlacementIn { label_id: 1, page: 0, x: 10.0, y: 10.0, w: 60.0, h: 40.0, rotated: false }],
        1,
    );
    let out = tmp("ovr-out.pdf");
    compose(&input, &out).unwrap();
    let doc = Document::load(&out).unwrap();
    let page = *doc.get_pages().values().next().unwrap();
    let text = String::from_utf8_lossy(&doc.get_page_content(page).unwrap()).to_string();
    assert!(text.contains("re W n"), "expected a clip to the cell:\n{text}");
}

/// Ground truth for orientation: render the exported PDF and look at pixels.
/// Skipped automatically when pdftoppm (poppler) is not installed.
#[test]
fn rendered_orientation_is_correct() {
    if Command::new("pdftoppm").arg("-v").output().is_err() {
        eprintln!("pdftoppm not available; skipping render test");
        return;
    }
    let dpi = 100.0;
    let px = |mm: f64| (mm / 25.4 * dpi) as usize;
    let mut labels = vec![];
    let mut placements = vec![];
    for (i, rot) in [0i64, 90, 180, 270].into_iter().enumerate() {
        let mut s = SampleSpec::new("", 60.0, 40.0, (1.0, 1.0, 1.0));
        s.rotate = rot;
        s.marker = true;
        let (w, h) = if rot % 180 == 90 { (40.0, 60.0) } else { (60.0, 40.0) };
        labels.push(label(i as u32, write(&s, &format!("mk{rot}.pdf")), w, h));
        for rotated in [false, true] {
            let (pw, ph) = if rotated { (h, w) } else { (w, h) };
            let (x, y) = grid(placements.len());
            placements.push(PlacementIn { label_id: i as u32, page: 0, x, y, w: pw, h: ph, rotated });
        }
    }
    let out = tmp("render.pdf");
    compose(&a4_input(labels, placements.clone(), 1), &out).unwrap();
    let base = tmp("render-out");
    let status = Command::new("pdftoppm").args(["-r", "100", "-f", "1", "-l", "1", "-singlefile"])
        .arg(&out).arg(&base).status().unwrap();
    assert!(status.success());
    let ppm = std::fs::read(base.with_extension("ppm")).unwrap();
    // minimal P6 parser
    let mut it = ppm.splitn(4, |b| b.is_ascii_whitespace());
    assert_eq!(it.next().unwrap(), b"P6");
    let width: usize = String::from_utf8_lossy(it.next().unwrap()).parse().unwrap();
    let _height: usize = String::from_utf8_lossy(it.next().unwrap()).parse().unwrap();
    let rest = it.next().unwrap();
    let data = &rest[rest.iter().position(|b| b.is_ascii_whitespace()).unwrap() + 1..]; // skip maxval
    let pixel = |x: usize, y: usize| { let o = (y * width + x) * 3; (data[o], data[o + 1], data[o + 2]) };
    let is_red = |p: (u8, u8, u8)| p.0 > 200 && p.1 < 60 && p.2 < 60;

    for p in &placements {
        // The visible top-left of an unrotated label stays top-left; a 90° clockwise
        // turn moves it to the top-right.
        let (mx, my) = if p.rotated { (p.x + p.w - 2.0, p.y + 2.0) } else { (p.x + 2.0, p.y + 2.0) };
        assert!(is_red(pixel(px(mx), px(my))), "marker not at expected corner for {p:?}");
        let others = [(p.x + 2.0, p.y + p.h - 2.0), (p.x + p.w - 2.0, p.y + p.h - 2.0),
                      if p.rotated { (p.x + 2.0, p.y + 2.0) } else { (p.x + p.w - 2.0, p.y + 2.0) }];
        for (ox, oy) in others {
            assert!(!is_red(pixel(px(ox), px(oy))), "unexpected marker at ({ox},{oy}) for {p:?}");
        }
    }
}
