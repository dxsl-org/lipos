// SPDX-License-Identifier: MIT OR Apache-2.0
//! The feature examples (`ui/*.lipos`): first frames, and what they do.

mod common;

use common::{check_frames, check_script, tree, Example};
use lipos::testing::Harness;
use lipos_examples::*;

const EXAMPLES: &[Example] = &[
    ("hello", || tree(Hello::new()), (240, 80)),
    ("counter", || tree(Counter::new()), (300, 72)),
    ("two_way", || tree(TwoWay::new()), (320, 200)),
    ("element_names", || tree(ElementNames::new()), (360, 240)),
    ("callbacks", || tree(Callbacks::new()), (320, 150)),
    ("structs_enums", || tree(StructsEnums::new()), (360, 110)),
    ("slots", || tree(Slots::new()), (320, 200)),
    ("imports", || tree(Imports::new()), (240, 64)),
    ("lists", || tree(Lists::new()), (320, 170)),
    ("list_view", || tree(ListViewExample::new()), (260, 160)),
    ("conditionals", || tree(Conditionals::new()), (260, 130)),
];

#[test]
fn feature_examples_draw_their_recorded_frames() {
    check_frames("features.frames", EXAMPLES);
}

#[test]
fn features_script_frames_match_on_a_supplied_renderer() {
    check_script(EXAMPLES);
}

/// Mount `c` (keeping a handle to it) in a harness of `size`.
fn harness<C: Clone + lipos::IntoNode>(c: &C, size: (u32, u32)) -> Harness {
    let mut h = Harness::new(c.clone(), size);
    h.frame();
    h
}

#[test]
fn counter_buttons_change_the_count() {
    let c = Counter::new();
    let mut h = harness(&c, (300, 72));
    h.click(150.0, 38.0);
    h.click(150.0, 38.0);
    h.click(26.0, 38.0);
    assert_eq!(c.count.value(), 1);
}

#[test]
fn two_way_widgets_write_their_properties() {
    let c = TwoWay::new();
    let mut h = harness(&c, (320, 200));
    h.click(25.0, 96.0);
    assert!(c.muted.value());
    h.click(200.0, 29.0);
    h.type_text("!");
    assert_eq!(c.name.value(), "Ada!");
    // And the other way: the app's writes show in the widgets.
    c.volume.set(0.9);
    h.frame();
}

#[test]
fn element_names_read_and_write_members() {
    let c = ElementNames::new();
    let mut h = harness(&c, (360, 240));
    h.click(95.0, 29.0);
    h.type_text("hi");
    h.click(207.0, 31.0);
    assert_eq!(c.last.value(), "hi");
}

#[test]
fn callbacks_reach_the_parent_and_return_its_answer() {
    let c = Callbacks::new();
    let mut h = harness(&c, (320, 150));
    h.click(68.0, 33.0); // +5 from the child
    h.click(32.0, 33.0); // +1 through the child's pub fn
    h.click(88.0, 97.0); // +1 from the parent calling stepper.bump()
    assert_eq!(c.total.value(), 7);
    h.click(68.0, 33.0);
    assert_eq!(
        c.total.value(),
        12,
        "the callback still runs past the limit, it answers false"
    );
}

#[test]
fn structs_enums_edit_fields_and_variants() {
    let c = StructsEnums::new();
    let mut h = harness(&c, (360, 110));
    h.click(52.0, 60.0);
    let pet = c.pet.value();
    assert_eq!(
        (pet.name.as_str(), pet.age, pet.mood),
        ("Rex", 4, Mood::Happy)
    );
    h.click(127.0, 60.0);
    assert_eq!(c.pet.value().mood, Mood::Grumpy);
    h.click(200.0, 60.0);
    assert_eq!(
        c.pet.value(),
        Pet {
            name: "Tom".into(),
            age: 0,
            mood: Mood::Calm
        }
    );
}

#[test]
fn lists_follow_row_edits_push_and_remove() {
    let c = Lists::new();
    let mut h = harness(&c, (320, 170));
    h.click(155.0, 55.0); // apples + 1
    assert_eq!(c.items.value().get(0).map(|r| r.qty), Some(3));
    h.click(185.0, 92.0); // remove pears
    h.frame();
    h.click(165.0, 92.0); // Add moved up one row
    let rows = c.items.value();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows.get(1).map(|r| r.name), Some("plums".into()));
}

#[test]
fn list_view_reports_the_selected_row() {
    let c = ListViewExample::new();
    let mut h = harness(&c, (260, 160));
    h.click(60.0, 49.0);
    assert_eq!(c.picked.value(), 1);
}

#[test]
fn conditionals_follow_the_score() {
    let c = Conditionals::new();
    let mut h = harness(&c, (260, 130));
    h.click(83.0, 90.0);
    assert_eq!(c.score.value(), 80);
    h.frame();
}
