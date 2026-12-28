<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Plan: Paleta de comandos

> Spec: [spec.md](./spec.md)
> Status: approved
> Last updated: 2026-12-28

## Approach

La paleta es otra ventana de la app (`Overlay`), que arma sus filas en cada cuadro con los workspaces abiertos y entrega las mismas `Action` que ya usan los botones. Así lo que cambia mientras está abierta se ve al momento y ninguna acción se programa dos veces. La búsqueda va aparte, sin pantalla. Se eligió sobre un índice propio, que habría que mantener al día.

## Current state

- **Architecture**: capas `app → features → ui → services → core`, comprobadas por `tests/arquitectura.rs`. Una ventana sobre todo es una variante de `Overlay` (`docs/arquitectura.md` → «Dónde va una pantalla nueva»).
- **In flight**: ramas revisadas el 2026-12-28. `feat/verificaciones-agente` es la base de esta rama. `feat/codex-antigravity` toca `locales/` y, según su plan, `src/features/work/{workbench,desk,sidebar}.rs`: aquí se cambian pocas líneas de esos archivos.
- `src/app/overlays.rs` — una ventana a la vez; se suma la paleta
- `src/app/mod.rs` — `interactive` dice cuándo rigen los atajos; el de la paleta rige también en el inicio
- `src/features/work/workbench.rs` — sabe qué está a la vista; se suma lo último visto
- `src/features/action.rs`, `src/features/repo/detail.rs` — Pull solo se puede pedir desde la vista del repo; se suma una acción

## Quality gates

| Gate | Command | Where | Baseline |
|---|---|---|---|
| Tests | `cargo test --no-fail-fast` con Git 2.54 o más nuevo en el PATH | `here` | 612 pasan, 0 fallan, 89 ignoradas |
| Lint | `cargo clippy --all-targets -- -D warnings` | `here` | 0 avisos |
| Format | `cargo fmt --check` | `here` | 0 archivos |
| Types | — Clippy compila todo | `here` | — |
| Pruebas en macOS y Linux | «Revisión», en el PR | `pipeline-only` | — |

**Base**: `feat/verificaciones-agente` @ `d570595` — rama propia `feat/paleta`

**Integration**: un PR, que fusiona el usuario; pide que «Revisión» pase en Linux y macOS. Los commits llevan 20 archivos como máximo y no llevan coautoría de IA.

**Task span**: — a task is claimed for at most 7 days

**Measurements**: `cargo test --release --lib core::palette -- --ignored --nocapture` → new behavior — no current value @ 500 entradas, 200 búsquedas, mediana y p95 en el contenedor

## Components

### C1 — La búsqueda

- **Implements**: R4, E6
- **Where**: `src/core/palette.rs`
- **What**: recibe lo escrito y las filas (grupo, nombre y las palabras de su repo y su workspace) y entrega las que coinciden, en orden, con los tramos que se destacan. Compara sin mayúsculas ni tildes, y los tramos calzan con el texto original.
- **Reuses**: — searched `fold`, `to_lowercase`, los buscadores de repos y conversaciones; ninguno ignora tildes ni entrega tramos
- **Duplicates**: — none
- **Depends on**: —

### C2 — La ventana

- **Implements**: R2, R3, R4, R7, E1, E3, E7
- **Where**: `src/features/palette.rs`, `locales/es.json`, `locales/en.json`
- **What**: el buscador, los grupos, las filas con su ícono, detalle y atajo, y el pie con las teclas, según B1 a B3. Entrega las acciones de la fila elegida. La elegida se recuerda por lo que es, no por su número.
- **Reuses**: `style::modal`, `ui/icons.rs`, `Session::{title,state,icon,place}`, `Desk::branch`
- **Duplicates**: — none
- **Depends on**: C1

### C3 — Abrirla y hacer lo elegido

- **Implements**: R1, R3, R5, R6, E2, E4, E5
- **Where**: `src/app/mod.rs`, `src/app/overlays.rs`, `src/app/dispatch.rs`, `src/features/action.rs`, `src/features/work/workbench.rs`, `src/features/repo/detail.rs`
- **What**: el atajo, que se consume antes que la terminal y los cuadros de texto; el foco que vuelve al cerrar; lo último visto; y Pull de un repo como acción. Lo de otro workspace primero lo muestra y después actúa.
- **Reuses**: `NavAction::Show`, `ViewAction::ShowRepo`, `Workbench::may_leave`, el orden de `App::return_focus`
- **Duplicates**: — none
- **Depends on**: C2

## Build order

1. C1
2. C2
3. C3

## Data changes, delivery & dependencies

- **Data changes**: — none
- **Delivery**: — ships with the normal release
- **Dependencies**: — none

## Risks

| Risk | Mitigation |
|---|---|
| El atajo llega también a la terminal | Se consume en `App::ui` antes de dibujarla, y una prueba mira lo que recibió |
| `feat/codex-antigravity` cambia `workbench.rs` a la vez | Lo nuevo va en funciones propias y se integra al llegar a `main` |
