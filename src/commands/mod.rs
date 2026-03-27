//! CLI command dispatch and shared command text.

pub(crate) mod generate;
pub(crate) mod setup;

/// Returns the command-line usage text for the current binary.
pub(crate) fn usage_text() -> String {
    let lines = [
        "Usage:",
        "  haddock generate",
        "  haddock setup",
        "",
        "Config:",
        "  ~/.haddock/config.toml",
        "",
        "Example config:",
        "  [[watch]]",
        "  dir = \"~/dev/ios\"",
        "  prefix = \"ios-\"",
        "  [[watch]]",
        "  dir = \"~/dev/web\"",
    ];

    lines.join("\n")
}
