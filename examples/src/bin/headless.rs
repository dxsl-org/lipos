// SPDX-License-Identifier: MIT OR Apache-2.0
//! Renders a widget tree without a window and writes the frame as a PNG:
//! `cargo run -p lipos-examples --bin headless -- --size 800x600 --scale 2 out.png`.
//!
//! `--size` is logical pixels; the PNG is `size × scale` physical pixels, the
//! frame a display at that scale would show.

use lipos::prelude::*;
use lipos::testing::Harness;

const USAGE: &str = "usage: headless [--size WxH] [--scale S] OUT.png";

fn main() {
    let (size, scale, out) = match parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            std::process::exit(2);
        }
    };
    let physical = (
        (size.0 as f32 * scale).round() as u32,
        (size.1 as f32 * scale).round() as u32,
    );
    let mut ui = Harness::with_scale(demo(), physical, scale);
    if let Err(e) = ui.save_png(&out) {
        eprintln!("{out}: {e}");
        std::process::exit(1);
    }
    println!("{out}: {}×{}", physical.0, physical.1);
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<((u32, u32), f32, String), String> {
    let (mut size, mut scale, mut out) = ((800, 600), 1.0, None);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--size" => {
                let v = value()?;
                size = v
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|&(w, h)| w > 0 && h > 0)
                    .ok_or(format!("bad --size {v}"))?;
            }
            "--scale" => {
                let v = value()?;
                scale = v
                    .parse()
                    .ok()
                    .filter(|s: &f32| s.is_finite() && *s > 0.0)
                    .ok_or(format!("bad --scale {v}"))?;
            }
            _ if out.is_none() && !arg.starts_with("--") => out = Some(arg),
            _ => return Err(format!("unexpected {arg}")),
        }
    }
    Ok((size, scale, out.ok_or("no output path")?))
}

fn demo() -> impl IntoNode {
    FlexBox::column()
        .gap(12.0)
        .padding(16.0)
        .child(Markdown::new(
            "# Lipos headless\n\nA frame drawn **without a window**, written as a PNG. \
             Tiếng Việt: Đã xong.\n\n- one\n- two\n\n```\nfn main() {}\n```",
        ))
        .child(Button::new("Button"))
}
