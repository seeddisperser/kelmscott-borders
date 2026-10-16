//! Renderer-agnostic display list. Every backend (SVG, raster, terminal)
//! consumes a `Scene`; none of the geometry code knows about output formats.

use crate::geom::Ring;
use kurbo::BezPath;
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
    Branch,
    Stem,
    Foliage,
    /// Flowers sit on top of the leaves.
    Bloom,
    Debug,
}

impl Layer {
    pub fn clipped(self) -> bool {
        matches!(self, Layer::Stem | Layer::Branch | Layer::Foliage | Layer::Bloom)
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    pub path: BezPath,
    pub fill: Option<Paint>,
    pub stroke: Option<Stroke>,
    pub layer: Layer,
    /// Growth order within the layer; also the animation order later.
    pub order: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Stats {
    pub half_waves: [usize; 4],
    pub item_count: usize,
    pub branches: usize,
    pub leaves: usize,
    pub clusters: usize,
    pub tendrils: usize,
    pub flowers: usize,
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
    pub stats: Stats,
    next_order: u32,
}

impl Scene {
    pub fn new(width: f64, height: f64, ring: Ring, foliage: Ring) -> Scene {
        Scene {
            width,
            height,
            ring,
            foliage,
            items: Vec::new(),
            stats: Stats::default(),
            next_order: 0,
        }
    }

    pub fn push(&mut self, layer: Layer, path: BezPath, fill: Option<Paint>, stroke: Option<Stroke>) {
        let order = self.next_order;
        self.next_order += 1;
        self.items.push(Item { path, fill, stroke, layer, order });
        self.stats.item_count = self.items.len();
    }

    pub fn fill(&mut self, layer: Layer, path: BezPath, paint: Paint) {
        self.push(layer, path, Some(paint), None);
    }

    pub fn stroke(&mut self, layer: Layer, path: BezPath, paint: Paint, width: f64) {
        self.push(layer, path, None, Some(Stroke { paint, width }));
    }

    /// Items sorted by layer then growth order, as a renderer wants them.
    pub fn ordered(&self) -> Vec<&Item> {
        let mut v: Vec<&Item> = self.items.iter().collect();
        v.sort_by_key(|i| (i.layer, i.order));
        v
    }
}
