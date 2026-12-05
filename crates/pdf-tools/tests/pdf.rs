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
    ComposeInput { sheet_w_mm: 210.0, sheet_h_mm: 297.0, pages, labels, placements, ..Default::default() }
}

fn label(id: u32, path: PathBuf, w: f64, h: f64) -> ComposeLabel {
    ComposeLabel { id, path, cell_w_mm: w, cell_h_mm: h, ..Default::default() }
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

/// False (test skipped) without poppler; with `CI` set a missing tool fails the test instead.
fn have_pdftoppm() -> bool {
    let ok = Command::new("pdftoppm").arg("-v").output().is_ok();
    if !ok {
        assert!(std::env::var_os("CI").is_none(), "pdftoppm is required in CI: the render tests must not be skipped");
        eprintln!("pdftoppm not available; skipping render test");
    }
    ok
}

/// Ground truth for orientation: render the exported PDF and look at pixels.
/// Skipped automatically when pdftoppm (poppler) is not installed.
#[test]
fn rendered_orientation_is_correct() {
    if !have_pdftoppm() { return; }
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

// ---- round 2: cutting marks, bleed, summary page -------------------------------------------

fn marked_input(path: PathBuf, bleed: f64) -> ComposeInput {
    let mut input = a4_input(
        vec![label(1, path, 60.0, 40.0)],
        vec![PlacementIn { label_id: 1, page: 0, x: 20.0, y: 20.0, w: 60.0, h: 40.0, rotated: false }],
        1,
    );
    input.bleed_mm = bleed;
    input.mark_width_mm = 0.2;
    input.mark_rgb = [1.0, 0.0, 0.0];
    // crop marks around the trim rectangle (20,20)-(80,60): offset 1 + bleed, length 3
    let (o0, o1) = (1.0 + bleed, 4.0 + bleed);
    for (cx, dx) in [(20.0, -1.0), (80.0, 1.0)] {
        for (cy, dy) in [(20.0, -1.0), (60.0, 1.0)] {
            input.marks.push(MarkIn { page: 0, x1: cx + dx * o0, y1: cy, x2: cx + dx * o1, y2: cy });
            input.marks.push(MarkIn { page: 0, x1: cx, y1: cy + dy * o0, x2: cx, y2: cy + dy * o1 });
        }
    }
    input
}

#[test]
fn cutting_marks_are_drawn_and_verified_from_the_written_file() {
    let a = write(&SampleSpec::new("A", 60.0, 40.0, (0.9, 0.3, 0.3)), "marks.pdf");
    let input = marked_input(a, 0.0);
    let out = tmp("marks-out.pdf");
    let report = compose(&input, &out).unwrap();
    assert!(report.checks.iter().any(|c| c.contains("8 cutting mark")), "{:?}", report.checks);
    // The same file no longer verifies if the plan says a mark belongs elsewhere or is missing.
    let mut moved = input.clone();
    moved.marks[0].x1 += 1.0;
    assert!(verify_export(&out, &moved).is_err());
    let mut fewer = input.clone();
    fewer.marks.pop();
    assert!(verify_export(&out, &fewer).is_err());
    let mut thicker = input.clone();
    thicker.mark_width_mm = 0.5;
    assert!(verify_export(&out, &thicker).is_err());
    assert!(verify_export(&out, &input).is_ok());
}

#[test]
fn marks_render_where_planned_and_not_over_the_artwork() {
    if !have_pdftoppm() { return; }
    let mut spec = SampleSpec::new("A", 60.0, 40.0, (1.0, 1.0, 1.0));
    spec.marker = false;
    let a = write(&spec, "marks-render.pdf");
    let input = marked_input(a, 0.0);
    let out = tmp("marks-render-out.pdf");
    compose(&input, &out).unwrap();
    let base = tmp("marks-render");
    assert!(Command::new("pdftoppm").args(["-r", "200", "-singlefile"]).arg(&out).arg(&base).status().unwrap().success());
    let ppm = std::fs::read(base.with_extension("ppm")).unwrap();
    let mut it = ppm.splitn(4, |b| b.is_ascii_whitespace());
    it.next();
    let width: usize = String::from_utf8_lossy(it.next().unwrap()).parse().unwrap();
    it.next();
    let rest = it.next().unwrap();
    let data = &rest[rest.iter().position(|b| b.is_ascii_whitespace()).unwrap() + 1..];
    let px = |mm: f64| (mm / 25.4 * 200.0).round() as usize;
    let red = |x: f64, y: f64| { let o = (px(y) * width + px(x)) * 3; data[o] > 200 && data[o + 1] < 80 && data[o + 2] < 80 };
    // middle of the left tick on the top edge (x 16..19, y 20) and of the tick above the top-left corner
    assert!(red(17.5, 20.0));
    assert!(red(20.0, 17.5));
    // ...but no mark inside the trim area and none in the gap diagonal to a corner
    assert!(!red(30.0, 30.0));
    assert!(!red(17.5, 17.5));
}

#[test]
fn bleed_extends_the_artwork_clip_box_without_moving_the_trim() {
    let a = write(&SampleSpec::new("A", 60.0, 40.0, (0.9, 0.3, 0.3)), "bleed.pdf");
    let input = marked_input(a, 3.0);
    let out = tmp("bleed-out.pdf");
    let report = compose(&input, &out).unwrap();
    assert!(report.checks.iter().any(|c| c.contains("3 mm bleed")), "{:?}", report.checks);
    let doc = Document::load(&out).unwrap();
    let form = doc.objects.values().filter_map(|o| o.as_stream().ok())
        .find(|s| s.dict.get(b"Subtype").ok().and_then(|v| v.as_name().ok()) == Some(b"Form")).unwrap();
    let bbox: Vec<f64> = form.dict.get(b"BBox").unwrap().as_array().unwrap().iter().map(|o| o.as_float().unwrap() as f64).collect();
    let pt = |mm: f64| mm * 72.0 / 25.4;
    near((bbox[2] - bbox[0]) / pt(1.0), 66.0);
    near((bbox[3] - bbox[1]) / pt(1.0), 46.0);
    // a bleed that the plan does not know about fails verification
    let mut other = input.clone();
    other.bleed_mm = 0.0;
    assert!(verify_export(&out, &other).is_err());
}

#[test]
fn summary_page_is_appended_and_carries_no_artwork() {
    let a = write(&SampleSpec::new("A", 60.0, 40.0, (0.9, 0.3, 0.3)), "sum.pdf");
    let mut input = marked_input(a, 0.0);
    input.marks.clear();
    input.summary = Some(vec!["Layout summary (äöü)".into(), "# Sheet 1".into(), "Label A (x) \\ 3".into()]);
    let out = tmp("sum-out.pdf");
    let report = compose(&input, &out).unwrap();
    assert!(report.checks.iter().any(|c| c.contains("summary page")));
    let doc = Document::load(&out).unwrap();
    assert_eq!(doc.get_pages().len(), 2);
    let text = doc.extract_text(&[2]).unwrap();
    assert!(text.contains("Sheet 1"), "{text:?}");
    assert_eq!(report.pages, 1, "the summary is not counted as a sheet");
}

#[test]
fn label_outlines_are_drawn_on_the_trim_edges_and_verified() {
    let a = write(&SampleSpec::new("A", 60.0, 40.0, (0.9, 0.3, 0.3)), "outline.pdf");
    let mut input = marked_input(a, 0.0);
    input.marks.clear();
    for (x1, y1, x2, y2) in [(20.0, 20.0, 80.0, 20.0), (20.0, 60.0, 80.0, 60.0), (20.0, 20.0, 20.0, 60.0), (80.0, 20.0, 80.0, 60.0)] {
        input.marks.push(MarkIn { page: 0, x1, y1, x2, y2 });
    }
    let out = tmp("outline-out.pdf");
    let report = compose(&input, &out).unwrap();
    assert!(report.checks.iter().any(|c| c.contains("4 cutting mark")), "{:?}", report.checks);
}

#[test]
fn hiding_ink_in_the_margins_clips_every_sheet_and_is_verified() {
    let a = write(&SampleSpec::new("A", 60.0, 40.0, (0.9, 0.3, 0.3)), "clip.pdf");
    let mut input = marked_input(a, 0.0);
    input.clip_mm = Some([25.0, 25.0, 160.0, 247.0]);
    let out = tmp("clip-out.pdf");
    let report = compose(&input, &out).unwrap();
    assert!(report.checks.iter().any(|c| c.contains("nothing is printed in the margins")), "{:?}", report.checks);
    // read the clip back from the written file
    let doc = lopdf::Document::load(&out).unwrap();
    let page = *doc.get_pages().values().next().unwrap();
    let ops = doc.get_and_decode_page_content(page).unwrap().operations;
    assert_eq!(ops[0].operator, "q");
    assert_eq!(ops[1].operator, "re");
    let r: Vec<f64> = ops[1].operands.iter().map(|o| o.as_float().map(|f| f as f64).or_else(|_| o.as_i64().map(|i| i as f64)).unwrap()).collect();
    let pt = 72.0 / 25.4;
    for (got, want) in r.iter().zip([25.0 * pt, (297.0 - 272.0) * pt, 160.0 * pt, 247.0 * pt]) { assert!((got - want).abs() < 0.01, "{r:?}"); }
    assert_eq!((ops[2].operator.as_str(), ops[3].operator.as_str()), ("W", "n"));
    assert_eq!(ops.last().unwrap().operator, "Q");
    // the verifier notices a clip that does not match the request
    let mut other = input.clone();
    other.clip_mm = Some([10.0, 10.0, 100.0, 100.0]);
    assert!(pdf_tools::verify_export(&out, &other).is_err());
    // and a file without the clip
    let mut plain = input.clone();
    plain.clip_mm = None;
    let out2 = tmp("clip-none.pdf");
    compose(&plain, &out2).unwrap();
    assert!(pdf_tools::verify_export(&out2, &input).is_err());
}

/// A label exported with layers (Illustrator keeps hidden ones in the file) must keep them
/// hidden: losing the catalog's layer settings prints every hidden layer.
#[test]
fn hidden_layers_stay_hidden() {
    use lopdf::{dictionary, Object};
    let d = std::env::temp_dir().join(format!("labellayout-layers-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let src = d.join("layered.pdf");
    let mut doc = make_label_pdf(&SampleSpec::new("A", 60.0, 40.0, (0.9, 0.3, 0.3)));
    let shown = doc.add_object(dictionary! { "Type" => "OCG", "Name" => Object::string_literal("shown") });
    let hidden = doc.add_object(dictionary! { "Type" => "OCG", "Name" => Object::string_literal("hidden") });
    let root = doc.trailer.get(b"Root").unwrap().as_reference().unwrap();
    doc.get_object_mut(root).unwrap().as_dict_mut().unwrap().set("OCProperties", dictionary! {
        "OCGs" => vec![shown.into(), hidden.into()],
        "D" => dictionary! { "OFF" => vec![hidden.into()] },
    });
    // the page refers to the hidden layer, as marked content in a real layered PDF does
    let page = *doc.get_pages().values().next().unwrap();
    let res = doc.get_dictionary(page).unwrap().get(b"Resources").unwrap().clone();
    let (res_id, res) = doc.dereference(&res).map(|(id, o)| (id, o.as_dict().unwrap().clone())).unwrap();
    let mut res = res;
    res.set("Properties", dictionary! { "MC0" => hidden });
    match res_id {
        Some(id) => *doc.get_object_mut(id).unwrap() = res.into(),
        None => doc.get_object_mut(page).unwrap().as_dict_mut().unwrap().set("Resources", res),
    }
    doc.save(&src).unwrap();

    let input = ComposeInput {
        sheet_w_mm: 210.0, sheet_h_mm: 297.0, pages: 1,
        labels: vec![label(1, src, 60.0, 40.0)],
        placements: vec![PlacementIn { label_id: 1, page: 0, x: 10.0, y: 10.0, w: 60.0, h: 40.0, rotated: false }],
        ..Default::default()
    };
    let out = d.join("out.pdf");
    compose(&input, &out).unwrap();

    let written = lopdf::Document::load(&out).unwrap();
    let props = written.catalog().unwrap().get(b"OCProperties").expect("layer settings lost").as_dict().unwrap();
    let off = props.get(b"D").unwrap().as_dict().unwrap().get(b"OFF").unwrap().as_array().unwrap();
    let names: Vec<_> = off.iter().map(|r| written.get_dictionary(r.as_reference().unwrap()).unwrap()
        .get(b"Name").unwrap().as_str().unwrap().to_vec()).collect();
    assert_eq!(names, vec![b"hidden".to_vec()]);
    assert_eq!(props.get(b"OCGs").unwrap().as_array().unwrap().len(), 2);

    // and the verifier notices if the setting is dropped
    let mut broken = lopdf::Document::load(&out).unwrap();
    let root = broken.trailer.get(b"Root").unwrap().as_reference().unwrap();
    broken.get_object_mut(root).unwrap().as_dict_mut().unwrap().remove(b"OCProperties");
    let bad = d.join("broken.pdf");
    broken.save(&bad).unwrap();
    assert!(pdf_tools::verify_export(&bad, &input).is_err());
}

fn layered_artwork(path: &Path, glyphs: &str) {
    pdf_tools::testutil::make_layered_label_pdf(glyphs).save(path).unwrap();
}

fn layered_input(src: PathBuf, layer: &str, lot: &str) -> ComposeInput {
    let mut l = label(1, src, 60.0, 40.0);
    l.layer = Some(layer.into());
    l.variable_layers = ["batch-date".to_string(), "batch-ref".to_string()].into();
    l.texts = [("batch-date".to_string(), "01/12/2027".to_string()), ("batch-ref".to_string(), lot.to_string())].into();
    ComposeInput {
        sheet_w_mm: 210.0, sheet_h_mm: 297.0, pages: 1, labels: vec![l],
        placements: vec![PlacementIn { label_id: 1, page: 0, x: 10.0, y: 10.0, w: 60.0, h: 40.0, rotated: false }],
        ..Default::default()
    }
}

#[test]
fn one_product_layer_is_shown_and_batch_text_is_replaced() {
    let src = tmp("layered-select.pdf");
    layered_artwork(&src, "0123456789-/LOT");
    let input = layered_input(src.clone(), "sku-a", "LOT 261201-1");
    let out = tmp("layered-select-out.pdf");
    compose(&input, &out).unwrap();

    let doc = Document::load(&out).unwrap();
    let props = doc.catalog().unwrap().get(b"OCProperties").unwrap().as_dict().unwrap();
    let off = props.get(b"D").unwrap().as_dict().unwrap().get(b"OFF").unwrap().as_array().unwrap();
    let mut names: Vec<String> = off.iter().map(|r| String::from_utf8_lossy(doc.get_dictionary(r.as_reference().unwrap()).unwrap()
        .get(b"Name").unwrap().as_str().unwrap()).into_owned()).collect();
    names.sort();
    assert_eq!(names, ["hidden", "sku-b"]);

    let form = doc.objects.values().filter_map(|o| o.as_stream().ok())
        .find(|s| s.dict.get(b"Subtype").ok().and_then(|v| v.as_name().ok()) == Some(b"Form")).unwrap();
    let text = String::from_utf8_lossy(&form.decompressed_content().unwrap_or_else(|_| form.content.clone())).into_owned();
    assert!(text.contains("(01/12/2027) Tj") && text.contains("(LOT 261201-1) Tj"), "{text}");
    assert!(!text.contains("00/00/0000") && !text.contains("0123456789-"), "sample text left behind: {text}");

    // the verifier rejects the file if it is checked against a different batch or product
    assert!(pdf_tools::verify_export(&out, &layered_input(src.clone(), "sku-a", "LOT 261201-2")).is_err());
    assert!(pdf_tools::verify_export(&out, &layered_input(src, "sku-b", "LOT 261201-1")).is_err());
}

#[test]
fn unknown_layers_and_missing_characters_stop_the_export() {
    let src = tmp("layered-bad.pdf");
    layered_artwork(&src, "0/LOT");
    let out = tmp("layered-bad-out.pdf");
    let err = compose(&layered_input(src.clone(), "sku-z", "LOT 0"), &out).unwrap_err().to_string();
    assert!(err.contains("sku-z") && err.contains("sku-a"), "{err}");
    let err = compose(&layered_input(src, "sku-a", "LOT 261201-1"), &out).unwrap_err().to_string();
    assert!(err.contains("missing") && err.contains('2'), "{err}");
    assert!(!out.exists());
}

fn off_layers(out: &Path) -> Vec<String> {
    let doc = Document::load(out).unwrap();
    let props = doc.catalog().unwrap().get(b"OCProperties").unwrap().as_dict().unwrap();
    let off = props.get(b"D").unwrap().as_dict().unwrap().get(b"OFF").unwrap().as_array().unwrap();
    let mut names: Vec<String> = off.iter().map(|r| String::from_utf8_lossy(doc.get_dictionary(r.as_reference().unwrap()).unwrap()
        .get(b"Name").unwrap().as_str().unwrap()).into_owned()).collect();
    names.sort();
    names
}

#[test]
fn a_variable_nobody_supplied_stays_hidden_and_its_caption_follows_the_date() {
    let src = tmp("layered-vocab.pdf");
    layered_artwork(&src, "0123456789-/LOT");
    let mut input = layered_input(src.clone(), "sku-a", "unused");
    input.labels[0].texts.remove("batch-ref"); // this product needs a date but no lot
    let out = tmp("layered-vocab-out.pdf");
    compose(&input, &out).unwrap();
    // no sample text is printed for the lot, and the caption belongs to the (shown) date
    assert_eq!(off_layers(&out), ["batch-ref", "hidden", "sku-b"]);

    input.labels[0].texts.clear(); // no variables at all: the caption goes with the date
    compose(&input, &out).unwrap();
    assert_eq!(off_layers(&out), ["batch-date", "batch-date-label", "batch-ref", "hidden", "sku-b"]);
}

#[test]
fn layers_are_described_with_their_roles() {
    let src = tmp("layered-describe.pdf");
    layered_artwork(&src, "0123456789-/LOT");
    let layers = inspect_file(&src).unwrap().layers;
    let get = |n: &str| layers.iter().find(|l| l.name == n).unwrap_or_else(|| panic!("{n} missing: {layers:?}"));
    let roles: Vec<(&str, &str)> = layers.iter().map(|l| (l.name.as_str(), l.role.as_str())).collect();
    assert_eq!(roles, [("hidden", "hidden"), ("visible", "visible"), ("sku-a", "product"), ("sku-b", "product"),
        ("batch-date", "variable"), ("batch-ref", "variable"), ("batch-date-label", "caption")]);
    assert!(get("sku-b").on && !get("sku-a").on && get("visible").on);
    assert_eq!(get("batch-date").text.trim(), "00/00/0000");
    assert_eq!(get("batch-ref").text, "LOT 0123456789-");
    // ordinary PDFs have no layers
    let plain = write(&SampleSpec::new("P", 40.0, 30.0, (0.5, 0.5, 0.5)), "plain-layers.pdf");
    assert!(inspect_file(&plain).unwrap().layers.is_empty());
}

/// Older macOS viewers and printer drivers ignore layer visibility, so hidden layers must not
/// paint at all, not merely be flagged off.
#[test]
fn hidden_layers_draw_nothing_even_for_viewers_that_ignore_layers() {
    let src = tmp("layered-strip.pdf");
    let mut doc = pdf_tools::testutil::make_layered_label_pdf("0123456789-/LOT");
    let page = *doc.get_pages().values().next().unwrap();
    let mut content = doc.get_page_content(page).unwrap();
    // hidden layer (MC0): every kind of painting, plus state that later artwork relies on
    content.extend_from_slice(b"\n/OC /MC0 BDC 0.5 g 11 11 1 1 re S BT /F9 4 Tf (secret) Tj [(se) 2 (cret)] TJ ET /X1 Do /S1 sh BI /W 1 /H 1 /CS /G /BPC 8 ID x EI EMC 7 7 1 1 re f\n");
    let id = doc.add_object(lopdf::Stream::new(lopdf::dictionary! {}, content));
    doc.get_object_mut(page).unwrap().as_dict_mut().unwrap().set("Contents", id);
    doc.save(&src).unwrap();

    let input = layered_input(src, "sku-a", "LOT 1");
    let out = tmp("layered-strip-out.pdf");
    compose(&input, &out).unwrap();
    let doc = Document::load(&out).unwrap();
    let form = doc.objects.values().filter_map(|o| o.as_stream().ok())
        .find(|s| s.dict.get(b"Subtype").ok().and_then(|v| v.as_name().ok()) == Some(b"Form")).unwrap();
    let text = String::from_utf8_lossy(&form.decompressed_content().unwrap_or_else(|_| form.content.clone())).into_owned();
    for gone in [" Do", " sh", "BI ", "re S"] { assert!(!text.contains(gone), "{gone} still drawn: {text}"); }
    assert!(text.contains("3 Tr (secret) Tj 0 Tr"), "hidden text is still visible: {text}");
    assert!(text.contains("0.5 g") && text.contains("7 7 1 1 re f"), "{text}");
    // MC0 (hidden), MC3 (sku-b) and MC6's caption stays: it belongs to the shown date
    assert!(text.contains("/MC0 BDC 0 0 1 1 re n EMC") && text.contains("/MC3 BDC 0 0 1 1 re n EMC"), "{text}");
    assert!(text.contains("/MC1 BDC 0 0 1 1 re f EMC") && text.contains("/MC2 BDC 0 0 1 1 re f EMC"), "{text}");
}
