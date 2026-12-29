//! The Zed extension for FLM documents: it tells Zed how to start the language server
//! `flm lsp`. The highlighting is in `languages/flm/`, and its parser in `grammar/`.

use zed_extension_api::settings::LspSettings;
use zed_extension_api::{self as zed, Command, LanguageServerId, Result, Worktree};

struct Flm;

impl zed::Extension for Flm {
    fn new() -> Self {
        Flm
    }

    /// The program is the setting `lsp.flm.binary.path`, or else `flm` on the `PATH` of the
    /// project's shell. The arguments are the setting `lsp.flm.binary.arguments`, or else `lsp`.
    fn language_server_command(&mut self, server: &LanguageServerId, worktree: &Worktree) -> Result<Command> {
        let binary = LspSettings::for_worktree(server.as_ref(), worktree)?.binary;
        let (path, arguments, env) = match binary {
            Some(binary) => (binary.path, binary.arguments, binary.env),
            None => (None, None, None),
        };
        let command = path.or_else(|| worktree.which("flm")).ok_or(
            "Program ‘flm’ not found on the PATH; install it, or specify its path in the setting \
             ‘lsp.flm.binary.path’",
        )?;
        let mut environment = worktree.shell_env();
        environment.extend(env.into_iter().flatten());
        Ok(Command { command, args: arguments.unwrap_or_else(|| vec!["lsp".into()]), env: environment })
    }
}

zed::register_extension!(Flm);
