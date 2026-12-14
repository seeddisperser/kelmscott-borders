import { Pane, FolderApi } from "tweakpane";
import init, { generate_svg, default_spec_json, species_json, species_names, reproduction_glyphs_json } from "./wasm/kelm_wasm.js";

type Margins = { top: number; right: number; bottom: number; left: number };
type Spec = {
  width: number;
  height: number;
  margins: Margins;
  seed: number;
  style: Record<string, number | string>;
  species: Record<string, any>;
  tier?: string;
  debug: boolean;
};
type Ui = { margin: number; bottomRatio: number; species: string; reproduction: boolean; grow: boolean; tier: string };

/** A saved tuning: everything but the frame size. */
type Preset = {
  version: 1;
  ui: Ui;
  seed: number;
  style: Spec["style"];
  species: Spec["species"];
};

const STORE = "kelm-presets";
const LAST = "kelm-last";

const frame = document.getElementById("frame")!;
const borderEl = document.getElementById("border")!;
const content = document.getElementById("content")!;
const panel = document.getElementById("panel")!;

await init();

const defaults: Spec = JSON.parse(default_spec_json());
const spec: Spec = structuredClone(defaults);
// Playground uses one margin unit and derives the book proportion from it.
const ui: Ui = { margin: 72, bottomRatio: 1.4, species: new URLSearchParams(location.search).get("species") ?? "grapevine", reproduction: false, grow: true, tier: "auto" };
const speciesOptions = Object.fromEntries(species_names().split(",").map((n) => [n, n]));
spec.species = JSON.parse(species_json(ui.species));
syncReproduction();

/** Reproduction mode: every leaf is one traced from the Kelmscott Chaucer. */
function syncReproduction() {
  ui.reproduction = (spec.species.leaf_glyphs?.length ?? 0) > 0 && spec.species.glyph_mix > 0;
}

function setReproduction(on: boolean): boolean {
  if (!on) {
    spec.species.glyph_mix = 0;
    spec.species.leaf_glyphs = [];
    return true;
  }
  const glyphs = JSON.parse(reproduction_glyphs_json(spec.species.name ?? ui.species));
  if (!glyphs.length) return false;
  spec.species.leaf_glyphs = glyphs;
  spec.species.glyph_mix = 1;
  return true;
}

const stats = document.createElement("div");
stats.id = "stats";

function applyMargins() {
  const m = ui.margin;
  spec.margins = { top: m, right: m, bottom: m * ui.bottomRatio, left: m };
  spec.tier = ui.tier ?? "auto";
}

let raf = 0;
/** Render the border. `animated` grows it in when animation is switched on;
 *  tweaks and drags render still so they stay responsive. */
function render(animated = false) {
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(() => {
    const r = frame.getBoundingClientRect();
    spec.width = Math.round(r.width);
    spec.height = Math.round(r.height);
    applyMargins();
    const grow = animated && ui.grow;
    const t0 = performance.now();
    let svg = "";
    try {
      svg = generate_svg(JSON.stringify({ ...spec, style: { ...spec.style, animate: grow } }));
    } catch (e) {
      stats.textContent = String(e);
      return;
    }
    const t1 = performance.now();
    borderEl.innerHTML = svg;
    const t2 = performance.now();
    const m = spec.margins;
    content.style.top = `${m.top}px`;
    content.style.left = `${m.left}px`;
    content.style.width = `${spec.width - m.left - m.right}px`;
    content.style.height = `${spec.height - m.top - m.bottom}px`;
    const waves = borderEl.querySelector("svg")?.getAttribute("data-half-waves") ?? "";
    const summary =
      `size      ${spec.width} × ${spec.height}\n` +
      `generate  ${(t1 - t0).toFixed(2)} ms\n` +
      `dom       ${(t2 - t1).toFixed(2)} ms\n` +
      `svg bytes ${svg.length}\n` +
      `half-waves ${waves} (T,R,B,L)`;
    stats.textContent = summary + (grow ? "\ngrowing…" : "");
    saveLast();
    // A growing border would rasterise mid-growth; measure the still one.
    if (grow) return;
    measureCoverage(svg, spec).then((c) => {
      stats.textContent = summary + `\ncoverage  ${(c * 100).toFixed(1)}% paper in band`;
    });
  });
}

/** Rasterise the SVG and count paper pixels inside the band. */
async function measureCoverage(svg: string, s: Spec): Promise<number> {
  const w = Math.max(1, Math.round(s.width));
  const h = Math.max(1, Math.round(s.height));
  const img = new Image();
  const url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  await new Promise<void>((ok, err) => {
    img.onload = () => ok();
    img.onerror = () => err(new Error("svg load"));
    img.src = url;
  });
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d")!;
  ctx.drawImage(img, 0, 0, w, h);
  URL.revokeObjectURL(url);
  const data = ctx.getImageData(0, 0, w, h).data;
  const m = s.margins;
  const inner = { x0: m.left, y0: m.top, x1: s.width - m.right, y1: s.height - m.bottom };
  let paper = 0;
  let total = 0;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      if (x >= inner.x0 && x < inner.x1 && y >= inner.y0 && y < inner.y1) continue;
      const i = (y * w + x) * 4;
      const lum = 0.299 * data[i] + 0.587 * data[i + 1] + 0.114 * data[i + 2];
      total++;
      if (lum > 128) paper++;
    }
  }
  return total ? paper / total : 0;
}

// ---------------------------------------------------------------- presets

function currentPreset(): Preset {
  return { version: 1, ui: { ...ui }, seed: spec.seed, style: structuredClone(spec.style), species: structuredClone(spec.species) };
}

function loadPresets(): Record<string, Preset> {
  try {
    return JSON.parse(localStorage.getItem(STORE) ?? "{}");
  } catch {
    return {};
  }
}

function storePresets(all: Record<string, Preset>) {
  localStorage.setItem(STORE, JSON.stringify(all));
}

/** Apply a preset over the built-in defaults, so presets saved before a
 *  parameter existed still load and pick up its default. */
function applyPreset(p: Preset) {
  Object.assign(ui, p.ui);
  spec.seed = p.seed ?? spec.seed;
  spec.style = { ...defaults.style, ...p.style };
  const base = JSON.parse(species_json(speciesOptions[p.species?.name] ? p.species.name : ui.species));
  spec.species = deepMerge(base, p.species ?? {});
  syncReproduction();
  rebuildControls();
  render();
}

function deepMerge(base: any, over: any): any {
  if (Array.isArray(over) || typeof over !== "object" || over === null) return over;
  if (typeof base !== "object" || base === null || Array.isArray(base)) return structuredClone(over);
  const out: any = { ...base };
  for (const [k, v] of Object.entries(over)) out[k] = deepMerge(base[k], v);
  return out;
}

let lastTimer = 0;
function saveLast() {
  clearTimeout(lastTimer);
  lastTimer = window.setTimeout(() => localStorage.setItem(LAST, JSON.stringify(currentPreset())), 300);
}

function download(name: string, text: string, type = "application/json") {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([text], { type }));
  a.download = name;
  a.click();
  URL.revokeObjectURL(a.href);
}

// ---------------------------------------------------------------- controls

const pane = new Pane({ container: panel, title: "kelm" });

const presetFolder = pane.addFolder({ title: "presets", expanded: true });
const presetState = { name: "my tuning", saved: "" };
presetFolder.addBinding(presetState, "name");
let savedList: ReturnType<FolderApi["addBinding"]> | null = null;
function rebuildSavedList() {
  savedList?.dispose();
  const names = Object.keys(loadPresets()).sort();
  if (!names.includes(presetState.saved)) presetState.saved = names[0] ?? "";
  savedList = presetFolder.addBinding(presetState, "saved", {
    label: "saved",
    options: names.length ? Object.fromEntries(names.map((n) => [n, n])) : { "(none)": "" },
    index: 1,
  });
  savedList.on("change", () => {
    if (presetState.saved) presetState.name = presetState.saved;
    pane.refresh();
  });
}
rebuildSavedList();
presetFolder.addButton({ title: "save" }).on("click", () => {
  const name = presetState.name.trim();
  if (!name) return;
  const all = loadPresets();
  all[name] = currentPreset();
  storePresets(all);
  presetState.saved = name;
  rebuildSavedList();
});
presetFolder.addButton({ title: "load" }).on("click", () => {
  const p = loadPresets()[presetState.saved];
  if (p) applyPreset(p);
});
presetFolder.addButton({ title: "delete" }).on("click", () => {
  const all = loadPresets();
  if (!presetState.saved || !all[presetState.saved]) return;
  if (!confirm(`Delete preset "${presetState.saved}"?`)) return;
  delete all[presetState.saved];
  storePresets(all);
  rebuildSavedList();
});
presetFolder.addButton({ title: "reset to species default" }).on("click", () => {
  spec.style = structuredClone(defaults.style);
  spec.species = JSON.parse(species_json(ui.species));
  syncReproduction();
  rebuildControls();
  render();
});
presetFolder.addButton({ title: "export current (json)" }).on("click", () => {
  const name = presetState.name.trim() || "kelm";
  download(`${name.replace(/[^\w-]+/g, "_")}.kelm.json`, JSON.stringify(currentPreset(), null, 2));
});
presetFolder.addButton({ title: "export all saved" }).on("click", () => {
  download("kelm-presets.json", JSON.stringify(loadPresets(), null, 2));
});
const fileInput = document.createElement("input");
fileInput.type = "file";
fileInput.accept = ".json,application/json";
fileInput.addEventListener("change", async () => {
  const file = fileInput.files?.[0];
  fileInput.value = "";
  if (!file) return;
  try {
    const data = JSON.parse(await file.text());
    const all = loadPresets();
    if (data.version === 1) {
      // One preset: store it under its file name and apply it.
      const name = file.name.replace(/\.kelm\.json$|\.json$/, "");
      all[name] = data;
      presetState.name = presetState.saved = name;
      storePresets(all);
      rebuildSavedList();
      applyPreset(data);
    } else {
      Object.assign(all, data);
      storePresets(all);
      rebuildSavedList();
    }
  } catch (e) {
    alert(`Could not import: ${e}`);
  }
});
presetFolder.addButton({ title: "import json…" }).on("click", () => fileInput.click());

pane
  .addBinding(ui, "tier", { label: "mode", options: { "auto (by width)": "auto", "large (spirals)": "scroll", "small (wave)": "wave", rules: "rules" } })
  .on("change", () => render());
pane.addBinding(ui, "species", { options: speciesOptions }).on("change", () => {
  spec.species = JSON.parse(species_json(ui.species));
  // The -large and -small species belong to a mode: switch to it.
  if (ui.species.endsWith("-large")) ui.tier = "scroll";
  else if (ui.species.endsWith("-small")) ui.tier = "wave";
  pane.refresh();
  syncReproduction();
  rebuildControls();
  render(true);
});
pane.addBinding(ui, "reproduction", { label: "reproduction leaves" }).on("change", (ev) => {
  if (!setReproduction(ev.value)) {
    ui.reproduction = false;
    stats.textContent = `No traced leaves for ${ui.species} yet.`;
    pane.refresh();
    return;
  }
  rebuildControls();
  render();
});
pane.addBinding(spec, "seed", { min: 0, max: 9999, step: 1 }).on("change", () => render());
pane.addBinding(ui, "margin", { min: 12, max: 240, step: 1 }).on("change", () => render());
pane.addBinding(ui, "bottomRatio", { min: 1, max: 2.5, step: 0.05 }).on("change", () => render());
pane.addBinding(spec, "debug").on("change", () => render());

type Range = [string, number, number, number];

const styleRanges: Range[] = [
  ["wave_length", 0.5, 2.5, 0.01],
  ["amplitude", 0.0, 0.95, 0.01],
  ["wave_jitter", 0.0, 0.4, 0.01],
  ["stem_width", 0.01, 0.2, 0.002],
  ["stem_core", 0.0, 0.8, 0.01],
  ["halo", 0.0, 0.06, 0.001],
  ["animate_seconds", 0.5, 12, 0.1],
  ["gutter", 0.0, 0.2, 0.005],
  ["outer_rule_inset", 0.0, 0.2, 0.005],
  ["inner_rule_inset", 0.0, 0.2, 0.005],
  ["outer_rule_width", 0.0, 0.05, 0.001],
  ["inner_rule_width", 0.0, 0.05, 0.001],
];
const largeRanges: Range[] = [
  ["wave_length", 0.5, 2.5, 0.01],
  ["amplitude", 0, 0.95, 0.01],
  ["braid_below", 0, 1, 0.02],
];
const waveRanges: Range[] = [
  ["wave_below_px", 0, 120, 1],
  ["rules_below_px", 0, 40, 1],
  ["wave_tier_length", 0.5, 3, 0.01],
  ["wave_tier_amplitude", 0, 0.95, 0.01],
  ["wave_tier_leaf", 0.5, 3.5, 0.02],
  ["wave_tier_accent", 0, 1, 0.05],
  ["wave_tier_fill", 0, 1, 0.02],
  ["wave_tier_gutter", 0, 1, 0.05],
  ["wave_tier_pairs", 0, 1, 0.05],
];
const plantRanges: Range[] = [
  ["spiral_fill", 0.3, 1, 0.01],
  ["spiral_turns", 0.5, 3, 0.05],
  ["frame_aspect", 0.15, 0.9, 0.01],
  ["frame_bend", 0, 1.8, 0.02],
  ["leaf_size", 0.2, 1.2, 0.01],
  ["leaf_spacing", 0.5, 3, 0.05],
  ["stem_leaf_spacing", 0.5, 4, 0.05],
  ["leaf_shape_jitter", 0, 0.5, 0.01],
  ["glyph_mix", 0, 1, 0.05],
  ["fold_chance", 0, 1, 0.05],
  ["profile_chance", 0, 1, 0.05],
  ["foreshorten", 0, 0.7, 0.01],
  ["mirror_chance", 0, 1, 0.05],
  ["twist", 0, 0.5, 0.01],
  ["fruit_size", 0, 0.8, 0.01],
  ["fruit_at_scroll", 0, 1, 0.05],
  ["flower_size", 0, 0.9, 0.01],
  ["flower_at_scroll", 0, 1, 0.05],
  ["bud_chance", 0, 1, 0.05],
];
const stemRanges: Range[] = [
  ["vines", 0, 1, 0.05],
  ["twine_chance", 0, 1, 0.05],
  ["twine_width", 0, 0.08, 0.001],
  ["twine_pitch", 0.3, 2, 0.01],
  ["tendril_width", 0, 0.06, 0.001],
  ["tendril_radius", 0, 0.3, 0.005],
  ["tendril_min", 0.02, 0.2, 0.005],
];
const leafRanges: Range[] = [
  ["serration", 0, 0.2, 0.002],
  ["serration_freq", 6, 80, 1],
  ["tooth_sharp", 0.05, 0.5, 0.01],
  ["tooth_jitter", 0, 1, 0.01],
  ["asymmetry", 0, 0.6, 0.01],
  ["lobe_depth", 0, 0.8, 0.01],
  ["sinus_width", 0.08, 0.6, 0.01],
  ["lobe_point", 0, 0.4, 0.01],
  ["aspect", 0.3, 1.4, 0.01],
  ["vein_width", 0, 0.06, 0.001],
];
const fruitRanges: Range[] = [
  ["rows", 2, 10, 1],
  ["top_width", 1, 6, 1],
  ["row_pitch", 1, 3, 0.05],
  ["berry_pitch", 1, 3, 0.05],
  ["jitter", 0, 0.6, 0.01],
  ["drop_chance", 0, 0.8, 0.05],
  ["shade", 0, 0.4, 0.01],
];

function bindAll(folder: FolderApi, target: Record<string, any> | null | undefined, ranges: Range[]) {
  if (!target) return;
  for (const [key, min, max, step] of ranges) {
    if (typeof target[key] !== "number") continue;
    folder.addBinding(target, key, { min, max, step }).on("change", () => render());
  }
}

// Species objects are replaced on load, so their folders are rebuilt to
// bind to the new objects rather than refreshed.
let dynamic: FolderApi[] = [];
function rebuildControls() {
  for (const f of dynamic) f.dispose();
  const expanded = (title: string, fallback: boolean) => dynamic.find((f) => f.title === title)?.expanded ?? fallback;
  dynamic = [];
  const style = pane.addFolder({ title: "style", expanded: expanded("style", false) });
  bindAll(style, spec.style, styleRanges);
  style.addBinding(spec.style, "ink").on("change", () => render());
  style.addBinding(spec.style, "paper").on("change", () => render());
  dynamic.push(style);

  const large = pane.addFolder({ title: "large mode (spirals, braided narrow sides)", expanded: expanded("large mode", true) });
  bindAll(large, spec.style, largeRanges);
  dynamic.push(large);

  const wave = pane.addFolder({ title: "small mode (narrow bands)", expanded: expanded("small mode (narrow bands)", true) });
  bindAll(wave, spec.style, waveRanges);
  dynamic.push(wave);

  const plant = pane.addFolder({ title: "plant", expanded: expanded("plant", true) });
  bindAll(plant, spec.species, plantRanges);
  dynamic.push(plant);

  const stems = pane.addFolder({ title: "fine stems", expanded: expanded("fine stems", true) });
  bindAll(stems, spec.species, stemRanges);
  dynamic.push(stems);

  const leaf = pane.addFolder({ title: "leaf shape", expanded: expanded("leaf shape", false) });
  bindAll(leaf, spec.species.leaf, leafRanges);
  dynamic.push(leaf);

  if (spec.species.fruit) {
    const fruit = pane.addFolder({ title: "fruit", expanded: expanded("fruit", false) });
    bindAll(fruit, spec.species.fruit, fruitRanges);
    fruit.addBinding(spec.species.fruit, "bracts").on("change", () => render());
    dynamic.push(fruit);
  }
  pane.refresh();
}

pane.addBinding(ui, "grow", { label: "grow in" }).on("change", (ev) => render(ev.value));
pane.addButton({ title: "replay growth" }).on("click", () => render(true));
pane.addButton({ title: "random seed" }).on("click", () => {
  spec.seed = Math.floor(Math.random() * 10000);
  pane.refresh();
  render();
});
pane.addButton({ title: "download svg" }).on("click", () => {
  download(`kelm-${spec.width}x${spec.height}-${spec.seed}.svg`, borderEl.innerHTML, "image/svg+xml");
});
panel.appendChild(stats);

// Restore the last session's tuning, if any.
const last = localStorage.getItem(LAST);
if (last && !new URLSearchParams(location.search).has("species")) {
  try {
    applyPreset(JSON.parse(last));
  } catch {
    rebuildControls();
  }
} else {
  rebuildControls();
}

// Grow in on load; resizes reflow the border without animating.
let lastSize = "";
new ResizeObserver(() => {
  const r = frame.getBoundingClientRect();
  const size = `${Math.round(r.width)}x${Math.round(r.height)}`;
  if (size === lastSize) return;
  const first = lastSize === "";
  lastSize = size;
  if (!first) render();
}).observe(frame);
render(true);
