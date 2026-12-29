// SPDX-License-Identifier: MIT OR Apache-2.0
//! TextEdit — a text field: one line or several, with a caret, selection,
//! clipboard, undo and the system input method.

extern crate alloc;
use alloc::{rc::Rc, string::String, vec::Vec};
use core::cell::{Cell, RefCell};
use core::ops::Range;

use super::editor::Editor;
use super::key_area::KeyEvent;
use super::text_edit_view::{Look, ParagraphCache, View};
use super::text_handles::{HandleEnd, HANDLE_OVERFLOW};
use crate::canvas::Radii;
use crate::dirty::{DirtyRegion, Measure};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::platform::{AutoCapitalize, Platform, ReturnKeyAction, TextInputConfig, TextInputKind};
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle, WeakSignal};
use crate::text::{FontFamily, TextDirection};
use crate::value::Value;
use crate::FocusHandle;

/// Space above and below the text, and left and right of it until the first
/// layout reads the theme's `field_pad_x`.
pub(super) const PADDING: f32 = 4.0;

/// Called with the field's text.
type TextHandler = Rc<dyn Fn(&str)>;
/// Called with the `id` of a clicked [`TextAnnotation`].
type AnnotationClickHandler = Rc<dyn Fn(u32)>;
/// Called with the selected UTF-8 byte range when caret or selection changes.
type SelectionHandler = Rc<dyn Fn(Range<usize>)>;
/// Called on focus/blur transitions.
type VoidHandler = Rc<dyn Fn()>;
/// Called on key-down before built-in editing; `true` consumes the key.
type KeyDownHandler = Rc<dyn Fn(&KeyEvent) -> bool>;
/// Called on paste before default text paste; `true` consumes the paste.
type PasteHandler = Rc<dyn Fn(&dyn Platform) -> bool>;

/// Inline visual annotation (background highlight, underline, and optional
/// click target) overlaid on a [`TextEdit`] byte range.
#[derive(Clone, Debug, PartialEq)]
pub struct TextAnnotation {
    /// UTF-8 byte range in the field's text (`end` exclusive).
    pub range: Range<usize>,
    /// Optional background highlight fill.
    pub background: Option<crate::canvas::Color>,
    /// Optional underline colour drawn beneath each spanned line segment.
    pub underline: Option<crate::canvas::Color>,
    /// Application-defined identifier passed to [`TextEdit::on_annotation_clicked`].
    pub id: u32,
    /// Whether clicking inside `range` invokes [`TextEdit::on_annotation_clicked`].
    pub clickable: bool,
}

pub(super) struct HandleInner {
    pub editor: Option<Rc<RefCell<Editor>>>,
    pub text: Option<Signal<String>>,
    pub caret_area: Rc<Cell<Option<Rect>>>,
    pub composing: Rc<Cell<bool>>,
    pub reveal_caret: Rc<Cell<bool>>,
    pub revision: Signal<u32>,
    pub on_edit: Option<TextHandler>,
    pub on_selection: Option<SelectionHandler>,
    pub last_selection: Range<usize>,
}

impl Default for HandleInner {
    fn default() -> Self {
        Self {
            editor: None,
            text: None,
            caret_area: Rc::new(Cell::new(None)),
            composing: Rc::new(Cell::new(false)),
            reveal_caret: Rc::new(Cell::new(true)),
            revision: Signal::new(0),
            on_edit: None,
            on_selection: None,
            last_selection: 0..0,
        }
    }
}

/// Programmatic access to a [`TextEdit`]'s caret, selection, text range, IME
/// composition state, and screen-space caret rectangle (for anchoring
/// slash/mention popovers or replacing a token in place).
#[derive(Clone, Default)]
pub struct TextEditHandle {
    inner: Rc<RefCell<HandleInner>>,
}

impl TextEditHandle {
    /// Create an unbound handle; pass it to [`TextEdit::handle`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Current caret byte offset in the field's UTF-8 text (`0` before bound).
    pub fn cursor(&self) -> usize {
        let inner = self.inner.borrow();
        let Some(editor) = &inner.editor else {
            return 0;
        };
        let cursor = editor.borrow().cursor;
        match &inner.text {
            Some(text) => clamp_char_boundary(&text.get(), cursor),
            None => cursor,
        }
    }

    /// Current UTF-8 byte caret offset (alias for [`Self::cursor`]).
    pub fn caret(&self) -> usize {
        self.cursor()
    }

    /// Current selection as `(anchor, cursor)` byte offsets (`(0, 0)` before bound).
    pub fn selection(&self) -> (usize, usize) {
        let inner = self.inner.borrow();
        let Some(editor) = &inner.editor else {
            return (0, 0);
        };
        let ed = editor.borrow();
        match &inner.text {
            Some(text) => {
                let s = text.get();
                (
                    clamp_char_boundary(&s, ed.anchor),
                    clamp_char_boundary(&s, ed.cursor),
                )
            }
            None => (ed.anchor, ed.cursor),
        }
    }

    /// Current normalized selected UTF-8 byte range (`start..end`, empty at
    /// the caret when nothing is selected, `0..0` before bound).
    pub fn selection_range(&self) -> Range<usize> {
        let (a, c) = self.selection();
        a.min(c)..a.max(c)
    }

    /// Currently selected substring, or an empty string if nothing is selected
    /// or the handle is not attached.
    pub fn selected_text(&self) -> String {
        let inner = self.inner.borrow();
        let (Some(editor), Some(text)) = (&inner.editor, &inner.text) else {
            return String::new();
        };
        let s = text.get();
        let ed = editor.borrow();
        let a = clamp_char_boundary(&s, ed.anchor);
        let c = clamp_char_boundary(&s, ed.cursor);
        let (start, end) = (a.min(c), a.max(c));
        String::from(&s[start..end])
    }

    /// Set the selection anchor and caret to `(anchor, cursor)` byte offsets
    /// (clamped safely to UTF-8 character boundaries) and schedule a repaint.
    pub fn set_selection(&self, anchor: usize, cursor: usize) {
        let (cb, changed_sel) = {
            let mut inner = self.inner.borrow_mut();
            let Some(editor) = &inner.editor else {
                return;
            };
            let (a, c) = match &inner.text {
                Some(text) => {
                    let s = text.get();
                    (
                        clamp_char_boundary(&s, anchor),
                        clamp_char_boundary(&s, cursor),
                    )
                }
                None => (anchor, cursor),
            };
            {
                let mut ed = editor.borrow_mut();
                ed.anchor = a;
                ed.cursor = c;
            }
            inner.reveal_caret.set(true);
            inner.revision.update(|n| *n = n.wrapping_add(1));
            let sel = a.min(c)..a.max(c);
            let changed = if sel != inner.last_selection {
                inner.last_selection = sel.clone();
                Some(sel)
            } else {
                None
            };
            (inner.on_selection.clone(), changed)
        };
        if let (Some(f), Some(sel)) = (cb, changed_sel) {
            f(sel);
        }
    }

    /// Replaces `range` (UTF-8 byte offsets, clamped to character boundaries)
    /// with `replacement`, recording an undo step and updating the bound signal.
    ///
    /// Returns `true` if the text changed. Fires [`TextEdit::on_edited`] and
    /// [`TextEdit::on_selection_changed`] as appropriate.
    pub fn replace_range(&self, range: Range<usize>, replacement: &str) -> bool {
        let (sig, updated, on_edit, on_sel, changed_sel) = {
            let mut inner = self.inner.borrow_mut();
            let (Some(editor), Some(sig)) = (inner.editor.clone(), inner.text.clone()) else {
                return false;
            };
            let mut buf = sig.get().clone();
            let sel = {
                let mut ed = editor.borrow_mut();
                ed.clamp(&buf);
                if !ed.replace_span(&mut buf, range, replacement) {
                    return false;
                }
                ed.selection()
            };
            inner.reveal_caret.set(true);
            inner.revision.update(|n| *n = n.wrapping_add(1));
            let changed_sel = if sel != inner.last_selection {
                inner.last_selection = sel.clone();
                Some(sel)
            } else {
                None
            };
            (
                sig,
                buf,
                inner.on_edit.clone(),
                inner.on_selection.clone(),
                changed_sel,
            )
        };
        sig.set(updated.clone());
        if let Some(f) = on_edit {
            f(&updated);
        }
        if let (Some(f), Some(sel)) = (on_sel, changed_sel) {
            f(sel);
        }
        true
    }

    /// Screen-space caret rectangle from the last paint (`None` when unfocused
    /// or not yet painted).
    pub fn caret_rect(&self) -> Option<Rect> {
        self.inner.borrow().caret_area.get()
    }

    /// Whether an input method currently has an active preedit composition.
    pub fn is_composing(&self) -> bool {
        self.inner.borrow().composing.get()
    }
}

fn clamp_char_boundary(s: &str, mut byte: usize) -> usize {
    byte = byte.min(s.len());
    while byte > 0 && !s.is_char_boundary(byte) {
        byte -= 1;
    }
    byte
}

/// A text field.
///
/// Focus is owned by `App`: it sends `Focus`/`Blur`, and keys, characters and
/// input-method text reach the field only while it is focused. A click
/// focuses it (through `App`) and moves the caret; a drag selects, a double
/// click selects a word.
///
/// Keys: arrows move by character (`Ctrl`: by word), `Home`/`End` to the line
/// ends (`Ctrl`: the text ends), `Up`/`Down` between lines; `Shift` with any
/// of them selects. `Ctrl+A` selects all, `Ctrl+C`/`X`/`V` copy, cut and
/// paste, `Ctrl+Z` undoes and `Ctrl+Shift+Z` or `Ctrl+Y` redoes. `Ctrl` is
/// also the logo (Command) key. `Enter` submits a single line; in a multiline
/// field it starts a line and `Ctrl+Enter` submits.
///
/// Hebrew, Arabic and other right-to-left text is stored in typing (logical)
/// order and shown right to left; a paragraph that starts with it (or a
/// field set to [`TextDirection::RightToLeft`]) sits at the right. When the
/// text has right-to-left parts, `Left`/`Right` move the caret visually, to
/// the nearest caret position on screen in that direction, and on to the
/// next or previous line past a line's visual end; word moves (`Ctrl`),
/// `Home`/`End` and a `Shift`-less arrow that collapses a selection stay
/// logical.
///
/// ```
/// use lipos::prelude::*;
///
/// let notes = Signal::new(String::new());
/// let field = TextEdit::new(&notes)
///     .multiline(true)
///     .height(120.0)
///     .placeholder("Notes")
///     .on_edited(|text| println!("{} characters", text.chars().count()));
/// # let _ = field;
/// ```
pub struct TextEdit {
    pub(crate) text: Value<String>,
    pub(crate) placeholder: Value<String>,
    pub(crate) annotations: Value<Vec<TextAnnotation>>,
    pub(super) on_submit: Option<TextHandler>,
    pub(super) on_edit: Option<TextHandler>,
    pub(super) on_annotation_click: Option<AnnotationClickHandler>,
    pub(super) on_focus: Option<VoidHandler>,
    pub(super) on_blur: Option<VoidHandler>,
    pub(super) on_key_down: Option<KeyDownHandler>,
    pub(super) on_paste: Option<PasteHandler>,
    pub(super) editor: Rc<RefCell<Editor>>,
    pub(super) shared: Rc<RefCell<HandleInner>>,
    pub(super) view: Rc<RefCell<View>>,
    pub(super) para_cache: Rc<RefCell<ParagraphCache>>,
    pub(super) look: Rc<Look>,
    pub(super) read_only: bool,
    pub(super) submit_on_enter: Value<bool>,
    pub(super) input_kind: TextInputKind,
    pub(super) return_action: ReturnKeyAction,
    pub(super) autocorrect: bool,
    pub(super) autocapitalize: AutoCapitalize,
    width: Length,
    height: Option<Length>,
    min_height: Option<Value<f32>>,
    max_height: Option<Value<f32>>,
    pub(super) focused: Cell<bool>,
    pub(super) dragging: bool,
    pub(super) press_pos: Option<Point>,
    /// Show touch selection handles (enabled on touch long-press / handle drag).
    pub(super) touch_handles: Rc<Cell<bool>>,
    /// Active touch finger dragging a selection handle.
    pub(super) dragging_handle: Option<(u64, HandleEnd)>,
    /// Finger that triggered the current `TouchLongPress`, so its lift preserves selection.
    pub(super) long_press_finger: Option<u64>,
    /// Finger that began a non-handle touch inside `bounds`, for tap caret moves.
    pub(super) tap_finger: Option<u64>,
    /// Painted bottom tips `(start, end)` of the current selection for handle hit-testing.
    pub(super) handle_tips: Rc<Cell<Option<(Point, Point)>>>,
    /// The input method's composition and its cursor.
    pub(super) preedit: Option<(String, Option<(usize, usize)>)>,
    pub(super) composing: Rc<Cell<bool>>,
    /// Next `Event::Char` to drop because `on_key_down` already consumed its key press.
    pub(super) suppress_char: Cell<Option<char>>,
    /// Whether `paint_text` should auto-scroll to keep the caret in view.
    /// Cleared after manual wheel scrolling so wheel position stays put until the next edit/move.
    pub(super) reveal_caret: Rc<Cell<bool>>,
    pub(super) focus: Option<FocusHandle>,
    pub(super) bounds: Cell<Rect>,
    /// The caret on screen at the last paint, for the input method.
    pub(super) caret_area: Rc<Cell<Option<Rect>>>,
    /// Space left and right of the text: the theme's `field_pad_x`, taken at
    /// layout so events and paint use the laid-out geometry.
    pub(super) pad_x: Cell<f32>,
}

impl TextEdit {
    /// A one-line field editing `text`, as wide as its parent allows.
    pub fn new(text: impl Into<Value<String>>) -> Self {
        let text = text.into();
        let editor = Rc::default();
        let caret_area = Rc::new(Cell::new(None));
        let composing = Rc::new(Cell::new(false));
        let reveal_caret = Rc::new(Cell::new(true));
        let shared = Rc::new(RefCell::new(HandleInner {
            editor: Some(Rc::clone(&editor)),
            text: Some((*text).clone()),
            caret_area: Rc::clone(&caret_area),
            composing: Rc::clone(&composing),
            reveal_caret: Rc::clone(&reveal_caret),
            revision: Signal::new(0),
            on_edit: None,
            on_selection: None,
            last_selection: 0..0,
        }));
        Self {
            text,
            placeholder: Value::constant(String::new()),
            annotations: Value::constant(Vec::new()),
            on_submit: None,
            on_edit: None,
            on_annotation_click: None,
            on_focus: None,
            on_blur: None,
            on_key_down: None,
            on_paste: None,
            editor,
            shared,
            view: Rc::default(),
            para_cache: Rc::default(),
            look: Rc::default(),
            read_only: false,
            submit_on_enter: Value::constant(false),
            input_kind: TextInputKind::Text,
            return_action: ReturnKeyAction::Default,
            autocorrect: true,
            autocapitalize: AutoCapitalize::Sentences,
            width: Length::Fill,
            height: None,
            min_height: None,
            max_height: None,
            focused: Cell::new(false),
            dragging: false,
            press_pos: None,
            touch_handles: Rc::new(Cell::new(false)),
            dragging_handle: None,
            long_press_finger: None,
            tap_finger: None,
            handle_tips: Rc::new(Cell::new(None)),
            preedit: None,
            composing,
            suppress_char: Cell::new(None),
            reveal_caret,
            focus: None,
            bounds: Cell::new(Rect::ZERO),
            caret_area,
            pad_x: Cell::new(PADDING),
        }
    }

    fn look(mut self, f: impl FnOnce(&mut Look)) -> Self {
        f(Rc::get_mut(&mut self.look).expect("set while building"));
        self
    }

    /// Hint shown while the field is empty and unfocused.
    pub fn placeholder(mut self, s: impl Into<Value<String>>) -> Self {
        self.placeholder = s.into();
        self
    }

    /// Called with the text on `Enter` (`Ctrl+Enter` when multiline).
    pub fn on_submitted(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }

    /// Called with the new text after every edit the user makes.
    pub fn on_edited(mut self, f: impl Fn(&str) + 'static) -> Self {
        let handler: TextHandler = Rc::new(f);
        self.shared.borrow_mut().on_edit = Some(Rc::clone(&handler));
        self.on_edit = Some(handler);
        self
    }

    /// Sets inline highlights and underlines overlaid on UTF-8 byte ranges
    /// of the field's text.
    pub fn annotations(mut self, annotations: impl Into<Value<Vec<TextAnnotation>>>) -> Self {
        self.annotations = annotations.into();
        self
    }

    /// Called with the annotation's [`id`](TextAnnotation::id) when the user
    /// clicks inside a clickable annotation.
    pub fn on_annotation_clicked(mut self, f: impl Fn(u32) + 'static) -> Self {
        self.on_annotation_click = Some(Rc::new(f));
        self
    }

    /// Called when this field gains keyboard focus.
    pub fn on_focus(mut self, f: impl Fn() + 'static) -> Self {
        self.on_focus = Some(Rc::new(f));
        self
    }

    /// Called when this field loses keyboard focus.
    pub fn on_blur(mut self, f: impl Fn() + 'static) -> Self {
        self.on_blur = Some(Rc::new(f));
        self
    }

    /// Called on each key press (when no IME composition is active) before
    /// `TextEdit` handles the key. Returning `true` consumes the key and its
    /// follow-up character (useful for slash/autocomplete palettes).
    pub fn on_key_down(mut self, f: impl Fn(&KeyEvent) -> bool + 'static) -> Self {
        self.on_key_down = Some(Rc::new(f));
        self
    }

    /// Called on paste (`Ctrl+V` / `Cmd+V` / `Shift+Insert`) before default
    /// text pasting. Returning `true` consumes the paste (e.g. when the app
    /// handles a clipboard image or file).
    pub fn on_paste(mut self, f: impl Fn(&dyn Platform) -> bool + 'static) -> Self {
        self.on_paste = Some(Rc::new(f));
        self
    }

    /// In multiline mode, make plain `Enter` submit (when no IME composition
    /// is active) and `Shift+Enter` insert a newline.
    pub fn submit_on_enter(mut self, on: impl Into<Value<bool>>) -> Self {
        self.submit_on_enter = on.into();
        self
    }

    /// Minimum height in logical pixels when auto-sizing.
    pub fn min_height(mut self, px: impl Into<Value<f32>>) -> Self {
        self.min_height = Some(px.into());
        self
    }

    /// Maximum height in logical pixels when auto-sizing a multiline field;
    /// once content exceeds it, the field scrolls vertically inside.
    pub fn max_height(mut self, px: impl Into<Value<f32>>) -> Self {
        self.max_height = Some(px.into());
        self
    }

    /// Bind `handle` to read or update caret/selection offsets, replace text
    /// ranges, and query the painted caret rectangle.
    pub fn handle(mut self, handle: &TextEditHandle) -> Self {
        {
            let prev = self.shared.borrow();
            let mut inner = handle.inner.borrow_mut();
            inner.editor = Some(Rc::clone(&self.editor));
            inner.text = Some((*self.text).clone());
            inner.caret_area = Rc::clone(&self.caret_area);
            inner.composing = Rc::clone(&self.composing);
            inner.reveal_caret = Rc::clone(&self.reveal_caret);
            inner.on_edit = prev.on_edit.clone();
            inner.on_selection = prev.on_selection.clone();
            inner.last_selection = prev.last_selection.clone();
        }
        self.shared = Rc::clone(&handle.inner);
        self
    }

    /// Called with the selected UTF-8 byte range whenever the caret or
    /// selection changes.
    pub fn on_selection_changed(self, f: impl Fn(Range<usize>) + 'static) -> Self {
        self.shared.borrow_mut().on_selection = Some(Rc::new(f));
        self
    }

    /// Fires `on_selection_changed` if the caret or selection moved since last time.
    pub(super) fn notify_selection(&self) {
        let (cb, changed_sel) = {
            let mut s = self.shared.borrow_mut();
            let text = self.text.get();
            let mut ed = self.editor.borrow_mut();
            ed.clamp(&text);
            let sel = ed.selection();
            drop(ed);
            if sel != s.last_selection {
                s.last_selection = sel.clone();
                (s.on_selection.clone(), Some(sel))
            } else {
                (None, None)
            }
        };
        if let (Some(f), Some(sel)) = (cb, changed_sel) {
            f(sel);
        }
    }
    /// Several lines: `Enter` starts a line, long lines wrap at words.
    pub fn multiline(mut self, multiline: bool) -> Self {
        if multiline && self.input_kind == TextInputKind::Text {
            self.input_kind = TextInputKind::Multiline;
        }
        self.look(|l| l.multiline = multiline)
    }

    /// Show `•` for every character; copying and cutting are off.
    pub fn password(mut self, password: bool) -> Self {
        if password {
            self.input_kind = TextInputKind::Password;
            self.autocorrect = false;
            self.autocapitalize = AutoCapitalize::None;
        } else if self.input_kind == TextInputKind::Password {
            self.input_kind = TextInputKind::Text;
        }
        self.look(|l| l.password = password)
    }

    /// Mobile virtual keyboard kind (email, numeric, password, URL, search, ...).
    pub fn input_type(mut self, kind: TextInputKind) -> Self {
        self.input_kind = kind;
        if kind == TextInputKind::Password {
            self.autocorrect = false;
            self.autocapitalize = AutoCapitalize::None;
            return self.look(|l| l.password = true);
        }
        if kind == TextInputKind::Multiline {
            return self.look(|l| {
                l.multiline = true;
                l.password = false;
            });
        }
        self.look(|l| l.password = false)
    }

    pub(super) fn is_password(&self) -> bool {
        self.look.password || self.input_kind == TextInputKind::Password
    }

    /// Label/action shown on a mobile virtual keyboard's return key.
    pub fn return_key(mut self, action: ReturnKeyAction) -> Self {
        self.return_action = action;
        self
    }

    /// Whether mobile virtual keyboards may autocorrect or suggest words.
    pub fn autocorrect(mut self, enabled: bool) -> Self {
        self.autocorrect = enabled;
        self
    }

    /// Auto-capitalization hint for mobile virtual keyboards.
    pub fn autocapitalize(mut self, mode: AutoCapitalize) -> Self {
        self.autocapitalize = mode;
        self
    }

    /// The text can be selected and copied, not changed.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Most characters the user can enter.
    pub fn max_length(self, chars: usize) -> Self {
        self.editor.borrow_mut().max_chars = Some(chars);
        self
    }

    /// Text size in pixels.
    pub fn font_size(self, px: f32) -> Self {
        self.look(|l| l.style.size = Some(px))
    }

    /// Text family: `"ui"`, `"mono"` or a registered font name.
    pub fn font_family(self, family: impl Into<FontFamily>) -> Self {
        let family = family.into();
        self.look(|l| l.style.family = family)
    }

    /// Paragraph direction (default: from each paragraph's first strong
    /// character). A right-to-left field starts its lines, its placeholder
    /// and an empty field's caret at the right.
    pub fn direction(self, direction: TextDirection) -> Self {
        self.look(|l| l.style.direction = direction)
    }

    /// Width of the field (default: fill).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Height of the field (default: its lines); a multiline field scrolls
    /// inside it.
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = Some(height.into());
        self
    }

    /// Let `handle.focus()` give this field the keyboard focus.
    pub fn focus_handle(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    /// Where the text starts on screen (scroll applied).
    pub(super) fn origin(&self) -> Point {
        let b = self.bounds.get();
        let view = self.view.borrow();
        let top = self.top(b, view.line_height());
        Point::new(
            b.x + self.pad_x.get() - view.scroll.x,
            b.y + top - view.scroll.y,
        )
    }

    /// The space above the text: a single line sits in the middle of a field
    /// taller than it needs (a theme's minimum control height), otherwise
    /// [`PADDING`].
    pub(super) fn top(&self, b: Rect, line_height: f32) -> f32 {
        if self.look.multiline {
            PADDING
        } else {
            ((b.h - line_height) * 0.5).max(PADDING)
        }
    }

    /// The field's size for `width` pixels across.
    fn size(
        &self,
        text: &str,
        font: &FontContext,
        constraints: Constraints,
        min_height: f32,
        pad_x: f32,
    ) -> Size {
        let w = self.width.resolve(constraints.max.w, 200.0);
        let line = font.fonts().line_height(
            self.look.style.font(font.fonts()),
            self.look.style.size.unwrap_or(font.size_px()),
        );
        let lines = if self.look.multiline {
            let inner_w = inner(w, pad_x);
            let mut view = self.view.borrow_mut();
            if !view.matches(text, None, &self.look, font, inner_w) {
                let scroll = view.scroll;
                let mut cache = self.para_cache.borrow_mut();
                *view = View::build_cached(text, None, &self.look, font, inner_w, &mut cache);
                view.scroll = scroll;
            }
            view.layout.lines.len().max(1)
        } else {
            1
        };
        let mut natural = lines as f32 * line + PADDING * 2.0;
        if !self.look.multiline {
            natural = natural.max(min_height);
        }
        if let Some(min_h) = &self.min_height {
            natural = natural.max(*min_h.get());
        }
        if let Some(max_h) = &self.max_height {
            natural = natural.min(*max_h.get());
        }
        let h = self
            .height
            .map_or(natural, |h| h.resolve(constraints.max.h, natural));
        constraints.constrain(Size::new(w, h))
    }
}

/// The text area's width inside a field `w` wide with `pad_x` either side.
pub(super) fn inner(w: f32, pad_x: f32) -> f32 {
    (w - pad_x * 2.0).max(0.0)
}

/// After the text changed: snap the caret onto it, and ask for a layout when
/// a growing multiline field needs another height.
struct Remeasure {
    // Weak: the probe lives in this signal's subscriptions.
    text: WeakSignal<String>,
    editor: Rc<RefCell<Editor>>,
    para_cache: Rc<RefCell<ParagraphCache>>,
    look: Rc<Look>,
    grows: bool,
    min_height: Option<f32>,
    max_height: Option<f32>,
    last_height: Cell<f32>,
    width: f32,
    /// The widget's node path when it subscribed.
    path: Option<alloc::vec::Vec<usize>>,
}

impl Measure for Remeasure {
    fn node_path(&self) -> Option<&[usize]> {
        self.path.as_deref()
    }

    fn changed(&self, font: &mut FontContext) -> bool {
        let Some(text) = self.text.upgrade() else {
            return false;
        };
        let text = text.get();
        self.editor.borrow_mut().clamp(&text);
        if !self.grows {
            return false;
        }
        let mut cache = self.para_cache.borrow_mut();
        let view = View::build_cached(&text, None, &self.look, font, self.width, &mut cache);
        let lines = view.layout.lines.len().max(1);
        let mut h = lines as f32 * view.line_height() + PADDING * 2.0;
        if let Some(min_h) = self.min_height {
            h = h.max(min_h);
        }
        if let Some(max_h) = self.max_height {
            h = h.min(max_h);
        }
        let changed = (h - self.last_height.get()).abs() > 0.5;
        if changed {
            self.last_height.set(h);
        }
        changed
    }
}

impl Node for TextEdit {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let text = self.text.get().clone();
        self.editor.borrow_mut().clamp(&text);
        let m = cx.theme.metrics();
        self.pad_x.set(m.field_pad_x);
        let size = self.size(
            &text,
            cx.font,
            constraints,
            m.control_min_height,
            m.field_pad_x,
        );
        let w = inner(size.w, m.field_pad_x);
        let mut view = self.view.borrow_mut();
        let prev_scroll = view.scroll;
        if !view.matches(&text, None, &self.look, cx.font, w) {
            let mut cache = self.para_cache.borrow_mut();
            *view = View::build_cached(&text, None, &self.look, cx.font, w, &mut cache);
        }
        let max_scroll_y = (view.layout.height - (size.h - PADDING * 2.0).max(0.0)).max(0.0);
        view.scroll = Point::new(prev_scroll.x, prev_scroll.y.clamp(0.0, max_scroll_y));
        drop(view);
        let old = self.bounds.get();
        let new = Rect::from_origin_size(constraints.origin, size);
        if let Some(caret) = self.caret_area.get() {
            self.caret_area
                .set(Some(caret.offset(new.x - old.x, new.y - old.y)));
        }
        self.bounds.set(new);
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let m = cx.theme.metrics();
        self.size(
            &self.text.get(),
            cx.font,
            constraints,
            m.control_min_height,
            m.field_pad_x,
        )
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::TextInput);
        node.placeholder.clone_from(&self.placeholder.get());
        node.protected = self.look.password;
        // A password's text never leaves the field.
        node.value = (!node.protected).then(|| self.text.get().clone());
        node.multiline = self.look.multiline;
        node.read_only = self.read_only;
        node.editable = !self.read_only;
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint_overflow(&self) -> f32 {
        if self.touch_handles.get() && self.focused.get() {
            HANDLE_OVERFLOW.max(4.0)
        } else {
            4.0
        }
    }

    fn retired(&mut self) {
        self.preedit = None;
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        theme.look().text_field(cx, b, self.focused.get());
        let edge = theme.shape().border_width;
        let area = Rect::new(
            b.x + edge,
            b.y + edge,
            (b.w - edge * 2.0).max(0.0),
            (b.h - edge * 2.0).max(0.0),
        );
        cx.canvas.push_clip(area, Radii::ZERO);
        self.paint_text(cx);
        cx.canvas.pop_clip();
        self.paint_touch_handles(cx);
    }

    fn control_kind(&self) -> crate::theme::ControlKind {
        crate::theme::ControlKind::Field
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn text_input_area(&self) -> Option<Rect> {
        self.caret_area.get().filter(|_| !self.is_password())
    }

    fn text_input_config(&self) -> Option<TextInputConfig> {
        if !self.focused.get() || self.read_only {
            return None;
        }
        let is_password = self.is_password();
        let area = self.caret_area.get().unwrap_or_else(|| self.bounds.get());
        if is_password {
            return Some(TextInputConfig {
                area,
                kind: TextInputKind::Password,
                action: self.return_action,
                autocorrect: false,
                autocapitalize: AutoCapitalize::None,
                surrounding_text: String::new(),
                selection_utf8: (0, 0),
                field_id: 0,
            });
        }
        let text = self.text.get();
        let (surrounding_text, selection_utf8) =
            self.editor.borrow().surrounding_slice(&text, 1024);
        Some(TextInputConfig {
            area,
            kind: self.input_kind,
            action: self.return_action,
            autocorrect: self.autocorrect,
            autocapitalize: self.autocapitalize,
            surrounding_text,
            selection_utf8,
            field_id: 0,
        })
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(FocusHandle::take)
    }

    fn event(&mut self, event: &crate::event::Event, cx: &crate::event::EventCx<'_>) -> bool {
        if let crate::event::Event::MouseMove { pos } = event {
            if self.bounds.get().contains(*pos) {
                cx.set_cursor(crate::platform::CursorIcon::Text);
            }
        }
        self.handle_event(event, cx)
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let bounds = self.bounds.get();
        let grows = self.look.multiline && self.height.is_none();
        let probe: Rc<dyn Measure> = Rc::new(Remeasure {
            text: self.text.downgrade(),
            editor: self.editor.clone(),
            para_cache: self.para_cache.clone(),
            look: self.look.clone(),
            grows,
            min_height: self.min_height.as_ref().map(|v| *v.get()),
            max_height: self.max_height.as_ref().map(|v| *v.get()),
            last_height: Cell::new(bounds.h),
            width: inner(bounds.w, self.pad_x.get()),
            path: region.borrow().subscribing_path(),
        });
        let mark = region.clone();
        let mark_ann = region.clone();
        let mark_ph = region.clone();
        let dirty_bounds = bounds.inflate(4.0);
        let mut handles = alloc::vec![
            self.text.subscribe(move || {
                mark.borrow_mut().mark_measure(dirty_bounds, probe.clone());
            }),
            self.annotations.subscribe(move || {
                mark_ann.borrow_mut().mark(dirty_bounds);
            }),
            self.placeholder.subscribe(move || {
                mark_ph.borrow_mut().mark(dirty_bounds);
            }),
        ];
        if let Some(min_h) = &self.min_height {
            let r = region.clone();
            handles.push(min_h.subscribe(move || r.borrow_mut().request_layout()));
        }
        if let Some(max_h) = &self.max_height {
            let r = region.clone();
            handles.push(max_h.subscribe(move || r.borrow_mut().request_layout()));
        }
        if let Some(focus) = &self.focus {
            handles.extend(focus.watch(&region));
        }
        let r = region.clone();
        handles.push(
            self.shared
                .borrow()
                .revision
                .subscribe(move || r.borrow_mut().mark(dirty_bounds)),
        );
        handles
    }
}

#[cfg(test)]
#[path = "text_edit_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "text_edit_bidi_tests.rs"]
mod bidi_tests;
