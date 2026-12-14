//! Scene → SVG string. Numbers are written with one decimal to keep the
//! document small; at CSS pixel scale that is well below visible error.

use crate::scene::{Anim, Layer, Paint, Scene};
use crate::style::Style;
use kurbo::{BezPath, PathEl, Point, Rect};
use std::fmt::Write;

/// Fixed-point with one decimal, trailing ".0" dropped. Hand-rolled because
/// `format!` on a million numbers is the slowest part of serialisation.
fn num(out: &mut String, x: f64) {
    if !x.is_finite() {
        out.push('0');
        return;
    }
    let tenths = (x * 10.0).round() as i64;
    if tenths == 0 {
        out.push('0');
        return;
    }
    let neg = tenths < 0;
    let mut v = tenths.unsigned_abs();
    let frac = (v % 10) as u8;
    v /= 10;
    let mut buf = [0u8; 24];
    let mut i = buf.len();
    if v == 0 {
        i -= 1;
        buf[i] = b'0';
    }
    while v > 0 {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    if neg {
        out.push('-');
    }
    out.push_str(std::str::from_utf8(&buf[i..]).unwrap());
    if frac != 0 {
        out.push('.');
        out.push((b'0' + frac) as char);
    }
}

fn pt(out: &mut String, x: f64, y: f64) {
    num(out, x);
    out.push(' ');
    num(out, y);
}

/// Write an integer count of tenths as a decimal, preceded by a space
/// unless it follows a command letter or carries its own minus sign.
fn tenths(out: &mut String, v: i64, after_cmd: bool) {
    if !after_cmd && v >= 0 {
        out.push(' ');
    }
    if v < 0 {
        out.push('-');
    }
    let a = v.unsigned_abs();
    let _ = write!(out, "{}", a / 10);
    if a % 10 != 0 {
        out.push('.');
        out.push((b'0' + (a % 10) as u8) as char);
    }
}

/// Compact SVG path data for a `BezPath`: coordinates rounded to tenths,
/// relative after the first move, repeated commands left implicit.
/// Deltas are taken between rounded points, so rounding never drifts.
pub fn path_data(path: &BezPath) -> String {
    let mut d = String::with_capacity(path.elements().len() * 12);
    let t = |p: Point| ((p.x * 10.0).round() as i64, (p.y * 10.0).round() as i64);
    let mut cur = (0i64, 0i64);
    let mut start = cur;
    // The last command written; pairs after a relative 'm' are implicit 'l'.
    let mut last = ' ';
    for el in path.elements() {
        let (c, pts): (char, Vec<(i64, i64)>) = match *el {
            PathEl::MoveTo(p) => ('m', vec![t(p)]),
            PathEl::LineTo(p) => ('l', vec![t(p)]),
            PathEl::QuadTo(a, p) => ('q', vec![t(a), t(p)]),
            PathEl::CurveTo(a, b, p) => ('c', vec![t(a), t(b), t(p)]),
            PathEl::ClosePath => {
                d.push('z');
                last = 'z';
                cur = start;
                continue;
            }
        };
        let absolute = last == ' ';
        let origin = if absolute { (0, 0) } else { cur };
        let implied = !absolute && (last == c && c != 'm' || last == 'm' && c == 'l');
        if !implied {
            d.push(if absolute { 'M' } else { c });
        }
        for (i, q) in pts.iter().enumerate() {
            tenths(&mut d, q.0 - origin.0, i == 0 && !implied);
            tenths(&mut d, q.1 - origin.1, false);
        }
        let end = *pts.last().unwrap();
        cur = end;
        if c == 'm' {
            start = end;
        }
        // After the absolute 'M' an implicit pair would be absolute too.
        last = if absolute { 'M' } else { c };
    }
    d
}

fn rect_data(out: &mut String, r: &Rect) {
    out.push('M');
    pt(out, r.x0, r.y0);
    out.push('H');
    num(out, r.x1);
    out.push('V');
    num(out, r.y1);
    out.push('H');
    num(out, r.x0);
    out.push('Z');
}

fn color<'a>(paint: Paint, style: &'a Style) -> &'a str {
    match paint {
        Paint::Ink => &style.ink,
        Paint::Paper => &style.paper,
    }
}

/// Growth animation, as CSS inside the SVG so it plays wherever the SVG is
/// shown. Every animated item carries `--a` (start) and `--d` (duration) as
/// fractions of `--kelm-dur`.
const ANIM_CSS: &str = concat!(
    ".kd,.kg{animation-fill-mode:both;animation-duration:calc(var(--d)*var(--kelm-dur,4.5s));",
    "animation-delay:calc(var(--a)*var(--kelm-dur,4.5s))}",
    ".kd{stroke-dasharray:1 2;animation-name:kelm-draw;animation-timing-function:linear}",
    ".kg{animation-name:kelm-grow;animation-timing-function:cubic-bezier(.2,.75,.3,1)}",
    "@keyframes kelm-draw{from{stroke-dashoffset:1.02}to{stroke-dashoffset:0}}",
    "@keyframes kelm-grow{from{opacity:0;transform:scale(.2) rotate(-18deg)}55%{opacity:1}to{opacity:1;transform:none}}",
    "@media (prefers-reduced-motion:reduce){.kd,.kg{animation:none}}",
);

/// Fraction with three decimals, trailing zeros dropped.
fn frac(out: &mut String, x: f64) {
    let v = (x.clamp(0.0, 1.0) * 1000.0).round() as u32;
    if v == 1000 {
        out.push('1');
    } else {
        let _ = write!(out, "0.{:03}", v);
        while out.ends_with('0') {
            out.pop();
        }
        if out.ends_with('.') {
            out.push('0');
        }
    }
}

/// Timing attributes for an animated item.
fn anim_attrs(out: &mut String, anim: &Anim, total: f64) {
    let (t0, dur, class) = match *anim {
        Anim::Still => return,
        Anim::Draw { t0, dur } => (t0, dur, "kd"),
        Anim::Grow { t0, dur, .. } => (t0, dur, "kg"),
        Anim::Reveal { .. } => return,
    };
    if class == "kd" {
        out.push_str(r#" pathLength="1""#);
    }
    let _ = write!(out, r#" class="{class}" style="--a:"#);
    frac(out, t0 / total);
    out.push_str(";--d:");
    frac(out, (dur / total).max(0.001));
    if let Anim::Grow { origin, .. } = anim {
        out.push_str(";transform-origin:");
        num(out, origin.x);
        out.push_str("px ");
        num(out, origin.y);
        out.push_str("px");
    }
    out.push('"');
}

/// Render with the default element id prefix.
pub fn to_svg(scene: &Scene, style: &Style) -> String {
    to_svg_with_id(scene, style, "kelm")
}

/// Render; `id` prefixes internal ids so several borders can share a page.
pub fn to_svg_with_id(scene: &Scene, style: &Style, id: &str) -> String {
    let mut s = String::with_capacity(scene.items.len() * 160 + 512);
    let _ = write!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" class="kelm-border" data-tier="{tier}" data-half-waves="{a},{b},{c},{d}" stroke-linecap="round" stroke-linejoin="round" paint-order="stroke" fill="none"{dur}>"#,
        dur = if style.animate { format!(r#" style="--kelm-dur:{}s""#, style.animate_seconds) } else { String::new() },
        tier = scene.stats.tier,
        w = scene.width,
        h = scene.height,
        a = scene.stats.half_waves[0],
        b = scene.stats.half_waves[1],
        c = scene.stats.half_waves[2],
        d = scene.stats.half_waves[3],
    );

    // Foliage clip: the band between the two rules and their gutters.
    let _ = write!(s, r#"<defs><clipPath id="{id}-foliage"><path clip-rule="evenodd" d=""#);
    rect_data(&mut s, &scene.foliage.outer);
    rect_data(&mut s, &scene.foliage.inner);
    s.push_str(r#""/></clipPath>"#);
    let total = scene.anim_end().max(1e-9);
    if style.animate {
        // One mask per revealed shape: its centreline, drawn on in white.
        for (i, r) in scene.reveals.iter().enumerate() {
            let _ = write!(
                s,
                r#"<mask id="{id}-r{i}" maskUnits="userSpaceOnUse" x="0" y="0" width="{w}" height="{h}"><path d=""#,
                w = scene.width,
                h = scene.height
            );
            s.push_str(&path_data(&r.path));
            s.push_str(r##"" stroke="#fff" stroke-width=""##);
            num(&mut s, r.width);
            s.push('"');
            anim_attrs(&mut s, &Anim::Draw { t0: r.t0, dur: r.dur }, total);
            s.push_str("/></mask>");
        }
    }
    s.push_str("</defs>");
    if style.animate {
        s.push_str("<style>");
        s.push_str(ANIM_CSS);
        s.push_str("</style>");
    }

    let mut in_clip = false;
    let mut current_layer: Option<Layer> = None;
    for item in scene.ordered() {
        if current_layer != Some(item.layer) {
            if current_layer.is_some() {
                s.push_str("</g>");
            }
            if item.layer.clipped() && !in_clip {
                let _ = write!(s, r#"<g clip-path="url(#{id}-foliage)">"#);
                in_clip = true;
            } else if !item.layer.clipped() && in_clip {
                s.push_str("</g>");
                in_clip = false;
            }
            let _ = write!(s, r#"<g class="kelm-{}">"#, format!("{:?}", item.layer).to_lowercase());
            current_layer = Some(item.layer);
        }
        s.push_str(r#"<path d=""#);
        s.push_str(&path_data(&item.path));
        s.push('"');
        // Line caps, joins and paint order (stroke under fill, so halos sit
        // outside their shapes) are inherited from the root element.
        if let Some(p) = item.fill {
            s.push_str(r#" fill=""#);
            s.push_str(color(p, style));
            s.push('"');
        }
        if let Some(st) = item.stroke {
            s.push_str(r#" stroke=""#);
            s.push_str(color(st.paint, style));
            s.push_str(r#"" stroke-width=""#);
            num(&mut s, st.width);
            s.push('"');
            if item.butt {
                s.push_str(r#" stroke-linecap="butt""#);
            }
        }
        if style.animate {
            if let Anim::Reveal { mask, .. } = item.anim {
                let _ = write!(s, r#" mask="url(#{id}-r{mask})""#);
            } else {
                anim_attrs(&mut s, &item.anim, total);
            }
        }
        s.push_str("/>");
    }
    if current_layer.is_some() {
        s.push_str("</g>");
    }
    if in_clip {
        s.push_str("</g>");
    }
    s.push_str("</svg>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::Point;

    #[test]
    fn animated_svg_carries_timings() {
        let mut spec = crate::BorderSpec::default();
        spec.style.animate = true;
        let svg = crate::render_svg(&spec);
        assert!(svg.contains("@keyframes kelm-draw") && svg.contains("--kelm-dur:4.5s"));
        assert!(svg.contains(r#"class="kd""#) && svg.contains(r#"class="kg""#));
        assert!(svg.contains("<mask id=\"kelm-r0\""), "branches are revealed through masks");
        assert!(svg.contains("transform-origin:"));
        spec.style.animate = false;
        let still = crate::render_svg(&spec);
        assert!(!still.contains("kelm-draw") && !still.contains("--a:"));
    }

    #[test]
    fn fractions_are_compact() {
        let mut o = String::new();
        frac(&mut o, 0.5);
        o.push(' ');
        frac(&mut o, 0.0123);
        o.push(' ');
        frac(&mut o, 1.2);
        o.push(' ');
        frac(&mut o, 0.0);
        assert_eq!(o, "0.5 0.012 1 0.0");
    }

    #[test]
    fn numbers_are_compact() {
        let mut o = String::new();
        num(&mut o, 12.0);
        o.push(' ');
        num(&mut o, 0.5);
        o.push(' ');
        num(&mut o, -0.004);
        o.push(' ');
        num(&mut o, 3.14159);
        o.push(' ');
        num(&mut o, -12.34);
        o.push(' ');
        num(&mut o, 1234.96);
        assert_eq!(o, "12 0.5 0 3.1 -12.3 1235");
    }

    #[test]
    fn path_data_round_trips_shape() {
        let mut p = BezPath::new();
        p.move_to(Point::new(0.0, 0.0));
        p.curve_to(Point::new(1.0, 2.0), Point::new(3.0, 4.0), Point::new(5.0, 6.0));
        p.close_path();
        assert_eq!(path_data(&p), "M0 0c1 2 3 4 5 6z");
        let mut q = BezPath::new();
        q.move_to(Point::new(10.0, 10.0));
        q.line_to(Point::new(12.5, 9.0));
        q.line_to(Point::new(12.0, 9.0));
        q.close_path();
        q.move_to(Point::new(20.0, 20.0));
        q.line_to(Point::new(21.0, 20.0));
        assert_eq!(path_data(&q), "M10 10l2.5-1-0.5 0zm10 10 1 0");
    }
}
