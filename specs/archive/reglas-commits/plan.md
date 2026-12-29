<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Plan: Reglas de commits

> Spec: [spec.md](./spec.md)
> Status: implemented
> Last updated: 2026-12-28

## Approach

Cada terminal del workspace recibe por variables de entorno unos hooks de Git que llaman al mismo programa: `repodeck hook <evento>`. Ese modo no abre la ventana: lee las reglas aceptadas, revisa y termina con éxito o con un motivo. La lógica vive en `core/`, sin pantalla, y la usan por igual el hook, la revisión al terminar un agente y Configurar. Se eligió sobre reemplazar `core.hooksPath`, que rompe lefthook y pre-commit, y sobre un `git` propio en el `PATH`, que un agente evita sin querer al llamar a `/usr/bin/git`.

Las variables van siempre, haya reglas o no: así, activarlas rige también en lo que ya está abierto. Sin reglas aceptadas, el hook termina sin hacer nada.

## Current state

- **Architecture**: capas `app → features → ui → services → core`, comprobadas por `tests/arquitectura.rs`. La lógica sin pantalla va en `core/`; lo que habla con afuera, en `services/`.
- **In flight**: — sin otra función en curso; las ramas remotas ya están fusionadas.
- `src/services/terminal/mod.rs` — `Command::env` ya agrega variables. `Terminal::spawn` es el único lugar por donde pasa toda terminal, pero también la de iniciar sesión en GitHub, que no es del workspace.
- `src/services/agent/claude/mod.rs`, `src/services/draft_session.rs`, `src/features/work/workbench.rs` — los cinco lugares que abren algo del workspace: agente, asistente, terminal, script y programa.
- `src/core/config_file.rs`, `src/core/claude_settings/edit.rs` — leen y guardan JSON conservando comentarios, y detectan si el archivo cambió mientras se editaba.
- `src/features/panel/attribution.rs` — la sección que «Reglas» reemplaza; `panel/broken.rs` muestra la línea de un archivo mal escrito.
- `src/features/work/overview.rs`, `session.rs` — la fila de cada agente. `src/features/repo/detail.rs` — la confirmación con el foco en «Cancelar».
- `src/services/publish.rs`, `src/services/pull.rs` — lo que la app hace con Git no pasa por `Terminal::spawn`: queda fuera de las reglas sin hacer nada.

## Quality gates

| Gate | Command | Where | Baseline |
|---|---|---|---|
| Tests | `cargo test --config .github/pruebas.toml --locked` | `here` | 324 pasan, 0 fallan, 71 ignoradas (Git 2.54) |
| Lint | `cargo clippy --config .github/pruebas.toml --locked --workspace --all-targets -- -D warnings` | `here` | 0 avisos |
| Format | `cargo fmt --check` | `here` | 0 archivos por formatear |
| Types | `cargo check --locked --workspace` | `here` | 0 errores |
| Pruebas en macOS y Linux | «Revisión», en el PR | `pipeline-only` | — |

**Base**: `main` @ `6e22835` — rama propia de la función, `feat/reglas-commits`.

**Integration**: un PR a `main`, que fusiona el usuario; pide que «Revisión» pase en Linux y macOS. Los commits llevan 20 archivos como máximo y no llevan coautoría de IA.

**Task span**: — a task is claimed for at most 7 days

**Measurements**: `cargo test --release --test reglas tiempo -- --ignored --nocapture` → comportamiento nuevo, sin valor actual @ un commit de 20 archivos, mediana de 20 corridas con y sin reglas, en el entorno de desarrollo (E12)

## Components

### C1 — Las reglas y cómo se revisa un commit

- **Implements**: R3, R4, R5, R6, R7, E1, E3, E4, E5, E6
- **Where**: `src/core/rules/mod.rs` (tipos, valores por repo), `src/core/rules/check.rs` (revisión), `src/core/rules/signature.rs` (firmas de agentes)
- **What**: `Rules { shared, repos }` con las cuatro reglas opcionales. `for_repo(nombre)` une las del workspace con la excepción. `check(commit, rules) -> Vec<Broken>` recibe datos ya leídos (mensaje, cantidad de archivos, rama, si une ramas) y no llama a Git. `strip(mensaje)` quita las firmas de Claude Code, Codex y Antigravity.
- **Reuses**: `core/provider.rs` para nombrar agentes; — se buscó `Co-Authored` y `Generated with` en `src/`: no hay nada que lo haga
- **Duplicates**: — none
- **Depends on**: —

### C2 — El archivo compartido y las reglas aceptadas

- **Implements**: R1, R12, E8
- **Where**: `src/core/rules/file.rs`, `src/services/accepted_rules.rs`, `src/app/erase.rs`
- **What**: `.repodeck/rules.json` guarda las reglas del equipo, con las claves `signature`, `types`, `maxFiles`, `protectedBranches` (`main`, `workspace`, `others`) y `repos`, que repite las que cambian en cada repo. Las que rigen en este computador se guardan aparte, en la carpeta de datos de la app, con el idioma elegido. Si las del archivo significan otra cosa, quedan pendientes de aceptar. La primera vez se aceptan solas. Borrar los datos de la app también las borra.
- **Reuses**: `core/config_file.rs`, `core/claude_settings/edit.rs`, `services/storage::data_dir`
- **Duplicates**: — none
- **Depends on**: C1

### C3 — El modo `repodeck hook`

- **Implements**: R5, R6, R7, R8, E1, E2, E9, E11, E12
- **Where**: `src/services/git_hook.rs`, `src/main.rs`, `locales/`
- **What**: atiende `pre-commit`, `pre-merge-commit`, `commit-msg` y `pre-push`. Encuentra el repo por la carpeta común de Git, que sirve también para worktrees y submódulos. Al subir revisa solo los commits que ningún remoto conocido tiene, y las ramas de destino. Escribe el motivo en la salida de error y en el idioma de la app. Fuera de los repos del workspace no hace nada.
- **Reuses**: `core/git.rs` (`run`, sin red y con límite de tiempo), `core/i18n.rs`
- **Duplicates**: — none
- **Depends on**: C1, C2

### C4 — Las variables que recibe cada terminal

- **Implements**: R8, R9, R13, E9
- **Where**: `src/services/guard.rs`, `src/services/tools.rs`, `src/services/agent/mod.rs`, `src/services/agent/claude/mod.rs`, `src/services/draft_session.rs`, `src/features/work/workbench.rs`
- **What**: `Guard` agrega los cuatro hooks con `GIT_CONFIG_COUNT`, después de los que la persona ya tenga ahí, y la ruta de las reglas aceptadas. La ruta del programa se lee al abrir la app. Si el programa ya no está, el hook rechaza y explica qué hacer. Lee la versión de Git que ve la terminal y dice si alcanza.
- **Reuses**: `services/terminal::Command::env`, `services/tools.rs` para la versión, `services/update.rs::Channel` como modelo para la ruta del programa
- **Duplicates**: — none
- **Depends on**: C3

### C5 — La sección «Reglas»

- **Implements**: R2, R3, R12, R13, E5, E8
- **Where**: `src/features/panel/rules.rs`, `src/features/panel/attribution.rs`, `src/features/panel/mod.rs`, `src/features/work/sidebar.rs`, `locales/`
- **What**: activa, cambia y guarda las reglas y las excepciones por repo, según el diseño aprobado. Conserva lo de Atribución para los pull requests y el enlace a la sesión. Muestra un cambio externo para aceptarlo o rechazarlo, y el error de un archivo mal escrito.
- **Reuses**: `ui/style`, `panel/broken.rs`, la vista de diferencias de Sugerencias, el guardado de las demás secciones
- **Duplicates**: — none
- **Depends on**: C2, C4

### C6 — Lo que hizo cada agente

- **Implements**: R10, E7, E10
- **Where**: `src/core/rules/history.rs`, `src/features/work/session.rs`, `src/features/work/overview.rs`, `src/features/work/broken_commits.rs`
- **What**: cuando un agente termina, lee en segundo plano el registro de Git (`reflog`) de cada repo desde que se abrió. Ahí están los commits creados en ese computador, también los de `rebase` y `cherry-pick`, y no los que llegaron con un pull. Revisa con C1 los que siguen en alguna rama y muestra los que no cumplen.
- **Reuses**: `core/git.rs`, `services/task.rs`, C1
- **Duplicates**: — none
- **Depends on**: C1, C2

### C7 — Deshacer sin perder los cambios

- **Implements**: R11, E10
- **Where**: `src/services/undo_commits.rs`, `src/features/work/broken_commits.rs`, `src/features/work/dialog.rs`
- **What**: mueve la rama al commit anterior con `git reset --soft`. Antes comprueba otra vez que son los últimos, que no están en ningún remoto, que la rama no avanzó y que no hay un merge o rebase a medias.
- **Reuses**: la confirmación de `features/repo/detail.rs`, `core/review.rs` para saber si hay una operación a medias
- **Duplicates**: — none
- **Depends on**: C6

## Build order

1. C1
2. C2
3. C3
4. C4
5. C5 y C6
6. C7

## Data changes, delivery & dependencies

- **Data changes**: — none. Los dos archivos son nuevos, y sin ellos todo funciona como hoy. La clave `attribution` de Claude Code no cambia.
- **Delivery**: — ships with the normal release
- **Dependencies**: — none nuevas en la app. Git 2.54 lo instala la persona (R13).

## Risks

| Risk | Mitigation |
|---|---|
| El computador de quien colabora trae un Git anterior a 2.54 | Las máquinas de GitHub ya traen 2.55 o más nuevo (revisado el 2026-12-28). Las pruebas que lo necesitan fallan con un mensaje claro: no se omiten |
| Un agente llama a otro Git del computador, más viejo que el de la terminal | Ese commit no pasa por el hook, pero C6 lo muestra. Queda escrito en la documentación |
| `commit --amend` no le dice al hook cuántos archivos tendrá el commit final | La subida cuenta los del commit ya hecho |
| Una firma nueva de un agente no se reconoce | Las firmas están en una sola lista con pruebas; sumar una es una línea |
| Un agente que filtra las variables cuyo nombre contiene `KEY` perdería las de `GIT_CONFIG_KEY_n` | Claude Code no lo hace. Se comprueba con Codex en su etapa; C6 muestra igual esos commits |
| El hook atrasa cada commit | Se mide (E12) y no usa la red |
| `rebase` de muchos commits o un repo enorme al subir | Solo se leen los commits que el remoto no tiene, en una sola llamada a Git |
