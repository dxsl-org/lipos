// SPDX-License-Identifier: MIT OR Apache-2.0
//! The theme's colour roles and tokens the page lists.

use lipos::theme::{system_appearance, system_palette, Theme};

use super::live::{hex, Role, Token};

macro_rules! role {
    ($f:ident) => {
        (stringify!($f), |t: &dyn Theme| t.$f())
    };
}

macro_rules! token {
    ($name:expr, $t:ident => $e:expr) => {
        ($name, |$t: &dyn Theme| format!("{}", $e))
    };
}

macro_rules! metric {
    ($f:ident) => {
        token!(concat!("metrics().", stringify!($f)), t => t.metrics().$f)
    };
}

pub const SURFACES: &[Role] = &[
    role!(bg),
    role!(surface),
    role!(border),
    role!(divider),
    role!(text_primary),
    role!(text_secondary),
    role!(accent),
    role!(link),
];

pub const CONTROLS: &[Role] = &[
    role!(button_normal),
    role!(button_hovered),
    role!(button_pressed),
    role!(input_bg),
    role!(input_focused_bg),
    role!(input_focused_border),
    role!(check_color),
    role!(progress_fill),
    role!(slider_track),
    role!(list_selected_bg),
    role!(list_selected_fg),
];

pub const BADGES: &[Role] = &[
    role!(badge_dirty),
    role!(badge_attention),
    role!(badge_error),
    role!(badge_success),
];

pub const SHAPE: &[Token] = &[
    token!("shape().control_radius", t => t.shape().control_radius),
    token!("shape().panel_radius", t => t.shape().panel_radius),
    token!("shape().border_width", t => t.shape().border_width),
];

pub const METRICS: &[Token] = &[
    metric!(control_pad_x),
    metric!(control_pad_y),
    metric!(control_min_height),
    metric!(row_height),
    metric!(indicator_size),
    metric!(indicator_stroke),
    metric!(label_gap),
    metric!(track_thickness),
    metric!(thumb_radius),
    metric!(scrollbar_width),
    metric!(scroll_thumb_min),
    metric!(list_row_height),
    metric!(menu_row_height),
    metric!(popup_pad),
    metric!(field_height),
    metric!(field_pad_y),
    metric!(field_pad_x),
];

pub const SPACING: &[Token] = &[
    token!("padding_sm()", t => t.padding_sm()),
    token!("padding_md()", t => t.padding_md()),
    token!("padding_lg()", t => t.padding_lg()),
    token!("font_size_body()", t => t.font_size_body()),
    token!("font_size_heading()", t => t.font_size_heading()),
    token!("tooltip_delay_ms()", t => t.tooltip_delay_ms()),
    token!("overlay_transition_ms()", t => t.overlay_transition_ms()),
    token!("window_backdrop()", t => format!("{:?}", t.window_backdrop())),
];

pub const RING: &[Token] = &[
    token!("focus_ring().color", t => hex(t.focus_ring().color)),
    token!("focus_ring().width", t => t.focus_ring().width),
    token!("focus_ring().offset", t => t.focus_ring().offset),
    token!("focus_ring().follows_shape", t => t.focus_ring().follows_shape),
    token!("state_layer().hover", t => format!("α {}", t.state_layer().hover)),
    token!("state_layer().pressed", t => format!("α {}", t.state_layer().pressed)),
];

pub const SYSTEM: &[Token] = &[
    token!("system_palette()", _t => format!("{:?}", system_palette())),
    token!("accent", _t => system_appearance().accent.map_or("none (the palette's)".into(), hex)),
    token!("contrast", _t => format!("{:?}", system_appearance().contrast)),
    token!("text_scale", _t => system_appearance().text_scale),
    token!("reduced_motion", _t => system_appearance().reduced_motion),
];
