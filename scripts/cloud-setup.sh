#!/bin/bash
# Script de instalación del entorno de Claude Code en la web (claude.ai/code).
# Se pega en el campo "Setup script" del entorno; corre como root en Ubuntu 24.04, antes de
# que empiece la sesión, y su resultado queda en caché.
set -euo pipefail

# Compilación, y lo necesario para dibujar la ventana sin pantalla ni GPU (Xvfb y Vulkan por CPU).
export DEBIAN_FRONTEND=noninteractive
# Un repositorio apt ajeno que falle no debe impedir la instalación.
apt-get update || true
apt-get install -y --no-install-recommends \
    build-essential ca-certificates curl git pkg-config \
    fonts-dejavu-core libfontconfig1 libvulkan1 mesa-vulkan-drivers xauth xvfb \
    libx11-6 libx11-xcb1 libxcursor1 libxi6 libxkbcommon-x11-0 libxrandr2

# egui 0.38 pide Rust 1.95 o superior. La red limitada del entorno no incluye sh.rustup.rs.
if ! command -v rustup >/dev/null; then
    curl --proto '=https' --tlsv1.2 -fsSL https://static.rust-lang.org/rustup/rustup-init.sh | sh -s -- -y --profile minimal
    . "$HOME/.cargo/env"
fi
rustup toolchain install stable --profile minimal --component clippy,rustfmt
rustup default stable

# El script corre en la carpeta que contiene los repos: deja las dependencias en caché.
if [ -f repodeck/Cargo.toml ]; then
    # Sin argumentos instala la versión de rust-toolchain.toml.
    (cd repodeck && rustup toolchain install && cargo fetch --locked)
fi
