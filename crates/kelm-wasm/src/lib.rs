//! wasm-bindgen surface for the browser. JSON in, SVG string out.

use kelm_core::BorderSpec;
use wasm_bindgen::prelude::*;

/// Generate SVG markup for a border. `spec_json` is a `BorderSpec`; any
/// omitted field takes its default.
#[wasm_bindgen]
pub fn generate_svg(spec_json: &str) -> Result<String, JsError> {
    let spec: BorderSpec = serde_json::from_str(spec_json).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(kelm_core::render_svg(&spec))
}

/// Generate SVG markup for a filled panel (a rectangle covered in foliage,
/// where a woodcut would sit). `spec_json` is a `panel::PanelSpec`.
#[wasm_bindgen]
pub fn generate_panel_svg(spec_json: &str) -> Result<String, JsError> {
    let spec: kelm_core::panel::PanelSpec = serde_json::from_str(spec_json).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(kelm_core::panel::render_svg(&spec))
}

/// The default spec as JSON, so the playground can build its controls from it.
#[wasm_bindgen]
pub fn default_spec_json() -> String {
    serde_json::to_string_pretty(&BorderSpec::default()).unwrap()
}

/// A built-in species as JSON, for building controls or as a template.
#[wasm_bindgen]
pub fn species_json(name: &str) -> Result<String, JsError> {
    let s = kelm_core::plant::species::Species::by_name(name)
        .ok_or_else(|| JsError::new(&format!("unknown species {name}")))?;
    Ok(serde_json::to_string(&s).unwrap())
}

/// Names of the built-in species, comma separated.
#[wasm_bindgen]
pub fn species_names() -> String {
    kelm_core::plant::species::Species::NAMES.join(",")
}

/// Leaves traced from the Kelmscott Chaucer for a species, as a JSON array
/// of authored glyphs ("[]" when there are none). Put them in
/// `leaf_glyphs` with `glyph_mix` 1 for reproduction mode.
#[wasm_bindgen]
pub fn reproduction_glyphs_json(name: &str) -> String {
    serde_json::to_string(&kelm_core::plant::species::Species::reproduction_glyphs(name)).unwrap()
}
