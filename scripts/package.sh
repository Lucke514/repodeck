#!/bin/sh
# Arma en dist/ los archivos que se publican para este sistema, y comprueba que el programa parta.
#
#   cargo install cargo-about --version 0.9.3 --locked --features cli
#   sh scripts/package.sh [licencias ya generadas]
#
# En macOS deja una app para Apple Silicon e Intel; en Linux, el programa para x86_64. Salen sin
# la firma de RepoDeck, que la pone la publicación: así como están, el botón no los instala.

set -eu
licenses=${1:-}
[ -z "$licenses" ] || licenses=$(cd "$(dirname "$licenses")" && pwd)/$(basename "$licenses")
cd "$(dirname "$0")/.."

# La app se reemplaza sola solo si se compiló para publicar.
export REPODECK_RELEASE=1
version=$(awk -F '"' '/^version = / { print $2; exit }' Cargo.toml)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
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

case "$(uname -s)" in
Darwin)
    export MACOSX_DEPLOYMENT_TARGET=11.0
    cargo build --release --locked --target aarch64-apple-darwin --target x86_64-apple-darwin
    app="$work/dmg/RepoDeck.app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    lipo -create -output "$app/Contents/MacOS/repodeck" \
        target/aarch64-apple-darwin/release/repodeck target/x86_64-apple-darwin/release/repodeck
    sed "s/VERSION/$version/" packaging/Info.plist >"$app/Contents/Info.plist"
    cp LICENSE "$work/LICENSES-THIRD-PARTY.txt" packaging/temas.txt packaging/repodeck.icns \
        "$app/Contents/Resources/"
    # Una firma local, sin cuenta de Apple: sin ninguna, macOS no la abre en Apple Silicon.
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"

    name="repodeck-$version-macos"
    COPYFILE_DISABLE=1 tar -czf "dist/$name.tar.gz" -C "$work/dmg" RepoDeck.app
    ln -s /Applications "$work/dmg/Applications"
    hdiutil create -quiet -ov -volname RepoDeck -srcfolder "$work/dmg" -format UDZO "dist/$name.dmg"

    mkdir "$work/check"
    tar -xzf "dist/$name.tar.gz" -C "$work/check"
    starts "$work/check/RepoDeck.app/Contents/MacOS/repodeck"
    ;;
Linux)
    cargo build --release --locked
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
