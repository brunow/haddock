//! Implementation of `haddock setup`.
//!
//! The command interactively collects watched directories, writes a starter
//! config, updates common shell init files with managed blocks, and runs an
//! initial `generate` so the alias files exist immediately.

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use crate::commands::generate;
use crate::config::{expand_path, load_config, write_config};
use crate::runtime::RuntimePaths;

const SHELL_BLOCK_START: &str = "# haddock config";
const SHELL_BLOCK_END: &str = "# /haddock config";

pub(crate) fn run(paths: &RuntimePaths) -> Result<String, String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = stdout.lock();

    run_with_io(paths, &mut reader, &mut writer)
}

fn run_with_io<R, W>(paths: &RuntimePaths, reader: &mut R, writer: &mut W) -> Result<String, String>
where
    R: BufRead,
    W: Write,
{
    let config_status = existing_config_status(paths)?;

    if matches!(config_status, ConfigStatus::MissingOrEmpty) {
        writeln!(
            writer,
            "Enter directories to watch, one per line. Press return on an empty line when done."
        )
        .map_err(|error| format!("failed to write setup prompt: {error}"))?;
    }

    let wrote_config = match config_status {
        ConfigStatus::Present => false,
        ConfigStatus::MissingOrEmpty => {
            let watch_dirs = prompt_watch_dirs(paths, reader, writer)?;
            write_config(&paths.config_path, &paths.home_dir, &watch_dirs)?;
            true
        }
    };

    let auto_generate = prompt_yes_no(
        reader,
        writer,
        "Run `haddock generate` each time a shell opens?",
        false,
    )?;
    let add_short_alias = prompt_yes_no(
        reader,
        writer,
        "Add `ha` as a shell alias for `haddock`?",
        false,
    )?;

    ensure_runtime_dirs(paths)?;

    let shell_updates = update_shell_configs(paths, auto_generate, add_short_alias)?;
    let generate_output = generate::run(paths)?;

    let mut lines = vec!["Setup complete.".to_string()];
    if wrote_config {
        lines.push(format!("wrote `{}`", paths.config_path.display()));
    } else {
        lines.push(format!(
            "reused existing config `{}`",
            paths.config_path.display()
        ));
    }

    for path in shell_updates.created {
        lines.push(format!("created `{}`", path.display()));
    }

    for path in shell_updates.updated {
        lines.push(format!("updated `{}`", path.display()));
    }

    for (path, reason) in shell_updates.skipped {
        lines.push(format!("left `{}` unchanged: {reason}", path.display()));
    }

    if auto_generate {
        lines.push("enabled automatic `haddock generate` on shell startup".to_string());
    } else {
        lines.push("left automatic shell-start generation disabled".to_string());
    }

    if add_short_alias {
        lines.push("added `ha` as a shell alias for `haddock`".to_string());
    } else {
        lines.push("did not add a `ha` shell alias".to_string());
    }

    lines.push(String::new());
    lines.push(generate_output);

    Ok(lines.join("\n"))
}

fn prompt_watch_dirs<R, W>(
    paths: &RuntimePaths,
    reader: &mut R,
    writer: &mut W,
) -> Result<Vec<PathBuf>, String>
where
    R: BufRead,
    W: Write,
{
    let mut watch_dirs = Vec::new();

    loop {
        write!(writer, "Watch directory #{}: ", watch_dirs.len() + 1)
            .map_err(|error| format!("failed to write setup prompt: {error}"))?;
        writer
            .flush()
            .map_err(|error| format!("failed to flush setup prompt: {error}"))?;

        let input = read_line(reader)?;
        if input.is_empty() {
            if watch_dirs.is_empty() {
                writeln!(writer, "Add at least one directory.")
                    .map_err(|error| format!("failed to write setup prompt: {error}"))?;
                continue;
            }

            break;
        }

        let expanded = expand_path(&input, &paths.home_dir);
        if !expanded.exists() {
            writeln!(writer, "`{}` does not exist.", expanded.display())
                .map_err(|error| format!("failed to write setup prompt: {error}"))?;
            continue;
        }

        if !expanded.is_dir() {
            writeln!(writer, "`{}` is not a directory.", expanded.display())
                .map_err(|error| format!("failed to write setup prompt: {error}"))?;
            continue;
        }

        if watch_dirs.contains(&expanded) {
            writeln!(
                writer,
                "`{}` is already in the watch list.",
                expanded.display()
            )
            .map_err(|error| format!("failed to write setup prompt: {error}"))?;
            continue;
        }

        watch_dirs.push(expanded);
    }

    Ok(watch_dirs)
}

fn prompt_yes_no<R, W>(
    reader: &mut R,
    writer: &mut W,
    question: &str,
    default: bool,
) -> Result<bool, String>
where
    R: BufRead,
    W: Write,
{
    let suffix = if default { "[Y/n]" } else { "[y/N]" };

    loop {
        write!(writer, "{question} {suffix}: ")
            .map_err(|error| format!("failed to write setup prompt: {error}"))?;
        writer
            .flush()
            .map_err(|error| format!("failed to flush setup prompt: {error}"))?;

        let input = read_line(reader)?;
        if input.is_empty() {
            return Ok(default);
        }

        match input.to_ascii_lowercase().as_str() {
            "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => {
                writeln!(writer, "Please answer `y` or `n`.")
                    .map_err(|error| format!("failed to write setup prompt: {error}"))?;
            }
        }
    }
}

fn read_line<R: BufRead>(reader: &mut R) -> Result<String, String> {
    let mut input = String::new();
    let bytes_read = reader
        .read_line(&mut input)
        .map_err(|error| format!("failed to read setup input: {error}"))?;

    if bytes_read == 0 {
        return Err("setup aborted because standard input ended unexpectedly".to_string());
    }

    Ok(input.trim().to_string())
}

enum ConfigStatus {
    Present,
    MissingOrEmpty,
}

fn existing_config_status(paths: &RuntimePaths) -> Result<ConfigStatus, String> {
    if !paths.config_path.exists() {
        return Ok(ConfigStatus::MissingOrEmpty);
    }

    let existing = fs::read_to_string(&paths.config_path).map_err(|error| {
        format!(
            "failed to read existing config `{}`: {error}",
            paths.config_path.display()
        )
    })?;

    if existing.trim().is_empty() {
        return Ok(ConfigStatus::MissingOrEmpty);
    }

    load_config(&paths.config_path, &paths.home_dir).map(|_| ConfigStatus::Present)
}

fn ensure_runtime_dirs(paths: &RuntimePaths) -> Result<(), String> {
    fs::create_dir_all(&paths.bin_dir).map_err(|error| {
        format!(
            "failed to create bin directory `{}`: {error}",
            paths.bin_dir.display()
        )
    })?;

    for path in [
        &paths.aliases_path,
        &paths.fish_aliases_path,
        &paths.nushell_aliases_path,
    ] {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "failed to create runtime directory `{}`: {error}",
                    parent.display()
                )
            })?;
        }
    }

    Ok(())
}

#[derive(Default)]
struct ShellUpdateSummary {
    created: Vec<PathBuf>,
    updated: Vec<PathBuf>,
    skipped: Vec<(PathBuf, String)>,
}

fn update_shell_configs(
    paths: &RuntimePaths,
    auto_generate: bool,
    add_short_alias: bool,
) -> Result<ShellUpdateSummary, String> {
    let posix_block = posix_shell_config_block(auto_generate, add_short_alias);
    let fish_block = fish_shell_config_block(paths, auto_generate, add_short_alias);
    let nushell_block = nushell_shell_config_block(paths, auto_generate, add_short_alias);
    let mut summary = ShellUpdateSummary::default();

    for file_name in [".zshrc", ".bashrc"] {
        apply_shell_update(
            &paths.home_dir.join(file_name),
            &posix_block,
            None,
            true,
            &mut summary,
        )?;
    }

    apply_shell_update(
        &paths.home_dir.join(".zprofile"),
        &posix_block,
        Some(".zshrc"),
        false,
        &mut summary,
    )?;
    apply_shell_update(
        &paths.home_dir.join(".bash_profile"),
        &posix_block,
        Some(".bashrc"),
        false,
        &mut summary,
    )?;
    apply_shell_update(
        &paths.home_dir.join(".profile"),
        &posix_block,
        Some(".bashrc|.zshrc|.kshrc"),
        false,
        &mut summary,
    )?;
    apply_shell_update(
        &paths.home_dir.join(".kshrc"),
        &posix_block,
        None,
        false,
        &mut summary,
    )?;

    let fish_dir = paths.home_dir.join(".config").join("fish");
    if fish_dir.exists() {
        apply_shell_update(
            &fish_dir.join("config.fish"),
            &fish_block,
            None,
            true,
            &mut summary,
        )?;
    }

    let nushell_dir = paths.home_dir.join(".config").join("nushell");
    if nushell_dir.exists() {
        apply_shell_update(
            &nushell_dir.join("config.nu"),
            &nushell_block,
            None,
            true,
            &mut summary,
        )?;
    }

    Ok(summary)
}

fn apply_shell_update(
    path: &Path,
    block: &str,
    skip_when_loading: Option<&str>,
    create_if_missing: bool,
    summary: &mut ShellUpdateSummary,
) -> Result<(), String> {
    let exists = path.exists();
    if !exists && !create_if_missing {
        return Ok(());
    }

    let existing = if exists {
        fs::read_to_string(path)
            .map_err(|error| format!("failed to read shell config `{}`: {error}", path.display()))?
    } else {
        String::new()
    };

    if let Some(pattern) = skip_when_loading {
        if should_skip_shell_file(&existing, pattern) {
            summary.skipped.push((
                path.to_path_buf(),
                format!("it already loads {}", format_patterns(pattern)),
            ));
            return Ok(());
        }
    }

    let updated = upsert_managed_block(&existing, block)?;
    if exists && updated == existing {
        return Ok(());
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "failed to create shell config directory `{}`: {error}",
                parent.display()
            )
        })?;
    }

    fs::write(path, updated)
        .map_err(|error| format!("failed to write shell config `{}`: {error}", path.display()))?;

    if exists {
        summary.updated.push(path.to_path_buf());
    } else {
        summary.created.push(path.to_path_buf());
    }

    Ok(())
}

fn should_skip_shell_file(content: &str, pattern: &str) -> bool {
    pattern.split('|').any(|needle| content.contains(needle))
}

fn format_patterns(pattern: &str) -> String {
    pattern
        .split('|')
        .map(|value| format!("`{value}`"))
        .collect::<Vec<_>>()
        .join(" or ")
}

fn posix_shell_config_block(auto_generate: bool, add_short_alias: bool) -> String {
    let mut lines = vec![
        SHELL_BLOCK_START.to_string(),
        "export PATH=\"$HOME/.haddock/bin:$PATH\"".to_string(),
    ];

    if auto_generate {
        lines.push("haddock generate >/dev/null 2>&1".to_string());
    }

    lines.push("source \"$HOME/.haddock/aliases.sh\"".to_string());

    if add_short_alias {
        lines.push("alias ha=\"haddock\"".to_string());
    }

    lines.push(SHELL_BLOCK_END.to_string());
    lines.push(String::new());

    lines.join("\n")
}

fn fish_shell_config_block(
    paths: &RuntimePaths,
    auto_generate: bool,
    add_short_alias: bool,
) -> String {
    let bin_dir = double_quote_lossy(&paths.bin_dir.to_string_lossy());
    let aliases_path = double_quote_lossy(&paths.fish_aliases_path.to_string_lossy());
    let mut lines = vec![
        SHELL_BLOCK_START.to_string(),
        format!("if not contains {bin_dir} $PATH"),
        format!("    set -gx PATH {bin_dir} $PATH"),
        "end".to_string(),
    ];

    if auto_generate {
        lines.push("haddock generate >/dev/null 2>/dev/null".to_string());
    }

    lines.push(format!("source {aliases_path}"));

    if add_short_alias {
        lines.push("function ha".to_string());
        lines.push("    haddock $argv".to_string());
        lines.push("end".to_string());
    }

    lines.push(SHELL_BLOCK_END.to_string());
    lines.push(String::new());

    lines.join("\n")
}

fn nushell_shell_config_block(
    paths: &RuntimePaths,
    auto_generate: bool,
    add_short_alias: bool,
) -> String {
    let bin_dir = double_quote_lossy(&paths.bin_dir.to_string_lossy());
    let aliases_path = double_quote_lossy(&paths.nushell_aliases_path.to_string_lossy());
    let mut lines = vec![
        SHELL_BLOCK_START.to_string(),
        format!("$env.PATH = ($env.PATH | prepend {bin_dir} | uniq)"),
    ];

    if auto_generate {
        lines.push("^haddock generate | ignore".to_string());
    }

    lines.push(format!("source {aliases_path}"));

    if add_short_alias {
        lines.push("alias ha = haddock".to_string());
    }

    lines.push(SHELL_BLOCK_END.to_string());
    lines.push(String::new());

    lines.join("\n")
}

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

fn upsert_managed_block(existing: &str, block: &str) -> Result<String, String> {
    if let Some(start) = existing.find(SHELL_BLOCK_START) {
        let Some(relative_end) = existing[start..].find(SHELL_BLOCK_END) else {
            return Err(format!(
                "found `{SHELL_BLOCK_START}` in a shell config without a matching `{SHELL_BLOCK_END}`"
            ));
        };
        let end = start + relative_end + SHELL_BLOCK_END.len();
        let before = existing[..start].trim_end_matches('\n');
        let after = existing[end..].trim_start_matches('\n');

        let mut output = String::new();
        if !before.is_empty() {
            output.push_str(before);
            output.push_str("\n\n");
        }

        output.push_str(block.trim_end());

        if !after.is_empty() {
            output.push_str("\n\n");
            output.push_str(after);
        }

        output.push('\n');
        return Ok(output);
    }

    if existing.trim().is_empty() {
        return Ok(block.to_string());
    }

    let mut output = existing.trim_end_matches('\n').to_string();
    output.push_str("\n\n");
    output.push_str(block);
    Ok(output)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use crate::runtime::RuntimePaths;
    use crate::test_support::TestDir;

    use super::{
        fish_shell_config_block, nushell_shell_config_block, posix_shell_config_block, run_with_io,
        should_skip_shell_file, upsert_managed_block,
    };

    #[test]
    fn setup_writes_config_shell_files_and_generates_aliases() {
        let temp = TestDir::new();
        let home_dir = temp.path.join("home");
        let haddock_home = home_dir.join(".haddock");
        let watch_dir = home_dir.join("dev").join("ios");
        fs::create_dir_all(watch_dir.join("Aucast")).expect("failed to create project");
        fs::create_dir_all(&haddock_home).expect("failed to create haddock home");
        fs::create_dir_all(home_dir.join(".config").join("fish"))
            .expect("failed to create fish config dir");
        fs::create_dir_all(home_dir.join(".config").join("nushell"))
            .expect("failed to create nushell config dir");

        let paths = RuntimePaths {
            home_dir: home_dir.clone(),
            config_path: haddock_home.join("config.toml"),
            bin_dir: haddock_home.join("bin"),
            aliases_path: haddock_home.join("aliases.sh"),
            fish_aliases_path: haddock_home.join("aliases.fish"),
            nushell_aliases_path: haddock_home.join("aliases.nu"),
        };

        let input = "~/dev/ios\n\ny\ny\n";
        let mut reader = std::io::Cursor::new(input.as_bytes());
        let mut writer = Vec::new();

        let output = run_with_io(&paths, &mut reader, &mut writer).expect("setup should succeed");

        let config = fs::read_to_string(&paths.config_path).expect("config should exist");
        assert_eq!(config, "watch_dirs = [\n  \"~/dev/ios\",\n]\n");

        let zshrc = fs::read_to_string(home_dir.join(".zshrc")).expect("zshrc should exist");
        assert!(zshrc.contains("export PATH=\"$HOME/.haddock/bin:$PATH\""));
        assert!(zshrc.contains("haddock generate >/dev/null 2>&1"));
        assert!(zshrc.contains("source \"$HOME/.haddock/aliases.sh\""));
        assert!(zshrc.contains("alias ha=\"haddock\""));

        let fish_config = fs::read_to_string(home_dir.join(".config/fish/config.fish"))
            .expect("fish config should exist");
        assert!(fish_config.contains("set -gx PATH"));
        assert!(fish_config.contains("source "));
        assert!(fish_config.contains("aliases.fish"));
        assert!(fish_config.contains("function ha"));

        let nushell_config = fs::read_to_string(home_dir.join(".config/nushell/config.nu"))
            .expect("nushell config should exist");
        assert!(nushell_config.contains("$env.PATH = ($env.PATH | prepend "));
        assert!(nushell_config.contains("^haddock generate | ignore"));
        assert!(nushell_config.contains("source "));
        assert!(nushell_config.contains("aliases.nu"));
        assert!(nushell_config.contains("alias ha = haddock"));

        let fish_aliases =
            fs::read_to_string(&paths.fish_aliases_path).expect("fish aliases should exist");
        assert!(fish_aliases.contains("function Aucast"));
        assert!(fish_aliases.contains("cd "));

        let nushell_aliases =
            fs::read_to_string(&paths.nushell_aliases_path).expect("nushell aliases should exist");
        assert!(nushell_aliases.contains("def --env Aucast []"));
        assert!(nushell_aliases.contains("cd "));

        assert!(output.contains("Setup complete."));
        assert!(output.contains("enabled automatic `haddock generate` on shell startup"));
        assert!(output.contains("added `ha` as a shell alias for `haddock`"));
        assert!(output.contains("Generated 1 launcher(s)"));
    }

    #[test]
    fn setup_reuses_existing_config_without_prompting_for_watch_dirs() {
        let temp = TestDir::new();
        let home_dir = temp.path.join("home");
        let haddock_home = home_dir.join(".haddock");
        let watch_dir = home_dir.join("dev").join("ios");
        fs::create_dir_all(watch_dir.join("Aucast")).expect("failed to create project");
        fs::create_dir_all(&haddock_home).expect("failed to create haddock home");
        fs::write(
            haddock_home.join("config.toml"),
            "watch_dirs = [\"~/dev/ios\"]\n",
        )
        .expect("failed to write config");

        let paths = RuntimePaths {
            home_dir: home_dir.clone(),
            config_path: haddock_home.join("config.toml"),
            bin_dir: haddock_home.join("bin"),
            aliases_path: haddock_home.join("aliases.sh"),
            fish_aliases_path: haddock_home.join("aliases.fish"),
            nushell_aliases_path: haddock_home.join("aliases.nu"),
        };

        let mut reader = std::io::Cursor::new(b"n\nn\n".as_slice());
        let mut writer = Vec::new();

        let output = run_with_io(&paths, &mut reader, &mut writer).expect("setup should succeed");

        let prompt_output = String::from_utf8(writer).expect("prompt output should be valid utf8");
        assert!(!prompt_output.contains("Enter directories to watch"));

        let config = fs::read_to_string(&paths.config_path).expect("config should exist");
        assert_eq!(config, "watch_dirs = [\"~/dev/ios\"]\n");

        assert!(output.contains("reused existing config"));
        assert!(output.contains("Generated 1 launcher(s)"));
    }

    #[test]
    fn upsert_managed_block_replaces_existing_block_and_preserves_other_content() {
        let existing = r#"export FOO=1

# haddock config
old content
# /haddock config

export BAR=1
"#;

        let updated = upsert_managed_block(existing, &posix_shell_config_block(false, true))
            .expect("managed block should update");

        assert!(updated.contains("export FOO=1"));
        assert!(updated.contains("export BAR=1"));
        assert!(updated.contains("alias ha=\"haddock\""));
        assert!(!updated.contains("old content"));
    }

    #[test]
    fn should_skip_shell_file_detects_existing_loader_patterns() {
        assert!(should_skip_shell_file(
            "if [ -f ~/.bashrc ]; then . ~/.bashrc; fi",
            ".bashrc"
        ));
        assert!(should_skip_shell_file("source ~/.zshrc", ".bashrc|.zshrc"));
        assert!(!should_skip_shell_file(
            "export PATH=\"$HOME/bin:$PATH\"",
            ".bashrc"
        ));
    }

    #[test]
    fn fish_shell_config_uses_native_syntax() {
        let home_dir = PathBuf::from("/tmp/example-home");
        let paths = RuntimePaths {
            home_dir: home_dir.clone(),
            config_path: home_dir.join(".haddock/config.toml"),
            bin_dir: home_dir.join(".haddock/bin"),
            aliases_path: home_dir.join(".haddock/aliases.sh"),
            fish_aliases_path: home_dir.join(".haddock/aliases.fish"),
            nushell_aliases_path: home_dir.join(".haddock/aliases.nu"),
        };

        let block = fish_shell_config_block(&paths, true, true);
        assert!(block.contains("if not contains "));
        assert!(block.contains("source "));
        assert!(block.contains("aliases.fish"));
        assert!(block.contains("function ha"));
    }

    #[test]
    fn nushell_shell_config_uses_native_syntax() {
        let home_dir = PathBuf::from("/tmp/example-home");
        let paths = RuntimePaths {
            home_dir: home_dir.clone(),
            config_path: home_dir.join(".haddock/config.toml"),
            bin_dir: home_dir.join(".haddock/bin"),
            aliases_path: home_dir.join(".haddock/aliases.sh"),
            fish_aliases_path: home_dir.join(".haddock/aliases.fish"),
            nushell_aliases_path: home_dir.join(".haddock/aliases.nu"),
        };

        let block = nushell_shell_config_block(&paths, true, true);
        assert!(block.contains("$env.PATH = ($env.PATH | prepend "));
        assert!(block.contains("^haddock generate | ignore"));
        assert!(block.contains("aliases.nu"));
        assert!(block.contains("alias ha = haddock"));
    }
}
