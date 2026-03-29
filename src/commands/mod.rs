//! CLI command dispatch and shared command text.

pub(crate) mod generate;
pub(crate) mod project;
pub(crate) mod setup;

/// Returns the command-line usage text for the current binary.
pub(crate) fn usage_text() -> String {
    let lines = [
        "Usage:",
        "  haddock generate",
        "  haddock project start",
        "  haddock project start <section>",
        "  haddock setup",
        "",
        "Config:",
        "  ~/.haddock/config.toml",
        "  ./.haddock.toml",
        "",
        "Example config:",
        "  [[watch]]",
        "  dir = \"~/dev/ios\"",
        "  prefix = \"ios-\"",
        "  [[watch]]",
        "  dir = \"~/dev/web\"",
        "",
        "Example project config:",
        "  [global]",
        "  commands = [\". .venv/bin/activate\"]",
        "  [api]",
        "  commands = [\"cd api\", \". .venv/bin/activate\"]",
    ];

    lines.join("\n")
}
