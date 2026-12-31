# The workspace

[Español](../workspace.md) · **English**

> Status: active
> Last updated: 2026-12-31

## Its files

```
my-workspace/
  workspace.repos   one "<folder> <url>" line per repo
  repos.sh          clone, pull and status, also without the app
  CLAUDE.md         shared instructions for Claude
  .claude/          shared Claude Code settings, in settings.json
  .repodeck/        commit rules (rules.json) and checks (checks.json), if you use them
  specs/            specs by status: backlog, in-progress and archive
  api/  web/ ...    the repos, ignored by .gitignore
```

The clone and pull buttons run `repos.sh` (or `workspace.sh`, if the workspace already has one) in a terminal, which
stays in the agent list. Only open workspaces you trust: that script runs on your machine.

Opening an existing workspace doesn't change any file. No repo can use the `specs` folder.

A new workspace starts as a Git repo. More details in [GitHub connection](../conexion-github.md) and
[Workspace on GitHub](../workspace-en-github.md) (both in Spanish).

The files of a new workspace, including what `repos.sh` prints, are only in Spanish.

## What reaches each repo

Claude Code only reads settings from the folder where the session starts, so a repo doesn't see the workspace's
settings. When you open Claude in a repo from RepoDeck, the app passes these along, if the repo doesn't define them
([Codex and Antigravity](../codex-antigravity.md#lo-que-no-reciben) (in Spanish) don't get them):

- the attribution for commits, pull requests and the session link, each one separately;
- the model and the language Claude answers in.

For example, to remove the signature from commits in every repo, in `.claude/settings.json`:

```json
{
  "attribution": { "commit": "" }
}
```

Whatever you put in `.claude/settings.local.json` applies only to you and overrides the shared settings. A change takes
effect in the sessions you open afterwards. If you open `claude` in another terminal, the repo doesn't get them.

A repo that only has `AGENTS.md` keeps it: the app asks Claude to read both files, unless you've already chosen
something else in your personal settings.
