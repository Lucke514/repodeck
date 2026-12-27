#!/bin/sh
# Escribe las notas de una versión: lo que dice su sección de CHANGELOG.md, sin el título.
#
#   sh scripts/notes.sh 0.2.0
#
# La sección parte en `## 0.2.0` y llega hasta el título siguiente. Si falta o no tiene texto,
# escribe el problema y termina en error.

set -eu
cd "$(dirname "$0")/.."

fail() {
    echo "$1" >&2
    exit 1
}

version=${1-}
[ -n "$version" ] || fail "Falta la versión: sh scripts/notes.sh 0.2.0"

# El título se compara como texto entero: el punto no es comodín y 0.1.0 no es 0.1.01.
notes=$(awk -v title="## $version" '
    /^## / { inside = ($0 == title); next }
    !inside { next }
    NF {
        for (; blank > 0; blank--) print ""
        print
        written = 1
        next
    }
    written { blank++ }
' CHANGELOG.md)

[ -n "$notes" ] || fail "CHANGELOG.md no tiene la sección «## ${version}», o está vacía."
printf '%s\n' "$notes"
