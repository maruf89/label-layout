use app_core::project::{self, ProjectFile, ProjectLabel};
use app_core::{presets, ExportRequest, LabelInput};
use layout_core::{CutMode, LabelSpec, Margins, Settings};
use pdf_tools::testutil::{make_label_pdf, SampleSpec};
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("labellayout-app-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn pdf(d: &PathBuf, name: &str, w: f64, h: f64) -> String {
    let p = d.join(name);
    make_label_pdf(&SampleSpec::new(name, w, h, (0.9, 0.3, 0.3))).save(&p).unwrap();
    p.to_string_lossy().into_owned()
}

fn plabel(id: u32, path: String) -> ProjectLabel {
    ProjectLabel { id, path, name: format!("L{id}"), detected_w: 60.0, detected_h: 40.0, override_w: None, override_h: None,
        quantity: 6, can_rotate: true, required: true, max_extra: 2, whitespace: Margins::default(), library_id: None, layer: None, variables: Default::default() }
}

#[test]
fn presets_round_trip() {
    let d = dir("presets");
    let mut s = Settings::default();
    s.cut.mode = CutMode::CropMarks;
    s.bleed = 2.5;
    s.spacing_x = 3.0;
    assert_eq!(presets::save(&d, "Roll / A4: crop", &s).unwrap(), "Roll _ A4_ crop");
    presets::save(&d, "Another", &Settings::default()).unwrap();
    assert_eq!(presets::list(&d), vec!["Another", "Roll _ A4_ crop"]);
    let back = presets::load(&d, "Roll / A4: crop").unwrap();
    assert_eq!(back, s);
    assert!(presets::save(&d, "   ", &s).is_err());
    assert!(presets::load(&d, "../../etc/passwd").is_err());
    presets::delete(&d, "Another").unwrap();
    assert_eq!(presets::list(&d).len(), 1);
    // presets written before round 2 (without the new fields) still load
    std::fs::write(d.join("old.json"), serde_json::to_string(&serde_json::json!({
        "sheet": {"width": 210.0, "height": 297.0, "margins": {"top":5.0,"right":5.0,"bottom":5.0,"left":5.0},
                  "printerMargins": {"top":4.0,"right":4.0,"bottom":4.0,"left":4.0}, "respectPrinterArea": false},
        "spacingX": 2.0, "spacingY": 2.0, "minDistance": 0.0, "allowRotation": true, "effort": "fast",
        "preferPracticalCutting": true, "preferGrouping": true, "allowMixedPages": true
    })).unwrap()).unwrap();
    let old = presets::load(&d, "old").unwrap();
    assert_eq!(old.cut.mode, CutMode::None);
    assert!(old.fill_leftover);
}

#[test]
fn project_saves_copies_files_and_reloads_with_relative_paths() {
    let src = dir("project-src");
    let out = dir("project-out");
    let a = pdf(&src, "a.pdf", 60.0, 40.0);
    let b = pdf(&src, "b.pdf", 60.0, 40.0);
    let proj = ProjectFile {
        format: String::new(), version: 0,
        labels: vec![plabel(1, a.clone()), plabel(2, b)],
        settings: Settings::default(), layout: None,
    };
    let target = out.join("my job.labellayout");
    let r = project::save(&target, proj.clone(), true).unwrap();
    assert_eq!(r.copied, 2);
    assert!(out.join("my job_files/a.pdf").exists() && out.join("my job_files/b.pdf").exists());
    let text = std::fs::read_to_string(&target).unwrap();
    assert!(text.contains("my job_files/a.pdf") && !text.contains(&a), "paths must be relative: {text}");

    // the whole folder can move; labels still resolve
    let moved = dir("project-moved");
    std::fs::rename(out.join("my job.labellayout"), moved.join("my job.labellayout")).unwrap();
    std::fs::rename(out.join("my job_files"), moved.join("my job_files")).unwrap();
    let loaded = project::load(&moved.join("my job.labellayout")).unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert!(PathBuf::from(&loaded.project.labels[0].path).exists());
    assert_eq!(loaded.project.labels[1].max_extra, 2);

    // without copying, outside paths stay absolute and a missing file is reported
    let plain = out.join("plain.labellayout");
    project::save(&plain, proj, false).unwrap();
    std::fs::remove_file(&a).unwrap();
    let l = project::load(&plain).unwrap();
    assert_eq!(l.warnings.len(), 1);
    assert!(project::load(&out.join("nope.labellayout")).is_err());
    std::fs::write(out.join("bad.labellayout"), "{\"hello\": 1}").unwrap();
    assert!(project::load(&out.join("bad.labellayout")).is_err());
}

#[test]
fn stored_layout_is_kept_only_when_still_valid() {
    let d = dir("project-layout");
    let a = pdf(&d, "a.pdf", 60.0, 40.0);
    let labels = vec![plabel(1, a)];
    let specs: Vec<LabelSpec> = vec![LabelSpec { id: 1, width: 60.0, height: 40.0, quantity: 6, can_rotate: true, required: true, max_extra: 2, whitespace: Margins::default() }];
    let s = Settings::default();
    let layout = layout_core::optimize(&specs, &s).unwrap();
    let proj = ProjectFile { format: String::new(), version: 0, labels, settings: s.clone(), layout: Some(layout.clone()) };
    let f = d.join("p.labellayout");
    project::save(&f, proj.clone(), false).unwrap();
    assert!(project::load(&f).unwrap().project.layout.is_some());
    // hand-damage the saved layout: two labels on top of each other
    let mut bad = proj;
    bad.layout.as_mut().unwrap().placements[1].x = bad.layout.as_ref().unwrap().placements[0].x;
    bad.layout.as_mut().unwrap().placements[1].y = bad.layout.as_ref().unwrap().placements[0].y;
    project::save(&f, bad, false).unwrap();
    let l = project::load(&f).unwrap();
    assert!(l.project.layout.is_none());
    assert!(l.warnings.iter().any(|w| w.contains("no longer valid")));
}

#[test]
fn export_with_marks_bleed_and_summary_is_verified_end_to_end() {
    let d = dir("export");
    let a = pdf(&d, "a.pdf", 60.0, 40.0);
    let b = pdf(&d, "b.pdf", 30.0, 30.0);
    let mk = |id, path: String, w, h, qty, required, extra| LabelInput {
        spec: LabelSpec { id, width: w, height: h, quantity: qty, can_rotate: true, required, max_extra: extra, whitespace: Margins::default() },
        path: Some(path), name: Some(format!("Label {id}")), layer: None, texts: Default::default(), variable_layers: vec![],
    };
    let labels = vec![mk(1, a, 60.0, 40.0, 9, true, 3), mk(2, b, 30.0, 30.0, 40, false, 0)];
    for mode in [CutMode::None, CutMode::Separators, CutMode::CropMarks, CutMode::FullLines] {
        let mut s = Settings::default();
        s.cut.mode = mode;
        s.bleed = 1.5;
        s.effort = layout_core::Effort::Fast;
        let layout = app_core::optimize(&labels, &s).unwrap();
        assert_eq!(layout.stats.placed_required, 9);
        let req = ExportRequest {
            labels: labels.clone(), settings: s.clone(), pages: layout.pages, placements: layout.placements.clone(),
            output_path: d.join(format!("out-{mode:?}.pdf")).to_string_lossy().into_owned(), include_summary: true,
        };
        let report = app_core::export(&req).unwrap();
        assert!(report.checks.iter().any(|c| c.contains("summary page")), "{mode:?}");
        assert!(report.checks.iter().any(|c| c.contains("1.5 mm bleed")));
        assert_eq!(report.checks.iter().any(|c| c.contains("cutting mark")), mode != CutMode::None, "{mode:?}");
        assert_eq!(lopdf::Document::load(&report.path).unwrap().get_pages().len() as u32, layout.pages + 1);
    }
}

#[test]
fn export_refuses_layouts_that_violate_marks_or_spacing() {
    let d = dir("export-bad");
    let a = pdf(&d, "a.pdf", 60.0, 40.0);
    let labels = vec![LabelInput {
        spec: LabelSpec { id: 1, width: 60.0, height: 40.0, quantity: 2, can_rotate: true, required: true, max_extra: 0, whitespace: Margins::default() },
        path: Some(a), name: None, layer: None, texts: Default::default(), variable_layers: vec![],
    }];
    let mut s = Settings::default();
    s.cut.mode = CutMode::CropMarks;
    let layout = app_core::optimize(&labels, &s).unwrap();
    // a layout that was valid for no marks (2 mm gap) is not valid once crop marks need 4 mm
    let mut tight = layout.placements.clone();
    tight[1].x = tight[0].x + 62.0;
    tight[1].y = tight[0].y;
    let req = ExportRequest { labels, settings: s, pages: 1, placements: tight, output_path: d.join("x.pdf").to_string_lossy().into_owned(), include_summary: false };
    let e = app_core::export(&req).unwrap_err();
    assert!(e.contains("not valid"), "{e}");
    assert!(!d.join("x.pdf").exists());
}

#[test]
fn export_with_labels_overlapping_the_margin_is_verified_and_stays_on_paper() {
    let d = dir("export-ws");
    let a = pdf(&d, "a.pdf", 100.0, 100.0);
    let labels = vec![LabelInput {
        spec: LabelSpec { id: 1, width: 100.0, height: 100.0, quantity: 6, can_rotate: true, required: true, max_extra: 0, whitespace: Margins { top: 1.0, right: 1.0, bottom: 1.0, left: 1.0 } },
        path: Some(a), name: None, layer: None, texts: Default::default(), variable_layers: vec![],
    }];
    for mode in [CutMode::None, CutMode::Separators, CutMode::FullLines] {
        let mut s = Settings::default();
        s.cut.mode = mode;
        let layout = app_core::optimize(&labels, &s).unwrap();
        assert_eq!(layout.pages, 2, "{mode:?}: 4 per sheet only works with the margin overlap");
        assert!(layout.placements.iter().any(|p| p.x < layout.usable.x - 0.5), "{mode:?}");
        let req = ExportRequest {
            labels: labels.clone(), settings: s, pages: layout.pages, placements: layout.placements.clone(),
            output_path: d.join(format!("ws-{mode:?}.pdf")).to_string_lossy().into_owned(), include_summary: false,
        };
        let report = app_core::export(&req).unwrap();
        assert_eq!(report.placements, 6);
        // the same layout is refused once the white space is gone
        let mut stripped = req.clone();
        stripped.labels[0].spec.whitespace = Margins::default();
        assert!(app_core::export(&stripped).unwrap_err().contains("not valid"));
    }
}

#[test]
fn project_keeps_white_space_and_library_links_and_old_projects_still_load() {
    let d = dir("project-ws");
    let a = pdf(&d, "a.pdf", 60.0, 40.0);
    let mut l = plabel(1, a);
    l.whitespace = Margins { top: 1.0, right: 2.0, bottom: 3.0, left: 4.0 };
    l.library_id = Some("abc".into());
    let f = d.join("ws.labellayout");
    project::save(&f, ProjectFile { format: String::new(), version: 0, labels: vec![l], settings: Settings::default(), layout: None }, false).unwrap();
    let back = project::load(&f).unwrap().project;
    assert_eq!(back.labels[0].whitespace, Margins { top: 1.0, right: 2.0, bottom: 3.0, left: 4.0 });
    assert_eq!(back.labels[0].library_id.as_deref(), Some("abc"));
    // a project written before white space existed
    let mut json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    let obj = json["labels"][0].as_object_mut().unwrap();
    obj.remove("whitespace");
    obj.remove("libraryId");
    std::fs::write(&f, json.to_string()).unwrap();
    let old = project::load(&f).unwrap().project;
    assert_eq!(old.labels[0].whitespace, Margins::default());
    assert_eq!(old.labels[0].library_id, None);
}

#[test]
fn hide_in_margins_export_clips_labels_that_overlap_the_printer_margin() {
    let d = dir("export-clip");
    let a = pdf(&d, "a.pdf", 100.0, 100.0);
    let labels = vec![LabelInput {
        spec: LabelSpec { id: 1, width: 100.0, height: 100.0, quantity: 4, can_rotate: true, required: true, max_extra: 0, whitespace: Margins::uniform(1.0) },
        path: Some(a), name: None, layer: None, texts: Default::default(), variable_layers: vec![],
    }];
    let mut s = Settings::default();
    s.sheet.respect_printer_area = true;
    s.cut.mode = CutMode::FullLines;
    s.cut.outline = true;
    s.cut.hide_in_margins = true;
    let layout = app_core::optimize(&labels, &s).unwrap();
    let u = s.sheet.usable();
    assert!(layout.placements.iter().any(|p| p.x < u.x - 0.5), "the test needs a label reaching into the margin");
    let req = ExportRequest {
        labels, settings: s.clone(), pages: layout.pages, placements: layout.placements.clone(),
        output_path: d.join("clip.pdf").to_string_lossy().into_owned(), include_summary: false,
    };
    let report = app_core::export(&req).unwrap();
    assert!(report.checks.iter().any(|c| c.contains("nothing is printed in the margins")), "{:?}", report.checks);
    let mut off = req.clone();
    off.settings.cut.hide_in_margins = false;
    off.output_path = d.join("noclip.pdf").to_string_lossy().into_owned();
    assert!(!app_core::export(&off).unwrap().checks.iter().any(|c| c.contains("nothing is printed in the margins")));
}

#[test]
fn export_refuses_a_run_that_is_short_of_required_labels() {
    let d = dir("short-run");
    let a = pdf(&d, "a.pdf", 60.0, 40.0);
    let labels = vec![LabelInput {
        spec: LabelSpec { id: 1, width: 60.0, height: 40.0, quantity: 6, can_rotate: true, required: true, max_extra: 0, whitespace: Margins::default() },
        path: Some(a), name: Some("Product A".into()), layer: None, texts: Default::default(), variable_layers: vec![],
    }];
    let s = Settings::default();
    let layout = app_core::optimize(&labels, &s).unwrap();
    let mut req = ExportRequest {
        labels, settings: s, pages: layout.pages, placements: layout.placements.clone(),
        output_path: d.join("out.pdf").to_string_lossy().into_owned(), include_summary: false,
    };
    assert!(app_core::export(&req).is_ok());
    req.placements.pop(); // as if one copy had not fitted
    let err = app_core::export(&req).unwrap_err();
    assert!(err.contains("Product A") && err.contains("5"), "{err}");
}

#[test]
fn saving_never_overwrites_a_copied_pdf_with_a_same_named_one_listed_earlier() {
    let src = dir("collide-src");
    let out = dir("collide-out");
    let other = dir("collide-other");
    let first = pdf(&src, "a.pdf", 60.0, 40.0);
    let target = out.join("job.labellayout");
    let mk = |labels| ProjectFile { format: String::new(), version: 0, labels, settings: Settings::default(), layout: None };
    let r = project::save(&target, mk(vec![plabel(1, first)]), true).unwrap();
    let inside = r.paths[0].1.clone();
    let before = std::fs::read(&inside).unwrap();
    // a different a.pdf, listed *before* the label that already lives in the folder
    let second = pdf(&other, "a.pdf", 30.0, 30.0);
    let r = project::save(&target, mk(vec![plabel(2, second), plabel(1, inside.clone())]), true).unwrap();
    assert_eq!(std::fs::read(&inside).unwrap(), before, "the copied PDF was overwritten");
    assert_ne!(r.paths.iter().find(|p| p.0 == 2).unwrap().1, inside);
}
