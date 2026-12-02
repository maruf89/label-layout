//! Headless front end to the same pipeline the desktop app uses.
//!
//!   labelctl inspect a.pdf b.pdf
//!   labelctl pack out.pdf a.pdf:30 b.pdf:15 [--paper A4] [--landscape] [--margin 5]
//!            [--gap 2] [--effort fast|balanced|thorough] [--no-rotate]
//!            [--marks none|separators|crop|full] [--bleed MM] [--summary]
//!            [--layer NAME] [--set LAYER=TEXT]...   (layered artwork; applies to every file)

use app_core::{export, inspect, ExportRequest, LabelInput};
use layout_core::{paper_preset, CutMode, Effort, LabelSpec, Margins, Settings};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("inspect") => {
            for r in inspect(&args[1..]) {
                match (r.info, r.error) {
                    (Some(i), _) => println!("{:<28} {:>7.2} x {:<7.2} mm  ({} page(s), via {}){}", r.name, i.width_mm, i.height_mm, i.page_count, i.box_source,
                        if i.warnings.is_empty() { String::new() } else { format!("  ! {}", i.warnings.join(" ")) }),
                    (_, Some(e)) => println!("{:<28} ERROR {e}", r.name),
                    _ => {}
                }
            }
        }
        Some("pack") => {
            if let Err(e) = pack(&args[1..]) { eprintln!("error: {e}"); std::process::exit(1); }
        }
        _ => {
            eprintln!("usage:\n  labelctl inspect FILE...\n  labelctl pack OUT.pdf FILE[:QTY]... [--paper A4] [--landscape] [--margin MM] [--gap MM] [--effort fast|balanced|thorough] [--no-rotate] [--marks none|separators|crop|full] [--bleed MM] [--summary] [--layer NAME] [--set LAYER=TEXT]...");
            std::process::exit(2);
        }
    }
}

fn pack(args: &[String]) -> Result<(), String> {
    let out = args.first().ok_or("missing output path")?.clone();
    let mut s = Settings::default();
    let (mut paper, mut landscape) = ("A4".to_string(), false);
    let mut files: Vec<(String, u32)> = vec![];
    let mut summary = false;
    let (mut layer, mut texts) = (None, std::collections::BTreeMap::new());
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        let mut val = |name: &str| it.next().cloned().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--paper" => paper = val("--paper")?,
            "--landscape" => landscape = true,
            "--margin" => s.sheet.margins = Margins::uniform(val("--margin")?.parse().map_err(|_| "bad margin")?),
            "--gap" => { let g: f64 = val("--gap")?.parse().map_err(|_| "bad gap")?; s.spacing_x = g; s.spacing_y = g; }
            "--effort" => s.effort = match val("--effort")?.as_str() { "fast" => Effort::Fast, "thorough" => Effort::Thorough, _ => Effort::Balanced },
            "--no-rotate" => s.allow_rotation = false,
            "--bleed" => s.bleed = val("--bleed")?.parse().map_err(|_| "bad bleed")?,
            "--marks" => s.cut.mode = match val("--marks")?.as_str() {
                "separators" => CutMode::Separators, "crop" => CutMode::CropMarks, "full" => CutMode::FullLines, "none" => CutMode::None,
                _ => return Err("--marks must be none, separators, crop or full".into()),
            },
            "--summary" => summary = true,
            "--layer" => layer = Some(val("--layer")?),
            "--set" => {
                let v = val("--set")?;
                let (k, t) = v.split_once('=').ok_or("--set needs LAYER=TEXT")?;
                texts.insert(k.to_string(), t.to_string());
            }
            f => {
                let (path, qty) = match f.rsplit_once(':') { Some((p, q)) if q.parse::<u32>().is_ok() => (p, q.parse().unwrap()), _ => (f, 1) };
                files.push((path.to_string(), qty));
            }
        }
    }
    let (w, h) = paper_preset(&paper).ok_or(format!("unknown paper '{paper}'"))?;
    (s.sheet.width, s.sheet.height) = if landscape { (h, w) } else { (w, h) };

    let infos = inspect(&files.iter().map(|f| f.0.clone()).collect::<Vec<_>>());
    let mut labels = vec![];
    for (i, (r, (_, qty))) in infos.iter().zip(&files).enumerate() {
        let info = r.info.as_ref().ok_or_else(|| format!("{}: {}", r.name, r.error.clone().unwrap_or_default()))?;
        for w in &info.warnings { eprintln!("warning: {}: {w}", r.name); }
        labels.push(LabelInput {
            spec: LabelSpec { id: i as u32, width: info.width_mm, height: info.height_mm, quantity: *qty, can_rotate: true, required: true, max_extra: 0, whitespace: Margins::default() },
            path: Some(r.path.clone()),
            name: Some(r.name.clone()),
            layer: layer.clone(),
            texts: texts.clone(),
            variable_layers: texts.keys().cloned().collect(), // a layer given text is a variable
        });
    }

    let t = std::time::Instant::now();
    let layout = app_core::optimize(&labels, &s)?;
    println!("strategy: {} ({:.0} ms)", layout.strategy, t.elapsed().as_secs_f64() * 1000.0);
    for c in &layout.candidates {
        println!("  {} {:<46} pages={} rotations={} cut-friendly={}", if c.chosen { "*" } else { " " }, c.name, c.pages, c.rotations, c.guillotine);
    }
    for w in &layout.warnings { println!("warning: {w}"); }
    println!("pages: {}   placed {}/{}   overall utilisation {:.1}%", layout.pages, layout.stats.placed_required, layout.stats.total_required, layout.stats.overall_utilization);
    for p in &layout.stats.per_page {
        let counts: Vec<String> = p.counts.iter().map(|c| format!("{}×{}", infos[c.label_id as usize].name, c.required + c.extra)).collect();
        println!("  page {}: {:.1}% used  [{}]", p.page + 1, p.utilization, counts.join(", "));
    }
    let report = export(&ExportRequest { labels, settings: s, pages: layout.pages, placements: layout.placements, output_path: out, include_summary: summary })?;
    println!("\nwrote {} ({} bytes)", report.path, report.bytes);
    for c in report.checks { println!("  ✓ {c}"); }
    Ok(())
}
