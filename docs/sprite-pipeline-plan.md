# Sprite Forge: a generative sprite-sheet service for any plant species

Plan written 2026-11-15. Status: proposal, nothing built yet.

## 1. Goal

A user types a species name ("hawthorn", "hop", "wild strawberry") and gets
back a sprite sheet in the exact form of `out/sprites.svg` plus a
`species/<slug>.json` the border engine can render immediately. The sheet
contains, per species:

| Part | Count | Views |
|---|---|---|
| Leaves | 10 to 14 | flat, one lobe turned, side-on (profile) |
| Flowers | 4 to 8 | face-on, side-on, bud |
| Fruit / seed heads | 2 to 6 | single, small cluster |
| Tendrils / thorns / catkins (species-specific extras) | 0 to 4 | as applicable |

Every sprite must read as a Morris woodcut: paper shape on an ink ground,
ink halo around the blade, veins as ink cuts inside the blade, sharp
irregular teeth, no half-tones, no shading, no outline stroke on the ink
side. The reference for "correct" is the hand-traced library already in
`crates/kelm-core/assets/` (14 vine leaves, 6 acanthus leaves, 10 flowers)
and what we trace next from the Kelmscott Chaucer.

The output contract is the existing `GlyphData` record
(`crates/kelm-core/src/plant/glyph.rs`): `outline`, `veins`, `detail`,
`detail_width`, `base`, `tip`, `name`, `kind`. Nothing downstream changes.

## 2. Pipeline overview

```
species name
   │
   ▼
[1] Botany brief ──────── Claude, structured output
   │   leaf shape, margin, venation, lobing, compound/simple,
   │   flower form, petal count, fruit type, habit, extras
   ▼
[2] Part list + prompts ─ deterministic template from the brief
   │   one prompt per sprite slot, with 4 to 8 reference images
   ▼
[3] Raster generation ─── image API (hosted) or owned LoRA (rented GPU)
   │   black ink on white, one isolated part, flat, 1024px
   ▼
[4] Vectorize ─────────── `kelm trace` (existing Rust), new "clean" mode
   │   outline + vein cuts + base/tip, normalised to GlyphData
   ▼
[5] Gates + judge ─────── geometric gates (Rust), then Claude vision rubric
   │   reject → regenerate (bounded attempts per slot)
   ▼
[6] Assemble ──────────── sprites.svg + sprites.json + species/<slug>.json
   │   + a rendered test border for eyeballing
   ▼
service response / cache
```

Stages 1, 2, 5 and 6 are cheap and deterministic enough to test in
isolation. Stage 3 is the only part with real uncertainty, so the plan
front-loads a bake-off there before any service code is written.

## 3. Corpus first: expand the traced library

Everything else leans on the traced corpus. It is the style reference for
generation, the statistics for the geometric gates, and the ground truth
for evaluation. Today it is 30 glyphs; target 120 to 200.

Sources:

- [Kelmscott Chaucer Online](https://www.finebooksmagazine.com/fine-books-news/kelmscott-chaucer-online-launched)
  (Michael John Goodman): all 14 borders and 18 frames at high
  resolution, free to download and remix. This is the primary source.
- [FromOldBooks.org Kelmscott Chaucer pages](https://www.fromoldbooks.org/WilliamMorris-KelmscottChaucer)
  : 15 page scans from the facsimile, marked public domain.
- The existing scan in `refs/`.

Work:

1. Download every border and frame page at full resolution into
   `refs/kelmscott/` (one directory per page, untrusted data kept out of
   the source tree).
2. Run `kelm trace` per border with picks, as was done for the vine and
   acanthus borders. Morris's borders cover vine, acanthus, rose, tulip,
   daisy, willow, oak, poppy and a few invented hybrids, so this gives
   eight or nine species of leaves and five or six flower forms.
3. Caption every glyph with a short structured tag set, written by Claude
   from the rendered sprite: species, part, view, lobing, margin,
   vein style, "fold" or "profile" flags. Store alongside the glyph as
   `tags`. The captions become the few-shot examples for the brief and
   the retrieval key for choosing reference images in stage 2.
4. Compute corpus statistics per part kind and store them in
   `assets/style-stats.json`: paper-to-bbox fill ratio, vein ink fraction,
   hole count, outline vertex density after RDP, tooth count per unit
   perimeter, base-to-tip length versus bbox. These numbers drive the
   gates in stage 5.

Deliverable: `kelm sprites` renders the whole corpus; `kelm corpus stats`
prints the table.

## 4. Stage 1: botany brief

One Claude call per species, structured output, cached forever by species
slug. Model `claude-opus-5-5`, adaptive thinking, effort `medium`, with
`fallbacks: "default"` enabled so a refusal falls through to another model.

Schema (abridged):

```json
{
  "species": "Crataegus monogyna",
  "common": "hawthorn",
  "habit": "shrub, stiff zigzag twigs, thorns",
  "leaf": {
    "arrangement": "simple, alternate",
    "lobes": 5, "lobe_depth": "deep", "sinus": "narrow",
    "margin": "toothed at lobe tips only",
    "venation": "palmate, one vein per lobe",
    "aspect": 1.1,
    "notes": "lobes pointed, leaf small relative to flower"
  },
  "flower": { "form": "face", "petals": 5, "centre": "stamen dots", "cluster": "corymb of 5-8" },
  "fruit":  { "form": "berry", "cluster": "loose, 3-6", "crown": "persistent calyx" },
  "extras": ["thorn"],
  "parts": [ {"kind":"leaf","view":"flat","count":8}, {"kind":"leaf","view":"fold","count":3},
             {"kind":"leaf","view":"profile","count":3}, {"kind":"flower","view":"face","count":4},
             {"kind":"flower","view":"side","count":2}, {"kind":"bud","count":2},
             {"kind":"fruit","view":"cluster","count":3}, {"kind":"thorn","count":2} ],
  "growth_hint": { "leaf_size": 0.6, "flower_size": 0.5, "fruit_at_scroll": 0.5, "thorns": true }
}
```

The `growth_hint` block maps onto existing `Species` fields and seeds the
`species/<slug>.json`. Ground the brief with the `web_fetch_20260209`
server tool pointed at Wikipedia and Plants of the World Online so the
model is describing the real plant and not a generic one. Keep the
system prompt frozen so the prefix caches.

Test: a fixed list of 20 species with hand-checked expected values for
lobes, petals and fruit form. Assert exact match on integers, string
containment on the rest. This is a cheap eval and runs in CI.

## 5. Stage 2: prompt builder

Deterministic Rust or TypeScript. For each part slot it produces:

- A text prompt: a frozen style paragraph (woodcut, paper-on-ink, single
  isolated part, no background, no shading, no outline on the ink side,
  centred, fills 80% of frame) plus the slot's botanical sentence from
  the brief and the view ("one lobe folded over showing its back",
  "seen edge-on folded along the midrib").
- Four to eight reference images picked from the corpus by tag
  similarity (same part kind, same view, nearest lobe count), rendered as
  black ink on white at 1024px by the existing sprite renderer. Always
  include at least two of the vine leaves because they are the strongest
  examples of teeth and vein cuts.
- A seed so re-runs are reproducible where the generator supports it.

Test: snapshot the prompts for the 20-species list; review once, then
diff on change.

## 6. Stage 3: raster generation, the bake-off

This is the decision the rest of the plan depends on. Run a bake-off
before writing service code: 5 species (hawthorn, hop, oak, poppy, wild
strawberry) × 3 slots (flat leaf, face flower, fruit cluster) × 4 samples
per generator. Trace every result through stage 4, score with stage 5,
and have Calvin blind-rank them against two traced originals mixed in.

Candidates, in the order to try them:

**A. Hosted image model with multi-image style reference (recommended
first).** Models that take several reference images per request:

- FLUX.2 [pro] via Black Forest Labs or fal.ai: accepts 8 to 10 reference
  images per call, which matches the "here are six leaves in the house
  style" workflow directly.
- GPT Image 2.6 (OpenAI, released 2026-11-04): strong at following a
  reference set; test it for woodcut texture fidelity.
- Gemini 3 Pro Image (Google): same shape of request.

Output is a raster, so stage 4 vectorises. Cost roughly $0.04 to $0.15 per
image; a full sheet of ~35 slots with 2× oversampling is about $3 to $10.

**B. Recraft V4 Styles, vector output.** Recraft is the only mainstream
API that returns real SVG. Its Styles line lets you register 1 to 10
reference images as a reusable `style_id`. Two cautions from the docs:
Recraft's own reference says the per-request reference-image parameter is
ignored for vector output, and OpenRouter's listing says the vector model
takes no image input at all, while Runware and Replicate say a style ID
works with vector output. Test it with a registered style ID and judge
the SVG directly. If the SVG is clean we skip stage 4 for Recraft output,
but its paths will still need normalising and vein extraction (its SVGs
are stacked fills, not paper-with-cuts), so plan on rasterising and
tracing anyway unless the structure is unusually good. Vector models are
listed at $0.05 and $0.12 per image.

**C. Figma Weave vector illustration.** Available in this session through
the Figma MCP (`generate_vector_illustration`). Cheap to try during the
bake-off since no new account is needed; not a candidate for the service
backend unless it has a plain HTTP API.

**D. Owned style model: FLUX.1-dev + LoRA trained on the corpus.** The most
reliable route to the house style if A fails, and the only one that
keeps improving as the corpus grows. Training needs a GPU: Calvin's
machine is an Intel Mac, so local training and local inference are out
(the MLX tooling such as mflux-lora is Apple Silicon only). Use a rented
trainer instead: Replicate's or fal.ai's FLUX LoRA trainer on 60 to 120
corpus images rendered ink-on-paper at 1024px, captioned with the stage 3
tags plus a trigger token. Cost is a few dollars per training run and
about $0.03 per image at inference, hosted on the same provider. Keep this
as Phase 5, triggered only if route A scores below the bar.

Not recommended: Ideogram (typography-focused), Midjourney (no API),
SDXL-era LoRAs (worse at thin line structure than FLUX).

Generation settings regardless of model: 1024×1024, white background,
black ink, one part per image, and ask for the ink halo explicitly ("the
leaf is white paper surrounded by a thin band of black then white").
Request two candidates per slot so stage 5 has a choice.

Bake-off deliverable: `out/bakeoff/index.html` contact sheet with the
traced result beside the raster for every sample, plus a CSV of gate
scores and judge scores. Decision recorded at the top of this file.

## 7. Stage 4: vectorise and normalise

`kelm trace` already does the hard part (opening, regrow, marching
squares, RDP, holes as veins) but it is tuned for a dense border scan
with stems crossing leaves. Add a `--clean` mode for isolated generated
parts:

- Threshold at the Otsu level rather than a fixed one; generated rasters
  have anti-aliasing but no paper texture.
- `--open` of 2 to 3 px rather than 14, since there is no stem lattice to
  remove; keep `--min-hole` at 6 so stamen dots survive.
- Skip picks: take the largest component plus any component whose
  centroid lies inside its convex hull (loose berries, petal fragments).
- Detect the halo: if the largest ink component is a thin ring around
  the paper shape, drop it and let the renderer's `paint-order` stroke
  draw the halo as it does today.
- Automatic `base` and `tip`: principal axis by PCA of the outline, then
  base is the axis end with the smaller local width (the stalk stub) for
  leaves and side-on flowers; for face-on flowers base is the centroid
  and tip a rim point on the axis. Where the width test is ambiguous
  (ratio under 1.2) mark the glyph `needs_review` and ask Claude vision
  to pick base and tip from the image, with the two candidates drawn on
  it.

Alternative tracer: `vtracer` (Rust, MIT) handles grey input directly and
is O(n), but it produces stacked filled shapes rather than paper-with-cuts
and has no notion of veins. Keep it as a fallback for stubborn inputs
only; the existing tracer already outputs the exact structure we need.

Tests:

- Synthetic: render procedural leaves from `kelm leaves --raw` to PNG,
  trace them, and assert Hausdorff distance to the source path under
  1.5% of leaf length and vein count within ±1.
- Golden: re-trace the committed corpus scans and diff against the
  committed JSON; fails on tracer regressions.
- Base/tip: for every corpus glyph the automatic base must lie within
  5% of leaf length of the hand-set one.

## 8. Stage 5: gates and judge

Two layers. Gates are Rust, free and fast; the judge costs an API call
and only runs on candidates that pass the gates.

Geometric gates (thresholds from `style-stats.json`, per part kind):

- Outline is closed and non-self-intersecting after tracing.
- Paper fill of bbox within the corpus range (vine leaves run roughly
  0.45 to 0.7).
- Vein ink fraction within range; zero veins on a leaf is a reject, so is
  more than 20% ink.
- No mid-grey pixels after threshold (catches shaded or gradient output).
- Single connected paper region for leaves; up to N regions for
  clusters.
- Bbox aspect within the brief's `aspect` ± 0.4.
- Vertex count after RDP within 2× of corpus median (rejects noisy or
  over-smoothed traces).

Judge: one Claude vision call per surviving candidate, `claude-opus-5-5`,
with the rendered candidate, the two nearest corpus references, and the
brief's sentence for the slot. Structured output with four 1 to 5 scores
and a one-line reason: `style` (reads as Morris woodcut), `botany`
(matches the species description), `legibility at 40px` (would it read in
a border), `placeable` (clear base and axis). Accept at 4+ on every axis;
otherwise regenerate with the reason appended to the prompt, up to three
attempts per slot, then fall back to the nearest corpus glyph and flag
the slot in the manifest.

Judge calibration: score the corpus itself and 20 deliberately bad
samples (shaded, outlined, photographic, wrong species). The judge must
rank every corpus glyph above every bad one; tune the rubric until it
does. Record judge agreement with Calvin's blind ranking from the
bake-off; if agreement is poor the rubric is not ready and the gates
carry the load.

## 9. Stage 6: assembly

- Write `GlyphData` records to `assets/generated/<slug>.json` with `tags`,
  provenance (generator, prompt hash, seed, attempt, judge scores) and a
  `needs_review` flag.
- `kelm sprites --library assets/generated/<slug>.json` renders the sheet
  in the existing layout; `sprites.json` manifest already has the frame
  list.
- Synthesise `species/<slug>.json`: start from `grapevine-kelmscott` or
  `acanthus-kelmscott` depending on whether the brief has fruit or
  face-on flowers, fill `leaf_glyphs`, `flower_glyphs`, set `glyph_mix` 1,
  and apply `growth_hint`.
- Render a 1440×900 border with the new species and attach it as the
  preview. An integration test asserts the render completes, coverage
  is within the usual 40 to 50% band, and every glyph was placed at least
  once across three seeds.

## 10. Service shape

Keep the geometry in Rust and the orchestration where the SDKs are.

```
services/sprite-forge/        TypeScript (Node 20+, @anthropic-ai/sdk, provider SDKs)
  src/brief.ts                stage 1
  src/prompts.ts              stage 2
  src/generators/{flux,gptimage,recraft,lora}.ts   stage 3 adapters, one interface
  src/trace.ts                stage 4: spawns `kelm trace --clean` (or kelm-wasm later)
  src/judge.ts                stage 5
  src/assemble.ts             stage 6: spawns `kelm sprites` and `kelm render`
  src/server.ts               POST /species {name} → job id; GET /jobs/:id
  jobs/<id>/                  every intermediate: brief.json, prompts, rasters, traced, scores
crates/kelm-cli               gains `trace --clean`, `corpus stats`, `sprites --library`
```

Why TypeScript rather than Rust for the orchestrator: the Anthropic and
image-provider SDKs are first-class in TypeScript, the web playground is
already a Node project, and the orchestrator is glue. Everything with
geometry stays in `kelm-core` so the terminal renderer and wasm build
inherit it.

Operational details:

- Jobs are directories on disk; a job is resumable from any stage, which
  matters when a generator call fails halfway through 35 slots.
- Cache by `(species slug, corpus version, generator, prompt template
  hash)`. A repeat request is a file read.
- Per-job budget cap (default $12) and attempt cap; the job reports what
  it spent.
- Playground: a "new species" field in `web/index.html` that calls the
  service, shows the sheet as it fills in, and loads the species into the
  border when done. The existing `ide.html` tracing tool is the right
  place for the `needs_review` queue: show the sprite, let Calvin nudge
  base and tip or reject it.

## 11. Build and test schedule

| Phase | Work | Exit test |
|---|---|---|
| 0. Corpus (2 to 3 days) | Download Kelmscott Chaucer Online borders, trace 100+ glyphs, caption, `corpus stats` | Sprite sheet of the full corpus; stats table committed |
| 1. Bake-off (2 days) | Prompt builder prototype, 3 generator adapters, `trace --clean`, contact sheet | Route chosen; Calvin's blind ranking recorded; at least one generator scores 4+ median on style |
| 2. Pipeline (3 to 4 days) | Brief with structured output, gates, judge, assembly, species synthesis | 20-species brief eval green; synthetic and golden trace tests green; hawthorn renders as a border |
| 3. Service (2 days) | Job runner, cache, HTTP API, playground field, review queue in ide.html | Five species end to end from the playground under $10 each; resumable after a killed generator call |
| 4. Hardening (ongoing) | Judge calibration against new blind rankings, thresholds retuned as corpus grows | Judge agreement with human ranking above 0.7 Spearman |
| 5. Owned model (only if needed) | Rent GPU, train FLUX LoRA on corpus, add adapter | LoRA beats the best hosted route on the same bake-off |

## 12. Risks and open questions

- **Teeth and vein cuts are the hard part.** Generators tend to draw
  outlined leaves with hatched shading. The reference images and the
  "paper surrounded by ink" phrasing are the main lever; if route A can't
  hold it, route D is the answer, and the corpus work in Phase 0 is what
  makes route D possible.
- **Flowers face-on need their centre dots.** `--min-hole` and the
  threshold must keep 2 to 3 px dots at 1024px; verify on the corpus
  flowers first.
- **Species the model has never seen drawn.** For obscure plants the
  brief will be thin; the `web_fetch` grounding is there for this, and
  the judge's `botany` axis should be weighted down when the brief
  reports low confidence.
- **Rights.** Kelmscott Chaucer is 1896 and public domain; the Goodman
  site states free reuse. Generated images carry whatever terms the
  provider sets; prefer providers that grant full rights to output.
- **Cost per species.** Target under $10 at 2× oversampling with three
  retries. Judge calls are the second largest line; cache the reference
  images in the prompt prefix so they are billed once per job.

## Sources

- [Recraft V4 Styles docs](https://www.recraft.ai/docs/api-reference/models/recraft-v4-styles)
- [Recraft V4 Styles Vector on Runware](https://runware.ai/docs/models/recraft-v4-styles-vector)
- [Recraft V4 Styles Pro SVG on Replicate](https://replicate.com/recraft-ai/recraft-v4-styles-pro-svg)
- [Recraft Styles Vector on OpenRouter](https://openrouter.ai/recraft/recraft-v4-styles-vector)
- [Recraft V3 docs](https://www.recraft.ai/docs/api-reference/models/recraft-v3)
- [Best image generation APIs, November 2026](https://www.unite.ai/best-ai-image-generation-apis/)
- [Image generation APIs ranked 2026](https://simplismart.ai/comparisons/best-image-generation-apis-in-2026-12-models-tested-ranked)
- [Complete guide to AI image APIs 2026](https://wavespeed.ai/blog/posts/complete-guide-ai-image-apis-2026/)
- [GPT Image](https://en.wikipedia.org/wiki/GPT_Image)
- [mflux-lora on PyPI](https://pypi.org/project/mflux-lora/0.1.0/)
- [FLUX.1 LoRA fine-tuning on consumer hardware](https://huggingface.co/blog/flux-qlora)
- [Train an image LoRA locally, 2026](https://localaimaster.com/blog/image-lora-training-local-guide)
- [vtracer README](https://cdn.jsdelivr.net/gh/visioncortex/vtracer@master/README.md)
- [Kelmscott Chaucer Online launch](https://www.finebooksmagazine.com/fine-books-news/kelmscott-chaucer-online-launched)
- [FromOldBooks Kelmscott Chaucer pages](https://www.fromoldbooks.org/WilliamMorris-KelmscottChaucer)
