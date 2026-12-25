// SPDX-License-Identifier: MIT OR Apache-2.0
extern crate std;

use lipos::render::Color;
use lipos::theme::{Design, SystemPalette, Theme, PAPER_THEME};

use super::{PAPER, PAPER_DARK, PAPER_LIGHT};

fn lum(c: Color) -> f64 {
    let ch = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
}

fn contrast(a: Color, b: Color) -> f64 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn palettes_map_to_themes() {
    assert_eq!(PAPER.name(), "Paper");
    assert!(!PAPER.follows_system_accent());
    let ptr = |t: &dyn Theme| t as *const dyn Theme as *const u8;
    assert_eq!(ptr(PAPER.theme(SystemPalette::Dark)), ptr(&PAPER_DARK));
    assert_eq!(ptr(PAPER.theme(SystemPalette::Light)), ptr(&PAPER_LIGHT));
    assert_eq!(ptr(PAPER.theme(SystemPalette::Paper)), ptr(&PAPER_LIGHT));
    // Light mode preserves the built-in PaperTheme base palette.
    assert_eq!(PAPER_LIGHT.bg(), PAPER_THEME.bg());
    assert_eq!(PAPER_LIGHT.surface(), PAPER_THEME.surface());
    assert_eq!(PAPER_LIGHT.text_primary(), PAPER_THEME.text_primary());
    assert_eq!(PAPER_LIGHT.accent(), PAPER_THEME.accent());
}

#[test]
fn text_is_legible() {
    for (name, t) in [("light", &PAPER_LIGHT), ("dark", &PAPER_DARK)] {
        assert!(
            contrast(t.text_primary(), t.bg()) >= 4.5,
            "{name}: text_primary on bg"
        );
        assert!(
            contrast(t.text_primary(), t.surface()) >= 4.5,
            "{name}: text_primary on surface"
        );
        assert!(
            contrast(t.text_secondary(), t.bg()) >= 4.5,
            "{name}: text_secondary on bg"
        );
        assert!(
            contrast(t.text_secondary(), t.surface()) >= 4.5,
            "{name}: text_secondary on surface"
        );
        assert!(
            contrast(t.list_selected_fg(), t.list_selected_bg()) >= 4.5,
            "{name}: list_selected"
        );
        assert!(
            contrast(t.look.on_accent, t.accent()) >= 4.5,
            "{name}: on_accent on accent"
        );
        assert!(contrast(t.link(), t.bg()) >= 4.5, "{name}: link on bg");
        for fill in [
            t.button_normal(),
            t.button_hovered(),
            t.button_pressed(),
            t.input_bg(),
        ] {
            assert!(
                contrast(t.text_primary(), fill) >= 4.5,
                "{name}: text_primary on control fill"
            );
        }
    }
}

#[test]
fn empty_check_boxes_and_radios_stand_out() {
    for (name, t) in [("light", &PAPER_LIGHT), ("dark", &PAPER_DARK)] {
        for behind in [t.bg(), t.surface(), t.look.well] {
            assert!(
                contrast(t.look.mark_border, behind) >= 3.0,
                "{name}: mark_border contrast"
            );
        }
    }
}
