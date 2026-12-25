// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Paper light and dark skins.

use lipos::render::{BoxShadow, Color};
use lipos::theme::{Backdrop, FocusRing, Metrics, Shape, StateLayer};

use super::PaperLook;
use crate::skin::{Skin, Themed};

/// Crisp editorial corners: 3 px controls, 5 px panels, 1 px ruled outlines.
const SHAPE: Shape = Shape::DEFAULT
    .with_control_radius(3.0)
    .with_panel_radius(5.0)
    .with_border_width(1.0);

/// Comfortable reading-room control sizes.
const METRICS: Metrics = Metrics::DEFAULT
    .with_control_pad(11.0, 5.0)
    .with_control_min_height(30.0)
    .with_row_height(28.0)
    .with_indicator(15.0, 1.8)
    .with_label_gap(8.0)
    .with_slider(4.0, 8.0)
    .with_scrollbar(6.0, 24.0)
    .with_rows(28.0, 30.0, 4.0)
    .with_field(30.0, 5.0)
    .with_field_pad_x(10.0);

const fn focus(color: Color) -> FocusRing {
    FocusRing::new(color)
        .with_width(2.0)
        .with_offset(1.0)
        .with_follows_shape(true)
}

/// Paper light: warm cream paper (`#F6F3EB`), charcoal book ink (`#2B2B2A`),
/// and terracotta accent (`#9C5B28`) — preserving `lipos::theme::PaperTheme`'s
/// exact light palette parameters.
pub static PAPER_LIGHT: Themed<PaperLook> = Themed {
    skin: Skin {
        bg: Color::rgb(246, 243, 235),
        surface: Color::rgb(239, 236, 227),
        border: Color::rgb(218, 213, 200),
        text: Color::rgb(43, 43, 42),
        text_secondary: Color::rgb(96, 94, 90),
        accent: Color::rgb(156, 91, 40),
        button: Color::rgb(232, 228, 218),
        button_hovered: Color::rgb(223, 218, 207),
        button_pressed: Color::rgb(212, 206, 193),
        input_bg: Color::rgb(250, 248, 243),
        input_focused_bg: Color::rgb(255, 254, 250),
        input_focused_border: Color::rgb(156, 91, 40),
        track: Color::rgb(212, 206, 193),
        selected_bg: Color::rgb(232, 217, 200),
        selected_fg: Color::rgb(43, 43, 42),
        divider: Color::rgb(218, 213, 200),
        link: Color::rgb(140, 75, 25),
        dirty: Color::rgb(180, 83, 9),
        attention: Color::rgb(29, 78, 216),
        error: Color::rgb(185, 28, 28),
        success: Color::rgb(22, 128, 61),
        shape: SHAPE,
        metrics: METRICS,
        state: StateLayer::DEFAULT.with_hover(10).with_pressed(20),
        focus: focus(Color::rgba(156, 91, 40, 204)),
        popup_shadow: Some(BoxShadow {
            color: Color::rgba(43, 35, 24, 36),
            blur: 14.0,
            offset_x: 0.0,
            offset_y: 4.0,
        }),
        dialog_shadow: Some(BoxShadow {
            color: Color::rgba(43, 35, 24, 52),
            blur: 26.0,
            offset_x: 0.0,
            offset_y: 10.0,
        }),
        backdrop: Backdrop::None,
    },
    look: PaperLook {
        on_accent: Color::rgb(0xFF, 0xFD, 0xF9),
        well: Color::rgb(250, 248, 243),
        border_hovered: Color::rgb(196, 189, 176),
        rule_bottom: Color::rgb(200, 193, 178),
        mark_border: Color::rgb(120, 115, 107),
        row_hovered: Color::rgb(234, 229, 217),
        knob: Color::rgb(255, 254, 250),
        thumb: Color::rgba(43, 43, 42, 72),
    },
};

/// Paper dark: warm walnut/espresso night-reading surface (`#1C1916`),
/// parchment ink (`#EDE6DA`), and warm amber terracotta accent (`#D98A4E`).
pub static PAPER_DARK: Themed<PaperLook> = Themed {
    skin: Skin {
        bg: Color::rgb(0x1C, 0x19, 0x16),
        surface: Color::rgb(0x25, 0x21, 0x1D),
        border: Color::rgb(0x3E, 0x38, 0x31),
        text: Color::rgb(0xED, 0xE6, 0xDA),
        text_secondary: Color::rgb(0xAC, 0xA3, 0x95),
        accent: Color::rgb(0xD9, 0x8A, 0x4E),
        button: Color::rgb(0x30, 0x2B, 0x25),
        button_hovered: Color::rgb(0x3B, 0x35, 0x2E),
        button_pressed: Color::rgb(0x46, 0x3F, 0x36),
        input_bg: Color::rgb(0x17, 0x14, 0x12),
        input_focused_bg: Color::rgb(0x1F, 0x1B, 0x18),
        input_focused_border: Color::rgb(0xD9, 0x8A, 0x4E),
        track: Color::rgb(0x3E, 0x38, 0x31),
        selected_bg: Color::rgb(0x3D, 0x2E, 0x22),
        selected_fg: Color::rgb(0xF3, 0xEC, 0xE1),
        divider: Color::rgb(0x35, 0x30, 0x2A),
        link: Color::rgb(0xE8, 0x9E, 0x64),
        dirty: Color::rgb(0xE6, 0xA2, 0x3C),
        attention: Color::rgb(0x7A, 0xA6, 0xF5),
        error: Color::rgb(0xEB, 0x65, 0x5B),
        success: Color::rgb(0x57, 0xBD, 0x7A),
        shape: SHAPE,
        metrics: METRICS,
        state: StateLayer::DEFAULT.with_hover(14).with_pressed(26),
        focus: focus(Color::rgba(0xD9, 0x8A, 0x4E, 210)),
        popup_shadow: Some(BoxShadow {
            color: Color::rgba(0, 0, 0, 130),
            blur: 20.0,
            offset_x: 0.0,
            offset_y: 6.0,
        }),
        dialog_shadow: Some(BoxShadow {
            color: Color::rgba(0, 0, 0, 165),
            blur: 32.0,
            offset_x: 0.0,
            offset_y: 12.0,
        }),
        backdrop: Backdrop::None,
    },
    look: PaperLook {
        on_accent: Color::rgb(0x1C, 0x15, 0x10),
        well: Color::rgb(0x2C, 0x27, 0x22),
        border_hovered: Color::rgb(0x57, 0x4F, 0x45),
        rule_bottom: Color::rgb(0x12, 0x10, 0x0E),
        mark_border: Color::rgb(0x8E, 0x85, 0x78),
        row_hovered: Color::rgb(0x34, 0x2E, 0x28),
        knob: Color::rgb(0xED, 0xE6, 0xDA),
        thumb: Color::rgba(0xED, 0xE6, 0xDA, 76),
    },
};
