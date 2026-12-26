# RepoDeck

Entorno gráfico, escrito en Rust, para trabajar con Claude Code sobre varios repositorios a la vez.

Un **workspace** es una carpeta con la lista de sus repos (`workspace.repos`) y la configuración
compartida para Claude (`CLAUDE.md`, `.claude/`). Cada repo se clona adentro y conserva su propio
historial; el workspace los ignora en git.

> En desarrollo. Esta es la primera fase.

## Qué hace hoy

- Abre un workspace existente o crea uno desde la plantilla de `template/`.
- Muestra la rama, los commits por subir o traer y los cambios locales de cada repo.
- Agrega repos, clona los que falten y los actualiza solo en fast-forward.
- Abre sesiones de Claude Code y terminales en pestañas, en la raíz o dentro de un repo.
- Se usa en español o en inglés.

## Requisitos

macOS o Linux (solo se ha probado en macOS), Rust 1.95 o superior, `git` y
[Claude Code](https://code.claude.com) (`claude` en el PATH de tu shell).

## Desarrollo

```bash
sh dev.sh [workspace]           # levanta la app y la recarga al guardar
cargo run --release             # versión optimizada
cargo test
cargo clippy --all-targets
```

La recarga reinicia la app: corta las sesiones que tenga abiertas.

## Diseño

Las pantallas de la app están en [Claude Design](https://claude.ai/artifact/WWzdnNx1HER2LceGdQJnFm).
Los cambios de interfaz parten ahí y después pasan al código. El enlace pide acceso.

## El workspace

```
mi-workspace/
  workspace.repos   una línea "<carpeta> <url>" por repo
  repos.sh          clone, pull y status, también sin la app
  CLAUDE.md         instrucciones compartidas para Claude
  api/  web/ ...    los repos, ignorados por el .gitignore
```

Los botones de clonar y de pull ejecutan `repos.sh` (o `workspace.sh`, si el workspace ya tiene
uno) en una pestaña. Abre solo workspaces en los que confíes: ese script corre en tu máquina.

## Atajos

| macOS | Linux | |
|---|---|---|
| ⌘T | Ctrl+Shift+T | Claude en la raíz del workspace |
| ⌘W | Ctrl+Shift+W | Cerrar la pestaña |
| ⌘1–9 | Ctrl+Shift+1–9 | Ir a una pestaña |
| Shift+Enter | Shift+Enter | Salto de línea en Claude |
| Shift + arrastrar | Shift + arrastrar | Seleccionar texto si el programa usa el mouse |

## Idiomas

La app parte en el idioma del sistema, o en inglés si no lo trae. Se cambia arriba a la derecha en el
inicio, o al pie de la barra lateral con un workspace abierto. La elección queda en tu computador.

Cada idioma es un archivo de `locales/`. Para agregar uno:

1. Copia `locales/es.json` con el código del idioma, por ejemplo `locales/pt.json`.
2. Traduce los textos, incluido `language.name`, que es el nombre que muestra el selector. Deja igual
   las claves y lo que va entre `%{` y `}`.
3. Corre `cargo test`: avisa si falta, sobra o quedó vacío algún texto.

Al compilar, el idioma aparece en el selector. Siguen solo en español `repos.sh`, con lo que escribe al
clonar y hacer pull, y los demás archivos de un workspace nuevo.

## Limitaciones conocidas

- Los emojis a color se ven como un recuadro.
- No funciona en Windows.

## Licencia

[GPL-3.0](LICENSE). Puedes usar, estudiar y modificar RepoDeck. Si distribuyes una versión, modificada
o no, debes entregar también su código fuente bajo esta misma licencia.
