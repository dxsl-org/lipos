// SPDX-License-Identifier: MIT OR Apache-2.0
#![doc = include_str!("../README.md")]
#![deny(missing_docs)]

pub mod android;
pub mod cli;
pub mod doctor;
pub mod fmt;
pub mod init;
pub mod ios;
pub mod preview;
pub mod templates;

use std::path::PathBuf;
use std::process::Command;

use cli::{CommandKind, Platform};
use doctor::SystemProbe;

/// One subprocess invocation in a mobile build or dev pipeline.
///
/// Always executed via [`Command::new`] + [`Command::args`] — never via shell
/// string interpolation (`sh -c`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandSpec {
    /// Executable program name or path.
    pub program: String,
    /// Literal argument vector passed directly to `execve`.
    pub args: Vec<String>,
    /// Working directory for the command.
    pub cwd: PathBuf,
    /// Extra environment variables `(KEY, VALUE)`.
    pub envs: Vec<(String, String)>,
}

impl CommandSpec {
    /// Construct a [`CommandSpec`] with no extra environment overrides.
    pub fn new(program: impl Into<String>, args: Vec<String>, cwd: PathBuf) -> Self {
        Self {
            program: program.into(),
            args,
            cwd,
            envs: Vec::new(),
        }
    }
}

/// Execute a sequence of [`CommandSpec`] steps in order, stopping at the first failure.
pub fn execute_plan(plan: &[CommandSpec]) -> Result<(), String> {
    for spec in plan {
        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args).current_dir(&spec.cwd);
        for (k, v) in &spec.envs {
            cmd.env(k, v);
        }
        let status = cmd.status().map_err(|e| {
            format!(
                "failed to launch `{}` in {}: {e}",
                spec.program,
                spec.cwd.display()
            )
        })?;
        if !status.success() {
            return Err(format!(
                "`{} {}` exited with {status}",
                spec.program,
                spec.args.join(" ")
            ));
        }
    }
    Ok(())
}

/// Parse CLI arguments and execute the requested `cargo lipos <fmt|preview|mobile>` command.
pub fn run_cli(args: &[String]) -> Result<(), String> {
    match cli::parse_args(args)? {
        CommandKind::Help => {
            println!("{}", cli::USAGE);
            Ok(())
        }
        CommandKind::Fmt(opts) => {
            let (checked, changed) = fmt::run_fmt(&opts)?;
            if opts.check {
                println!("All {checked} .lipos file(s) are properly formatted.");
            } else {
                println!("Formatted {} of {checked} .lipos file(s).", changed.len());
            }
            Ok(())
        }
        CommandKind::Preview(opts) => preview::run_preview(&opts),
        CommandKind::Doctor => {
            let report = doctor::run_doctor(&SystemProbe, std::env::consts::OS);
            print!("{report}");
            Ok(())
        }
        CommandKind::Init(opts) => {
            let written = init::scaffold_project(&opts)?;
            println!(
                "Scaffolded {} file(s) under {}/mobile:",
                written.len(),
                opts.dir.display()
            );
            for path in &written {
                println!("  {}", path.display());
            }
            Ok(())
        }
        CommandKind::Build(opts) => match opts.platform {
            Platform::Android => {
                android::sync_android_bridge(&opts.dir)?;
                let plan = android::plan_android_build(&opts)?;
                execute_plan(&plan)
            }
            Platform::Ios => ios::run_ios_build(&opts),
        },
        CommandKind::Dev(opts) => match opts.platform {
            Platform::Android => {
                android::sync_android_bridge(&opts.dir)?;
                let plan = android::plan_android_dev(&opts)?;
                execute_plan(&plan)
            }
            Platform::Ios => ios::run_ios_dev(&opts),
        },
    }
}
