#!/bin/sh
# Compila la app tal como se publica, para los objetivos pedidos o, sin ninguno, para este sistema.
#
#   sh scripts/build.sh [objetivo]…

set -eu
cd "$(dirname "$0")/.."

# La app se reemplaza sola solo si se compiló para publicar.
export REPODECK_RELEASE=1
# El macOS más antiguo en que parte; fuera de macOS no se usa.
export MACOSX_DEPLOYMENT_TARGET=11.0

for target; do
    set -- "$@" --target "$target"
    shift
done
cargo build --release --locked "$@"
