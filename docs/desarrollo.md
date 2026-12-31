# Desarrollo

**Español** · [English](en/development.md)

> Estado: activa
> Última actualización: 2026-12-31

## Compilar y probar

Además de lo que pide la [instalación](instalacion.md#requisitos), para compilar la app necesitas
[rustup](https://rustup.rs), que instala solo la versión de `rust-toolchain.toml`. Antes de colaborar, lee
[CONTRIBUTING.md](../CONTRIBUTING.md).

```bash
sh dev.sh [workspace]           # levanta la app y la recarga al guardar
cargo run --release             # versión optimizada
cargo test
cargo clippy --workspace --all-targets
cargo test --test claude_real -- --ignored --skip three_comments   # con Claude Code instalado; no usa tu cuenta
cargo test --test claude_real three_comments -- --ignored --nocapture   # con tu sesión de Claude Code; gasta de tu plan
cargo test --test github gh_real -- --ignored   # con tu sesión de gh; solo lee tu cuenta
```

La recarga reinicia la app: corta las sesiones que tenga abiertas.

Cómo está ordenado el código y dónde va cada cosa: [Arquitectura](arquitectura.md).

## Idiomas

La app parte en el idioma del sistema, o en inglés si no lo trae. Se cambia en la bienvenida, en Ajustes, arriba a
la derecha en el inicio o al pie de la barra lateral. La elección queda en tu computador.

Cada idioma es un archivo de `locales/`. Para agregar uno:

1. Copia `locales/es.json` con el código del idioma, por ejemplo `locales/pt.json`.
2. Traduce los textos, incluido `language.name`, que es el nombre que muestra el selector. Deja igual
   las claves y lo que va entre `%{` y `}`.
3. Corre `cargo test`: avisa si falta, sobra o quedó vacío algún texto.

Al compilar, el idioma aparece en el selector. Siguen solo en español `repos.sh`, con lo que escribe al
clonar y hacer pull, y los demás archivos de un workspace nuevo.
