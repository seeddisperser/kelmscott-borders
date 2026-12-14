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
cargo run --release -p kelm-cli -- sprites --out out/sprites.svg  # every traced leaf and flower + .json manifest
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
`paper`, `debug`, `animate`, `animate-seconds`. The element fires
`kelm-render` with timing details after every regeneration and exposes
`toSVG()` for export. `kelm-border/react` exports a `<KelmBorder>` wrapper
with the same options as props.

## Growth animation

`<kelm-border animate>` grows the border in. The main stem draws itself
from the top-left and bottom-right corners at once, each growth spreading
both ways until they meet;
each spiral branch unfurls when the stem reaches its root; leaves, fruit
and flowers open from their stalks, and vines, twiners and tendrils draw
out and curl, as the plant reaches them. It plays on load only; resizes
reflow the border without animating. `animate="always"` also regrows after
each resize settles; `animate-seconds` sets the
length (default 4.5); `element.replay()` plays it again. Users who prefer
reduced motion see the finished border.

The timing lives in the SVG itself (`Style.animate`): a small `<style>`
block plus `--a`/`--d` start and duration fractions on each animated path,
so an exported SVG animates on its own (`kelm render --animate`). Strokes
draw on with `pathLength` and a dash offset; filled branches are uncovered
through a mask stroked along their centreline; leaves and fruit scale up
from their base. In the playground, **grow in** and **replay growth**
control it.

## Presets

The playground's **presets** folder saves the current tuning (species,
seed, margins, style and every species parameter) to `localStorage` under a
name, loads it back, and exports or imports it as `*.kelm.json`. The last
tuning is restored when the page reopens; **reset to species default**
clears it. Presets saved before a parameter existed load with that
parameter's default. A preset's `style` and `species` can be handed to a
`<kelm-border>` as `style_overrides` and `species_overrides`.

## Rule sets

Morris did not shrink his wide borders to make his narrow frames: the
frames round a woodcut or a title block are a plain S-wave with one leaf
in every bend and no scrolls. The generator does the same. The band's
narrowest side picks the rule set (`BorderSpec::tier`, `Tier::Auto`):

| band width | tier | what is drawn |
|---|---|---|
| under `rules_below_px` (12) | `rules` | the two rules only |
| under `wave_below_px` (46) | `wave` | a tight S-wave, a leaf or the species' accent (fruit, flower, bud) in each bend, a few small curls |
| otherwise | `scroll` | the full scrolling border |

So one page reflows from a scrolling border on a desktop to a wave frame
on a phone, and a nested title frame inside a scrolling border is a wave
by construction. Force a tier with `--tier wave` on the CLI, the `tier`
attribute on `<kelm-border>`, or the **rule set** control in the
playground. The thresholds live in `Style`. The SVG root carries
`data-tier`.

## Panels

`kelm panel` fills a whole rectangle, for the place a woodcut or an initial
would sit. The ground is covered by spiral space filling: a trunk crosses
the panel, then repeatedly the largest clear circle left anywhere is
found and a branch from the nearest stem curls into it, each later scroll
a little finer, until no circle worth a scroll remains. Leaves, terminal
motifs and the usual fillers follow as in a border.

```sh
cargo run --release -p kelm-cli -- panel --width 400 --height 400 --unit 60 --species acanthus-kelmscott --out panel.svg
```

`--unit` is the band width the panel would sit beside and sets the leaf
and scroll scale; `--density` (0 to 1) thins the loose fill so the spirals
read. From wasm, `generate_panel_svg(panelSpecJson)`.

`scripts/compose_pages.py` renders example pages that nest the three rule
sets, panels and code set in Kelmscott Mono into `out/pages/`;
`scripts/compose_nested.py` renders nested-border layouts into `out/nested/`.

## Species

A species is data: part models plus growth habits. Two are built in, plus
a reproduction variant of the grapevine.

- **grapevine** — five-lobed leaves with sharp, irregular teeth hooked toward
  each lobe tip; no two alike, some seen side on, some with a lobe turned
  over. Loose clusters of plain berries; fine stems and tendrils through
  every gap.
- **rose** — pinnately compound leaves of five toothed leaflets, flat
  five-petal dog roses with stamen dots, buds in the small gaps, and thorns
  along every stem.

`species/*.json` are dumps you can edit and pass with `--species-file`.

Leaf individuality comes from `leaf.asymmetry` (lobe length, lean and sinus
depth vary per lobe) and `leaf.tooth_jitter`. `fold_chance` turns one or two
lobes over: the part beyond a crease is reflected onto the blade,
foreshortened as a curl, rolled at the crease and ribbed on its back.
`profile_chance` shows a leaf side on, folded along its midrib, and
`foreshorten` narrows placed leaves as if turned on their axis.

### Reproduction mode

`grapevine-kelmscott` is the grapevine with every leaf replaced by one of
14 traced from the Kelmscott Chaucer's vine borders
(`crates/kelm-core/assets/kelmscott-vine-leaves.json`); growth, stems,
fruit and fill are unchanged. In the playground, **reproduction leaves**
switches any species with a traced library into this mode, and
`glyph_mix` blends traced and procedural leaves. On a page,
`<kelm-border species="grapevine-kelmscott">`.

The leaves were lifted with `kelm trace`, which reads a paper-on-ink scan
as a PGM, opens it with a disc wider than any stem so only leaves and
berries survive, regrows each leaf inside the original paper to recover its
teeth, and contours it with marching squares; ink cuts inside a leaf become
its `veins`.

```sh
magick scan.png -colorspace gray -resize 400% -depth 8 pgm:scan.pgm
kelm trace --in scan.pgm --svg overview.svg --out blobs.json     # every blob, numbered
kelm trace --in scan.pgm --pick "x0,y0,x1,y1;x,y+x,y+x0,y0,x1,y1" --out leaves.json
```

A pick is a rectangle (takes every blob centred in it, and clips the leaf
so stems leaving it become stubs) or points on a leaf's pieces (with a
rectangle then only clipping); `;` separates leaves. Coordinates are in the
scan's original pixels. Each traced leaf then needs a `base` (the edge
where the stalk joins, opposite the main lobe) and `tip`.

`acanthus-kelmscott` reproduces the Knight's Tale opening: six acanthus
fronds and ten flowers traced from that page
(`crates/kelm-core/assets/kelmscott-acanthus.json`). Flowers are authored
glyphs in `flower_glyphs`; `kind: "face"` flowers are centred on their
`base` with `tip` on the rim, `"side"` flowers stand on their `base`.
Hatched leaves are traced with a polygon pick (`x0,y0,x1,y1,x2,y2,…`) and
`--open 0`, which keeps every paper island inside the outline; flowers use
a circle pick (`cx,cy,r`) with `--drop-edge --holes-in-outline`.

### Authored glyphs

`leaf_glyphs` accepts SVG path data from any source: an illustrator, a scan,
or a text-to-SVG model such as Quiver. Each entry gives an `outline`, optional
`detail` lines, filled `veins` cut-outs, and the `base` and `tip` points in the glyph's own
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
   closes. Corner turns are quarter arcs. Drawn as paper (`stem_core` adds
   an ink centre line).
3. **Scrolls.** For every wave node and corner, the largest clear circle is
   found by grid search; a tapered branch leaves the stem and spirals into
   it, ending in a big leaf or a bunch of grapes.
4. **Leaves.** A parametric polar outline (lobes, sinus width, teeth, basal
   notch, apex, per-lobe variation) sampled densely and simplified to a
   polyline so teeth stay sharp; 24 individuals are built per seed and
   placed alternately along stems and branches.
5. **Twiners.** Thin stems wind round scroll branches and stretches of the
   main stem as a sine about the host, rising crossings drawn in front and
   falling ones behind, then break away into a curl.
6. **Gap fill.** Jittered grid candidates over the band, shuffled; voids get
   stalked leaves, then fruit. Then fine **vines** leave the nearest stem and
   steer toward open ground, behind leaves and fruit and over or under other
   stems, ending in a curl. Last, tendrils curl into the smallest gaps.
7. **Render.** Painter's order is ground, frame, under-stems, branches,
   stem, over-stems, foliage. Every part also records when the plant
   reached it (attach time plus distance), which drives the animation.
   Every shape is drawn with `paint-order: stroke` so its ink halo sits
   outside, giving the woodcut separation between overlapping parts.

Random streams are keyed by position (side, wave index, purpose), so
resizing one edge leaves the rest of the border unchanged.

## Next

- Species as data files; region lookup for native plants.
- Terminal backend from the `Scene` display list (braille or Kitty graphics).
- Growth animation from the recorded draw order.
- Acanthus and rose/daisy presets.
