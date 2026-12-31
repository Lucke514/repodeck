<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Plan: Seguir con otro agente

> Spec: [spec.md](./spec.md)
> Status: approved
> Last updated: 2026-12-30

## Approach

Pasar un trabajo es abrir un agente nuevo con un mensaje que RepoDeck arma y la persona revisa. No hay un formato común entre los tres programas, así que no se convierte la conversación de uno a la del otro. La ventana reusa el formulario de «Nuevo agente», y el límite se reconoce con lo que cada programa ya informa, sin pedirle a la persona que acepte hooks.

## Current state

- **Architecture**: capas `app → features → ui → services → core`, comprobadas por `tests/arquitectura.rs`. `docs/arquitectura.md` dice dónde va cada parte.
- **In flight**: ramas remotas revisadas el 2026-12-29. `feat/codex-antigravity` (PR 16) y `feat/actualizar-agentes` (PR 21) tocan `src/services/agent/`, `src/features/work/` y `locales/`. Esta rama parte de la segunda, sin editarlas, y suma sus cambios con merge.
- `src/services/agent/claude/mod.rs` — `EVENTS` no incluye `StopFailure`.
- `src/services/agent/mod.rs` — `Activity::Cut` reúne todos los cortes; `reason()` ya entrega el mensaje de Claude Code. `opening()` guarda el primer pedido de Codex y Antigravity.
- `src/services/agent_status.rs` — deja pasar solo los datos que se usan de Antigravity; `quota` no está.
- `src/features/work/agent.rs` — `ended()` dibuja la barra de un agente que ya no sigue.
- `src/features/work/new_agent.rs` — `Form` reúne las tarjetas, el motivo, los ajustes y los avisos de cada agente.
- `src/features/work/closing.rs` — `restart()` pregunta cómo reiniciar, con dos opciones.
- `src/core/recommendation.rs` — `recommend()` recibe el estado de cada agente: dejar uno fuera no cambia su orden.

## Quality gates

| Gate | Command | Where | Baseline |
|---|---|---|---|
| Tests | `cargo test --config .github/pruebas.toml --locked --no-fail-fast` | `here` | 892 pasan, 0 fallan, 101 ignoradas, 2026-12-30 |
| Lint | `cargo clippy --config .github/pruebas.toml --locked --workspace --all-targets -- -D warnings` | `here` | sin avisos, 2026-12-30 |
| Format | `cargo fmt --check` | `here` | sin cambios, 2026-12-30 |
| Pruebas en macOS y Linux | «Revisión», en el PR | `pipeline-only` | — |

**Base**: `c6ea038`, que reúne `feat/actualizar-agentes` y `main` del 2026-12-30

**Integration**: un PR a `main`, después del 16 y el 21, que fusiona el usuario; pide que «Revisión» pase en Linux y macOS. Se abre cuando esos dos estén en `main`, para gastar una sola corrida. Commits de 20 archivos como máximo y sin coautoría de IA.

**Task span**: — a task is claimed for at most 7 days

**Measurements**: `cargo test the_message_fits` → new behavior — no current value @ una conversación de 1 MB en memoria (R4, 20.000 caracteres)

## Components

### C1 — Reconocer el límite

- **Implements**: R1, R8, E3
- **Where**: `src/services/agent/mod.rs`, `src/services/agent/claude/mod.rs`, `src/services/agent/codex/mod.rs`, `src/services/agent/antigravity/mod.rs`, `src/services/agent_status.rs`, `src/features/work/{session,notices}.rs`
- **What**: `Session::limit()` entrega el mensaje del límite, o nada. `Activity` no cambia, así que lo que ya depende de `Cut` sigue igual. Claude Code: `StopFailure` con `rate_limit` o `billing_error`. Codex: `state=error` y el texto de límite en la pantalla. Antigravity: `state=error` y una cuota en cero en su línea de estado, solo si T1 lo confirma. Se borra cuando vuelve a trabajar.
- **Reuses**: `Hooks`, `Notice`, `Terminal::report`, `Terminal::text`, `Session::reason`, `News::Cut`
- **Duplicates**: — none
- **Depends on**: —

### C2 — Armar el mensaje

- **Implements**: R4, E2
- **Where**: `src/core/handoff.rs` (nuevo)
- **What**: función pura que recibe el agente anterior, si llegó a su límite, los pedidos, la última respuesta y los archivos por repo, y entrega el texto. Aplica el máximo y dice qué quitó.
- **Reuses**: `core::quote::{clean, without_mentions, fenced, visible}`, `core::transcript::Block`, `core::review::read` para los nombres de archivo
- **Duplicates**: — none
- **Depends on**: —

### C3 — La ventana

- **Implements**: R3, R5, R9, E1, E2, E6, E7
- **Where**: `src/features/work/continue_with.rs` (nuevo), `src/features/work/new_agent.rs`, `src/features/work/dialog.rs`, `src/ui/`, `locales/`
- **What**: las tarjetas, el motivo, los ajustes y el aviso de `CLAUDE.md` salen de «Nuevo agente», que los comparte. Se suman el mensaje editable, de dónde sale y qué pasa con el anterior. Los archivos se leen en un `Task`, sin detener la ventana.
- **Reuses**: `new_agent::Form`, `recommendation::recommend`, `style::modal`, `style::scroll_in_modal`, `style::state_card`
- **Duplicates**: — none
- **Depends on**: C1, C2

### C4 — El cambio de agente

- **Implements**: R6, R7, E4, E5
- **Where**: `src/features/action.rs`, `src/features/work/workbench.rs`, `src/services/agent/mod.rs`
- **What**: una acción nueva detiene el anterior, espera a que termine, abre el otro en la misma carpeta y ocupa su lugar en la lista. `Start::New` acepta un título, para que la conversación conserve el del trabajo. Si no se abre, la fila anterior queda como está, para retomar.
- **Reuses**: `Terminal::stop` y `Stopping`, `AgentAction::StartAgent`, `Conversations::note`
- **Duplicates**: — none
- **Depends on**: C3

### C5 — Las entradas

- **Implements**: R1, R2, R8, R10
- **Where**: `src/features/work/{agent,closing,session,notices}.rs`, `locales/`
- **What**: la barra con el límite y su acción principal, la tercera opción de «Reiniciar», y los textos de la fila y del aviso.
- **Reuses**: `agent::ended`, `closing::restart`, `style::option`
- **Duplicates**: — none
- **Depends on**: C1, C3

## Build order

1. C1, C2 (parallel)
2. C3
3. C4, después C5

## Data changes, delivery & dependencies

- **Data changes**: — none
- **Delivery**: — ships with the normal release
- **Dependencies**: — none

## Risks

| Risk | Mitigation |
|---|---|
| Con una cuenta de claude.ai, Claude Code informa otra cosa mientras espera el cupo | T1 lo mira con una cuenta real. Si no se reconoce, queda «Se cortó» y R10 |
| Codex cambia el texto de su límite | Solo se busca con `state=error`; si no calza, queda «Se cortó» |
| El mensaje lleva algo privado a otro servicio | Se ve completo y se edita; no lleva contenido de archivos ni salida de comandos |
| Lo citado trae instrucciones para el otro agente | Va delimitado y sin `@`, y la persona pulsa el envío |
| Los PR 16 y 21 cambian los mismos archivos | Se suman con merge antes de cada tarea de `src/features/work/` |
