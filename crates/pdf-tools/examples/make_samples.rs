//! Writes sample label PDFs of different sizes:
//!   cargo run -p pdf-tools --example make_samples -- samples
use pdf_tools::testutil::{make_label_pdf, SampleSpec};

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "samples".into());
    std::fs::create_dir_all(&dir).unwrap();
    let specs = [
        ("Product A", 60.0, 40.0, (0.95, 0.55, 0.45)),
        ("Product B", 80.0, 50.0, (0.55, 0.80, 0.55)),
        ("Product C", 40.0, 30.0, (0.55, 0.65, 0.95)),
        ("Product D", 100.0, 70.0, (0.95, 0.85, 0.45)),
    ];
    for (name, w, h, c) in specs {
        let mut s = SampleSpec::new(name, w, h, c);
        s.marker = true;
        let mut doc = make_label_pdf(&s);
        let file = format!("{dir}/{}-{}x{}mm.pdf", name.replace(' ', "-").to_lowercase(), w, h);
        doc.save(&file).unwrap();
        println!("{file}");
    }
    // A label stored with /Rotate 90, to exercise rotation handling in the app.
    let mut r = SampleSpec::new("Rotated E", 70.0, 35.0, (0.80, 0.60, 0.90));
    r.rotate = 90;
    r.marker = true;
    let file = format!("{dir}/rotated-e-35x70mm.pdf");
    make_label_pdf(&r).save(&file).unwrap();
    println!("{file}");
}
