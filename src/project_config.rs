//! Project-local `.haddock.toml` parsing for `haddock project`.
//!
//! The format is intentionally small: each top-level section can define either
//! a `commands = ["..."]` array, an `sh = """..."""` string, or both.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectConfig {
    pub(crate) sections: BTreeMap<String, ProjectSection>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ProjectSection {
    pub(crate) commands: Vec<String>,
}

impl ProjectConfig {
    pub(crate) fn section(&self, name: &str) -> Result<&ProjectSection, String> {
        self.sections
            .get(name)
            .ok_or_else(|| format!("`.haddock.toml` does not define a `{name}` section"))
    }
}

pub(crate) fn load_project_config(config_path: &Path) -> Result<ProjectConfig, String> {
    let content = fs::read_to_string(config_path).map_err(|error| {
        format!(
            "failed to read project config `{}`: {error}",
            config_path.display()
        )
    })?;

    parse_project_config(&content).map_err(|error| {
        format!(
            "failed to parse project config `{}`: {error}",
            config_path.display()
        )
    })
}

pub(crate) fn find_project_config(start_dir: &Path) -> Result<PathBuf, String> {
    let mut current = start_dir;

    loop {
        let candidate = current.join(".haddock.toml");
        if candidate.is_file() {
            return Ok(candidate);
        }

        let Some(parent) = current.parent() else {
            break;
        };

        current = parent;
    }

    Err(format!(
        "could not find `.haddock.toml` starting from `{}`",
        start_dir.display()
    ))
}

fn parse_project_config(content: &str) -> Result<ProjectConfig, String> {
    let lines: Vec<&str> = content.lines().collect();
    let mut index = 0;
    let mut current_section: Option<String> = None;
    let mut sections: BTreeMap<String, ProjectSection> = BTreeMap::new();

    while index < lines.len() {
        let raw_line = lines[index];
        let line = strip_comments(raw_line).trim().to_string();

        if line.is_empty() {
            index += 1;
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') && !line.starts_with("[[") {
            current_section = Some(line[1..line.len() - 1].trim().to_string());
            index += 1;
            continue;
        }

        let Some(section_name) = current_section.as_deref() else {
            index += 1;
            continue;
        };

        let Some((raw_key, raw_value)) = line.split_once('=') else {
            index += 1;
            continue;
        };

        let key = raw_key.trim();
        let value = raw_value.trim();
        let section = sections.entry(section_name.to_string()).or_default();

        match key {
            "commands" => {
                let array = collect_array_value(value, &lines, &mut index)?;
                section.commands.extend(parse_string_array(&array)?);
            }
            "sh" | "script" => {
                let script = parse_script_value(value, &lines, &mut index)?;
                section
                    .commands
                    .extend(split_script_commands(&script).into_iter());
            }
            _ => {}
        }

        index += 1;
    }

    if sections.is_empty() {
        return Err("no usable sections found".to_string());
    }

    if let Some((name, _)) = sections
        .iter()
        .find(|(_, section)| section.commands.is_empty())
    {
        return Err(format!(
            "section `{name}` must define `commands` or `sh` with at least one command"
        ));
    }

    Ok(ProjectConfig { sections })
}

fn collect_array_value(
    initial_value: &str,
    lines: &[&str],
    index: &mut usize,
) -> Result<String, String> {
    let mut value = initial_value.to_string();

    while !value.contains(']') {
        *index += 1;
        let Some(next_line) = lines.get(*index) else {
            return Err("unterminated `commands` array".to_string());
        };

        let next = strip_comments(next_line).trim().to_string();
        if next.is_empty() {
            continue;
        }

        value.push(' ');
        value.push_str(&next);
    }

    Ok(value)
}

fn parse_script_value(
    initial_value: &str,
    lines: &[&str],
    index: &mut usize,
) -> Result<String, String> {
    if let Some(delimiter) = initial_value
        .strip_prefix("\"\"\"")
        .map(|_| "\"\"\"")
        .or_else(|| initial_value.strip_prefix("'''").map(|_| "'''"))
    {
        let mut script = String::new();
        let mut remaining = &initial_value[delimiter.len()..];

        loop {
            if let Some(end_index) = remaining.find(delimiter) {
                script.push_str(&remaining[..end_index]);
                return Ok(script);
            }

            script.push_str(remaining);
            script.push('\n');

            *index += 1;
            let Some(next_line) = lines.get(*index) else {
                return Err(format!("unterminated multiline string for `{delimiter}`"));
            };

            remaining = next_line;
        }
    }

    parse_string_literal(initial_value)
}

fn split_script_commands(script: &str) -> Vec<String> {
    script
        .lines()
        .map(str::trim)
        .filter(|line| !line.trim().is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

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

fn parse_string_literal(value: &str) -> Result<String, String> {
    let parsed = parse_string_literal_prefix(value)?;

    if parsed.consumed != value.len() {
        return Err(format!("unexpected content after string literal `{value}`"));
    }

    Ok(parsed.value)
}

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

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::test_support::TestDir;

    use super::{find_project_config, load_project_config, ProjectConfig, ProjectSection};

    #[test]
    fn load_project_config_reads_command_arrays_and_scripts() {
        let temp = TestDir::new();
        let config_path = temp.path.join(".haddock.toml");
        fs::write(
            &config_path,
            r#"
            [global]
            commands = [
              "export APP_ENV=dev",
              ". .venv/bin/activate",
            ]

            [api]
            sh = """
            cd api
            export SERVICE=api
            """
            "#,
        )
        .expect("failed to write config");

        let config = load_project_config(&config_path).expect("config should parse");

        assert_eq!(
            config,
            ProjectConfig {
                sections: [
                    (
                        "api".to_string(),
                        ProjectSection {
                            commands: vec!["cd api".to_string(), "export SERVICE=api".to_string()],
                        },
                    ),
                    (
                        "global".to_string(),
                        ProjectSection {
                            commands: vec![
                                "export APP_ENV=dev".to_string(),
                                ". .venv/bin/activate".to_string(),
                            ],
                        },
                    ),
                ]
                .into_iter()
                .collect(),
            }
        );
    }

    #[test]
    fn find_project_config_walks_upward() {
        let temp = TestDir::new();
        let project_root = temp.path.join("workspace").join("repo");
        let nested = project_root.join("api").join("src");
        fs::create_dir_all(&nested).expect("failed to create nested dirs");
        fs::write(
            project_root.join(".haddock.toml"),
            "[global]\ncommands = [\"pwd\"]\n",
        )
        .expect("failed to write config");

        let config_path = find_project_config(&nested).expect("config should be discovered");
        assert_eq!(config_path, project_root.join(".haddock.toml"));
    }

    #[test]
    fn load_project_config_rejects_empty_sections() {
        let temp = TestDir::new();
        let config_path = temp.path.join(".haddock.toml");
        fs::write(&config_path, "[global]\nname = \"example\"\n").expect("failed to write config");

        let error = load_project_config(&config_path).expect_err("config should fail");
        assert!(error.contains("section `global` must define `commands` or `sh`"));
    }
}
