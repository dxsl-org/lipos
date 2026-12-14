// SPDX-License-Identifier: MIT OR Apache-2.0
//! Animate, Animated and Transform samples.

use lipos::animation::{easing, Animated};
use lipos::math::Affine;
use lipos::prelude::*;

use crate::showcase::{note, sample, section};

/// A small block that a transform visibly moves.
fn block(label: &str) -> impl IntoNode {
    Decoration::new(Text::new(String::from(label)))
        .padding(8.0)
        .border_width(1.0)
        .border_radius(6.0)
        .border_color(Color::rgba(128, 128, 128, 200))
}

pub fn animate() -> impl IntoNode {
    let right = Signal::new(false);
    let slide = |ease: fn(f32) -> f32, ms: u32| {
        Animated::new(
            right.map(|r| Affine::translate(if *r { 220.0 } else { 0.0 }, 0.0)),
            ms,
            ease,
        )
    };
    let runner = |name: &str, a: Animated<Affine>| {
        Animate::new(Transform::new(block(name)).transform(a.signal())).with(&a)
    };
    let fade = Animated::new(
        right.map(|r| if *r { 0.25 } else { 1.0 }),
        600,
        easing::ease_out,
    );
    let tint = Animated::new(
        right.map(|r| {
            if *r {
                Color::rgb(0x2e, 0x9e, 0x6a)
            } else {
                Color::rgb(0xd9, 0x3b, 0x5a)
            }
        }),
        600,
        easing::ease_in_out,
    );
    section(
        "Animate & Animated",
        "Animated::new(target, duration_ms, easing) follows a target; Animate::new(child).with(&a) runs it while shown.",
        lipos::column![
            sample(
                "target.set(…) starts every animation",
                Switch::new(&right).label("Move / Di chuyển"),
            ),
            sample("easing::linear, 800 ms", runner("linear", slide(easing::linear, 800))),
            sample("easing::ease_in", runner("ease_in", slide(easing::ease_in, 800))),
            sample("easing::ease_out", runner("ease_out", slide(easing::ease_out, 800))),
            sample("easing::ease_in_out", runner("ease_in_out", slide(easing::ease_in_out, 800))),
            sample("duration_ms: 150", runner("150 ms", slide(easing::ease_out, 150))),
            sample("duration_ms: 2000", runner("2000 ms", slide(easing::ease_out, 2000))),
            sample(
                "Animated<f32> → Decoration::opacity",
                Animate::new(Decoration::new(block("opacity")).opacity(fade.signal())).with(&fade),
            ),
            sample(
                "Animated<Color> → background",
                Animate::new(
                    Decoration::new(Text::new(String::from("Màu / colour")))
                        .padding(8.0)
                        .border_radius(6.0)
                        .background(tint.signal().map(|c| Paint::from(*c))),
                )
                .with(&tint),
            ),
            note("Lerp is implemented for f32, Color, Point, Size, Rect and Affine. a.animating() says whether it moves."),
            note("Reduced motion: when the system asks for less motion, Animated jumps to its target (Appearance::with_reduced_motion)."),
        ]
        .gap(12.0),
    )
}

pub fn transform() -> impl IntoNode {
    let turns = Signal::new(0.0f32);
    let spin = Animated::new(turns.map(|t| Affine::rotate(*t)), 700, easing::ease_in_out);
    let zoom = Signal::new(1.0f32);
    section(
        "Transform",
        "Draws its child rotated, scaled or moved about its centre; layout and hit-testing follow.",
        lipos::column![
            sample(
                "Affine::rotate(15.0)",
                Transform::new(block("rotate 15°")).transform(Affine::rotate(15.0))
            ),
            sample(
                "Affine::scale(1.4, 1.4)",
                Transform::new(block("scale 1.4")).transform(Affine::scale(1.4, 1.4))
            ),
            sample(
                "Affine::scale(1.6, 0.8)",
                Transform::new(block("non-uniform")).transform(Affine::scale(1.6, 0.8))
            ),
            sample(
                "Affine::translate(40.0, 6.0)",
                Transform::new(block("translate")).transform(Affine::translate(40.0, 6.0)),
            ),
            sample(
                "rotate(-10.0).then(scale(1.2, 1.2))",
                Transform::new(Button::new("Clickable / Bấm được"))
                    .transform(Affine::rotate(-10.0).then(Affine::scale(1.2, 1.2))),
            ),
            sample(
                ".transform(signal) — slider",
                lipos::row![
                    Slider::new(&zoom).minimum(0.5).maximum(2.0).width(160.0),
                    Transform::new(block("zoom")).transform(zoom.map(|z| Affine::scale(*z, *z))),
                ]
                .align_items(AlignItems::Center)
                .gap(24.0),
            ),
            sample(
                ".transform(animated.signal())",
                lipos::row![
                    Button::new("Rotate 90°").on_clicked(move || turns.update(|t| *t += 90.0)),
                    Animate::new(Transform::new(block("⟳ spin")).transform(spin.signal()))
                        .with(&spin),
                ]
                .align_items(AlignItems::Center)
                .gap(24.0),
            ),
        ]
        .gap(16.0),
    )
}
