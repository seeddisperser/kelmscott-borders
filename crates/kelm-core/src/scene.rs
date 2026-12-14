//! Renderer-agnostic display list. Every backend (SVG, raster, terminal)
//! consumes a `Scene`; none of the geometry code knows about output formats.

use crate::geom::Ring;
use kurbo::{BezPath, Point};
use serde::{Deserialize, Serialize};

/// Two paints only. Colors are resolved by the renderer from `Style`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Paint {
    Ink,
    Paper,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub paint: Paint,
    pub width: f64,
}

/// Painter's-order groups. Foliage layers are clipped to the foliage ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Layer {
    Ground,
    Frame,
    /// Thin stems passing behind branches and the main stem.
    Under,
    Branch,
    Stem,
    /// Where a twining stem crosses in front of its host.
    Over,
    Foliage,
    /// Flowers sit on top of the leaves.
    Bloom,
    Debug,
}

impl Layer {
    pub fn clipped(self) -> bool {
        matches!(self, Layer::Under | Layer::Branch | Layer::Stem | Layer::Over | Layer::Foliage | Layer::Bloom)
    }
}

/// How an item comes into being when the border animates. Times are in
/// growth units (roughly pixels of travel along the plant); a renderer
/// scales them to its own clock.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Anim {
    /// Present from the start.
    #[default]
    Still,
    /// A stroke drawn along its own length from its start.
    Draw { t0: f64, dur: f64 },
    /// A shape that opens out from `origin`.
    Grow { t0: f64, dur: f64, origin: Point },
    /// A filled shape uncovered along a centreline (see `Scene::reveals`).
    Reveal { t0: f64, dur: f64, mask: usize },
}

impl Anim {
    pub fn end(&self) -> f64 {
        match *self {
            Anim::Still => 0.0,
            Anim::Draw { t0, dur } | Anim::Grow { t0, dur, .. } | Anim::Reveal { t0, dur, .. } => t0 + dur,
        }
    }
}

/// A centreline stroked through a mask to uncover a filled shape as if it
/// were being drawn, e.g. a tapered branch.
#[derive(Clone, Debug)]
pub struct Reveal {
    pub path: BezPath,
    pub width: f64,
    pub t0: f64,
    pub dur: f64,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub path: BezPath,
    pub fill: Option<Paint>,
    pub stroke: Option<Stroke>,
    pub layer: Layer,
    /// Flat stroke ends, for pieces that must join an existing line seamlessly.
    pub butt: bool,
    pub anim: Anim,
    /// Growth order within the layer; also the animation order later.
    pub order: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Stats {
    /// Rule set used: "scroll", "wave", "rules" or "panel".
    pub tier: String,
    pub half_waves: [usize; 4],
    pub item_count: usize,
    pub branches: usize,
    pub leaves: usize,
    pub clusters: usize,
    pub tendrils: usize,
    pub flowers: usize,
    pub twiners: usize,
    pub vines: usize,
    /// Sides built as a braided double S instead of scrolls.
    pub braided: usize,
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub width: f64,
    pub height: f64,
    /// The full border band (outer edge to content edge).
    pub ring: Ring,
    /// The band foliage may occupy: inside the rules and gutters.
    pub foliage: Ring,
    pub items: Vec<Item>,
    pub reveals: Vec<Reveal>,
    pub stats: Stats,
    next_order: u32,
    /// Animation stamped on items as they are pushed.
    anim: Anim,
}

impl Scene {
    pub fn new(width: f64, height: f64, ring: Ring, foliage: Ring) -> Scene {
        Scene {
            width,
            height,
            ring,
            foliage,
            items: Vec::new(),
            reveals: Vec::new(),
            stats: Stats::default(),
            next_order: 0,
            anim: Anim::Still,
        }
    }

    pub fn push(&mut self, layer: Layer, path: BezPath, fill: Option<Paint>, stroke: Option<Stroke>) {
        let order = self.next_order;
        self.next_order += 1;
        self.items.push(Item { path, fill, stroke, layer, butt: false, anim: self.anim, order });
        self.stats.item_count = self.items.len();
    }

    pub fn fill(&mut self, layer: Layer, path: BezPath, paint: Paint) {
        self.push(layer, path, Some(paint), None);
    }

    pub fn stroke(&mut self, layer: Layer, path: BezPath, paint: Paint, width: f64) {
        self.push(layer, path, None, Some(Stroke { paint, width }));
    }

    /// Set the animation for items pushed from now on.
    pub fn set_anim(&mut self, anim: Anim) {
        self.anim = anim;
    }

    /// Register a reveal and make it the current animation.
    pub fn set_reveal(&mut self, path: BezPath, width: f64, t0: f64, dur: f64) {
        self.reveals.push(Reveal { path, width, t0, dur });
        self.anim = Anim::Reveal { t0, dur, mask: self.reveals.len() - 1 };
    }

    /// Latest end time of any animation.
    pub fn anim_end(&self) -> f64 {
        self.items.iter().map(|i| i.anim.end()).fold(0.0, f64::max)
    }

    /// A stroke with flat ends.
    pub fn stroke_butt(&mut self, layer: Layer, path: BezPath, paint: Paint, width: f64) {
        self.push(layer, path, None, Some(Stroke { paint, width }));
        if let Some(last) = self.items.last_mut() {
            last.butt = true;
        }
    }

    /// Items sorted by layer then growth order, as a renderer wants them.
    pub fn ordered(&self) -> Vec<&Item> {
        let mut v: Vec<&Item> = self.items.iter().collect();
        v.sort_by_key(|i| (i.layer, i.order));
        v
    }
}
