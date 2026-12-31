# Development

[Español](../desarrollo.md) · **English**

> Status: active
> Last updated: 2026-12-31

## Build and test

On top of what [installation](installation.md#requirements) asks for, to build the app you need
[rustup](https://rustup.rs), which installs the version in `rust-toolchain.toml` for you. Before contributing, read
[CONTRIBUTING.md](../../CONTRIBUTING.md) (in Spanish).

```bash
sh dev.sh [workspace]           # starts the app and reloads it on save
cargo run --release             # optimized build
cargo test
cargo clippy --workspace --all-targets
cargo test --test claude_real -- --ignored --skip three_comments   # needs Claude Code installed; doesn't use your account
cargo test --test claude_real three_comments -- --ignored --nocapture   # uses your Claude Code session; spends your plan
cargo test --test github gh_real -- --ignored   # uses your gh session; only reads your account
```

Reloading restarts the app: it cuts off any open sessions.

How the code is organized and where each thing goes: [Architecture](../arquitectura.md) (in Spanish).

## Languages

The app starts in your system's language, or in English if it doesn't have it. You can change it on the welcome screen,
in Settings, at the top right of the home screen or at the bottom of the sidebar. Your choice stays on your computer.

Each language is a file in `locales/`. To add one:

1. Copy `locales/es.json` with the language code, for example `locales/pt.json`.
2. Translate the texts, including `language.name`, which is the name the selector shows. Keep the keys and whatever is
   between `%{` and `}` unchanged.
3. Run `cargo test`: it tells you if any text is missing, extra or empty.

Once you build, the language shows up in the selector. These stay in Spanish only: `repos.sh`, including what it prints
when cloning and pulling, and the other files of a new workspace.
