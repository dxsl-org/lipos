// SPDX-License-Identifier: MIT OR Apache-2.0
//! The demo apps (`ui/app_*.lipos`): first frames, and what they do.

mod common;

use std::time::{Duration, Instant};

use common::{check_frames, check_script, tree, Example};
use lipos::prelude::*;
use lipos::testing::Harness;
use lipos_examples::*;

const CTRL: Modifiers = Modifiers::new(false, true, false, false);

const EXAMPLES: &[Example] = &[
    ("app_image_gen", image_gen_with_code, (280, 380)),
    ("app_settings", || tree(AppSettings::new()), (420, 400)),
    ("app_settings_about", settings_about, (420, 400)),
    ("app_dashboard", || tree(dashboard()), (640, 400)),
    ("app_notes", || tree(AppNotes::new()), (560, 400)),
];

/// The generator with its code already made (synchronously, no thread).
fn image_gen_with_code() -> Box<dyn lipos::Node> {
    let ui = AppImageGen::new();
    generated_image().set(Some(block_code(&ui.text.value())));
    tree(ui)
}

/// Set before the first frame: the About tab shows highlighted at once.
fn settings_about() -> Box<dyn lipos::Node> {
    let ui = AppSettings::new();
    ui.page.set(2);
    tree(ui)
}

#[test]
fn apps_draw_their_recorded_frames() {
    check_frames("apps.frames", EXAMPLES);
}

#[test]
fn apps_script_frames_match_on_a_supplied_renderer() {
    check_script(EXAMPLES);
}

/// Tick `ui` until `done` holds (values from other threads arrive at ticks).
fn tick_until(ui: &mut Harness, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(5), "timed out");
        std::thread::sleep(Duration::from_millis(2));
        ui.frame();
    }
}

#[test]
fn image_gen_makes_the_code_on_a_worker_thread() {
    let app = AppImageGen::new();
    let mut ui = Harness::new(app.clone(), (280, 380));
    let blank = ui.frame();
    let _worker = start_image_gen(ui.app(), &app);
    assert!(*app.busy.get());
    let image = generated_image();
    tick_until(&mut ui, || !*app.busy.get());
    // `Bitmap` equality is identity; compare the pixels.
    let pixels = |text: &str| block_code(text).pixels().to_vec();
    assert_eq!(
        image.get().as_ref().map(|b| b.pixels().to_vec()),
        Some(pixels("Lipos"))
    );
    let first = ui.frame();
    assert_ne!(first, blank, "the image is shown");

    ui.click(200.0, 65.0);
    ui.type_text("!");
    assert_eq!(app.text.value(), "Lipos!");
    tick_until(&mut ui, || !*app.busy.get());
    assert_eq!(
        image.get().as_ref().map(|b| b.pixels().to_vec()),
        Some(pixels("Lipos!"))
    );
    assert_ne!(ui.frame(), first);
}

#[test]
fn settings_switch_pages_and_theme() {
    let app = AppSettings::new();
    let mut ui = Harness::new(app.clone(), (420, 400));
    ui.app().follow_palette(settings_palette(&app));
    ui.click(138.0, 77.0);
    assert_eq!(app.page.value(), 1);
    ui.advance(200);
    let light = ui.frame();

    ui.click(34.0, 115.0);
    assert!(*app.dark.get(), "the checkbox sets dark mode");
    let dark = ui.frame();
    // The window is cleared with the dark theme's background (BGRA).
    let bg = DARK_THEME.bg();
    let at = |x: usize, y: usize| &dark[(y * 420 + x) * 4..][..4];
    assert_eq!(at(410, 350), [bg.b(), bg.g(), bg.r(), 0xff]);
    assert_ne!(dark, light);

    ui.click(212.0, 77.0);
    assert_eq!(app.page.value(), 2);
    ui.click(57.0, 77.0);
    assert_eq!(app.page.value(), 0);

    let close = ui.app().close_handle();
    app.on_close(move || close.close());
    ui.click(376.0, 368.0);
    assert!(
        ui.app().take_close_request(),
        "Close asks the runner to close"
    );
    assert!(!ui.app().take_close_request(), "once");
}

#[test]
fn dashboard_ticks_feed_gauges_and_charts() {
    let app = dashboard();
    let mut ui = Harness::new(app.clone(), (640, 400));
    let (cpu, history) = (app.cpu.value(), app.cpu_history.value());
    ui.take_damage();
    ui.advance(500);
    assert_eq!(app.ticks.value(), 1);
    assert_ne!(app.cpu.value(), cpu);
    assert_eq!(app.cpu_history.get().len(), 40, "keeps the last 40");
    assert_eq!(app.cpu_history.get().last(), Some(&app.cpu.value()));
    assert_ne!(app.cpu_history.value(), history);
    assert!(ui.take_damage().is_some());

    ui.click(304.0, 28.0);
    assert!(!*app.live.get(), "Pause stops the timer");
    ui.advance(2000);
    assert_eq!(app.ticks.value(), 1);
    ui.click(304.0, 28.0);
    ui.advance(1000);
    assert_eq!(app.ticks.value(), 3);
}

/// Headless cost of a running dashboard: `cargo test --release -p
/// lipos-examples --test apps -- --ignored --nocapture`.
#[test]
#[ignore = "measurement"]
fn dashboard_hundred_frames() {
    let mut ui = Harness::new(dashboard(), (640, 400));
    for dt in [16, 500] {
        let (mut drawn, mut area) = (0, 0);
        let start = Instant::now();
        for _ in 0..100 {
            drawn += usize::from(ui.app().tick_with_dt(&[], dt));
            area += ui.take_damage().map_or(0, |r| r.w as usize * r.h as usize);
        }
        let elapsed = start.elapsed();
        println!("100 ticks of {dt} ms: {elapsed:?}, {drawn} drawn, {area} px repainted");
    }
}

#[test]
fn notes_select_edit_add_delete() {
    let app = AppNotes::new();
    let mut ui = Harness::new(app.clone(), (560, 400));
    assert_eq!(app.notes.get().len(), 200);

    ui.click(60.0, 69.0);
    assert_eq!(app.current.value(), 1);
    assert_eq!(app.draft.value(), app.notes.get().row(1).body);

    ui.click(380.0, 200.0);
    ui.press_with(KeyCode::Char('a'), CTRL);
    ui.type_text("Shopping\nmore milk");
    let note = app.notes.get().row(1);
    assert_eq!(note.title, "Shopping", "the title is the first line");
    assert_eq!(note.body, "Shopping\nmore milk");

    ui.click(30.0, 376.0);
    assert_eq!(app.notes.get().len(), 201);
    assert_eq!(app.current.value(), 0);
    assert_eq!(app.notes.get().row(0).title, "New note");
    ui.click(90.0, 376.0);
    assert_eq!(app.notes.get().len(), 200);
    assert_eq!(app.current.value(), -1);
    assert_eq!(app.notes.get().row(0).title, "Groceries");
}

#[test]
fn notes_copy_and_paste_between_notes() {
    let app = AppNotes::new();
    let mut ui = Harness::new(app.clone(), (560, 400));
    ui.click(60.0, 43.0);
    ui.click(380.0, 200.0);
    ui.press_with(KeyCode::Char('a'), CTRL);
    ui.press_with(KeyCode::Char('c'), CTRL);

    ui.click(60.0, 69.0);
    ui.click(380.0, 200.0);
    ui.press_with(KeyCode::End, CTRL);
    ui.press(KeyCode::Enter);
    ui.press_with(KeyCode::Char('v'), CTRL);
    let groceries = app.notes.get().row(0).body;
    let note = app.notes.get().row(1);
    assert!(
        note.body.ends_with(&format!("\n{groceries}")),
        "{:?}",
        note.body
    );
    assert_eq!(note.title, "Release checklist");
}

#[test]
fn notes_draw_cjk_from_a_fallback_font() {
    let mut plain = Harness::new(AppNotes::new(), (560, 400));
    let mut cjk = Harness::new(AppNotes::new(), (560, 400));
    if add_cjk_fallback(cjk.app()).is_none() {
        eprintln!("no CJK font on this system; skipped");
        return;
    }
    // Only the third row (你好，世界) differs: tofu boxes against glyphs.
    let (a, b) = (plain.frame(), cjk.frame());
    let row = |f: &[u8], y: usize| f[y * 560 * 4..][..200 * 4].to_vec();
    assert_eq!(row(&a, 69), row(&b, 69));
    assert!((84..106).any(|y| row(&a, y) != row(&b, y)));
}
