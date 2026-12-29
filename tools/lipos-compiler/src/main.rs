// SPDX-License-Identifier: MIT OR Apache-2.0
//! `lipos-compiler [--emit rust] <file.lipos> [-o <out.rs>]`
//!
//! Prints (or writes) the builder code a `.lipos` file compiles to; files it
//! imports (inside the current directory) are checked with it. The output is
//! ordinary Rust: commit it and delete the `.lipos` file to eject from the DSL.

use std::{env, fs, process};

const USAGE: &str =
    "usage: lipos-compiler [--emit rust | --fmt [--check | -i]] <file.lipos> [-o <out>]";

fn fail(msg: &str) -> ! {
    eprintln!("{msg}");
    process::exit(1);
}

fn main() {
    let mut input = None;
    let mut output = None;
    let mut fmt_mode = false;
    let mut fmt_check = false;
    let mut fmt_in_place = false;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--emit" => match args.next().as_deref() {
                Some("rust") => {}
                Some(other) => fail(&format!(
                    "unsupported --emit target '{other}' (only 'rust')"
                )),
                None => fail(USAGE),
            },
            "--fmt" => fmt_mode = true,
            "--check" => fmt_check = true,
            "-i" | "--in-place" => fmt_in_place = true,
            "-o" => output = Some(args.next().unwrap_or_else(|| fail(USAGE))),
            "-h" | "--help" => {
                println!("{USAGE}");
                return;
            }
            _ if input.is_none() && !arg.starts_with('-') => input = Some(arg),
            _ => fail(USAGE),
        }
    }
    if !fmt_mode && (fmt_check || fmt_in_place) {
        fail("error: `--check` and `-i`/`--in-place` require `--fmt`");
    }
    let path = input.unwrap_or_else(|| fail(USAGE));
    if fmt_mode {
        let src = fs::read_to_string(&path)
            .unwrap_or_else(|e| fail(&format!("error reading {path}: {e}")));
        let formatted = match lipos_compiler::format::format_source(&src) {
            Ok(s) => s,
            Err(d) => fail(&format!("{d}")),
        };
        if fmt_check {
            if formatted != src {
                fail(&format!("{path}: not formatted"));
            }
            return;
        }
        if fmt_in_place {
            if formatted != src {
                fs::write(&path, formatted)
                    .unwrap_or_else(|e| fail(&format!("error writing {path}: {e}")));
            }
            return;
        }
        match output {
            Some(out) => fs::write(&out, formatted)
                .unwrap_or_else(|e| fail(&format!("error writing {out}: {e}"))),
            None => print!("{formatted}"),
        }
        return;
    }
    // Imports resolve inside the current directory, as inside a crate.
    let root = env::current_dir().unwrap_or_else(|e| fail(&format!("no current directory: {e}")));
    let file = root.join(&path);
    let rust = match lipos_compiler::compile_files(&root, std::slice::from_ref(&file)) {
        Ok(out) => out
            .into_iter()
            .find(|c| c.path == file)
            .map(|c| c.rust)
            .unwrap_or_default(),
        Err(diags) => {
            for d in &diags {
                eprintln!("{d}\n");
            }
            fail(&format!("{path}: {} error(s)", diags.len()))
        }
    };
    match output {
        Some(out) => {
            fs::write(&out, rust).unwrap_or_else(|e| fail(&format!("error writing {out}: {e}")))
        }
        None => print!("{rust}"),
    }
}
