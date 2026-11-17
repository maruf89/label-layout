//! Generates small vector-only label PDFs for tests and for the bundled samples.

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};

#[derive(Clone, Debug)]
pub struct SampleSpec {
    pub name: String,
    pub width_mm: f64,
    pub height_mm: f64,
    /// Fill colour (r,g,b) 0..1
    pub color: (f32, f32, f32),
    /// /Rotate value on the page.
    pub rotate: i64,
    /// Optional /CropBox in points (inside the MediaBox).
    pub crop_pt: Option<[f64; 4]>,
    pub user_unit: Option<f64>,
    pub extra_pages: u32,
    /// Draw a red 4 mm square at the *visible* top-left corner (after /Rotate) to test orientation.
    pub marker: bool,
}

impl SampleSpec {
    pub fn new(name: &str, w_mm: f64, h_mm: f64, color: (f32, f32, f32)) -> Self {
        SampleSpec { name: name.into(), width_mm: w_mm, height_mm: h_mm, color, rotate: 0, crop_pt: None, user_unit: None, extra_pages: 0, marker: false }
    }
}

fn r(v: f64) -> Object { Object::Real(v as f32) }

/// Builds a label whose artwork is a filled rectangle with a border and a text line.
/// `width_mm`/`height_mm` describe the *unrotated* MediaBox.
pub fn make_label_pdf(spec: &SampleSpec) -> Document {
    let (w, h) = (spec.width_mm * 72.0 / 25.4, spec.height_mm * 72.0 / 25.4);
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica-Bold" });
    let resources = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font } });

    let (cr, cg, cb) = spec.color;
    let mut ops = vec![
        Operation::new("rg", vec![r(cr as f64), r(cg as f64), r(cb as f64)]),
        Operation::new("re", vec![r(0.0), r(0.0), r(w), r(h)]),
        Operation::new("f", vec![]),
        Operation::new("RG", vec![r(0.0), r(0.0), r(0.0)]),
        Operation::new("w", vec![r(1.0)]),
        Operation::new("re", vec![r(2.0), r(2.0), r(w - 4.0), r(h - 4.0)]),
        Operation::new("S", vec![]),
        Operation::new("BT", vec![]),
        Operation::new("rg", vec![r(0.0), r(0.0), r(0.0)]),
        Operation::new("Tf", vec!["F1".into(), r((h / 4.0).min(14.0))]),
        Operation::new("Td", vec![r(6.0), r(h / 2.0)]),
        Operation::new("Tj", vec![Object::string_literal(spec.name.clone())]),
        Operation::new("ET", vec![]),
    ];
    if spec.marker {
        let m = 4.0 * 72.0 / 25.4;
        // Corner of the unrotated page that becomes the visible top-left under /Rotate.
        let (mx, my) = match spec.rotate.rem_euclid(360) {
            90 => (0.0, 0.0),
            180 => (w - m, 0.0),
            270 => (w - m, h - m),
            _ => (0.0, h - m),
        };
        ops.extend(vec![
            Operation::new("rg", vec![r(1.0), r(0.0), r(0.0)]),
            Operation::new("re", vec![r(mx), r(my), r(m), r(m)]),
            Operation::new("f", vec![]),
        ]);
    }
    let content = Content { operations: ops };

    let mut kids = vec![];
    for i in 0..=spec.extra_pages {
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let mut page = dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content_id, "Resources" => resources,
            "MediaBox" => vec![r(0.0), r(0.0), r(w), r(h)],
        };
        if i == 0 {
            if spec.rotate != 0 { page.set("Rotate", spec.rotate); }
            if let Some(c) = spec.crop_pt { page.set("CropBox", c.iter().map(|v| r(*v)).collect::<Vec<_>>()); }
            if let Some(u) = spec.user_unit { page.set("UserUnit", r(u)); }
        }
        kids.push(Object::Reference(doc.add_object(page)));
    }
    let n = kids.len() as i64;
    doc.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => n }));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc
}
