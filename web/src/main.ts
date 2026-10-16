import { Pane } from "tweakpane";
import init, { generate_svg, default_spec_json, species_json, species_names } from "./wasm/kelm_wasm.js";

type Margins = { top: number; right: number; bottom: number; left: number };
type Spec = {
  width: number;
  height: number;
  margins: Margins;
  seed: number;
  style: Record<string, number | string>;
  species: Record<string, unknown>;
  debug: boolean;
};

const frame = document.getElementById("frame")!;
const borderEl = document.getElementById("border")!;
const content = document.getElementById("content")!;
const panel = document.getElementById("panel")!;

await init();

const spec: Spec = JSON.parse(default_spec_json());
// Playground uses one margin unit and derives the book proportion from it.
const ui = { margin: 72, bottomRatio: 1.4, species: new URLSearchParams(location.search).get("species") ?? "grapevine" };
const speciesOptions = Object.fromEntries(species_names().split(",").map((n) => [n, n]));
if (ui.species !== "grapevine") spec.species = JSON.parse(species_json(ui.species));

const stats = document.createElement("div");
stats.id = "stats";

function applyMargins() {
  const m = ui.margin;
  spec.margins = { top: m, right: m, bottom: m * ui.bottomRatio, left: m };
}

let raf = 0;
function render() {
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(() => {
    const r = frame.getBoundingClientRect();
    spec.width = Math.round(r.width);
    spec.height = Math.round(r.height);
    applyMargins();
    const t0 = performance.now();
    let svg = "";
    try {
      svg = generate_svg(JSON.stringify(spec));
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
    stats.textContent = summary;
    measureCoverage(svg, spec).then((c) => {
      stats.textContent = summary + `\ncoverage  ${(c * 100).toFixed(1)}% paper in band`;
    });
  });
}

/** Rasterise the SVG at half scale and count paper pixels inside the band. */
async function measureCoverage(svg: string, s: Spec): Promise<number> {
  const scale = 1;
  const w = Math.max(1, Math.round(s.width * scale));
  const h = Math.max(1, Math.round(s.height * scale));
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
  const inner = { x0: m.left * scale, y0: m.top * scale, x1: (s.width - m.right) * scale, y1: (s.height - m.bottom) * scale };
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

const pane = new Pane({ container: panel, title: "kelm" });
pane.addBinding(ui, "species", { options: speciesOptions }).on("change", () => {
  spec.species = JSON.parse(species_json(ui.species));
  plant.refresh();
  render();
});
pane.addBinding(spec, "seed", { min: 0, max: 9999, step: 1 }).on("change", render);
pane.addBinding(ui, "margin", { min: 12, max: 240, step: 1 }).on("change", render);
pane.addBinding(ui, "bottomRatio", { min: 1, max: 2.5, step: 0.05 }).on("change", render);
pane.addBinding(spec, "debug").on("change", render);

const style = pane.addFolder({ title: "style", expanded: true });
const numeric: Array<[string, number, number, number]> = [
  ["wave_length", 0.5, 2.5, 0.01],
  ["amplitude", 0.0, 0.95, 0.01],
  ["wave_jitter", 0.0, 0.4, 0.01],
  ["stem_width", 0.01, 0.2, 0.002],
  ["stem_core", 0.0, 0.8, 0.01],
  ["gutter", 0.0, 0.2, 0.005],
  ["outer_rule_inset", 0.0, 0.2, 0.005],
  ["inner_rule_inset", 0.0, 0.2, 0.005],
  ["outer_rule_width", 0.0, 0.05, 0.001],
  ["inner_rule_width", 0.0, 0.05, 0.001],
];
for (const [key, min, max, step] of numeric) {
  style.addBinding(spec.style, key, { min, max, step }).on("change", render);
}
style.addBinding(spec.style, "ink").on("change", render);
style.addBinding(spec.style, "paper").on("change", render);

const plant = pane.addFolder({ title: "plant", expanded: true });
const plantNumeric: Array<[string, number, number, number]> = [
  ["leaf_size", 0.2, 1.2, 0.01],
  ["leaf_spacing", 0.5, 3, 0.05],
  ["stem_leaf_spacing", 0.5, 4, 0.05],
  ["leaf_shape_jitter", 0, 0.5, 0.01],
  ["fold_chance", 0, 1, 0.05],
  ["mirror_chance", 0, 1, 0.05],
  ["twist", 0, 0.5, 0.01],
  ["fruit_size", 0, 0.8, 0.01],
  ["fruit_at_scroll", 0, 1, 0.05],
  ["flower_size", 0, 0.9, 0.01],
  ["flower_at_scroll", 0, 1, 0.05],
  ["bud_chance", 0, 1, 0.05],
];
for (const [key, min, max, step] of plantNumeric) {
  plant.addBinding(spec.species as Record<string, number>, key, { min, max, step }).on("change", render);
}

pane.addButton({ title: "random seed" }).on("click", () => {
  spec.seed = Math.floor(Math.random() * 10000);
  pane.refresh();
  render();
});
pane.addButton({ title: "download svg" }).on("click", () => {
  const svg = borderEl.innerHTML;
  const blob = new Blob([svg], { type: "image/svg+xml" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = `kelm-${spec.width}x${spec.height}-${spec.seed}.svg`;
  a.click();
  URL.revokeObjectURL(a.href);
});
panel.appendChild(stats);

new ResizeObserver(render).observe(frame);
render();
