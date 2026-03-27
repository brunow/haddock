//! Implementation of `haddock generate`.
//!
//! The command loads configuration, discovers projects, writes or updates the
//! managed launchers, refreshes the aliases file, and reports the result.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::config::load_config;
use crate::discovery::{discover_projects, Project};
use crate::report::{format_summary, GenerateSummary};
use crate::runtime::RuntimePaths;

const MANAGED_MARKER: &str = "# haddock-generated";

/// Executes the `generate` command using the resolved runtime paths.
pub(crate) fn run(paths: &RuntimePaths) -> Result<String, String> {
    let config = load_config(&paths.config_path, &paths.home_dir)?;
    let discovery = discover_projects(&config)?;

    let mut summary = GenerateSummary {
        bin_dir: paths.bin_dir.clone(),
        aliases_path: paths.aliases_path.clone(),
        warnings: discovery.warnings,
        collisions: discovery.collisions,
        ..GenerateSummary::default()
    };

    fs::create_dir_all(&paths.bin_dir).map_err(|error| {
        format!(
            "failed to create bin directory `{}`: {error}",
            paths.bin_dir.display()
        )
    })?;
    if let Some(parent) = paths.aliases_path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "failed to create aliases directory `{}`: {error}",
                parent.display()
            )
        })?;
    }
    if let Some(parent) = paths.fish_aliases_path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "failed to create fish aliases directory `{}`: {error}",
                parent.display()
            )
        })?;
    }
    if let Some(parent) = paths.nushell_aliases_path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "failed to create nushell aliases directory `{}`: {error}",
                parent.display()
            )
        })?;
    }

    cleanup_stale_launchers(&paths.bin_dir, &discovery.projects, &mut summary)?;

    for project in &discovery.projects {
        match upsert_launcher(&paths.bin_dir, project)? {
            WriteResult::Created => summary.created.push(project.clone()),
            WriteResult::Updated => summary.updated.push(project.clone()),
            WriteResult::Unchanged => summary.unchanged.push(project.clone()),
            WriteResult::Skipped(reason) => summary.warnings.push(reason),
        }
    }

    write_posix_aliases_file(&paths.aliases_path, &paths.bin_dir, &discovery.projects)?;
    write_fish_aliases_file(&paths.fish_aliases_path, &discovery.projects)?;
    write_nushell_aliases_file(&paths.nushell_aliases_path, &discovery.projects)?;

    Ok(format_summary(&summary))
}

/// Removes managed launcher files that no longer correspond to a discovered
/// project.
fn cleanup_stale_launchers(
    bin_dir: &Path,
    projects: &[Project],
    summary: &mut GenerateSummary,
) -> Result<(), String> {
    let expected: BTreeSet<&str> = projects
        .iter()
        .map(|project| project.launcher_name.as_str())
        .collect();
    let entries = fs::read_dir(bin_dir).map_err(|error| {
        format!(
            "failed to read bin directory `{}`: {error}",
            bin_dir.display()
        )
    })?;

    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "failed to read an entry in `{}`: {error}",
                bin_dir.display()
            )
        })?;

        let path = entry.path();
        if !is_managed_launcher(&path)? {
            continue;
        }

        let file_name = entry.file_name();
        let file_name = file_name.to_string_lossy().to_string();

        if expected.contains(file_name.as_str()) {
            continue;
        }

        fs::remove_file(&path).map_err(|error| {
            format!(
                "failed to remove stale launcher `{}`: {error}",
                path.display()
            )
        })?;
        summary.removed.push(file_name);
    }

    Ok(())
}

/// Outcome of attempting to write one launcher file.
enum WriteResult {
    Created,
    Updated,
    Unchanged,
    Skipped(String),
}

/// Creates or updates a managed launcher for one discovered project.
fn upsert_launcher(bin_dir: &Path, project: &Project) -> Result<WriteResult, String> {
    let launcher_path = bin_dir.join(&project.launcher_name);
    let desired_content = launcher_script_content(&project.target_dir);

    if launcher_path.exists() {
        if !is_managed_launcher(&launcher_path)? {
            return Ok(WriteResult::Skipped(format!(
                "skipping `{}` because `{}` already exists and is not managed by haddock",
                project.command_name,
                launcher_path.display()
            )));
        }

        let existing_content = fs::read_to_string(&launcher_path).map_err(|error| {
            format!(
                "failed to read existing launcher `{}`: {error}",
                launcher_path.display()
            )
        })?;

        if existing_content == desired_content {
            ensure_executable(&launcher_path)?;
            return Ok(WriteResult::Unchanged);
        }

        fs::write(&launcher_path, desired_content).map_err(|error| {
            format!(
                "failed to update launcher `{}`: {error}",
                launcher_path.display()
            )
        })?;
        ensure_executable(&launcher_path)?;
        return Ok(WriteResult::Updated);
    }

    fs::write(&launcher_path, desired_content).map_err(|error| {
        format!(
            "failed to create launcher `{}`: {error}",
            launcher_path.display()
        )
    })?;
    ensure_executable(&launcher_path)?;

    Ok(WriteResult::Created)
}

/// Returns `true` when a file was previously generated by `haddock`.
fn is_managed_launcher(path: &Path) -> Result<bool, String> {
    if !path.is_file() {
        return Ok(false);
    }

    let content = fs::read_to_string(path)
        .map_err(|error| format!("failed to read launcher `{}`: {error}", path.display()))?;

    Ok(content.contains(MANAGED_MARKER))
}

/// Renders the shell snippet that changes into a project directory when
/// sourced.
fn launcher_script_content(target_dir: &Path) -> String {
    format!(
        "#!/bin/sh\n{MANAGED_MARKER}\ncd {} || exit 1\n",
        shell_quote(target_dir),
    )
}

/// Quotes a filesystem path for safe embedding inside POSIX shell code.
fn shell_quote(path: &Path) -> String {
    shell_quote_lossy(&path.to_string_lossy())
}

/// Quotes a string for safe use as a single shell token.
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

/// Rewrites the aliases file so it exactly matches the current discovered
/// projects.
fn write_posix_aliases_file(
    aliases_path: &Path,
    bin_dir: &Path,
    projects: &[Project],
) -> Result<(), String> {
    let mut content = String::from("# haddock-generated\n");

    for project in projects {
        content.push_str("alias ");
        content.push_str(&project.command_name);
        content.push_str("=\"source ");
        content.push_str(&shell_quote(&bin_dir.join(&project.launcher_name)));
        content.push_str("\"\n");
    }

    fs::write(aliases_path, content).map_err(|error| {
        format!(
            "failed to write aliases file `{}`: {error}",
            aliases_path.display()
        )
    })
}

/// Rewrites the fish aliases file using native function definitions.
fn write_fish_aliases_file(aliases_path: &Path, projects: &[Project]) -> Result<(), String> {
    let mut content = String::from("# haddock-generated\n");

    for project in projects {
        content.push_str("function ");
        content.push_str(&project.command_name);
        content.push('\n');
        content.push_str("    cd ");
        content.push_str(&double_quote_lossy(&project.target_dir.to_string_lossy()));
        content.push('\n');
        content.push_str("end\n");
    }

    fs::write(aliases_path, content).map_err(|error| {
        format!(
            "failed to write fish aliases file `{}`: {error}",
            aliases_path.display()
        )
    })
}

/// Rewrites the nushell aliases file using env-aware definitions.
fn write_nushell_aliases_file(aliases_path: &Path, projects: &[Project]) -> Result<(), String> {
    let mut content = String::from("# haddock-generated\n");

    for project in projects {
        content.push_str("def --env ");
        content.push_str(&project.command_name);
        content.push_str(" [] {\n");
        content.push_str("  cd ");
        content.push_str(&double_quote_lossy(&project.target_dir.to_string_lossy()));
        content.push('\n');
        content.push_str("}\n");
    }

    fs::write(aliases_path, content).map_err(|error| {
        format!(
            "failed to write nushell aliases file `{}`: {error}",
            aliases_path.display()
        )
    })
}

/// Quotes a string for safe use as a double-quoted shell literal.
fn double_quote_lossy(value: &str) -> String {
    let mut quoted = String::from("\"");

    for character in value.chars() {
        match character {
            '\\' => quoted.push_str("\\\\"),
            '"' => quoted.push_str("\\\""),
            '$' => quoted.push_str("\\$"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            other => quoted.push(other),
        }
    }

    quoted.push('"');
    quoted
}

/// Marks a generated launcher executable on Unix platforms.
fn ensure_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let mut permissions = fs::metadata(path)
            .map_err(|error| format!("failed to inspect `{}`: {error}", path.display()))?
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions)
            .map_err(|error| format!("failed to mark `{}` executable: {error}", path.display()))
    }

    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::runtime::RuntimePaths;
    use crate::test_support::TestDir;

    use super::run;

    fn runtime_paths(home_dir: &std::path::Path, haddock_home: &std::path::Path) -> RuntimePaths {
        RuntimePaths {
            home_dir: home_dir.to_path_buf(),
            config_path: haddock_home.join("config.toml"),
            bin_dir: haddock_home.join("bin"),
            aliases_path: haddock_home.join("aliases.sh"),
            fish_aliases_path: haddock_home.join("aliases.fish"),
            nushell_aliases_path: haddock_home.join("aliases.nu"),
        }
    }

    #[test]
    fn generate_updates_bin_dir_and_preserves_unmanaged_files() {
        let temp = TestDir::new();
        let home_dir = temp.path.join("home");
        let haddock_home = home_dir.join(".haddock");
        let paths = runtime_paths(&home_dir, &haddock_home);
        let watch_dir = home_dir.join("dev").join("ios");

        fs::create_dir_all(&paths.bin_dir).expect("failed to create bin dir");
        fs::create_dir_all(watch_dir.join("Aucast")).expect("failed to create Aucast");
        fs::create_dir_all(watch_dir.join("Thum")).expect("failed to create Thum");
        fs::create_dir_all(paths.config_path.parent().expect("config parent"))
            .expect("haddock home");

        fs::write(&paths.config_path, "watch_dirs = [\"~/dev/ios\"]")
            .expect("failed to write config");

        fs::write(
            paths.bin_dir.join("obsolete"),
            "#!/bin/sh\n# haddock-generated\nexit 0\n",
        )
        .expect("failed to write stale launcher");
        fs::write(paths.bin_dir.join("custom"), "#!/bin/sh\nexit 0\n")
            .expect("failed to write unmanaged launcher");

        let output = run(&paths).expect("generation should succeed");

        assert!(output.contains("Generated 2 launcher(s)"));
        assert!(output.contains("removed stale `obsolete`"));
        assert!(paths.bin_dir.join("Aucast").exists());
        assert!(paths.bin_dir.join("Thum").exists());
        assert!(!paths.bin_dir.join("obsolete").exists());
        assert!(paths.bin_dir.join("custom").exists());

        let launcher =
            fs::read_to_string(paths.bin_dir.join("Aucast")).expect("launcher should exist");
        assert!(launcher.contains("# haddock-generated"));
        assert!(!launcher.contains("exec "));
        assert!(launcher.contains("dev/ios/Aucast"));

        let aliases = fs::read_to_string(&paths.aliases_path).expect("aliases file should exist");
        assert!(aliases.contains("alias Aucast=\"source '"));
        assert!(aliases.contains(".haddock/bin/Aucast"));
        assert!(aliases.contains("alias Thum=\"source '"));

        let fish_aliases =
            fs::read_to_string(&paths.fish_aliases_path).expect("fish aliases should exist");
        assert!(fish_aliases.contains("function Aucast"));
        assert!(fish_aliases.contains("function Thum"));

        let nushell_aliases =
            fs::read_to_string(&paths.nushell_aliases_path).expect("nushell aliases should exist");
        assert!(nushell_aliases.contains("def --env Aucast []"));
        assert!(nushell_aliases.contains("def --env Thum []"));
    }

    #[test]
    fn generate_removes_deleted_projects_from_aliases_and_launchers() {
        let temp = TestDir::new();
        let home_dir = temp.path.join("home");
        let haddock_home = home_dir.join(".haddock");
        let paths = runtime_paths(&home_dir, &haddock_home);
        let watch_dir = home_dir.join("dev").join("ios");

        fs::create_dir_all(&paths.bin_dir).expect("failed to create bin dir");
        fs::create_dir_all(&watch_dir).expect("failed to create watch dir");
        fs::create_dir_all(paths.config_path.parent().expect("config parent"))
            .expect("haddock home");
        fs::write(&paths.config_path, "watch_dirs = [\"~/dev/ios\"]")
            .expect("failed to write config");

        fs::create_dir_all(watch_dir.join("Aucast")).expect("failed to create Aucast");
        run(&paths).expect("initial generation should succeed");

        fs::remove_dir_all(watch_dir.join("Aucast")).expect("failed to remove Aucast");

        let output = run(&paths).expect("second generation should succeed");

        assert!(output.contains("Generated 0 launcher(s)"));
        assert!(output.contains("removed stale `Aucast`"));
        assert!(!paths.bin_dir.join("Aucast").exists());
        assert_eq!(
            fs::read_to_string(&paths.aliases_path).expect("aliases file should exist"),
            "# haddock-generated\n"
        );
        assert_eq!(
            fs::read_to_string(&paths.fish_aliases_path).expect("fish aliases should exist"),
            "# haddock-generated\n"
        );
        assert_eq!(
            fs::read_to_string(&paths.nushell_aliases_path).expect("nushell aliases should exist"),
            "# haddock-generated\n"
        );
    }

    #[test]
    fn generate_preserves_case_sensitive_aliases_without_rewriting_launchers() {
        let temp = TestDir::new();
        let home_dir = temp.path.join("home");
        let haddock_home = home_dir.join(".haddock");
        let paths = runtime_paths(&home_dir, &haddock_home);
        let ios_watch_dir = home_dir.join("dev").join("ios");
        let rails_watch_dir = home_dir.join("dev").join("rails");

        fs::create_dir_all(&paths.bin_dir).expect("failed to create bin dir");
        fs::create_dir_all(ios_watch_dir.join("WakeUpBot")).expect("failed to create WakeUpBot");
        fs::create_dir_all(rails_watch_dir.join("wakeupbot")).expect("failed to create wakeupbot");
        fs::create_dir_all(paths.config_path.parent().expect("config parent"))
            .expect("haddock home");
        fs::write(
            &paths.config_path,
            "watch_dirs = [\"~/dev/ios\", \"~/dev/rails\"]",
        )
        .expect("failed to write config");

        let first_output = run(&paths).expect("first generation should succeed");

        let second_output = run(&paths).expect("second generation should succeed");

        assert!(first_output.contains("Generated 2 launcher(s)"));
        assert!(second_output.contains("Generated 2 launcher(s)"));
        assert!(!second_output.contains("updated `WakeUpBot`"));
        assert!(!second_output.contains("updated `wakeupbot`"));

        let wake_up_bot_launcher = "WakeUpBot--57616b655570426f74";
        let wakeupbot_launcher = "wakeupbot--77616b657570626f74";

        assert!(paths.bin_dir.join(wake_up_bot_launcher).exists());
        assert!(paths.bin_dir.join(wakeupbot_launcher).exists());

        let aliases = fs::read_to_string(&paths.aliases_path).expect("aliases file should exist");
        assert!(aliases.contains(&format!(
            "alias WakeUpBot=\"source '{}",
            paths.bin_dir.join(wake_up_bot_launcher).display()
        )));
        assert!(aliases.contains(&format!(
            "alias wakeupbot=\"source '{}",
            paths.bin_dir.join(wakeupbot_launcher).display()
        )));

        let fish_aliases =
            fs::read_to_string(&paths.fish_aliases_path).expect("fish aliases should exist");
        assert!(fish_aliases.contains("function WakeUpBot"));
        assert!(fish_aliases.contains("function wakeupbot"));
    }

    #[test]
    fn generate_applies_prefix_and_suffix_to_command_names() {
        let temp = TestDir::new();
        let home_dir = temp.path.join("home");
        let haddock_home = home_dir.join(".haddock");
        let paths = runtime_paths(&home_dir, &haddock_home);
        let watch_dir = home_dir.join("dev").join("ios");

        fs::create_dir_all(&paths.bin_dir).expect("failed to create bin dir");
        fs::create_dir_all(watch_dir.join("Aucast")).expect("failed to create Aucast");
        fs::create_dir_all(paths.config_path.parent().expect("config parent"))
            .expect("haddock home");
        fs::write(
            &paths.config_path,
            "watch_dirs = [\"~/dev/ios\"]\nprefix = \"team-\"\nsuffix = \"-repo\"",
        )
        .expect("failed to write config");

        let output = run(&paths).expect("generation should succeed");

        assert!(output.contains("created `team-Aucast-repo`"));
        assert!(paths.bin_dir.join("team-Aucast-repo").exists());

        let aliases = fs::read_to_string(&paths.aliases_path).expect("aliases file should exist");
        assert!(aliases.contains("alias team-Aucast-repo=\"source '"));
        assert!(fs::read_to_string(&paths.fish_aliases_path)
            .expect("fish aliases should exist")
            .contains("function team-Aucast-repo"));
    }

    #[test]
    fn generate_applies_prefix_only_to_matching_watch_dir() {
        let temp = TestDir::new();
        let home_dir = temp.path.join("home");
        let haddock_home = home_dir.join(".haddock");
        let paths = runtime_paths(&home_dir, &haddock_home);
        let ios_watch_dir = home_dir.join("dev").join("ios");
        let web_watch_dir = home_dir.join("dev").join("web");

        fs::create_dir_all(&paths.bin_dir).expect("failed to create bin dir");
        fs::create_dir_all(ios_watch_dir.join("Aucast")).expect("failed to create Aucast");
        fs::create_dir_all(web_watch_dir.join("Portal")).expect("failed to create Portal");
        fs::create_dir_all(paths.config_path.parent().expect("config parent"))
            .expect("haddock home");
        fs::write(
            &paths.config_path,
            r#"[[watch]]
dir = "~/dev/ios"
prefix = "ios-"

[[watch]]
dir = "~/dev/web"
"#,
        )
        .expect("failed to write config");

        let output = run(&paths).expect("generation should succeed");

        assert!(output.contains("created `ios-Aucast`"));
        assert!(output.contains("created `Portal`"));
        assert!(paths.bin_dir.join("ios-Aucast").exists());
        assert!(paths.bin_dir.join("Portal").exists());

        let aliases = fs::read_to_string(&paths.aliases_path).expect("aliases file should exist");
        assert!(aliases.contains("alias ios-Aucast=\"source '"));
        assert!(aliases.contains("alias Portal=\"source '"));
        assert!(fs::read_to_string(&paths.nushell_aliases_path)
            .expect("nushell aliases should exist")
            .contains("def --env ios-Aucast []"));
    }
}
