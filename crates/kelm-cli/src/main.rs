//! `kelm` — render borders to SVG from the command line.
//!
//!   kelm render [--width W] [--height H] [--margin M | --margins T,R,B,L]
//!               [--seed S] [--debug] [--out FILE]
//!   kelm sweep  [--out DIR] [--seed S]      # contact sheet across sizes

use kelm_core::geom::Margins;
use kelm_core::{render_svg, BorderSpec};
use std::fs;
use std::path::Path;

mod trace;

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
    if let Some(t) = arg(args, "--tier") {
        spec.tier = match t.as_str() {
            "auto" => kelm_core::Tier::Auto,
            "rules" => kelm_core::Tier::Rules,
            "wave" => kelm_core::Tier::Wave,
            "scroll" => kelm_core::Tier::Scroll,
            other => panic!("unknown tier {other}; try auto, rules, wave or scroll"),
        };
    }
    if let Some(m) = arg(args, "--mode") {
        spec.tier = match m.as_str() {
            "auto" => kelm_core::Tier::Auto,
            "large" => kelm_core::Tier::Scroll,
            "small" => kelm_core::Tier::Wave,
            other => panic!("unknown mode {other}; try auto, large or small"),
        };
    }
    // --style key=value,key=value overrides any Style field.
    if let Some(kv) = arg(args, "--style") {
        let mut v = serde_json::to_value(&spec.style).unwrap();
        for pair in kv.split(',').filter(|p| !p.is_empty()) {
            let (k, val) = pair.split_once('=').expect("--style key=value");
            let parsed: serde_json::Value = serde_json::from_str(val).unwrap_or_else(|_| serde_json::Value::String(val.to_string()));
            assert!(v.get(k).is_some(), "unknown style field {k}");
            v[k] = parsed;
        }
        spec.style = serde_json::from_value(v).expect("style overrides");
    }
    spec.debug = flag(args, "--debug");
    spec.style.animate = flag(args, "--animate");
    spec
}

/// `kelm panel`: a filled rectangle, where a woodcut would sit.
fn panel(args: &[String]) {
    let base = spec_from_args(args);
    let mut spec = kelm_core::panel::PanelSpec {
        width: base.width,
        height: base.height,
        seed: base.seed,
        style: base.style,
        species: base.species,
        debug: base.debug,
        ..Default::default()
    };
    if let Some(u) = arg(args, "--unit") {
        spec.unit = u.parse().expect("--unit");
    }
    if let Some(n) = arg(args, "--max-scrolls") {
        spec.max_scrolls = n.parse().expect("--max-scrolls");
    }
    if let Some(d) = arg(args, "--density") {
        spec.density = d.parse().expect("--density");
    }
    let scene = kelm_core::panel::generate(&spec);
    if flag(args, "--stats") {
        eprintln!("{}", serde_json::to_string(&scene.stats).unwrap());
    }
    let svg = kelm_core::svg::to_svg(&scene, &spec.style);
    match arg(args, "--out") {
        Some(path) => {
            fs::write(&path, svg).expect("write svg");
            eprintln!("wrote {path}");
        }
        None => println!("{svg}"),
    }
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
    let scene = kelm_core::generate(&spec);
    if flag(args, "--stats") {
        eprintln!("{}", serde_json::to_string(&scene.stats).unwrap());
    }
    let svg = kelm_core::svg::to_svg(&scene, &spec.style);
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
    use kurbo::{Point, Vec2};
    let spec = spec_from_args(args);
    let out = arg(args, "--out").unwrap_or_else(|| "out/leaves.svg".to_string());
    // Traced or authored leaves when the species uses them, else the bank.
    let authored: Vec<_> = if spec.species.glyph_mix > 0.0 {
        spec.species.leaf_glyphs.iter().filter_map(|g| g.leaf_glyph().ok()).collect()
    } else {
        Vec::new()
    };
    let n = if authored.is_empty() { 12 } else { authored.len() };
    let size = 150.0;
    let cell = 210.0;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" width=\"{}\" height=\"{}\">",
        n as f64 * cell, size * 1.7, n as f64 * cell, size * 1.7
    );
    svg.push_str(&format!("<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>", spec.style.ink));
    for i in 0..n {
        let unit = match authored.get(i) {
            Some(g) => g.clone(),
            None => kelm_core::place::bank_leaf(spec.seed, &spec.species, i).0,
        };
        let g = unit.placed(Point::new(cell * (i as f64 + 0.5), size * 1.25), Vec2::new(0.0, -1.0), size, false, 0.0);
        glyph_svg(&mut svg, &g, &spec.style);
        if flag(args, "--raw") && authored.is_empty() {
            let base = Point::new(cell * (i as f64 + 0.5), size * 1.25);
            let mut rng = Rng::keyed(spec.seed, &[0x6261_6e6b, i as u64]);
            let model: LeafModel = spec.species.leaf.jittered(&mut rng, spec.species.leaf_shape_jitter);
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

/// A placed leaf or authored glyph as SVG: paper with an ink halo, ink vein
/// cuts, ink detail lines, hatched undersides.
fn glyph_svg(svg: &mut String, g: &kelm_core::plant::leaf::LeafGlyph, style: &kelm_core::style::Style) {
    use kelm_core::svg::path_data;
    svg.push_str(&format!(
        "<path d=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"3\" paint-order=\"stroke\"/>",
        path_data(&g.outline), style.paper, style.ink
    ));
    for v in &g.veins {
        svg.push_str(&format!("<path d=\"{}\" fill=\"{}\"/>", path_data(v), style.ink));
    }
    if !g.lines.elements().is_empty() {
        svg.push_str(&format!(
            "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"round\"/>",
            path_data(&g.lines), style.ink, g.line_width
        ));
    }
    for u in &g.underside {
        svg.push_str(&format!(
            "<path d=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2.4\" paint-order=\"stroke\"/>",
            path_data(&u.fill), style.paper, style.ink
        ));
        svg.push_str(&format!("<path d=\"{}\" fill=\"{}\"/>", path_data(&u.hatch), style.ink));
    }
}

/// Sprite sheet of every traced leaf and flower in the asset libraries, each
/// upright (base down) and scaled to fill its cell, with a JSON manifest of
/// cell rectangles beside the SVG.
fn sprite_sheet(args: &[String]) {
    use kelm_core::plant::species::{acanthus_library, kelmscott_vine_leaves};
    use kurbo::{Affine, Vec2};
    let spec = spec_from_args(args);
    let out = arg(args, "--out").unwrap_or_else(|| "out/sprites.svg".to_string());
    let cols: usize = arg(args, "--cols").map(|c| c.parse().expect("--cols")).unwrap_or(7);
    let (acanthus_leaves, acanthus_flowers) = acanthus_library();
    use kelm_core::plant::glyph::GlyphData;
    let groups: Vec<(String, Vec<GlyphData>)> = if let Some(path) = arg(args, "--assets") {
        // Review one asset file: {leaves:[..], flowers:[..]}.
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).expect("read assets")).expect("parse assets");
        ["leaves", "flowers"]
            .iter()
            .filter_map(|k| v.get(*k).map(|g| (k.to_string(), serde_json::from_value(g.clone()).expect("glyphs"))))
            .collect()
    } else {
        vec![
            ("vine leaves".into(), kelmscott_vine_leaves()),
            ("acanthus leaves".into(), acanthus_leaves),
            ("acanthus flowers".into(), acanthus_flowers),
            ("acanthus frame fronds".into(), kelm_core::plant::species::frame_leaves()),
            ("rose leaves".into(), kelm_core::plant::species::rose_library().0),
            ("roses".into(), kelm_core::plant::species::rose_library().1),
        ]
    };
    let (cell, pad, label, heading) = (200.0, 18.0, 26.0, 44.0);
    let width = cols as f64 * cell;
    let mut body = String::new();
    let mut frames = Vec::new();
    let mut y = 0.0;
    for (group, glyphs) in &groups {
        body.push_str(&format!(
            "<text x=\"{pad}\" y=\"{}\" font-size=\"20\" letter-spacing=\"2\">{}</text>",
            y + 30.0,
            group.to_uppercase()
        ));
        y += heading;
        for (i, data) in glyphs.iter().enumerate() {
            let g = match data.leaf_glyph() {
                Ok(g) => g,
                Err(e) => {
                    eprintln!("skipping {}: {e}", data.name);
                    continue;
                }
            };
            let (cx, cy) = ((i % cols) as f64 * cell, y + (i / cols) as f64 * (cell + label));
            // The unit frame is y-up; flip into SVG and fit the bounding box.
            let b = g.bbox;
            let s = (cell - 2.0 * pad) / b.width().max(b.height());
            let a = Affine::translate(Vec2::new(cx + cell / 2.0, cy + cell / 2.0))
                * Affine::scale_non_uniform(s, -s)
                * Affine::translate(-b.center().to_vec2());
            glyph_svg(&mut body, &g.transformed(a), &spec.style);
            body.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" font-size=\"13\" text-anchor=\"middle\">{}</text>",
                cx + cell / 2.0,
                cy + cell + 14.0,
                data.name
            ));
            frames.push(format!(
                "{{\"name\":\"{}\",\"group\":\"{group}\",\"kind\":\"{}\",\"x\":{cx},\"y\":{cy},\"w\":{cell},\"h\":{cell}}}",
                data.name, data.kind
            ));
        }
        y += glyphs.len().div_ceil(cols) as f64 * (cell + label) + pad;
    }
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {y}\" width=\"{width}\" height=\"{y}\">\
         <rect width=\"100%\" height=\"100%\" fill=\"{ink}\"/>\
         <g fill=\"{paper}\" font-family=\"ui-monospace,monospace\">{body}</g></svg>",
        ink = spec.style.ink,
        paper = spec.style.paper,
    );
    if let Some(dir) = Path::new(&out).parent() {
        fs::create_dir_all(dir).expect("create out dir");
    }
    fs::write(&out, svg).expect("write sprite sheet");
    let manifest = Path::new(&out).with_extension("json");
    fs::write(&manifest, format!("{{\"width\":{width},\"height\":{y},\"frames\":[\n{}\n]}}\n", frames.join(",\n")))
        .expect("write manifest");
    eprintln!("wrote {out} and {} ({} sprites)", manifest.display(), frames.len());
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
        acc.vines += t.vines;
        acc.total += t.total;
    }
    let n = runs as f64;
    println!("{}x{} margin {:?}, mean of {runs} runs", spec.width, spec.height, spec.margins.mean());
    println!("  stem         {:7.2} ms", acc.stem / n);
    println!("  scrolls      {:7.2} ms", acc.scrolls / n);
    println!("  branches     {:7.2} ms", acc.branches / n);
    println!("  stem leaves  {:7.2} ms", acc.stem_leaves / n);
    println!("  gap fill     {:7.2} ms", acc.gaps / n);
    println!("  vines        {:7.2} ms", acc.vines / n);
    println!("  generate     {:7.2} ms", acc.total / n);
    println!("  svg          {:7.2} ms  ({bytes} bytes)", svg_ms / n);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("render") => render(&args[1..]),
        Some("panel") => panel(&args[1..]),
        Some("sweep") => sweep(&args[1..]),
        Some("leaves") => leaf_sheet(&args[1..]),
        Some("sprites") => sprite_sheet(&args[1..]),
        Some("profile") => profile(&args[1..]),
        Some("species") => species_dump(&args[1..]),
        Some("trace") => trace::run(&args[1..], |n| arg(&args[1..], n)),
        _ => {
            eprintln!("usage: kelm render [--width W --height H --margin M --seed S --species NAME|--species-file F --tier auto|rules|wave|scroll --debug --animate --out FILE]");
            eprintln!("       kelm panel  [--width W --height H --unit U --seed S --species NAME --max-scrolls N --density D --out FILE]   # filled rectangle");
            eprintln!("       kelm species [--species NAME --out FILE]   # dump species json");
            eprintln!("       kelm sweep  [--out DIR --seed S --debug]");
            eprintln!("       kelm leaves [--out FILE --seed S --raw]");
            eprintln!("       kelm sprites [--out FILE --cols N]   # every traced leaf and flower");
            eprintln!("       kelm profile [--width W --height H --margin M]");
            eprintln!("       kelm trace --in scan.pgm [--open R --scale S --min-area F] --out traced.json [--svg overlay.svg]");
            std::process::exit(2);
        }
    }
}
