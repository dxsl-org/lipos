// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zed extension connecting `.lipos` files to `lipos-lsp`.

use zed_extension_api as zed;

struct LiposExtension;

impl zed::Extension for LiposExtension {
    fn new() -> Self {
        Self
    }

    fn language_server_command(
        &mut self,
        _language_server_id: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> zed::Result<zed::Command> {
        let path = worktree.which("lipos-lsp").ok_or_else(|| {
            "lipos-lsp was not found on PATH. Install it with `cargo install lipos-lsp`."
                .to_string()
        })?;
        Ok(zed::Command {
            command: path,
            args: vec!["--stdio".to_string()],
            env: worktree.shell_env(),
        })
    }
}

zed::register_extension!(LiposExtension);
