//! Layered artwork: one source PDF can hold every product as a layer (optional content
//! group). Layer names are the contract with the designer: `visible` is always shown, the
//! chosen product layer is shown, text layers get new text, and everything else is hidden.

use crate::geometry::num;
use crate::PdfError;
use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::{BTreeMap, BTreeSet};

const ALWAYS_ON: &str = "visible";
const BATCH_LAYERS: [&str; 2] = ["batch-date", "batch-ref"];

fn invalid<T>(m: String) -> Result<T, PdfError> { Err(PdfError::Invalid(m)) }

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

/// The layers to switch off: the file's own choice, or (with a product layer selected)
/// everything except `visible`, that product and the text layers.
pub(crate) fn hidden_for(doc: &Document, resources: Option<&Object>, selected: Option<&str>, texts: &BTreeMap<String, String>)
    -> Result<BTreeSet<ObjectId>, PdfError> {
    let (all, default_hidden) = layers(doc);
    let Some(selected) = selected else { return Ok(default_hidden) };
    let used: BTreeSet<String> = properties(doc, resources).iter().map(|(_, id)| name_of(doc, *id)).collect();
    for want in [selected, ALWAYS_ON] {
        if !used.contains(want) {
            let have: Vec<&str> = used.iter().map(String::as_str).filter(|n| !n.is_empty()).collect();
            return invalid(format!("The artwork has no layer called \"{want}\". Its layers are: {}.", have.join(", ")));
        }
    }
    Ok(all.into_iter().filter(|id| {
        let n = name_of(doc, *id);
        !(n == selected || n == ALWAYS_ON || BATCH_LAYERS.contains(&n.as_str()) || texts.contains_key(&n))
    }).collect())
}

/// Batch layers present in the artwork that were given no text, so their sample text prints.
pub(crate) fn unfilled(doc: &Document, resources: Option<&Object>, texts: &BTreeMap<String, String>) -> Vec<String> {
    let used: BTreeSet<String> = properties(doc, resources).iter().map(|(_, id)| name_of(doc, *id)).collect();
    BATCH_LAYERS.iter().filter(|n| used.contains(**n) && !texts.contains_key(**n)).map(|n| n.to_string()).collect()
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

/// What a layer actually shows, read back with the PDF library's own content parser
/// (independent of the editor above). Used to verify a written file.
pub(crate) fn shown_text(content: &[u8], key: &[u8]) -> String {
    let Ok(content) = Content::decode(content) else { return String::new() };
    let (mut stack, mut out) = (vec![], String::new());
    for op in content.operations {
        match op.operator.as_str() {
            "BDC" | "BMC" => stack.push(op.operands.get(1).and_then(|o| o.as_name().ok()) == Some(key)),
            "EMC" => { stack.pop(); }
            "Tj" | "TJ" if stack.contains(&true) => {
                let items = op.operands.iter().flat_map(|o| match o { Object::Array(a) => a.clone(), other => vec![other.clone()] });
                for item in items { if let Ok(s) = item.as_str() { out.push_str(&String::from_utf8_lossy(s)); } }
            }
            _ => {}
        }
    }
    out
}

/// Resource name of the layer called `name`.
pub(crate) fn key_of(doc: &Document, resources: Option<&Object>, name: &str) -> Vec<Vec<u8>> {
    properties(doc, resources).into_iter().filter(|(_, id)| name_of(doc, *id) == name).map(|(k, _)| k).collect()
}
