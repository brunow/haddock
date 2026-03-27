# Repository Guidelines

## Project Structure & Module Organization
This repository is a small Rust CLI crate. Core logic lives in `src/lib.rs`; the binary entrypoint is `src/main.rs`. Package metadata is in `Cargo.toml`, and user-facing behavior and setup are documented in `README.md`. There is no separate `tests/` directory yet; unit tests currently live in `src/lib.rs` under `mod tests`.

## Build, Test, and Development Commands
Use the standard Cargo workflow:

- `cargo build` builds the CLI locally.
- `cargo run -- generate` runs the main command without installing.
- `cargo test` runs unit tests and doc tests.
- `cargo fmt` formats the codebase with Rust defaults.
- `cargo clippy --all-targets --all-features -- -D warnings` checks for lint issues before review.
- `cargo install --path .` installs the binary into your Cargo bin directory for manual testing.

## Coding Style & Naming Conventions
Follow idiomatic Rust conventions and keep formatting compatible with `rustfmt`. Use 4-space indentation, `snake_case` for functions and variables, and `SCREAMING_SNAKE_CASE` for constants such as `MANAGED_MARKER`. Prefer small, focused functions and explicit error messages because this CLI reports failures directly to the terminal.

## Testing Guidelines
Add tests next to the code they exercise in `src/lib.rs` unless a future integration test suite justifies `tests/`. Name tests by behavior, for example `generate_updates_bin_dir_and_preserves_unmanaged_files`. Cover config parsing, path expansion, alias generation, and cleanup behavior. Run `cargo test` before submitting changes.

## Commit & Pull Request Guidelines
There is no established commit history yet on this branch, so no repository-specific convention can be inferred. Use short, imperative commit subjects such as `Add collision warning for duplicate aliases`. Keep commits focused. For pull requests, include a brief description, the user-facing impact, any config or shell setup changes, and terminal output or examples when behavior changes.

## Configuration & Safety Notes
The CLI reads config from `~/.haddock/config.toml` and writes generated files under `~/.haddock/`. Avoid hardcoding machine-specific paths in tests; prefer temp directories and environment overrides such as `HADDOCK_HOME` when exercising filesystem behavior.
