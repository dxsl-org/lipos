// SPDX-License-Identifier: MIT OR Apache-2.0
//! TextEdit — a text field: one line or several, with a caret, selection,
//! clipboard, undo and the system input method.

extern crate alloc;
use alloc::{rc::Rc, string::String, vec::Vec};
use core::cell::{Cell, RefCell};
use core::ops::Range;

use super::editor::{floor, Editor};
use super::text_edit_view::{Look, View};
use super::text_handles::{HandleEnd, HANDLE_OVERFLOW};
use crate::canvas::Radii;
use crate::dirty::{DirtyRegion, Measure};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::platform::{AutoCapitalize, ReturnKeyAction, TextInputConfig, TextInputKind};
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
/// Called with the selected UTF-8 byte range when caret or selection changes.
type SelectionHandler = Rc<dyn Fn(Range<usize>)>;

/// State shared between a [`TextEdit`] and its [`TextEditHandle`].
#[derive(Default)]
pub(super) struct TextEditShared {
    pub editor: Rc<RefCell<Editor>>,
    pub text: Option<Signal<String>>,
    pub on_edit: Option<TextHandler>,
    pub on_selection: Option<SelectionHandler>,
    pub last_selection: Range<usize>,
    pub dirty: Option<(DirtyRegion, Rect)>,
}

/// Lets application code read and update a [`TextEdit`]'s caret, selection,
/// and text range without stealing ownership of the widget.
///
/// Pass a clone to [`TextEdit::handle`]; all clones share the same underlying
/// field state. Offsets are UTF-8 byte indices into the field's text.
#[derive(Clone, Default)]
pub struct TextEditHandle {
    inner: Rc<RefCell<TextEditShared>>,
}

impl TextEditHandle {
    /// Creates an unattached handle; attach it with [`TextEdit::handle`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Current selected UTF-8 byte range (`start..end`, empty at the caret when
    /// nothing is selected).
    pub fn selection(&self) -> Range<usize> {
        let s = self.inner.borrow();
        let Some(text) = &s.text else {
            return 0..0;
        };
        let t = text.get();
        let mut ed = s.editor.borrow_mut();
        ed.clamp(&t);
        ed.selection()
    }

    /// Current UTF-8 byte caret offset.
    pub fn caret(&self) -> usize {
        let s = self.inner.borrow();
        let Some(text) = &s.text else {
            return 0;
        };
        let t = text.get();
        let mut ed = s.editor.borrow_mut();
        ed.clamp(&t);
        ed.cursor
    }

    /// Currently selected substring, or an empty string if nothing is selected
    /// or the handle is not attached.
    pub fn selected_text(&self) -> String {
        let s = self.inner.borrow();
        let Some(text) = &s.text else {
            return String::new();
        };
        let t = text.get();
        let mut ed = s.editor.borrow_mut();
        ed.clamp(&t);
        String::from(ed.selected(&t))
    }

    /// Moves the selection to `anchor..cursor` (clamped to valid UTF-8
    /// character boundaries) and schedules a repaint.
    pub fn set_selection(&self, anchor: usize, cursor: usize) {
        let (cb, changed_sel, dirty) = {
            let mut s = self.inner.borrow_mut();
            let Some(text) = s.text.clone() else {
                return;
            };
            let t = text.get();
            let mut ed = s.editor.borrow_mut();
            ed.anchor = floor(&t, anchor);
            ed.cursor = floor(&t, cursor);
            let sel = ed.selection();
            drop(ed);
            let changed = if sel != s.last_selection {
                s.last_selection = sel.clone();
                Some(sel)
            } else {
                None
            };
            (s.on_selection.clone(), changed, s.dirty.clone())
        };
        if let Some((region, bounds)) = dirty {
            region.borrow_mut().mark(bounds);
        }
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
        let (sig, updated, on_edit, on_sel, changed_sel, dirty) = {
            let mut s = self.inner.borrow_mut();
            let Some(sig) = s.text.clone() else {
                return false;
            };
            let mut buf = sig.get().clone();
            let changed = {
                let mut ed = s.editor.borrow_mut();
                ed.clamp(&buf);
                ed.replace_span(&mut buf, range, replacement)
            };
            if !changed {
                return false;
            }
            let sel = s.editor.borrow().selection();
            let changed_sel = if sel != s.last_selection {
                s.last_selection = sel.clone();
                Some(sel)
            } else {
                None
            };
            (
                sig,
                buf,
                s.on_edit.clone(),
                s.on_selection.clone(),
                changed_sel,
                s.dirty.clone(),
            )
        };
        sig.set(updated.clone());
        if let Some((region, bounds)) = dirty {
            region.borrow_mut().mark(bounds);
        }
        if let Some(f) = on_edit {
            f(&updated);
        }
        if let (Some(f), Some(sel)) = (on_sel, changed_sel) {
            f(sel);
        }
        true
    }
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
    pub(super) on_submit: Option<TextHandler>,
    pub(super) on_edit: Option<TextHandler>,
    pub(super) editor: Rc<RefCell<Editor>>,
    pub(super) shared: Rc<RefCell<TextEditShared>>,
    pub(super) view: Rc<RefCell<View>>,
    pub(super) look: Rc<Look>,
    pub(super) read_only: bool,
    pub(super) input_kind: TextInputKind,
    pub(super) return_action: ReturnKeyAction,
    pub(super) autocorrect: bool,
    pub(super) autocapitalize: AutoCapitalize,
    width: Length,
    height: Option<Length>,
    pub(super) focused: Cell<bool>,
    pub(super) dragging: bool,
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
    pub(super) focus: Option<FocusHandle>,
    pub(super) bounds: Cell<Rect>,
    /// The caret on screen at the last paint, for the input method.
    pub(super) caret_area: Cell<Option<Rect>>,
    /// Space left and right of the text: the theme's `field_pad_x`, taken at
    /// layout so events and paint use the laid-out geometry.
    pub(super) pad_x: Cell<f32>,
}

impl TextEdit {
    /// A one-line field editing `text`, as wide as its parent allows.
    pub fn new(text: impl Into<Value<String>>) -> Self {
        let text = text.into();
        let editor = Rc::default();
        let shared = Rc::new(RefCell::new(TextEditShared {
            editor: Rc::clone(&editor),
            text: Some((*text).clone()),
            on_edit: None,
            on_selection: None,
            last_selection: 0..0,
            dirty: None,
        }));
        Self {
            text,
            placeholder: Value::constant(String::new()),
            on_submit: None,
            on_edit: None,
            editor,
            shared,
            view: Rc::default(),
            look: Rc::default(),
            read_only: false,
            input_kind: TextInputKind::Text,
            return_action: ReturnKeyAction::Default,
            autocorrect: true,
            autocapitalize: AutoCapitalize::Sentences,
            width: Length::Fill,
            height: None,
            focused: Cell::new(false),
            dragging: false,
            touch_handles: Rc::new(Cell::new(false)),
            dragging_handle: None,
            long_press_finger: None,
            tap_finger: None,
            handle_tips: Rc::new(Cell::new(None)),
            preedit: None,
            focus: None,
            bounds: Cell::new(Rect::ZERO),
            caret_area: Cell::new(None),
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

    /// Attaches a [`TextEditHandle`] so external code can read or update the
    /// selection, caret, and text range.
    pub fn handle(mut self, handle: &TextEditHandle) -> Self {
        {
            let prev = self.shared.borrow();
            let mut dst = handle.inner.borrow_mut();
            dst.editor = Rc::clone(&self.editor);
            dst.text = prev.text.clone();
            dst.on_edit = prev.on_edit.clone();
            dst.on_selection = prev.on_selection.clone();
            dst.last_selection = prev.last_selection.clone();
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
            View::build(text, None, &self.look, font, inner(w, pad_x))
                .layout
                .lines
                .len()
                .max(1)
        } else {
            1
        };
        let natural = lines as f32 * line + PADDING * 2.0;
        let natural = if self.look.multiline {
            natural
        } else {
            natural.max(min_height)
        };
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
    look: Rc<Look>,
    grows: bool,
    lines: Rc<Cell<usize>>,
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
        let lines = View::build(&text, None, &self.look, font, self.width)
            .layout
            .lines
            .len();
        lines != self.lines.get()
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
        let view = View::build(
            &text,
            None,
            &self.look,
            cx.font,
            inner(size.w, m.field_pad_x),
        );
        *self.view.borrow_mut() = view;
        let old = self.bounds.get();
        let new = Rect::from_origin_size(constraints.origin, size);
        if let Some(caret) = self.caret_area.get() {
            self.caret_area
                .set(Some(caret.offset(new.x - old.x, new.y - old.y)));
        }
        self.bounds.set(new);
        if let Some((_, ref mut b)) = self.shared.borrow_mut().dirty {
            *b = new;
        }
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
            HANDLE_OVERFLOW
        } else {
            0.0
        }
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
        self.shared.borrow_mut().dirty = Some((region.clone(), bounds));
        let grows = self.look.multiline && self.height.is_none();
        let probe: Rc<dyn Measure> = Rc::new(Remeasure {
            text: self.text.downgrade(),
            editor: self.editor.clone(),
            look: self.look.clone(),
            grows,
            lines: Rc::new(Cell::new(self.view.borrow().layout.lines.len())),
            width: inner(bounds.w, self.pad_x.get()),
            path: region.borrow().subscribing_path(),
        });
        let mark = region.clone();
        let mut handles = alloc::vec![self.text.subscribe(move || {
            mark.borrow_mut().mark_measure(bounds, probe.clone());
        })];
        if let Some(focus) = &self.focus {
            handles.extend(focus.watch(&region));
        }
        handles
    }
}

#[cfg(test)]
#[path = "text_edit_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "text_edit_bidi_tests.rs"]
mod bidi_tests;
