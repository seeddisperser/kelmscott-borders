/// <reference types="vite/client" />
// The IDE as illuminated manuscript: a static mock of a multipane editor in
// which every pane is a page with its own <kelm-border>. The panes resize
// from the gutters between them and each border regrows to fit.
import init, { generate_svg, species_json } from "./wasm/kelm_wasm.js";
import { registerKelmBorder } from "../packages/kelm-border/src/index";
import stemSrc from "../../crates/kelm-core/src/stem.rs?raw";
import occupancySrc from "../../crates/kelm-core/src/occupancy.rs?raw";
import scrollSrc from "../../crates/kelm-core/src/scroll.rs?raw";
import grapevineSrc from "../../species/grapevine.json?raw";

type Lang = "rust" | "json";
type File = { path: string; src: string; lang: Lang };

const FILES: File[] = [
  { path: "crates/kelm-core/src/stem.rs", src: stemSrc, lang: "rust" },
  { path: "crates/kelm-core/src/scroll.rs", src: scrollSrc, lang: "rust" },
  { path: "crates/kelm-core/src/occupancy.rs", src: occupancySrc, lang: "rust" },
  { path: "species/grapevine.json", src: grapevineSrc, lang: "json" },
];

/** A file tree to show around the real files; only the real ones open. */
const TREE = [
  "crates/",
  "  kelm-cli/",
  "  kelm-core/",
  "    assets/",
  "    src/",
  "      plant/",
  "      curve.rs",
  "      geom.rs",
  "      lib.rs",
  "      occupancy.rs",
  "      place.rs",
  "      scroll.rs",
  "      stem.rs",
  "      svg.rs",
  "  kelm-wasm/",
  "species/",
  "  grapevine.json",
  "  rose.json",
  "web/",
  "Cargo.toml",
  "README.md",
];

const RUST_KW = new Set(
  "as break const continue crate else enum false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while dyn".split(" "),
);

function esc(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

/** Just enough highlighting to rubricate: keywords red, types blue. */
function highlight(line: string, lang: Lang): string {
  const re =
    lang === "rust"
      ? /(\/\/.*$)|("(?:[^"\\]|\\.)*")|\b(\d[\d_.]*(?:f64|usize|u64)?)\b|\b([A-Za-z_]\w*)\b/g
      : /(\/\/.*$)|("(?:[^"\\]|\\.)*")(\s*:)?|\b(-?\d[\d.e-]*)\b|\b(true|false|null)\b/g;
  let out = "";
  let last = 0;
  for (let m; (m = re.exec(line)); ) {
    out += esc(line.slice(last, m.index));
    last = m.index + m[0].length;
    if (m[1]) out += `<span class="tok-com">${esc(m[1])}</span>`;
    else if (lang === "json") {
      if (m[2]) out += `<span class="${m[3] ? "tok-key" : "tok-str"}">${esc(m[2])}</span>${m[3] ?? ""}`;
      else if (m[4]) out += `<span class="tok-num">${m[4]}</span>`;
      else out += `<span class="tok-kw">${m[5]}</span>`;
    } else if (m[2]) out += `<span class="tok-str">${esc(m[2])}</span>`;
    else if (m[3]) out += `<span class="tok-num">${m[3]}</span>`;
    else {
      const w = m[4];
      out += RUST_KW.has(w) ? `<span class="tok-kw">${w}</span>` : /^[A-Z]/.test(w) ? `<span class="tok-ty">${w}</span>` : w;
    }
  }
  return out + esc(line.slice(last));
}

/** Top-level items for the outline pane. */
function outline(f: File): [string, string][] {
  if (f.lang === "json") {
    return [...f.src.matchAll(/^ {2}"(\w+)":/gm)].map((m) => ["key", m[1]]);
  }
  return [...f.src.matchAll(/^(?:pub )?(fn|struct|enum|impl|const|mod)\s+([\w<>]+)/gm)].map((m) => [m[1], m[2]]);
}

const $ = (id: string) => document.getElementById(id)!;
let open: File[] = [FILES[0], FILES[3]];
let active = FILES[0];
const caret = { line: 1, col: 0 };

function renderTabs() {
  $("tabs").innerHTML = "";
  for (const f of open) {
    const b = document.createElement("button");
    b.textContent = f.path.split("/").pop()!;
    b.className = f === active ? "active" : "";
    b.onclick = () => show(f);
    $("tabs").append(b);
  }
}

function renderCode() {
  const lines = active.src.replace(/\n$/, "").split("\n");
  caret.line = Math.min(caret.line, lines.length);
  $("code").innerHTML = lines
    .map((l, i) => {
      const n = i + 1;
      let body = highlight(l, active.lang);
      if (n === caret.line) {
        // Put the caret after the first `caret.col` characters of plain text.
        body = highlight(l.slice(0, caret.col), active.lang) + '<span class="caret"></span>' + highlight(l.slice(caret.col), active.lang);
      }
      return `<div class="line${n === caret.line ? " current" : ""}" data-n="${n}"><span class="ln">${n}</span><span>${body || " "}</span></div>`;
    })
    .join("");
  $("status-pos").textContent = `Ln ${caret.line}, Col ${caret.col + 1}`;
  $("status-lang").textContent = active.lang === "rust" ? "Rust" : "JSON";
  $("title-file").textContent = active.path.split("/").pop()!;
}

function renderTree() {
  $("tree").innerHTML = "";
  let dir: string[] = [];
  for (const entry of TREE) {
    const depth = (entry.length - entry.trimStart().length) / 2;
    const name = entry.trim();
    dir = dir.slice(0, depth);
    const li = document.createElement("li");
    li.style.paddingLeft = `${6 + depth * 14}px`;
    if (name.endsWith("/")) {
      li.className = "dir";
      li.textContent = `▾ ${name.slice(0, -1)}`;
      dir.push(name.slice(0, -1));
    } else {
      const path = [...dir, name].join("/");
      const f = FILES.find((x) => x.path === path);
      li.className = "file" + (f === active ? " active" : "");
      li.textContent = `  ${name}`;
      if (f) li.onclick = () => show(f);
      else li.style.opacity = "0.6";
    }
    $("tree").append(li);
  }
}

function renderOutline() {
  $("outline").innerHTML = outline(active)
    .map(([k, n]) => `<li><span class="kind">${k}</span>${esc(n)}</li>`)
    .join("");
}

function show(f: File) {
  if (!open.includes(f)) open = [...open, f];
  active = f;
  caret.line = 1;
  caret.col = 0;
  renderTabs();
  renderCode();
  renderTree();
  renderOutline();
}

$("code").addEventListener("click", (e) => {
  const line = (e.target as HTMLElement).closest<HTMLElement>(".line");
  if (!line) return;
  caret.line = Number(line.dataset.n);
  caret.col = (line.textContent ?? "").length - String(caret.line).length;
  renderCode();
});

const TERM = [
  `<span class="prompt">❦ floral-border</span> cargo test -p kelm-core`,
  `   Compiling kelm-core v0.1.0`,
  `    Finished test profile [unoptimized + debuginfo] in 4.12s`,
  `     Running unittests src/lib.rs`,
  `running 35 tests`,
  `test stem::tests::quarters_grow_from_two_origins ... <span class="ok">ok</span>`,
  `test stem::tests::stem_is_closed_and_smooth ... <span class="ok">ok</span>`,
  `test stem::tests::stem_stays_inside_ring ... <span class="ok">ok</span>`,
  `test occupancy::tests::free_radius_measures_gap ... <span class="ok">ok</span>`,
  `test svg::tests::animated_svg_carries_timings ... <span class="ok">ok</span>`,
  `…`,
  `test result: <span class="ok">ok</span>. 35 passed; 0 failed`,
  ``,
  `<span class="prompt">❦ floral-border</span> <span class="caret"></span>`,
];
$("term").innerHTML = TERM.join("\n");

// Gutters: drag to resize the neighbouring pane.
for (const g of document.querySelectorAll<HTMLElement>(".gutter")) {
  g.addEventListener("pointerdown", (e) => {
    const name = g.dataset.var!;
    const sign = Number(g.dataset.sign);
    const rows = g.classList.contains("row");
    const root = document.documentElement;
    const start = parseFloat(getComputedStyle(root).getPropertyValue(name));
    const origin = rows ? e.clientY : e.clientX;
    g.setPointerCapture(e.pointerId);
    g.classList.add("dragging");
    document.body.classList.add("dragging", ...(rows ? ["rows"] : []));
    const move = (ev: PointerEvent) => {
      const d = (rows ? ev.clientY : ev.clientX) - origin;
      root.style.setProperty(name, `${Math.max(120, start + sign * d)}px`);
    };
    const up = () => {
      g.removeEventListener("pointermove", move);
      g.classList.remove("dragging");
      document.body.classList.remove("dragging", "rows");
    };
    g.addEventListener("pointermove", move);
    g.addEventListener("pointerup", up, { once: true });
  });
}

// `?still` shows the finished borders without growing them in.
if (new URLSearchParams(location.search).has("still")) {
  for (const el of document.querySelectorAll("kelm-border")) el.removeAttribute("animate");
}

show(active);
// Rest the caret in the struct the file opens on.
Object.assign(caret, { line: 13, col: 21 });
renderCode();
await init();
registerKelmBorder(generate_svg, species_json);
