# kelm — procedural Kelmscott borders

Responsive floral borders in the spirit of the Kelmscott Chaucer, generated
from geometry rather than tiled images. A single continuous vine travels the
frame, scrolls curl into every pocket, and leaves, grapes and tendrils fill
the ground to woodcut density. Everything is a pure function of the frame
size, a seed and a plant description, so the same border reflows cleanly
when the window changes.

```
crates/kelm-core   pure Rust geometry → renderer-agnostic Scene → SVG
crates/kelm-cli    `kelm render | sweep | leaves | profile`
crates/kelm-wasm   wasm-bindgen: generate_svg(specJson) → svg string
web/               Vite playground (index.html) and demo (demo.html)
web/packages/kelm-border   <kelm-border> web component + React wrapper
```

## Build

Requires Rust stable with the `wasm32-unknown-unknown` target, `wasm-pack`,
and Node 20+.

```sh
cargo test                                   # geometry tests
cargo run --release -p kelm-cli -- sweep     # out/sweep/index.html contact sheet
cargo run --release -p kelm-cli -- render --width 1440 --height 900 --margin 72 --out border.svg
cargo run --release -p kelm-cli -- leaves --raw --out leaves.svg   # leaf shape sheet
cargo run --release -p kelm-cli -- profile   # per-phase timings
cargo run --release -p kelm-cli -- render --species rose --out rose.svg
cargo run --release -p kelm-cli -- render --species-file species/example-authored-glyph.json --out mixed.svg
cargo run --release -p kelm-cli -- species --species rose --out my-rose.json   # dump a species to edit

cd web && npm install
npm run wasm     # builds ../crates/kelm-wasm into web/src/wasm
npm run dev      # http://localhost:5173  (playground) and /demo.html
```

## Use in a page

```html
<kelm-border margin="72" bottom-ratio="1.4">
  <article>…</article>
</kelm-border>
<script type="module">
  import init, { generate_svg } from "./wasm/kelm_wasm.js";
  import { registerKelmBorder } from "kelm-border";
  await init();
  registerKelmBorder(generate_svg);
</script>
```

Attributes: `margin`, `bottom-ratio`, `margins="t r b l"`, `seed` (defaults
to a hash of the page path), `species` (`grapevine` or `rose`; pass
`species_json` as the second argument of `registerKelmBorder`), `ink`,
`paper`, `debug`. The element fires
`kelm-render` with timing details after every regeneration and exposes
`toSVG()` for export. `kelm-border/react` exports a `<KelmBorder>` wrapper
with the same options as props.

## Species

A species is data: part models plus growth habits. Two are built in.

- **grapevine** — five-lobed toothed leaves with branching tapered veins,
  shaded grape clusters with bracts, tendrils in the small gaps.
- **rose** — pinnately compound leaves of five toothed leaflets, flat
  five-petal dog roses with stamen dots, buds in the small gaps, and thorns
  along every stem.

`species/*.json` are dumps you can edit and pass with `--species-file`.
Each leaf model has a `fold_chance` that turns some leaf tips over; it is
off by default because the crease does not yet read as a curl.

### Authored glyphs

`leaf_glyphs` accepts SVG path data from any source: an illustrator, a scan,
or a text-to-SVG model such as Quiver. Each entry gives an `outline`, optional
`detail` lines, and the `base` and `tip` points in the glyph's own
coordinates; the engine normalises it into the unit frame and mixes it with
procedural leaves at `glyph_mix`. See `species/example-authored-glyph.json`.
This is the intended route for location-specific plants: generate and curate
a glyph library per species ahead of time, then select by region at runtime.

## How it is drawn

The spec is a JSON `BorderSpec`: frame size, four margins, seed, a `Style`
(rules, gutter, stem width, wave length, halo) and a `Species` (leaf, fruit,
tendril models and growth habits). Ratios in `Style` and `Species` are
relative to `w`, the mean margin.

1. **Ring.** Outer rect minus content rect, shrunk inside the two rules and
   a clear gutter. Four side strips plus four corner squares.
2. **Stem.** Each side gets an integer number of S-curve half-waves fitted to
   its length so corners always line up; the total is kept even so the loop
   closes. Corner turns are quarter arcs. Drawn as paper with an ink core.
3. **Scrolls.** For every wave node and corner, the largest clear circle is
   found by grid search; a tapered branch leaves the stem and spirals into
   it, ending in a big leaf or a bunch of grapes.
4. **Leaves.** A parametric polar outline (lobes, sinus width, teeth, basal
   notch, apex) fitted to a compact Bézier path; seven siblings are fitted
   per seed and placed alternately along stems and branches.
5. **Gap fill.** Jittered grid candidates over the band, shuffled; anything
   with enough clear radius gets a stalked leaf, then grapes, then tendrils,
   until coverage reaches roughly half paper.
6. **Render.** Painter's order is ground, frame, branches, stem, foliage.
   Every shape is drawn with `paint-order: stroke` so its ink halo sits
   outside, giving the woodcut separation between overlapping parts.

Random streams are keyed by position (side, wave index, purpose), so
resizing one edge leaves the rest of the border unchanged.

## Next

- Species as data files; region lookup for native plants.
- Terminal backend from the `Scene` display list (braille or Kitty graphics).
- Growth animation from the recorded draw order.
- Acanthus and rose/daisy presets.
