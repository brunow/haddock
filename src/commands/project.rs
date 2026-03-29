//! Implementation of `haddock project`.

use std::env;
use std::path::Path;
use std::process::Command;

use crate::project_config::{find_project_config, load_project_config};

/// Executes `haddock project ...`.
pub(crate) fn run(args: &[String]) -> Result<String, String> {
    match args {
        [command] if command == "start" => start("global"),
        [command, section] if command == "start" => start(section),
        _ => Err(format!(
            "unknown project command `{}`\n\n{}",
            args.join(" "),
            usage_text()
        )),
    }
}

pub(crate) fn usage_text() -> &'static str {
    "Usage:\n  haddock project start\n  haddock project start <section>"
}

fn start(section_name: &str) -> Result<String, String> {
    let config_path = resolve_project_config_path()?;
    let config = load_project_config(&config_path)?;
    let section = config.section(section_name)?;
    let interactive_shell = env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());

    execute_section(
        &config_path,
        section_name,
        &section.commands,
        Some(interactive_shell.as_str()),
    )
}

fn resolve_project_config_path() -> Result<std::path::PathBuf, String> {
    if let Some(path) = env::var_os("HADDOCK_PROJECT_CONFIG") {
        return Ok(path.into());
    }

    let current_dir = env::current_dir()
        .map_err(|error| format!("failed to resolve current directory: {error}"))?;
    find_project_config(&current_dir)
}

fn execute_section(
    config_path: &Path,
    section_name: &str,
    commands: &[String],
    interactive_shell: Option<&str>,
) -> Result<String, String> {
    let project_root = config_path.parent().ok_or_else(|| {
        format!(
            "failed to resolve the project root for `{}`",
            config_path.display()
        )
    })?;

    let script = build_startup_script(
        config_path,
        project_root,
        section_name,
        commands,
        interactive_shell,
    );
    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .current_dir(project_root)
        .status()
        .map_err(|error| format!("failed to launch project shell: {error}"))?;

    if status.success() {
        Ok(String::new())
    } else {
        Err(format!(
            "project section `{section_name}` exited with status {status}"
        ))
    }
}

fn build_startup_script(
    config_path: &Path,
    project_root: &Path,
    section_name: &str,
    commands: &[String],
    interactive_shell: Option<&str>,
) -> String {
    let mut script = String::new();
    script.push_str("cd ");
    script.push_str(&shell_quote(project_root));
    script.push_str(" || exit 1\n");
    script.push_str("export HADDOCK_PROJECT_ROOT=");
    script.push_str(&shell_quote(project_root));
    script.push('\n');
    script.push_str("export HADDOCK_PROJECT_FILE=");
    script.push_str(&shell_quote(config_path));
    script.push('\n');
    script.push_str("export HADDOCK_PROJECT_SECTION=");
    script.push_str(&shell_quote_lossy(section_name));
    script.push('\n');

    for command in commands {
        script.push_str(command.trim_end());
        script.push('\n');
    }

    if let Some(shell) = interactive_shell {
        script.push_str("exec ");
        script.push_str(&shell_quote(Path::new(shell)));
        script.push_str(" -i\n");
    }

    script
}

fn shell_quote(path: &Path) -> String {
    shell_quote_lossy(&path.to_string_lossy())
}

fn shell_quote_lossy(value: &str) -> String {
    let mut quoted = String::from("'");
    for character in value.chars() {
        if character == '\'' {
            quoted.push_str("'\"'\"'");
        } else {
            quoted.push(character);
        }
    }
    quoted.push('\'');
    quoted
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use crate::test_support::TestDir;

    use super::{build_startup_script, execute_section};

    #[test]
    fn build_startup_script_exports_project_metadata() {
        let config_path = Path::new("/tmp/example/.haddock.toml");
        let project_root = Path::new("/tmp/example");
        let script = build_startup_script(
            config_path,
            project_root,
            "api",
            &["export APP_ENV=api".to_string()],
            Some("/bin/zsh"),
        );

        assert!(script.contains("export HADDOCK_PROJECT_ROOT='/tmp/example'"));
        assert!(script.contains("export HADDOCK_PROJECT_FILE='/tmp/example/.haddock.toml'"));
        assert!(script.contains("export HADDOCK_PROJECT_SECTION='api'"));
        assert!(script.contains("export APP_ENV=api"));
        assert!(script.contains("exec '/bin/zsh' -i"));
    }

    #[test]
    fn execute_section_runs_commands_in_project_root() {
        let temp = TestDir::new();
        let project_root = temp.path.join("repo");
        fs::create_dir_all(&project_root).expect("failed to create project root");
        let config_path = project_root.join(".haddock.toml");
        let output_path = project_root.join("started.txt");
        fs::write(&config_path, "[global]\ncommands = [\"pwd\"]\n")
            .expect("failed to write config");

        execute_section(
            &config_path,
            "global",
            &[format!(
                "printf '%s|%s' \"$PWD\" \"$HADDOCK_PROJECT_SECTION\" > {}",
                output_path.display()
            )],
            None,
        )
        .expect("section should execute");

        let output = fs::read_to_string(output_path).expect("output should exist");
        assert_eq!(output, format!("{}|global", project_root.display()));
    }
}
