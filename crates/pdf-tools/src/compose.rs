use crate::geometry::{inherited, load_doc, num, page_geometry};
use crate::layers::{hidden_for, key_of, layers, properties, replace_text, shown_text, strip_hidden};
use crate::{PdfError, MM_PER_PT, PT_PER_MM};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub struct ComposeLabel {
    pub id: u32,
    pub path: PathBuf,
    /// Size of the label's cell in the layout (unrotated), mm. Equals the PDF's own
    /// size unless the user overrode it, in which case the artwork is centred and clipped.
    pub cell_w_mm: f64,
    pub cell_h_mm: f64,
    /// Product layer to show in layered artwork (see `layers.rs`); `None` keeps the file's own view.
    pub layer: Option<String>,
    /// New text per text layer, keyed by layer name.
    pub texts: BTreeMap<String, String>,
    /// The artwork's layers chosen as variables (see `layers.rs`).
    pub variable_layers: BTreeSet<String>,
    /// Show every variable layer with the artwork's own sample text (a preview), not only filled ones.
    pub show_samples: bool,
}

#[derive(Clone, Debug)]
pub struct PlacementIn {
    pub label_id: u32,
    pub page: u32,
    /// Top-left of the placed rectangle, mm, y down.
    pub x: f64,
    pub y: f64,
    /// Placed size, mm (already swapped when rotated).
    pub w: f64,
    pub h: f64,
    /// 90° clockwise.
    pub rotated: bool,
}

/// A straight cutting mark, mm, top-left origin.
#[derive(Clone, Copy, Debug)]
pub struct MarkIn {
    pub page: u32,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ComposeInput {
    pub sheet_w_mm: f64,
    pub sheet_h_mm: f64,
    pub pages: u32,
    pub labels: Vec<ComposeLabel>,
    pub placements: Vec<PlacementIn>,
    /// Bleed, mm. The artwork's clip box grows by this on every side so artwork that
    /// extends past the trim line is kept; the placements themselves are trim rectangles.
    pub bleed_mm: f64,
    pub marks: Vec<MarkIn>,
    pub mark_width_mm: f64,
    pub mark_rgb: [f64; 3],
    /// Optional text for an extra last page (first line is the title).
    pub summary: Option<Vec<String>>,
    /// When set, everything on each sheet (artwork and marks) is clipped to this rectangle
    /// (x, y, w, h in mm, top-left origin), so no ink lands in the paper margin.
    pub clip_mm: Option<[f64; 4]>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    pub path: String,
    pub pages: u32,
    pub placements: u32,
    pub bytes: u64,
    /// Human-readable list of the checks that passed on the written file.
    pub checks: Vec<String>,
    pub warnings: Vec<String>,
}

type Mat = [f64; 6];

/// Apply `a` first, then `b` (PDF row-vector convention).
fn then(a: Mat, b: Mat) -> Mat {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}
const IDENT: Mat = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn real(v: f64) -> Object { Object::Real(v as f32) }
fn reals(v: &[f64]) -> Object { Object::Array(v.iter().map(|x| real(*x)).collect()) }

struct Imported {
    form_id: ObjectId,
    /// Visible artwork size, pt.
    vis_w: f64,
    vis_h: f64,
    layers: Vec<ObjectId>,
    hidden: BTreeSet<ObjectId>,
}

/// Copies the source document's objects into `dest` and wraps its first page as a
/// Form XObject whose /Matrix bakes in the page's own /Rotate, box origin and /UserUnit.
fn import_label(dest: &mut Document, label: &ComposeLabel, bleed_pt: f64, warnings: &mut Vec<String>) -> Result<Imported, PdfError> {
    let path: &Path = &label.path;
    let mut src = load_doc(path)?;
    src.renumber_objects_with(dest.max_id + 1);
    let first = *src.get_pages().values().next().ok_or(PdfError::NoPages)?;
    let mut w = vec![];
    let g = page_geometry(&src, first, &mut w)?;
    warnings.extend(w.into_iter().map(|m| format!("{}: {m}", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default())));
    let content = src.get_page_content(first)?;
    let resources = inherited(&src, first, b"Resources").cloned().unwrap_or(Object::Dictionary(Dictionary::new()));
    let group = src.get_object(first).ok().and_then(|o| o.as_dict().ok()).and_then(|d| d.get(b"Group").ok()).cloned();

    let res = inherited(&src, first, b"Resources");
    let hidden = hidden_for(&src, res, label.layer.as_deref(), &label.texts, &label.variable_layers, label.show_samples)?;
    let content = strip_hidden(&src, res, &replace_text(&src, res, &content, &label.texts)?, &hidden)?;
    let layers = layers(&src).0;

    dest.max_id = dest.max_id.max(src.max_id);
    dest.objects.extend(std::mem::take(&mut src.objects));

    let mut dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Form",
        "FormType" => 1,
        "BBox" => reals(&[g.bbox[0] - bleed_pt, g.bbox[1] - bleed_pt, g.bbox[2] + bleed_pt, g.bbox[3] + bleed_pt]),
        "Matrix" => reals(&g.matrix()),
        "Resources" => resources,
    };
    if let Some(grp) = group { dict.set("Group", grp); }
    let form_id = dest.add_object(Stream::new(dict, content));
    let (vis_w, vis_h) = g.visible_pt();
    Ok(Imported { form_id, vis_w, vis_h, layers, hidden })
}

pub fn compose(input: &ComposeInput, out: &Path) -> Result<ExportReport, PdfError> {
    let k = PT_PER_MM;
    let (sheet_w, sheet_h) = (input.sheet_w_mm * k, input.sheet_h_mm * k);
    let mut warnings = vec![];

    let mut dest = Document::with_version("1.7");
    let pages_id = dest.new_object_id();

    let used: BTreeSet<u32> = input.placements.iter().map(|p| p.label_id).collect();
    let mut imported: BTreeMap<u32, (Imported, &ComposeLabel)> = BTreeMap::new();
    for id in &used {
        let l = input.labels.iter().find(|l| l.id == *id)
            .ok_or_else(|| PdfError::Invalid(format!("placement references label {id} which has no source file")))?;
        let imp = import_label(&mut dest, l, input.bleed_mm.max(0.0) * k, &mut warnings)?;
        imported.insert(*id, (imp, l));
    }

    let mut xobjects = Dictionary::new();
    for (id, (imp, _)) in &imported { xobjects.set(format!("L{id}"), Object::Reference(imp.form_id)); }
    let resources_id = dest.add_object(dictionary! { "XObject" => xobjects });

    let bleed_pt = input.bleed_mm.max(0.0) * k;
    let mut kids = vec![];
    for page in 0..input.pages {
        let mut s = String::new();
        if let Some([cx, cy, cw, ch]) = input.clip_mm {
            s.push_str(&format!("q\n{:.5} {:.5} {:.5} {:.5} re W n\n", cx * k, sheet_h - (cy + ch) * k, cw * k, ch * k));
        }
        for p in input.placements.iter().filter(|p| p.page == page) {
            let (imp, label) = &imported[&p.label_id];
            let (cw, ch) = (label.cell_w_mm * k, label.cell_h_mm * k);
            let (ew, eh) = if p.rotated { (label.cell_h_mm, label.cell_w_mm) } else { (label.cell_w_mm, label.cell_h_mm) };
            if (p.w - ew).abs() > 1e-4 || (p.h - eh).abs() > 1e-4 {
                return Err(PdfError::Invalid(format!(
                    "placement of label {} is {:.3}×{:.3} mm but the label is {:.3}×{:.3} mm; labels are never scaled",
                    p.label_id, p.w, p.h, ew, eh)));
            }
            let (x, y_bottom) = (p.x * k, sheet_h - (p.y + p.h) * k);
            let (mut ox, mut oy) = ((cw - imp.vis_w) / 2.0, (ch - imp.vis_h) / 2.0);
            let fit = ox.abs() > 0.03 || oy.abs() > 0.03; // > ~0.01 mm: user override of the size
            if !fit { ox = 0.0; oy = 0.0; }
            s.push_str("q\n");
            if p.rotated {
                // 90° clockwise: label-local (u,v) -> page (x + v, y_bottom + cw - u)
                s.push_str(&format!("0 -1 1 0 {:.5} {:.5} cm\n", x, y_bottom + cw));
            } else {
                s.push_str(&format!("1 0 0 1 {:.5} {:.5} cm\n", x, y_bottom));
            }
            if fit {
                s.push_str(&format!("{:.5} {:.5} {:.5} {:.5} re W n\n1 0 0 1 {:.5} {:.5} cm\n", -bleed_pt, -bleed_pt, cw + 2.0 * bleed_pt, ch + 2.0 * bleed_pt, ox, oy));
            }
            s.push_str(&format!("/L{} Do\nQ\n", p.label_id));
        }
        // Cutting marks are vector strokes on top of the artwork, on the paper only.
        let page_marks: Vec<&MarkIn> = input.marks.iter().filter(|m| m.page == page).collect();
        if !page_marks.is_empty() {
            let c = input.mark_rgb;
            s.push_str(&format!("q\n{:.4} {:.4} {:.4} RG\n{:.5} w\n", c[0], c[1], c[2], input.mark_width_mm * k));
            for m in page_marks {
                s.push_str(&format!("{:.5} {:.5} m {:.5} {:.5} l S\n", m.x1 * k, sheet_h - m.y1 * k, m.x2 * k, sheet_h - m.y2 * k));
            }
            s.push_str("Q\n");
        }
        if input.clip_mm.is_some() { s.push_str("Q\n"); }
        let content_id = dest.add_object(Stream::new(dictionary! {}, s.into_bytes()));
        let page_id = dest.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => reals(&[0.0, 0.0, sheet_w, sheet_h]),
            "Resources" => resources_id,
            "Contents" => content_id,
        });
        kids.push(Object::Reference(page_id));
    }
    if let Some(lines) = &input.summary {
        let (regular, bold) = (
            dest.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" }),
            dest.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica-Bold", "Encoding" => "WinAnsiEncoding" }),
        );
        let res = dest.add_object(dictionary! { "Font" => dictionary! { "F1" => regular, "F2" => bold } });
        let content_id = dest.add_object(Stream::new(dictionary! {}, summary_content(lines, sheet_w, sheet_h)));
        let page_id = dest.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id,
            "MediaBox" => reals(&[0.0, 0.0, sheet_w, sheet_h]),
            "Resources" => res, "Contents" => content_id,
        });
        kids.push(Object::Reference(page_id));
    }
    let count = kids.len() as i64;
    dest.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }));
    let mut catalog = dictionary! { "Type" => "Catalog", "Pages" => pages_id };
    // Layer visibility lives in the catalog: without it every hidden layer would print.
    let all: Vec<Object> = imported.values().flat_map(|(i, _)| &i.layers).map(|id| Object::Reference(*id)).collect();
    if !all.is_empty() {
        let off: Vec<Object> = imported.values().flat_map(|(i, _)| &i.hidden).map(|id| Object::Reference(*id)).collect();
        catalog.set("OCProperties", dictionary! { "OCGs" => all.clone(), "D" => dictionary! { "OFF" => off, "Order" => all } });
    }
    let catalog_id = dest.add_object(catalog);
    dest.trailer.set("Root", catalog_id);
    dest.prune_objects();
    dest.compress();
    dest.save(out).map_err(|e| PdfError::Write(e.to_string()))?;

    match verify_export(out, input) {
        Ok(checks) => Ok(ExportReport {
            path: out.to_string_lossy().into_owned(),
            pages: input.pages,
            placements: input.placements.len() as u32,
            bytes: std::fs::metadata(out).map(|m| m.len()).unwrap_or(0),
            checks,
            warnings,
        }),
        Err(e) => {
            let _ = std::fs::remove_file(out);
            Err(e)
        }
    }
}

fn pdf_string(text: &str) -> Vec<u8> {
    let mut out = vec![b'('];
    for c in text.chars() {
        let b = if (c as u32) < 256 && c != '\u{7f}' && (c as u32) >= 32 { c as u32 as u8 } else { b'?' };
        if matches!(b, b'(' | b')' | b'\\') { out.push(b'\\'); }
        out.push(b);
    }
    out.push(b')');
    out
}

fn summary_content(lines: &[String], sheet_w: f64, sheet_h: f64) -> Vec<u8> {
    let k = PT_PER_MM;
    let (left, mut y) = (15.0 * k, sheet_h - 20.0 * k);
    let leading = 5.6 * k;
    let max_lines = ((y - 12.0 * k) / leading) as usize;
    let _ = sheet_w;
    let mut out: Vec<u8> = vec![];
    for (i, line) in lines.iter().enumerate() {
        if i >= max_lines {
            out.extend(format!("BT /F1 9 Tf {left:.2} {y:.2} Td ").into_bytes());
            out.extend(pdf_string("…"));
            out.extend(b" Tj ET\n");
            break;
        }
        let (font, size) = if i == 0 { ("F2", 16) } else if line.starts_with('#') { ("F2", 11) } else { ("F1", 10) };
        let text = line.trim_start_matches('#').trim_start();
        out.extend(format!("BT /{font} {size} Tf {left:.2} {y:.2} Td ").into_bytes());
        out.extend(pdf_string(text));
        out.extend(b" Tj ET\n");
        y -= if i == 0 { leading * 1.8 } else { leading };
    }
    out
}

fn count_images(doc: &Document) -> usize {
    doc.objects.values().filter(|o| match o {
        Object::Stream(s) => s.dict.get(b"Subtype").ok().and_then(|v| v.as_name().ok()) == Some(b"Image"),
        _ => false,
    }).count()
}

/// Re-opens the written PDF and checks it against the layout *independently of the
/// code that produced it*: page sizes, the true on-page rectangle of every drawn
/// artwork (derived by interpreting the content stream), preservation of the
/// artwork's content stream, and that no raster images were introduced.
pub fn verify_export(path: &Path, input: &ComposeInput) -> Result<Vec<String>, PdfError> {
    const TOL_MM: f64 = 0.01;
    let fail = |m: String| Err(PdfError::Verification(m));
    let doc = Document::load(path).map_err(|e| PdfError::Verification(format!("cannot reopen output: {e}")))?;
    let pages: Vec<ObjectId> = doc.get_pages().values().copied().collect();
    let want_pages = input.pages as usize + input.summary.is_some() as usize;
    if pages.len() != want_pages {
        return fail(format!("expected {} pages, found {}", want_pages, pages.len()));
    }
    let bleed = input.bleed_mm.max(0.0);

    // Source artwork sizes, read independently from the original files.
    let mut art_mm: BTreeMap<u32, (f64, f64)> = BTreeMap::new();
    let mut src_images = 0usize;
    let mut src_content: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    // Per label: each layer resource name its content uses, and whether it must be hidden.
    let mut src_layers: BTreeMap<u32, Vec<(Vec<u8>, bool)>> = BTreeMap::new();
    // Per label: resource name of each text layer and the text it must show.
    let mut src_texts: BTreeMap<u32, Vec<(Vec<u8>, String, String)>> = BTreeMap::new();
    let (out_all, out_hidden) = layers(&doc);
    for id in input.placements.iter().map(|p| p.label_id).collect::<BTreeSet<_>>() {
        let l = input.labels.iter().find(|l| l.id == id).unwrap();
        let src = load_doc(&l.path)?;
        let first = *src.get_pages().values().next().ok_or(PdfError::NoPages)?;
        let g = page_geometry(&src, first, &mut vec![])?;
        art_mm.insert(id, g.visible_mm());
        src_images += count_images(&src);
        let res = inherited(&src, first, b"Resources");
        let hidden = hidden_for(&src, res, l.layer.as_deref(), &l.texts, &l.variable_layers, l.show_samples)?;
        src_layers.insert(id, properties(&src, res).into_iter().map(|(k, ocg)| (k, hidden.contains(&ocg))).collect());
        src_texts.insert(id, l.texts.iter().flat_map(|(name, text)| key_of(&src, res, name).into_iter().map(move |k| (k, name.clone(), text.clone()))).collect());
        src_content.insert(id, strip_hidden(&src, res, &replace_text(&src, res, &src.get_page_content(first)?, &l.texts)?, &hidden)?);
    }

    let mut drawn_total = 0usize;
    let mut marks_total = 0usize;
    for (pi, page_id) in pages.iter().enumerate() {
        let g = page_geometry(&doc, *page_id, &mut vec![])?;
        let (w, h) = g.visible_mm();
        if g.rotation != 0 || (g.user_unit - 1.0).abs() > 1e-9
            || (w - input.sheet_w_mm).abs() > TOL_MM || (h - input.sheet_h_mm).abs() > TOL_MM {
            return fail(format!("page {} is {:.3}×{:.3} mm, expected {:.3}×{:.3} mm", pi + 1, w, h, input.sheet_w_mm, input.sheet_h_mm));
        }
        let page_h_pt = input.sheet_h_mm * PT_PER_MM;
        let is_summary = pi as u32 >= input.pages;

        let xobjs: Dictionary = match inherited(&doc, *page_id, b"Resources") {
            Some(Object::Dictionary(r)) => match r.get(b"XObject") {
                Ok(Object::Dictionary(d)) => d.clone(),
                Ok(Object::Reference(id)) => doc.get_dictionary(*id).map(|d| d.clone()).unwrap_or_default(),
                _ => Dictionary::new(),
            },
            _ => Dictionary::new(),
        };
        let content = doc.get_and_decode_page_content(*page_id).map_err(|e| PdfError::Verification(e.to_string()))?;

        // The page-wide clip must come first and stay in force until the last operator.
        if let (Some([cx, cy, cw, ch]), false) = (input.clip_mm, is_summary) {
            let ops = &content.operations;
            let nums = |i: usize| -> Vec<f64> { ops.get(i).map(|o| o.operands.iter().filter_map(|v| num(&doc, v)).collect()).unwrap_or_default() };
            let op = |i: usize| ops.get(i).map(|o| o.operator.as_str()).unwrap_or("");
            let r = nums(1);
            let want = [cx * PT_PER_MM, page_h_pt - (cy + ch) * PT_PER_MM, cw * PT_PER_MM, ch * PT_PER_MM];
            let rect_ok = r.len() == 4 && r.iter().zip(want).all(|(a, b)| (a - b).abs() <= TOL_MM * PT_PER_MM);
            if !(op(0) == "q" && op(1) == "re" && rect_ok && op(2) == "W" && op(3) == "n" && op(ops.len().saturating_sub(1)) == "Q") {
                return fail(format!("page {} is not clipped to the printable area", pi + 1));
            }
            let mut depth = 0i32;
            for (i, o) in ops.iter().enumerate() {
                match o.operator.as_str() { "q" => depth += 1, "Q" => depth -= 1, _ => {} }
                if depth <= 0 && i + 1 < ops.len() { return fail(format!("page {}: something is drawn outside the printable-area clip", pi + 1)); }
            }
        }

        // (label id, left, top, width, height) in mm, top-left origin
        let mut found: Vec<(u32, f64, f64, f64, f64)> = vec![];
        let mut stack: Vec<Mat> = vec![];
        let mut ctm = IDENT;
        // stroked line segments (mm, top-left origin) and the stroke width in effect (mm)
        let mut strokes: Vec<(f64, f64, f64, f64)> = vec![];
        let mut pending: Vec<(f64, f64, f64, f64)> = vec![];
        let mut cur: Option<(f64, f64)> = None;
        let mut line_w = 1.0;
        let mut widths: Vec<f64> = vec![];
        let to_mm = |ctm: &Mat, x: f64, y: f64| -> (f64, f64) {
            let (px, py) = (ctm[0] * x + ctm[2] * y + ctm[4], ctm[1] * x + ctm[3] * y + ctm[5]);
            (px * MM_PER_PT, (page_h_pt - py) * MM_PER_PT)
        };
        for op in &content.operations {
            if is_summary && op.operator == "Do" { return fail("the summary page must not draw label artwork".into()); }
            match op.operator.as_str() {
                "w" => { if let Some(v) = op.operands.first().and_then(|o| num(&doc, o)) { line_w = v * (ctm[0].hypot(ctm[1])); } }
                "m" => {
                    let v: Vec<f64> = op.operands.iter().filter_map(|o| num(&doc, o)).collect();
                    if v.len() == 2 { cur = Some(to_mm(&ctm, v[0], v[1])); }
                }
                "l" => {
                    let v: Vec<f64> = op.operands.iter().filter_map(|o| num(&doc, o)).collect();
                    if let (Some(a), 2) = (cur, v.len()) {
                        let b = to_mm(&ctm, v[0], v[1]);
                        pending.push((a.0, a.1, b.0, b.1));
                        cur = Some(b);
                    }
                }
                "S" => { widths.push(line_w * MM_PER_PT); strokes.append(&mut pending); cur = None; }
                "q" => stack.push(ctm),
                "Q" => ctm = stack.pop().unwrap_or(IDENT),
                "cm" => {
                    let v: Vec<f64> = op.operands.iter().filter_map(|o| num(&doc, o)).collect();
                    if v.len() == 6 { ctm = then([v[0], v[1], v[2], v[3], v[4], v[5]], ctm); }
                }
                "Do" => {
                    let name = op.operands.first().and_then(|o| o.as_name().ok()).unwrap_or(b"");
                    let name_s = String::from_utf8_lossy(name).to_string();
                    let id: u32 = name_s.trim_start_matches('L').parse().map_err(|_| PdfError::Verification(format!("unexpected XObject {name_s}")))?;
                    let form = xobjs.get(name).ok().and_then(|o| o.as_reference().ok())
                        .and_then(|r| doc.get_object(r).ok()).and_then(|o| o.as_stream().ok())
                        .ok_or_else(|| PdfError::Verification(format!("XObject {name_s} missing")))?;
                    let arr = |key: &[u8]| -> Option<Vec<f64>> {
                        form.dict.get(key).ok()?.as_array().ok().map(|a| a.iter().filter_map(|o| num(&doc, o)).collect())
                    };
                    let bbox = arr(b"BBox").filter(|v| v.len() == 4).ok_or_else(|| PdfError::Verification("form without BBox".into()))?;
                    let fm = arr(b"Matrix").filter(|v| v.len() == 6).unwrap_or(IDENT.to_vec());
                    let full = then([fm[0], fm[1], fm[2], fm[3], fm[4], fm[5]], ctm);
                    let pts = [(bbox[0], bbox[1]), (bbox[2], bbox[1]), (bbox[0], bbox[3]), (bbox[2], bbox[3])]
                        .map(|(x, y)| (full[0] * x + full[2] * y + full[4], full[1] * x + full[3] * y + full[5]));
                    let (minx, maxx) = pts.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
                    let (miny, maxy) = pts.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
                    found.push((id, minx * MM_PER_PT, (page_h_pt - maxy) * MM_PER_PT, (maxx - minx) * MM_PER_PT, (maxy - miny) * MM_PER_PT));

                    // The artwork stream itself must be byte-identical to the source page content.
                    let got = form.decompressed_content().unwrap_or_else(|_| form.content.clone());
                    if src_content.get(&id).map(|c| c != &got).unwrap_or(true) {
                        return fail(format!("artwork of label {id} differs from the source PDF"));
                    }
                    let drawn = properties(&doc, form.dict.get(b"Resources").ok());
                    for (key, hide) in src_layers.get(&id).into_iter().flatten() {
                        let ok = drawn.iter().any(|(k, ocg)| k == key && out_all.contains(ocg) && out_hidden.contains(ocg) == *hide);
                        if !ok { return fail(format!("label {id}: a layer is not {} as planned", if *hide { "hidden" } else { "shown" })); }
                    }
                    for (key, name, text) in src_texts.get(&id).into_iter().flatten() {
                        if &shown_text(&got, key) != text { return fail(format!("label {id}: layer {name} does not show \"{text}\"")); }
                    }
                }
                _ => {}
            }
        }

        if is_summary { continue; }

        // Cutting marks: every planned mark is drawn where planned, with the planned width.
        let planned: Vec<&MarkIn> = input.marks.iter().filter(|m| m.page as usize == pi).collect();
        if planned.len() != strokes.len() {
            return fail(format!("page {} draws {} cutting marks, expected {}", pi + 1, strokes.len(), planned.len()));
        }
        let mut used = vec![false; strokes.len()];
        for m in &planned {
            let near = |a: f64, b: f64| (a - b).abs() <= TOL_MM;
            let hit = strokes.iter().enumerate().position(|(i, s)| !used[i] && (
                (near(s.0, m.x1) && near(s.1, m.y1) && near(s.2, m.x2) && near(s.3, m.y2))
                || (near(s.0, m.x2) && near(s.1, m.y2) && near(s.2, m.x1) && near(s.3, m.y1))));
            match hit {
                Some(i) => used[i] = true,
                None => return fail(format!("page {}: cutting mark ({:.2},{:.2})-({:.2},{:.2}) was not drawn there", pi + 1, m.x1, m.y1, m.x2, m.y2)),
            }
        }
        if !planned.is_empty() && widths.iter().any(|w| (w - input.mark_width_mm).abs() > 0.005) {
            return fail(format!("page {}: cutting marks are not {:.3} mm thick", pi + 1, input.mark_width_mm));
        }
        marks_total += strokes.len();

        let expected: Vec<&PlacementIn> = input.placements.iter().filter(|p| p.page as usize == pi).collect();
        if expected.len() != found.len() {
            return fail(format!("page {} draws {} labels, expected {}", pi + 1, found.len(), expected.len()));
        }
        let mut taken = vec![false; found.len()];
        for e in expected {
            let (aw, ah) = art_mm[&e.label_id];
            let (aw, ah) = if e.rotated { (ah, aw) } else { (aw, ah) };
            // Artwork is centred in its cell; for unmodified labels this is the cell itself.
            let (ecx, ecy) = (e.x + e.w / 2.0, e.y + e.h / 2.0);
            let hit = found.iter().enumerate().position(|(i, f)| {
                !taken[i] && f.0 == e.label_id
                    && ((f.1 + f.3 / 2.0) - ecx).abs() <= TOL_MM && ((f.2 + f.4 / 2.0) - ecy).abs() <= TOL_MM
                    && (f.3 - (aw + 2.0 * bleed)).abs() <= TOL_MM && (f.4 - (ah + 2.0 * bleed)).abs() <= TOL_MM
            });
            match hit {
                Some(i) => taken[i] = true,
                None => return fail(format!(
                    "page {}: label {} expected at ({:.3},{:.3}) size {:.3}×{:.3} mm was not drawn there", pi + 1, e.label_id, e.x, e.y, e.w, e.h)),
            }
        }
        drawn_total += found.len();
    }

    let out_images = count_images(&doc);
    if out_images > src_images {
        return fail("the output contains more raster images than the source labels; artwork may have been rasterised".into());
    }
    let mut checks = vec![
        format!("{} sheet(s) of {:.1}×{:.1} mm, unrotated, 100% scale", input.pages, input.sheet_w_mm, input.sheet_h_mm),
        format!("{drawn_total} label(s) found at their exact planned position and size (±{TOL_MM} mm)"),
        if src_texts.values().all(Vec::is_empty) { "artwork content streams are byte-identical to the source PDFs, apart from removed hidden-layer painting (vector data preserved)".into() }
        else { "artwork content streams match the source PDFs except the replaced layer text (vector data preserved)".to_string() },
        format!("no rasterisation: {out_images} embedded image(s) in output vs {src_images} in sources"),
    ];
    let n_hidden = src_layers.values().flatten().filter(|l| l.1).count();
    if n_hidden > 0 { checks.push(format!("{n_hidden} artwork layer(s) are switched off as planned and paint nothing")); }
    for (_, name, text) in src_texts.values().flatten() { checks.push(format!("layer {name} reads \"{text}\"")); }
    if marks_total > 0 { checks.push(format!("{marks_total} cutting mark(s) drawn at their planned positions, {:.2} mm thick", input.mark_width_mm)); }
    if bleed > 0.0 { checks.push(format!("{bleed} mm bleed: artwork clip box extends {bleed} mm beyond each trim edge")); }
    if let Some([x, y, w, h]) = input.clip_mm {
        checks.push(format!("nothing is printed in the margins: every sheet is clipped to the printable area ({x:.1}, {y:.1}) – ({:.1}, {:.1}) mm", x + w, y + h));
    }
    if input.summary.is_some() { checks.push("summary page appended after the last sheet".into()); }
    Ok(checks)
}
