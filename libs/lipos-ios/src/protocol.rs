// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pure-Rust iOS protocol mappings (keyboard type, return key, touch phases,
//! lifecycle phases, Dynamic Type text scale, appearance) — compiled and
//! unit-tested on every host.

use lipos::event::Event;
use lipos::layout::Point;
use lipos::platform::{HapticKind, ReturnKeyAction, TextInputKind};
use lipos::render::Color;
use lipos::theme::{Contrast, SystemAppearance, SystemPalette};

/// C-ABI touch phase constants matching `lipos_ios.h`.
pub mod touch_phase {
    /// Touch began (`touchesBegan`).
    pub const BEGIN: i32 = 0;
    /// Touch moved (`touchesMoved`).
    pub const MOVE: i32 = 1;
    /// Touch ended (`touchesEnded`).
    pub const END: i32 = 2;
    /// Touch cancelled (`touchesCancelled`).
    pub const CANCEL: i32 = 3;
}

/// C-ABI lifecycle phase constants matching `lipos_ios.h`.
pub mod lifecycle {
    /// Foreground active (`sceneDidBecomeActive`).
    pub const RESUMED: i32 = 0;
    /// Background / inactive (`sceneWillResignActive` / `sceneDidEnterBackground`).
    pub const SUSPENDED: i32 = 1;
    /// Low-memory warning (`didReceiveMemoryWarning`).
    pub const MEMORY_WARNING: i32 = 2;
}

/// Map Lipos [`TextInputKind`] to C-ABI `keyboard_type` code (`0..=8`).
pub fn keyboard_type_code(kind: TextInputKind) -> i32 {
    match kind {
        TextInputKind::Text => 0,
        TextInputKind::Multiline => 1,
        TextInputKind::Email => 2,
        TextInputKind::Number => 3,
        TextInputKind::Decimal => 4,
        TextInputKind::Phone => 5,
        TextInputKind::Password => 6,
        TextInputKind::Url => 7,
        TextInputKind::Search => 8,
        _ => 0,
    }
}

/// Map Lipos [`ReturnKeyAction`] to C-ABI `return_key` code (`0..=5`).
pub fn return_key_code(action: ReturnKeyAction) -> i32 {
    match action {
        ReturnKeyAction::Default => 0,
        ReturnKeyAction::Done => 1,
        ReturnKeyAction::Go => 2,
        ReturnKeyAction::Next => 3,
        ReturnKeyAction::Search => 4,
        ReturnKeyAction::Send => 5,
        _ => 0,
    }
}

/// Map Lipos [`HapticKind`] to C-ABI haptic code (`0..=6`).
pub fn haptic_code(kind: HapticKind) -> i32 {
    match kind {
        HapticKind::Selection => 0,
        HapticKind::Light => 1,
        HapticKind::Medium => 2,
        HapticKind::Heavy => 3,
        HapticKind::Success => 4,
        HapticKind::Warning => 5,
        HapticKind::Error => 6,
        _ => 0,
    }
}

/// Decode a C-ABI touch call into a Lipos [`Event`].
pub fn decode_touch(phase: i32, finger_id: u64, x_px: f32, y_px: f32) -> Option<Event> {
    let pos = Point::new(x_px, y_px);
    match phase {
        touch_phase::BEGIN => Some(Event::TouchBegin { pos, finger_id }),
        touch_phase::MOVE => Some(Event::TouchMove { pos, finger_id }),
        touch_phase::END => Some(Event::TouchEnd { pos, finger_id }),
        touch_phase::CANCEL => Some(Event::TouchCancel { finger_id }),
        _ => None,
    }
}

/// Convert iOS `UITraitCollection` + Dynamic Type scale into Lipos [`SystemAppearance`].
pub fn decode_appearance(
    dark: bool,
    tint_rgba: u32,
    high_contrast: bool,
    reduced_motion: bool,
    text_scale: f32,
) -> SystemAppearance {
    let accent = (tint_rgba != 0).then(|| {
        let r = ((tint_rgba >> 24) & 0xFF) as u8;
        let g = ((tint_rgba >> 16) & 0xFF) as u8;
        let b = ((tint_rgba >> 8) & 0xFF) as u8;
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
        .with_text_scale(text_scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_ios_keyboard_and_return_key_codes() {
        assert_eq!(keyboard_type_code(TextInputKind::Email), 2);
        assert_eq!(keyboard_type_code(TextInputKind::Password), 6);
        assert_eq!(return_key_code(ReturnKeyAction::Send), 5);
    }

    #[test]
    fn decodes_ios_appearance_and_dynamic_type_scale() {
        let a = decode_appearance(true, 0x007A_FFFF, true, true, 1.5);
        assert_eq!(a.palette, SystemPalette::Dark);
        assert_eq!(a.accent, Some(Color::rgb(0x00, 0x7A, 0xFF)));
        assert_eq!(a.contrast, Contrast::High);
        assert!(a.reduced_motion);
        assert!((a.text_scale - 1.5).abs() < 0.001);
    }
}
