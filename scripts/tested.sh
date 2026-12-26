#!/bin/sh
# Dice si las pruebas del PR ya cubren lo que quedó en main.
#
#   GITHUB_REPOSITORY=dueño/repo sh scripts/tested.sh <commit de main>
#
# Escribe `tested=true` solo si el commit viene de un PR de este mismo repo, sus archivos son
# idénticos a los del PR y la revisión de ese PR terminó bien. Ante cualquier duda, o si GitHub no
# responde, escribe `tested=false`: las pruebas se corren de nuevo.

set -eu
commit=$1
repo="repos/$GITHUB_REPOSITORY"

no() {
    echo "$1" >&2
    echo "tested=false"
    exit 0
}

files() {
    gh api "$repo/git/commits/$1" --jq .tree.sha
}

head=$(gh api "$repo/commits/$commit/pulls" --jq "[.[] | select(
    .merge_commit_sha == \"$commit\" and .merged_at != null
    and .head.repo.full_name == .base.repo.full_name
) | .head.sha][0] // empty") || no "GitHub no dijo de qué PR viene."
[ -n "$head" ] || no "No viene de un PR de este repo."

merged=$(files "$commit") || no "GitHub no dijo qué archivos quedaron en main."
proposed=$(files "$head") || no "GitHub no dijo qué archivos probó el PR."
[ "$merged" = "$proposed" ] || no "main quedó distinto de lo que probó el PR."

passed=$(gh api "$repo/actions/runs?head_sha=$head&event=pull_request&status=success" --jq '[
    .workflow_runs[] | select(.path == ".github/workflows/revision.yml")
] | length') || no "GitHub no dijo cómo terminó la revisión del PR."
[ "$passed" -gt 0 ] || no "La revisión del PR no había terminado bien."

echo "tested=true"
