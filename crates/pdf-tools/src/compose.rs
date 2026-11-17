use crate::geometry::{inherited, load_doc, num, page_geometry};
use crate::{PdfError, MM_PER_PT, PT_PER_MM};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ComposeLabel {
    pub id: u32,
    pub path: PathBuf,
    /// Size of the label's cell in the layout (unrotated), mm. Equals the PDF's own
    /// size unless the user overrode it, in which case the artwork is centred and clipped.
    pub cell_w_mm: f64,
    pub cell_h_mm: f64,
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

#[derive(Clone, Debug)]
pub struct ComposeInput {
    pub sheet_w_mm: f64,
    pub sheet_h_mm: f64,
    pub pages: u32,
    pub labels: Vec<ComposeLabel>,
    pub placements: Vec<PlacementIn>,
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
}

/// Copies the source document's objects into `dest` and wraps its first page as a
/// Form XObject whose /Matrix bakes in the page's own /Rotate, box origin and /UserUnit.
fn import_label(dest: &mut Document, path: &Path, warnings: &mut Vec<String>) -> Result<Imported, PdfError> {
    let mut src = load_doc(path)?;
    src.renumber_objects_with(dest.max_id + 1);
    let first = *src.get_pages().values().next().ok_or(PdfError::NoPages)?;
    let mut w = vec![];
    let g = page_geometry(&src, first, &mut w)?;
    warnings.extend(w.into_iter().map(|m| format!("{}: {m}", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default())));
    let content = src.get_page_content(first)?;
    let resources = inherited(&src, first, b"Resources").cloned().unwrap_or(Object::Dictionary(Dictionary::new()));
    let group = src.get_object(first).ok().and_then(|o| o.as_dict().ok()).and_then(|d| d.get(b"Group").ok()).cloned();

    dest.max_id = dest.max_id.max(src.max_id);
    dest.objects.extend(std::mem::take(&mut src.objects));

    let mut dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Form",
        "FormType" => 1,
        "BBox" => reals(&g.bbox),
        "Matrix" => reals(&g.matrix()),
        "Resources" => resources,
    };
    if let Some(grp) = group { dict.set("Group", grp); }
    let form_id = dest.add_object(Stream::new(dict, content));
    let (vis_w, vis_h) = g.visible_pt();
    Ok(Imported { form_id, vis_w, vis_h })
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
        let imp = import_label(&mut dest, &l.path, &mut warnings)?;
        imported.insert(*id, (imp, l));
    }

    let mut xobjects = Dictionary::new();
    for (id, (imp, _)) in &imported { xobjects.set(format!("L{id}"), Object::Reference(imp.form_id)); }
    let resources_id = dest.add_object(dictionary! { "XObject" => xobjects });

    let mut kids = vec![];
    for page in 0..input.pages {
        let mut s = String::new();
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
                s.push_str(&format!("0 0 {:.5} {:.5} re W n\n1 0 0 1 {:.5} {:.5} cm\n", cw, ch, ox, oy));
            }
            s.push_str(&format!("/L{} Do\nQ\n", p.label_id));
        }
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
    let count = kids.len() as i64;
    dest.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }));
    let catalog_id = dest.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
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
    if pages.len() as u32 != input.pages {
        return fail(format!("expected {} pages, found {}", input.pages, pages.len()));
    }

    // Source artwork sizes, read independently from the original files.
    let mut art_mm: BTreeMap<u32, (f64, f64)> = BTreeMap::new();
    let mut src_images = 0usize;
    let mut src_content: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    for id in input.placements.iter().map(|p| p.label_id).collect::<BTreeSet<_>>() {
        let l = input.labels.iter().find(|l| l.id == id).unwrap();
        let src = load_doc(&l.path)?;
        let first = *src.get_pages().values().next().ok_or(PdfError::NoPages)?;
        let g = page_geometry(&src, first, &mut vec![])?;
        art_mm.insert(id, g.visible_mm());
        src_images += count_images(&src);
        src_content.insert(id, src.get_page_content(first)?);
    }

    let mut drawn_total = 0usize;
    for (pi, page_id) in pages.iter().enumerate() {
        let g = page_geometry(&doc, *page_id, &mut vec![])?;
        let (w, h) = g.visible_mm();
        if g.rotation != 0 || (g.user_unit - 1.0).abs() > 1e-9
            || (w - input.sheet_w_mm).abs() > TOL_MM || (h - input.sheet_h_mm).abs() > TOL_MM {
            return fail(format!("page {} is {:.3}×{:.3} mm, expected {:.3}×{:.3} mm", pi + 1, w, h, input.sheet_w_mm, input.sheet_h_mm));
        }
        let page_h_pt = input.sheet_h_mm * PT_PER_MM;

        let xobjs: Dictionary = match inherited(&doc, *page_id, b"Resources") {
            Some(Object::Dictionary(r)) => match r.get(b"XObject") {
                Ok(Object::Dictionary(d)) => d.clone(),
                Ok(Object::Reference(id)) => doc.get_dictionary(*id).map(|d| d.clone()).unwrap_or_default(),
                _ => Dictionary::new(),
            },
            _ => Dictionary::new(),
        };
        let content = doc.get_and_decode_page_content(*page_id).map_err(|e| PdfError::Verification(e.to_string()))?;

        // (label id, left, top, width, height) in mm, top-left origin
        let mut found: Vec<(u32, f64, f64, f64, f64)> = vec![];
        let mut stack: Vec<Mat> = vec![];
        let mut ctm = IDENT;
        for op in &content.operations {
            match op.operator.as_str() {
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
                }
                _ => {}
            }
        }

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
                    && (f.3 - aw).abs() <= TOL_MM && (f.4 - ah).abs() <= TOL_MM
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
    Ok(vec![
        format!("{} page(s) of {:.1}×{:.1} mm, unrotated, 100% scale", pages.len(), input.sheet_w_mm, input.sheet_h_mm),
        format!("{drawn_total} label(s) found at their exact planned position and size (±{TOL_MM} mm)"),
        "artwork content streams are byte-identical to the source PDFs (vector data preserved)".into(),
        format!("no rasterisation: {out_images} embedded image(s) in output vs {src_images} in sources"),
    ])
}
