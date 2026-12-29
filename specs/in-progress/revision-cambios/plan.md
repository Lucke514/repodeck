<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Plan: Revisión de cambios

> Spec: [spec.md](./spec.md)
> Status: approved
> Last updated: 2026-12-28

## Approach

Cada repo se lee con lo mismo que ya usa su vista, en otro hilo, y la pantalla junta las respuestas. Los comentarios viven en el workspace abierto, con el texto de su línea, y eso permite seguirla cuando el archivo cambia. El dibujo del código de la vista de un repo se comparte, para que las dos digan lo mismo. Se descartó un lector propio de `git diff`, que habría que mantener igual al que existe.

## Current state

- **Architecture**: capas `app → features → ui → services → core`, comprobadas por `tests/arquitectura.rs`. Lo que se ve de un workspace es una variante de `View`.
- **In flight**: ramas revisadas el 2026-12-28. Parte de `feat/paleta`, que trae `feat/verificaciones-agente`. `feat/avisos` también cambia `workbench.rs` y `locales/`, en otras líneas. `feat/codex-antigravity` toca `desk.rs` y `sidebar.rs`: aquí se cambian pocas líneas de esos archivos.
- `src/core/review.rs` — lee los cambios de un repo y el código de un archivo
- `src/features/repo/detail/changes.rs` — dibuja la lista y el código de un repo
- `src/services/pool.rs` — reparte lecturas entre pocos hilos
- `src/core/checks.rs` — quita los `@` y delimita texto ajeno
- `src/features/work/check_results.rs` — cuándo no se le puede enviar algo a un agente
- `src/features/work/closing.rs` — las preguntas antes de cerrar

## Quality gates

| Gate | Command | Where | Baseline |
|---|---|---|---|
| Tests | `cargo test --no-fail-fast` con Git 2.54 o más nuevo en el PATH | `here` | 0 fallan |
| Lint | `cargo clippy --all-targets -- -D warnings` | `here` | 0 avisos |
| Format | `cargo fmt --check` | `here` | 0 archivos |
| Types | — Clippy compila todo | `here` | — |
| Pruebas en macOS y Linux | «Revisión», en el PR | `pipeline-only` | — |

**Base**: `feat/paleta`, y con ella `main` — rama propia `feat/revision-cambios`

**Integration**: un PR, después del de la paleta, que fusiona el usuario; pide que «Revisión» pase en Linux y macOS. Los commits llevan 20 archivos como máximo y no llevan coautoría de IA.

**Task span**: — a task is claimed for at most 7 days

**Measurements**: `cargo test --release --test revision -- --ignored --nocapture cuadro` → new behavior — no current value @ 20 repos y 500 archivos, mediana y p95 en el contenedor

## Components

### C1 — Los comentarios y el mensaje

- **Implements**: R7, E3, E6
- **Where**: `src/core/comments.rs`, `src/core/quote.rs`, `locales/`
- **What**: un comentario con su repo, archivo, línea y texto; cómo seguir su línea cuando el archivo cambia; y el mensaje para el agente.
- **Reuses**: `without_mentions`, `fenced` y `visible` de `core/checks.rs`, que pasan a `core/quote.rs` para compartirse
- **Duplicates**: — none
- **Depends on**: —

### C2 — Leer los cambios de todos los repos

- **Implements**: R2, R3, E1, E2
- **Where**: `src/services/changes_reader.rs`
- **What**: pide cada repo clonado en otro hilo, conserva lo anterior mientras relee y entrega el código del archivo elegido.
- **Reuses**: `core::review::read`, `services/pool.rs`
- **Duplicates**: — none
- **Depends on**: —

### C3 — La pantalla

- **Implements**: R1, R2, R3, R4, R5, R9, E1, E2, E3, E7, E8
- **Where**: `src/features/work/review.rs`, `src/features/repo/detail/changes.rs`, `src/features/work/sidebar.rs`, `src/features/work/desk.rs`, `src/features/work/screen.rs`, `locales/`
- **What**: la fila «Cambios», la lista por repo, el código con sus comentarios y la lista del pie, según C1 a C3 de «Propuestas».
- **Reuses**: el dibujo de una línea, `style::{card, trailing}`
- **Duplicates**: — none
- **Depends on**: C1, C2

### C4 — Elegir el agente y enviar

- **Implements**: R6, R7, E4, E5
- **Where**: `src/features/work/review.rs`, `src/features/work/workbench.rs`, `src/features/action.rs`
- **What**: el agente elegido, por qué no se puede enviar y el envío. Los comentarios se borran cuando el agente los recibe.
- **Reuses**: `Session::reported`, `agent.say`, `agent.is_input_empty`, `Start::Draft`
- **Duplicates**: — none
- **Depends on**: C1, C3

### C5 — Preguntar antes de perderlos

- **Implements**: R8
- **Where**: `src/features/work/closing.rs`, `src/app/dispatch.rs`, `src/app/overlays.rs`
- **What**: la pregunta de C8 al cerrar el workspace o la app con comentarios sin enviar.
- **Reuses**: `closing::dialog`
- **Duplicates**: — none
- **Depends on**: C3

## Build order

1. C1, C2
2. C3
3. C4
4. C5

## Data changes, delivery & dependencies

- **Data changes**: — none: los comentarios no se guardan en disco

- **Delivery**: — ships with the normal release

- **Dependencies**: — none

## Risks

| Risk | Mitigation |
|---|---|
| Releer 20 repos cada pocos segundos gasta procesador | Pocos hilos, solo con la pantalla abierta y sin releer uno que aún no responde |
| El texto de una línea trae instrucciones para el agente | Va delimitado como dato y sin `@`, y la persona pulsa el envío |
| Cambiar el dibujo compartido altera la vista de un repo | Sus pruebas y capturas actuales deben pasar sin cambios |
