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
