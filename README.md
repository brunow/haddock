# haddock

`haddock` is a small Rust CLI that generates directory alias files from watched directories.

The goal is fast project navigation. You point `haddock` at one or more parent directories such as `~/dev/ios` or `~/dev/web`, and it creates one file per child project inside `~/.haddock/bin` plus a generated aliases file at `~/.haddock/aliases.sh`.

## What `haddock generate` does

Given a directory like:

```text
~/dev/ios
├── Aucast
├── Thum
└── AnotherApp
```

Running:

```bash
haddock generate
```

creates files like:

```text
~/.haddock/bin/Aucast
~/.haddock/bin/Thum
~/.haddock/bin/AnotherApp
```

Each generated file contains a `cd` command for the matching project directory, and `haddock` keeps the generated aliases file in sync with those entries.

## How to use it

A normal executable cannot change the working directory of the shell that started it. To make navigation work, `haddock` generates aliases that source the generated files:

```bash
alias Driving="source '/Users/cesar4/.haddock/bin/Driving'"
```

When the alias is executed, the sourced file runs `cd` in the current shell.

## Config

The global config file lives at:

```text
~/.haddock/config.toml
```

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

`haddock` scans each watched directory and generates a launcher for every immediate child directory.
Top-level `prefix` and `suffix` act as defaults. Add them inside a `[[watch]]` entry to apply them only to one watched directory.

## Install and run

Build locally:

```bash
cargo build
```

Run without installing:

```bash
cargo run -- generate
```

Start a project shell from `.haddock.toml`:

```bash
cargo run -- project start
cargo run -- project start api
```

Interactive setup:

```bash
cargo run -- setup
```

Install the binary:

```bash
cargo install --path .
```

## Shell setup

Add `haddock`'s generated files to your shell setup by updating `PATH` and sourcing the aliases file from your shell config such as `~/.zshrc` or `~/.bashrc`:

```bash
export PATH="$HOME/.haddock/bin:$PATH"
source "$HOME/.haddock/aliases.sh"
```

This makes the generated launcher files under `~/.haddock/bin` available in your shell and loads the aliases that `haddock generate` maintains.

After each `haddock generate`, the aliases file is refreshed to match the watched directories.

`generate` also writes shell-native files for:

- `fish`: `~/.haddock/aliases.fish`
- `nushell`: `~/.haddock/aliases.nu`

If you want `haddock` to do that interactively, run:

```bash
haddock setup
```

`setup` asks which directories to watch, installs managed shell blocks into `~/.zshrc` and `~/.bashrc`, updates common profile files when they already exist, and also configures `fish` and `nushell` when their config directories already exist. It can optionally add `haddock generate` on shell startup plus a short `ha` alias.

## Behavior

- Hidden directories are ignored.
- Non-directory entries are ignored.
- Existing files in `~/.haddock/bin` that were not created by `haddock` are preserved.
- Old generated files previously created by `haddock` are removed when they no longer match the watched directories.
- Alias entries for deleted projects are removed from `~/.haddock/aliases.sh`.
- If two projects produce the same alias name, `haddock` skips that name and prints a warning.
- Some directory names are sanitized into safer command names for shell usage.

## Project environments

`haddock project start` looks for `.haddock.toml` in the current directory and then walks upward until it finds one. It defaults to the `global` section, runs that section's commands with `/bin/sh`, and then hands off to an interactive shell so you can work inside the prepared environment.

Use `haddock project start api` to run a different section such as `api`.

Example:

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

You can also use a multiline shell script instead of an array:

```toml
[api]
sh = """
cd api
. .venv/bin/activate
export SERVICE=api
"""
```

Each section also gets these environment variables inside the started shell:

- `HADDOCK_PROJECT_ROOT`
- `HADDOCK_PROJECT_FILE`
- `HADDOCK_PROJECT_SECTION`

## Example workflow

Create config:

```bash
mkdir -p ~/.haddock
printf '[generate]\nsuffix = "-repo"\n\n[[watch]]\ndir = "~/dev/ios"\nprefix = "ios-"\n\n[[watch]]\ndir = "~/dev/web"\n' > ~/.haddock/config.toml
```

Generate launchers:

```bash
haddock generate
```

Source the aliases file:

```bash
source "$HOME/.haddock/aliases.sh"
```

Jump into the project:

```bash
ios-Aucast-repo
```

## Development

Run tests:

```bash
cargo test
```

## Why haddock?

Because Haddock is a captain and captains go to the right destination.
