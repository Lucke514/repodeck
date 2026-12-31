<div align="center">

<img src="packaging/repodeck.png" width="128" alt="RepoDeck logo">

# RepoDeck

A desktop app for working with Claude Code, Codex or Antigravity across several repositories at once.

[Español](README.md) · **English**

</div>

> **In beta.** This page describes `main`. The published release, 0.1.0, doesn't have everything yet and only opens
> Claude Code. What it's missing, such as Codex and Antigravity, is listed under «Sin publicar» (unreleased) in
> [CHANGELOG.md](CHANGELOG.md) (in Spanish).

## What it is

When a product is split across several repos, working with an agent means jumping between folders and terminals. It's
hard to see what changed in each repo, which agent is waiting for you, and to keep the same setup everywhere.
RepoDeck brings all of that into one window. It's built for people who develop software with AI.

A **workspace** is a folder with the list of its repos (`workspace.repos`) and the shared setup for Claude
(`CLAUDE.md`, `.claude/`). Each repo is cloned inside it and keeps its own history; the workspace ignores them in git.
More in [The workspace](docs/en/workspace.md).

Each agent is its own unmodified program, running in a terminal with your account.

## What it does today

**Workspaces and repos**

- Opens an existing workspace or creates one from the template in `template/`.
- Shows your workspaces as cards, with each one's uncommitted lines, and lets you set it up your way: name, language,
  folder and six color themes. More in [Welcome, home and Settings](docs/inicio.md) (in Spanish).
- Shows each repo's branch, commits to push or pull, and local changes. In the
  [repo view](docs/repo.md) (in Spanish) you see which code changed, pull and resume conversations.
- Connects to your GitHub through `gh`: you pick your repos from a list and it clones them. It also adds them by URL.
  More in [GitHub connection](docs/conexion-github.md) (in Spanish).
- Publishes the [workspace on GitHub](docs/workspace-en-github.md) (in Spanish), private or public, if you want.
- Clones missing repos and updates them by fast-forward only.

**Agents**

- Keeps several workspaces open, each with its own agents, at the root or inside a repo, and tells you which one is
  waiting for you. More in [Work screen](docs/pantalla-trabajo.md) (in Spanish).
- Opens Claude Code, Codex or Antigravity and recommends which one to use. More in
  [Codex and Antigravity](docs/codex-antigravity.md) (in Spanish).
- Hands a job over to another agent, for example when one reaches its limit, and first shows you what it will get.
  More in [Continue with another agent](docs/codex-antigravity.md#seguir-con-otro-agente) (in Spanish).
- Sends a system notification when an agent is waiting for you or finishes while you're in another app. More in
  [Notifications](docs/avisos.md) (in Spanish).

**Configuration, rules and checks**

- Configures what Claude gets in each workspace (signature, permissions, instructions, skills, subagents, scripts and
  SDD) and shows its specs. More in [Configure a workspace](docs/configurar.md) (in Spanish).
- Enforces your team's rules on commits and pushes made from the app. More in
  [Commit rules](docs/reglas-commits.md) (in Spanish).
- Runs each repo's tests or other commands when an agent finishes, once you've accepted them. More in
  [Checks](docs/verificaciones-agente.md) (in Spanish).

**Review and daily use**

- Gathers the uncommitted changes of every repo so you can comment on them line by line and send the comments to an
  agent. More in [Uncommitted changes](docs/revision-cambios.md) (in Spanish).
- With one shortcut, takes you to an agent, repo or workspace and runs common actions. More in
  [Command palette](docs/paleta.md) and the [list of shortcuts](docs/pantalla-trabajo.md#atajos) (both in Spanish).
- Works in Spanish or English. More in [Languages](docs/en/development.md#languages).
- Tells you when there's a new version and updates itself with one button.

## Get started

It runs on **macOS 11 or later** and **Linux x86_64 (Ubuntu 22.04 or later)**.

1. Install Git, GitHub CLI and at least one agent. You also need a GitHub account.
2. Download the file for your system from [Releases](https://github.com/Lucke514/repodeck/releases) and install it.
3. Open RepoDeck, connect your GitHub, and create or open a workspace.

Requirements, steps for each system and common problems: [Installation](docs/en/installation.md).

## Documentation

| Page | What's in it |
|---|---|
| [Installation](docs/en/installation.md) | Requirements, steps, updating and uninstalling |
| [The workspace](docs/en/workspace.md) | Its files and which settings reach each repo |
| [Welcome, home and Settings](docs/inicio.md) (in Spanish) | First launch, cards, themes and your data |
| [Work screen](docs/pantalla-trabajo.md) (in Spanish) | Agents, conversation, sidebar and shortcuts |
| [Codex and Antigravity](docs/codex-antigravity.md) (in Spanish) | Choosing, resuming, switching and updating agents |
| [Repo view](docs/repo.md) (in Spanish) | Branch, changes, pull and conversations |
| [Uncommitted changes](docs/revision-cambios.md) (in Spanish) | Reviewing and commenting across all repos |
| [Configure a workspace](docs/configurar.md) (in Spanish) | What Claude gets, and specs |
| [Commit rules](docs/reglas-commits.md) (in Spanish) | Signature, format, file limit and protected branches |
| [Checks](docs/verificaciones-agente.md) (in Spanish) | Commands that run when an agent finishes |
| [Notifications](docs/avisos.md) (in Spanish) | System notifications and the tray |
| [Command palette](docs/paleta.md) (in Spanish) | Getting around with the keyboard |
| [GitHub connection](docs/conexion-github.md) (in Spanish) | The `gh` session and what gets stored |
| [Workspace on GitHub](docs/workspace-en-github.md) (in Spanish) | Publishing the workspace |
| [Versions and updates](docs/actualizaciones.md) (in Spanish) | How each release is published, signed and installed |
| [Development](docs/en/development.md) | Building, testing and adding a language |
| [Architecture](docs/arquitectura.md) (in Spanish) | How the code is organized |
| [Roadmap](docs/hoja-de-ruta.md) (in Spanish) | What's planned |

## Known limitations

- Color emoji show up as a box.
- It doesn't work on Windows.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) (in Spanish) and [Development](docs/en/development.md). To report a
vulnerability, follow [SECURITY.md](SECURITY.md) (in Spanish). What's coming is in the [roadmap](docs/hoja-de-ruta.md) (in Spanish).

UI changes start in the design, on [Claude Design](https://claude.ai/artifact/WWzdnNx1HER2LceGdQJnFm), and then move
to the code. The link requires access.

## License

[GPL-3.0](LICENSE). You can use, study and modify RepoDeck. If you distribute a version, modified or not, you must
also provide its source code under this same license.
