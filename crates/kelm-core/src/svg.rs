//! Scene → SVG string. Numbers are written with one decimal to keep the
//! document small; at CSS pixel scale that is well below visible error.

use crate::scene::{Layer, Paint, Scene};
use crate::style::Style;
use kurbo::{BezPath, PathEl, Rect};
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

/// Compact SVG path data for a `BezPath`.
pub fn path_data(path: &BezPath) -> String {
    let mut d = String::with_capacity(path.elements().len() * 16);
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                d.push('M');
                pt(&mut d, p.x, p.y);
            }
            PathEl::LineTo(p) => {
                d.push('L');
                pt(&mut d, p.x, p.y);
            }
            PathEl::QuadTo(a, p) => {
                d.push('Q');
                pt(&mut d, a.x, a.y);
                d.push(' ');
                pt(&mut d, p.x, p.y);
            }
            PathEl::CurveTo(a, b, p) => {
                d.push('C');
                pt(&mut d, a.x, a.y);
                d.push(' ');
                pt(&mut d, b.x, b.y);
                d.push(' ');
                pt(&mut d, p.x, p.y);
            }
            PathEl::ClosePath => d.push('Z'),
        }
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

/// Render with the default element id prefix.
pub fn to_svg(scene: &Scene, style: &Style) -> String {
    to_svg_with_id(scene, style, "kelm")
}

/// Render; `id` prefixes internal ids so several borders can share a page.
pub fn to_svg_with_id(scene: &Scene, style: &Style, id: &str) -> String {
    let mut s = String::with_capacity(scene.items.len() * 160 + 512);
    let _ = write!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" class="kelm-border" data-half-waves="{a},{b},{c},{d}" stroke-linecap="round" stroke-linejoin="round" paint-order="stroke" fill="none">"#,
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
    s.push_str(r#""/></clipPath></defs>"#);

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
        assert_eq!(path_data(&p), "M0 0C1 2 3 4 5 6Z");
    }
}
