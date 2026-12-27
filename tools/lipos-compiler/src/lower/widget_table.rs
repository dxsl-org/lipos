// SPDX-License-Identifier: MIT OR Apache-2.0
//! The data of the widget table (see `widgets.rs` for its shape).

use super::widgets::{
    Args, Asset, Call, Children, HandlerSpec, Kind, PropSpec, Slot, Widget, ALIGN,
};

const fn arg(name: &'static str, slot: Slot, default: Option<&'static str>) -> PropSpec {
    PropSpec {
        name,
        slot,
        call: Call::Arg(default),
    }
}

const fn method(name: &'static str, slot: Slot, method: &'static str) -> PropSpec {
    PropSpec {
        name,
        slot,
        call: Call::Method(method),
    }
}

const fn on(
    name: &'static str,
    method: &'static str,
    params: &'static [Kind],
    args: Args,
) -> HandlerSpec {
    HandlerSpec {
        name,
        method,
        params,
        args,
        ret: None,
    }
}

/// A handler returning `bool` (`true`: handled).
const fn on_bool(name: &'static str, method: &'static str, params: &'static [Kind]) -> HandlerSpec {
    HandlerSpec {
        ret: Some(Kind::Bool),
        ..on(name, method, params, Args::Direct)
    }
}

const PADDING: PropSpec = method("padding", Slot::Fixed(Kind::Float), "padding");
const GAP: PropSpec = method("gap", Slot::Fixed(Kind::Float), "gap");
const WIDTH: PropSpec = method("width", Slot::Length, "width");
const HEIGHT: PropSpec = method("height", Slot::Length, "height");
const COLOR: PropSpec = method("color", Slot::Fixed(Kind::Color), "color");
const LINK: HandlerSpec = on("link", "on_link", &[Kind::Str], Args::Direct);
const CURSORS: &[(&str, &str)] = &[
    ("default", "Default"),
    ("pointer", "Pointer"),
    ("text", "Text"),
    ("resize_horizontal", "ResizeHorizontal"),
    ("resize_vertical", "ResizeVertical"),
    ("move", "Move"),
    ("not_allowed", "NotAllowed"),
];
const SAFE_EDGES: &[(&str, &str)] = &[
    ("none", "NONE"),
    ("top", "TOP"),
    ("right", "RIGHT"),
    ("bottom", "BOTTOM"),
    ("left", "LEFT"),
    ("horizontal", "HORIZONTAL"),
    ("vertical", "VERTICAL"),
    ("all", "ALL"),
];
const INPUT_TYPES: &[(&str, &str)] = &[
    ("text", "Text"),
    ("multiline", "Multiline"),
    ("email", "Email"),
    ("number", "Number"),
    ("decimal", "Decimal"),
    ("phone", "Phone"),
    ("password", "Password"),
    ("url", "Url"),
    ("search", "Search"),
];
const RETURN_KEYS: &[(&str, &str)] = &[
    ("default", "Default"),
    ("done", "Done"),
    ("go", "Go"),
    ("next", "Next"),
    ("search", "Search"),
    ("send", "Send"),
];

const STACK: &[PropSpec] = &[
    PADDING,
    GAP,
    WIDTH,
    HEIGHT,
    method(
        "align_items",
        Slot::Enum("AlignItems", ALIGN),
        "align_items",
    ),
];

const FONT_SIZE: PropSpec = method("font_size", Slot::Fixed(Kind::Float), "font_size");
const WEIGHTS: &[(&str, &str)] = &[
    ("normal", "Normal"),
    ("semibold", "SemiBold"),
    ("bold", "Bold"),
];
const FONT_WEIGHT: PropSpec = method(
    "font_weight",
    Slot::Enum("FontWeight", WEIGHTS),
    "font_weight",
);
const H_ALIGN: &[(&str, &str)] = &[("left", "Left"), ("center", "Center"), ("right", "Right")];
const V_ALIGN: &[(&str, &str)] = &[("top", "Top"), ("center", "Center"), ("bottom", "Bottom")];
const TEXT_WRAP: &[(&str, &str)] = &[("no_wrap", "NoWrap"), ("word_wrap", "WordWrap")];
const OVERFLOW: &[(&str, &str)] = &[("clip", "Clip"), ("elide", "Elide")];

const JUSTIFY: &[(&str, &str)] = &[
    ("start", "Start"),
    ("end", "End"),
    ("center", "Center"),
    ("space_between", "SpaceBetween"),
    ("space_around", "SpaceAround"),
    ("space_evenly", "SpaceEvenly"),
];
/// `error_correction: high;`
const QR_LEVELS: &[(&str, &str)] = &[
    ("low", "Low"),
    ("medium", "Medium"),
    ("quartile", "Quartile"),
    ("high", "High"),
];

/// `labels: vietnamese;` — the ready-made `DateLabels`.
const DATE_LABELS: &[(&str, &str)] = &[("english", "english()"), ("vietnamese", "vietnamese()")];

const BUTTON_VARIANTS: &[(&str, &str)] = &[
    ("default", "Default"),
    ("primary", "Primary"),
    ("outline", "Outline"),
    ("ghost", "Ghost"),
    ("danger", "Danger"),
];

pub(crate) const LINE_ICONS: &[(&str, &str)] = &[
    ("application", "Application"),
    ("appearance", "Appearance"),
    ("blocks", "Blocks"),
    ("code", "Code"),
    ("counter", "Counter"),
    ("dashboard", "Dashboard"),
    ("document", "Document"),
    ("folder", "Folder"),
    ("globe", "Globe"),
    ("image", "Image"),
    ("pulse", "Pulse"),
    ("search", "Search"),
    ("terminal", "Terminal"),
];

const STANDARD_BUTTON_KINDS: &[(&str, &str)] = &[
    ("ok", "Ok"),
    ("cancel", "Cancel"),
    ("apply", "Apply"),
    ("close", "Close"),
    ("reset", "Reset"),
    ("help", "Help"),
    ("yes", "Yes"),
    ("no", "No"),
    ("abort", "Abort"),
    ("retry", "Retry"),
    ("ignore", "Ignore"),
];

const BADGE_KINDS: &[(&str, &str)] = &[
    ("accent", "Accent"),
    ("neutral", "Neutral"),
    ("info", "Info"),
    ("success", "Success"),
    ("warning", "Warning"),
    ("error", "Error"),
];

const AVATAR_STATUSES: &[(&str, &str)] = &[
    ("none", "None"),
    ("online", "Online"),
    ("busy", "Busy"),
    ("away", "Away"),
    ("offline", "Offline"),
];

const ALERT_KINDS: &[(&str, &str)] = &[
    ("info", "Info"),
    ("success", "Success"),
    ("warning", "Warning"),
    ("error", "Error"),
];

const DRAWER_SIDES: &[(&str, &str)] = &[
    ("right", "Right"),
    ("left", "Left"),
    ("bottom", "Bottom"),
    ("top", "Top"),
];

const ALIGN_CONTENT: &[(&str, &str)] = &[
    ("start", "Start"),
    ("end", "End"),
    ("center", "Center"),
    ("stretch", "Stretch"),
    ("space_between", "SpaceBetween"),
    ("space_around", "SpaceAround"),
];
const WRAP: &[(&str, &str)] = &[
    ("no_wrap", "NoWrap"),
    ("wrap", "Wrap"),
    ("wrap_reverse", "WrapReverse"),
];
const FLEX: &[PropSpec] = &[
    PADDING,
    GAP,
    WIDTH,
    HEIGHT,
    method("justify", Slot::Enum("Justify", JUSTIFY), "justify"),
    method(
        "align_items",
        Slot::Enum("AlignItems", ALIGN),
        "align_items",
    ),
    method(
        "align_content",
        Slot::Enum("AlignContent", ALIGN_CONTENT),
        "align_content",
    ),
    method("wrap", Slot::Enum("FlexWrap", WRAP), "wrap"),
];

const fn widget(
    name: &'static str,
    builder: &'static str,
    props: &'static [PropSpec],
    handlers: &'static [HandlerSpec],
    children: Children,
) -> Widget {
    Widget {
        name,
        builder,
        props,
        handlers,
        children,
    }
}

pub(crate) const WIDGETS: &[Widget] = &[
    widget(
        "Column",
        "ui::column![",
        STACK,
        &[],
        Children::Stack("ui::column!["),
    ),
    widget("Row", "ui::row![", STACK, &[], Children::Stack("ui::row![")),
    widget("FlexRow", "ui::FlexBox::row()", FLEX, &[], Children::Flex),
    widget(
        "FlexColumn",
        "ui::FlexBox::column()",
        FLEX,
        &[],
        Children::Flex,
    ),
    widget(
        "Text",
        "ui::Text::new",
        &[
            arg("text", Slot::Value(Kind::Str), Some("\"\"")),
            method("color", Slot::Value(Kind::Color), "color"),
            FONT_SIZE,
            FONT_WEIGHT,
            method("font_italic", Slot::Fixed(Kind::Bool), "font_italic"),
            method("font_family", Slot::Fixed(Kind::Str), "font_family"),
            method("letter_spacing", Slot::Fixed(Kind::Float), "letter_spacing"),
            method(
                "horizontal_alignment",
                Slot::Enum("HorizontalAlignment", H_ALIGN),
                "horizontal_alignment",
            ),
            method(
                "vertical_alignment",
                Slot::Enum("VerticalAlignment", V_ALIGN),
                "vertical_alignment",
            ),
            method("wrap", Slot::Enum("TextWrap", TEXT_WRAP), "wrap"),
            method("overflow", Slot::Enum("TextOverflow", OVERFLOW), "overflow"),
            WIDTH,
            HEIGHT,
        ],
        &[],
        Children::None,
    ),
    widget(
        "Button",
        "ui::Button::new",
        &[
            arg("text", Slot::Value(Kind::Str), Some("\"\"")),
            FONT_SIZE,
            FONT_WEIGHT,
            method(
                "variant",
                Slot::Enum("ui::ButtonVariant", BUTTON_VARIANTS),
                "variant",
            ),
            method("icon", Slot::Enum("ui::LineIcon", LINE_ICONS), "icon"),
        ],
        &[on("clicked", "on_clicked", &[], Args::Direct)],
        Children::None,
    ),
    widget(
        "ProgressBar",
        "ui::ProgressBar::new",
        &[
            arg("value", Slot::Value(Kind::Float), Some("0.0")),
            COLOR,
            method("track", Slot::Fixed(Kind::Color), "track"),
            method("vertical", Slot::Flag, "vertical"),
            method("show_label", Slot::Flag, "show_label"),
        ],
        &[],
        Children::None,
    ),
    widget(
        "TabWidget",
        "ui::TabWidget::new",
        &[arg("current", Slot::Bound(Kind::Int), Some("0"))],
        &[on("changed", "on_changed", &[Kind::Int], Args::Direct)],
        Children::Tabs,
    ),
    widget(
        "Slider",
        "ui::Slider::new",
        &[
            arg("value", Slot::Bound(Kind::Float), Some("0.0")),
            method("minimum", Slot::Fixed(Kind::Float), "minimum"),
            method("maximum", Slot::Fixed(Kind::Float), "maximum"),
            method("step", Slot::Fixed(Kind::Float), "step"),
            method("vertical", Slot::Flag, "vertical"),
            WIDTH,
            HEIGHT,
        ],
        &[on("changed", "on_changed", &[Kind::Float], Args::Direct)],
        Children::None,
    ),
    widget(
        "Checkbox",
        "ui::Checkbox::new",
        &[
            arg("checked", Slot::Bound(Kind::Bool), Some("false")),
            method("label", Slot::Value(Kind::Str), "label"),
            method("indeterminate", Slot::Value(Kind::Bool), "indeterminate"),
        ],
        &[on("toggled", "on_toggled", &[Kind::Bool], Args::Direct)],
        Children::None,
    ),
    widget(
        "Switch",
        "ui::Switch::new",
        &[
            arg("checked", Slot::Bound(Kind::Bool), Some("false")),
            method("label", Slot::Value(Kind::Str), "label"),
        ],
        &[on("toggled", "on_toggled", &[Kind::Bool], Args::Direct)],
        Children::None,
    ),
    widget(
        "RadioGroup",
        "ui::RadioGroup::new",
        &[
            arg("selected", Slot::Bound(Kind::Int), Some("-1")),
            arg("options", Slot::Value(Kind::StrList), None),
            method("horizontal", Slot::Flag, "horizontal"),
        ],
        &[on("selected", "on_selected", &[Kind::Int], Args::Direct)],
        Children::None,
    ),
    widget(
        "SpinBox",
        "ui::SpinBox::new",
        &[
            arg("value", Slot::Bound(Kind::Int), Some("0")),
            method("minimum", Slot::Fixed(Kind::Int), "minimum"),
            method("maximum", Slot::Fixed(Kind::Int), "maximum"),
            method("step", Slot::Fixed(Kind::Int), "step"),
            WIDTH,
        ],
        &[on("changed", "on_changed", &[Kind::Int], Args::Direct)],
        Children::None,
    ),
    widget(
        "Spinner",
        "ui::Spinner::new",
        &[method("progress", Slot::Value(Kind::Float), "progress")],
        &[],
        Children::None,
    ),
    widget(
        "Grid",
        "ui::Grid::new",
        &[
            GAP,
            method("stretch_column", Slot::Fixed(Kind::Count), "stretch_column"),
            WIDTH,
        ],
        &[],
        Children::Grid,
    ),
    widget(
        "Stack",
        "ui::Stack::new",
        &[WIDTH, HEIGHT],
        &[],
        Children::Layers,
    ),
    widget(
        "Align",
        "ui::Align::new",
        &[
            method("horizontal", Slot::Enum("AlignItems", ALIGN), "horizontal"),
            method("vertical", Slot::Enum("AlignItems", ALIGN), "vertical"),
        ],
        &[],
        Children::One,
    ),
    widget(
        "GroupBox",
        "ui::GroupBox::new",
        &[arg("title", Slot::Value(Kind::Str), None)],
        &[],
        Children::One,
    ),
    widget(
        "Splitter",
        "ui::Splitter::new",
        &[
            method("ratio", Slot::Bound(Kind::Float), "ratio"),
            method("vertical", Slot::Flag, "vertical"),
        ],
        &[],
        Children::Two,
    ),
    widget(
        "TextEdit",
        "ui::TextEdit::new",
        &[
            arg("text", Slot::Bound(Kind::Str), Some("\"\"")),
            method("placeholder", Slot::Value(Kind::Str), "placeholder"),
            method("multiline", Slot::Fixed(Kind::Bool), "multiline"),
            method("password", Slot::Fixed(Kind::Bool), "password"),
            method(
                "input_type",
                Slot::Enum("TextInputKind", INPUT_TYPES),
                "input_type",
            ),
            method(
                "return_key",
                Slot::Enum("ReturnKeyAction", RETURN_KEYS),
                "return_key",
            ),
            method("read_only", Slot::Fixed(Kind::Bool), "read_only"),
            method("max_length", Slot::Fixed(Kind::Count), "max_length"),
            FONT_SIZE,
            method("font_family", Slot::Fixed(Kind::Str), "font_family"),
            method("min_height", Slot::Value(Kind::Float), "min_height"),
            method("max_height", Slot::Value(Kind::Float), "max_height"),
            method(
                "submit_on_enter",
                Slot::Value(Kind::Bool),
                "submit_on_enter",
            ),
            WIDTH,
            HEIGHT,
        ],
        &[
            on("submitted", "on_submitted", &[Kind::Str], Args::Direct),
            on("edited", "on_edited", &[Kind::Str], Args::Direct),
            on("focus", "on_focus", &[], Args::Direct),
            on("blur", "on_blur", &[], Args::Direct),
            on_bool("key_down", "on_key_down", &[Kind::KeyEvent]),
        ],
        Children::None,
    ),
    widget(
        "ListView",
        "ui::ListView::new",
        &[
            arg(
                "items",
                Slot::Value(Kind::StrList),
                Some("Vec::<String>::new()"),
            ),
            method("item_height", Slot::Fixed(Kind::Float), "item_height"),
            method("item_heights", Slot::RustValue, "item_heights"),
            method("selected", Slot::Index, "selected"),
            WIDTH,
            HEIGHT,
        ],
        &[on("selected", "on_selected", &[Kind::Int], Args::Direct)],
        Children::None,
    ),
    widget(
        "Dropdown",
        "ui::Dropdown::new",
        &[
            arg("selected", Slot::Bound(Kind::Str), Some("\"\"")),
            arg(
                "items",
                Slot::Value(Kind::StrList),
                Some("Vec::<String>::new()"),
            ),
            WIDTH,
        ],
        &[on("selected", "on_selected", &[Kind::Str], Args::Direct)],
        Children::None,
    ),
    widget(
        "ComboBox",
        "ui::ComboBox::new",
        &[
            arg("selected", Slot::Bound(Kind::Str), Some("\"\"")),
            arg(
                "items",
                Slot::Value(Kind::StrList),
                Some("Vec::<String>::new()"),
            ),
            method("allow_custom", Slot::Flag, "allow_custom"),
            WIDTH,
        ],
        &[on("selected", "on_selected", &[Kind::Str], Args::Direct)],
        Children::None,
    ),
    widget(
        "DatePicker",
        "ui::DatePicker::new",
        &[
            arg("value", Slot::Bound(Kind::Date), Some("Date::default()")),
            method("today", Slot::Fixed(Kind::Date), "today"),
            method("labels", Slot::Enum("DateLabels", DATE_LABELS), "labels"),
            method("minimum", Slot::Fixed(Kind::Date), "minimum"),
            method("maximum", Slot::Fixed(Kind::Date), "maximum"),
        ],
        &[on("accepted", "on_accepted", &[Kind::Date], Args::Direct)],
        Children::None,
    ),
    widget(
        "TimePicker",
        "ui::TimePicker::new",
        &[
            arg("value", Slot::Bound(Kind::Time), Some("Time::default()")),
            method("twelve_hour", Slot::Flag, "twelve_hour"),
        ],
        &[],
        Children::None,
    ),
    widget(
        "TableView",
        "ui::TableView::new",
        &[
            arg("rows", Slot::Rows, None),
            method("current_row", Slot::Bound(Kind::Int), "current_row"),
            WIDTH,
            HEIGHT,
        ],
        &[
            on(
                "sort_requested",
                "on_sort_requested",
                &[Kind::Int, Kind::Bool],
                Args::Direct,
            ),
            on(
                "row_activated",
                "on_row_activated",
                &[Kind::Int],
                Args::Direct,
            ),
        ],
        Children::Table,
    ),
    widget(
        "ScrollArea",
        "ui::ScrollArea::new",
        &[method("horizontal", Slot::Flag, "horizontal")],
        &[],
        Children::One,
    ),
    widget(
        "SafeArea",
        "ui::SafeArea::new",
        &[
            method("edges", Slot::Enum("SafeEdges", SAFE_EDGES), "edges"),
            method("avoid_keyboard", Slot::Fixed(Kind::Bool), "avoid_keyboard"),
            PADDING,
        ],
        &[],
        Children::One,
    ),
    widget(
        "Timer",
        "ui::Timer::new",
        &[
            arg("interval", Slot::Value(Kind::Int), Some("1000")),
            method("running", Slot::Value(Kind::Bool), "running"),
            method("repeat", Slot::Fixed(Kind::Bool), "repeat"),
        ],
        &[on("triggered", "on_triggered", &[], Args::Direct)],
        Children::None,
    ),
    widget(
        "KeyArea",
        "ui::KeyArea::new",
        &[],
        &[
            on_bool("key_pressed", "on_key_pressed", &[Kind::KeyEvent]),
            on_bool("key_released", "on_key_released", &[Kind::KeyEvent]),
        ],
        Children::One,
    ),
    widget(
        "ContextMenuArea",
        "ui::ContextMenuArea::new",
        &[],
        &[],
        Children::ContextMenu,
    ),
    widget("MenuBar", "ui::MenuBar::new", &[], &[], Children::Menus),
    widget(
        "Menu",
        "ui::Menu::new",
        &[arg("title", Slot::Fixed(Kind::Str), Some("\"\""))],
        &[],
        Children::Menu,
    ),
    widget(
        "MenuItem",
        "ui::MenuItem::new",
        &[
            arg("title", Slot::Fixed(Kind::Str), None),
            method("shortcut", Slot::Fixed(Kind::Str), "shortcut"),
            method("enabled", Slot::Value(Kind::Bool), "enabled"),
            method("checked", Slot::Value(Kind::Bool), "checked"),
        ],
        &[on("activated", "on_activated", &[], Args::Direct)],
        Children::None,
    ),
    widget(
        "TouchArea",
        "ui::TouchArea::new",
        &[
            method("has_hover", Slot::Out(Kind::Bool), "has_hover"),
            method(
                "mouse_cursor",
                Slot::Enum("CursorIcon", CURSORS),
                "mouse_cursor",
            ),
        ],
        &[
            on("tapped", "on_tapped", &[], Args::Direct),
            on(
                "dragged",
                "on_dragged",
                &[Kind::Float, Kind::Float],
                Args::Point,
            ),
            on(
                "secondary_tapped",
                "on_secondary_tapped",
                &[Kind::Float, Kind::Float],
                Args::Point,
            ),
            on("double_tapped", "on_double_tapped", &[], Args::Direct),
            on(
                "scrolled",
                "on_scrolled",
                &[Kind::Float, Kind::Float],
                Args::Direct,
            ),
        ],
        Children::One,
    ),
    widget(
        "Card",
        "ui::Card::new",
        &[
            PADDING,
            method("background", Slot::Value(Kind::Brush), "background"),
            method("border", Slot::Value(Kind::Color), "border"),
        ],
        &[],
        Children::One,
    ),
    widget(
        "Divider",
        "ui::Divider::horizontal",
        &[COLOR],
        &[],
        Children::None,
    ),
    widget(
        "Space",
        "ui::Space::new",
        &[
            arg("width", Slot::Fixed(Kind::Float), Some("0.0")),
            arg("height", Slot::Fixed(Kind::Float), Some("0.0")),
        ],
        &[],
        Children::None,
    ),
    widget(
        "Image",
        "ui::Image::new",
        &[
            arg("source", Slot::Asset(Asset::Image), None),
            method("width", Slot::Fixed(Kind::Float), "width"),
            method("height", Slot::Fixed(Kind::Float), "height"),
        ],
        &[],
        Children::None,
    ),
    widget(
        "Svg",
        // Feature-gated: the macro names the `svg` feature when it is off.
        "::lipos::__lipos_svg!(ui::Svg::new)",
        &[
            arg("source", Slot::Asset(Asset::Bytes), None),
            method("colorize", Slot::Value(Kind::Color), "colorize"),
            method("width", Slot::Fixed(Kind::Float), "width"),
            method("height", Slot::Fixed(Kind::Float), "height"),
        ],
        &[],
        Children::None,
    ),
    widget(
        "QrCode",
        "::lipos::__lipos_qr!(ui::QrCode::new)",
        &[
            arg("data", Slot::Value(Kind::Str), None),
            method("cell_size", Slot::Fixed(Kind::Float), "cell_size"),
            method(
                "error_correction",
                Slot::Enum("ui::QrErrorCorrection", QR_LEVELS),
                "error_correction",
            ),
        ],
        &[],
        Children::None,
    ),
    widget(
        "Drawing",
        "ui::Drawing::new",
        &[
            arg("paint", Slot::Function, None),
            WIDTH,
            HEIGHT,
            method("redraw", Slot::Redraw, "redraw"),
            method("event", Slot::Function, "on_event"),
        ],
        &[],
        Children::None,
    ),
    widget(
        "RichText",
        "ui::RichText::new",
        &[
            arg("spans", Slot::RustValue, None),
            method("line_spacing", Slot::Fixed(Kind::Float), "line_spacing"),
            COLOR,
        ],
        &[LINK],
        Children::None,
    ),
    widget(
        "Markdown",
        "ui::Markdown::new",
        &[
            arg("text", Slot::Value(Kind::Str), Some("\"\"")),
            method("font_scale", Slot::Fixed(Kind::Float), "font_scale"),
        ],
        &[LINK],
        Children::None,
    ),
    widget(
        "Icon",
        "ui::Icon::new",
        &[
            arg(
                "icon",
                Slot::Enum("ui::LineIcon", LINE_ICONS),
                Some("ui::LineIcon::Blocks"),
            ),
            method("size", Slot::Fixed(Kind::Float), "size"),
            method("color", Slot::Value(Kind::Color), "color"),
        ],
        &[],
        Children::None,
    ),
    widget(
        "StandardButton",
        "ui::StandardButton::new",
        &[arg(
            "kind",
            Slot::Enum("ui::StandardButtonKind", STANDARD_BUTTON_KINDS),
            Some("ui::StandardButtonKind::Ok"),
        )],
        &[on("clicked", "on_clicked", &[], Args::Direct)],
        Children::None,
    ),
    widget(
        "ToggleButton",
        "ui::ToggleButton::new",
        &[
            arg("checked", Slot::Bound(Kind::Bool), Some("false")),
            arg("label", Slot::Value(Kind::Str), Some("\"\"")),
            method("icon", Slot::Enum("ui::LineIcon", LINE_ICONS), "icon"),
        ],
        &[on("toggled", "on_toggled", &[Kind::Bool], Args::Direct)],
        Children::None,
    ),
    widget(
        "SegmentedControl",
        "ui::SegmentedControl::new",
        &[
            arg("selected", Slot::Bound(Kind::Int), Some("0")),
            arg("options", Slot::Value(Kind::StrList), None),
            WIDTH,
        ],
        &[on("changed", "on_changed", &[Kind::Int], Args::Direct)],
        Children::None,
    ),
    widget(
        "Badge",
        "ui::Badge::new",
        &[
            arg("text", Slot::Value(Kind::Str), Some("\"\"")),
            method("kind", Slot::Enum("ui::BadgeKind", BADGE_KINDS), "kind"),
            method("dot", Slot::Flag, "dot"),
        ],
        &[],
        Children::None,
    ),
    widget(
        "Tag",
        "ui::Tag::new",
        &[
            arg("text", Slot::Value(Kind::Str), Some("\"\"")),
            method("kind", Slot::Enum("ui::BadgeKind", BADGE_KINDS), "kind"),
            method("selected", Slot::Value(Kind::Bool), "selected"),
            method("closable", Slot::Flag, "closable"),
        ],
        &[
            on("clicked", "on_clicked", &[], Args::Direct),
            on("closed", "on_closed", &[], Args::Direct),
        ],
        Children::None,
    ),
    widget(
        "Avatar",
        "ui::Avatar::new",
        &[
            arg("name", Slot::Value(Kind::Str), Some("\"\"")),
            method("size", Slot::Fixed(Kind::Float), "size"),
            method(
                "status",
                Slot::Enum("ui::AvatarStatus", AVATAR_STATUSES),
                "status",
            ),
            COLOR,
        ],
        &[],
        Children::None,
    ),
    widget(
        "Kbd",
        "ui::Kbd::new",
        &[arg("keys", Slot::Value(Kind::Str), Some("\"\""))],
        &[],
        Children::None,
    ),
    widget(
        "Alert",
        "ui::Alert::new",
        &[
            arg("message", Slot::Value(Kind::Str), Some("\"\"")),
            method("title", Slot::Value(Kind::Str), "title"),
            method("kind", Slot::Enum("ui::AlertKind", ALERT_KINDS), "kind"),
            method("closable", Slot::Flag, "closable"),
            WIDTH,
        ],
        &[on("dismissed", "on_dismissed", &[], Args::Direct)],
        Children::None,
    ),
    widget(
        "Skeleton",
        "ui::Skeleton::new",
        &[
            WIDTH,
            HEIGHT,
            method("circle", Slot::Flag, "circle"),
            method("animated", Slot::Fixed(Kind::Bool), "animated"),
        ],
        &[],
        Children::None,
    ),
    widget(
        "EmptyState",
        "ui::EmptyState::new",
        &[
            arg("title", Slot::Value(Kind::Str), Some("\"\"")),
            method("description", Slot::Value(Kind::Str), "description"),
            method("icon", Slot::Enum("ui::LineIcon", LINE_ICONS), "icon"),
            WIDTH,
        ],
        &[],
        Children::Layers,
    ),
    widget(
        "NumberInput",
        "ui::NumberInput::new",
        &[
            arg("value", Slot::Bound(Kind::Float), Some("0.0")),
            method("minimum", Slot::Fixed(Kind::Float), "minimum"),
            method("maximum", Slot::Fixed(Kind::Float), "maximum"),
            method("step", Slot::Fixed(Kind::Float), "step"),
            method("decimals", Slot::Fixed(Kind::Count), "decimals"),
            WIDTH,
        ],
        &[on("changed", "on_changed", &[Kind::Float], Args::Direct)],
        Children::None,
    ),
    widget(
        "RangeSlider",
        "ui::RangeSlider::new",
        &[
            arg("low", Slot::Bound(Kind::Float), Some("0.0")),
            arg("high", Slot::Bound(Kind::Float), Some("1.0")),
            method("minimum", Slot::Fixed(Kind::Float), "minimum"),
            method("maximum", Slot::Fixed(Kind::Float), "maximum"),
            method("step", Slot::Fixed(Kind::Float), "step"),
            WIDTH,
        ],
        &[on(
            "changed",
            "on_changed",
            &[Kind::Float, Kind::Float],
            Args::Direct,
        )],
        Children::None,
    ),
    widget(
        "Rating",
        "ui::Rating::new",
        &[
            arg("value", Slot::Bound(Kind::Int), Some("0")),
            method("maximum", Slot::Fixed(Kind::Int), "maximum"),
            method("read_only", Slot::Fixed(Kind::Bool), "read_only"),
            method("size", Slot::Fixed(Kind::Float), "size"),
        ],
        &[on("changed", "on_changed", &[Kind::Int], Args::Direct)],
        Children::None,
    ),
    widget(
        "OtpInput",
        "ui::OtpInput::new",
        &[
            arg("text", Slot::Bound(Kind::Str), Some("\"\"")),
            method("length", Slot::Fixed(Kind::Count), "length"),
            method("password", Slot::Fixed(Kind::Bool), "password"),
        ],
        &[
            on("edited", "on_edited", &[Kind::Str], Args::Direct),
            on("completed", "on_completed", &[Kind::Str], Args::Direct),
        ],
        Children::None,
    ),
    widget(
        "ColorPicker",
        "ui::ColorPicker::new",
        &[
            arg("value", Slot::Bound(Kind::Color), Some("Color::BLACK")),
            method("show_hex", Slot::Fixed(Kind::Bool), "show_hex"),
            method("show_alpha", Slot::Fixed(Kind::Bool), "show_alpha"),
        ],
        &[on("changed", "on_changed", &[Kind::Color], Args::Direct)],
        Children::None,
    ),
    widget(
        "Calendar",
        "ui::Calendar::new",
        &[
            arg("value", Slot::Bound(Kind::Date), Some("Date::default()")),
            method("today", Slot::Fixed(Kind::Date), "today"),
            method("labels", Slot::Enum("DateLabels", DATE_LABELS), "labels"),
            method("minimum", Slot::Fixed(Kind::Date), "minimum"),
            method("maximum", Slot::Fixed(Kind::Date), "maximum"),
        ],
        &[on("selected", "on_selected", &[Kind::Date], Args::Direct)],
        Children::None,
    ),
    widget(
        "Collapsible",
        "ui::Collapsible::new",
        &[
            arg("title", Slot::Value(Kind::Str), None),
            method("open", Slot::Bound(Kind::Bool), "open"),
        ],
        &[on("toggled", "on_toggled", &[Kind::Bool], Args::Direct)],
        Children::One,
    ),
    widget(
        "Accordion",
        "ui::Accordion::new",
        &[
            arg("current", Slot::Bound(Kind::Int), Some("-1")),
            method("multiple", Slot::Flag, "multiple"),
            WIDTH,
        ],
        &[on("changed", "on_changed", &[Kind::Int], Args::Direct)],
        Children::Accordion,
    ),
    widget(
        "TreeView",
        "ui::TreeView::new",
        &[
            method("selected", Slot::Bound(Kind::Int), "selected"),
            method("item_height", Slot::Fixed(Kind::Float), "item_height"),
            WIDTH,
            HEIGHT,
        ],
        &[
            on("selected", "on_selected", &[Kind::Int], Args::Direct),
            on("activated", "on_activated", &[Kind::Int], Args::Direct),
        ],
        Children::Tree,
    ),
    widget(
        "Breadcrumb",
        "ui::Breadcrumb::new",
        &[
            arg(
                "items",
                Slot::Value(Kind::StrList),
                Some("Vec::<String>::new()"),
            ),
            method("separator", Slot::Fixed(Kind::Str), "separator"),
        ],
        &[on("activated", "on_activated", &[Kind::Int], Args::Direct)],
        Children::None,
    ),
    widget(
        "Pagination",
        "ui::Pagination::new",
        &[
            arg("page", Slot::Bound(Kind::Int), Some("1")),
            arg("total_pages", Slot::Value(Kind::Int), Some("1")),
        ],
        &[on("changed", "on_changed", &[Kind::Int], Args::Direct)],
        Children::None,
    ),
    widget(
        "Sidebar",
        "ui::Sidebar::new",
        &[
            arg("selected", Slot::Bound(Kind::Int), Some("0")),
            method("collapsed", Slot::Bound(Kind::Bool), "collapsed"),
            method("title", Slot::Value(Kind::Str), "title"),
            method("expanded_width", Slot::Fixed(Kind::Float), "expanded_width"),
            method(
                "collapsed_width",
                Slot::Fixed(Kind::Float),
                "collapsed_width",
            ),
            HEIGHT,
        ],
        &[
            on("changed", "on_changed", &[Kind::Int], Args::Direct),
            on("toggled", "on_toggled", &[Kind::Bool], Args::Direct),
        ],
        Children::Sidebar,
    ),
    widget(
        "Toolbar",
        "ui::Toolbar::new()",
        &[PADDING, GAP, WIDTH, HEIGHT],
        &[],
        Children::Flex,
    ),
    widget(
        "StatusBar",
        "ui::StatusBar::new",
        &[
            method("left", Slot::Value(Kind::Str), "left"),
            method("center", Slot::Value(Kind::Str), "center"),
            method("right", Slot::Value(Kind::Str), "right"),
            HEIGHT,
            WIDTH,
        ],
        &[],
        Children::None,
    ),
    widget(
        "DescriptionList",
        "ui::DescriptionList::new",
        &[
            method("label_width", Slot::Fixed(Kind::Float), "label_width"),
            method("striped", Slot::Flag, "striped"),
            method("bordered", Slot::Flag, "bordered"),
            WIDTH,
        ],
        &[],
        Children::Descriptions,
    ),
    widget(
        "Carousel",
        "ui::Carousel::new",
        &[
            arg("current", Slot::Bound(Kind::Int), Some("0")),
            WIDTH,
            HEIGHT,
            method("show_arrows", Slot::Fixed(Kind::Bool), "show_arrows"),
            method("show_dots", Slot::Fixed(Kind::Bool), "show_dots"),
            method("loop_around", Slot::Flag, "loop_around"),
        ],
        &[on("changed", "on_changed", &[Kind::Int], Args::Direct)],
        Children::Layers,
    ),
    widget(
        "Drawer",
        "ui::Drawer::new",
        &[
            method("open", Slot::Bound(Kind::Bool), "open"),
            method("side", Slot::Enum("ui::DrawerSide", DRAWER_SIDES), "side"),
            method("size", Slot::Fixed(Kind::Float), "size"),
            method("title", Slot::Value(Kind::Str), "title"),
            method("chromeless", Slot::Value(Kind::Bool), "chromeless"),
        ],
        &[on("closed", "on_closed", &[], Args::Direct)],
        Children::Two,
    ),
    widget(
        "Modal",
        "ui::Modal::new",
        &[
            method("open", Slot::Bound(Kind::Bool), "open"),
            method("dismissible", Slot::Value(Kind::Bool), "dismissible"),
            method(
                "close_on_backdrop",
                Slot::Value(Kind::Bool),
                "close_on_backdrop",
            ),
            method("dialog_width", Slot::Length, "dialog_width"),
            method("dialog_height", Slot::Length, "dialog_height"),
            method("max_width", Slot::Fixed(Kind::Float), "max_width"),
            method("max_height", Slot::Fixed(Kind::Float), "max_height"),
            method("top_offset", Slot::Value(Kind::Float), "top_offset"),
        ],
        &[
            on("closed", "on_closed", &[], Args::Direct),
            on("close_requested", "on_close_requested", &[], Args::Direct),
        ],
        Children::Two,
    ),
    widget(
        "ResponsiveBox",
        "ui::ResponsiveBox::new",
        &[method("breakpoint", Slot::Value(Kind::Float), "breakpoint")],
        &[],
        Children::Two,
    ),
    widget(
        "HoverCard",
        "ui::HoverCard::new",
        &[
            method("delay_ms", Slot::Fixed(Kind::Int), "delay_ms"),
            method("close_delay_ms", Slot::Fixed(Kind::Int), "close_delay_ms"),
        ],
        &[],
        Children::HoverCard,
    ),
    widget(
        "CommandPalette",
        "ui::CommandPalette::new",
        &[
            arg(
                "items",
                Slot::Value(Kind::StrList),
                Some("Vec::<String>::new()"),
            ),
            method("query", Slot::Bound(Kind::Str), "query"),
            method("placeholder", Slot::Value(Kind::Str), "placeholder"),
            WIDTH,
            HEIGHT,
        ],
        &[
            on("activated", "on_activated", &[Kind::Int], Args::Direct),
            on("dismissed", "on_dismissed", &[], Args::Direct),
        ],
        Children::None,
    ),
    widget(
        "DiffView",
        "ui::DiffView::new",
        &[
            arg("diff", Slot::Value(Kind::Str), Some("\"\"")),
            method(
                "show_line_numbers",
                Slot::Fixed(Kind::Bool),
                "show_line_numbers",
            ),
            WIDTH,
            HEIGHT,
        ],
        &[],
        Children::None,
    ),
    widget(
        "CodeView",
        "ui::CodeView::new",
        &[
            arg("text", Slot::Value(Kind::Str), Some("\"\"")),
            method("language", Slot::Value(Kind::Str), "language"),
            method("line_numbers", Slot::Value(Kind::Bool), "line_numbers"),
            method("start_line", Slot::Value(Kind::Count), "start_line"),
            method("font_size", Slot::Value(Kind::Float), "font_size"),
            WIDTH,
            HEIGHT,
        ],
        &[],
        Children::None,
    ),
    widget(
        "PieChart",
        "ui::PieChart::new",
        &[
            method("hole_ratio", Slot::Fixed(Kind::Float), "hole_ratio"),
            method("show_legend", Slot::Fixed(Kind::Bool), "show_legend"),
            WIDTH,
            HEIGHT,
        ],
        &[],
        Children::Pie,
    ),
    widget(
        "Sparkline",
        "ui::Sparkline::new",
        &[
            arg("data", Slot::RustValue, None),
            COLOR,
            method("fill_area", Slot::Fixed(Kind::Bool), "fill_area"),
            WIDTH,
            HEIGHT,
        ],
        &[],
        Children::None,
    ),
];

#[cfg(test)]
mod tests {
    use super::super::widgets::{Call, FLEX_CHILD};
    use super::WIDGETS;

    /// Elements whose Rust spelling is not `ui::<Element>::..`: the stacking
    /// macros and the two directions of `FlexBox`.
    const SPELLED_OTHERWISE: &[(&str, &str)] = &[
        ("Column", "ui::column!["),
        ("Row", "ui::row!["),
        ("FlexRow", "ui::FlexBox::row()"),
        ("FlexColumn", "ui::FlexBox::column()"),
    ];

    /// Properties set by a method of another name, with the reason.
    const RENAMED: &[(&str, &str, &str)] = &[
        // A Rust event function, so it reads as a handler in Rust.
        ("Drawing", "event", "on_event"),
    ];

    /// One vocabulary: the `.lipos` element is the Rust type, handler `x` is
    /// method `on_x`, and a property is the method of the same name, so code
    /// written in either way reads the same.
    #[test]
    fn lipos_names_are_the_rust_names() {
        for w in WIDGETS {
            match SPELLED_OTHERWISE.iter().find(|(name, _)| *name == w.name) {
                Some((_, builder)) => assert_eq!(w.builder, *builder, "{}", w.name),
                // A feature-gated widget's builder is wrapped in its gate macro.
                None => assert!(
                    w.builder.starts_with(&format!("ui::{}::", w.name))
                        || w.builder.ends_with(&format!("!(ui::{}::new)", w.name)),
                    "{} is built by {}, not its own type",
                    w.name,
                    w.builder
                ),
            }
            for h in w.handlers {
                assert_eq!(h.method, format!("on_{}", h.name), "{}.{}", w.name, h.name);
            }
            for p in w.props {
                let Call::Method(method) = p.call else {
                    continue;
                };
                let expected = RENAMED
                    .iter()
                    .find(|(widget, prop, _)| *widget == w.name && *prop == p.name)
                    .map_or(p.name, |(_, _, method)| *method);
                assert_eq!(method, expected, "{}.{}", w.name, p.name);
            }
        }
    }

    /// The fixtures Lipos compiles and renders use every widget, property and
    /// handler of the table, so each one is known to produce working Rust.
    #[test]
    fn the_fixtures_cover_the_whole_table() {
        let fixture = [
            include_str!("../../tests/fixtures/widgets.lipos"),
            include_str!("../../tests/fixtures/typography.lipos"),
            include_str!("../../tests/fixtures/visuals.lipos"),
            include_str!("../../tests/fixtures/input.lipos"),
            include_str!("../../tests/fixtures/motion.lipos"),
            include_str!("../../tests/fixtures/tabs.lipos"),
            include_str!("../../tests/fixtures/pointer.lipos"),
            include_str!("../../tests/fixtures/controls.lipos"),
            include_str!("../../tests/fixtures/menus.lipos"),
            include_str!("../../tests/fixtures/layout.lipos"),
            include_str!("../../tests/fixtures/data.lipos"),
            include_str!("../../tests/fixtures/pickers.lipos"),
            include_str!("../../tests/fixtures/media.lipos"),
            include_str!("../../tests/fixtures/mobile.lipos"),
            include_str!("../../tests/fixtures/desktop.lipos"),
            include_str!("../../tests/fixtures/catalog.lipos"),
            include_str!("../../tests/fixtures/navigation.lipos"),
        ]
        .concat();
        let has = |needle: String| fixture.contains(&needle);
        for w in WIDGETS {
            assert!(
                has(format!("{} {{", w.name)),
                "fixture lacks widget {}",
                w.name
            );
            for p in w.props.iter().chain(FLEX_CHILD) {
                let set = has(format!("{}: ", p.name)) || has(format!("{} @= ", p.name));
                assert!(set, "fixture never sets {}.{}", w.name, p.name);
            }
            for h in w.handlers {
                let used = has(format!("{} => ", h.name)) || has(format!("{}(", h.name));
                assert!(used, "fixture never handles {}.{}", w.name, h.name);
            }
        }
    }
}
