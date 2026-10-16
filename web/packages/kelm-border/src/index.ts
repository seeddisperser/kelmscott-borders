/**
 * <kelm-border> — a procedural floral border that reflows with its box.
 *
 * Usage:
 *   import init, { generate_svg } from "kelm-wasm";
 *   import { registerKelmBorder } from "kelm-border";
 *   await init();
 *   registerKelmBorder(generate_svg);
 *
 *   <kelm-border margin="72" bottom-ratio="1.4" seed="7">
 *     <article>…</article>
 *   </kelm-border>
 *
 * The element is `display: block`; size it like any box. Content is laid
 * out inside the margins; the SVG sits behind it and regenerates on resize.
 */

export type Generate = (specJson: string) => string;

export interface Margins {
  top: number;
  right: number;
  bottom: number;
  left: number;
}

export interface KelmSpec {
  width: number;
  height: number;
  margins: Margins;
  seed: number;
  style?: Record<string, number | string>;
  species?: Record<string, unknown>;
  debug?: boolean;
}

export type SpeciesLookup = (name: string) => string;

let generator: Generate | null = null;
let speciesLookup: SpeciesLookup | null = null;
const pending = new Set<KelmBorderElement>();

/**
 * Hand the element its generator once the wasm module is initialised.
 * `species` resolves a species name (the `species` attribute) to JSON.
 */
export function registerKelmBorder(generate: Generate, species?: SpeciesLookup, tagName = "kelm-border"): void {
  generator = generate;
  speciesLookup = species ?? null;
  if (!customElements.get(tagName)) {
    customElements.define(tagName, KelmBorderElement);
  }
  for (const el of pending) el.scheduleRender();
  pending.clear();
}

/** FNV-1a so every page gets its own stable border. */
export function seedFromString(s: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h % 100000;
}

const TEMPLATE = `
<style>
  :host { display: block; position: relative; box-sizing: border-box; }
  .svg { position: absolute; inset: 0; pointer-events: none; }
  .svg svg { display: block; width: 100%; height: 100%; }
  .content { position: relative; box-sizing: border-box; min-height: 100%; }
</style>
<div class="svg" part="border"></div>
<div class="content" part="content"><slot></slot></div>
`;

export class KelmBorderElement extends HTMLElement {
  static observedAttributes = ["margin", "margins", "bottom-ratio", "seed", "ink", "paper", "debug", "species"];

  private svgHost!: HTMLDivElement;
  private content!: HTMLDivElement;
  private observer?: ResizeObserver;
  private timer = 0;
  private lastKey = "";
  /** Extra style/species overrides, set from script. */
  style_overrides: Record<string, number | string> = {};
  species_overrides: Record<string, unknown> = {};

  connectedCallback(): void {
    if (!this.shadowRoot) {
      const root = this.attachShadow({ mode: "open" });
      root.innerHTML = TEMPLATE;
      this.svgHost = root.querySelector(".svg")!;
      this.content = root.querySelector(".content")!;
    }
    this.applyMargins();
    this.observer = new ResizeObserver(() => this.scheduleRender());
    this.observer.observe(this);
    this.scheduleRender();
  }

  disconnectedCallback(): void {
    this.observer?.disconnect();
    clearTimeout(this.timer);
  }

  attributeChangedCallback(): void {
    if (this.isConnected) {
      this.applyMargins();
      this.lastKey = "";
      this.scheduleRender();
    }
  }

  get margins(): Margins {
    const explicit = this.getAttribute("margins");
    if (explicit) {
      const v = explicit.split(/[\s,]+/).map(Number);
      if (v.length === 4 && v.every((n) => Number.isFinite(n))) {
        return { top: v[0], right: v[1], bottom: v[2], left: v[3] };
      }
    }
    const m = Number(this.getAttribute("margin") ?? 72);
    const ratio = Number(this.getAttribute("bottom-ratio") ?? 1.4);
    return { top: m, right: m, bottom: m * ratio, left: m };
  }

  get seed(): number {
    const s = this.getAttribute("seed");
    if (s !== null && s !== "") return Number(s) >>> 0;
    return seedFromString(location.pathname);
  }

  private applyMargins(): void {
    if (!this.content) return;
    const m = this.margins;
    this.content.style.padding = `${m.top}px ${m.right}px ${m.bottom}px ${m.left}px`;
  }

  scheduleRender(): void {
    clearTimeout(this.timer);
    this.timer = window.setTimeout(() => this.render(), 80);
  }

  /** Build the spec the wasm generator will receive. */
  spec(): KelmSpec {
    const r = this.getBoundingClientRect();
    const style: Record<string, number | string> = { ...this.style_overrides };
    const ink = this.getAttribute("ink");
    const paper = this.getAttribute("paper");
    if (ink) style.ink = ink;
    if (paper) style.paper = paper;
    let species: Record<string, unknown> = { ...this.species_overrides };
    const name = this.getAttribute("species");
    if (name && speciesLookup) {
      try {
        species = { ...JSON.parse(speciesLookup(name)), ...this.species_overrides };
      } catch (e) {
        console.warn(`kelm-border: unknown species "${name}"`, e);
      }
    }
    return {
      width: Math.round(r.width),
      height: Math.round(r.height),
      margins: this.margins,
      seed: this.seed,
      style,
      species,
      debug: this.hasAttribute("debug"),
    };
  }

  render(): void {
    if (!generator) {
      pending.add(this);
      return;
    }
    const spec = this.spec();
    if (spec.width < 2 || spec.height < 2) return;
    const key = JSON.stringify(spec);
    if (key === this.lastKey) return;
    this.lastKey = key;
    const t0 = performance.now();
    const svg = generator(key);
    const t1 = performance.now();
    this.svgHost.innerHTML = svg;
    this.dispatchEvent(
      new CustomEvent("kelm-render", {
        detail: { width: spec.width, height: spec.height, seed: spec.seed, generateMs: t1 - t0, bytes: svg.length },
      }),
    );
  }

  /** Current SVG markup, for download or export. */
  toSVG(): string {
    return this.svgHost?.innerHTML ?? "";
  }
}
