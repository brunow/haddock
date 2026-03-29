//! `haddock` is a small CLI for generating shell-friendly project launchers.
//!
//! The crate keeps its surface area intentionally small: callers pass CLI
//! arguments to [`run`], and the library resolves runtime paths, loads config,
//! discovers projects, generates launchers, and returns printable output.

mod commands;
mod config;
mod discovery;
mod project_config;
mod report;
mod runtime;

#[cfg(test)]
mod test_support;

use runtime::RuntimePaths;

/// Runs the CLI using arguments that exclude the executable name.
///
/// Successful commands return the text that should be printed to standard
/// output. Failures return a user-facing error message that is ready to be
/// shown on standard error.
pub fn run<I, S>(args: I) -> Result<String, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let args: Vec<String> = args.into_iter().map(Into::into).collect();

    match args.as_slice() {
        [] => Ok(commands::usage_text()),
        [command] if matches!(command.as_str(), "help" | "-h" | "--help") => {
            Ok(commands::usage_text())
        }
        [command] if command == "generate" => commands::generate::run(&RuntimePaths::from_env()?),
        [command, rest @ ..] if command == "project" => commands::project::run(rest),
        [command] if command == "setup" => commands::setup::run(&RuntimePaths::from_env()?),
        _ => Err(format!(
            "unknown command `{}`\n\n{}",
            args.join(" "),
            commands::usage_text()
        )),
    }
}
