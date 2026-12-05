//! Layered artwork: one source PDF can hold every product as a layer (optional content
//! group). The layer **vocabulary** is how a designer talks to the app, by layer name:
//!
//! | Layer name | Meaning |
//! |---|---|
//! | `visible` | always shown |
//! | `hidden` | never shown |
//! | a layer **chosen as a variable** | the layer's one line of live text is replaced by the job's value, and the layer is shown only when a value is given |
//! | `<variable>-label` | a caption that belongs to a variable: shown exactly when the variable is |
//! | anything else | a product layer: shown only when it is the selected one (the SKU) |
//!
//! Which layers are variables is a choice made per artwork (the library entry keeps it); new artwork
//! starts with the layers named in the plugin settings (`DEFAULT_VARIABLES` until set). New roles
//! are new arms in `role`.

use crate::geometry::num;
use crate::PdfError;
use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const ALWAYS_SHOWN: &str = "visible";
pub const NEVER_SHOWN: &str = "hidden";
pub const CAPTION_SUFFIX: &str = "-label";
const ALWAYS_ON: &str = ALWAYS_SHOWN;
const ALWAYS_OFF: &str = NEVER_SHOWN;
const CAPTION: &str = CAPTION_SUFFIX;
/// The layer names taken as variables until the plugin settings say otherwise.
pub const DEFAULT_VARIABLES: [&str; 2] = ["batch-date", "batch-ref"];

fn invalid<T>(m: String) -> Result<T, PdfError> { Err(PdfError::Invalid(m)) }

/// What a layer is for, as shown to the user.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LayerInfo {
    pub name: String,
    /// "visible", "hidden", "variable", "caption" or "product".
    pub role: String,
    /// Shown in the file's own view.
    pub on: bool,
    /// The layer's sample text (variables).
    pub text: String,
}

impl Default for LayerInfo {
    fn default() -> Self { LayerInfo { name: String::new(), role: "product".into(), on: false, text: String::new() } }
}

/// A layer's role, given which layers of its artwork were chosen as variables.
pub fn role(name: &str, variables: &BTreeSet<String>) -> &'static str {
    let owner = name.strip_suffix(CAPTION).unwrap_or(name);
    match name {
        ALWAYS_ON => "visible",
        ALWAYS_OFF => "hidden",
        _ if variables.contains(name) => "variable",
        _ if owner != name && variables.contains(owner) => "caption",
        _ => "product",
    }
}

fn dict<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Dictionary> { doc.dereference(o).ok()?.1.as_dict().ok() }
fn entry<'a>(doc: &'a Document, d: &'a Dictionary, key: &[u8]) -> Option<&'a Dictionary> { dict(doc, d.get(key).ok()?) }

/// A document's layers and the ones its default view hides.
pub(crate) fn layers(doc: &Document) -> (Vec<ObjectId>, BTreeSet<ObjectId>) {
    let refs = |d: &Dictionary, key: &[u8]| -> Vec<ObjectId> {
        d.get(key).ok().and_then(|o| doc.dereference(o).ok()).and_then(|(_, o)| o.as_array().ok())
            .map(|a| a.iter().filter_map(|v| v.as_reference().ok()).collect()).unwrap_or_default()
    };
    let Some(props) = doc.catalog().ok().and_then(|c| entry(doc, c, b"OCProperties")) else { return Default::default() };
    let all = refs(props, b"OCGs");
    let hidden = match entry(doc, props, b"D") {
        Some(d) if d.get(b"BaseState").ok().and_then(|v| v.as_name().ok()) == Some(b"OFF") => {
            let on = refs(d, b"ON");
            all.iter().copied().filter(|id| !on.contains(id)).collect()
        }
        Some(d) => refs(d, b"OFF").into_iter().collect(),
        None => BTreeSet::new(),
    };
    (all, hidden)
}

/// The resource names (`/Properties`) a page's content uses to refer to its layers.
pub(crate) fn properties(doc: &Document, resources: Option<&Object>) -> Vec<(Vec<u8>, ObjectId)> {
    let Some(props) = resources.and_then(|r| dict(doc, r)).and_then(|r| entry(doc, r, b"Properties")) else { return vec![] };
    props.iter().filter_map(|(k, v)| v.as_reference().ok().map(|id| (k.clone(), id))).collect()
}

fn name_of(doc: &Document, id: ObjectId) -> String {
    let Some(bytes) = doc.get_dictionary(id).ok().and_then(|d| d.get(b"Name").ok()).and_then(|n| n.as_str().ok()) else { return String::new() };
    match bytes.strip_prefix(&[0xfe, 0xff]) {
        Some(u) => String::from_utf16_lossy(&u.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        None => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// The layers to switch off. Without a selected product or variables this is the file's own
/// choice. Otherwise the vocabulary decides (see the module notes); with a product selected,
/// every other product layer is off, and without one they keep the file's own state.
pub(crate) fn hidden_for(doc: &Document, resources: Option<&Object>, selected: Option<&str>, texts: &BTreeMap<String, String>, variables: &BTreeSet<String>, show_samples: bool)
    -> Result<BTreeSet<ObjectId>, PdfError> {
    let (all, default_hidden) = layers(doc);
    if selected.is_none() && texts.is_empty() && !show_samples { return Ok(default_hidden); }
    if let Some(selected) = selected {
        let used: BTreeSet<String> = properties(doc, resources).iter().map(|(_, id)| name_of(doc, *id)).collect();
        for want in [selected, ALWAYS_ON] {
            if !used.contains(want) {
                let have: Vec<&str> = used.iter().map(String::as_str).filter(|n| !n.is_empty()).collect();
                return invalid(format!("The artwork has no layer called \"{want}\". Its layers are: {}.", have.join(", ")));
            }
        }
    }
    Ok(all.into_iter().filter(|id| {
        let name = name_of(doc, *id);
        let owner = name.strip_suffix(CAPTION).unwrap_or(&name);
        match name.as_str() {
            ALWAYS_ON => false,
            ALWAYS_OFF => true,
            _ if texts.contains_key(owner) => false,
            _ if variables.contains(owner) => !show_samples,
            _ => match selected { Some(s) => name != s, None => default_hidden.contains(id) },
        }
    }).collect())
}

/// The artwork's layers with their roles and sample text, in the order the file lists them.
pub fn describe(doc: &Document, resources: Option<&Object>, content: &[u8], variables: &BTreeSet<String>) -> Vec<LayerInfo> {
    let (_, hidden) = layers(doc);
    let text = all_text(content);
    let mut props = properties(doc, resources);
    props.sort_by(|a, b| (a.0.len(), &a.0).cmp(&(b.0.len(), &b.0)));
    let mut seen = BTreeSet::new();
    props.into_iter().filter_map(|(key, id)| {
        let name = name_of(doc, id);
        if name.is_empty() || !seen.insert(name.clone()) { return None; }
        Some(LayerInfo { role: role(&name, variables).into(), on: !hidden.contains(&id), text: text.get(&key).cloned().unwrap_or_default(), name })
    }).collect()
}

fn delimiter(c: u8) -> bool { c.is_ascii_whitespace() || c == 0 || b"()<>[]{}/%".contains(&c) }

/// Calls `f(operator, operands, start, end)` for each operator, with byte positions, so an
/// edit can leave every other byte of the stream as it was.
fn operators<'a>(s: &'a [u8], mut f: impl FnMut(&'a [u8], &[&'a [u8]], usize, usize) -> Result<(), PdfError>) -> Result<(), PdfError> {
    let (mut i, mut operands, mut start): (usize, Vec<&[u8]>, Option<usize>) = (0, vec![], None);
    while i < s.len() {
        let (c, from) = (s[i], i);
        if c.is_ascii_whitespace() || c == 0 { i += 1; continue; }
        if c == b'%' { while i < s.len() && s[i] != b'\n' && s[i] != b'\r' { i += 1; } continue; }
        let mut operand = true;
        if c == b'(' {
            let mut depth = 0;
            while i < s.len() {
                match s[i] { b'\\' => i += 1, b'(' => depth += 1, b')' => depth -= 1, _ => {} }
                i += 1;
                if depth == 0 { break; }
            }
        } else if s[i..].starts_with(b"<<") || s[i..].starts_with(b">>") {
            i += 2;
        } else if c == b'<' {
            while i < s.len() && s[i] != b'>' { i += 1; }
            i += 1;
        } else if b"[]{}>)".contains(&c) {
            i += 1;
        } else {
            i += 1;
            while i < s.len() && !delimiter(s[i]) { i += 1; }
            let word = &s[from..i];
            operand = c == b'/' || c.is_ascii_digit() || b"+-.".contains(&c) || matches!(word, b"true" | b"false" | b"null");
        }
        i = i.min(s.len());
        let first = *start.get_or_insert(from);
        if operand { operands.push(&s[from..i]); continue; }
        let op = &s[from..i];
        f(op, &operands, first, i)?;
        operands.clear();
        start = None;
        if op == b"ID" {
            // inline image: skip the binary data up to its closing EI
            while i + 2 < s.len() && !(s[i].is_ascii_whitespace() && &s[i + 1..i + 3] == b"EI" && s.get(i + 3).map_or(true, |c| delimiter(*c))) { i += 1; }
        }
    }
    Ok(())
}

/// The font must be able to show `text`: design tools embed only the characters used.
fn check_glyphs(doc: &Document, resources: Option<&Object>, font: &[u8], layer: &str, text: &str) -> Result<(), PdfError> {
    let font = resources.and_then(|r| dict(doc, r)).and_then(|r| entry(doc, r, b"Font")).and_then(|f| entry(doc, f, font));
    let name = |d: &Dictionary, k: &[u8]| d.get(k).ok().and_then(|v| v.as_name().ok()).map(|n| n.to_vec());
    let Some(font) = font.filter(|f| name(f, b"Encoding").as_deref() == Some(b"WinAnsiEncoding")) else {
        return invalid(format!("The text in layer \"{layer}\" uses a font that cannot be filled in. Use a Latin TrueType font and export again."));
    };
    let first = font.get(b"FirstChar").ok().and_then(|o| num(doc, o)).unwrap_or(0.0) as i64;
    let widths: Vec<f64> = font.get(b"Widths").ok().and_then(|o| doc.dereference(o).ok()).and_then(|(_, o)| o.as_array().ok())
        .map(|a| a.iter().filter_map(|v| num(doc, v)).collect()).unwrap_or_default();
    let missing: BTreeSet<char> = text.chars().filter(|c| {
        !(' '..='~').contains(c) || usize::try_from(*c as i64 - first).ok().and_then(|i| widths.get(i)).map_or(true, |w| *w <= 0.0)
    }).collect();
    if !missing.is_empty() {
        let list: Vec<String> = missing.iter().map(char::to_string).collect();
        return invalid(format!("The font in layer \"{layer}\" is missing these characters: {}. Type them into that layer and export the PDF again.", list.join(" ")));
    }
    Ok(())
}

fn pdf_literal(text: &str) -> String {
    format!("({}) Tj", text.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)"))
}

/// Returns `content` with the text of each named layer replaced. The new text starts where the
/// sample text started (so it stays left aligned) and takes its font, size and colour.
pub(crate) fn replace_text(doc: &Document, resources: Option<&Object>, content: &[u8], texts: &BTreeMap<String, String>)
    -> Result<Vec<u8>, PdfError> {
    if texts.is_empty() { return Ok(content.to_vec()); }
    let names: BTreeMap<Vec<u8>, String> = properties(doc, resources).into_iter().map(|(k, id)| (k, name_of(doc, id))).collect();
    let mut stack: Vec<Option<String>> = vec![];
    let (mut text_object, mut font): (u32, Option<&[u8]>) = (0, None);
    // layer -> (text object, byte ranges of its show operators)
    let mut found: BTreeMap<String, (u32, Vec<(usize, usize)>)> = BTreeMap::new();
    operators(content, |op, args, start, end| {
        let layer = stack.iter().rev().flatten().next();
        match op {
            b"BDC" | b"BMC" => {
                let key = match args { [b"/OC", key] => key.strip_prefix(b"/"), _ => None };
                stack.push(key.and_then(|k| names.get(k)).filter(|n| texts.contains_key(*n)).cloned());
                font = None;
            }
            b"EMC" => { stack.pop(); }
            b"BT" => text_object += 1,
            b"Tf" => font = args.first().and_then(|a| a.strip_prefix(b"/")),
            b"Tj" | b"TJ" | b"'" | b"\"" | b"Td" | b"TD" | b"T*" | b"Tm" => {
                let Some(layer) = layer else { return Ok(()) };
                let show = matches!(op, b"Tj" | b"TJ");
                let seen = found.get(layer);
                let one_line = !matches!(op, b"'" | b"\"") && seen.map_or(true, |(t, _)| show && *t == text_object || !show && *t != text_object);
                if !one_line { return invalid(format!("Layer \"{layer}\" must hold a single line of text.")); }
                if show {
                    if seen.is_none() {
                        check_glyphs(doc, resources, font.unwrap_or_default(), layer, &texts[layer])?;
                    }
                    found.entry(layer.clone()).or_insert((text_object, vec![])).1.push((start, end));
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    let mut edits: Vec<(usize, usize, String)> = vec![];
    for (layer, text) in texts {
        let Some((_, ranges)) = found.get(layer) else {
            return invalid(format!("The artwork has no live text in a layer called \"{layer}\" (it must not be converted to outlines)."));
        };
        edits.extend(ranges.iter().enumerate().map(|(i, r)| (r.0, r.1, pdf_literal(if i == 0 { text } else { "" }))));
    }
    edits.sort();
    let (mut out, mut at) = (Vec::with_capacity(content.len()), 0);
    for (start, end, new) in edits {
        out.extend_from_slice(&content[at..start]);
        out.extend_from_slice(new.as_bytes());
        at = end;
    }
    out.extend_from_slice(&content[at..]);
    Ok(out)
}

/// Returns `content` with nothing painted inside the `hidden` layers. Switching a layer off in
/// the catalog is not enough: older macOS viewers and some print paths draw it anyway. State
/// changes (colour, transform, clip, text position) stay, so visible artwork is unaffected.
// shortcut: layers marked inside a nested Form XObject (or on the XObject itself) are only
// flagged off, not removed; strip those too if a design tool ever writes them that way.
pub(crate) fn strip_hidden(doc: &Document, resources: Option<&Object>, content: &[u8], hidden: &BTreeSet<ObjectId>) -> Result<Vec<u8>, PdfError> {
    let off: BTreeSet<Vec<u8>> = properties(doc, resources).into_iter().filter(|(_, id)| hidden.contains(id)).map(|(k, _)| k).collect();
    if off.is_empty() { return Ok(content.to_vec()); }
    let mut marked: Vec<bool> = vec![];
    // text render mode, saved and restored by q/Q like the rest of the graphics state
    let (mut mode, mut saved): (&[u8], Vec<&[u8]>) = (b"0", vec![]);
    let mut image: Option<usize> = None;
    let (mut out, mut at) = (Vec::with_capacity(content.len()), 0);
    operators(content, |op, args, start, end| {
        let hide = marked.contains(&true);
        let new: Option<(usize, Vec<u8>)> = match op {
            b"BDC" | b"BMC" => {
                marked.push(matches!(args, [b"/OC", key] if key.strip_prefix(b"/").is_some_and(|k| off.contains(k))));
                None
            }
            b"EMC" => { marked.pop(); None }
            b"q" => { saved.push(mode); None }
            b"Q" => { mode = saved.pop().unwrap_or(mode); None }
            b"Tr" => { mode = args.first().copied().unwrap_or(mode); None }
            b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" if hide => Some((start, b"n".to_vec())),
            b"Do" | b"sh" if hide => Some((start, vec![])),
            b"BI" if hide => { image = Some(start); None }
            b"EI" => image.take().map(|from| (from, vec![])),
            // Invisible rather than removed, so later text on the same line does not move.
            b"Tj" | b"TJ" | b"'" | b"\"" if hide => {
                // modes 4-7 also clip; 7 keeps the clip without painting
                let invisible: &[u8] = if matches!(mode, b"4" | b"5" | b"6" | b"7") { b"7" } else { b"3" };
                Some((start, [invisible, b" Tr ", &content[start..end], b" ", mode, b" Tr"].concat()))
            }
            _ => None,
        };
        if let Some((from, new)) = new {
            out.extend_from_slice(&content[at..from]);
            out.extend_from_slice(&new);
            at = end;
        }
        Ok(())
    })?;
    out.extend_from_slice(&content[at..]);
    Ok(out)
}

/// The text each layer shows, by resource name, read with the PDF library's own content parser
/// (independent of the editor above). Used to verify a written file and to describe layers.
fn all_text(content: &[u8]) -> BTreeMap<Vec<u8>, String> {
    let Ok(content) = Content::decode(content) else { return BTreeMap::new() };
    let (mut stack, mut out): (Vec<Option<Vec<u8>>>, BTreeMap<Vec<u8>, String>) = (vec![], BTreeMap::new());
    for op in content.operations {
        match op.operator.as_str() {
            "BDC" | "BMC" => stack.push(match (op.operator.as_str(), op.operands.as_slice()) {
                ("BDC", [tag, key]) if tag.as_name().ok() == Some(b"OC") => key.as_name().ok().map(<[u8]>::to_vec),
                _ => None,
            }),
            "EMC" => { stack.pop(); }
            "Tj" | "TJ" => {
                let Some(key) = stack.iter().rev().flatten().next() else { continue };
                let items = op.operands.iter().flat_map(|o| match o { Object::Array(a) => a.clone(), other => vec![other.clone()] });
                for item in items { if let Ok(s) = item.as_str() { out.entry(key.clone()).or_default().push_str(&String::from_utf8_lossy(s)); } }
            }
            _ => {}
        }
    }
    out
}

pub(crate) fn shown_text(content: &[u8], key: &[u8]) -> String { all_text(content).remove(key).unwrap_or_default() }

/// Resource name of the layer called `name`.
pub(crate) fn key_of(doc: &Document, resources: Option<&Object>, name: &str) -> Vec<Vec<u8>> {
    properties(doc, resources).into_iter().filter(|(_, id)| name_of(doc, *id) == name).map(|(k, _)| k).collect()
}
