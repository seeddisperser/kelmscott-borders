use super::flower::FlowerModel;
use super::fruit::FruitModel;
use super::glyph::GlyphData;
use std::sync::OnceLock;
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
    /// Chance a leaf variant has one or two lobes turned over, showing
    /// their hatched underside.
    pub fold_chance: f64,
    /// Chance a leaf variant is seen side on, folded along its midrib.
    pub profile_chance: f64,
    /// Up to this fraction of a placed leaf's width is lost to
    /// foreshortening, as if it were turned away on its axis.
    pub foreshorten: f64,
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
    /// Authored flowers (see `GlyphData::kind`); used instead of `flower`
    /// when present.
    pub flower_glyphs: Vec<GlyphData>,
    /// Full-size flower diameter.
    pub flower_size: f64,
    /// Chance that a scroll ends in a flower.
    pub flower_at_scroll: f64,
    /// Chance a large void left after the leaves gets a flower.
    pub gap_flower_chance: f64,
    /// Chance a small void gets a bud rather than nothing.
    pub bud_chance: f64,

    pub tendrils: bool,
    /// Tendril stroke width and coil radius.
    pub tendril_width: f64,
    pub tendril_radius: f64,

    /// Smallest clear radius a gap tendril will curl into, fraction of `w`.
    pub tendril_min: f64,

    /// Chance a scroll branch (and, less often, a stretch of the main stem)
    /// has a thin stem winding round it, behind and in front by turns,
    /// before it breaks away into a curl.
    pub twine_chance: f64,
    /// Width of twining stems, fraction of `w`.
    pub twine_width: f64,
    /// Length of one full wind, fraction of `w`.
    pub twine_pitch: f64,
    /// Chance each open patch of ground gets a thin wandering stem
    /// (0 = none, 1 = as many as fit).
    pub vines: f64,

    pub thorns: Option<ThornModel>,

    /// Connecting stalk width for gap-filled parts.
    pub stalk_width: f64,

    pub spiral_turns: f64,
    pub spiral_turns_jitter: f64,
    /// Spiral entry radius as a fraction of the pocket's clear radius.
    pub spiral_fill: f64,
    /// Branch width at the root and at the tip, as fractions of stem width.
    pub branch_width: [f64; 2],

    /// Small mode: leaves traced from (or drawn like) Morris's narrow frame
    /// borders, long and narrow. When empty the ordinary leaves are used,
    /// stretched to `frame_aspect`.
    pub frame_glyphs: Vec<GlyphData>,
    /// Small mode: target leaf width as a fraction of its length.
    pub frame_aspect: f64,
    /// Small mode: how far a leaf curls along its length, radians; the
    /// curl follows the bend of the stem it grows from.
    pub frame_bend: f64,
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
            "grape-large" | "grapevine-kelmscott" | "kelmscott" => Some(Species::grapevine_kelmscott()),
            "grape-small" => Some(Species::grape_small()),
            "rose-large" => Some(Species::rose_large()),
            "rose-small" => Some(Species::rose_small()),
            "acanthus-large" | "acanthus-kelmscott" | "acanthus" => Some(Species::acanthus_kelmscott()),
            "acanthus-small" => Some(Species::acanthus_small()),
            _ => None,
        }
    }

    /// Built-in species. The `-large` and `-small` pairs are drawn from the
    /// Kelmscott Chaucer's wide borders and its narrow frames respectively;
    /// the playground switches mode to match.
    pub const NAMES: [&'static str; 8] = [
        "grapevine",
        "grape-large",
        "grape-small",
        "rose",
        "rose-large",
        "rose-small",
        "acanthus-large",
        "acanthus-small",
    ];

    /// Leaves traced from the Kelmscott Chaucer for a species, if any. A
    /// species set to use them (`glyph_mix` 1) is in reproduction mode.
    pub fn reproduction_glyphs(name: &str) -> Vec<GlyphData> {
        match name {
            "grapevine" | "grape" | "vine" | "grape-large" | "grape-small" | "grapevine-kelmscott" | "kelmscott" => kelmscott_vine_leaves(),
            "acanthus-kelmscott" | "acanthus" | "acanthus-large" => acanthus_library().0,
            "acanthus-small" => frame_leaves(),
            "rose-large" | "rose-small" => rose_library().0,
            _ => Vec::new(),
        }
    }

    /// The Knight's Tale border: Morris's acanthus fronds and the face-on
    /// and side-on flowers that end his scrolls, all traced from the page,
    /// on a dense lattice of fine stems. No fruit.
    pub fn acanthus_kelmscott() -> Self {
        let (leaves, flowers) = acanthus_library();
        Species {
            name: "acanthus-large".to_string(),
            leaf_glyphs: leaves,
            glyph_mix: 1.0,
            leaf_size: 1.15,
            stem_leaf_spacing: 1.1,
            leaf_angle_deg: 40.0,
            leaf_angle_jitter_deg: 20.0,
            leaf_min: 0.35,
            fold_chance: 0.0,
            profile_chance: 0.0,
            foreshorten: 0.15,
            twist: 0.12,
            fruit: None,
            fruit_size: 0.0,
            fruit_at_scroll: 0.0,
            flower: None,
            flower_glyphs: flowers,
            flower_size: 0.62,
            flower_at_scroll: 0.6,
            gap_flower_chance: 0.12,
            leaf_spacing: 0.6,
            bud_chance: 0.0,
            tendrils: true,
            tendril_width: 0.024,
            tendril_radius: 0.12,
            twine_chance: 0.9,
            twine_width: 0.03,
            vines: 1.0,
            ..Species::grapevine()
        }
    }

    /// Narrow-frame grape: the traced vine leaves, drawn long and narrow.
    pub fn grape_small() -> Self {
        Species {
            name: "grape-small".to_string(),
            frame_glyphs: kelmscott_vine_leaves(),
            frame_aspect: 0.5,
            frame_bend: 0.7,
            leaf_glyphs: kelmscott_vine_leaves(),
            glyph_mix: 1.0,
            leaf_size: 0.72,
            ..Species::grapevine()
        }
    }

    /// The briar in reproduction mode, as in the wide borders: Morris's own
    /// rose leaves and roses, face on and side on, traced from the page.
    pub fn rose_large() -> Self {
        let (leaves, flowers) = rose_library();
        Species {
            name: "rose-large".to_string(),
            leaf_glyphs: leaves,
            glyph_mix: 1.0,
            leaf_size: 1.0,
            leaf_spacing: 0.85,
            stem_leaf_spacing: 1.2,
            flower_glyphs: flowers,
            flower_size: 0.62,
            flower_at_scroll: 0.38,
            gap_flower_chance: 0.04,
            ..Species::rose()
        }
    }

    /// Narrow-frame rose: the same traced rose leaves drawn long and narrow,
    /// with the odd small rose in a bend.
    pub fn rose_small() -> Self {
        let (leaves, flowers) = rose_library();
        Species {
            name: "rose-small".to_string(),
            frame_glyphs: leaves.clone(),
            frame_aspect: 0.42,
            frame_bend: 0.7,
            leaf_glyphs: leaves,
            glyph_mix: 1.0,
            flower_glyphs: flowers,
            flower_size: 0.4,
            gap_flower_chance: 0.1,
            ..Species::rose()
        }
    }

    /// Narrow-frame acanthus: the fronds traced from the frame round a
    /// woodcut.
    pub fn acanthus_small() -> Self {
        Species { name: "acanthus-small".to_string(), frame_glyphs: frame_leaves(), frame_aspect: 0.5, frame_bend: 0.6, ..Species::acanthus_kelmscott() }
    }

    /// The grapevine in reproduction mode: every leaf is one of Morris's,
    /// traced from the woodcut, placed by the same growth rules.
    pub fn grapevine_kelmscott() -> Self {
        Species {
            name: "grape-large".to_string(),
            leaf_glyphs: kelmscott_vine_leaves(),
            glyph_mix: 1.0,
            // The traced leaves fill less of their length than procedural ones.
            leaf_size: 0.72,
            ..Species::grapevine()
        }
    }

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
            leaf_angle_jitter_deg: 18.0,
            leaf_shape_jitter: 0.18,
            leaf_min: 0.5,
            fold_chance: 0.35,
            profile_chance: 0.12,
            foreshorten: 0.3,
            mirror_chance: 0.5,
            twist: 0.22,
            fruit: Some(FruitModel::default()),
            fruit_size: 0.42,
            fruit_at_scroll: 0.5,
            flower: None,
            flower_glyphs: Vec::new(),
            flower_size: 0.0,
            flower_at_scroll: 0.0,
            gap_flower_chance: 1.0,
            bud_chance: 0.0,
            tendrils: true,
            tendril_width: 0.022,
            tendril_radius: 0.15,
            tendril_min: 0.05,
            twine_chance: 0.8,
            twine_width: 0.028,
            twine_pitch: 0.75,
            vines: 1.0,
            thorns: None,
            stalk_width: 0.03,
            spiral_turns: 1.7,
            spiral_turns_jitter: 0.2,
            spiral_fill: 0.97,
            branch_width: [1.0, 0.65],
            frame_glyphs: Vec::new(),
            frame_aspect: 0.4,
            frame_bend: 0.8,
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
            fold_chance: 0.3,
            profile_chance: 0.0,
            foreshorten: 0.2,
            mirror_chance: 0.5,
            twist: 0.18,
            fruit: None,
            fruit_size: 0.0,
            fruit_at_scroll: 0.0,
            flower: Some(FlowerModel::rose()),
            flower_glyphs: Vec::new(),
            flower_size: 0.46,
            flower_at_scroll: 0.55,
            gap_flower_chance: 1.0,
            bud_chance: 0.7,
            tendrils: false,
            tendril_width: 0.0,
            tendril_radius: 0.0,
            tendril_min: 0.05,
            twine_chance: 0.6,
            twine_width: 0.026,
            twine_pitch: 0.8,
            vines: 0.7,
            thorns: Some(ThornModel::default()),
            stalk_width: 0.032,
            spiral_turns: 1.6,
            spiral_turns_jitter: 0.2,
            spiral_fill: 0.97,
            branch_width: [1.0, 0.65],
            frame_glyphs: Vec::new(),
            frame_aspect: 0.4,
            frame_bend: 0.8,
        }
    }
}

/// Vine leaves traced from the Kelmscott Chaucer border with `kelm trace`.
pub fn kelmscott_vine_leaves() -> Vec<GlyphData> {
    #[derive(Deserialize)]
    struct Library {
        leaves: Vec<GlyphData>,
    }
    static LIB: OnceLock<Vec<GlyphData>> = OnceLock::new();
    LIB.get_or_init(|| {
        serde_json::from_str::<Library>(include_str!("../../assets/kelmscott-vine-leaves.json"))
            .map(|l| l.leaves)
            .unwrap_or_default()
    })
    .clone()
}

/// Acanthus leaves and flowers traced from the Knight's Tale opening.
pub fn acanthus_library() -> (Vec<GlyphData>, Vec<GlyphData>) {
    #[derive(Deserialize)]
    struct Library {
        leaves: Vec<GlyphData>,
        flowers: Vec<GlyphData>,
    }
    static LIB: OnceLock<(Vec<GlyphData>, Vec<GlyphData>)> = OnceLock::new();
    LIB.get_or_init(|| {
        serde_json::from_str::<Library>(include_str!("../../assets/kelmscott-acanthus.json"))
            .map(|l| (l.leaves, l.flowers))
            .unwrap_or_default()
    })
    .clone()
}

/// Elongated acanthus fronds traced from the narrow frame round the woodcut
/// on KCO 28 (`scripts/trace-frame.sh`).
pub fn frame_leaves() -> Vec<GlyphData> {
    #[derive(Deserialize)]
    struct Library {
        leaves: Vec<GlyphData>,
    }
    static LIB: OnceLock<Vec<GlyphData>> = OnceLock::new();
    LIB.get_or_init(|| {
        serde_json::from_str::<Library>(include_str!("../../assets/kelmscott-frame-leaves.json")).map(|l| l.leaves).unwrap_or_default()
    })
    .clone()
}

/// Rose leaves and roses (face on and side on) traced from the wide borders
/// of KCO 28 (`scripts/trace-roses.sh`).
pub fn rose_library() -> (Vec<GlyphData>, Vec<GlyphData>) {
    #[derive(Deserialize)]
    struct Library {
        leaves: Vec<GlyphData>,
        flowers: Vec<GlyphData>,
    }
    static LIB: OnceLock<(Vec<GlyphData>, Vec<GlyphData>)> = OnceLock::new();
    LIB.get_or_init(|| {
        serde_json::from_str::<Library>(include_str!("../../assets/kelmscott-rose.json")).map(|l| (l.leaves, l.flowers)).unwrap_or_default()
    })
    .clone()
}
