use crate::{PdfError, MM_PER_PT};
use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::Serialize;
use std::path::Path;

/// The visible area of a page, in PDF points, after boxes, /Rotate and /UserUnit.
#[derive(Clone, Copy, Debug)]
pub struct PageGeometry {
    /// Box in unrotated page space (x0,y0,x1,y1), normalised.
    pub bbox: [f64; 4],
    /// Clockwise rotation in degrees: 0, 90, 180 or 270.
    pub rotation: i32,
    /// Multiplier from user space to points (1.0 unless /UserUnit is set).
    pub user_unit: f64,
    pub box_source: &'static str,
}

impl PageGeometry {
    pub fn box_w(&self) -> f64 { self.bbox[2] - self.bbox[0] }
    pub fn box_h(&self) -> f64 { self.bbox[3] - self.bbox[1] }
    /// Visible size in points as a viewer shows it.
    pub fn visible_pt(&self) -> (f64, f64) {
        let (w, h) = (self.box_w() * self.user_unit, self.box_h() * self.user_unit);
        if self.rotation % 180 == 90 { (h, w) } else { (w, h) }
    }
    pub fn visible_mm(&self) -> (f64, f64) {
        let (w, h) = self.visible_pt();
        (w * MM_PER_PT, h * MM_PER_PT)
    }
    /// Affine matrix [a b c d e f] mapping box space to visible space (origin
    /// bottom-left), including the page's /Rotate and /UserUnit.
    pub fn matrix(&self) -> [f64; 6] {
        let [x0, y0, ..] = self.bbox;
        let (w, h) = (self.box_w(), self.box_h());
        let m = match self.rotation {
            90 => [0.0, -1.0, 1.0, 0.0, -y0, x0 + w],
            180 => [-1.0, 0.0, 0.0, -1.0, x0 + w, y0 + h],
            270 => [0.0, 1.0, -1.0, 0.0, y0 + h, -x0],
            _ => [1.0, 0.0, 0.0, 1.0, -x0, -y0],
        };
        m.map(|v| v * self.user_unit)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfInfo {
    pub page_count: u32,
    pub width_mm: f64,
    pub height_mm: f64,
    pub rotation: i32,
    pub user_unit: f64,
    /// Which page box defined the size: "TrimBox", "CropBox" or "MediaBox".
    pub box_source: String,
    pub warnings: Vec<String>,
    /// Layers of layered artwork (empty for ordinary PDFs).
    pub layers: Vec<crate::LayerInfo>,
}

pub(crate) fn num(doc: &Document, o: &Object) -> Option<f64> {
    match o {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(*r as f64),
        Object::Reference(id) => doc.get_object(*id).ok().and_then(|o| num(doc, o)),
        _ => None,
    }
}

/// Looks a key up on the page, then up the /Parent chain (inheritable attributes).
pub(crate) fn inherited<'a>(doc: &'a Document, page: ObjectId, key: &[u8]) -> Option<&'a Object> {
    let mut cur: Option<&Dictionary> = doc.get_object(page).ok()?.as_dict().ok();
    for _ in 0..64 {
        let d = cur?;
        if let Ok(v) = d.get(key) {
            return Some(match v {
                Object::Reference(id) => doc.get_object(*id).ok()?,
                other => other,
            });
        }
        cur = d.get(b"Parent").ok()
            .and_then(|p| p.as_reference().ok())
            .and_then(|id| doc.get_object(id).ok())
            .and_then(|o| o.as_dict().ok());
    }
    None
}

fn rect_of(doc: &Document, o: Option<&Object>) -> Option<[f64; 4]> {
    let arr = o?.as_array().ok()?;
    if arr.len() != 4 { return None; }
    let v: Vec<f64> = arr.iter().filter_map(|x| num(doc, x)).collect();
    if v.len() != 4 { return None; }
    let r = [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])];
    (r[2] - r[0] > 0.0 && r[3] - r[1] > 0.0).then_some(r)
}

fn intersect(a: [f64; 4], b: [f64; 4]) -> Option<[f64; 4]> {
    let r = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    (r[2] - r[0] > 0.0 && r[3] - r[1] > 0.0).then_some(r)
}

pub fn page_geometry(doc: &Document, page: ObjectId, warnings: &mut Vec<String>) -> Result<PageGeometry, PdfError> {
    let media = match rect_of(doc, inherited(doc, page, b"MediaBox")) {
        Some(m) => m,
        None => {
            warnings.push("Page has no valid MediaBox; assumed US Letter.".into());
            [0.0, 0.0, 612.0, 792.0]
        }
    };
    let crop = rect_of(doc, inherited(doc, page, b"CropBox")).and_then(|c| intersect(c, media));
    let visible = crop.unwrap_or(media);
    // TrimBox is the finished label size when a design tool provides one.
    let trim = rect_of(doc, doc.get_object(page).ok().and_then(|o| o.as_dict().ok()).and_then(|d| d.get(b"TrimBox").ok()))
        .and_then(|t| intersect(t, visible));
    let (bbox, box_source) = match (trim, crop) {
        (Some(t), _) => (t, "TrimBox"),
        (None, Some(c)) => (c, "CropBox"),
        _ => (media, "MediaBox"),
    };

    let mut rotation = inherited(doc, page, b"Rotate").and_then(|o| num(doc, o)).unwrap_or(0.0) as i64;
    rotation = ((rotation % 360) + 360) % 360;
    if rotation % 90 != 0 {
        warnings.push(format!("Unsupported page rotation {rotation}°; ignored."));
        rotation = 0;
    }
    let user_unit = doc.get_object(page).ok().and_then(|o| o.as_dict().ok())
        .and_then(|d| d.get(b"UserUnit").ok()).and_then(|o| num(doc, o))
        .filter(|u| *u > 0.0).unwrap_or(1.0);
    if (user_unit - 1.0).abs() > 1e-9 {
        warnings.push(format!("Page uses /UserUnit {user_unit}; the size accounts for it."));
    }
    Ok(PageGeometry { bbox, rotation: rotation as i32, user_unit, box_source })
}

pub fn load_doc(path: &Path) -> Result<Document, PdfError> {
    let mut doc = Document::load(path).map_err(|e| PdfError::Read(e.to_string()))?;
    if doc.is_encrypted() {
        doc.decrypt("").map_err(|_| PdfError::Encrypted)?;
    }
    Ok(doc)
}

/// Reads a label PDF. Layers named in `DEFAULT_VARIABLES` count as variables.
pub fn inspect_file(path: &Path) -> Result<PdfInfo, PdfError> {
    inspect_file_with(path, &crate::DEFAULT_VARIABLES.iter().map(|s| s.to_string()).collect())
}

/// Reads a label PDF; `variables` are the layer names chosen as variables.
pub fn inspect_file_with(path: &Path, variables: &std::collections::BTreeSet<String>) -> Result<PdfInfo, PdfError> {
    let doc = load_doc(path)?;
    let pages = doc.get_pages();
    let first = pages.values().next().ok_or(PdfError::NoPages)?;
    let mut warnings = vec![];
    let g = page_geometry(&doc, *first, &mut warnings)?;
    let (w, h) = g.visible_mm();
    if pages.len() > 1 {
        warnings.push(format!("This PDF has {} pages. Only the first page is used as the label.", pages.len()));
    }
    Ok(PdfInfo {
        page_count: pages.len() as u32,
        width_mm: w,
        height_mm: h,
        rotation: g.rotation,
        user_unit: g.user_unit,
        box_source: g.box_source.to_string(),
        warnings,
        layers: doc.get_page_content(*first).map(|c| crate::layers::describe(&doc, inherited(&doc, *first, b"Resources"), &c, variables)).unwrap_or_default(),
    })
}
