#!/bin/sh
# Arma en dist/ los archivos que se publican para este sistema, y comprueba que el programa parta.
#
#   cargo install cargo-about --version 0.9.3 --locked --features cli
#   sh scripts/package.sh [licencias ya generadas [carpeta con los programas ya compilados]]
#
# En macOS deja una app para Apple Silicon e Intel; en Linux, el programa para x86_64. Salen sin
# la firma de RepoDeck, que la pone la publicación: así como están, el botón no los instala.
# En macOS necesita Python 3.11 o posterior, para armar la ventana del .dmg.
#
# La carpeta vale solo en macOS. Lleva un programa por objetivo, con su nombre, compilado con
# scripts/build.sh. Para generar las licencias aquí y dar la carpeta, deja el primer argumento vacío.

set -eu
licenses=${1:-}
[ -z "$licenses" ] || licenses=$(cd "$(dirname "$licenses")" && pwd)/$(basename "$licenses")
programs=${2:-}
[ -z "$programs" ] || programs=$(cd "$programs" && pwd)
cd "$(dirname "$0")/.."

version=$(awk -F '"' '/^version = / { print $2; exit }' Cargo.toml)
work=$(mktemp -d)
trap '[ ! -d "$work/volume" ] || hdiutil detach -quiet "$work/volume" || true; rm -rf "$work"' EXIT
mkdir -p dist

if [ -n "$licenses" ]; then
    cp "$licenses" "$work/LICENSES-THIRD-PARTY.txt"
else
    cargo about generate --locked packaging/licenses.hbs --output-file "$work/LICENSES-THIRD-PARTY.txt"
fi

starts() {
    found=$("$1" --version)
    [ "$found" = "RepoDeck $version" ] || {
        echo "$1 dice «${found}» y se esperaba la $version" >&2
        exit 1
    }
}

# macOS a veces sigue leyendo un disco recién montado, y hdiutil responde 16: está ocupado. Solo eso
# se reintenta, por unos 30 segundos.
unmount() {
    left=15
    while :; do
        code=0
        hdiutil detach -quiet "$1" || code=$?
        [ "$code" -ne 0 ] || return 0
        left=$((left - 1))
        [ "$code" -eq 16 ] && [ "$left" -gt 0 ] || {
            echo "No se pudo desmontar $1: hdiutil terminó con $code" >&2
            exit "$code"
        }
        sleep 2
    done
}

case "$(uname -s)" in
Darwin)
    [ -n "$programs" ] || sh scripts/build.sh aarch64-apple-darwin x86_64-apple-darwin
    set --
    for pair in aarch64-apple-darwin:arm64 x86_64-apple-darwin:x86_64; do
        target=${pair%:*}
        program=target/$target/release/repodeck
        [ -z "$programs" ] || program=$programs/$target
        found=$(lipo -archs "$program")
        [ "$found" = "${pair#*:}" ] || {
            echo "$program es para «${found}» y se esperaba ${pair#*:}" >&2
            exit 1
        }
        set -- "$@" "$program"
    done
    app="$work/dmg/RepoDeck.app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    lipo -create -output "$app/Contents/MacOS/repodeck" "$@"
    # Lo que se baja de otro trabajo llega sin permiso de ejecución.
    chmod 755 "$app/Contents/MacOS/repodeck"
    sed "s/VERSION/$version/" packaging/Info.plist >"$app/Contents/Info.plist"
    cp LICENSE "$work/LICENSES-THIRD-PARTY.txt" packaging/temas.txt packaging/repodeck.icns \
        "$app/Contents/Resources/"
    # Una firma local, sin cuenta de Apple: sin ninguna, macOS no la abre en Apple Silicon.
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"

    name="repodeck-$version-macos"
    COPYFILE_DISABLE=1 tar -czf "dist/$name.tar.gz" -C "$work/dmg" RepoDeck.app
    # dmgbuild deja fijos el fondo y la posición de los iconos sin abrir Finder.
    python3 -m venv "$work/venv"
    "$work/venv/bin/pip" install --quiet --disable-pip-version-check --only-binary :all: \
        --require-hashes -r packaging/dmg/requirements.txt
    rm -f "dist/$name.dmg"
    "$work/venv/bin/dmgbuild" -s packaging/dmg/ventana.py -D app="$app" \
        -D fondo=packaging/dmg/fondo.png RepoDeck "dist/$name.dmg"

    mkdir "$work/check"
    tar -xzf "dist/$name.tar.gz" -C "$work/check"
    starts "$work/check/RepoDeck.app/Contents/MacOS/repodeck"

    # dmgbuild no avisa si la app quedó copiada a medias.
    mkdir "$work/volume"
    hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/volume" "dist/$name.dmg"
    codesign --verify --strict "$work/volume/RepoDeck.app"
    starts "$work/volume/RepoDeck.app/Contents/MacOS/repodeck"
    [ "$(readlink "$work/volume/Applications")" = /Applications ]
    unmount "$work/volume"
    rmdir "$work/volume"
    ;;
Linux)
    sh scripts/build.sh
    name="repodeck-$version-linux-$(uname -m)"
    mkdir "$work/$name" "$work/check"
    cp target/release/repodeck packaging/repodeck.desktop packaging/repodeck.png LICENSE \
        "$work/LICENSES-THIRD-PARTY.txt" packaging/temas.txt "$work/$name/"
    tar -czf "dist/$name.tar.gz" -C "$work" "$name"
    tar -xzf "dist/$name.tar.gz" -C "$work/check"
    starts "$work/check/$name/repodeck"
    ;;
*)
    echo "RepoDeck todavía no se empaqueta para $(uname -s)" >&2
    exit 1
    ;;
esac
ls -l dist
