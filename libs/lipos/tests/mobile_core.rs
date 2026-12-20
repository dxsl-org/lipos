// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration tests for mobile core primitives: non-zero touch IDs, touch
//! scroll + fling physics + child TouchCancel, BackRequested navigation,
//! SafeArea + keyboard insets, mobile IME config + password redaction +
//! Vietnamese surrounding deletion, memory warning, and touch text selection.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use lipos::navigation::{Router, StackNavigator};
use lipos::prelude::widget::Point;
use lipos::prelude::*;
use lipos::testing::Harness;
use lipos::{LocalPlatform, Platform};

struct SpyPlatform {
    local: LocalPlatform,
    ime: Rc<RefCell<Option<TextInputConfig>>>,
    haptics: Rc<RefCell<Vec<HapticKind>>>,
}

impl Platform for SpyPlatform {
    fn clipboard_text(&self) -> Option<String> {
        self.local.clipboard_text()
    }
    fn set_clipboard_text(&self, text: &str) {
        self.local.set_clipboard_text(text);
    }
    fn set_text_input(&self, _area: Option<lipos::layout::Rect>) {}
    fn set_text_input_config(&self, config: Option<&TextInputConfig>) {
        *self.ime.borrow_mut() = config.cloned();
    }
    fn haptic(&self, kind: HapticKind) {
        self.haptics.borrow_mut().push(kind);
    }
}

#[test]
fn non_zero_finger_id_drives_slider_and_touch_cancel_releases() {
    let val = Signal::new(0.0_f32);
    let mut h = Harness::new(Slider::new(&val).width(200.0).height(40.0), (240, 80));
    h.frame();
    let fid = 0x7fff_1234_u64;
    h.send(&[
        Event::TouchBegin {
            pos: Point::new(100.0, 20.0),
            finger_id: fid,
        },
        Event::TouchMove {
            pos: Point::new(180.0, 20.0),
            finger_id: fid,
        },
        Event::TouchCancel { finger_id: fid },
    ]);
    let after_cancel = *val.get();
    assert!(after_cancel > 0.7, "slider moved via non-zero finger_id");
    // Further moves after TouchCancel are ignored.
    h.send(&[Event::TouchMove {
        pos: Point::new(10.0, 20.0),
        finger_id: fid,
    }]);
    assert_eq!(*val.get(), after_cancel);
}

#[test]
fn scroll_area_tap_fires_button_while_drag_cancels_button_and_flings_to_idle() {
    let clicks = Rc::new(Cell::new(0_u32));
    let c1 = clicks.clone();
    let content = lipos::column![
        Button::new("Top").on_clicked(move || c1.set(c1.get() + 1)),
        Space::new(200.0, 1200.0),
    ]
    .gap(0.0);
    let mut h = Harness::new(ScrollArea::new(content), (240, 200));
    h.frame();

    // Clean tap inside slop triggers button.
    let fid = 99_u64;
    h.send(&[
        Event::TouchBegin {
            pos: Point::new(15.0, 15.0),
            finger_id: fid,
        },
        Event::TouchEnd {
            pos: Point::new(17.0, 17.0),
            finger_id: fid,
        },
    ]);
    assert_eq!(clicks.get(), 1);

    // Drag past 8px slop cancels button and starts fling.
    let fid2 = 100_u64;
    h.send(&[
        Event::TouchBegin {
            pos: Point::new(15.0, 15.0),
            finger_id: fid2,
        },
        Event::TouchMove {
            pos: Point::new(15.0, 2.0),
            finger_id: fid2,
        },
    ]);
    h.send(&[
        Event::TouchMove {
            pos: Point::new(15.0, -30.0),
            finger_id: fid2,
        },
        Event::TouchEnd {
            pos: Point::new(15.0, -30.0),
            finger_id: fid2,
        },
    ]);
    assert_eq!(clicks.get(), 1, "drag must cancel button tap");
    assert!(
        h.app().next_deadline().is_some(),
        "fling requests frame ticks"
    );
    for _ in 0..200 {
        h.app().tick_with_dt(&[], 16);
    }
    assert_eq!(h.app().next_deadline(), None, "fling settles to idle");
}

#[test]
fn back_requested_pops_overlay_then_stack_navigator_then_returns_false() {
    let mut router = Router::new("home");
    let pushed = Rc::new(RefCell::new(None));
    let slot = pushed.clone();
    router.register("home", move |nav| {
        *slot.borrow_mut() = Some(nav.clone());
        Text::new("Home").into_node()
    });
    router.register("detail", |_| Text::new("Detail").into_node());
    let nav_widget = StackNavigator::new(router);
    let nav = nav_widget.navigator();
    let mut h = Harness::new(nav_widget, (240, 200));
    h.frame();

    assert!(nav.push("detail"));
    h.frame();
    h.app().push_modal(Text::new("Modal"));
    h.frame();

    assert!(h.app().back_requested(), "pops modal first");
    h.frame();
    assert_eq!(*nav.current().get(), "detail");

    assert!(h.app().back_requested(), "pops StackNavigator next");
    for _ in 0..20 {
        h.app().tick_with_dt(&[], 16);
    }
    assert_eq!(*nav.current().get(), "home");

    assert!(!h.app().back_requested(), "at root returns false to OS");
}

#[test]
fn safe_area_and_keyboard_insets_pad_and_redact_password_ime() {
    let email = Signal::new(String::from("tieengs"));
    let secret = Signal::new(String::from("hunter2"));
    let ui = SafeArea::new(
        lipos::column![
            TextEdit::new(&email)
                .input_type(TextInputKind::Email)
                .return_key(ReturnKeyAction::Send)
                .height(40.0),
            TextEdit::new(&secret)
                .input_type(TextInputKind::Password)
                .height(40.0),
        ]
        .gap(8.0),
    )
    .edges(SafeEdges::ALL)
    .avoid_keyboard(true);

    let ime = Rc::new(RefCell::new(None));
    let haptics = Rc::new(RefCell::new(Vec::new()));
    let mut h = Harness::new(ui, (320, 480));
    h.app().set_platform(Box::new(SpyPlatform {
        local: LocalPlatform::default(),
        ime: ime.clone(),
        haptics: haptics.clone(),
    }));
    h.app().set_safe_area(EdgeInsets::new(44.0, 0.0, 34.0, 0.0));
    h.app()
        .set_keyboard_insets(EdgeInsets::new(0.0, 0.0, 240.0, 0.0));
    h.frame();

    // Tap email field (below 44px top safe area).
    h.send(&[
        Event::TouchBegin {
            pos: Point::new(80.0, 60.0),
            finger_id: 7,
        },
        Event::TouchEnd {
            pos: Point::new(80.0, 60.0),
            finger_id: 7,
        },
    ]);
    h.frame();
    let cfg = ime.borrow().clone().expect("email field reported IME");
    assert_eq!(cfg.kind, TextInputKind::Email);
    assert_eq!(cfg.action, ReturnKeyAction::Send);
    assert_eq!(cfg.surrounding_text, "tieengs");

    // Vietnamese Telex surrounding deletion + commit.
    h.send(&[
        Event::KeyPress {
            key: KeyCode::End,
            modifiers: Modifiers::NONE,
        },
        Event::ImeDeleteSurrounding {
            before_bytes: 7,
            after_bytes: 0,
        },
        Event::ImeCommit(String::from("tiếng")),
    ]);
    assert_eq!(*email.get(), "tiếng");

    // Tap password field: surrounding_text MUST stay empty and autocorrect false.
    h.send(&[
        Event::TouchBegin {
            pos: Point::new(80.0, 108.0),
            finger_id: 8,
        },
        Event::TouchEnd {
            pos: Point::new(80.0, 108.0),
            finger_id: 8,
        },
    ]);
    h.frame();
    let pwd_cfg = ime.borrow().clone().expect("password field reported IME");
    assert_eq!(pwd_cfg.kind, TextInputKind::Password);
    assert!(!pwd_cfg.autocorrect);
    assert!(pwd_cfg.surrounding_text.is_empty());

    // Memory warning clears caches cleanly and subsequent frame still renders.
    h.app().on_memory_warning();
    h.app().mark_dirty();
    h.frame();
}

#[test]
fn touch_long_press_selects_word_fires_haptic_and_copies_via_toolbar() {
    let text = Signal::new(String::from("hello lipos world"));
    let ime = Rc::new(RefCell::new(None));
    let haptics = Rc::new(RefCell::new(Vec::new()));
    let mut h = Harness::new(
        lipos::column![Space::new(200.0, 60.0), TextEdit::new(&text).height(40.0)].gap(0.0),
        (320, 240),
    );
    h.app().set_platform(Box::new(SpyPlatform {
        local: LocalPlatform::default(),
        ime,
        haptics: haptics.clone(),
    }));
    h.frame();

    // Hold stationary touch for 500 ms over "lipos".
    let fid = 55_u64;
    h.send(&[Event::TouchBegin {
        pos: Point::new(72.0, 80.0),
        finger_id: fid,
    }]);
    assert!(h.app().next_deadline().is_some());
    h.app().tick_with_dt(&[], 500);
    h.frame();

    assert!(
        haptics.borrow().contains(&HapticKind::Selection),
        "long-press triggers Selection haptic"
    );
    // Lift finger cleanly: selection must remain intact and Copy must copy the word.
    h.send(&[Event::TouchEnd {
        pos: Point::new(72.0, 80.0),
        finger_id: fid,
    }]);
    h.frame();
    h.send(&[Event::KeyPress {
        key: KeyCode::Char('c'),
        modifiers: Modifiers::new(false, true, false, false),
    }]);
    assert_eq!(
        h.app().platform().clipboard_text().as_deref(),
        Some("lipos"),
        "TouchEnd after TouchLongPress must keep word selected"
    );
}

#[test]
fn desktop_default_set_text_input_config_suppresses_password_ime() {
    struct DesktopOnlyPlatform {
        local: LocalPlatform,
        area: Rc<RefCell<Option<lipos::layout::Rect>>>,
    }
    impl Platform for DesktopOnlyPlatform {
        fn clipboard_text(&self) -> Option<String> {
            self.local.clipboard_text()
        }
        fn set_clipboard_text(&self, text: &str) {
            self.local.set_clipboard_text(text);
        }
        fn set_text_input(&self, area: Option<lipos::layout::Rect>) {
            *self.area.borrow_mut() = area;
        }
    }

    let plain = Signal::new(String::from("hello"));
    let secret = Signal::new(String::from("s3cr3t"));
    let area = Rc::new(RefCell::new(None));
    let mut h = Harness::new(
        lipos::column![
            TextEdit::new(&plain).height(40.0),
            TextEdit::new(&secret)
                .input_type(TextInputKind::Password)
                .height(40.0),
        ]
        .gap(8.0),
        (300, 140),
    );
    h.app().set_platform(Box::new(DesktopOnlyPlatform {
        local: LocalPlatform::default(),
        area: area.clone(),
    }));
    h.frame();

    // Focus plain field -> desktop set_text_input gets Some(_).
    h.send(&[
        Event::TouchBegin {
            pos: Point::new(40.0, 20.0),
            finger_id: 1,
        },
        Event::TouchEnd {
            pos: Point::new(40.0, 20.0),
            finger_id: 1,
        },
    ]);
    h.frame();
    assert!(area.borrow().is_some());

    // Focus password field -> default set_text_input_config MUST pass None to set_text_input.
    h.send(&[
        Event::TouchBegin {
            pos: Point::new(40.0, 68.0),
            finger_id: 2,
        },
        Event::TouchEnd {
            pos: Point::new(40.0, 68.0),
            finger_id: 2,
        },
    ]);
    h.frame();
    assert!(area.borrow().is_none());
}

#[test]
fn utf16_surrounding_delete_and_single_line_ime_enter_work_on_vietnamese_and_emoji() {
    let text = Signal::new(String::from("ềề😀😀"));
    let submitted = Rc::new(RefCell::new(None::<String>));
    let sub = submitted.clone();
    let mut h = Harness::new(
        TextEdit::new(&text)
            .height(40.0)
            .on_submitted(move |s| *sub.borrow_mut() = Some(s.to_string())),
        (300, 80),
    );
    h.frame();
    h.send(&[
        Event::TouchBegin {
            pos: Point::new(20.0, 20.0),
            finger_id: 3,
        },
        Event::TouchEnd {
            pos: Point::new(20.0, 20.0),
            finger_id: 3,
        },
        Event::KeyPress {
            key: KeyCode::End,
            modifiers: Modifiers::NONE,
        },
        // Delete 4 UTF-16 code units = 2 surrogate-pair emoji (8 UTF-8 bytes).
        Event::ImeDeleteSurroundingUtf16 {
            before_utf16: 4,
            after_utf16: 0,
        },
    ]);
    assert_eq!(*text.get(), "ềề");

    // Delete 2 UTF-16 code units = 2 Vietnamese chars (6 UTF-8 bytes), commit replacement, submit via "\n".
    h.send(&[
        Event::ImeDeleteSurroundingUtf16 {
            before_utf16: 2,
            after_utf16: 0,
        },
        Event::ImeCommit(String::from("tiếng Việt")),
        Event::ImeCommit(String::from("\n")),
    ]);
    assert_eq!(*text.get(), "tiếng Việt");
    assert_eq!(submitted.borrow().as_deref(), Some("tiếng Việt"));
}

#[test]
fn scroll_area_fling_paints_frames_and_rejects_nan_coordinates() {
    let content = lipos::column![Space::new(200.0, 1200.0)].gap(0.0);
    let mut h = Harness::new(ScrollArea::new(content), (240, 200));
    h.frame();

    // NaN touch must not poison velocity or spin next_deadline().
    h.send(&[
        Event::TouchBegin {
            pos: Point::new(f32::NAN, 20.0),
            finger_id: 1,
        },
        Event::TouchMove {
            pos: Point::new(10.0, f32::NAN),
            finger_id: 1,
        },
        Event::TouchEnd {
            pos: Point::new(10.0, 20.0),
            finger_id: 1,
        },
    ]);
    assert_eq!(h.app().next_deadline(), None);

    // Real flick must cause actual rendered fling frames (`tick_with_dt == true`).
    let fid = 200_u64;
    h.send(&[
        Event::TouchBegin {
            pos: Point::new(50.0, 160.0),
            finger_id: fid,
        },
        Event::TouchMove {
            pos: Point::new(50.0, 120.0),
            finger_id: fid,
        },
    ]);
    h.send(&[
        Event::TouchMove {
            pos: Point::new(50.0, 40.0),
            finger_id: fid,
        },
        Event::TouchEnd {
            pos: Point::new(50.0, 40.0),
            finger_id: fid,
        },
    ]);
    let mut painted_fling_frames = 0_u32;
    for _ in 0..30 {
        if h.app().tick_with_dt(&[], 16) {
            painted_fling_frames += 1;
        }
    }
    assert!(
        painted_fling_frames >= 5,
        "fling must paint frames, got {painted_fling_frames}"
    );
}
