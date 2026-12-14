//! Authored glyphs: SVG path data from any source (an illustrator, a
//! text-to-SVG model, a scan) normalised into the engine's unit frame so
//! they can be placed exactly like procedural parts.

use crate::plant::leaf::LeafGlyph;
use kurbo::{Affine, BezPath, Shape, Vec2};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GlyphData {
    /// Closed outline(s) in SVG path syntax; filled paper with an ink halo.
    pub outline: String,
    /// Closed shapes cut out of the leaf (vein cuts) in SVG path syntax;
    /// filled in ink over the outline.
    pub veins: String,
    /// Open detail lines in SVG path syntax; stroked in ink.
    pub detail: String,
    /// Stroke width of `detail` in the glyph's own units.
    pub detail_width: f64,
    /// Where the part attaches, in the glyph's own coordinates.
    pub base: [f64; 2],
    /// The far end of the part's axis, in the glyph's own coordinates.
    pub tip: [f64; 2],
    /// Optional label for tooling.
    pub name: String,
    /// For flowers: "face" (seen face on; `base` is the centre and `tip` a
    /// point on the rim) or "side" (`base` is where the stalk joins).
    pub kind: String,
}

impl GlyphData {
    /// Parse and normalise: base → origin, tip → (0, 1).
    pub fn leaf_glyph(&self) -> Result<LeafGlyph, String> {
        let outline = BezPath::from_svg(&self.outline).map_err(|e| format!("outline: {e}"))?;
        let detail = if self.detail.trim().is_empty() {
            BezPath::new()
        } else {
            BezPath::from_svg(&self.detail).map_err(|e| format!("detail: {e}"))?
        };
        let veins = if self.veins.trim().is_empty() {
            BezPath::new()
        } else {
            BezPath::from_svg(&self.veins).map_err(|e| format!("veins: {e}"))?
        };
        let base = Vec2::new(self.base[0], self.base[1]);
        let axis = Vec2::new(self.tip[0], self.tip[1]) - base;
        let len = axis.hypot();
        if len < 1e-9 {
            return Err("base and tip coincide".into());
        }
        // Rotate the axis onto +y, then flip y so SVG's y-down art reads
        // upright in the engine's y-up unit frame.
        let rot = PI / 2.0 - axis.atan2();
        let a = Affine::scale_non_uniform(1.0 / len, 1.0 / len) * Affine::rotate(rot) * Affine::translate(-base);
        let outline = a * outline;
        let detail = a * detail;
        let veins = if veins.elements().is_empty() { Vec::new() } else { vec![a * veins] };
        Ok(LeafGlyph {
            bbox: outline.bounding_box(),
            outline,
            veins,
            lines: detail,
            line_width: self.detail_width / len,
            underside: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authored_glyph_is_normalised() {
        let g = GlyphData {
            outline: "M0 0 L20 -50 L40 0 Z".into(),
            detail: "M20 0 L20 -45".into(),
            veins: "M18 -10 L20 -30 L22 -10 Z".into(),
            detail_width: 2.0,
            base: [20.0, 0.0],
            tip: [20.0, -50.0],
            name: "triangle".into(),
            kind: String::new(),
        };
        let leaf = g.leaf_glyph().unwrap();
        assert!((leaf.bbox.y1 - 1.0).abs() < 1e-9, "{:?}", leaf.bbox);
        assert!(leaf.bbox.y0.abs() < 1e-9);
        assert!((leaf.bbox.x0 + 0.4).abs() < 1e-9 && (leaf.bbox.x1 - 0.4).abs() < 1e-9, "{:?}", leaf.bbox);
        assert!((leaf.line_width - 0.04).abs() < 1e-9);
        assert_eq!(leaf.veins.len(), 1);
    }

    #[test]
    fn acanthus_library_parses() {
        let (leaves, flowers) = super::super::species::acanthus_library();
        assert!(leaves.len() >= 5 && flowers.len() >= 8);
        for g in leaves.iter().chain(&flowers) {
            let leaf = g.leaf_glyph().unwrap_or_else(|e| panic!("{}: {e}", g.name));
            assert!(leaf.bbox.width() > 0.3, "{}: {:?}", g.name, leaf.bbox);
        }
        assert!(flowers.iter().any(|f| f.kind == "face") && flowers.iter().any(|f| f.kind == "side"));
    }

    #[test]
    fn traced_library_parses() {
        let lib = super::super::species::kelmscott_vine_leaves();
        assert!(lib.len() >= 5);
        for g in &lib {
            let leaf = g.leaf_glyph().unwrap_or_else(|e| panic!("{}: {e}", g.name));
            // Normalised: a leaf about one unit long, mostly ahead of its base.
            assert!(leaf.bbox.height() > 0.6 && leaf.bbox.height() < 1.8, "{}: {:?}", g.name, leaf.bbox);
        }
    }
}
