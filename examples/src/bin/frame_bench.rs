// SPDX-License-Identifier: MIT OR Apache-2.0
//! CPU paint time per frame, the baseline a GPU backend is measured against:
//! `cargo run --release -p lipos-examples --bin frame_bench [-- --only chat] [--png chat.png]`
//! (`--png` writes the 1920×1080 chat frame after its scroll run).
//!
//! Only `Renderer::render` is timed (painting plus damage submission); layout
//! runs outside it. A tick may render several damage rectangles; their times
//! add up to the tick's paint time.
//!
//! - "full" repaints the whole surface.
//! - "focus" presses Tab: a damage-only repaint of the focus ring's old and
//!   new place.
//! - "scroll" (the chat) scrolls 40 logical px per tick through the App, which moves
//!   pixels with `scroll_rect` where it can and repaints the uncovered strip.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use lipos::event::{Event, KeyCode, Modifiers, ScrollUnit};
use lipos::layout::{Point, Rect};
use lipos::render::{BufferTarget, Canvas, Renderer, SharedTarget, TargetRenderer};
use lipos::{App, IntoNode, Node};

const RUNS: usize = 100;
const WARM_UP: usize = 10;

/// One tick's paint: how long its renders took and how many pixels they
/// touched (a `scroll_rect` call counts the whole area it moved).
type Sample = (Duration, f32);

struct Timed {
    inner: TargetRenderer<BufferTarget>,
    samples: Rc<RefCell<Vec<Sample>>>,
}

impl Renderer for Timed {
    fn render(&mut self, damage: Option<Rect>, draw: &mut dyn FnMut(&mut dyn Canvas)) {
        let (w, h) = self.inner.size();
        let area = damage.map_or(w as f32 * h as f32, |d| d.w * d.h);
        let start = Instant::now();
        self.inner.render(damage, draw);
        self.samples.borrow_mut().push((start.elapsed(), area));
    }

    fn size(&self) -> (u32, u32) {
        self.inner.size()
    }
}

/// Paint time statistics of a run of ticks.
struct Stats {
    p50: f64,
    p95: f64,
    /// Mean pixels touched per tick (moved or repainted).
    px: f32,
}

fn stats(ticks: &[Sample]) -> Stats {
    let mut ms: Vec<f64> = ticks.iter().map(|s| s.0.as_secs_f64() * 1e3).collect();
    ms.sort_by(f64::total_cmp);
    let at = |q: f64| ms.get(((ms.len().max(1) - 1) as f64 * q) as usize).copied();
    Stats {
        p50: at(0.5).unwrap_or(0.0),
        p95: at(0.95).unwrap_or(0.0),
        px: ticks.iter().map(|s| s.1).sum::<f32>() / ticks.len().max(1) as f32,
    }
}

/// An App over a timed renderer, ticked once so later ticks are steady.
struct Bench {
    app: App,
    samples: Rc<RefCell<Vec<Sample>>>,
    target: SharedTarget<BufferTarget>,
}

impl Bench {
    fn new(root: Box<dyn Node>, (w, h): (u32, u32), scale: f32, system_fonts: bool) -> Self {
        let samples = Rc::new(RefCell::new(Vec::new()));
        let target: SharedTarget<BufferTarget> = Rc::new(RefCell::new(BufferTarget::new(w, h)));
        let renderer = Box::new(Timed {
            inner: TargetRenderer::from_shared(Rc::clone(&target)),
            samples: Rc::clone(&samples),
        });
        let mut app = if system_fonts {
            App::with_fonts(root, renderer, lipos_winit::system_fonts())
        } else {
            App::new(root, renderer)
        };
        app.set_scale(scale);
        app.tick(&[]);
        Self {
            app,
            samples,
            target,
        }
    }

    /// One tick's summed paint time and repainted pixels.
    fn tick(&mut self, events: &[Event]) -> Sample {
        let from = self.samples.borrow().len();
        self.app.tick(events);
        let samples = self.samples.borrow();
        samples[from..]
            .iter()
            .fold((Duration::ZERO, 0.0), |(t, px), s| (t + s.0, px + s.1))
    }

    /// `RUNS` ticks after `WARM_UP`, each with `events()`, before each tick
    /// `before()`.
    fn run(&mut self, mut before: impl FnMut(&mut App), events: &[Event]) -> Stats {
        let mut ticks = Vec::with_capacity(RUNS);
        for i in 0..WARM_UP + RUNS {
            before(&mut self.app);
            let sample = self.tick(events);
            if i >= WARM_UP {
                ticks.push(sample);
            }
        }
        stats(&ticks)
    }
}

fn scene(name: &str) -> Box<dyn Node> {
    match name {
        "app_dashboard" => lipos_examples::dashboard().into_node(),
        "app_settings" => lipos_examples::AppSettings::new().into_node(),
        _ => lipos_examples::PeopleTable::new().into_node(),
    }
}

/// The earlier scenes: full repaint and focus move (bundled fonts).
fn apps() {
    println!("| scene | size | scale | full p50 ms | full p95 ms | focus p50 ms | focus px |");
    println!("|---|---|---|---|---|---|---|");
    let tab = [
        Event::KeyPress {
            key: KeyCode::Tab,
            modifiers: Modifiers::default(),
        },
        Event::KeyRelease { key: KeyCode::Tab },
    ];
    for name in ["app_dashboard", "app_settings", "people_table"] {
        for size in [(1280, 800), (1920, 1080), (3840, 2160)] {
            for scale in [1.0, 2.0] {
                let mut bench = Bench::new(scene(name), size, scale, false);
                let full = bench.run(App::mark_dirty, &[]);
                let focus = bench.run(|_| {}, &tab);
                println!(
                    "| {name} | {}×{} | {scale} | {:.2} | {:.2} | {:.3} | {:.0} |",
                    size.0, size.1, full.p50, full.p95, focus.p50, focus.px
                );
            }
        }
    }
}

/// The text-heavy chat with system fonts (Vietnamese and emoji fall back to
/// the system's faces, as in a desktop app): full repaint and 40 px scroll.
fn chat(png: Option<&str>) {
    println!("| scene | size | scale | full p50 ms | full p95 ms | scroll p50 ms | scroll p95 ms | scroll px touched |");
    println!("|---|---|---|---|---|---|---|---|");
    for size in [(1920, 1080), (3840, 2160)] {
        for scale in [1.0, 2.0] {
            let (list, _handle) = lipos_examples::chat_scene();
            let mut bench = Bench::new(list.into_node(), size, scale, true);
            let full = bench.run(App::mark_dirty, &[]);
            // `tick` takes physical pixels: the centre of the window, 40 logical px.
            let centre = Point::new(size.0 as f32 / 2.0, size.1 as f32 / 2.0);
            let step = [Event::Scroll {
                pos: centre,
                delta_x: 0.0,
                delta_y: -40.0 * scale,
                unit: ScrollUnit::Pixels,
            }];
            let scroll = bench.run(|_| {}, &step);
            if let (Some(path), (1920, 1080), 1.0) = (png, size, scale) {
                let target = bench.target.borrow();
                let bytes = lipos::testing::png(target.pixels(), size.0, size.1);
                std::fs::write(path, bytes).expect("write the PNG");
            }
            println!(
                "| chat | {}×{} | {scale} | {:.2} | {:.2} | {:.2} | {:.2} | {:.0} |",
                size.0, size.1, full.p50, full.p95, scroll.p50, scroll.p95, scroll.px
            );
        }
    }
}

fn main() {
    let only = std::env::args().skip_while(|a| a != "--only").nth(1);
    if only.as_deref().is_none_or(|o| o == "apps") {
        apps();
    }
    if only.as_deref().is_none_or(|o| o == "chat") {
        let png = std::env::args().skip_while(|a| a != "--png").nth(1);
        chat(png.as_deref());
    }
}
