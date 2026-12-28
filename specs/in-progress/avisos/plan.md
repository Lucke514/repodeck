<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Plan: Avisos

> Spec: [spec.md](./spec.md)
> Status: approved
> Last updated: 2026-12-28

## Approach

Tres piezas que se prueban por separado: la bandeja, que solo dibuja lo que la app ya sabe; una regla sin pantalla que decide qué avisar mirando los estados de los agentes; y un servicio por sistema que muestra, reemplaza y retira notificaciones. En Linux se habla con el servicio de notificaciones del escritorio y en macOS con el de Apple. Se descartó `osascript`, porque su clic no vuelve a RepoDeck (R4).

## Current state

- **Architecture**: capas `app → features → ui → services → core`, comprobadas por `tests/arquitectura.rs`. Lo que habla con el sistema va en `services/`.
- **In flight**: ramas revisadas el 2026-12-28. Parte de `feat/paleta`, que ya trae la lista ordenada de los que esperan. `feat/codex-antigravity` va a cambiar `src/features/settings.rs`: la sección de avisos va en un archivo propio y agrega ahí una llamada.
- `src/features/work/tabs.rs` — el botón «Todos los agentes»
- `src/features/work/session.rs` — el estado de cada agente y desde cuándo
- `src/features/verification.rs`, `src/features/work/checks.rs` — si quedan verificaciones y cómo terminaron
- `src/core/preferences.rs`, `src/services/storage/preferences.rs` — lo elegido en Ajustes
- `src/services/environment.rs` — lo que las pruebas reemplazan por uno de mentira

## Quality gates

| Gate | Command | Where | Baseline |
|---|---|---|---|
| Tests | `cargo test --no-fail-fast` con Git 2.54 o más nuevo en el PATH | `here` | 632 pasan, 0 fallan, 90 ignoradas |
| Lint | `cargo clippy --all-targets -- -D warnings` | `here` | 0 avisos |
| Format | `cargo fmt --check` | `here` | 0 archivos |
| Types | — Clippy compila todo en Linux; macOS se compila en «Revisión» | `here` | — |
| Pruebas en macOS y Linux | «Revisión», en el PR | `pipeline-only` | — |

**Base**: `feat/paleta`, y con ella `main` — rama propia `feat/avisos`

**Integration**: un PR, después del de la paleta, que fusiona el usuario; pide que «Revisión» pase en Linux y macOS. Los commits llevan 20 archivos como máximo y no llevan coautoría de IA.

**Task span**: — a task is claimed for at most 7 days

## Components

### C1 — La bandeja

- **Implements**: R6, R8, E7
- **Where**: `src/features/work/tray.rs`, `src/features/work/tabs.rs`, `locales/`
- **What**: la lista de A2 bajo «Todos los agentes», si alguien espera; si no, el botón lleva a la pantalla de hoy.
- **Reuses**: `overview::waiting_sessions`, `Popup`, `NavAction::{Select, ShowAll}`
- **Duplicates**: — none
- **Depends on**: —

### C2 — Qué avisar y cuándo

- **Implements**: R1, R2, R3, R5, E3, E4, E5, E6
- **Where**: `src/features/work/notices.rs`, `src/app/mod.rs`, `locales/`
- **What**: en cada cuadro compara el estado de cada agente con el anterior y pide mostrar o retirar. Espera 2 segundos antes de avisar que alguien espera, y a que acaben las verificaciones antes de avisar que terminó.
- **Reuses**: `Session::{reported, title, state, place}`, el resultado de `features/work/checks.rs`
- **Duplicates**: — none
- **Depends on**: C3

### C3 — Las notificaciones del sistema

- **Implements**: R1, R4, R5, E1, E2
- **Where**: `src/services/notices.rs`, `src/services/notices/linux.rs`, `src/services/notices/macos.rs`, `src/services/environment.rs`
- **What**: mostrar una por agente, reemplazarla, retirarla, saber cuál se pulsó y si el sistema las permite. Corre en su hilo y despierta a la ventana.
- **Reuses**: el orden de `services/task.rs`
- **Duplicates**: — none
- **Depends on**: —

### C4 — Ajustes

- **Implements**: R7, R8, E1, E2
- **Where**: `src/features/settings/notices.rs`, `src/features/settings.rs`, `src/core/preferences.rs`, `src/services/storage/preferences.rs`, `locales/`
- **What**: la sección de A3 y, si el sistema no las permite, el aviso de A4.
- **Reuses**: `style::{switch, checkbox, warned}`
- **Duplicates**: — none
- **Depends on**: C3

## Build order

1. C1
2. C3
3. C2, C4

## Data changes, delivery & dependencies

- **Data changes**: dos claves nuevas en las preferencias que la app guarda en el computador
- **Mechanism**: el guardado de `eframe`, por clave
- **Target**: disposable local — el guardado en memoria de las pruebas
- **Reversal**: volver a la versión anterior, que no las lee
- **Existing rows**: sin las claves, los avisos parten activados
- **Compatibility during rollout**: cada persona tiene una sola versión abierta
- **Data lifecycle**: borrar los datos de la app las borra

- **Delivery**: — ships with the normal release

- **Dependencies**: aprobadas por el usuario el 2026-12-28
  - `zbus` · directa · 5.19.0, la que ya trae `Cargo.lock` · R1, R4, R5 en Linux
  - `objc2-user-notifications` · new · 0.3.2, con las `objc2` y `block2` que ya usa `rfd` · R1, R4, R5 en macOS

## Risks

| Risk | Mitigation |
|---|---|
| macOS no permite avisos a una app sin firma de Apple | T3 lo prueba con el paquete real en un Mac antes de abrir el PR |
| En Wayland, el escritorio puede no dejar que la app pase al frente | El agente queda a la vista igual, y se documenta |
