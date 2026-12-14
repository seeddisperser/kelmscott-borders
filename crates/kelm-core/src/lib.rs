//! kelm-core: procedural floral borders in the spirit of the Kelmscott Chaucer.
//!
//! `generate` turns a [`BorderSpec`] into a renderer-agnostic [`scene::Scene`];
//! `svg::to_svg` turns that into markup. Everything is deterministic in `seed`.

pub mod curve;
pub mod geom;
pub mod occupancy;
pub mod panel;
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
use scene::{Anim, Layer, Paint, Scene};
use serde::{Deserialize, Serialize};
use style::Style;

/// The rule set a border is built with. Morris cut his wide borders as
/// scrolling spirals and his narrow frames as a plain wave with a leaf in
/// every bend; the band's width decides which, unless overridden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// Pick from the band width (`Style::wave_below_px`, `rules_below_px`).
    #[default]
    Auto,
    /// Rules only.
    Rules,
    /// Small mode: S-wave stem, one long leaf or accent per bend, no scrolls.
    #[serde(alias = "small")]
    Wave,
    /// Large mode: the full scrolling border, big spirals, braided narrow sides.
    #[serde(alias = "large")]
    Scroll,
}

impl Tier {
    pub fn name(self) -> &'static str {
        match self {
            Tier::Auto => "auto",
            Tier::Rules => "rules",
            Tier::Wave => "wave",
            Tier::Scroll => "scroll",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BorderSpec {
    pub width: f64,
    pub height: f64,
    pub margins: Margins,
    pub seed: u64,
    pub style: Style,
    pub species: Species,
    /// Which rule set to build with; `Auto` decides from the band width.
    pub tier: Tier,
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
            tier: Tier::Auto,
            debug: false,
        }
    }
}

impl BorderSpec {
    pub fn ring(&self) -> Ring {
        Ring::new(self.width, self.height, self.margins)
    }

    /// The rule set this border will actually use: the narrowest side of
    /// the band decides, so a frame reads the same way all the way round.
    pub fn resolved_tier(&self) -> Tier {
        if self.tier != Tier::Auto {
            return self.tier;
        }
        let m = self.margins.min();
        if m < self.style.rules_below_px {
            Tier::Rules
        } else if m < self.style.wave_below_px {
            Tier::Wave
        } else {
            Tier::Scroll
        }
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
    pub vines: f64,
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
    let w = spec.reference_width();
    let tier = spec.resolved_tier();
    // The wave tier swaps the stem's proportions for a tighter, fuller wave
    // and pulls the rules in close, so its leaves can reach both edges;
    // everything else about the style stays.
    let wave_style;
    let st: &Style = if tier == Tier::Wave {
        wave_style = Style {
            wave_length: spec.style.wave_tier_length,
            amplitude: spec.style.wave_tier_amplitude,
            gutter: spec.style.gutter * spec.style.wave_tier_gutter,
            ..spec.style.clone()
        };
        &wave_style
    } else {
        &spec.style
    };
    let foliage = ring.inset((st.outer_rule_inset + st.gutter) * w, (st.inner_rule_inset + st.gutter) * w);
    let mut scene = Scene::new(spec.width, spec.height, ring, foliage);

    // Ground.
    scene.fill(Layer::Ground, ring.outer.to_path(0.1), Paint::Ink);

    // Rules.
    let outer_rule = ring.outer.inset(-st.outer_rule_inset * w);
    let inner_rule = ring.inner.inset(st.inner_rule_inset * w);
    // The rules are ruled in first, quickly.
    let rule_time = 0.4 * (spec.width + spec.height) * place::STEM_PACE;
    scene.set_anim(Anim::Draw { t0: 0.0, dur: rule_time });
    scene.stroke(Layer::Frame, outer_rule.to_path(0.1), Paint::Paper, st.outer_rule_width * w);
    scene.stroke(Layer::Frame, inner_rule.to_path(0.1), Paint::Paper, st.inner_rule_width * w);
    scene.set_anim(Anim::Still);

    // A band too thin to hold foliage gets rules only.
    let m = foliage.margins();
    scene.stats.tier = tier.name().to_string();
    if tier == Tier::Rules || m.min() <= 0.0 || foliage.inner.width() <= 0.0 || foliage.inner.height() <= 0.0 {
        return (scene, t);
    }

    // Main stem: paper body with an ink core line.
    let stem = stem::build(&foliage, st, spec.seed);
    scene.stats.half_waves = stem.counts;
    let sw = st.stem_width * w;
    // The stem grows from two origins at once, its start (top-left) and the
    // point halfway round (bottom-right), each both ways, and the growths
    // meet between them; everything else grows in its wake. Each quarter is
    // drawn from its origin, all halos before any paper so the joins stay
    // clean.
    let (quarters, stem_len) = stem::quarters(&stem);
    scene.set_anim(Anim::Draw { t0: 0.0, dur: place::STEM_PACE * stem_len / 4.0 });
    for q in &quarters {
        scene.stroke(Layer::Stem, q.clone(), Paint::Ink, sw + 2.0 * st.halo * w);
    }
    for q in &quarters {
        scene.stroke(Layer::Stem, q.clone(), Paint::Paper, sw);
    }
    if st.stem_core > 0.0 {
        for q in &quarters {
            scene.stroke(Layer::Stem, q.clone(), Paint::Ink, sw * st.stem_core);
        }
    }
    scene.set_anim(Anim::Still);

    // Narrow sides of a large border are braided: a second strand weaves
    // through the main stem in place of the spirals.
    let braid = if tier == Tier::Scroll { braided_sides(&foliage, st) } else { [false; 4] };
    let twins = stem::twins(&stem, &foliage, braid);
    scene.set_anim(Anim::Draw { t0: place::STEM_PACE * stem_len / 8.0, dur: place::STEM_PACE * stem_len / 8.0 });
    for tw in &twins {
        scene.stroke(Layer::Stem, tw.path.clone(), Paint::Ink, sw + 2.0 * st.halo * w);
        scene.stroke(Layer::Stem, tw.path.clone(), Paint::Paper, sw);
        for over in &tw.main_over {
            scene.stroke(Layer::Stem, over.clone(), Paint::Ink, sw + 2.0 * st.halo * w);
            scene.stroke(Layer::Stem, over.clone(), Paint::Paper, sw);
        }
    }
    scene.set_anim(Anim::Still);
    scene.stats.braided = braid.iter().filter(|&&b| b).count();

    let t1 = now_ms();
    t.stem = t1 - t0;

    let stem_pts = scroll::flatten_stem(&stem, w / 10.0);

    if tier == Tier::Wave {
        // One leaf (or the species' accent) in every bend of the wave, then
        // only the smallest fillers: no scrolls, twiners or wandering vines.
        let pockets = scroll::pockets(&stem, &stem_pts, &foliage, st);
        let mut grower = place::Grower::new(&mut scene, foliage, st, &spec.species, spec.seed);
        grower.register_stem(&stem_pts);
        grower.grow_wave(&pockets, &stem_pts, true);
        let t2 = now_ms();
        t.scrolls = t2 - t1;
        grower.fill_gaps_passes(2..4);
        if spec.debug {
            grower.debug_pockets(&pockets);
        }
        let (leaves, clusters, tendrils, flowers) = (grower.leaves, grower.clusters, grower.tendrils, grower.flowers);
        scene.stats.leaves = leaves;
        scene.stats.clusters = clusters;
        scene.stats.tendrils = tendrils;
        scene.stats.flowers = flowers;
        t.gaps = now_ms() - t2;
        t.total = now_ms() - t0;
        return (scene, t);
    }

    // Scrolls into every pocket, then leaves.
    let (pockets, branches, braided) = scroll::grow(&stem, &stem_pts, &foliage, st, &spec.species, spec.seed, braid);
    let t2 = now_ms();
    t.scrolls = t2 - t1;
    let mut grower = place::Grower::new(&mut scene, foliage, st, &spec.species, spec.seed);
    grower.register_stem(&stem_pts);
    for tw in &twins {
        let mut pts = Vec::new();
        for seg in tw.path.segments() {
            if let kurbo::PathSeg::Cubic(c) = seg {
                pts.extend(curve::sample_cubic(&c, w / 10.0).into_iter().map(|s| s.pos));
            }
        }
        grower.register_twin(&pts);
    }
    grower.grow_branches(&branches);
    // Braided sides hold a leaf in each eye, as the narrow frames do.
    grower.grow_wave(&braided, &stem_pts, false);
    let t3 = now_ms();
    t.branches = t3 - t2;
    grower.grow_stem_leaves(&stem);
    grower.grow_twiners(&stem, &branches);
    let t4 = now_ms();
    t.stem_leaves = t4 - t3;
    grower.fill_gaps_passes(0..2);
    let tv = now_ms();
    grower.grow_vines();
    t.vines = now_ms() - tv;
    grower.fill_gaps_passes(2..4);
    let t5 = now_ms();
    t.gaps = t5 - t4 - t.vines;
    if spec.debug {
        grower.debug_pockets(&pockets);
    }
    let (leaves, clusters, tendrils, flowers) = (grower.leaves, grower.clusters, grower.tendrils, grower.flowers);
    let (twiners, vines) = (grower.twiners, grower.vines);
    scene.stats.leaves = leaves;
    scene.stats.clusters = clusters;
    scene.stats.tendrils = tendrils;
    scene.stats.flowers = flowers;
    scene.stats.twiners = twiners;
    scene.stats.vines = vines;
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

/// Which sides of the foliage band are narrow enough to braid.
fn braided_sides(foliage: &Ring, st: &Style) -> [bool; 4] {
    let widths = geom::Side::ALL.map(|s| foliage.frame(s).width());
    let widest = widths.iter().cloned().fold(0.0, f64::max);
    widths.map(|w| st.braid_below > 0.0 && w < st.braid_below * widest)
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
