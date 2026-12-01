use app_core::library::{self, LibraryEntry};
use layout_core::Margins;
use pdf_tools::testutil::{make_label_pdf, SampleSpec};
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("labellayout-lib-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn pdf(d: &PathBuf, name: &str, w: f64, h: f64, shade: f32) -> String {
    let p = d.join(name);
    make_label_pdf(&SampleSpec::new(name, w, h, (shade, 0.3, 0.3))).save(&p).unwrap();
    p.to_string_lossy().into_owned()
}

#[test]
fn adding_copies_the_pdf_and_survives_the_original_being_deleted() {
    let d = dir("add");
    let (lib, src) = (d.join("lib"), d.join("src"));
    std::fs::create_dir_all(&src).unwrap();
    let a = pdf(&src, "Product A.pdf", 60.0, 40.0, 0.9);
    let r = library::add(&lib, &[a.clone()]).unwrap();
    assert_eq!(r.added.len(), 1);
    let it = &r.added[0];
    assert_eq!(it.entry.name, "Product A");
    assert!((it.entry.detected_w - 60.0).abs() < 0.01 && (it.entry.detected_h - 40.0).abs() < 0.01);
    assert!(!it.missing && std::path::Path::new(&it.path).exists());
    std::fs::remove_file(&a).unwrap();
    let l = library::list(&lib);
    assert_eq!(l.items.len(), 1);
    assert!(!l.items[0].missing, "the library keeps its own copy");
}

#[test]
fn identical_files_and_non_pdfs_are_skipped_with_a_reason() {
    let d = dir("dup");
    let lib = d.join("lib");
    let a = pdf(&d, "a.pdf", 60.0, 40.0, 0.9);
    let copy = d.join("copy.pdf");
    std::fs::copy(&a, &copy).unwrap();
    let txt = d.join("notes.txt");
    std::fs::write(&txt, "x").unwrap();
    library::add(&lib, &[a]).unwrap();
    let r = library::add(&lib, &[copy.to_string_lossy().into_owned(), txt.to_string_lossy().into_owned()]).unwrap();
    assert!(r.added.is_empty());
    assert_eq!(r.skipped.len(), 2);
    assert!(r.skipped[0].contains("already in the library"), "{:?}", r.skipped);
    assert_eq!(library::list(&lib).items.len(), 1);
}

#[test]
fn updates_are_cleaned_and_keep_the_stored_pdf_details() {
    let d = dir("update");
    let lib = d.join("lib");
    let a = pdf(&d, "a.pdf", 60.0, 40.0, 0.9);
    let mut e = library::add(&lib, &[a]).unwrap().added.remove(0).entry;
    e.name = "  Shampoo  front ".into();
    e.tags = vec!["Hair".into(), " hair ".into(), "".into(), "front, back".into()];
    e.quantity = 5_000_000;
    e.detected_w = 999.0; // not editable
    e.file = "../../evil.pdf".into(); // not editable
    e.override_w = Some(60.001); // same as detected: not an override
    e.override_h = Some(30.0);
    e.whitespace = Margins { top: 2.0, bottom: 100.0, left: -3.0, right: 1.0 };
    let u = library::update(&lib, e).unwrap().entry;
    assert_eq!(u.name, "Shampoo front");
    assert_eq!(u.tags, vec!["Hair", "front back"]);
    assert_eq!(u.quantity, 100_000);
    assert!((u.detected_w - 60.0).abs() < 0.01);
    assert!(!u.file.contains(".."));
    assert_eq!(u.override_w, None);
    assert_eq!(u.override_h, Some(30.0));
    // side limited to the (overridden, 30 mm) height; negative becomes zero
    assert_eq!(u.whitespace, Margins { top: 2.0, bottom: 28.0, left: 0.0, right: 1.0 });
    // persisted
    let again = library::list(&lib).items.remove(0).entry;
    assert_eq!(again.tags, u.tags);
    assert_eq!(again.whitespace, u.whitespace);
}

#[test]
fn bulk_tagging_and_removal() {
    let d = dir("bulk");
    let lib = d.join("lib");
    let ids: Vec<String> = ["a", "b", "c"].iter().enumerate().flat_map(|(i, n)| {
        let p = pdf(&d, &format!("{n}.pdf"), 60.0 + i as f64 * 5.0, 40.0, 0.2 + i as f32 * 0.2);
        library::add(&lib, &[p]).unwrap().added.into_iter().map(|x| x.entry.id)
    }).collect();
    assert_eq!(ids.len(), 3);
    library::bulk_tags(&lib, &ids[..2], &["Summer".into(), "Promo".into()], &[]).unwrap();
    library::bulk_tags(&lib, &ids[..1], &[], &["promo".into()]).unwrap();
    let l = library::list(&lib).items;
    assert_eq!(l[0].entry.tags, vec!["Summer"]);
    assert_eq!(l[1].entry.tags, vec!["Summer", "Promo"]);
    assert!(l[2].entry.tags.is_empty());
    let gone_path = PathBuf::from(&l[1].path);
    library::remove(&lib, &[ids[1].clone()]).unwrap();
    assert_eq!(library::list(&lib).items.len(), 2);
    assert!(!gone_path.exists());
}

#[test]
fn replacing_the_pdf_keeps_tags_and_updates_the_size() {
    let d = dir("replace");
    let lib = d.join("lib");
    let a = pdf(&d, "a.pdf", 60.0, 40.0, 0.9);
    let mut e = library::add(&lib, &[a]).unwrap().added.remove(0).entry;
    e.tags = vec!["keep".into()];
    library::update(&lib, e.clone()).unwrap();
    let b = pdf(&d, "b.pdf", 80.0, 50.0, 0.4);
    let r = library::replace_file(&lib, &e.id, &b).unwrap();
    assert!((r.entry.detected_w - 80.0).abs() < 0.01);
    assert_eq!(r.entry.tags, vec!["keep"]);
    assert_eq!(r.entry.name, "a");
}

#[test]
fn a_damaged_index_is_set_aside_not_fatal() {
    let d = dir("damaged");
    let lib = d.join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(lib.join("library.json"), "{ not json").unwrap();
    let l = library::list(&lib);
    assert!(l.items.is_empty());
    assert!(l.warnings[0].contains("damaged"), "{:?}", l.warnings);
    assert!(std::fs::read_dir(&lib).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("library.damaged-")));
    // and the library is usable again
    let a = pdf(&d, "a.pdf", 60.0, 40.0, 0.9);
    assert_eq!(library::add(&lib, &[a]).unwrap().added.len(), 1);
}

#[test]
fn partial_json_from_an_older_version_gets_defaults() {
    let e: LibraryEntry = serde_json::from_str(r#"{"id":"x","name":"n","file":"x.pdf"}"#).unwrap();
    assert!(e.can_rotate && e.required);
    assert_eq!(e.quantity, 1);
}

#[test]
fn an_unreadable_index_is_set_aside_not_overwritten() {
    let d = dir("unreadable");
    let lib = d.join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(lib.join("library.json"), [0xff, 0xfe, 0xfd]).unwrap(); // not UTF-8: cannot be read as text
    let a = pdf(&d, "a.pdf", 60.0, 40.0, 0.9);
    library::add(&lib, &[a]).unwrap();
    assert!(std::fs::read_dir(&lib).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("library.damaged-")),
        "the old index must be kept");
}
