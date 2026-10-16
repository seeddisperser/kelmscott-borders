//! `kelm` — render borders to SVG from the command line.
//!
//!   kelm render [--width W] [--height H] [--margin M | --margins T,R,B,L]
//!               [--seed S] [--debug] [--out FILE]
//!   kelm sweep  [--out DIR] [--seed S]      # contact sheet across sizes

use kelm_core::geom::Margins;
use kelm_core::{render_svg, BorderSpec};
use std::fs;
use std::path::Path;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn spec_from_args(args: &[String]) -> BorderSpec {
    let mut spec = BorderSpec::default();
    if let Some(w) = arg(args, "--width") {
        spec.width = w.parse().expect("--width");
    }
    if let Some(h) = arg(args, "--height") {
        spec.height = h.parse().expect("--height");
    }
    if let Some(m) = arg(args, "--margin") {
        spec.margins = Margins::book(m.parse().expect("--margin"));
    }
    if let Some(m) = arg(args, "--margins") {
        let v: Vec<f64> = m.split(',').map(|x| x.trim().parse().expect("--margins")).collect();
        assert_eq!(v.len(), 4, "--margins wants T,R,B,L");
        spec.margins = Margins { top: v[0], right: v[1], bottom: v[2], left: v[3] };
    }
    if let Some(s) = arg(args, "--seed") {
        spec.seed = s.parse().expect("--seed");
    }
    if let Some(name) = arg(args, "--species") {
        spec.species = kelm_core::plant::species::Species::by_name(&name)
            .unwrap_or_else(|| panic!("unknown species {name}; try {:?}", kelm_core::plant::species::Species::NAMES));
    }
    if let Some(path) = arg(args, "--species-file") {
        let text = fs::read_to_string(&path).expect("read species file");
        spec.species = serde_json::from_str(&text).expect("parse species json");
    }
    spec.debug = flag(args, "--debug");
    spec
}

/// Write a species as JSON, as a starting point for hand or model-made
/// glyph libraries.
fn species_dump(args: &[String]) {
    let spec = spec_from_args(args);
    let json = serde_json::to_string_pretty(&spec.species).unwrap();
    match arg(args, "--out") {
        Some(path) => {
            fs::write(&path, json).expect("write species");
            eprintln!("wrote {path}");
        }
        None => println!("{json}"),
    }
}

fn render(args: &[String]) {
    let spec = spec_from_args(args);
    let svg = render_svg(&spec);
    match arg(args, "--out") {
        Some(path) => {
            fs::write(&path, svg).expect("write svg");
            eprintln!("wrote {path}");
        }
        None => println!("{svg}"),
    }
}

fn sweep(args: &[String]) {
    let out = arg(args, "--out").unwrap_or_else(|| "out/sweep".to_string());
    let seed: u64 = arg(args, "--seed").map(|s| s.parse().expect("--seed")).unwrap_or(1);
    let debug = flag(args, "--debug");
    fs::create_dir_all(&out).expect("mkdir");

    let cases: Vec<(&str, f64, f64, Margins)> = vec![
        ("phone", 390.0, 844.0, Margins::book(28.0)),
        ("tablet", 768.0, 1024.0, Margins::book(56.0)),
        ("laptop", 1440.0, 900.0, Margins::book(72.0)),
        ("desktop", 2560.0, 1440.0, Margins::book(110.0)),
        ("square", 700.0, 700.0, Margins::uniform(60.0)),
        ("banner", 1400.0, 320.0, Margins::book(40.0)),
        ("tall", 500.0, 1600.0, Margins::book(60.0)),
        ("uneven", 1000.0, 700.0, Margins { top: 40.0, right: 120.0, bottom: 90.0, left: 60.0 }),
        ("thin", 900.0, 600.0, Margins::uniform(18.0)),
    ];

    let mut html = String::from(
        "<!doctype html><meta charset=utf-8><title>kelm sweep</title>\
         <style>body{background:#333;color:#ddd;font:14px/1.4 system-ui;margin:24px}\
         figure{display:inline-block;margin:0 24px 24px 0;vertical-align:top}\
         img{max-width:600px;max-height:600px;display:block;box-shadow:0 8px 30px #0008}</style>\n",
    );
    for (name, w, h, m) in cases {
        let base = spec_from_args(args);
        let spec = BorderSpec { width: w, height: h, margins: m, seed, debug, ..base };
        let svg = render_svg(&spec);
        let file = format!("{name}.svg");
        fs::write(Path::new(&out).join(&file), &svg).expect("write svg");
        html.push_str(&format!(
            "<figure><img src=\"{file}\"><figcaption>{name} {w}×{h}</figcaption></figure>\n"
        ));
    }
    fs::write(Path::new(&out).join("index.html"), html).expect("write index");
    eprintln!("wrote {out}/index.html");
}

/// Contact sheet of the leaf bank at large size, for judging the leaf shape.
fn leaf_sheet(args: &[String]) {
    use kelm_core::plant::leaf::LeafModel;
    use kelm_core::rng::Rng;
    use kelm_core::svg::path_data;
    use kurbo::{Point, Vec2};
    let spec = spec_from_args(args);
    let out = arg(args, "--out").unwrap_or_else(|| "out/leaves.svg".to_string());
    let n = 8;
    let size = 150.0;
    let cell = 210.0;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" width=\"{}\" height=\"{}\">",
        n as f64 * cell, size * 1.7, n as f64 * cell, size * 1.7
    );
    svg.push_str(&format!("<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>", spec.style.ink));
    for i in 0..n {
        use kelm_core::plant::leaf::{compound_glyph, Fold};
        use kelm_core::plant::species::LeafForm;
        let mut rng = Rng::keyed(spec.seed, &[0x6261_6e6b, i as u64]);
        let model: LeafModel = spec.species.leaf.jittered(&mut rng, spec.species.leaf_shape_jitter);
        let fold = rng
            .chance(spec.species.fold_chance)
            .then(|| Fold { height: rng.range(0.55, 0.78), angle: rng.jitter(0.45) });
        let unit = match spec.species.leaf_form {
            LeafForm::Simple => model.glyph(0.01, fold),
            LeafForm::Compound { leaflets, spread_deg } => compound_glyph(&model, leaflets, spread_deg, 0.01, &mut rng),
        };
        let g = unit.placed(Point::new(cell * (i as f64 + 0.5), size * 1.25), Vec2::new(0.0, -1.0), size, false, 0.0);
        svg.push_str(&format!(
            "<path d=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"3\" paint-order=\"stroke\"/>",
            path_data(&g.outline), spec.style.paper, spec.style.ink
        ));
        for v in &g.veins {
            svg.push_str(&format!("<path d=\"{}\" fill=\"{}\"/>", path_data(v), spec.style.ink));
        }
        if !g.lines.elements().is_empty() {
            svg.push_str(&format!(
                "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"round\"/>",
                path_data(&g.lines), spec.style.ink, g.line_width
            ));
        }
        if let Some(u) = &g.underside {
            svg.push_str(&format!(
                "<path d=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"3\" paint-order=\"stroke\"/>",
                path_data(&u.fill), spec.style.paper, spec.style.ink
            ));
            svg.push_str(&format!("<path d=\"{}\" fill=\"{}\"/>", path_data(&u.rib), spec.style.ink));
        }
        if flag(args, "--raw") {
            let base = Point::new(cell * (i as f64 + 0.5), size * 1.25);
            let raw: Vec<String> = model
                .raw_outline(360)
                .iter()
                .map(|p| format!("{:.1},{:.1}", base.x + p.x * size, base.y - p.y * size))
                .collect();
            svg.push_str(&format!(
                "<polyline points=\"{}\" fill=\"none\" stroke=\"#e33\" stroke-width=\"1\"/>",
                raw.join(" ")
            ));
        }
    }
    svg.push_str("</svg>");
    fs::write(&out, svg).expect("write leaf sheet");
    eprintln!("wrote {out}");
}

/// Time each generation phase over several runs.
fn profile(args: &[String]) {
    let spec = spec_from_args(args);
    let runs = 10;
    let mut acc = kelm_core::Timings::default();
    let mut svg_ms = 0.0;
    let mut bytes = 0;
    for _ in 0..runs {
        let (scene, t) = kelm_core::generate_timed(&spec);
        let t0 = std::time::Instant::now();
        let svg = kelm_core::svg::to_svg(&scene, &spec.style);
        svg_ms += t0.elapsed().as_secs_f64() * 1000.0;
        bytes = svg.len();
        acc.stem += t.stem;
        acc.scrolls += t.scrolls;
        acc.branches += t.branches;
        acc.stem_leaves += t.stem_leaves;
        acc.gaps += t.gaps;
        acc.total += t.total;
    }
    let n = runs as f64;
    println!("{}x{} margin {:?}, mean of {runs} runs", spec.width, spec.height, spec.margins.mean());
    println!("  stem         {:7.2} ms", acc.stem / n);
    println!("  scrolls      {:7.2} ms", acc.scrolls / n);
    println!("  branches     {:7.2} ms", acc.branches / n);
    println!("  stem leaves  {:7.2} ms", acc.stem_leaves / n);
    println!("  gap fill     {:7.2} ms", acc.gaps / n);
    println!("  generate     {:7.2} ms", acc.total / n);
    println!("  svg          {:7.2} ms  ({bytes} bytes)", svg_ms / n);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("render") => render(&args[1..]),
        Some("sweep") => sweep(&args[1..]),
        Some("leaves") => leaf_sheet(&args[1..]),
        Some("profile") => profile(&args[1..]),
        Some("species") => species_dump(&args[1..]),
        _ => {
            eprintln!("usage: kelm render [--width W --height H --margin M --seed S --species NAME|--species-file F --debug --out FILE]");
            eprintln!("       kelm species [--species NAME --out FILE]   # dump species json");
            eprintln!("       kelm sweep  [--out DIR --seed S --debug]");
            eprintln!("       kelm leaves [--out FILE --seed S --raw]");
            eprintln!("       kelm profile [--width W --height H --margin M]");
            std::process::exit(2);
        }
    }
}
