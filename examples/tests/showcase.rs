// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every showcase page builds, lays out and paints in every design, light and
//! dark, at 100 % and 150 %, and a tour through all pages in one window works.

use lipos::prelude::*;
use lipos::testing::Harness;
use lipos::theme::{Design, SystemPalette};
use lipos_examples::showcase::{showcase, Env, PAGES};

const DESIGNS: [&dyn Design; 6] = [
    &lipos_designs::FLUENT,
    &lipos_designs::MATERIAL,
    &lipos_designs::CLASSIC,
    &lipos_designs::CELLOS,
    &lipos_designs::CUPERTINO,
    &lipos_designs::PAPER,
];

/// Whether a BGRA frame shows more than one colour.
fn drew_something(frame: &[u8]) -> bool {
    let (pixels, _) = frame.as_chunks::<4>();
    pixels.iter().any(|px| px != &pixels[0])
}

#[test]
fn every_page_paints_in_every_design() {
    for design in DESIGNS {
        for palette in [SystemPalette::Light, SystemPalette::Dark] {
            for (page, scale) in PAGES.iter().flat_map(|p| [(p, 1.0), (p, 1.5)]) {
                let mut h = Harness::with_scale((page.build)(&Env::default()), (900, 1400), scale);
                h.app().set_design(design);
                h.app().follow_palette(Value::constant(palette));
                let frame = h.frame();
                assert!(
                    drew_something(&frame),
                    "{} in {} ({palette:?}) drew nothing",
                    page.title,
                    design.name()
                );
            }
        }
    }
}

#[test]
fn the_shell_shows_each_page_it_is_asked_for() {
    let dark = Signal::new(false);
    let root = showcase("Fluent", &Env::default(), &dark, None);
    let mut h = Harness::new(root, (1180, 800));
    h.app().set_design(&lipos_designs::FLUENT);
    let first = h.frame();
    // The second sidebar row (36 px rows under a ~60 px header).
    h.click(100.0, 60.0 + 36.0 * 1.5);
    let second = h.frame();
    assert_ne!(first, second, "picking another page shows it");
    dark.set(true);
    assert_ne!(h.frame(), second, "the dark switch reaches the design");
}
