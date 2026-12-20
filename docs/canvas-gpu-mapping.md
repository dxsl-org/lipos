# Canvas v2 on a GPU

`lipos::render::Canvas` is the contract every renderer implements. The CPU
renderer (`FramebufferCanvas`) is the default and the `no_std` path; this note
shows that a GPU backend (a future `lipos-wgpu` crate, desktop, `std`) can
implement every call on the GPU, with no call falling back to the CPU. It is a
design review, not an implementation.

## Frame model

- A backend renders the whole frame each time (`Renderer::render(damage, …)`
  may ignore `damage`), or scissors to the damage rectangle when it keeps the
  previous frame.
- Draw calls are recorded into one vertex/instance stream per frame and flushed
  in order; state changes (clip, opacity) split the stream into batches.

## Per call

| Call | GPU mapping |
|---|---|
| `fill_rect(rect, color)` | One instanced quad, solid color. |
| `fill_round_rect(rect, radii, paint)` | One instanced quad; the fragment shader evaluates a rounded-box signed distance per corner (four radii as instance data) and discards outside it. `Paint::Solid` is an instance color; `Paint::Linear` passes the angle and up to N stops (instance data or a small stop texture) and the shader computes `t` exactly as the CPU does (line through the center, length `|w·sin a| + |h·cos a|`). `Paint::Radial` passes the center (fractions of the box), the radius (a fraction of the distance to the farthest corner) and the stops; `t` is the distance to the center over that radius. |
| `stroke_round_rect(rect, radii, width, paint)` | The same quad and distance; the shader keeps `-width < d ≤ 0` (a band along the inside), so a stroke never grows the box. |
| `draw_line(a, b, color)` | A quad one pixel wide along the segment (or a line primitive). |
| `stroke_line(a, b, width, color)` | A quad `width + 1` wide around the segment; the shader covers `clamp(width/2 + 0.5 − d)` of the distance to the segment (round ends). |
| `draw_text_run(origin, run, color, fonts)` | One instanced quad per glyph from a glyph atlas texture keyed by `(FontId, glyph, px)`. Missing atlas entries are rasterized from `fonts` (outline data; `Fonts` is shared, read-only from the canvas's point of view) and uploaded once; the color is instance data, coverage is the atlas alpha. Positions come from the run (`x`, `y`, `ascent`), so shaping happens once, outside the backend. |
| `draw_bitmap(dest, bitmap)` | A textured quad. Textures are keyed by `Bitmap::id()`: a bitmap is uploaded the first time it is drawn and evicted when no frame used it for a while. Sampling is filtered as on the CPU: bilinear when enlarged, averaged when shrunk (a mip level or several taps), exact at 1:1. |
| `draw_shadow(rect, radii, shadow)` | One instanced quad grown by blur and offset; the fragment shader evaluates the distance to the moved rounded box and the CPU's fade `(1 − d/blur)²`, and discards inside the unmoved box when blurred. |
| `push_clip(rect, radii)` / `pop_clip()` | Square clips: a scissor rectangle (intersected with the parent's). Rounded clips: the stencil buffer (draw the rounded box into the stencil with the clip depth as reference, test equal while drawing, decrement on pop), or, with no stencil, the clip box and radii passed to every shader that discards outside it. |
| `clip_rect()` | The backend's own clip stack, kept on the CPU side. |
| `push_opacity(alpha)` / `pop_opacity()` | An offscreen render target the size of the current clip (from a pool); drawing goes there until the pop, which composites it with `alpha` as one textured quad. Same result as the CPU's snapshot-and-blend for src-over painting. `alpha ≥ 1` pushes nothing. |
| `paint_layer(bounds, style, paint)` | A move or an even scale is a change of the vertex transform, nothing more (with `push_opacity` when `style.opacity < 1`). A rotation or skew renders `paint` into an offscreen target covering `bounds` at the transform's largest scale (from a pool), then draws it as one quad through `style.transform` with bilinear sampling and `opacity`. The CPU draws the layer twice (on black and on white) to recover coverage, since its raster only blends onto opaque pixels; a GPU target with an alpha channel needs one pass. |
| `width()` / `height()` | The surface size. |

## What stays on the CPU

- Layout, shaping (`Fonts::shape`), signals and the widget tree: these produce
  the calls above and are backend-independent.
- Glyph rasterization for the atlas (or an SDF/MSDF atlas generated from the
  same outlines).

## Differences to expect

- The CPU canvas keeps straight edges on whole pixels and anti-aliases rounded
  corners and slanted lines with coverage `clamp(0.5 − d)`; a GPU backend
  computes the same coverage in the shader. Frame tests compare CPU frames only.
- Radii are `f32` in the contract; the CPU rounds them to whole pixels.

## Decision gate: GPU present first (lipos-winit `gpu`)

Before a GPU `Canvas`, `lipos-winit` got a GPU *presenter* (feature `gpu`,
`Backend::Gpu`): Lipos still draws on the CPU, the damaged rows of its BGRA
buffer go to a texture unconverted, and one triangle draws it. The question
was whether presenting, not drawing, is what holds a 4K window under 60 fps.

`bench_present` (release, every frame repaints 7/8 of the window), WSL2 with
WSLg, 19 threads, X11, no hardware GPU reachable (wgpu finds only llvmpipe):

| Presenter | Window | Frames | fps | Idle 5 s |
|---|---|---|---|---|
| CPU (softbuffer) | 3840 × 2160 | 300 | 103 | 0 presented |
| GPU (llvmpipe, forced) | 3840 × 2160 | 300 | 30–33 | 0 presented |

Windows 11, NVIDIA GeForce RTX 4070 (DX12), 3840 × 2160 display at 60 Hz,
same bench (`--backend both`):

| Presenter | Window | Frames | fps | Idle 5 s |
|---|---|---|---|---|
| CPU (softbuffer) | 3840 × 2160 | 300 | 113.8 | 0 presented |
| GPU (DX12) | 3840 × 2160 | 300 | 58.8 (vsync) | 0 presented |

- The GPU presenter waits for vertical sync (`AutoVsync`); on hardware its
  fps stop at the refresh rate, so "≥ 60 fps" is the bar, not "≥ CPU fps".
- The CPU path already holds 60 fps at 4K for full-window repaints;
  the software GPU is slower, so a software adapter is refused unless
  `LIPOS_BACKEND=gpu` forces it, and `Backend::Auto` stays on the CPU.
- CPU and GPU frames were compared pixel for pixel (screenshots of the same
  frame): identical, including orientation and colour order.
- On a hardware GPU (DX12) the GPU presenter holds the refresh rate at 4K
  and the CPU one exceeds it: presenting does not hold a 4K window under
  60 fps on either. Not yet measured: macOS Metal and Linux Vulkan
  hardware. Gate: a full wgpu `Canvas` (above) is planned only if hardware
  runs show drawing, not presenting, under 60 fps on text-heavy 4K windows;
  until then the GPU presenter is opt-in.

## Decision gate: drawing cost of a text-heavy chat

The presenter gate above left one question: does *drawing* a text-heavy 4K
window miss 60 fps? `frame_bench --only chat` times `Renderer::render` (paint
only; layout outside) for a `MessageList` of 200 Markdown replies with
Vietnamese text, emoji, code blocks, lists and tables, drawn with the system
fonts. "full" repaints the window every tick; "scroll" scrolls 40 logical px
per tick through the App. 100 ticks after 10 warm-up ticks per run.

Rule: go if chat full repaint or scroll at 3840 × 2160 has p95 above 8 ms (half
of a 60 Hz frame, leaving room for layout and presenting) on a representative
machine; CI numbers (Linux runner) are informational.

i7-14700 (19 threads visible), WSL2, release. The machine is shared with other
builds; runs are grouped by what else was running (`rustc` CPU share).

| 3840 × 2160 | Scale | Full p50 ms | Full p95 ms | Scroll p50 ms | Scroll p95 ms |
|---|---|---|---|---|---|
| quiet (3 runs) | 1 | 2.69–3.29 | 3.11–4.12 | 1.45–1.81 | 2.94–3.15 |
| quiet (3 runs) | 2 | 3.05–3.65 | 3.72–4.35 | 1.46–1.65 | 2.77–3.31 |
| other builds at 1–3 cores (4 runs) | 1 | 3.86–5.17 | 8.60–11.74 | 1.97–2.63 | 4.74–8.27 |
| other builds at 1–3 cores (4 runs) | 2 | 4.42–6.60 | 8.36–11.85 | 2.49–3.17 | 7.12–10.07 |
| other builds at 5–13 cores (3 runs) | 1 | 7.46–13.27 | 14.59–19.42 | 2.74–4.66 | 9.92–13.63 |

At 1920 × 1080 every run stays under 3.1 ms p95.

- Quiet, this machine is a **no-go**: the worst p95 (4.35 ms) is about half of
  the 8 ms bar; the CPU already holds 60 fps here.
- With other work on the machine the same frame misses the bar (p95 8.4 to
  19 ms): CPU painting competes for cores and memory bandwidth, which a GPU
  canvas would not. A slower or busy machine is the case for the GPU; none was
  measured idle.
- GitHub's Linux runner (PR #25, a quiet run) agrees with the quiet group:
  3840 × 2160 full p95 2.41 ms (scale 1) and 2.87 ms (scale 2), scroll p95
  2.39 and 2.83 ms.
- Scrolling moves the drawn pixels (`scroll_rect`) and repaints the uncovered
  strip; scroll p50 is mostly that copy (about 33 MB at 4K). Before the fix
  that followed this gate, about one scroll step in seven repainted the whole
  list (a row built in the overscan measured off its estimate); now every
  step of the chat moves pixels (440 of 440 ticks in `frame_bench`).

## Decision gate: Mobile 120 Hz (Android Vulkan & iOS Metal)

`lipos-mobile` ships both `SoftPresenter` (`softbuffer` over `ANativeWindow` /
UIKit `CALayer`) and a dirty-row `GpuPresenter` (`wgpu` Vulkan on Android and
Metal on iOS, enabled by default under `Backend::Auto`). As on desktop, Lipos
renders into its CPU pixel buffer with `scroll_rect` + dirty-row upload so idle
frames present **0 frames** (and `CADisplayLink` pauses on iOS).

Rule: open a follow-up full `lipos-wgpu` GPU `Canvas` plan only if an
unthrottled mid-range ARM phone exceeds **4.2 ms p95** (half of an `8.33 ms`
120 Hz ProMotion / Android 120 Hz frame) — or **8.0 ms p95** at 60 Hz — on
`frame_bench --only chat` full repaint or scroll.

Fresh host baseline (2026-12-20, release `frame_bench --only chat`) alongside
the target mobile framebuffer budget (`390 × 844` @ `3×` = `1170 × 2532` ≈
2.96M px, ~36% of 4K's 8.29M px and ~1.43× 1080p's 2.07M px):

| Target / Viewport | Scale | Full p50 ms | Full p95 ms | Scroll p50 ms | Scroll p95 ms |
|---|---|---|---|---|---|
| Host baseline (`1920 × 1080`, 2.07M px) | 1 | 0.60 | 0.71 | 0.23 | 0.26 |
| Host baseline (`1920 × 1080`, 2.07M px) | 2 | 0.79 | 0.87 | 0.27 | 0.32 |
| Host baseline (`3840 × 2160`, 8.29M px) | 1 | 2.29 | 2.89 | 1.25 | 1.55 |
| Host baseline (`3840 × 2160`, 8.29M px) | 2 | 2.81 | 3.40 | 1.63 | 2.02 |
| Android mid-range (`1170 × 2532`, 120 Hz) | 3 | pending device | pending device | pending device | pending device |
| iPhone ProMotion (`1170 × 2532`, 120 Hz) | 3 | pending device | pending device | pending device | pending device |

- **Current verdict: no-go on a full GPU `Canvas` today.** CPU rendering with
  `scroll_rect` + dirty-row `GpuPresenter` keeps mobile-sized viewports well
  within budget; record physical ARM numbers in [platform-matrix.md](platform-matrix.md)
  and revisit this gate only if on-device p95 crosses `4.2 ms`.
