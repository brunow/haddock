# haddock

`haddock` is a small Rust CLI for turning project directories into shell commands.

Point it at one or more parent directories such as `~/dev/ios` or `~/dev/web`, run `haddock generate`, and it will create:

- launcher files under `~/.haddock/bin`
- shell snippets under `~/.haddock/aliases.sh`, `~/.haddock/aliases.fish`, and `~/.haddock/aliases.nu`

The result is fast project navigation from your shell.

## How it works

If you watch a directory like this:

```text
~/dev/ios
├── Aucast
├── AnotherApp
└── Thum
```

then `haddock generate` creates launchers for the immediate child directories:

```text
~/.haddock/bin/Aucast
~/.haddock/bin/AnotherApp
~/.haddock/bin/Thum
```

For POSIX shells, `haddock` also writes aliases like:

```sh
alias Aucast="source '/Users/you/.haddock/bin/Aucast'"
```

Sourcing the launcher matters: a normal executable cannot change the working directory of the shell that started it, but sourced shell code can.

## `haddock generate`

Scans watched directories and refreshes the generated launchers and shell snippets.

```sh
haddock generate
```

## Install

Build locally:

```sh
cargo build
```

Run without installing:

```sh
cargo run -- generate
```

Install the binary:

```sh
cargo install --path .
```

Homebrew tap install after you publish a tagged release:

```sh
brew install <owner>/haddock/haddock
```

## Quick Start

Create `~/.haddock/config.toml`:

```toml
watch_dirs = [
  "~/dev/ios",
  "~/dev/web",
]
```

Generate launchers:

```sh
haddock generate
```

Add this to `~/.zshrc`, `~/.bashrc`, or another POSIX shell startup file:

```sh
export PATH="$HOME/.haddock/bin:$PATH"
source "$HOME/.haddock/aliases.sh"
```

Reload your shell and jump directly into a project:

```sh
Aucast
```

## Config

The global config file lives at `~/.haddock/config.toml`.

The simplest format is a plain watch list:

```toml
watch_dirs = [
  "~/dev/ios",
  "~/dev/web",
]
```

If you want generated command names to include prefixes or suffixes, use the richer form:

```toml
[generate]
prefix = "work-"
suffix = "-dev"

[[watch]]
dir = "~/dev/ios"
prefix = "ios-"

[[watch]]
dir = "~/dev/web"
```

That configuration would generate names like:

- `ios-Aucast-dev`
- `work-MarketingSite-dev`

Notes:

- `prefix` and `suffix` at the top level or inside `[generate]` act as defaults.
- Per-directory overrides belong inside `[[watch]]`.
- `haddock` scans only the immediate child directories of each watched directory.
- Hidden directories and non-directory entries are ignored.

## `haddock setup`

Interactively creates config and installs managed shell blocks into supported shell startup files.

```sh
haddock setup
```

`setup` can:

- prompt for watch directories when no config exists yet
- add managed blocks to `.zshrc` and `.bashrc`
- update `.zprofile`, `.bash_profile`, `.profile`, and `.kshrc` when appropriate
- configure `fish` and Nushell if their config directories already exist
- optionally run `haddock generate` whenever a shell starts
- optionally add a short `ha` alias for `haddock`

## Shell Integration

`haddock generate` writes shell-native snippets for:

- POSIX shells: `~/.haddock/aliases.sh`
- fish: `~/.haddock/aliases.fish`
- Nushell: `~/.haddock/aliases.nu`

For `zsh`, `bash`, and similar shells, add:

```sh
export PATH="$HOME/.haddock/bin:$PATH"
source "$HOME/.haddock/aliases.sh"
```

For `fish` and Nushell, add `~/.haddock/bin` to your shell path and source the matching generated file from that shell's config.

If you prefer not to edit shell files manually, use [`haddock setup`](#haddock-setup).

## Homebrew

There is a Homebrew formula template at `packaging/homebrew/haddock.rb`.

To publish through your own tap:

1. Push this repository to GitHub and create a tagged release such as `v0.1.0`.
2. Create a tap with `brew tap-new <owner>/haddock`.
3. Copy `packaging/homebrew/haddock.rb` into the tap's `Formula/` directory.
4. Replace the `<owner>`, `sha256`, and `license` placeholders in the formula.
5. Test locally with:

```sh
HOMEBREW_NO_INSTALL_FROM_API=1 brew install --build-from-source <owner>/haddock/haddock
brew test <owner>/haddock/haddock
brew audit --new --formula <owner>/haddock/haddock
```

## `haddock project start`

Finds a project-local `.haddock.toml`, runs the selected commands, and then hands off to an interactive shell.

`haddock project start` looks for `.haddock.toml` in the current directory and then walks upward until it finds one.

By default it runs the `global` section:

```sh
haddock project start
```

You can also run a named section:

```sh
haddock project start api
```

Example `.haddock.toml`:

```toml
[global]
commands = [
  "export APP_ENV=dev",
  ". .venv/bin/activate",
]

[api]
commands = [
  "cd api",
  ". .venv/bin/activate",
  "export SERVICE=api",
]
```

You can use a multiline script instead of `commands`:

```toml
[api]
sh = """
cd api
. .venv/bin/activate
export SERVICE=api
"""
```

When the shell starts, `haddock` exports:

- `HADDOCK_PROJECT_ROOT`
- `HADDOCK_PROJECT_FILE`
- `HADDOCK_PROJECT_SECTION`

## Behavior

- Existing files in `~/.haddock/bin` that are not managed by `haddock` are preserved.
- Old managed launchers are removed when their projects disappear.
- Deleted projects are also removed from generated alias files.
- If multiple projects resolve to the same command name, `haddock` skips that name and prints a warning.
- Command names are sanitized to be safer for shell use.
- Case-only command name differences are preserved for aliases, and the on-disk launcher filenames are disambiguated when needed.

## Environment Overrides

For testing or custom layouts, `haddock` supports these environment variables:

- `HADDOCK_HOME`
- `HADDOCK_CONFIG`
- `HADDOCK_BIN_DIR`
- `HADDOCK_ALIASES_FILE`
- `HADDOCK_FISH_ALIASES_FILE`
- `HADDOCK_NUSHELL_ALIASES_FILE`
- `HADDOCK_PROJECT_CONFIG`

## Development

Format:

```sh
cargo fmt
```

Test:

```sh
cargo test
```

Lint:

```sh
cargo clippy --all-targets --all-features -- -D warnings
```

## Why haddock?

Because Haddock is a captain, and captains should take you to the right place.
