// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;
use crate::event::{Event, KeyCode, Modifiers, MouseButton};
use crate::font_context::FontContext;
use crate::node::send;
use crate::prelude::*;
use crate::testing::Harness;
use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
use crate::widgets::style::test_support::{fills, lines, paint_node, strokes, text_color};

fn key(key: KeyCode, m: Modifiers) -> Event {
    Event::KeyPress { key, modifiers: m }
}
const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::new(true, false, false, false);
const CTRL: Modifiers = Modifiers::new(false, true, false, false);
const CTRL_SHIFT: Modifiers = Modifiers::new(true, true, false, false);

fn laid_out(edit: &mut TextEdit, size: Size) {
    let mut font = FontContext::default();
    edit.layout(
        Constraints::root(size),
        &mut crate::layout::LayoutCx::new(&mut font),
    );
}

#[test]
fn typing_after_the_text_was_replaced_in_the_same_tick_does_not_panic() {
    let text = Signal::new(String::from("héllo"));
    let mut edit = TextEdit::new(text.clone());
    send(&mut edit, &Event::Focus);
    send(&mut edit, &key(KeyCode::End, NONE));
    // A "Clear" button runs earlier in the same event batch.
    text.set(String::new());
    send(&mut edit, &Event::Char('x'));
    assert_eq!(&*text.get(), "x");
    // A caret left inside a multi-byte char snaps back to its start.
    text.set(String::from("é"));
    edit.editor.borrow_mut().cursor = 1;
    send(&mut edit, &key(KeyCode::Backspace, NONE));
    send(&mut edit, &key(KeyCode::Delete, NONE));
    assert_eq!(&*text.get(), "");
}

#[test]
fn field_text_placeholder_and_focus_use_theme_tokens() {
    for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
        let mut edit = TextEdit::new(Signal::new(String::new())).placeholder("Search");
        let buf = paint_node(&mut edit, theme);
        assert_eq!(fills(&buf)[0].1, theme.input_bg());
        assert_eq!(strokes(&buf), [theme.border()]);
        assert_eq!(text_color(&buf, "Search"), Some(theme.text_secondary()));

        let mut edit = TextEdit::new(Signal::new(String::from("cellos")));
        send(&mut edit, &Event::Focus);
        let buf = paint_node(&mut edit, theme);
        assert_eq!(fills(&buf)[0].1, theme.input_focused_bg());
        assert_eq!(strokes(&buf), [theme.input_focused_border()]);
        assert_eq!(text_color(&buf, "cellos"), Some(theme.text_primary()));
        assert_eq!(lines(&buf), [theme.text_primary()], "the caret");
    }
}

#[test]
fn clicking_proportional_text_places_the_caret_at_the_measured_boundary() {
    let text = Signal::new(String::from("Wiii"));
    let mut edit = TextEdit::new(text.clone());
    laid_out(&mut edit, Size::new(200.0, 80.0));
    send(&mut edit, &Event::Focus); // `App` focuses before the press
    let x = PADDING + FontContext::default().measure("W");
    let button = MouseButton::Left;
    send(
        &mut edit,
        &Event::MousePress {
            pos: Point::new(x, 6.0),
            button,
        },
    );
    assert_eq!(edit.editor.borrow().cursor, 1);
    send(&mut edit, &Event::Char('x'));
    assert_eq!(&*text.get(), "Wxiii");
}

#[test]
fn vietnamese_navigation_and_deletion_keep_combining_sequences_whole() {
    let text = Signal::new(String::from("e\u{0302}\u{0301}W"));
    let mut edit = TextEdit::new(text.clone());
    send(&mut edit, &Event::Focus);
    edit.editor.borrow_mut().cursor = "e\u{0302}\u{0301}".len();
    send(&mut edit, &key(KeyCode::Backspace, NONE));
    assert_eq!(&*text.get(), "W");
    assert_eq!(edit.editor.borrow().cursor, 0);
}

#[test]
fn selection_clipboard_and_undo_through_the_app() {
    let text = Signal::new(String::from("hello world"));
    let other = Signal::new(String::new());
    let edited = Rc::new(Cell::new(0));
    let count = edited.clone();
    let root = lipos_column(
        TextEdit::new(&text).on_edited(move |_| count.set(count.get() + 1)),
        TextEdit::new(&other),
    );
    let mut ui = Harness::new(root, (240, 120));
    ui.click(10.0, 10.0);
    ui.press_with(KeyCode::Home, NONE);
    ui.press_with(KeyCode::Right, CTRL_SHIFT);
    ui.press_with(KeyCode::Char('c'), CTRL);
    ui.press_with(KeyCode::Char('x'), CTRL);
    assert_eq!(&*text.get(), " world");
    ui.press_with(KeyCode::End, NONE);
    ui.press_with(KeyCode::Char('v'), CTRL);
    assert_eq!(&*text.get(), " worldhello");
    ui.press_with(KeyCode::Char('z'), CTRL);
    assert_eq!(&*text.get(), " world");
    ui.press_with(KeyCode::Char('z'), CTRL_SHIFT);
    assert_eq!(&*text.get(), " worldhello");
    assert_eq!(edited.get(), 4, "cut, paste, undo, redo");
    // The clipboard is the app's: the second field pastes it too.
    ui.click(10.0, 45.0);
    ui.press_with(KeyCode::Char('v'), CTRL);
    assert_eq!(&*other.get(), "hello");
    ui.press_with(KeyCode::Left, SHIFT);
    ui.type_text("O");
    assert_eq!(&*other.get(), "hellO");
}

fn lipos_column(a: TextEdit, b: TextEdit) -> FlexBox {
    FlexBox::column().gap(8.0).child(a).child(b)
}

#[test]
fn multiline_fields_break_lines_and_move_between_them() {
    let text = Signal::new(String::from("first"));
    let submitted = Rc::new(Cell::new(false));
    let done = submitted.clone();
    let edit = TextEdit::new(&text)
        .multiline(true)
        .on_submitted(move |_| done.set(true));
    let mut ui = Harness::new(edit, (240, 200));
    ui.click(100.0, 10.0);
    ui.press(KeyCode::End);
    ui.press(KeyCode::Enter);
    ui.type_text("second");
    assert_eq!(&*text.get(), "first\nsecond");
    assert!(!submitted.get());
    ui.press(KeyCode::Up);
    ui.press(KeyCode::Home);
    ui.type_text(">");
    assert_eq!(&*text.get(), ">first\nsecond");
    ui.press_with(KeyCode::Enter, CTRL);
    assert!(submitted.get());
}

#[test]
fn password_read_only_and_max_length() {
    let secret = Signal::new(String::from("pw"));
    let mut ui = Harness::new(
        TextEdit::new(&secret).password(true).max_length(4),
        (200, 60),
    );
    ui.click(10.0, 10.0);
    ui.press(KeyCode::End);
    ui.type_text("xyz!");
    assert_eq!(&*secret.get(), "pwxy");
    ui.press_with(KeyCode::Char('a'), CTRL);
    ui.press_with(KeyCode::Char('c'), CTRL);
    assert_eq!(
        ui.app().platform_clipboard(),
        None,
        "a password is never copied"
    );

    let fixed = Signal::new(String::from("fixed"));
    let mut ui = Harness::new(TextEdit::new(&fixed).read_only(true), (200, 60));
    ui.click(10.0, 10.0);
    ui.type_text("x");
    ui.press(KeyCode::Backspace);
    assert_eq!(&*fixed.get(), "fixed");
}

#[test]
fn the_input_method_composes_in_place_and_commits() {
    let text = Signal::new(String::from("ab"));
    let mut ui = Harness::new(TextEdit::new(&text), (200, 60));
    ui.click(10.0, 10.0);
    ui.press(KeyCode::End);
    let plain = ui.frame();
    ui.send(&[Event::ImePreedit {
        text: String::from("ni"),
        cursor: Some((2, 2)),
    }]);
    assert_eq!(&*text.get(), "ab", "a composition is not text yet");
    assert!(ui.frame() != plain, "but it is shown");
    let area = ui.app().text_area().expect("the caret is reported");
    ui.send(&[Event::ImeCommit(String::from("你"))]);
    assert_eq!(&*text.get(), "ab你");
    assert!(area.x > 10.0);
}

#[test]
fn a_double_click_selects_a_word() {
    let text = Signal::new(String::from("one two three"));
    let mut ui = Harness::new(TextEdit::new(&text), (240, 60));
    let x = PADDING + FontContext::default().measure("one tw");
    ui.click(x, 10.0);
    ui.click(x, 10.0);
    ui.type_text("2");
    assert_eq!(&*text.get(), "one 2 three");
}

#[test]
fn a_focus_handle_moves_the_focus() {
    let (a, b) = (Signal::new(String::new()), Signal::new(String::new()));
    let second = FocusHandle::new();
    let root = lipos_column(TextEdit::new(&a), TextEdit::new(&b).focus_handle(&second));
    let mut ui = Harness::new(root, (240, 120));
    ui.click(10.0, 10.0);
    second.focus();
    ui.type_text("x");
    assert_eq!((a.get().as_str(), b.get().as_str()), ("", "x"));
}

#[test]
fn password_and_read_only_ignore_ime_preedit_and_map_masks_preedit() {
    let secret = Signal::new(String::from("ab"));
    let mut ui = Harness::new(TextEdit::new(&secret).password(true), (200, 60));
    ui.click(10.0, 10.0);
    let before = ui.frame();
    ui.send(&[Event::ImePreedit {
        text: String::from("cleartext"),
        cursor: Some((9, 9)),
    }]);
    assert_eq!(
        ui.frame(),
        before,
        "password field must ignore ImePreedit without rendering cleartext"
    );

    let ro = Signal::new(String::from("fixed"));
    let mut ui_ro = Harness::new(TextEdit::new(&ro).read_only(true), (200, 60));
    ui_ro.click(10.0, 10.0);
    let ro_before = ui_ro.frame();
    ui_ro.send(&[Event::ImePreedit {
        text: String::from("draft"),
        cursor: Some((5, 5)),
    }]);
    assert_eq!(
        ui_ro.frame(),
        ro_before,
        "read_only field must ignore ImePreedit"
    );
}

#[test]
fn container_wrapped_text_edit_handles_and_toolbar_preserve_focus() {
    use crate::node::IntoNode;
    use crate::widgets::{FlexBox, ScrollArea};
    use crate::{App, BufferTarget, TargetRenderer};
    use alloc::boxed::Box;

    let text = Signal::new(String::from("alpha beta gamma"));
    let other = Signal::new(String::from("below"));
    let root = ScrollArea::new(FlexBox::column().gap(8.0).with_children(alloc::vec![
        TextEdit::new(&text).into_node(),
        TextEdit::new(&other).into_node(),
    ]));
    let mut app = App::new(
        root,
        Box::new(TargetRenderer::new(BufferTarget::new(320, 240))),
    );
    app.tick(&[]);

    let pos = Point::new(24.0, 14.0);
    // Long-press selects "alpha", shows teardrop handles, and opens the floating toolbar.
    app.tick_with_dt(&[Event::TouchBegin { pos, finger_id: 1 }], 16);
    app.tick_with_dt(&[], 520);
    app.tick_with_dt(&[Event::TouchEnd { pos, finger_id: 1 }], 16);
    app.tick(&[]);

    // Touching the teardrop handle below TextEdit's bounds must reach TextEdit
    // through FlexBox + ScrollArea and NOT blur TextEdit on release.
    let below_bounds = Point::new(24.0, 42.0);
    app.tick_with_dt(
        &[Event::TouchBegin {
            pos: below_bounds,
            finger_id: 2,
        }],
        16,
    );
    app.tick_with_dt(
        &[Event::TouchMove {
            pos: Point::new(90.0, 42.0),
            finger_id: 2,
        }],
        16,
    );
    app.tick_with_dt(
        &[Event::TouchEnd {
            pos: Point::new(90.0, 42.0),
            finger_id: 2,
        }],
        16,
    );
    app.tick(&[]);

    // TextEdit must still hold focus (typing replaces selection in `text`, not `other`).
    app.tick(&[Event::Char('Z')]);
    assert!(
        text.get().contains('Z'),
        "TextEdit should retain focus after dragging its overflow teardrop handle"
    );
    assert_eq!(&*other.get(), "below");
}

#[test]
fn reveal_focused_above_keyboard_handles_full_height_and_safe_area_scroll() {
    use crate::insets::EdgeInsets;
    use crate::node::IntoNode;
    use crate::widgets::{FlexBox, SafeArea, ScrollArea, Text};
    use crate::{App, BufferTarget, TargetRenderer};
    use alloc::boxed::Box;

    // Case 1: Full-height ScrollArea (800px) with 300px keyboard (visible_bottom = 500px).
    // Place a TextEdit around y ~ 530..570 (occluded by keyboard, yet above 800px).
    let make_col = |sig: &Signal<String>, focus: &FocusHandle| {
        let mut children = alloc::vec::Vec::new();
        for _ in 0..18 {
            children.push(Text::new("spacer line").font_size(20.0).into_node());
        }
        children.push(TextEdit::new(sig).focus_handle(focus).into_node());
        for _ in 0..25 {
            children.push(Text::new("tail line").font_size(20.0).into_node());
        }
        FlexBox::column().gap(4.0).with_children(children)
    };

    let sig1 = Signal::new(String::from("bottom field"));
    let focus1 = FocusHandle::new();
    let mut app1 = App::new(
        ScrollArea::new(make_col(&sig1, &focus1)),
        Box::new(TargetRenderer::new(BufferTarget::new(360, 800))),
    );
    app1.tick(&[]);
    focus1.focus();
    app1.tick(&[]);
    let before = app1.text_area().expect("focused field area");
    assert!(
        before.y + before.h > 500.0 && before.y + before.h < 800.0,
        "precondition: field bottom {} should sit between 500 and 800",
        before.y + before.h
    );
    app1.set_keyboard_insets(EdgeInsets::new(0.0, 0.0, 300.0, 0.0));
    app1.tick(&[]);
    let after = app1.text_area().expect("revealed field area");
    assert!(
        after.y + after.h <= 500.0,
        "full-height ScrollArea must scroll field bottom ({}) above 500px keyboard line",
        after.y + after.h
    );

    // Case 2: SafeArea::avoid_keyboard wrapping ScrollArea must also reveal cleanly without overshooting top.
    let sig2 = Signal::new(String::from("safe field"));
    let focus2 = FocusHandle::new();
    let mut app2 = App::new(
        SafeArea::new(ScrollArea::new(make_col(&sig2, &focus2))).avoid_keyboard(true),
        Box::new(TargetRenderer::new(BufferTarget::new(360, 800))),
    );
    app2.tick(&[]);
    focus2.focus();
    app2.tick(&[]);
    app2.set_keyboard_insets(EdgeInsets::new(0.0, 0.0, 300.0, 0.0));
    app2.tick(&[]);
    let after2 = app2.text_area().expect("safe area revealed field");
    assert!(
        after2.y >= 0.0 && after2.y + after2.h <= 500.0,
        "SafeArea::avoid_keyboard ScrollArea must keep field ({:?}) cleanly visible above 500px",
        after2
    );
}
#[test]
fn multiline_composer_auto_grows_within_min_max_height_and_scrolls() {
    use crate::font_context::FontContext;
    use crate::layout::{Constraints, LayoutCx, Size};
    use crate::node::Node;
    use crate::theme::LIGHT_THEME;

    let text = Signal::new(String::from("hi"));
    let mut field = TextEdit::new(&text)
        .multiline(true)
        .min_height(32.0)
        .max_height(80.0);
    let mut font = FontContext::from_fonts(crate::text::Fonts::new());
    let mut lcx = LayoutCx::with_theme(&mut font, &LIGHT_THEME);
    let single = field.layout(Constraints::root(Size::new(240.0, 200.0)), &mut lcx);
    assert!((single.h - 32.0).abs() <= 1.0, "got {}", single.h);

    text.set(String::from("1\n2\n3\n4\n5\n6\n7\n8\n9\n10"));
    let multi = field.layout(Constraints::root(Size::new(240.0, 200.0)), &mut lcx);
    assert!((multi.h - 80.0).abs() <= 1.0, "got {}", multi.h);

    let mut h = Harness::new(crate::column![field], (240, 200));
    h.frame();
    h.app().tick(&[Event::Scroll {
        pos: Point::new(40.0, 20.0),
        delta_x: 0.0,
        delta_y: -3.0,
        unit: crate::event::ScrollUnit::Lines,
    }]);
}

#[test]
fn submit_on_enter_respects_shift_and_ime_preedit() {
    let text = Signal::new(String::from("hello"));
    let submitted: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = submitted.clone();
    let focus = FocusHandle::new();
    let field = TextEdit::new(&text)
        .multiline(true)
        .submit_on_enter(true)
        .focus_handle(&focus)
        .on_submitted(move |s| log.borrow_mut().push(String::from(s)));
    let mut h = Harness::new(field, (240, 120));
    focus.focus();
    h.frame();

    // Shift+Enter inserts a newline instead of submitting.
    h.press_with(KeyCode::Enter, Modifiers::new(true, false, false, false));
    assert!(submitted.borrow().is_empty());
    assert!(text.get().contains('\n'));

    // Enter during active IME preedit does NOT submit.
    h.app().tick(&[Event::ImePreedit {
        text: String::from("a"),
        cursor: None,
    }]);
    h.press(KeyCode::Enter);
    assert!(submitted.borrow().is_empty());

    // Ending preedit then pressing plain Enter submits.
    h.app().tick(&[Event::ImeCommit(String::from("a"))]);
    h.press(KeyCode::Enter);
    assert_eq!(submitted.borrow().len(), 1);
}

#[test]
fn on_key_down_focus_blur_paste_and_handle_work() {
    let text = Signal::new(String::from("/cmd arg"));
    let handle = TextEditHandle::new();
    let focus_events = Rc::new(Cell::new((0u32, 0u32)));
    let fe1 = focus_events.clone();
    let fe2 = focus_events.clone();
    let intercepted = Rc::new(Cell::new(0u32));
    let ic = intercepted.clone();
    let pasted_intercepted = Rc::new(Cell::new(0u32));
    let pi = pasted_intercepted.clone();
    let focus = FocusHandle::new();

    let field = TextEdit::new(&text)
        .focus_handle(&focus)
        .handle(&handle)
        .on_focus(move || fe1.set((fe1.get().0 + 1, fe1.get().1)))
        .on_blur(move || fe2.set((fe2.get().0, fe2.get().1 + 1)))
        .on_key_down(move |ev| {
            if ev.key == "Escape" || ev.key == "x" {
                ic.set(ic.get() + 1);
                return true;
            }
            false
        })
        .on_paste(move |_platform| {
            pi.set(pi.get() + 1);
            true
        });

    let mut h = Harness::new(crate::column![field, Button::new("Other")], (240, 120));
    focus.focus();
    h.frame();
    assert_eq!(focus_events.get(), (1, 0));
    assert!(handle.caret_rect().is_some());

    // Programmatic selection clamped safely to char boundaries.
    handle.set_selection(0, 4);
    assert_eq!(handle.selection(), (0, 4));
    assert_eq!(handle.cursor(), 4);

    // on_key_down intercepts Escape and 'x' (eating Char('x') too).
    h.press(KeyCode::Escape);
    h.app().tick(&[
        Event::KeyPress {
            key: KeyCode::Char('x'),
            modifiers: Modifiers::NONE,
        },
        Event::Char('x'),
    ]);
    assert_eq!(intercepted.get(), 2);
    assert_eq!(text.get().as_str(), "/cmd arg");

    // on_paste intercepts Ctrl+V and skips text insertion.
    h.app().platform().set_clipboard_text("SHOULD_NOT_PASTE");
    h.press_with(
        KeyCode::Char('v'),
        Modifiers::new(false, true, false, false),
    );
    assert_eq!(pasted_intercepted.get(), 1);
    assert_eq!(text.get().as_str(), "/cmd arg");

    // Moving focus fires on_blur.
    h.press(KeyCode::Tab);
    assert_eq!(focus_events.get(), (1, 1));
}

#[test]
fn text_edit_handle_selection_and_replace_range_with_vietnamese() {
    let text = Signal::new(String::from("Chương 1: Đêm lễ hội"));
    let handle = TextEditHandle::new();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let edited_count = Rc::new(Cell::new(0u32));
    let seen_cb = seen.clone();
    let edited_cb = edited_count.clone();

    let field = TextEdit::new(&text)
        .multiline(true)
        .handle(&handle)
        .on_selection_changed(move |r| seen_cb.borrow_mut().push(r))
        .on_edited(move |_| edited_cb.set(edited_cb.get() + 1));

    let mut ui = Harness::new(field, (320, 120));
    ui.click(10.0, 10.0);

    let start = "Chương 1: ".len();
    let end = start + "Đêm".len();
    // Pass interior byte indices (`start + 1` inside 'Đ', `start + 3` inside 'ê')
    // to verify UTF-8 boundary clamping.
    handle.set_selection(start + 1, start + 3);
    assert_eq!(handle.selection(), (start, start + "Đ".len()));
    assert_eq!(handle.selection_range(), start..start + "Đ".len());

    handle.set_selection(start, end);
    let sel = handle.selection_range();
    assert_eq!(handle.selection(), (start, end));
    assert_eq!(sel, start..end);
    assert_eq!(handle.selected_text(), "Đêm");
    assert_eq!(handle.caret(), end);
    assert_eq!(seen.borrow().last().cloned(), Some(start..end));

    assert!(handle.replace_range(sel, "Ngày"));
    assert_eq!(&*text.get(), "Chương 1: Ngày lễ hội");
    assert_eq!(edited_count.get(), 1);
    assert_eq!(handle.caret(), start + "Ngày".len());

    // Undo restores the text replaced via handle.replace_range.
    ui.press_with(KeyCode::Char('z'), CTRL);
    assert_eq!(&*text.get(), "Chương 1: Đêm lễ hội");
}

#[test]
fn text_edit_annotations_paint_highlights_underlines_and_handle_clicks() {
    let text = Signal::new(String::from("Dế Mèn bước ra khỏi hang"));
    let prefix = "Dế Mèn".len();
    let bg_color = Color::rgb(255, 240, 170);
    let ul_color = Color::rgb(52, 80, 138);
    let anns = Signal::new(alloc::vec![
        TextAnnotation {
            range: 0..prefix,
            background: Some(bg_color),
            underline: Some(ul_color),
            id: 42,
            clickable: true,
        },
        // Out-of-bounds range must clamp safely without panicking.
        TextAnnotation {
            range: 999..1200,
            background: Some(bg_color),
            underline: None,
            id: 99,
            clickable: true,
        },
    ]);

    let mut paint_node_edit = TextEdit::new(&text).annotations(&anns);
    let buf = paint_node(&mut paint_node_edit, &LIGHT_THEME);
    assert!(
        fills(&buf).iter().any(|(_, c)| *c == bg_color),
        "annotation background should paint"
    );
    assert!(
        lines(&buf).contains(&ul_color),
        "annotation underline should paint"
    );

    let clicked = Rc::new(RefCell::new(Vec::new()));
    let clicked_cb = clicked.clone();
    let field = TextEdit::new(&text)
        .annotations(&anns)
        .on_annotation_clicked(move |id| clicked_cb.borrow_mut().push(id));
    let mut ui = Harness::new(field, (320, 100));
    // Click inside "Dế Mèn" (starts near x = PADDING + field_pad_x ~ 10..30).
    ui.click(20.0, 12.0);
    assert_eq!(&*clicked.borrow(), &[42]);

    // Click outside the annotation does not trigger it.
    ui.click(200.0, 12.0);
    assert_eq!(&*clicked.borrow(), &[42]);

    // Dragging across the annotation selects text instead of firing click.
    ui.send(&[
        Event::MousePress {
            pos: Point::new(10.0, 12.0),
            button: MouseButton::Left,
        },
        Event::MouseMove {
            pos: Point::new(60.0, 12.0),
        },
        Event::MouseRelease {
            pos: Point::new(60.0, 12.0),
            button: MouseButton::Left,
        },
    ]);
    assert_eq!(&*clicked.borrow(), &[42]);
}

#[test]
fn paragraph_cache_and_layout_equivalence_on_long_vietnamese_document() {
    let mut paragraphs = Vec::new();
    for i in 0..100 {
        paragraphs.push(alloc::format!(
            "Đoạn số {i}: Dế Mèn bước ra khỏi hang vào một buổi sớm mai đầy sương mù, nhìn thấy những giọt nước long lanh đọng trên ngọn cỏ xanh mướt và nghe tiếng gió thổi nhẹ qua triền đê."
        ));
    }
    let full = paragraphs.join("\n");
    let text = Signal::new(full.clone());
    let mut edit = TextEdit::new(&text).multiline(true).height(240.0);
    laid_out(&mut edit, Size::new(360.0, 240.0));

    let font = FontContext::default();
    let look = crate::widgets::text_edit_view::Look {
        multiline: true,
        ..Default::default()
    };
    let w = crate::widgets::text_edit::inner(360.0, edit.pad_x.get());
    let uncached = crate::widgets::text_edit_view::View::build(&full, None, &look, &font, w);
    {
        let cached = edit.view.borrow();
        assert_eq!(cached.layout.lines.len(), uncached.layout.lines.len());
        assert_eq!(cached.stops, uncached.stops);
        assert_eq!(cached.line_x, uncached.line_x);
        assert_eq!(
            cached.hit(Point::new(40.0, 60.0)),
            uncached.hit(Point::new(40.0, 60.0))
        );
    }

    // Editing one paragraph re-shapes only that paragraph (1 shape out of 100).
    paragraphs[50] = String::from("Đoạn năm mươi đã được tác giả chỉnh sửa lại gọn gàng hơn.");
    text.set(paragraphs.join("\n"));
    laid_out(&mut edit, Size::new(360.0, 240.0));
    assert_eq!(edit.para_cache.borrow().last_shapes, 1);
}

#[test]
fn multiline_wheel_scroll_persists_until_caret_activity() {
    let mut lines_vec = Vec::new();
    for i in 0..40 {
        lines_vec.push(alloc::format!("Dòng thứ {i:02} của bản thảo dài."));
    }
    let text = Signal::new(lines_vec.join("\n"));
    let field = TextEdit::new(&text).multiline(true).height(100.0);
    let mut ui = Harness::new(field, (280, 100));
    ui.click(12.0, 12.0);
    ui.frame();

    // Scroll down with mouse wheel; scroll offset must stick across repaints.
    ui.send(&[Event::Scroll {
        pos: Point::new(20.0, 20.0),
        delta_x: 0.0,
        delta_y: -3.0,
        unit: crate::event::ScrollUnit::Lines,
    }]);
    let scrolled_frame = ui.frame();
    // Typing reveals the caret back into view and produces a new frame.
    ui.send(&[Event::Char('!')]);
    let typed_frame = ui.frame();
    assert_ne!(scrolled_frame, typed_frame);
}
