// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pure-Rust Android protocol marshaling (touch actions, `EditorInfo` input
//! types, window insets, Material You appearance) — compiled and unit-tested
//! on every host platform.

use lipos::access::AccessAction;
use lipos::event::Event;
use lipos::insets::EdgeInsets;
use lipos::layout::Point;
use lipos::platform::{AutoCapitalize, ReturnKeyAction, TextInputConfig, TextInputKind};
use lipos::render::Color;
use lipos::theme::{Contrast, SystemAppearance, SystemPalette};

/// Android `MotionEvent.ACTION_MASK` constants.
pub mod motion_action {
    /// Primary pointer touched the screen.
    pub const DOWN: i32 = 0;
    /// Primary pointer lifted.
    pub const UP: i32 = 1;
    /// Pointer moved while down.
    pub const MOVE: i32 = 2;
    /// Gesture cancelled by the OS.
    pub const CANCEL: i32 = 3;
    /// Secondary pointer touched the screen.
    pub const POINTER_DOWN: i32 = 5;
    /// Secondary pointer lifted.
    pub const POINTER_UP: i32 = 6;
}

/// Android `android.text.InputType` bitflags.
pub mod input_type {
    /// Bitmask extracting the `TYPE_CLASS_*` nibble from `EditorInfo.inputType`.
    pub const TYPE_MASK_CLASS: i32 = 0x0000_000f;
    /// Standard text class.
    pub const TYPE_CLASS_TEXT: i32 = 0x0000_0001;
    /// Numeric class.
    pub const TYPE_CLASS_NUMBER: i32 = 0x0000_0002;
    /// Phone dialpad class.
    pub const TYPE_CLASS_PHONE: i32 = 0x0000_0003;
    /// URI text variation.
    pub const TYPE_TEXT_VARIATION_URI: i32 = 0x0000_0010;
    /// Email address variation.
    pub const TYPE_TEXT_VARIATION_EMAIL_ADDRESS: i32 = 0x0000_0020;
    /// Password variation.
    pub const TYPE_TEXT_VARIATION_PASSWORD: i32 = 0x0000_0080;
    /// Decimal number flag.
    pub const TYPE_NUMBER_FLAG_DECIMAL: i32 = 0x0000_2000;
    /// Capitalize all characters.
    pub const TYPE_TEXT_FLAG_CAP_CHARACTERS: i32 = 0x0000_1000;
    /// Capitalize words.
    pub const TYPE_TEXT_FLAG_CAP_WORDS: i32 = 0x0000_2000;
    /// Capitalize sentences.
    pub const TYPE_TEXT_FLAG_CAP_SENTENCES: i32 = 0x0000_4000;
    /// Enable autocorrect.
    pub const TYPE_TEXT_FLAG_AUTO_CORRECT: i32 = 0x0000_8000;
    /// Multi-line text field.
    pub const TYPE_TEXT_FLAG_MULTI_LINE: i32 = 0x0002_0000;
    /// Disable keyboard suggestions / learned dictionary.
    pub const TYPE_TEXT_FLAG_NO_SUGGESTIONS: i32 = 0x0008_0000;
}

/// Android `android.view.inputmethod.EditorInfo` IME action constants.
pub mod ime_action {
    /// Unspecified action.
    pub const UNSPECIFIED: i32 = 0x0000_0000;
    /// Go action.
    pub const GO: i32 = 0x0000_0002;
    /// Search action.
    pub const SEARCH: i32 = 0x0000_0003;
    /// Send action.
    pub const SEND: i32 = 0x0000_0004;
    /// Next field action.
    pub const NEXT: i32 = 0x0000_0005;
    /// Done action.
    pub const DONE: i32 = 0x0000_0006;
    /// Avoid fullscreen extract-UI overlay in landscape.
    pub const FLAG_NO_EXTRACT_UI: i32 = 0x1000_0000;
}

/// Map a Lipos [`TextInputConfig`] to Android `(EditorInfo.inputType, EditorInfo.imeOptions)`.
pub fn editor_info_bits(config: &TextInputConfig) -> (i32, i32) {
    use input_type::*;
    let mut ty = match config.kind {
        TextInputKind::Text => TYPE_CLASS_TEXT,
        TextInputKind::Multiline => TYPE_CLASS_TEXT | TYPE_TEXT_FLAG_MULTI_LINE,
        TextInputKind::Email => TYPE_CLASS_TEXT | TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
        TextInputKind::Number => TYPE_CLASS_NUMBER,
        TextInputKind::Decimal => TYPE_CLASS_NUMBER | TYPE_NUMBER_FLAG_DECIMAL,
        TextInputKind::Phone => TYPE_CLASS_PHONE,
        TextInputKind::Password => {
            TYPE_CLASS_TEXT | TYPE_TEXT_VARIATION_PASSWORD | TYPE_TEXT_FLAG_NO_SUGGESTIONS
        }
        TextInputKind::Url => TYPE_CLASS_TEXT | TYPE_TEXT_VARIATION_URI,
        TextInputKind::Search => TYPE_CLASS_TEXT,
        _ => TYPE_CLASS_TEXT,
    };
    if (ty & TYPE_MASK_CLASS) == TYPE_CLASS_TEXT && config.kind != TextInputKind::Password {
        if config.autocorrect {
            ty |= TYPE_TEXT_FLAG_AUTO_CORRECT;
        } else {
            ty |= TYPE_TEXT_FLAG_NO_SUGGESTIONS;
        }
        ty |= match config.autocapitalize {
            AutoCapitalize::None => 0,
            AutoCapitalize::Sentences => TYPE_TEXT_FLAG_CAP_SENTENCES,
            AutoCapitalize::Words => TYPE_TEXT_FLAG_CAP_WORDS,
            AutoCapitalize::Characters => TYPE_TEXT_FLAG_CAP_CHARACTERS,
            _ => 0,
        };
    }
    let action = match config.action {
        ReturnKeyAction::Done => ime_action::DONE,
        ReturnKeyAction::Go => ime_action::GO,
        ReturnKeyAction::Next => ime_action::NEXT,
        ReturnKeyAction::Search => ime_action::SEARCH,
        ReturnKeyAction::Send => ime_action::SEND,
        _ => ime_action::UNSPECIFIED,
    };
    (ty, action | ime_action::FLAG_NO_EXTRACT_UI)
}

/// Decode an Android `MotionEvent` action (`action & ACTION_MASK`) into a Lipos [`Event`].
pub fn decode_touch(action_masked: i32, pointer_id: i32, x: f32, y: f32) -> Option<Event> {
    let finger_id = u64::try_from(pointer_id).unwrap_or(0);
    let pos = Point::new(x, y);
    match action_masked {
        motion_action::DOWN | motion_action::POINTER_DOWN => {
            Some(Event::TouchBegin { pos, finger_id })
        }
        motion_action::MOVE => Some(Event::TouchMove { pos, finger_id }),
        motion_action::UP | motion_action::POINTER_UP => Some(Event::TouchEnd { pos, finger_id }),
        motion_action::CANCEL => Some(Event::TouchCancel { finger_id }),
        _ => None,
    }
}

/// Convert physical-pixel Android `WindowInsetsCompat` values into logical
/// `(safe_area, keyboard_insets)` using display `scale`.
pub fn decode_insets(
    top_px: i32,
    right_px: i32,
    bottom_px: i32,
    left_px: i32,
    ime_bottom_px: i32,
    scale: f32,
) -> (EdgeInsets, EdgeInsets) {
    let s = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let to_dp = |px: i32| (px.max(0) as f32) / s;
    let safe = EdgeInsets::new(
        to_dp(top_px),
        to_dp(right_px),
        to_dp(bottom_px),
        to_dp(left_px),
    )
    .sanitized();
    let kbd = EdgeInsets::new(0.0, 0.0, to_dp(ime_bottom_px), 0.0).sanitized();
    (safe, kbd)
}

/// Convert Android configuration & Material You accent (`0xAARRGGBB`, `0` = none)
/// into Lipos [`SystemAppearance`].
pub fn decode_appearance(
    dark: bool,
    accent_argb: u32,
    high_contrast: bool,
    reduced_motion: bool,
    font_scale: f32,
) -> SystemAppearance {
    let accent = (accent_argb != 0).then(|| {
        let r = ((accent_argb >> 16) & 0xFF) as u8;
        let g = ((accent_argb >> 8) & 0xFF) as u8;
        let b = (accent_argb & 0xFF) as u8;
        Color::rgb(r, g, b)
    });
    SystemAppearance::DEFAULT
        .with_palette(if dark {
            SystemPalette::Dark
        } else {
            SystemPalette::Light
        })
        .with_accent(accent)
        .with_contrast(if high_contrast {
            Contrast::High
        } else {
            Contrast::Normal
        })
        .with_reduced_motion(reduced_motion)
        .with_text_scale(font_scale)
}

/// Android `AccessibilityNodeProvider` action codes bridged over JNI.
pub mod access_action {
    /// Activate / click the node.
    pub const CLICK: i32 = 0;
    /// Move input focus to the node.
    pub const FOCUS: i32 = 1;
    /// Scroll the node into the visible viewport.
    pub const SCROLL_INTO_VIEW: i32 = 2;
    /// Replace editable text value (`ACTION_SET_TEXT`).
    pub const SET_VALUE: i32 = 3;
}

/// Bitflags packed into line 1 of [`encode_access_node`].
pub mod access_flags {
    /// Node supports click actions.
    pub const CLICKABLE: u32 = 1 << 0;
    /// Node can receive input focus.
    pub const FOCUSABLE: u32 = 1 << 1;
    /// Node currently holds input focus.
    pub const FOCUSED: u32 = 1 << 2;
    /// Node is enabled.
    pub const ENABLED: u32 = 1 << 3;
}

/// Decode a JNI accessibility action code into a Lipos [`AccessAction`].
pub fn decode_access_action(code: i32, text: Option<String>) -> Option<AccessAction> {
    match code {
        access_action::CLICK => Some(AccessAction::Click),
        access_action::FOCUS => Some(AccessAction::Focus),
        access_action::SCROLL_INTO_VIEW => Some(AccessAction::ScrollIntoView),
        access_action::SET_VALUE => Some(AccessAction::SetValue(text.unwrap_or_default())),
        _ => None,
    }
}

/// Serialize one [`lipos_mobile::access::NodeSnapshot`] into the compact
/// 3-line UTF-8 payload parsed by `LiposActivity.kt` (`AccessibilityNodeProvider`).
///
/// `node.bounds` is already in physical pixels (produced by `App::build_access`).
///
/// Format:
/// - Line 1: `<v_id>\t<parent_v_id>\t<left_px>\t<top_px>\t<right_px>\t<bottom_px>\t<flags>\t<checked>\t<children_csv>`
/// - Line 2: `<android_class_name>`
/// - Line 3+: verbatim UTF-8 spoken text
#[cfg(feature = "accesskit")]
pub fn encode_access_node_v32(
    node: &lipos_mobile::access::NodeSnapshot,
    virtual_id: i32,
    parent_virtual_id: i32,
    children_v32: &[i32],
) -> String {
    let left = node.bounds.0.round() as i32;
    let top = node.bounds.1.round() as i32;
    let right = node.bounds.2.round() as i32;
    let bottom = node.bounds.3.round() as i32;
    let mut flags = 0u32;
    if node.clickable {
        flags |= access_flags::CLICKABLE;
    }
    if node.focusable {
        flags |= access_flags::FOCUSABLE;
    }
    if node.focused {
        flags |= access_flags::FOCUSED;
    }
    if node.enabled {
        flags |= access_flags::ENABLED;
    }
    let checked: i32 = match node.checked {
        None => -1,
        Some(false) => 0,
        Some(true) => 1,
    };
    let mut children = String::new();
    for (idx, child) in children_v32.iter().enumerate() {
        if idx > 0 {
            children.push(',');
        }
        children.push_str(&child.to_string());
    }
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n{}\n{}",
        virtual_id,
        parent_virtual_id,
        left,
        top,
        right,
        bottom,
        flags,
        checked,
        children,
        node.android_class_name(),
        node.text
    )
}

/// Legacy single-node serializer (bounds are already physical pixels; `_scale`
/// is ignored so physical bounds are never scaled twice).
#[cfg(feature = "accesskit")]
pub fn encode_access_node(node: &lipos_mobile::access::NodeSnapshot, _scale: f32) -> String {
    let kids: Vec<i32> = node
        .children
        .iter()
        .enumerate()
        .map(|(i, _)| (i + 2) as i32)
        .collect();
    encode_access_node_v32(node, 1, -1, &kids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lipos::layout::Rect;

    #[test]
    fn password_input_disables_suggestions_and_sets_password_variation() {
        let mut cfg = TextInputConfig::from_area(Rect::ZERO);
        cfg.kind = TextInputKind::Password;
        cfg.action = ReturnKeyAction::Done;
        cfg.autocorrect = true; // Must still be ignored for passwords!
        let (ty, ime) = editor_info_bits(&cfg);
        assert_ne!(ty & input_type::TYPE_TEXT_VARIATION_PASSWORD, 0);
        assert_ne!(ty & input_type::TYPE_TEXT_FLAG_NO_SUGGESTIONS, 0);
        assert_eq!(ty & input_type::TYPE_TEXT_FLAG_AUTO_CORRECT, 0);
        assert_eq!(ime & 0xFF, ime_action::DONE);
    }

    #[test]
    fn phone_input_does_not_receive_text_class_flags() {
        let mut cfg = TextInputConfig::from_area(Rect::ZERO);
        cfg.kind = TextInputKind::Phone;
        cfg.autocorrect = true;
        cfg.autocapitalize = AutoCapitalize::Sentences;
        let (ty, _) = editor_info_bits(&cfg);
        assert_eq!(ty, input_type::TYPE_CLASS_PHONE);
        assert_eq!(ty & input_type::TYPE_TEXT_FLAG_AUTO_CORRECT, 0);
        assert_eq!(ty & input_type::TYPE_TEXT_FLAG_CAP_SENTENCES, 0);
        assert_eq!(ty & input_type::TYPE_TEXT_FLAG_NO_SUGGESTIONS, 0);
    }

    #[test]
    fn insets_scale_from_physical_pixels_to_logical_dp() {
        let (safe, kbd) = decode_insets(132, 0, 102, 0, 840, 3.0);
        assert_eq!(safe, EdgeInsets::new(44.0, 0.0, 34.0, 0.0));
        assert_eq!(kbd, EdgeInsets::new(0.0, 0.0, 280.0, 0.0));
    }

    #[test]
    fn appearance_decodes_material_you_argb_and_font_scale() {
        let a = decode_appearance(true, 0xFF_6750A4, true, true, 1.35);
        assert_eq!(a.palette, SystemPalette::Dark);
        assert_eq!(a.accent, Some(Color::rgb(0x67, 0x50, 0xA4)));
        assert_eq!(a.contrast, Contrast::High);
        assert!(a.reduced_motion);
        assert!((a.text_scale - 1.35).abs() < 0.001);
    }

    #[test]
    fn decode_touch_maps_pointer_down_and_cancel_with_u64_id() {
        assert!(matches!(
            decode_touch(motion_action::POINTER_DOWN, 7, 10.0, 20.0),
            Some(Event::TouchBegin { finger_id: 7, .. })
        ));
        assert!(matches!(
            decode_touch(motion_action::CANCEL, 7, 0.0, 0.0),
            Some(Event::TouchCancel { finger_id: 7 })
        ));
    }

    #[test]
    fn decode_access_action_maps_all_codes() {
        assert_eq!(
            decode_access_action(access_action::CLICK, None),
            Some(AccessAction::Click)
        );
        assert_eq!(
            decode_access_action(access_action::FOCUS, None),
            Some(AccessAction::Focus)
        );
        assert_eq!(
            decode_access_action(access_action::SCROLL_INTO_VIEW, None),
            Some(AccessAction::ScrollIntoView)
        );
        assert_eq!(
            decode_access_action(access_action::SET_VALUE, Some("Xin chào".into())),
            Some(AccessAction::SetValue("Xin chào".into()))
        );
        assert_eq!(decode_access_action(99, None), None);
    }

    #[cfg(feature = "accesskit")]
    #[test]
    fn encode_access_node_preserves_physical_bounds_and_packs_flags() {
        use lipos::IntoNode;
        use lipos_mobile::access::NodeSnapshot;
        let target = lipos::render::BufferTarget::new(400, 200);
        let mut app = lipos::App::new(
            lipos::widgets::Button::new("Submit").into_node(),
            Box::new(lipos::render::TargetRenderer::new(target)),
        );
        app.set_scale(2.0);
        app.tick_with_dt(&[], 0);
        let mut tree = lipos_mobile::access::ConsumerTree::default();
        tree.activate(&mut app);
        let (_, nodes) = tree.snapshot_all().unwrap();
        let btn: &NodeSnapshot = nodes.iter().find(|n| n.text == "Submit").unwrap();
        let encoded = encode_access_node_v32(btn, 2, 1, &[]);
        let mut lines = encoded.lines();
        let header = lines.next().unwrap();
        let cols: Vec<&str> = header.split('\t').collect();
        assert_eq!(cols.len(), 9);
        assert_eq!(cols[0], "2");
        assert_eq!(cols[1], "1");
        // Physical bounds must NOT be double-scaled by 2.0 a second time.
        assert_eq!(cols[2].parse::<i32>().unwrap(), btn.bounds.0.round() as i32);
        assert_eq!(cols[4].parse::<i32>().unwrap(), btn.bounds.2.round() as i32);
        let flags = cols[6].parse::<u32>().unwrap();
        assert_ne!(flags & access_flags::CLICKABLE, 0);
        assert_ne!(flags & access_flags::ENABLED, 0);
        assert_eq!(cols[7], "-1");
        assert_eq!(lines.next().unwrap(), "android.widget.Button");
        assert_eq!(lines.next().unwrap(), "Submit");
    }
}
