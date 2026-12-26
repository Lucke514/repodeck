#!/bin/sh
# Comandos del workspace. Los repos salen de workspace.repos.
#
#   sh repos.sh clone     clona los repos que falten
#   sh repos.sh pull      trae cambios a cada repo, solo en fast-forward
#   sh repos.sh status    rama, commits por delante y por detrás, y cambios locales
#
# Nunca mergea, rebasea ni descarta cambios: si un repo no avanza, avisa y sigue con el resto.

set -u

root=$(cd "$(dirname "$0")" && pwd)
manifest="$root/workspace.repos"

usage() {
    awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "$0"
}

# La carpeta queda siempre directamente dentro del workspace.
valid_name() {
    case $1 in
        '' | -* | .* | *[!A-Za-z0-9._-]*) echo "$1: carpeta no válida en workspace.repos" >&2; return 1 ;;
    esac
}

clone_one() {  # $1 carpeta, $2 url
    if [ -e "$root/$1/.git" ]; then
        echo "$1: ya está clonado"
    elif [ -z "$2" ]; then
        echo "$1: falta la url en workspace.repos" >&2
        return 1
    else
        git clone -- "$2" "$root/$1" || return 1
    fi
    if [ -e "$root/.git" ] && ! git -C "$root" check-ignore -q "$1/"; then
        echo "$1: no está ignorado; agrega /$1/ al .gitignore del workspace" >&2
    fi
}

pull_one() {  # $1 carpeta
    dir="$root/$1"
    if [ ! -e "$dir/.git" ]; then
        echo "$1: no está clonado (sh repos.sh clone)"
        return 0
    fi
    if ! git -C "$dir" rev-parse --quiet --verify '@{upstream}' >/dev/null 2>&1; then
        echo "$1: la rama actual no tiene upstream; se omite"
        return 0
    fi
    if ! git -C "$dir" fetch --quiet --prune; then
        echo "$1: no se pudo hacer fetch" >&2
        return 1
    fi
    if git -C "$dir" merge --ff-only --quiet '@{upstream}'; then
        echo "$1: al día"
    else
        echo "$1: no avanza en fast-forward; resuélvelo a mano" >&2
        return 1
    fi
}

status_one() {  # $1 carpeta
    dir="$root/$1"
    if [ ! -e "$dir/.git" ]; then
        printf '%-24s no está clonado\n' "$1"
        return 0
    fi
    branch=$(git -C "$dir" symbolic-ref --quiet --short HEAD || echo "(HEAD desacoplado)")
    sync=$(git -C "$dir" rev-list --left-right --count 'HEAD...@{upstream}' 2>/dev/null |
        awk '{ print "+" $1 " -" $2 }')
    changes=$(git -C "$dir" status --porcelain | wc -l | tr -d ' ')
    printf '%-24s %-28s %-14s %s cambios\n' "$1" "$branch" "${sync:-sin upstream}" "$changes"
}

case "${1:-}" in
    clone | pull | status) action=$1 ;;
    help | -h | --help) usage; exit 0 ;;
    *) usage >&2; exit 2 ;;
esac

if [ ! -f "$manifest" ]; then
    echo "Falta $manifest" >&2
    exit 1
fi

# El manifiesto entra por el descriptor 3: git conserva la entrada estándar.
rc=0
while read -r name url _ <&3; do
    [ -n "$name" ] || continue
    valid_name "$name" && "${action}_one" "$name" "$url" || rc=1
done 3<<EOF
$(sed 's/#.*//' "$manifest")
EOF
exit $rc
