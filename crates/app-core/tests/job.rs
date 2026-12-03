use app_core::job::{self, Fill, Job, JobLabel};
use app_core::library::{self, LibraryEntry};
use pdf_tools::testutil::make_layered_label_pdf;
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("labellayout-job-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A library holding one layered artwork; returns (library dir, its id).
fn library_with_artwork(name: &str) -> (PathBuf, String, String) {
    let d = dir(name);
    let src = d.join("Honey.pdf");
    make_layered_label_pdf("0123456789-/LOT").save(&src).unwrap();
    let lib = d.join("lib");
    let added = library::add(&lib, &[src.to_string_lossy().into_owned()]).unwrap();
    let it = &added.added[0];
    (lib, it.entry.id.clone(), it.path.clone())
}

fn label(artwork: &str, sku: Option<&str>) -> JobLabel {
    JobLabel { artwork: artwork.into(), sku: sku.map(Into::into), layer: None, quantity: 4,
        variables: [("batch-date".to_string(), "01/12/2027".to_string()), ("batch-ref".to_string(), "LOT 261201-1".to_string())].into(), name: None, optional: false, max_extra: 0 }
}

fn job(labels: Vec<JobLabel>) -> Job { Job { labels, preset: None, settings: None, include_summary: false, fill: None } }

#[test]
fn adding_layered_artwork_reads_its_layers_and_a_repeat_returns_the_same_entry() {
    let (lib, id, _) = library_with_artwork("add");
    let it = &library::list(&lib).items[0];
    assert_eq!(it.entry.layers.iter().filter(|l| l.role == "product").map(|l| l.name.as_str()).collect::<Vec<_>>(), ["sku-a", "sku-b"]);
    let again = library::add(&lib, &[it.path.clone()]).unwrap();
    assert!(again.added.is_empty());
    assert_eq!(again.existing[0].entry.id, id);
}

#[test]
fn a_sku_finds_its_layer_by_mapping_or_by_name() {
    let (lib, id, _) = library_with_artwork("sku");
    let mut e: LibraryEntry = library::list(&lib).items[0].entry.clone();
    assert_eq!(library::layer_for_sku(&e, "sku-a").unwrap(), "sku-a");
    assert!(library::layer_for_sku(&e, "alma-rosa-110g").unwrap_err().contains("sku-a, sku-b"));
    e.layer_skus = [("sku-b".to_string(), "alma-rosa-110g".to_string()), ("nope".to_string(), "x".to_string())].into();
    let saved = library::update(&lib, e).unwrap();
    assert_eq!(saved.entry.layer_skus.len(), 1, "a mapping for a layer that does not exist is dropped");
    let r = job::resolve(&lib, &job(vec![label(&id, Some("alma-rosa-110g"))])).unwrap();
    assert_eq!(r[0].layer.as_deref(), Some("sku-b"));
    assert_eq!(r[0].name, "Honey · alma-rosa-110g");
}

#[test]
fn a_job_that_does_not_say_which_product_is_refused() {
    let (lib, id, _) = library_with_artwork("ambiguous");
    assert!(job::resolve(&lib, &job(vec![label(&id, None)])).unwrap_err().contains("which SKU"));
    assert!(job::resolve(&lib, &job(vec![label("nope", Some("sku-a"))])).unwrap_err().contains("not in the library"));
    let mut zero = label(&id, Some("sku-a"));
    zero.quantity = 0;
    assert!(job::resolve(&lib, &job(vec![zero])).is_err());
}

#[test]
fn printing_a_job_gives_a_verified_pdf_with_the_variables_filled_in() {
    let (lib, id, _) = library_with_artwork("print");
    let presets = lib.parent().unwrap().join("presets");
    let (bytes, report) = job::print(&lib, &presets, &job(vec![label(&id, Some("sku-a")), label(&id, Some("sku-b"))])).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert_eq!(report.placements, 8);
    assert!(report.checks.iter().any(|c| c.contains("batch-ref") && c.contains("LOT 261201-1")), "{:?}", report.checks);
    // a variable the artwork cannot show (the font lacks a digit) stops the job instead of printing wrong text
    let mut bad = label(&id, Some("sku-a"));
    bad.variables.insert("batch-ref".into(), "LOT é".into());
    assert!(job::print(&lib, &presets, &job(vec![bad])).unwrap_err().contains("missing"));
}

#[test]
fn the_preview_is_a_one_label_pdf_with_the_choices_applied() {
    let (_, _, path) = library_with_artwork("preview");
    let pdf = job::preview_label(&path, Some("sku-a".into()), [("batch-date".to_string(), "01/12/2027".to_string())].into(), vec!["batch-date".to_string()]).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(job::preview_label(&path, Some("nope".into()), Default::default(), vec![]).is_err());
}

fn names(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }

#[test]
fn new_artwork_starts_with_the_variables_named_in_the_settings_and_each_artwork_can_choose_its_own() {
    let d = dir("variables");
    let lib = d.join("lib");
    let add = |glyphs: &str, name: &str| {
        let src = d.join(name);
        make_layered_label_pdf(glyphs).save(&src).unwrap();
        library::add(&lib, &[src.to_string_lossy().into_owned()]).unwrap().added.remove(0)
    };
    let role = |it: &library::LibraryItem, layer: &str| it.entry.layers.iter().find(|l| l.name == layer).unwrap().role.clone();

    // nothing set: the defaults
    assert_eq!(library::settings(&lib).variable_names, names(&["batch-date", "batch-ref"]));
    let first = add("0123456789-/LOT", "one.pdf");
    assert_eq!(first.entry.variable_layers, names(&["batch-date", "batch-ref"]));
    assert_eq!((role(&first, "batch-date"), role(&first, "batch-date-label"), role(&first, "sku-a")), ("variable".into(), "caption".into(), "product".into()));

    // the settings are cleaned: no reserved names, no duplicates; artwork already added keeps its choice
    let saved = library::save_settings(&lib, library::LibrarySettings { variable_names: names(&[" batch-date ", "visible", "x  y", "batch-date", "hidden", ""]) }).unwrap();
    assert_eq!(saved.variable_names, names(&["batch-date", "x y"]));
    assert_eq!(library::settings(&lib).variable_names, saved.variable_names, "kept on disk");
    assert_eq!(library::list(&lib).items[0].entry.variable_layers, names(&["batch-date", "batch-ref"]));

    // new artwork follows the settings: batch-ref is now an ordinary (product) layer
    let second = add("0123456789-/LOTX", "two.pdf");
    assert_eq!(second.entry.variable_layers, names(&["batch-date"]));
    assert_eq!(role(&second, "batch-ref"), "product");

    // choosing per artwork: only layers with live text can be variables, never the reserved ones
    let mut e = first.entry.clone();
    e.variable_layers = names(&["batch-ref", "sku-a", "visible", "nope"]);
    e.layer_skus = [("batch-date".to_string(), "x".to_string()), ("sku-a".to_string(), "alma".to_string())].into();
    let saved = library::update(&lib, e).unwrap().entry;
    assert_eq!(saved.variable_layers, names(&["batch-ref"]));
    assert_eq!((role(&library::list(&lib).items[0], "batch-date"), role(&library::list(&lib).items[0], "batch-date-label")), ("product".into(), "product".into()));
    assert_eq!(saved.layer_skus.keys().cloned().collect::<Vec<_>>(), ["batch-date", "sku-a"], "a layer that stopped being a variable may stand for a SKU");

    // a job may fill only the artwork's variables, and is told which ones it has
    let j = job(vec![JobLabel { variables: [("batch-date".to_string(), "01/12/2027".to_string())].into(), ..label(&first.entry.id, Some("sku-a")) }]);
    let err = job::resolve(&lib, &j).unwrap_err();
    assert!(err.contains("no variable layer called \"batch-date\"") && err.contains("batch-ref"), "{err}");
}

#[test]
fn a_job_chooses_its_fillers_and_how_leftover_space_is_filled() {
    let (lib, id, _) = library_with_artwork("fill");
    let presets = lib.parent().unwrap().join("presets");
    let main = JobLabel { max_extra: 5, ..label(&id, Some("sku-a")) };
    let filler = JobLabel { optional: true, max_extra: 7, quantity: 3, ..label(&id, Some("sku-b")) };

    let inputs = job::inputs(&job::resolve(&lib, &job(vec![main.clone(), filler.clone()])).unwrap());
    assert_eq!(inputs.iter().map(|l| (l.spec.required, l.spec.max_extra, l.spec.quantity)).collect::<Vec<_>>(),
        [(true, 5, 4), (false, 0, 3)], "maxExtra means nothing on an optional label");

    let flags = |fill: Option<Fill>| {
        let s = job::settings(&presets, &Job { fill, ..job(vec![main.clone()]) }).unwrap();
        (s.fill_leftover, s.auto_fill)
    };
    assert_eq!(flags(Some(Fill::Off)), (false, false));
    assert_eq!(flags(Some(Fill::Priority)), (true, false));
    assert_eq!(flags(Some(Fill::BestFit)), (true, true));
    // it overrides the preset; without it the preset decides
    let mut preset = layout_core::Settings::default();
    preset.auto_fill = true;
    app_core::presets::save(&presets, "p", &preset).unwrap();
    let with = |fill| job::settings(&presets, &Job { preset: Some("p".into()), fill, ..job(vec![main.clone()]) }).unwrap();
    assert!(with(None).auto_fill);
    assert!(!with(Some(Fill::Off)).fill_leftover);

    // fillers print in the leftover space of the required sheet
    let (_, report) = job::print(&lib, &presets, &job(vec![main.clone(), filler.clone()])).unwrap();
    assert_eq!((report.pages, report.placements), (1, 4 + 5 + 3));
    let (_, report) = job::print(&lib, &presets, &Job { fill: Some(Fill::Off), ..job(vec![main.clone(), filler.clone()]) }).unwrap();
    assert_eq!(report.placements, 4);

    assert!(job::resolve(&lib, &job(vec![filler])).unwrap_err().contains("not optional"));
    assert!(job::resolve(&lib, &job(vec![JobLabel { max_extra: 1001, ..main }])).unwrap_err().contains("1000"));
}

#[test]
fn the_fields_are_optional_and_named_as_documented() {
    let j: Job = serde_json::from_str(r#"{"labels":[{"artwork":"a"}]}"#).unwrap();
    assert!(!j.labels[0].optional && j.labels[0].max_extra == 0 && j.fill.is_none());
    let j: Job = serde_json::from_str(r#"{"labels":[{"artwork":"a","optional":true,"maxExtra":3}],"fill":"bestFit"}"#).unwrap();
    assert!(j.labels[0].optional && j.labels[0].max_extra == 3 && matches!(j.fill, Some(Fill::BestFit)));
    assert!(serde_json::from_str::<Job>(r#"{"labels":[],"fill":"most"}"#).is_err());
}

/// Sample text is shown as the artwork has it: re-typing it failed on accented letters.
#[test]
fn a_sample_preview_leaves_the_artwork_text_alone() {
    let d = dir("sample");
    let src = d.join("accent.pdf");
    let mut doc = make_layered_label_pdf("0123456789-/LOT");
    for object in doc.objects.values_mut() {
        let Ok(stream) = object.as_stream_mut() else { continue };
        let at = stream.content.windows(11).position(|w| w == b"00/00/0000 ");
        if let Some(at) = at { stream.content[at..at + 2].copy_from_slice(&[0xE9, 0xE9]); }
    }
    doc.save(&src).unwrap();
    // the old way, re-typing the sample as read from the file, is refused
    let read = pdf_tools::inspect_file_with(&src, &["batch-date".to_string()].into()).unwrap().layers;
    let sample = read.iter().find(|l| l.name == "batch-date").unwrap().text.clone();
    let retyped = job::preview_label(&src.to_string_lossy(), Some("sku-a".into()), [("batch-date".to_string(), sample)].into(), vec!["batch-date".into()]);
    assert!(retyped.unwrap_err().contains("missing"));
    let pdf = job::preview_sample(&src.to_string_lossy(), Some("sku-a".into()), vec!["batch-date".into(), "batch-ref".into()]).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
}
