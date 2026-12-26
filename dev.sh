#!/bin/sh
# Levanta RepoDeck y lo recarga al guardar.
#
#   sh dev.sh [workspace]
#
# Si el cambio no compila, muestra el error y deja abierta la versión anterior. La recarga
# reinicia la app, así que corta las sesiones que tenga abiertas. Termina al cerrar la ventana.

set -u
cd "$(dirname "$0")" || exit 1
mkdir -p target
stamp=target/.dev-stamp
app=

stop() {
    if [ -n "$app" ]; then
        kill "$app" 2>/dev/null
        wait "$app" 2>/dev/null
        app=
    fi
}
trap 'stop; exit 0' INT TERM

changed() {
    [ -n "$(find src template locales build.rs Cargo.toml -type f -newer "$stamp" | head -n 1)" ]
}

while :; do
    # Antes de compilar: lo que se guarde durante la compilación dispara otra.
    touch "$stamp"
    if cargo build; then
        stop
        ./target/debug/repodeck "$@" &
        app=$!
        echo "[dev] corriendo; esperando cambios"
    else
        echo "[dev] no compila; esperando cambios" >&2
    fi
    until changed; do
        if [ -n "$app" ] && ! kill -0 "$app" 2>/dev/null; then
            echo "[dev] ventana cerrada"
            exit 0
        fi
        sleep 0.5
    done
done
