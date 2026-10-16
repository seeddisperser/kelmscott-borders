//! kelm-core: procedural floral borders in the spirit of the Kelmscott Chaucer.
//!
//! `generate` turns a [`BorderSpec`] into a renderer-agnostic [`scene::Scene`];
//! `svg::to_svg` turns that into markup. Everything is deterministic in `seed`.

pub mod curve;
pub mod geom;
pub mod occupancy;
pub mod place;
pub mod plant;
pub mod rng;
pub mod scene;
pub mod scroll;
pub mod stem;
pub mod style;
pub mod svg;

use geom::{Margins, Ring};
use kurbo::Shape;
use plant::species::Species;
use scene::{Layer, Paint, Scene};
use serde::{Deserialize, Serialize};
use style::Style;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BorderSpec {
    pub width: f64,
    pub height: f64,
    pub margins: Margins,
    pub seed: u64,
    pub style: Style,
    pub species: Species,
    /// Draw construction geometry (midlines, pockets) on top.
    pub debug: bool,
}

impl Default for BorderSpec {
    fn default() -> Self {
        BorderSpec {
            width: 1200.0,
            height: 800.0,
            margins: Margins::book(72.0),
            seed: 1,
            style: Style::default(),
            species: Species::grapevine(),
            debug: false,
        }
    }
}

impl BorderSpec {
    pub fn ring(&self) -> Ring {
        Ring::new(self.width, self.height, self.margins)
    }

    /// Reference strip width `w` that style ratios are relative to.
    pub fn reference_width(&self) -> f64 {
        self.margins.mean()
    }

    /// The band foliage may occupy: inside both rules and their gutters.
    pub fn foliage_ring(&self) -> Ring {
        let w = self.reference_width();
        let st = &self.style;
        self.ring().inset((st.outer_rule_inset + st.gutter) * w, (st.inner_rule_inset + st.gutter) * w)
    }
}

/// Phase timings in milliseconds, native only; used by `kelm profile`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Timings {
    pub stem: f64,
    pub scrolls: f64,
    pub branches: f64,
    pub stem_leaves: f64,
    pub gaps: f64,
    pub total: f64,
}

#[cfg(not(target_arch = "wasm32"))]
fn now_ms() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}
#[cfg(target_arch = "wasm32")]
fn now_ms() -> f64 {
    0.0
}

pub fn generate(spec: &BorderSpec) -> Scene {
    generate_timed(spec).0
}

pub fn generate_timed(spec: &BorderSpec) -> (Scene, Timings) {
    let mut t = Timings::default();
    let t0 = now_ms();
    let ring = spec.ring();
    let foliage = spec.foliage_ring();
    let w = spec.reference_width();
    let st = &spec.style;
    let mut scene = Scene::new(spec.width, spec.height, ring, foliage);

    // Ground.
    scene.fill(Layer::Ground, ring.outer.to_path(0.1), Paint::Ink);

    // Rules.
    let outer_rule = ring.outer.inset(-st.outer_rule_inset * w);
    let inner_rule = ring.inner.inset(st.inner_rule_inset * w);
    scene.stroke(Layer::Frame, outer_rule.to_path(0.1), Paint::Paper, st.outer_rule_width * w);
    scene.stroke(Layer::Frame, inner_rule.to_path(0.1), Paint::Paper, st.inner_rule_width * w);

    // A band too thin to hold foliage gets rules only.
    let m = foliage.margins();
    if m.min() <= 0.0 || foliage.inner.width() <= 0.0 || foliage.inner.height() <= 0.0 {
        return (scene, t);
    }

    // Main stem: paper body with an ink core line.
    let stem = stem::build(&foliage, st, spec.seed);
    scene.stats.half_waves = stem.counts;
    let sw = st.stem_width * w;
    scene.stroke(Layer::Stem, stem.path.clone(), Paint::Ink, sw + 2.0 * st.halo * w);
    scene.stroke(Layer::Stem, stem.path.clone(), Paint::Paper, sw);
    scene.stroke(Layer::Stem, stem.path.clone(), Paint::Ink, sw * st.stem_core);

    let t1 = now_ms();
    t.stem = t1 - t0;

    // Scrolls into every pocket, then leaves.
    let stem_pts = scroll::flatten_stem(&stem, w / 10.0);
    let (pockets, branches) = scroll::grow(&stem, &stem_pts, &foliage, st, &spec.species, spec.seed);
    let t2 = now_ms();
    t.scrolls = t2 - t1;
    let mut grower = place::Grower::new(&mut scene, foliage, st, &spec.species, spec.seed);
    grower.register_stem(&stem_pts);
    grower.grow_branches(&branches);
    let t3 = now_ms();
    t.branches = t3 - t2;
    grower.grow_stem_leaves(&stem);
    let t4 = now_ms();
    t.stem_leaves = t4 - t3;
    grower.fill_gaps();
    let t5 = now_ms();
    t.gaps = t5 - t4;
    if spec.debug {
        grower.debug_pockets(&pockets);
    }
    let (leaves, clusters, tendrils, flowers) = (grower.leaves, grower.clusters, grower.tendrils, grower.flowers);
    scene.stats.leaves = leaves;
    scene.stats.clusters = clusters;
    scene.stats.tendrils = tendrils;
    scene.stats.flowers = flowers;
    scene.stats.branches = branches.len();
    t.total = now_ms() - t0;

    if spec.debug {
        for side in geom::Side::ALL {
            let f = foliage.frame(side);
            let mut p = kurbo::BezPath::new();
            p.move_to(f.to_world(0.0, 0.0));
            p.line_to(f.to_world(f.length, 0.0));
            scene.stroke(Layer::Debug, p, Paint::Paper, 0.5);
        }
        scene.stroke(Layer::Debug, foliage.outer.to_path(0.1), Paint::Paper, 0.5);
        scene.stroke(Layer::Debug, foliage.inner.to_path(0.1), Paint::Paper, 0.5);
    }

    (scene, t)
}

/// Convenience: spec → SVG markup.
pub fn render_svg(spec: &BorderSpec) -> String {
    let scene = generate(spec);
    svg::to_svg(&scene, &spec.style)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_spec_renders() {
        let svg = render_svg(&BorderSpec::default());
        assert!(svg.starts_with("<svg"));
        assert!(svg.ends_with("</svg>"));
        assert!(svg.contains("kelm-stem"));
    }

    #[test]
    fn thin_band_still_renders() {
        let spec = BorderSpec { width: 200.0, height: 100.0, margins: Margins::uniform(2.0), ..Default::default() };
        let svg = render_svg(&spec);
        assert!(svg.contains("kelm-frame"));
    }

    #[test]
    fn deterministic() {
        let a = render_svg(&BorderSpec::default());
        let b = render_svg(&BorderSpec::default());
        assert_eq!(a, b);
    }
}
