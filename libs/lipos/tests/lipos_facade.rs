// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every name `__lipos` gives generated code is the item a public path names,
//! so ejected code can be rewritten against the public API and hidden items
//! never leak through generated code. Each line fails to compile if the two
//! paths name different items.

use lipos::__lipos;

fn same<T>(x: T) -> T {
    x
}

#[test]
fn the_lipos_facade_names_only_public_items() {
    let _: fn(__lipos::Length) -> lipos::layout::Length = same;
    let _: fn(__lipos::Color) -> lipos::render::Color = same;
    let _: fn(__lipos::AlignContent) -> lipos::widgets::AlignContent = same;
    let _: fn(__lipos::AlignItems) -> lipos::widgets::AlignItems = same;
    let _: fn(__lipos::FlexItem) -> lipos::widgets::FlexItem = same;
    let _: fn(__lipos::FlexWrap) -> lipos::widgets::FlexWrap = same;
    let _: fn(__lipos::Justify) -> lipos::widgets::Justify = same;
    let _: fn(__lipos::TextSpan) -> lipos::widgets::TextSpan = same;
    let _: fn(__lipos::Signal<i32>) -> lipos::Signal<i32> = same;
    let _: fn(Box<dyn __lipos::Node>) -> Box<dyn lipos::Node> = same;
    fn into_node<T: __lipos::IntoNode>(x: T) -> Box<dyn lipos::Node> {
        lipos::IntoNode::into_node(x)
    }
    let _ = into_node(lipos::widgets::Space::new(1.0, 1.0));
    // `ui` is the widget module plus the stacking macros.
    let _: fn(__lipos::ui::Button) -> lipos::widgets::Button = same;
    let _: fn(__lipos::ui::ButtonVariant) -> lipos::widgets::ButtonVariant = same;
    let _: fn(__lipos::ui::FlexBox) -> lipos::widgets::FlexBox = same;
    let _: fn(__lipos::ui::Icon) -> lipos::widgets::Icon = same;
    let _: fn(__lipos::ui::LineIcon) -> lipos::widgets::LineIcon = same;
    let _: fn(__lipos::ui::StandardButton) -> lipos::widgets::StandardButton = same;
    let _: fn(__lipos::ui::StandardButtonKind) -> lipos::widgets::StandardButtonKind = same;
    let _: fn(__lipos::ui::ToggleButton) -> lipos::widgets::ToggleButton = same;
    let _: fn(__lipos::ui::SegmentedControl) -> lipos::widgets::SegmentedControl = same;
    let _: fn(__lipos::ui::Badge) -> lipos::widgets::Badge = same;
    let _: fn(__lipos::ui::BadgeKind) -> lipos::widgets::BadgeKind = same;
    let _: fn(__lipos::ui::Tag) -> lipos::widgets::Tag = same;
    let _: fn(__lipos::ui::Avatar) -> lipos::widgets::Avatar = same;
    let _: fn(__lipos::ui::AvatarStatus) -> lipos::widgets::AvatarStatus = same;
    let _: fn(__lipos::ui::Kbd) -> lipos::widgets::Kbd = same;
    let _: fn(__lipos::ui::Alert) -> lipos::widgets::Alert = same;
    let _: fn(__lipos::ui::AlertKind) -> lipos::widgets::AlertKind = same;
    let _: fn(__lipos::ui::Skeleton) -> lipos::widgets::Skeleton = same;
    let _: fn(__lipos::ui::EmptyState) -> lipos::widgets::EmptyState = same;
    let _: fn(__lipos::ui::NumberInput) -> lipos::widgets::NumberInput = same;
    let _: fn(__lipos::ui::RangeSlider) -> lipos::widgets::RangeSlider = same;
    let _: fn(__lipos::ui::Rating) -> lipos::widgets::Rating = same;
    let _: fn(__lipos::ui::OtpInput) -> lipos::widgets::OtpInput = same;
    let _: fn(__lipos::ui::ColorPicker) -> lipos::widgets::ColorPicker = same;
    let _: fn(__lipos::ui::Calendar) -> lipos::widgets::Calendar = same;
    let _: fn(__lipos::ui::Collapsible) -> lipos::widgets::Collapsible = same;
    let _: fn(__lipos::ui::Accordion) -> lipos::widgets::Accordion = same;
    let _: fn(__lipos::ui::TreeView) -> lipos::widgets::TreeView = same;
    let _: fn(__lipos::ui::TreeNode) -> lipos::widgets::TreeNode = same;
    let _: fn(__lipos::ui::Breadcrumb) -> lipos::widgets::Breadcrumb = same;
    let _: fn(__lipos::ui::Pagination) -> lipos::widgets::Pagination = same;
    let _: fn(__lipos::ui::Sidebar) -> lipos::widgets::Sidebar = same;
    let _: fn(__lipos::ui::SidebarItem) -> lipos::widgets::SidebarItem = same;
    let _: fn(__lipos::ui::Toolbar) -> lipos::widgets::Toolbar = same;
    let _: fn(__lipos::ui::StatusBar) -> lipos::widgets::StatusBar = same;
    let _: fn(__lipos::ui::DescriptionList) -> lipos::widgets::DescriptionList = same;
    let _: fn(__lipos::ui::Carousel) -> lipos::widgets::Carousel = same;
    let _: fn(__lipos::ui::Drawer) -> lipos::widgets::Drawer = same;
    let _: fn(__lipos::ui::DrawerSide) -> lipos::widgets::DrawerSide = same;
    let _: fn(__lipos::ui::HoverCard) -> lipos::widgets::HoverCard = same;
    let _: fn(__lipos::ui::CommandPalette) -> lipos::widgets::CommandPalette = same;
    let _: fn(__lipos::ui::CommandItem) -> lipos::widgets::CommandItem = same;
    let _: fn(__lipos::ui::DiffView) -> lipos::widgets::DiffView = same;
    let _: fn(__lipos::ui::PieChart) -> lipos::widgets::PieChart = same;
    let _: fn(__lipos::ui::PieSlice) -> lipos::widgets::PieSlice = same;
    let _: fn(__lipos::ui::Sparkline) -> lipos::widgets::Sparkline = same;
    let _: lipos::widgets::FlexBox = __lipos::ui::column![__lipos::ui::Text::new("a")];
    let _: lipos::widgets::FlexBox = __lipos::ui::row![__lipos::ui::Text::new("b")];
}

#[test]
fn stabilized_value_focus_builder_and_i32_callback_apis_compile() {
    use lipos::date::{Date, Time};
    use lipos::layout::Length;
    use lipos::model::{ModelRc, VecModel};
    use lipos::prelude::*;
    use lipos::text::{FontFamily, FontWeight, TextDirection, TextStyle};

    let focus = FocusHandle::new();
    let _dp = DatePicker::new(Date::default()).focus_handle(&focus);
    let _tp = TimePicker::new(Time::default()).focus_handle(&focus);
    let _cb = ComboBox::new("A", vec![String::from("A")]).focus_handle(&focus);
    let _dd = Dropdown::new("A", vec![String::from("A")]).on_selected(|_: &str| {});

    let items = Signal::new(vec![String::from("row 0")]);
    let _lv = ListView::new(&items)
        .item_heights(vec![24.0])
        .on_selected(|_: i32| {});
    let _vlv = VirtualListView::new(VecProvider::new(items, 24.0, |s, _| {
        Text::new(s.clone()).into_node()
    }))
    .on_selected(|_: i32| {});

    let rows = Signal::new(ModelRc::new(VecModel::from(vec![String::from("row 0")])));
    let _tv = TableView::new(&rows)
        .column(TableColumn::new("Item", |s: &String| s.clone()))
        .focus_handle(&focus)
        .on_sort_requested(|_: i32, _: bool| {})
        .on_row_activated(|_: i32| {});

    let _sb = StatusBar::new().height(Length::Fixed(24.0));
    let _toast = ToastConfig::info("Saved").duration_ms(1500);
    let _style = TextStyle::new()
        .with_size(14.0)
        .with_weight(FontWeight::SemiBold)
        .with_italic(true)
        .with_family(FontFamily::Mono)
        .with_letter_spacing(0.5)
        .with_direction(TextDirection::Auto);
}
