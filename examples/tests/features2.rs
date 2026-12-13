// SPDX-License-Identifier: MIT OR Apache-2.0
//! The second group of feature examples: first frames, and what they do.

mod common;

use common::{check_frames, check_script, tree, Example};
use lipos::prelude::*;
use lipos::testing::Harness;
use lipos_examples::*;

const EXAMPLES: &[Example] = &[
    ("animation", || tree(AnimationExample::new()), (240, 120)),
    ("boxes", || tree(Boxes::new()), (260, 230)),
    ("context_menu", || tree(ContextMenu::new()), (260, 160)),
    ("booking", || tree(Booking::new()), (380, 330)),
    ("drawing", || tree(DrawingExample::new()), (280, 110)),
    ("flex", || tree(FlexExample::new()), (330, 300)),
    ("focus", || tree(Focus::new()), (280, 200)),
    ("form_grid", || tree(FormGrid::new()), (460, 220)),
    ("keys", || tree(Keys::new()), (320, 100)),
    ("media_gallery", || tree(MediaGallery::new()), (380, 200)),
    ("menu_editor", || tree(MenuEditor::new()), (300, 200)),
    ("people_table", || tree(PeopleTable::new()), (380, 260)),
    ("rich_text", || tree(RichTextExample::new()), (360, 260)),
    ("chat_transcript", || tree(chat_transcript()), (520, 1100)),
    (
        "settings_controls",
        || tree(SettingsControls::new()),
        (340, 260),
    ),
    ("styled_text", || tree(StyledText::new()), (320, 330)),
    ("text_fields", || tree(TextFields::new()), (300, 260)),
    ("timer", || tree(TimerExample::new()), (240, 120)),
    ("image_downscale_8x", downscale_8x, (130, 80)),
    ("radial_gradient_card", radial_card, (220, 120)),
    ("rotated_card_15deg", rotated_card, (240, 170)),
    ("scaled_layer_opacity_half", scaled_half, (260, 200)),
];

/// A card filled with a radial gradient, its light off-center.
fn radial_card() -> Box<dyn lipos::Node> {
    let mut paint = Paint::radial([
        Color::rgb(255, 236, 170),
        Color::rgb(236, 110, 60),
        Color::rgb(90, 30, 80),
    ]);
    if let Paint::Radial(g) = &mut paint {
        g.center = lipos::layout::Point::new(0.3, 0.3);
    }
    tree(
        lipos::column![Decoration::new(Text::new("Radial"))
            .padding(30.0)
            .background(paint)
            .border_radius(12.0)]
        .padding(16.0),
    )
}

/// A card with two lines of text.
fn sample_card() -> lipos::widgets::Card {
    lipos::widgets::Card::new(
        lipos::column![Text::new("Turned card"), Text::new("Second line")].gap(8.0),
    )
    .padding(12.0)
}

fn rotated_card() -> Box<dyn lipos::Node> {
    let card =
        lipos::widgets::Transform::new(sample_card()).transform(lipos::math::Affine::rotate(15.0));
    tree(lipos::column![card].padding(40.0))
}

/// The card enlarged 1.5× (drawn straight through, no buffer) at half
/// opacity.
fn scaled_half() -> Box<dyn lipos::Node> {
    let faded = Decoration::new(sample_card()).opacity(0.5);
    let card =
        lipos::widgets::Transform::new(faded).transform(lipos::math::Affine::scale(1.5, 1.5));
    tree(lipos::column![card].padding(50.0))
}

/// A 256 px bitmap of one-pixel stripes and rings, drawn at 32 px (through
/// the halvings: even tones, no moiré) next to a 4× shrink of it.
fn downscale_8x() -> Box<dyn lipos::Node> {
    let px = (0..256u32 * 256)
        .flat_map(|i| {
            let (x, y) = ((i % 256) as i32 - 128, (i / 256) as i32 - 128);
            let on = if y < 0 {
                x & 1 == 0
            } else {
                ((x * x + y * y) / 64) & 1 == 0
            };
            let v = if on { 255 } else { 0 };
            [v, v / 2, 0, 255]
        })
        .collect();
    let stripes = Bitmap::from_bgra(256, 256, px).unwrap();
    tree(
        lipos::row![
            Image::new(stripes.clone()).width(32.0).height(32.0),
            Image::new(stripes)
                .width(80.0)
                .height(64.0)
                .fit(lipos::widgets::Fit::Contain),
        ]
        .padding(8.0),
    )
}

#[test]
fn feature_examples_2_draw_their_recorded_frames() {
    check_frames("features2.frames", EXAMPLES);
}

#[test]
fn features2_script_frames_match_on_a_supplied_renderer() {
    check_script(EXAMPLES);
}

#[test]
fn boxes_fade_button_toggles_opacity() {
    let b = Boxes::new();
    let mut ui = Harness::new(b.clone(), (260, 230));
    ui.click(30.0, 175.0);
    assert_eq!(*b.fade.get(), 0.3);
}

#[test]
fn text_fields_count_edits_and_submit() {
    let t = TextFields::new();
    let mut ui = Harness::new(t.clone(), (300, 260));
    ui.click(100.0, 24.0);
    ui.type_text("Ada Lovelace Byron");
    ui.press(KeyCode::Enter);
    assert_eq!(*t.name.get(), "Ada Lovelace");
    assert!(*t.edits.get() > 0);
    assert_eq!(*t.submitted_name.get(), "Ada Lovelace");
}

#[test]
fn keys_arrows_move_the_marker_and_clamp() {
    let k = Keys::new();
    let mut ui = Harness::new(k.clone(), (320, 100));
    ui.click(100.0, 50.0);
    ui.press(KeyCode::Right);
    ui.press(KeyCode::Down);
    ui.press(KeyCode::Down);
    for _ in 0..5 {
        ui.press(KeyCode::Right);
    }
    assert_eq!((*k.x.get(), *k.y.get()), (4, 3));
}

#[test]
fn focus_button_focuses_the_field_and_lock_disables_search() {
    let f = Focus::new();
    let mut ui = Harness::new(f.clone(), (280, 200));
    ui.click(40.0, 60.0); // "Focus search"
    ui.type_text("abc");
    assert_eq!(*f.query.get(), "abc");
    ui.click(40.0, 95.0); // "Search"
    assert_eq!(*f.searches.get(), 1);
    ui.click(160.0, 60.0); // "Toggle lock"
    assert!(*f.locked.get());
    ui.click(40.0, 95.0);
    assert_eq!(*f.searches.get(), 1);
}

#[test]
fn timer_counts_seconds_and_stops() {
    let t = TimerExample::new();
    let mut ui = Harness::new(t.clone(), (240, 120));
    for _ in 0..3 {
        ui.advance(1000);
    }
    assert_eq!(*t.seconds.get(), 3);
    ui.click(30.0, 67.0); // "Stop"
    assert!(!*t.running.get());
    ui.advance(2000);
    assert_eq!(*t.seconds.get(), 3);
}

#[test]
fn animation_moves_to_the_new_state_over_time() {
    let a = AnimationExample::new();
    let mut ui = Harness::new(a.clone(), (240, 120));
    let off = ui.frame();
    ui.click(30.0, 25.0);
    assert!(*a.on.get());
    ui.advance(100);
    let mid = ui.frame();
    ui.advance(400);
    let end = ui.frame();
    assert_ne!(off, mid);
    assert_ne!(mid, end);
    ui.advance(200);
    assert_eq!(end, ui.frame());
}

#[test]
fn drawing_repaints_when_level_changes() {
    let d = DrawingExample::new();
    let mut ui = Harness::new(d.clone(), (280, 110));
    let before = ui.frame();
    ui.click(48.0, 76.0); // "+"
    assert!((*d.level.get() - 0.6).abs() < 1e-6);
    assert_ne!(before, ui.frame());
}

#[test]
fn context_menu_opens_at_a_right_click_and_its_items_act() {
    let c = ContextMenu::new();
    let mut ui = Harness::new(c.clone(), (260, 160));
    ui.frame();
    let (pos, button) = (lipos::layout::Point::new(60.0, 30.0), MouseButton::Right);
    ui.send(&[
        Event::MousePress { pos, button },
        Event::MouseRelease { pos, button },
    ]);
    ui.frame();
    ui.click(80.0, 85.0);
    assert_eq!(*c.note.get(), "Deleted");
}

#[test]
fn settings_controls_step_with_keys() {
    let s = SettingsControls::new();
    let mut ui = Harness::new(s.clone(), (340, 260));
    ui.click(130.0, 150.0);
    ui.press(KeyCode::Up);
    assert_eq!(*s.delay.get(), 350);
    ui.click(20.0, 20.0);
    assert!(!*s.autostart.get());
}

#[test]
fn menu_editor_bar_and_context_menus_act() {
    let m = MenuEditor::new();
    let mut ui = Harness::new(m.clone(), (300, 200));
    ui.frame();
    ui.click(60.0, 12.0); // View
    ui.frame();
    ui.press(KeyCode::Down);
    ui.press(KeyCode::Enter);
    ui.frame();
    assert!(!*m.wrap.get());
    let (pos, button) = (lipos::layout::Point::new(60.0, 50.0), MouseButton::Right);
    ui.send(&[
        Event::MousePress { pos, button },
        Event::MouseRelease { pos, button },
    ]);
    ui.frame();
    ui.press(KeyCode::Down);
    ui.press(KeyCode::Enter);
    assert_eq!(*m.text.get(), "", "Clear");
}

#[test]
fn form_grid_fields_edit_and_the_splitter_moves() {
    let f = FormGrid::new();
    let mut ui = Harness::new(f.clone(), (460, 220));
    ui.frame();
    ui.click(200.0, 48.0);
    ui.press(KeyCode::End);
    ui.type_text(" Byron");
    assert_eq!(*f.name.get(), "Ada Lovelace Byron");
    let x = (460.0 - 6.0) * 0.65 + 3.0;
    ui.send(&[
        Event::MousePress {
            pos: lipos::layout::Point::new(x, 100.0),
            button: MouseButton::Left,
        },
        Event::MouseMove {
            pos: lipos::layout::Point::new(x - 100.0, 100.0),
        },
    ]);
    assert!(*f.split.get() < 0.5, "{}", *f.split.get());
}

#[test]
fn people_table_selects_opens_asks_to_sort_and_the_combo_filters() {
    let p = PeopleTable::new();
    let mut ui = Harness::new(p.clone(), (380, 260));
    ui.frame();
    ui.click(60.0, 106.0);
    assert_eq!(*p.current.get(), 2);
    ui.press(KeyCode::Enter);
    ui.click(200.0, 24.0);
    assert_eq!(*p.opened.get(), "Grace Hopper");
    assert_eq!(*p.sort.get(), "column 1, up");
    ui.click(270.0, 208.0);
    ui.press(KeyCode::End);
    for _ in 0.."Việt Nam".chars().count() {
        ui.press(KeyCode::Backspace);
    }
    ui.type_text("phầ");
    ui.frame();
    ui.press(KeyCode::Down);
    ui.press(KeyCode::Enter);
    assert_eq!(*p.country.get(), "Phần Lan");
}

#[test]
fn booking_picks_a_day_not_before_today_and_a_time() {
    let b = Booking::new();
    let mut ui = Harness::new(b.clone(), (380, 330));
    ui.frame();
    ui.click(100.0, 24.0);
    ui.frame();
    ui.press(KeyCode::PageUp);
    ui.press(KeyCode::Enter);
    assert_eq!(
        *b.day.get(),
        Date {
            year: 2025,
            month: 3,
            day: 10
        },
        "held at today"
    );
    assert_eq!(*b.booked.get(), "đã đặt 10/3");
    ui.click(215.0, 24.0);
    ui.type_text("8");
    ui.press(KeyCode::Right);
    ui.type_text("05a");
    assert_eq!(*b.at.get(), Time { hour: 8, minute: 5 });
}

#[test]
fn media_gallery_redraws_the_code_and_the_tint() {
    let m = MediaGallery::new();
    let mut ui = Harness::new(m.clone(), (380, 200));
    let first = ui.frame();
    m.link.set("short".into());
    let shorter = ui.frame();
    assert_ne!(first, shorter, "a new text is a new code");
    m.tint.set(Color::rgb(0, 0, 0));
    assert_ne!(shorter, ui.frame(), "the heart takes the tint");
}
