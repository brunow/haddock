//! Configuration parsing for `~/.haddock/config.toml`.
//!
//! The parser accepts the current table-based format and a legacy format where
//! each quoted line represents one watched directory.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Config {
    /// Normalized watched directories after path expansion and de-duplication.
    pub(crate) watch_dirs: Vec<WatchDirConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct WatchDirConfig {
    /// Absolute directory to scan for immediate child projects.
    pub(crate) path: PathBuf,
    /// Prefix applied to generated command names from this watch directory.
    pub(crate) prefix: String,
    /// Suffix applied to generated command names from this watch directory.
    pub(crate) suffix: String,
}

#[derive(Debug, Default)]
struct RawConfig {
    watch_dirs: Vec<String>,
    watch_entries: Vec<RawWatchDirConfig>,
    prefix: Option<String>,
    suffix: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct RawWatchDirConfig {
    dir: Option<String>,
    prefix: Option<String>,
    suffix: Option<String>,
}

pub(crate) fn load_config(config_path: &Path, home_dir: &Path) -> Result<Config, String> {
    let content = fs::read_to_string(config_path).map_err(|error| {
        format!(
            "failed to read config `{}`: {error}\nexpected a file like:\n  watch_dirs = [\"~/dev/ios\", \"~/dev/web\"]",
            config_path.display()
        )
    })?;

    let raw_config = parse_config(&content).or_else(|_| parse_legacy_config(&content))?;

    if raw_config.watch_dirs.is_empty() && raw_config.watch_entries.is_empty() {
        return Err(format!(
            "config `{}` does not define any watch directories",
            config_path.display()
        ));
    }

    let global_prefix = raw_config.prefix.unwrap_or_default();
    let global_suffix = raw_config.suffix.unwrap_or_default();
    let mut deduped = BTreeSet::new();

    for watch_dir in raw_config.watch_dirs {
        deduped.insert(WatchDirConfig {
            path: expand_path(&watch_dir, home_dir),
            prefix: global_prefix.clone(),
            suffix: global_suffix.clone(),
        });
    }

    for watch_entry in raw_config.watch_entries {
        let Some(dir) = watch_entry.dir else {
            return Err("each [[watch]] entry must define `dir`".to_string());
        };

        deduped.insert(WatchDirConfig {
            path: expand_path(&dir, home_dir),
            prefix: watch_entry.prefix.unwrap_or_else(|| global_prefix.clone()),
            suffix: watch_entry.suffix.unwrap_or_else(|| global_suffix.clone()),
        });
    }

    Ok(Config {
        watch_dirs: deduped.into_iter().collect(),
    })
}

/// Writes a minimal configuration file containing the watched directories.
pub(crate) fn write_config(
    config_path: &Path,
    home_dir: &Path,
    watch_dirs: &[PathBuf],
) -> Result<(), String> {
    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "failed to create config directory `{}`: {error}",
                parent.display()
            )
        })?;
    }

    fs::write(config_path, render_config(home_dir, watch_dirs)).map_err(|error| {
        format!(
            "failed to write config `{}`: {error}",
            config_path.display()
        )
    })
}

/// Renders the canonical `config.toml` content for the given watch list.
pub(crate) fn render_config(home_dir: &Path, watch_dirs: &[PathBuf]) -> String {
    let mut lines = vec!["watch_dirs = [".to_string()];

    for watch_dir in watch_dirs {
        lines.push(format!(
            "  {},",
            toml_string_literal(&display_path_for_config(watch_dir, home_dir))
        ));
    }

    lines.push("]".to_string());
    lines.push(String::new());

    lines.join("\n")
}

/// Parses the current `config.toml` layout.
///
/// Only the root table, `[generate]`, and repeated `[[watch]]` entries are
/// relevant. Unknown sections are ignored so the file can grow without
/// breaking older binaries.
fn parse_config(content: &str) -> Result<RawConfig, String> {
    let mut config = RawConfig::default();
    let mut current_section = String::new();
    let mut current_watch: Option<RawWatchDirConfig> = None;
    let mut lines = content.lines().enumerate().peekable();

    while let Some((line_number, raw_line)) = lines.next() {
        let line = strip_comments(raw_line).trim().to_string();
        if line.is_empty() {
            continue;
        }

        if line == "[[watch]]" {
            if let Some(watch) = current_watch.take() {
                config.watch_entries.push(watch);
            }
            current_section = "watch".to_string();
            current_watch = Some(RawWatchDirConfig::default());
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            if let Some(watch) = current_watch.take() {
                config.watch_entries.push(watch);
            }
            current_section = line[1..line.len() - 1].trim().to_string();
            continue;
        }

        let Some((raw_key, raw_value)) = line.split_once('=') else {
            continue;
        };

        let key = raw_key.trim();
        let mut value = raw_value.trim().to_string();

        if current_section == "watch" {
            let Some(watch) = current_watch.as_mut() else {
                continue;
            };

            if matches!(key, "dir" | "watch_dir" | "path") {
                watch.dir = Some(parse_string_literal(&value)?);
                continue;
            }

            if key == "prefix" {
                watch.prefix = Some(parse_string_literal(&value)?);
                continue;
            }

            if key == "suffix" {
                watch.suffix = Some(parse_string_literal(&value)?);
            }
            continue;
        }

        if !matches!(current_section.as_str(), "" | "generate") {
            continue;
        }

        if matches!(key, "watch_dirs" | "watched_dirs" | "dirs") {
            while !value.contains(']') {
                let Some((_, continuation_line)) = lines.next() else {
                    return Err(format!(
                        "unterminated array for `{key}` near line {}",
                        line_number + 1
                    ));
                };

                let continuation_line = strip_comments(continuation_line);
                let continuation = continuation_line.trim();
                if continuation.is_empty() {
                    continue;
                }

                value.push(' ');
                value.push_str(continuation);
            }

            config.watch_dirs.extend(parse_string_array(&value)?);
            continue;
        }

        if key == "prefix" {
            config.prefix = Some(parse_string_literal(&value)?);
            continue;
        }

        if key == "suffix" {
            config.suffix = Some(parse_string_literal(&value)?);
        }
    }

    if let Some(watch) = current_watch.take() {
        config.watch_entries.push(watch);
    }

    if config.watch_dirs.is_empty() && config.watch_entries.is_empty() {
        return Err("no watch_dirs key found".to_string());
    }

    Ok(config)
}

/// Parses the pre-TOML configuration format where each quoted line is a path.
fn parse_legacy_config(content: &str) -> Result<RawConfig, String> {
    let mut config = RawConfig::default();

    for raw_line in content.lines() {
        let mut line = strip_comments(raw_line).trim().to_string();
        if line.is_empty() {
            continue;
        }

        if line.ends_with(',') {
            line.pop();
            line = line.trim().to_string();
        }

        if line.starts_with('"') || line.starts_with('\'') {
            config.watch_dirs.push(parse_string_literal(&line)?);
        }
    }

    if config.watch_dirs.is_empty() {
        return Err("no watch directories found".to_string());
    }

    Ok(config)
}

/// Removes `#` comments while preserving characters that appear inside quotes.
fn strip_comments(line: &str) -> String {
    let mut result = String::new();
    let mut in_string: Option<char> = None;
    let mut escaped = false;

    for character in line.chars() {
        match in_string {
            Some(quote) => {
                result.push(character);

                if quote == '"' && !escaped && character == '\\' {
                    escaped = true;
                    continue;
                }

                if character == quote && !(quote == '"' && escaped) {
                    in_string = None;
                }

                escaped = false;
            }
            None => {
                if character == '#' {
                    break;
                }

                if matches!(character, '"' | '\'') {
                    in_string = Some(character);
                }

                result.push(character);
            }
        }
    }

    result
}

/// Parses a TOML-like array containing only quoted strings.
fn parse_string_array(value: &str) -> Result<Vec<String>, String> {
    let trimmed = value.trim();
    if !(trimmed.starts_with('[') && trimmed.ends_with(']')) {
        return Err(format!("expected an array of strings, got `{trimmed}`"));
    }

    let mut values = Vec::new();
    let inner = &trimmed[1..trimmed.len() - 1];
    let bytes = inner.as_bytes();
    let mut index = 0;

    while index < bytes.len() {
        while index < bytes.len() && matches!(bytes[index], b' ' | b'\n' | b'\r' | b'\t' | b',') {
            index += 1;
        }

        if index >= bytes.len() {
            break;
        }

        let literal = &inner[index..];
        let parsed = parse_string_literal_prefix(literal)?;
        values.push(parsed.value);
        index += parsed.consumed;

        while index < bytes.len() && matches!(bytes[index], b' ' | b'\n' | b'\r' | b'\t') {
            index += 1;
        }

        if index < bytes.len() && bytes[index] == b',' {
            index += 1;
        }
    }

    Ok(values)
}

struct ParsedLiteral {
    value: String,
    consumed: usize,
}

/// Parses a full quoted string and rejects trailing content.
fn parse_string_literal(value: &str) -> Result<String, String> {
    let parsed = parse_string_literal_prefix(value)?;

    if parsed.consumed != value.len() {
        return Err(format!("unexpected content after string literal `{value}`"));
    }

    Ok(parsed.value)
}

/// Parses a quoted string from the beginning of `value` and reports how much of
/// the input was consumed.
fn parse_string_literal_prefix(value: &str) -> Result<ParsedLiteral, String> {
    let mut chars = value.char_indices();
    let Some((_, quote)) = chars.next() else {
        return Err("expected a quoted string".to_string());
    };

    if !matches!(quote, '"' | '\'') {
        return Err(format!("expected a quoted string, got `{value}`"));
    }

    let mut parsed = String::new();
    let mut escaped = false;

    for (index, character) in chars {
        if quote == '"' && escaped {
            let unescaped = match character {
                '\\' => '\\',
                '"' => '"',
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                other => other,
            };

            parsed.push(unescaped);
            escaped = false;
            continue;
        }

        if quote == '"' && character == '\\' {
            escaped = true;
            continue;
        }

        if character == quote {
            return Ok(ParsedLiteral {
                value: parsed,
                consumed: index + character.len_utf8(),
            });
        }

        parsed.push(character);
    }

    Err(format!("unterminated string literal `{value}`"))
}

/// Expands `~` and relative paths against the resolved home directory.
pub(crate) fn expand_path(value: &str, home_dir: &Path) -> PathBuf {
    let trimmed = value.trim();

    if trimmed == "~" {
        return home_dir.to_path_buf();
    }

    if let Some(stripped) = trimmed.strip_prefix("~/") {
        return home_dir.join(stripped);
    }

    let path = PathBuf::from(trimmed);
    if path.is_absolute() {
        path
    } else {
        home_dir.join(path)
    }
}

fn display_path_for_config(path: &Path, home_dir: &Path) -> String {
    if path == home_dir {
        return "~".to_string();
    }

    if let Ok(stripped) = path.strip_prefix(home_dir) {
        if stripped.as_os_str().is_empty() {
            return "~".to_string();
        }

        return format!("~/{}", stripped.display());
    }

    path.display().to_string()
}

fn toml_string_literal(value: &str) -> String {
    let mut escaped = String::from("\"");

    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other => escaped.push(other),
        }
    }

    escaped.push('"');
    escaped
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use crate::test_support::TestDir;

    use super::{
        load_config, parse_config, parse_legacy_config, render_config, write_config, WatchDirConfig,
    };

    #[test]
    fn parse_config_reads_generate_section_arrays() {
        let raw = parse_config(
            r#"
            [generate]
            watch_dirs = [
              "~/dev/ios",
              "dev/web",
            ]
            prefix = "work-"
            suffix = "-dev"
            [[watch]]
            dir = "~/dev/rails"
            prefix = "rails-"
            "#,
        )
        .expect("config should parse");

        assert_eq!(
            raw.watch_dirs,
            vec!["~/dev/ios".to_string(), "dev/web".to_string()]
        );
        assert_eq!(raw.prefix.as_deref(), Some("work-"));
        assert_eq!(raw.suffix.as_deref(), Some("-dev"));
        assert_eq!(raw.watch_entries.len(), 1);
        assert_eq!(raw.watch_entries[0].dir.as_deref(), Some("~/dev/rails"));
        assert_eq!(raw.watch_entries[0].prefix.as_deref(), Some("rails-"));
    }

    #[test]
    fn parse_legacy_config_reads_quoted_lines() {
        let raw = parse_legacy_config(
            r#"
            "~/dev/ios"
            "~/dev/web"
            "#,
        )
        .expect("legacy config should parse");

        assert_eq!(
            raw.watch_dirs,
            vec!["~/dev/ios".to_string(), "~/dev/web".to_string()]
        );
    }

    #[test]
    fn load_config_expands_relative_paths_from_home() {
        let temp = TestDir::new();
        let home_dir = temp.path.join("home");
        fs::create_dir_all(&home_dir).expect("failed to create home dir");
        let config_path = temp.path.join("config.toml");
        fs::write(&config_path, "watch_dirs = [\"dev/ios\"]").expect("failed to write config");

        let config = load_config(&config_path, &home_dir).expect("config should load");

        assert_eq!(
            config.watch_dirs,
            vec![WatchDirConfig {
                path: home_dir.join("dev/ios"),
                prefix: String::new(),
                suffix: String::new(),
            }]
        );
    }

    #[test]
    fn render_config_uses_home_relative_paths() {
        let home_dir = PathBuf::from("/tmp/example-home");
        let rendered = render_config(
            &home_dir,
            &[
                home_dir.join("dev/ios"),
                PathBuf::from("/opt/shared/projects"),
            ],
        );

        assert_eq!(
            rendered,
            "watch_dirs = [\n  \"~/dev/ios\",\n  \"/opt/shared/projects\",\n]\n"
        );
    }

    #[test]
    fn write_config_persists_rendered_content() {
        let temp = TestDir::new();
        let home_dir = temp.path.join("home");
        fs::create_dir_all(&home_dir).expect("failed to create home dir");
        let config_path = temp.path.join("nested").join("config.toml");

        write_config(&config_path, &home_dir, &[home_dir.join("dev/ios")])
            .expect("config should be written");

        let content = fs::read_to_string(config_path).expect("config should exist");
        assert_eq!(content, "watch_dirs = [\n  \"~/dev/ios\",\n]\n");
    }
}
