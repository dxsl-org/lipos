// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared `.lipos` mobile showcase running natively on Desktop (`lipos-winit`),
//! Android (`lipos-android`), and iOS (`lipos-ios`).
#![deny(missing_docs)]

use lipos::navigation::{Navigator, Router, StackNavigator};
use lipos::prelude::*;
use lipos::theme::{Design, SystemPalette};

#[allow(missing_docs)]
mod generated {
    use super::initial_messages;
    use lipos::prelude::*;
    include!(concat!(env!("OUT_DIR"), "/lipos.rs"));
}

pub use generated::{MobileShowcase, ShowcaseMessage};

fn initial_message_rows() -> Vec<ShowcaseMessage> {
    let mut rows = vec![
        ShowcaseMessage {
            author: "Lipos".into(),
            text: "Xin chào! Giao diện thuần Rust chạy trên Android & iOS.".into(),
        },
        ShowcaseMessage {
            author: "Tiếng Việt".into(),
            text: "Hỗ trợ gõ Telex/VNI, SafeArea, vuốt mượt 120 Hz và Predictive Back.".into(),
        },
        ShowcaseMessage {
            author: "Design".into(),
            text: "Chuyển trực tiếp giữa Material 3, Cupertino, Fluent, Cellos, Classic và Paper ngay trong app.".into(),
        },
    ];
    for i in 1..=21 {
        rows.push(ShowcaseMessage {
            author: format!("Mục #{i}"),
            text: format!("Dòng cuộn thử nghiệm số {i} — kiểm tra quán tính kéo và chọn chữ."),
        });
    }
    rows
}

/// Initial scrollable Vietnamese and English messages populating the showcase list.
pub fn initial_messages() -> ModelRc<ShowcaseMessage> {
    ModelRc::from(VecModel::from(initial_message_rows()))
}

/// Live handles exposed to the desktop runner and integration tests.
pub struct ShowcaseHandles {
    /// Shared message feed model preserved across navigation transitions.
    pub messages: Signal<ModelRc<ShowcaseMessage>>,
    /// Draft text in the Vietnamese message composer.
    pub draft: Signal<String>,
    /// Active design index (`0` = Material 3, `1` = Cupertino, `2` = Fluent,
    /// `3` = Cellos, `4` = Classic, `5` = Paper).
    pub design_index: Signal<i32>,
    /// Dark mode flag.
    pub dark: Signal<bool>,
    /// Stack navigator hosting the home and detail routes.
    pub navigator: Navigator<&'static str>,
}

impl ShowcaseHandles {
    /// Reactive design system switched by the showcase's `"Theme"` button.
    pub fn design_value(&self) -> Computed<&'static dyn Design> {
        self.design_index.map(|&idx| match idx {
            0 => &lipos_designs::MATERIAL as &'static dyn Design,
            1 => &lipos_designs::CUPERTINO as &'static dyn Design,
            2 => &lipos_designs::FLUENT as &'static dyn Design,
            3 => &lipos_designs::CELLOS as &'static dyn Design,
            4 => &lipos_designs::CLASSIC as &'static dyn Design,
            _ => &lipos_designs::PAPER as &'static dyn Design,
        })
    }

    /// Reactive light/dark palette driven by the `"Dark"` checkbox.
    pub fn palette_value(&self) -> Computed<SystemPalette> {
        self.dark.map(|&dark| {
            if dark {
                SystemPalette::Dark
            } else {
                SystemPalette::Light
            }
        })
    }
}

/// Build the showcase widget tree together with its reactive handles.
pub fn build_showcase() -> (impl IntoNode, ShowcaseHandles) {
    let messages = Signal::new(initial_messages());
    let draft = Signal::new(String::new());
    let design_index = Signal::new(if cfg!(target_os = "ios") { 1 } else { 0 });
    let dark = Signal::new(false);

    let (m_home, d_home, di_home, dk_home) = (
        messages.clone(),
        draft.clone(),
        design_index.clone(),
        dark.clone(),
    );
    let mut router = Router::new("home");
    router.register("home", move |nav| {
        let ui = MobileShowcase::new();
        ui.messages.set(m_home.value());
        ui.draft.set(d_home.value());
        ui.design_index.set(di_home.value());
        ui.dark.set(dk_home.value());

        // Mirror component edits back to the shared showcase handles.
        let di_shared = di_home.clone();
        ui.on_design_changed(move |idx| di_shared.set(idx));
        let dk_shared = dk_home.clone();
        ui.on_dark_changed(move |v| dk_shared.set(v));
        let d_shared = d_home.clone();
        ui.on_draft_changed(move |text| d_shared.set(text));

        let m_send = m_home.clone();
        let d_ui = ui.draft.clone();
        let d_outer = d_home.clone();
        ui.on_send_message(move || {
            let text = d_ui.value();
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                m_send.value().push(ShowcaseMessage {
                    author: "Bạn".into(),
                    text: trimmed.to_string(),
                });
                d_ui.set(String::new());
                d_outer.set(String::new());
            }
        });

        let nav_push = nav.clone();
        ui.on_open_detail(move || {
            let _ = nav_push.push("detail");
        });
        ui.into_node()
    });
    router.register("detail", move |nav| {
        let nav_pop = nav.clone();
        SafeArea::new(
            lipos::column![
                Text::new("Màn hình chi tiết").font_size(20.0),
                Text::new("Nhấn Quay lại hoặc vuốt Back hệ thống để trở về danh sách."),
                Button::new("Quay lại").on_clicked(move || {
                    let _ = nav_pop.pop();
                }),
            ]
            .gap(12.0),
        )
        .edges(SafeEdges::ALL)
        .padding(16.0)
        .into_node()
    });

    let stack = StackNavigator::new(router);
    let navigator = stack.navigator();
    (
        stack,
        ShowcaseHandles {
            messages,
            draft,
            design_index,
            dark,
            navigator,
        },
    )
}

/// Build the shared Lipos root node for Android, iOS, and desktop runners.
pub fn build_ui() -> impl IntoNode {
    build_showcase().0
}

/// Build a full [`App`] for Android and iOS with bundled Inter font and reactive
/// 5-design (Material 3 / Cupertino / Fluent / Lipos / Classic) & light/dark switching.
pub fn build_mobile_app(renderer: Box<dyn lipos::render::Renderer>) -> App {
    let (root, handles) = build_showcase();
    let mut app = App::new(root, renderer).with_font(lipos_fonts::INTER_REGULAR, 16.0);
    app.follow_design(handles.design_value());
    app.follow_palette(handles.palette_value());
    app
}

lipos_android::export_main!(app: build_mobile_app);
lipos_ios::export_main!(app: build_mobile_app);

#[cfg(test)]
mod tests {
    use super::*;
    use lipos::testing::Harness;

    #[test]
    fn showcase_renders_with_safe_area_sends_vietnamese_and_handles_back() {
        let (root, handles) = build_showcase();
        let mut h = Harness::new(root, (390, 844));
        h.app().set_design(&lipos_designs::CUPERTINO);
        h.app().set_safe_area(EdgeInsets::new(59.0, 0.0, 34.0, 0.0));
        h.app()
            .set_keyboard_insets(EdgeInsets::new(0.0, 0.0, 280.0, 0.0));
        h.frame();

        let initial_len = handles.messages.value().len();
        assert_eq!(initial_len, 24);

        // Tap Vietnamese composer TextEdit (above 280px keyboard + 12px padding),
        // type Vietnamese via IME commit, and tap the "Gửi" button to send.
        h.send(&[
            Event::TouchBegin {
                pos: lipos::layout::Point::new(140.0, 534.0),
                finger_id: 10,
            },
            Event::TouchEnd {
                pos: lipos::layout::Point::new(140.0, 534.0),
                finger_id: 10,
            },
        ]);
        h.frame();
        h.send(&[Event::ImeCommit("Đã xong tiếng Việt".into())]);
        h.frame();
        assert_eq!(handles.draft.value(), "Đã xong tiếng Việt");

        h.send(&[
            Event::TouchBegin {
                pos: lipos::layout::Point::new(355.0, 534.0),
                finger_id: 11,
            },
            Event::TouchEnd {
                pos: lipos::layout::Point::new(355.0, 534.0),
                finger_id: 11,
            },
        ]);
        h.frame();
        assert_eq!(handles.messages.value().len(), initial_len + 1);
        assert_eq!(handles.draft.value(), "");

        // Navigate to detail and verify system Back pops cleanly back to home.
        assert!(handles.navigator.push("detail"));
        h.frame();
        assert_eq!(*handles.navigator.current().get(), "detail");
        assert!(h.app().back_requested());
        for _ in 0..20 {
            h.app().tick_with_dt(&[], 16);
        }
        assert_eq!(*handles.navigator.current().get(), "home");
        assert!(!h.app().back_requested());

        // Cycle through all 6 design systems in both light and dark modes.
        h.app().follow_design(handles.design_value());
        h.app().follow_palette(handles.palette_value());
        for idx in 0..=5 {
            handles.design_index.set(idx);
            for dark in [false, true] {
                handles.dark.set(dark);
                h.frame();
            }
        }
    }
}
