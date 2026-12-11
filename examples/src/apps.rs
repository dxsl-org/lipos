// SPDX-License-Identifier: MIT OR Apache-2.0
//! Rust functions the `.lipos` files of this group name.
//!
//! The demo apps (`ui/app_*.lipos`) keep their UI in `.lipos`; what `.lipos`
//! cannot say lives here: a worker thread, a theme that follows a property,
//! Rust-only chart widgets and sample data.

use std::sync::mpsc;

use lipos::prelude::*;
use lipos::text::FontId;

use crate::{AppDashboard, AppImageGen, AppNote, AppSettings};

// ─── AppImageGen ─────────────────────────────────────────────────────────────

thread_local! {
    static GENERATED: Signal<Option<Bitmap>> = Signal::new(None);
}

/// The bitmap `AppImageGen` shows (`Image { source: generated_image; }`):
/// one signal per UI thread, shared by every caller on it, so the desktop
/// runner, a test and the worker's receiver all reach the same image.
pub fn generated_image() -> Signal<Option<Bitmap>> {
    GENERATED.with(Signal::clone)
}

/// Cells per side of a block code.
const CODE_CELLS: u32 = 25;
/// Pixels per cell.
const CODE_CELL_PX: u32 = 8;

/// A QR-like block code of `text`: three corner markers and a grid of cells
/// set from a hash of the text, 200 × 200 pixels. Pure and `Send`, so a
/// worker thread can make it.
pub fn block_code(text: &str) -> Bitmap {
    let size = CODE_CELLS * CODE_CELL_PX;
    let mut hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    let hue = (hash >> 56) as u8;
    let ink = [96 + hue / 3, 40, 120u8.wrapping_sub(hue / 4), 255]; // BGRA
    let mut cells = vec![false; (CODE_CELLS * CODE_CELLS) as usize];
    for (i, cell) in cells.iter_mut().enumerate() {
        if i % 64 == 0 {
            // xorshift: 64 more bits.
            hash ^= hash << 13;
            hash ^= hash >> 7;
            hash ^= hash << 17;
        }
        *cell = hash >> (i % 64) & 1 == 1;
    }
    let n = CODE_CELLS as i32;
    let marker = |x: i32, y: i32| {
        // Corner squares: a ring of 7 with a 3 × 3 centre.
        let corners = [(0, 0), (n - 7, 0), (0, n - 7)];
        corners.iter().find_map(|&(cx, cy)| {
            let (dx, dy) = (x - cx, y - cy);
            ((0..7).contains(&dx) && (0..7).contains(&dy)).then(|| {
                let ring = dx == 0 || dy == 0 || dx == 6 || dy == 6;
                let centre = (2..5).contains(&dx) && (2..5).contains(&dy);
                ring || centre
            })
        })
    };
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (x, y) = ((px / CODE_CELL_PX) as i32, (py / CODE_CELL_PX) as i32);
            let on = marker(x, y).unwrap_or(cells[(y * n + x) as usize]);
            pixels.extend_from_slice(if on { &ink } else { &[255, 255, 255, 255] });
        }
    }
    Bitmap::from_bgra(size, size, pixels).expect("pixels match the size")
}

/// Generate `ui`'s image on a worker thread: each edit sends the text to the
/// worker, which sends the bitmap back through `App::channel`; it reaches
/// [`generated_image`] at the app's next tick. Returns the worker's handle
/// (it ends when the app is dropped).
pub fn start_image_gen(app: &mut App, ui: &AppImageGen) -> std::thread::JoinHandle<()> {
    let results = app.channel({
        let (image, busy) = (generated_image(), ui.busy.clone());
        move |bitmap: Bitmap| {
            image.set(Some(bitmap));
            busy.set(false);
        }
    });
    let (requests, inbox) = mpsc::channel::<String>();
    let worker = std::thread::spawn(move || {
        while let Ok(mut text) = inbox.recv() {
            // Only the newest text matters.
            while let Ok(newer) = inbox.try_recv() {
                text = newer;
            }
            if !results.send(block_code(&text)) {
                break;
            }
        }
    });
    ui.busy.set(true);
    let _ = requests.send(ui.text.value());
    ui.on_changed(move |text| {
        let _ = requests.send(text);
    });
    worker
}

// ─── AppSettings ─────────────────────────────────────────────────────────────

/// The palette `ui`'s dark-mode checkbox picks, for
/// `app.follow_palette(settings_palette(&ui))`: the app redraws in it on
/// every switch.
pub fn settings_palette(ui: &AppSettings) -> Computed<SystemPalette> {
    ui.dark.map(|&dark| {
        if dark {
            SystemPalette::Dark
        } else {
            SystemPalette::Light
        }
    })
}

// ─── AppDashboard ────────────────────────────────────────────────────────────

/// Samples a chart draws (`extern type AppSamples;` in `.lipos`).
pub type AppSamples = Vec<f32>;

/// Append `value` to `samples`, keeping the last `keep`.
pub fn push_sample(samples: &Signal<AppSamples>, value: f32, keep: usize) {
    samples.update(|v| {
        v.push(value);
        if v.len() > keep {
            v.drain(..v.len() - keep);
        }
    });
}

/// The dashboard with its charts: a `LineChart` of the CPU history and a
/// `BarChart` of requests, both Rust-only widgets placed in its `slot`.
/// Charts take all the space they are offered, so each sits in a fixed box.
pub fn dashboard() -> AppDashboard {
    let ui = AppDashboard::new();
    ui.cpu_history
        .set((0..40).map(|t| 0.4 + 0.2 * wobble(t)).collect());
    ui.requests
        .set((0..12).map(|t| 30.0 + 50.0 * wobble(t + 7)).collect());
    let cpu = LineChart::new()
        .series(Series::themed(ui.cpu_history.clone()))
        .y_range(0.0, 1.0)
        .grid(true);
    let requests = BarChart::new(ui.requests.clone())
        .labels(
            (9..21)
                .map(|h| {
                    if h % 3 == 0 {
                        format!("{h}h")
                    } else {
                        String::new()
                    }
                })
                .collect(),
        )
        .show_values(false)
        .y_max(100.0)
        .color(Color::rgb(217, 119, 6));
    ui.set_children([
        Card::new(lipos::column![cpu].width(340.0).height(230.0)).into_node(),
        Card::new(lipos::column![requests].width(234.0).height(230.0)).into_node(),
    ]);
    ui
}

/// `0..1`, the same for the same `t`.
fn wobble(t: i32) -> f32 {
    ((t * 37 + 11) % 100) as f32 / 100.0
}

// ─── AppNotes ────────────────────────────────────────────────────────────────

/// `n` notes to start with; the third is in Chinese and Japanese, drawn from a
/// fallback font when one is registered ([`add_cjk_fallback`]).
pub fn sample_notes(n: usize) -> ModelRc<AppNote> {
    let notes = VecModel::new();
    for i in 0..n {
        let body = match i {
            0 => String::from("Groceries\nmilk, eggs, bread"),
            1 => String::from("Release checklist\n- docs\n- examples\n- changelog"),
            2 => String::from("你好，世界\n日本語のメモ"),
            _ => format!("Note {i}\nSomething to remember, number {i}."),
        };
        notes.push(AppNote {
            title: first_line(&body),
            body,
        });
    }
    ModelRc::new(notes)
}

/// A note's title: its first line, or "Untitled".
pub fn first_line(text: &str) -> String {
    match text.lines().next().map(str::trim) {
        Some(line) if !line.is_empty() => line.to_string(),
        _ => String::from("Untitled"),
    }
}

/// Font files with CJK glyphs, tried in order. Lipos bundles none.
pub const CJK_FONTS: &[&str] = &[
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/System/Library/Fonts/PingFang.ttc",
    "C:\\Windows\\Fonts\\msyh.ttc",
];

/// Register the first CJK font found on this system as a fallback for
/// characters the bundled fonts lack; `None` when there is none.
pub fn add_cjk_fallback(app: &mut App) -> Option<FontId> {
    let id = CJK_FONTS.iter().find_map(|path| {
        let bytes = std::fs::read(path).ok()?;
        app.register_font("cjk", &bytes)
    })?;
    app.add_fallback_font(id);
    Some(id)
}
