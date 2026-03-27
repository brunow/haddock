//! User-facing reporting for the `generate` command.

use std::path::PathBuf;

use crate::discovery::{Collision, Project};

#[derive(Debug, Default)]
pub(crate) struct GenerateSummary {
    /// Directory where launcher scripts were written.
    pub(crate) bin_dir: PathBuf,
    /// Alias file the user should source from their shell config.
    pub(crate) aliases_path: PathBuf,
    /// Launchers created during this run.
    pub(crate) created: Vec<Project>,
    /// Launchers whose content changed during this run.
    pub(crate) updated: Vec<Project>,
    /// Launchers that were already up to date.
    pub(crate) unchanged: Vec<Project>,
    /// Managed launchers removed because their projects disappeared.
    pub(crate) removed: Vec<String>,
    /// Non-fatal issues encountered during generation.
    pub(crate) warnings: Vec<String>,
    /// Alias-name collisions detected during discovery.
    pub(crate) collisions: Vec<Collision>,
}

/// Formats a human-readable summary for `haddock generate`.
pub(crate) fn format_summary(summary: &GenerateSummary) -> String {
    let total = summary.created.len() + summary.updated.len() + summary.unchanged.len();
    let mut lines = vec![format!(
        "Generated {total} launcher(s) in {}",
        summary.bin_dir.display()
    )];

    for project in &summary.created {
        lines.push(format!(
            "created `{}` -> {}",
            project.command_name,
            project.target_dir.display()
        ));
    }

    for project in &summary.updated {
        lines.push(format!(
            "updated `{}` -> {}",
            project.command_name,
            project.target_dir.display()
        ));
    }

    if !summary.removed.is_empty() {
        for launcher in &summary.removed {
            lines.push(format!("removed stale `{launcher}`"));
        }
    }

    for collision in &summary.collisions {
        lines.push(format!(
            "warning: skipped `{}` because it resolves to multiple directories: {}",
            collision.command_name,
            collision
                .paths
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    for warning in &summary.warnings {
        lines.push(format!("warning: {warning}"));
    }

    lines.push(format!(
        "Source the generated alias file from your shell config: source {}",
        summary.aliases_path.display()
    ));
    lines.push(
        "Deleted projects are removed from both the generated files and aliases.".to_string(),
    );

    lines.join("\n")
}
