// SPDX-License-Identifier: MIT OR Apache-2.0
//! Menus & overlays: dialogs, the menu bar, context menus, tooltips, popups
//! and toasts.

mod popups;

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::{note, sample, section, Env};

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![dialogs(), menus(), popups::page_sections()]
        .gap(24.0)
        .into_node()
}

fn dialogs() -> impl IntoNode {
    let result = Signal::new(String::from("No dialog answered yet."));
    let says = |what: &'static str| {
        let result = result.clone();
        move || result.set(format!("Answered: {what}"))
    };
    let alert = Button::new("Dialog::alert").on_clicked_cx({
        let ok = says("OK");
        move |cx, _| {
            cx.push_modal(Dialog::alert(
                "Đã lưu",
                "Tài liệu đã được lưu. The document was saved.",
                ok.clone(),
            ))
        }
    });
    let confirm = Button::new("Dialog::confirm").on_clicked_cx({
        let (yes, no) = (says("Confirm"), says("Cancel"));
        move |cx, _| {
            cx.push_modal(Dialog::confirm(
                "Xoá tệp?",
                "Delete “báo cáo.pdf” for good?",
                yes.clone(),
                no.clone(),
            ))
        }
    });
    let custom = Button::new("Dialog::new + buttons").on_clicked_cx({
        let (save, discard, cancel) = (says("Save"), says("Don't save"), says("Cancel"));
        move |cx, _| {
            cx.push_modal(
                Dialog::new("Unsaved changes")
                    .message("Save the changes to “ghi chú.txt” before closing?")
                    .button("Cancel", cancel.clone())
                    .button("Don't save", discard.clone())
                    .primary_button("Save", save.clone())
                    .width(420.0)
                    .height(180.0),
            )
        }
    });
    let bare = Button::new("Dialog::new (title only)")
        .on_clicked_cx(|cx, _| cx.push_modal(Dialog::new("Escape or a click outside closes me")));
    section(
        "Dialog",
        "A blocking modal over a scrim, pushed with EventCx::push_modal; a button runs its action, then closes it. Escape or a click outside closes it too.",
        lipos::column![
            sample("Dialog::alert(title, message, on_ok)", alert),
            sample("Dialog::confirm(…, on_confirm, on_cancel)", confirm),
            sample(
                ".message() .button() .primary_button() .width(420) .height(180)",
                custom
            ),
            sample("No buttons", bare),
            sample("Result", Text::new(result)),
        ]
        .gap(8.0),
    )
}

fn file_menu(chosen: &Signal<String>) -> Menu {
    let pick = |what: &'static str| {
        let chosen = chosen.clone();
        move || chosen.set(format!("Chosen: {what}"))
    };
    Menu::new("&File")
        .item(
            MenuItem::new("&New")
                .shortcut("Ctrl+N")
                .on_activated(pick("New")),
        )
        .item(
            MenuItem::new("&Open…")
                .shortcut("Ctrl+O")
                .on_activated(pick("Open")),
        )
        .submenu(
            Menu::new("Open &recent")
                .item(MenuItem::new("báo cáo.pdf").on_activated(pick("báo cáo.pdf")))
                .item(MenuItem::new("notes.md").on_activated(pick("notes.md"))),
        )
        .separator()
        .item(
            MenuItem::new("&Save")
                .shortcut("Ctrl+S")
                .on_activated(pick("Save")),
        )
        .item(MenuItem::new("Save &as…").enabled(false))
        .separator()
        .item(
            MenuItem::new("E&xit")
                .shortcut("Alt+F4")
                .on_activated(pick("Exit")),
        )
}

fn view_menu(wrap: &Signal<bool>, chosen: &Signal<String>) -> Menu {
    let toggle = {
        let (wrap, chosen) = (wrap.clone(), chosen.clone());
        move || {
            wrap.update(|w| *w = !*w);
            chosen.set(String::from("Chosen: Word wrap"));
        }
    };
    Menu::new("&View")
        .item(
            MenuItem::new("&Word wrap")
                .checked(wrap.clone())
                .shortcut("Alt+Z")
                .on_activated(toggle),
        )
        .item(MenuItem::new("&Status bar").checked(true))
        .item(MenuItem::new("&Minimap").checked(false).enabled(false))
}

fn menus() -> impl IntoNode {
    let chosen = Signal::new(String::from("Nothing chosen yet."));
    let wrap = Signal::new(true);
    let bar = MenuBar::new([file_menu(&chosen), view_menu(&wrap, &chosen)]);
    let ctx_chosen = chosen.clone();
    let context = ContextMenuArea::new(
        Card::new(Text::new(
            "Right-click here (or Shift+F10 when focused inside)",
        ))
        .padding(16.0),
        Menu::new("Context")
            .item(
                MenuItem::new("&Copy")
                    .shortcut("Ctrl+C")
                    .on_activated(move || ctx_chosen.set(String::from("Chosen: Copy"))),
            )
            .item(MenuItem::new("&Paste").shortcut("Ctrl+V").enabled(false))
            .separator()
            .submenu(
                Menu::new("&Share")
                    .item(MenuItem::new("E-mail"))
                    .item(MenuItem::new("Zalo")),
            ),
    );
    section(
        "Menus",
        "MenuBar takes Menus of MenuItems; while it is in the window, item shortcuts run from anywhere. Alt or F10 focuses the bar; & marks the access key.",
        lipos::column![
            sample("MenuBar::new([Menu…])", bar),
            note("File: .shortcut(\"Ctrl+N\"), .separator(), .submenu(Menu), .enabled(false). View: .checked(Signal) toggled by Alt+Z, .checked(true), disabled + checked."),
            sample("ContextMenuArea::new(child, menu)", context),
            sample("Last activated", Text::new(chosen)),
            sample("Word wrap (checked signal)", Switch::new(wrap).label("Word wrap")),
        ]
        .gap(8.0),
    )
}
