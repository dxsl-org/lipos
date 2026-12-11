// SPDX-License-Identifier: MIT OR Apache-2.0
//! CPU paint time per frame, the baseline a GPU backend is measured against:
//! `cargo run --release -p lipos-examples --bin frame_bench`.
//!
//! Only `Renderer::render` is timed (painting plus damage submission); layout
//! runs outside it. "full" repaints the whole surface; "focus" presses Tab, a
//! damage-only repaint of the focus ring's old and new place.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use lipos::event::{Event, KeyCode, Modifiers};
use lipos::layout::Rect;
use lipos::render::{BufferTarget, Canvas, Renderer, TargetRenderer};
use lipos::{App, IntoNode, Node};

const RUNS: usize = 100;

/// One timed `render` call: how long it took and how many pixels it repainted.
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

fn median(samples: &[Sample]) -> (f64, f32) {
    let mut times: Vec<Duration> = samples.iter().map(|s| s.0).collect();
    times.sort();
    let area = samples.iter().map(|s| s.1).sum::<f32>() / samples.len().max(1) as f32;
    let ms = times
        .get(times.len() / 2)
        .map_or(0.0, |t| t.as_secs_f64() * 1e3);
    (ms, area)
}

/// Median paint time and repainted pixels of a full repaint and of a focus move.
fn measure(root: Box<dyn Node>, (w, h): (u32, u32), scale: f32) -> [(f64, f32); 2] {
    let samples = Rc::new(RefCell::new(Vec::new()));
    let renderer = Timed {
        inner: TargetRenderer::new(BufferTarget::new(w, h)),
        samples: Rc::clone(&samples),
    };
    let mut app = App::new(root, Box::new(renderer));
    app.set_scale(scale);
    app.tick(&[]);
    samples.borrow_mut().clear();
    for _ in 0..RUNS {
        app.mark_dirty();
        app.tick(&[]);
    }
    let full = median(&samples.borrow());
    samples.borrow_mut().clear();
    let tab = KeyCode::Tab;
    for _ in 0..RUNS {
        app.tick(&[
            Event::KeyPress {
                key: tab,
                modifiers: Modifiers::default(),
            },
            Event::KeyRelease { key: tab },
        ]);
    }
    let focus = median(&samples.borrow());
    [full, focus]
}

fn scene(name: &str) -> Box<dyn Node> {
    match name {
        "app_dashboard" => lipos_examples::dashboard().into_node(),
        "app_settings" => lipos_examples::AppSettings::new().into_node(),
        _ => lipos_examples::PeopleTable::new().into_node(),
    }
}

fn main() {
    println!("| scene | size | scale | full ms | full px | focus ms | focus px |");
    println!("|---|---|---|---|---|---|---|");
    for name in ["app_dashboard", "app_settings", "people_table"] {
        for size in [(1280, 800), (1920, 1080), (3840, 2160)] {
            for scale in [1.0, 2.0] {
                let [full, focus] = measure(scene(name), size, scale);
                println!(
                    "| {name} | {}×{} | {scale} | {:.2} | {:.0} | {:.3} | {:.0} |",
                    size.0, size.1, full.0, full.1, focus.0, focus.1
                );
            }
        }
    }
}
