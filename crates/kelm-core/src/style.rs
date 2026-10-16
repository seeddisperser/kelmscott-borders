//! Style constants: the measurable traits that make a border read as Kelmscott.
//! Every ratio is relative to `w`, the reference strip width (mean of margins),
//! unless it is named `_px`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    /// CSS color of the ground and of detail lines.
    pub ink: String,
    /// CSS color of stems, leaves and rules.
    pub paper: String,

    /// Distance from the outer edge to the outer rule.
    pub outer_rule_inset: f64,
    /// Distance from the content edge to the inner rule.
    pub inner_rule_inset: f64,
    pub outer_rule_width: f64,
    pub inner_rule_width: f64,
    /// Clear ink between the rules and the foliage.
    pub gutter: f64,

    /// Main stem paper stroke width.
    pub stem_width: f64,
    /// Ink center line as a fraction of `stem_width`.
    pub stem_core: f64,
    /// Half-wave length as a multiple of the strip width.
    pub wave_length: f64,
    /// Stem swing as a fraction of the foliage half-width (0 = midline, 1 = edge).
    pub amplitude: f64,
    /// Per-wave random variation applied to amplitude and control lengths.
    pub wave_jitter: f64,
    /// Ink gap drawn around every leaf and branch so overlaps read as layers.
    pub halo: f64,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            ink: "#0b0a08".to_string(),
            paper: "#f3ecd8".to_string(),
            outer_rule_inset: 0.02,
            inner_rule_inset: 0.03,
            outer_rule_width: 0.012,
            inner_rule_width: 0.008,
            gutter: 0.05,
            stem_width: 0.1,
            stem_core: 0.3,
            wave_length: 1.6,
            amplitude: 0.6,
            wave_jitter: 0.08,
            halo: 0.02,
        }
    }
}
