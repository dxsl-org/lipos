// SPDX-License-Identifier: MIT OR Apache-2.0
//! `cargo-lipos` CLI binary entrypoint (`cargo lipos mobile ...`).
#![deny(missing_docs)]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Err(err) = cargo_lipos::run_cli(&args) {
        eprintln!("cargo-lipos: {err}");
        std::process::exit(1);
    }
}
