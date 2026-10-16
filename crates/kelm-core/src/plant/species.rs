use super::flower::FlowerModel;
use super::fruit::FruitModel;
use super::glyph::GlyphData;
use super::leaf::LeafModel;
use serde::{Deserialize, Serialize};

/// How leaves are built from the leaf model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LeafForm {
    /// One blade.
    Simple,
    /// `leaflets` blades on a rachis, spread `spread_deg` from the axis.
    Compound { leaflets: u32, spread_deg: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThornModel {
    /// Spacing along stems as a fraction of `w`.
    pub spacing: f64,
    /// Thorn length and base width as fractions of `w`.
    pub length: f64,
    pub width: f64,
}

impl Default for ThornModel {
    fn default() -> Self {
        ThornModel { spacing: 0.24, length: 0.075, width: 0.045 }
    }
}

/// Everything that makes one plant look like itself: part models plus the
/// growth habits that decide where parts go. Sizes are fractions of `w`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Species {
    pub name: String,

    pub leaf: LeafModel,
    pub leaf_form: LeafForm,
    /// Authored leaf glyphs mixed in with (or replacing) procedural leaves.
    pub leaf_glyphs: Vec<GlyphData>,
    /// Fraction of leaves drawn from `leaf_glyphs` when any exist.
    pub glyph_mix: f64,
    /// Full-size leaf length.
    pub leaf_size: f64,
    /// Spacing between leaves along branches, as a multiple of leaf size.
    pub leaf_spacing: f64,
    /// Spacing along the main stem, as a multiple of leaf size.
    pub stem_leaf_spacing: f64,
    /// Angle between the stem tangent and the leaf axis, degrees.
    pub leaf_angle_deg: f64,
    pub leaf_angle_jitter_deg: f64,
    /// Per-leaf variation of the leaf model's shape parameters.
    pub leaf_shape_jitter: f64,
    /// Smallest leaf worth drawing, as a fraction of `leaf_size`.
    pub leaf_min: f64,
    /// Chance a leaf variant is drawn with its tip turned over.
    pub fold_chance: f64,
    /// Chance a placed leaf is mirrored across its axis.
    pub mirror_chance: f64,
    /// Maximum twist (shear) applied to a placed leaf.
    pub twist: f64,

    pub fruit: Option<FruitModel>,
    /// Full-size grape cluster length.
    pub fruit_size: f64,
    /// Chance that a scroll ends in fruit rather than a leaf.
    pub fruit_at_scroll: f64,

    pub flower: Option<FlowerModel>,
    /// Full-size flower diameter.
    pub flower_size: f64,
    /// Chance that a scroll ends in a flower.
    pub flower_at_scroll: f64,
    /// Chance a small void gets a bud rather than nothing.
    pub bud_chance: f64,

    pub tendrils: bool,
    /// Tendril stroke width and coil radius.
    pub tendril_width: f64,
    pub tendril_radius: f64,

    pub thorns: Option<ThornModel>,

    /// Connecting stalk width for gap-filled parts.
    pub stalk_width: f64,

    pub spiral_turns: f64,
    pub spiral_turns_jitter: f64,
    /// Spiral entry radius as a fraction of the pocket's clear radius.
    pub spiral_fill: f64,
    /// Branch width at the root and at the tip, as fractions of stem width.
    pub branch_width: [f64; 2],
}

impl Default for Species {
    fn default() -> Self {
        Species::grapevine()
    }
}

impl Species {
    pub fn by_name(name: &str) -> Option<Species> {
        match name {
            "grapevine" | "grape" | "vine" => Some(Species::grapevine()),
            "rose" | "briar" => Some(Species::rose()),
            _ => None,
        }
    }

    pub const NAMES: [&'static str; 2] = ["grapevine", "rose"];

    pub fn grapevine() -> Self {
        Species {
            name: "grapevine".to_string(),
            leaf: LeafModel::grape(),
            leaf_form: LeafForm::Simple,
            leaf_glyphs: Vec::new(),
            glyph_mix: 0.5,
            leaf_size: 0.64,
            leaf_spacing: 1.2,
            stem_leaf_spacing: 2.2,
            leaf_angle_deg: 55.0,
            leaf_angle_jitter_deg: 15.0,
            leaf_shape_jitter: 0.18,
            leaf_min: 0.5,
            fold_chance: 0.0,
            mirror_chance: 0.5,
            twist: 0.18,
            fruit: Some(FruitModel::default()),
            fruit_size: 0.42,
            fruit_at_scroll: 0.5,
            flower: None,
            flower_size: 0.0,
            flower_at_scroll: 0.0,
            bud_chance: 0.0,
            tendrils: true,
            tendril_width: 0.018,
            tendril_radius: 0.16,
            thorns: None,
            stalk_width: 0.03,
            spiral_turns: 1.1,
            spiral_turns_jitter: 0.2,
            spiral_fill: 0.85,
            branch_width: [0.85, 0.45],
        }
    }

    /// Dog rose on a briar: compound leaves, flat five-petal flowers,
    /// buds in the small gaps, thorns along every stem.
    pub fn rose() -> Self {
        Species {
            name: "rose".to_string(),
            leaf: LeafModel::ovate(),
            leaf_form: LeafForm::Compound { leaflets: 5, spread_deg: 48.0 },
            leaf_glyphs: Vec::new(),
            glyph_mix: 0.5,
            leaf_size: 0.62,
            leaf_spacing: 1.25,
            stem_leaf_spacing: 2.0,
            leaf_angle_deg: 48.0,
            leaf_angle_jitter_deg: 14.0,
            leaf_shape_jitter: 0.15,
            leaf_min: 0.5,
            fold_chance: 0.0,
            mirror_chance: 0.5,
            twist: 0.15,
            fruit: None,
            fruit_size: 0.0,
            fruit_at_scroll: 0.0,
            flower: Some(FlowerModel::rose()),
            flower_size: 0.5,
            flower_at_scroll: 0.65,
            bud_chance: 0.7,
            tendrils: false,
            tendril_width: 0.0,
            tendril_radius: 0.0,
            thorns: Some(ThornModel::default()),
            stalk_width: 0.032,
            spiral_turns: 1.0,
            spiral_turns_jitter: 0.2,
            spiral_fill: 0.85,
            branch_width: [0.85, 0.5],
        }
    }
}
