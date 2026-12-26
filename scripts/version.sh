#!/bin/sh
# Dice la versión del repo y si le toca publicarse.
#
#   gh api --paginate "repos/$GITHUB_REPOSITORY/tags" --jq '.[].name' | sh scripts/version.sh
#
# Lee de la entrada las etiquetas del repo. Cada versión publicada tiene la suya, y la conserva
# si después se retira. Escribe `version`, `publish` y `message`, o el problema y termina en error.

set -eu
cd "$(dirname "$0")/.."

fail() {
    echo "$1" >&2
    exit 1
}

field() {
    awk -F '"' -v section="$2" '
        /^\[/ { inside = ($0 == section); name = "" }
        inside && /^name = / { name = $2 }
        inside && /^version = / && name == "repodeck" { print $2; exit }
    ' "$1"
}

version=$(field Cargo.toml '[package]')
locked=$(field Cargo.lock '[[package]]')

echo "$version" | grep -Eqx '(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*)){2}' ||
    fail "La versión «${version}» de Cargo.toml no son tres números, como 0.2.0."
[ "$version" = "$locked" ] ||
    fail "Cargo.toml dice $version y Cargo.lock dice $locked: corre «cargo check» y súbelo."

published=$(sed -n -E 's/^v([0-9]+\.[0-9]+\.[0-9]+)$/\1/p' | sort -V)
last=$(echo "$published" | tail -n 1)
if echo "$published" | grep -Fqx "$version"; then
    publish=false
    message="RepoDeck $version: ya está publicada, fusionar no publica nada"
elif [ "$(printf '%s\n%s\n' "$last" "$version" | sort -V | tail -n 1)" != "$version" ]; then
    fail "La versión $version es menor que la última publicada, $last."
else
    publish=true
    message="RepoDeck $version: se publica al fusionar"
fi

echo "version=$version"
echo "publish=$publish"
echo "message=$message"
