# Installation

[Español](../instalacion.md) · **English**

> Status: active
> Last updated: 2026-12-31

These steps are for the published app. To build it from source, see [Development](development.md).

## Requirements

| What | Details |
|---|---|
| System | macOS 11 or later, or Linux x86_64 with Ubuntu 22.04 or later. Windows isn't supported |
| [Git](https://git-scm.com/downloads) | The `git` command. Only if you turn on [commit rules](../reglas-commits.md#git-254) (in Spanish) does it need to be 2.54 or newer |
| [GitHub CLI](https://cli.github.com) | The `gh` command |
| GitHub account | On github.com |
| At least one agent | One of the three below |

| Agent | Command | Minimum version |
|---|---|---|
| [Claude Code](https://code.claude.com) | `claude` | 2.1.295 to [see its state](../pantalla-trabajo.md#lo-que-conviene-saber) (in Spanish) |
| [Codex](https://learn.chatgpt.com/docs/codex/cli) | `codex` | 0.180.0 |
| [Antigravity](https://antigravity.google/docs/install/) | `agy` | 1.6.4 |

> **Version 0.1.0 needs Claude Code specifically.** Codex and Antigravity support hasn't been released yet.

## Check that they're on your PATH

RepoDeck looks for these programs on your shell's PATH. Open a new terminal and run:

```bash
git --version
gh --version
claude --version   # or codex --version, or agy --version
```

One working agent is enough.

## Which file to download

From [Releases](https://github.com/Lucke514/repodeck/releases):

| System | File |
|---|---|
| macOS (Apple Silicon and Intel) | `repodeck-<version>-macos.dmg` |
| Linux x86_64 | `repodeck-<version>-linux-x86_64.tar.gz` |

## macOS

1. Open the `.dmg` and drag RepoDeck to Applications.
2. Open RepoDeck. The first time, macOS says it couldn't verify the app, because it doesn't carry Apple's paid
   signature.
3. Go to **System Settings > Privacy & Security** and click **Open Anyway**.

## Linux

In the folder where you downloaded the `.tar.gz`:

```bash
tar -xzf repodeck-*-linux-x86_64.tar.gz
cd repodeck-*-linux-x86_64
install -Dm755 repodeck ~/.local/bin/repodeck
install -Dm644 repodeck.png ~/.local/share/icons/hicolor/512x512/apps/repodeck.png
install -Dm644 repodeck.desktop ~/.local/share/applications/repodeck.desktop
sed -i "s|^Exec=.*|Exec=$HOME/.local/bin/repodeck|" ~/.local/share/applications/repodeck.desktop
```

## First launch

RepoDeck checks for Git, GitHub CLI, at least one agent and your GitHub session. You can't start without them. Connect
your GitHub, type your name, choose the folder for your workspaces and click **Get started**. Your name and photo stay
on your computer only.

Everything else you choose there is described in [Welcome, home and Settings](../inicio.md#la-primera-vez) (in Spanish).

## Updating

When a new version comes out, RepoDeck shows a button to update. It doesn't cut off your open sessions. How each
release is published and signed is in [Versions and updates](../actualizaciones.md) (in Spanish).

Agents are updated separately: [Update an agent](../codex-antigravity.md#actualizar-un-agente) (in Spanish).

## Uninstalling

If you also want to delete your data, first click **Delete my data from this computer** in Settings. What it deletes and
where the data lives is in [Your data](../inicio.md#tus-datos) (in Spanish).

- **macOS:** delete RepoDeck from Applications.
- **Linux:** delete the three files you installed.

```bash
rm ~/.local/bin/repodeck
rm ~/.local/share/icons/hicolor/512x512/apps/repodeck.png
rm ~/.local/share/applications/repodeck.desktop
```

## Common problems

- **It says a program isn't installed.** Check that it responds in a [new terminal](#check-that-theyre-on-your-path)
  and click **Check again**.
- **On macOS it says Git is missing, but `/usr/bin/git` exists.** Apple's Git doesn't work until you install its
  command line tools.
- **It asks you to move RepoDeck to Applications.** You opened it from the `.dmg` or from where macOS isolates it. Move
  it and open it again.
- **It can't write to the folder while updating.** Download the new version and replace it yourself.
- **macOS asks for folder permissions again** after an update. This can happen because the package doesn't carry Apple's
  paid signature.
- **A repo from your organization is missing, or Git can't clone your private repos.** See
  [GitHub connection](../conexion-github.md#lo-que-conviene-saber) (in Spanish).
- **It asks you to update Git.** This happens with commit rules: [Git 2.54](../reglas-commits.md#git-254) (in Spanish).
