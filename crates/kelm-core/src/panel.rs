//! A filled panel: foliage covering a whole rectangle, where a woodcut or
//! an initial would sit. The ground is filled by spiral space filling: a
//! trunk crosses the panel, then, again and again, the largest clear circle
//! left anywhere is found and a branch from the nearest stem curls into it,
//! until no circle worth a scroll remains. Leaves, terminal motifs and the
//! usual fillers follow, exactly as in a border.

use crate::geom::{rect_sdf, Ring};
use crate::occupancy::Occupancy;
use crate::place::{self, Grower};
use crate::plant::species::Species;
use crate::rng::Rng;
use crate::scene::{Anim, Layer, Paint, Scene};
use crate::scroll::{curl_into, dist_to_polyline, Branch, Pocket};
use crate::style::Style;
use kurbo::{BezPath, CubicBez, Point, Rect, Shape, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelSpec {
    pub width: f64,
    pub height: f64,
    /// Reference width the style and species ratios scale from; the band
    /// width this panel would sit beside. Sets the leaf and scroll scale.
    pub unit: f64,
    pub seed: u64,
    pub style: Style,
    pub species: Species,
    /// Most scrolls to grow; the fill stops earlier when it runs out of room.
    pub max_scrolls: usize,
    /// How much of the ground between the scrolls is filled with loose
    /// leaves, fruit and curls: 1 is woodcut density, lower leaves the
    /// spirals readable.
    pub density: f64,
    pub debug: bool,
}

impl Default for PanelSpec {
    fn default() -> Self {
        PanelSpec {
            width: 400.0,
            height: 400.0,
            unit: 60.0,
            seed: 1,
            style: Style::default(),
            species: Species::grapevine(),
            max_scrolls: 48,
            density: 1.0,
            debug: false,
        }
    }
}

/// Largest clear circle in `region` given what is drawn: a grid of guesses
/// then a local refinement. Clear means free of stems and inside the region.
fn largest_clear(occ: &Occupancy, region: &Rect, cell: f64, cap: f64) -> (Point, f64) {
    let room = |p: Point| occ.free_radius(p, cap).min(-rect_sdf(region, p));
    let nx = ((region.width() / cell).ceil() as usize).max(1);
    let ny = ((region.height() / cell).ceil() as usize).max(1);
    let mut best = (region.center(), f64::MIN);
    for i in 0..=nx {
        for j in 0..=ny {
            let p = Point::new(region.x0 + region.width() * i as f64 / nx as f64, region.y0 + region.height() * j as f64 / ny as f64);
            let r = room(p);
            if r > best.1 {
                best = (p, r);
            }
        }
    }
    let mut step = cell / 2.0;
    for _ in 0..4 {
        let centre = best.0;
        for i in -3..=3 {
            for j in -3..=3 {
                let p = centre + Vec2::new(i as f64 * step, j as f64 * step);
                let r = room(p);
                if r > best.1 {
                    best = (p, r);
                }
            }
        }
        step /= 2.5;
    }
    best
}

/// The trunk: one S-curve from the foot of the panel to its head, leaning
/// one way or the other by seed, sampled as a polyline.
fn trunk(region: &Rect, w: f64, seed: u64) -> Vec<Point> {
    let mut rng = Rng::keyed(seed, &[0x7472_756e, 0x6b]);
    let flip = if rng.chance(0.5) { 1.0 } else { -1.0 };
    let (x0, x1) = (region.x0, region.x1);
    let span = region.width();
    let at = |u: f64| x0 + span * (0.5 + flip * u);
    let p0 = Point::new(at(-0.12 + rng.jitter(0.05)), region.y1);
    let p3 = Point::new(at(0.12 + rng.jitter(0.05)), region.y0);
    let swing = span * (0.28 + rng.jitter(0.08)) * flip;
    let p1 = Point::new(x1.min(x0.max(p0.x + swing)), region.y1 - region.height() * 0.3);
    let p2 = Point::new(x1.min(x0.max(p3.x - swing)), region.y0 + region.height() * 0.3);
    let c = CubicBez::new(p0, p1, p2, p3);
    crate::curve::sample_cubic(&c, w / 10.0).iter().map(|s| s.pos).collect()
}

pub fn generate(spec: &PanelSpec) -> Scene {
    let st = &spec.style;
    let w = spec.unit;
    let outer = Rect::new(0.0, 0.0, spec.width, spec.height);
    // A panel is a ring whose inner rect has collapsed to its centre: every
    // band query the growers make still works, and the clip covers it all.
    let centre = outer.center();
    let ring = Ring { outer, inner: Rect::from_center_size(centre, (0.0, 0.0)) };
    let region = outer.inset(-(st.outer_rule_inset + st.gutter) * w);
    let foliage = Ring { outer: region, inner: ring.inner };
    let mut scene = Scene::new(spec.width, spec.height, ring, foliage);
    scene.stats.tier = "panel".to_string();

    scene.fill(Layer::Ground, outer.to_path(0.1), Paint::Ink);
    let rule = outer.inset(-st.outer_rule_inset * w);
    scene.set_anim(Anim::Draw { t0: 0.0, dur: 0.4 * (spec.width + spec.height) * place::STEM_PACE });
    scene.stroke(Layer::Frame, rule.to_path(0.1), Paint::Paper, st.outer_rule_width * w);
    scene.set_anim(Anim::Still);

    let sw = st.stem_width * w;
    let halo = st.halo * w;
    let clearance = sw * 0.5;

    // Spiral space filling, on an occupancy of stems alone.
    let trunk_pts = trunk(&region, w, spec.seed);
    let mut occ = Occupancy::new(w / 6.0);
    occ.add_polyline(&trunk_pts, sw * 0.6);
    let mut stems: Vec<Vec<Point>> = vec![trunk_pts.clone()];
    let mut branches: Vec<Branch> = Vec::new();
    let mut pockets: Vec<Pocket> = Vec::new();
    let min_r = 0.3 * w;
    let sp = &spec.species;
    for i in 0..spec.max_scrolls {
        let (c, r) = largest_clear(&occ, &region, w / 4.0, 3.0 * w);
        let r = r - clearance;
        if r < min_r {
            break;
        }
        // Branch from whichever stem passes nearest.
        let (k, _) = stems
            .iter()
            .enumerate()
            .map(|(k, s)| (k, dist_to_polyline(s, c)))
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
            .unwrap();
        let key = [7, i as u64, 0x7061_6e65];
        let pocket = Pocket { center: c, radius: r, key };
        let mut rng = Rng::keyed(spec.seed, &key);
        let Some(pts) = curl_into(&stems[k], &pocket, sp, &mut rng) else {
            occ.add(c, r);
            continue;
        };
        // Later scrolls are finer, as twigs off twigs.
        let shrink = (0.94f64).powi(i as i32).max(0.55);
        let (w0, w1) = (sw * sp.branch_width[0] * shrink, sw * sp.branch_width[1] * shrink);
        occ.add_polyline(&pts, w0 * 0.6);
        // Keep the coil's heart free for its motif, but claim the coil.
        occ.add(c, r * sp.spiral_fill * 0.9);
        stems.push(pts.clone());
        branches.push(Branch { pts, width0: w0, width1: w1, center: c, inner_radius: r * sp.spiral_fill * 0.28, key });
        pockets.push(pocket);
    }

    // Draw: trunk, then everything the border grower does for scrolls.
    let mut grower = Grower::with_width(&mut scene, foliage, st, sp, spec.seed, w);
    grower.fill_scale = spec.density.clamp(0.0, 1.0);
    let path = crate::curve::smooth_polyline(&trunk_pts);
    let len = trunk_pts.windows(2).map(|p| (p[1] - p[0]).hypot()).sum::<f64>();
    grower.scene.set_anim(Anim::Draw { t0: 0.0, dur: place::STEM_PACE * len });
    grower.scene.stroke(Layer::Stem, path.clone(), Paint::Ink, sw + 2.0 * halo);
    grower.scene.stroke(Layer::Stem, path.clone(), Paint::Paper, sw);
    if st.stem_core > 0.0 {
        grower.scene.stroke(Layer::Stem, path, Paint::Ink, sw * st.stem_core);
    }
    grower.scene.set_anim(Anim::Still);
    grower.register_stem(&trunk_pts);
    grower.grow_branches(&branches);
    let leaf = sp.leaf_size * w;
    let samples = crate::curve::polyline_samples(&trunk_pts);
    grower.leaves_along(&samples, sp.stem_leaf_spacing * leaf, leaf * 0.7, leaf * 0.4, &[9, 0, 0x736c]);
    grower.grow_twiners_on(&branches);
    grower.fill_gaps_passes(0..2);
    grower.grow_vines();
    grower.fill_gaps_passes(2..4);
    if spec.debug {
        grower.debug_pockets(&pockets);
        let mut p = BezPath::new();
        p.extend(region.to_path(0.1).elements().iter().cloned());
        grower.scene.stroke(Layer::Debug, p, Paint::Paper, 0.5);
    }
    let (leaves, clusters, tendrils, flowers) = (grower.leaves, grower.clusters, grower.tendrils, grower.flowers);
    let (twiners, vines) = (grower.twiners, grower.vines);
    scene.stats.branches = branches.len();
    scene.stats.leaves = leaves;
    scene.stats.clusters = clusters;
    scene.stats.tendrils = tendrils;
    scene.stats.flowers = flowers;
    scene.stats.twiners = twiners;
    scene.stats.vines = vines;
    scene
}

/// Convenience: spec → SVG markup.
pub fn render_svg(spec: &PanelSpec) -> String {
    let scene = generate(spec);
    crate::svg::to_svg(&scene, &spec.style)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_fills_with_scrolls() {
        let scene = generate(&PanelSpec::default());
        assert!(scene.stats.branches >= 4, "only {} scrolls", scene.stats.branches);
        assert_eq!(scene.stats.tier, "panel");
    }

    #[test]
    fn panel_is_deterministic_and_renders() {
        let a = render_svg(&PanelSpec::default());
        let b = render_svg(&PanelSpec::default());
        assert_eq!(a, b);
        assert!(a.starts_with("<svg") && a.ends_with("</svg>"));
    }

    #[test]
    fn scrolls_stay_inside() {
        let spec = PanelSpec { width: 300.0, height: 500.0, unit: 48.0, seed: 5, ..Default::default() };
        let region = Rect::new(0.0, 0.0, 300.0, 500.0);
        let scene = generate(&spec);
        for item in &scene.items {
            if item.layer == Layer::Branch {
                let b = item.path.bounding_box();
                assert!(region.inset(2.0).contains(b.center()), "branch escaped: {b:?}");
            }
        }
    }
}
