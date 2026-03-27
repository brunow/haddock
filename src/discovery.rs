//! Project discovery from configured watch directories.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use crate::config::Config;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Project {
    /// Alias name exposed to the shell.
    pub(crate) command_name: String,
    /// Launcher filename written under `~/.haddock/bin`.
    pub(crate) launcher_name: String,
    /// Directory the launcher will change into when sourced.
    pub(crate) target_dir: PathBuf,
}

#[derive(Debug, Default)]
pub(crate) struct Discovery {
    /// Projects that can be generated without ambiguity.
    pub(crate) projects: Vec<Project>,
    /// Alias names that mapped to multiple directories and were skipped.
    pub(crate) collisions: Vec<Collision>,
    /// Non-fatal issues encountered while scanning watch directories.
    pub(crate) warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Collision {
    /// Alias name that could not be assigned uniquely.
    pub(crate) command_name: String,
    /// All directories that produced the same alias.
    pub(crate) paths: Vec<PathBuf>,
}

/// Scans all configured watch directories and returns the projects that should
/// produce launchers.
pub(crate) fn discover_projects(config: &Config) -> Result<Discovery, String> {
    let mut discovery = Discovery::default();
    let mut unique_projects: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut projects_by_launcher_key: BTreeMap<String, Vec<Project>> = BTreeMap::new();
    let mut collisions: BTreeMap<String, BTreeSet<PathBuf>> = BTreeMap::new();

    for watch_dir in &config.watch_dirs {
        if !watch_dir.path.exists() {
            discovery.warnings.push(format!(
                "watch directory `{}` does not exist",
                watch_dir.path.display()
            ));
            continue;
        }

        if !watch_dir.path.is_dir() {
            discovery.warnings.push(format!(
                "watch directory `{}` is not a directory",
                watch_dir.path.display()
            ));
            continue;
        }

        let entries = fs::read_dir(&watch_dir.path).map_err(|error| {
            format!(
                "failed to read watch directory `{}`: {error}",
                watch_dir.path.display()
            )
        })?;

        for entry in entries {
            let entry = entry.map_err(|error| {
                format!(
                    "failed to read an entry in `{}`: {error}",
                    watch_dir.path.display()
                )
            })?;

            let raw_name = entry.file_name();
            let raw_name = raw_name.to_string_lossy();

            if raw_name.starts_with('.') {
                continue;
            }

            let target_dir = entry.path();
            let metadata = fs::metadata(&target_dir).map_err(|error| {
                format!("failed to inspect `{}`: {error}", target_dir.display())
            })?;

            if !metadata.is_dir() {
                continue;
            }

            let command_name = sanitize_command_name(&format!(
                "{}{}{}",
                watch_dir.prefix, raw_name, watch_dir.suffix
            ));
            if command_name.is_empty() {
                discovery.warnings.push(format!(
                    "skipping `{}` because it does not produce a usable command name",
                    target_dir.display()
                ));
                continue;
            }

            if let Some(existing) = unique_projects.remove(&command_name) {
                if existing != target_dir {
                    let collision = collisions.entry(command_name).or_default();
                    collision.insert(existing);
                    collision.insert(target_dir);
                }
                continue;
            }

            if let Some(collision) = collisions.get_mut(&command_name) {
                collision.insert(target_dir);
                continue;
            }

            unique_projects.insert(command_name, target_dir);
        }
    }

    for (command_name, target_dir) in unique_projects {
        projects_by_launcher_key
            .entry(command_name.to_lowercase())
            .or_default()
            .push(Project {
                launcher_name: command_name.clone(),
                command_name,
                target_dir,
            });
    }

    for projects in projects_by_launcher_key.values_mut() {
        if projects.len() == 1 {
            continue;
        }

        // Case-insensitive filesystems cannot safely store both launcher files
        // under their original names, so disambiguate the on-disk filenames
        // while preserving the user-facing alias names.
        for project in projects {
            project.launcher_name = format!(
                "{}--{}",
                project.command_name,
                encode_command_name(&project.command_name)
            );
        }
    }

    discovery.projects = projects_by_launcher_key.into_values().flatten().collect();

    discovery.collisions = collisions
        .into_iter()
        .map(|(command_name, paths)| Collision {
            command_name,
            paths: paths.into_iter().collect(),
        })
        .collect();

    Ok(discovery)
}

/// Converts a directory name into a shell-friendly command name.
fn sanitize_command_name(raw_name: &str) -> String {
    let mut output = String::new();
    let mut last_was_separator = false;

    for character in raw_name.chars() {
        let normalized = if character.is_ascii_alphanumeric() || matches!(character, '_' | '-') {
            Some(character)
        } else if character.is_whitespace() || matches!(character, '.' | '+' | '@') {
            Some('-')
        } else {
            None
        };

        let Some(character) = normalized else {
            last_was_separator = false;
            continue;
        };

        if character == '-' {
            if output.is_empty() || last_was_separator {
                continue;
            }
            last_was_separator = true;
        } else {
            last_was_separator = false;
        }

        output.push(character);
    }

    output.trim_matches('-').to_string()
}

/// Encodes a command name into a stable hex suffix for launcher disambiguation.
fn encode_command_name(command_name: &str) -> String {
    let mut encoded = String::with_capacity(command_name.len() * 2);

    for byte in command_name.bytes() {
        encoded.push_str(&format!("{byte:02x}"));
    }

    encoded
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::config::{Config, WatchDirConfig};
    use crate::test_support::TestDir;

    use super::discover_projects;

    #[test]
    fn discover_projects_detects_collisions_and_skips_hidden_dirs() {
        let temp = TestDir::new();
        let watch_a = temp.path.join("ios");
        let watch_b = temp.path.join("web");
        fs::create_dir_all(watch_a.join("Aucast")).expect("failed to create Aucast");
        fs::create_dir_all(watch_a.join(".hidden")).expect("failed to create hidden dir");
        fs::create_dir_all(watch_b.join("Aucast")).expect("failed to create colliding dir");
        fs::create_dir_all(watch_b.join("Thum")).expect("failed to create Thum");

        let discovery = discover_projects(&Config {
            watch_dirs: vec![
                WatchDirConfig {
                    path: watch_a,
                    prefix: String::new(),
                    suffix: String::new(),
                },
                WatchDirConfig {
                    path: watch_b,
                    prefix: String::new(),
                    suffix: String::new(),
                },
            ],
        })
        .expect("discovery should succeed");

        assert_eq!(
            discovery
                .projects
                .iter()
                .map(|project| project.command_name.as_str())
                .collect::<Vec<_>>(),
            vec!["Thum"]
        );
        assert_eq!(discovery.collisions.len(), 1);
        assert_eq!(discovery.collisions[0].command_name, "Aucast");
    }

    #[test]
    fn discover_projects_assigns_distinct_launcher_names_for_case_only_differences() {
        let temp = TestDir::new();
        let watch_a = temp.path.join("ios");
        let watch_b = temp.path.join("rails");
        fs::create_dir_all(watch_a.join("WakeUpBot")).expect("failed to create WakeUpBot");
        fs::create_dir_all(watch_b.join("wakeupbot")).expect("failed to create wakeupbot");

        let discovery = discover_projects(&Config {
            watch_dirs: vec![
                WatchDirConfig {
                    path: watch_a.clone(),
                    prefix: String::new(),
                    suffix: String::new(),
                },
                WatchDirConfig {
                    path: watch_b.clone(),
                    prefix: String::new(),
                    suffix: String::new(),
                },
            ],
        })
        .expect("discovery should succeed");

        assert!(discovery.collisions.is_empty());
        assert_eq!(
            discovery
                .projects
                .iter()
                .map(|project| {
                    (
                        project.command_name.as_str(),
                        project.launcher_name.as_str(),
                        project.target_dir.clone(),
                    )
                })
                .collect::<Vec<_>>(),
            vec![
                (
                    "WakeUpBot",
                    "WakeUpBot--57616b655570426f74",
                    watch_a.join("WakeUpBot"),
                ),
                (
                    "wakeupbot",
                    "wakeupbot--77616b657570626f74",
                    watch_b.join("wakeupbot"),
                ),
            ]
        );
    }
}
