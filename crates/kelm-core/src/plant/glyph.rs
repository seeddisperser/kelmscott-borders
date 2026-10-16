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
        Ok(LeafGlyph {
            bbox: outline.bounding_box(),
            outline,
            veins: Vec::new(),
            lines: detail,
            line_width: self.detail_width / len,
            underside: None,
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
            detail_width: 2.0,
            base: [20.0, 0.0],
            tip: [20.0, -50.0],
            name: "triangle".into(),
        };
        let leaf = g.leaf_glyph().unwrap();
        assert!((leaf.bbox.y1 - 1.0).abs() < 1e-9, "{:?}", leaf.bbox);
        assert!(leaf.bbox.y0.abs() < 1e-9);
        assert!((leaf.bbox.x0 + 0.4).abs() < 1e-9 && (leaf.bbox.x1 - 0.4).abs() < 1e-9, "{:?}", leaf.bbox);
        assert!((leaf.line_width - 0.04).abs() < 1e-9);
    }
}
