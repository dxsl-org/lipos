// SPDX-License-Identifier: MIT OR Apache-2.0
//! `lipos-lsp [--stdio]` binary entry point.

#![forbid(unsafe_code)]

use std::{env, process};

const USAGE: &str = "usage: lipos-lsp [--stdio] [--version] [--help]";

fn main() {
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "--stdio" => {}
            "-V" | "--version" => {
                println!("lipos-lsp {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return;
            }
            other => {
                eprintln!("lipos-lsp: unknown option `{other}`\n{USAGE}");
                process::exit(2);
            }
        }
    }

    if let Err(err) = lipos_lsp::run_stdio() {
        eprintln!("lipos-lsp: {err}");
        process::exit(1);
    }
}
