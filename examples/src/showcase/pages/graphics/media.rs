// SPDX-License-Identifier: MIT OR Apache-2.0
//! Image, Svg and QrCode samples.

use lipos::prelude::*;

use crate::showcase::{note, sample, section};

const LANDSCAPE: &[u8] = include_bytes!("../../../../ui/media/landscape.png");
const GEAR: &[u8] = include_bytes!("../../../../ui/media/gear.svg");
const HEART: &[u8] = include_bytes!("../../../../ui/media/heart.svg");

/// A framed box so each `Fit` shows how it uses the rectangle.
fn framed(image: Image) -> impl IntoNode {
    Decoration::new(image.width(180.0).height(90.0))
        .border_width(1.0)
        .border_color(Color::rgba(128, 128, 128, 160))
}

/// A `size`×`size` BGRA checkerboard tinted by `shift`.
fn pattern(size: u32, shift: u8) -> Vec<u8> {
    let mut px = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let on = (x / 8 + y / 8) % 2 == 0;
            let v = (x * 255 / size) as u8;
            px.extend_from_slice(&[v, shift.wrapping_add(v / 2), if on { 230 } else { 40 }, 255]);
        }
    }
    px
}

pub fn images() -> impl IntoNode {
    let photo = Bitmap::decode(LANDSCAPE).ok();
    let swap: Signal<Option<Bitmap>> = Signal::new(photo.clone());
    let texture = Texture::new(64, 64);
    texture.update(|px| px.copy_from_slice(&pattern(64, 0)));
    let shift = Signal::new(0u8);
    let one = |fit: Fit| Image::new(photo.clone()).fit(fit);
    section(
        "Image",
        "A Bitmap (decoded with Bitmap::decode, or built from BGRA pixels) or a Texture updated in place.",
        lipos::column![
            sample("Image::new(bitmap) — .fit(Fit::Fill) default", framed(one(Fit::Fill))),
            sample(".fit(Fit::Contain)", framed(one(Fit::Contain))),
            sample(".fit(Fit::Cover)", framed(one(Fit::Cover))),
            sample(".fit(Fit::None) — own size, clipped", framed(one(Fit::None))),
            sample(".width(120.0).height(68.0)", Image::new(photo.clone()).width(120.0).height(68.0)),
            sample(
                "Image::new(signal) — None shows nothing",
                lipos::row![
                    Image::new(&swap).width(120.0).height(68.0).fit(Fit::Cover),
                    Button::new("Toggle / Ẩn hiện").on_clicked({
                        let swap = swap.clone();
                        move || {
                            let next = if swap.get().is_some() { None } else { photo.clone() };
                            swap.set(next);
                        }
                    }),
                ].align_items(AlignItems::Center)
                .gap(12.0),
            ),
            sample(
                "Bitmap::from_bgra(64, 64, pixels)",
                Image::new(Bitmap::from_bgra(64, 64, pattern(64, 120))).width(64.0).height(64.0),
            ),
            sample(
                "Image::texture(t) + t.update(…)",
                lipos::row![
                    Image::texture(texture.clone()).width(96.0).height(96.0),
                    Button::new("Repaint texture").on_clicked(move || {
                        shift.update(|s| *s = s.wrapping_add(40));
                        let p = pattern(64, shift.value());
                        texture.update(|px| px.copy_from_slice(&p));
                    }),
                ].align_items(AlignItems::Center)
                .gap(12.0),
            ),
        ]
        .gap(12.0),
    )
}

pub fn svgs() -> impl IntoNode {
    let tint = Signal::new(Color::rgb(0xd9, 0x3b, 0x5a));
    section(
        "Svg",
        "Vector images rasterised at any size and scale; shapes it cannot draw are listed by skipped().",
        lipos::column![
            sample("Svg::new(bytes) — natural size", lipos::row![Svg::new(GEAR), Svg::new(HEART)].align_items(AlignItems::Center).gap(12.0)),
            sample(
                ".width(…).height(…)",
                lipos::row![
                    Svg::new(GEAR).width(16.0).height(16.0),
                    Svg::new(GEAR).width(32.0).height(32.0),
                    Svg::new(GEAR).width(64.0).height(64.0),
                    Svg::new(HEART).width(96.0).height(96.0),
                ].align_items(AlignItems::Center)
                .gap(12.0),
            ),
            sample(
                ".colorize(color)",
                lipos::row![
                    Svg::new(HEART).width(48.0).height(48.0).colorize(Color::rgb(0xd9, 0x3b, 0x5a)),
                    Svg::new(GEAR).width(48.0).height(48.0).colorize(Color::rgb(0x2b, 0x7b, 0xe0)),
                ].align_items(AlignItems::Center)
                .gap(12.0),
            ),
            sample(
                ".colorize(signal) — live",
                lipos::row![
                    Svg::new(HEART).width(48.0).height(48.0).colorize(&tint),
                    Button::new("Recolour").on_clicked(move || {
                        tint.update(|c| *c = Color::rgb(c.g(), c.b(), c.r()));
                    }),
                ].align_items(AlignItems::Center)
                .gap(12.0),
            ),
            note(&format!("heart.svg skipped(): {:?}", Svg::new(HEART).skipped())),
        ]
        .gap(12.0),
    )
}

pub fn qr_codes() -> impl IntoNode {
    let url = Signal::new(String::from("https://lipos.dev/xin-chao"));
    let level = |l: QrErrorCorrection| QrCode::new(&url).cell_size(2.0).error_correction(l);
    section(
        "QrCode",
        "Encodes text; higher error correction survives more damage but needs more modules.",
        lipos::column![
            sample(
                "QrCode::new(text) — Medium, 4 px cells",
                QrCode::new("Xin chào, Lipos!")
            ),
            sample(
                ".cell_size(2.0)",
                QrCode::new("Xin chào, Lipos!").cell_size(2.0)
            ),
            sample(
                ".error_correction(Low / Medium / Quartile / High)",
                lipos::row![
                    level(QrErrorCorrection::Low),
                    level(QrErrorCorrection::Medium),
                    level(QrErrorCorrection::Quartile),
                    level(QrErrorCorrection::High),
                ]
                .align_items(AlignItems::Center)
                .gap(12.0),
            ),
            sample(
                "QrCode::new(signal) — type to re-encode",
                TextEdit::new(&url).width(320.0)
            ),
        ]
        .gap(12.0),
    )
}
