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

    /// A band narrower than this, in pixels, uses the wave rule set: a plain
    /// S-wave with one leaf in each bend and no scrolls (see `Tier`).
    pub wave_below_px: f64,
    /// A band narrower than this, in pixels, gets rules only.
    pub rules_below_px: f64,
    /// Wave tier: half-wave length as a multiple of the strip width.
    pub wave_tier_length: f64,
    /// Wave tier: stem swing as a fraction of the foliage half-width.
    pub wave_tier_amplitude: f64,
    /// Wave tier: chance a bend holds the species' accent (fruit, a flower
    /// or a bud) instead of a leaf.
    pub wave_tier_accent: f64,
    /// Wave tier: leaf length as a multiple of the band width. Morris's
    /// frame leaves are bigger than their band.
    pub wave_tier_leaf: f64,
    /// Wave tier: how much of the loose fill (small curls, buds) survives,
    /// 0 to 1.
    pub wave_tier_fill: f64,
    /// Wave tier: the gutter as a fraction of the scroll tier's.
    pub wave_tier_gutter: f64,
    /// Wave tier: chance a bend also gets a shorter companion leaf on the
    /// other side of the stem.
    pub wave_tier_pairs: f64,

    /// Large mode: a side whose band is narrower than this fraction of the
    /// widest side is braided (a double S with leaves in its eyes) instead of
    /// scrolled, as Morris did where a border ran narrow. 0 turns it off.
    pub braid_below: f64,

    /// Write growth animation into the SVG: stems draw themselves, spirals
    /// unfurl, leaves and fruit open as the plant reaches them.
    pub animate: bool,
    /// Length of the whole growth, seconds.
    pub animate_seconds: f64,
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
            stem_width: 0.085,
            stem_core: 0.0,
            wave_length: 0.95,
            amplitude: 0.55,
            wave_jitter: 0.08,
            halo: 0.02,
            wave_below_px: 46.0,
            rules_below_px: 12.0,
            wave_tier_length: 1.25,
            wave_tier_amplitude: 0.72,
            wave_tier_accent: 0.3,
            wave_tier_leaf: 2.3,
            wave_tier_fill: 0.12,
            wave_tier_gutter: 0.4,
            wave_tier_pairs: 0.8,
            braid_below: 0.5,
            animate: false,
            animate_seconds: 4.5,
        }
    }
}
