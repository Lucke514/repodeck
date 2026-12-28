<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Plan: Codex y Antigravity

> Spec: [spec.md](./spec.md)
> Status: approved
> Last updated: 2026-12-28

## Approach

Codex y Antigravity entran por la conexión que ya usa Claude Code: cada programa corre sin modificar en su terminal, y `services/agent/` traduce lo que informa a la sesión común. El estado llega por OSC 7501, que la terminal de RepoDeck ya entiende, así que no hace falta pedirle a la persona que acepte hooks. Se eligió sobre leer los archivos de conversación de cada programa, cuyo formato puede cambiar, y sobre controlarlos por un servidor propio, que dejaría de mostrar el programa real.

La recomendación se calcula con la lista de conversaciones que la app ya guarda: no hay datos nuevos que configurar. Las conversaciones de Codex y Antigravity se guardan bajo un nombre nuevo, aparte de las de Claude Code, para que una versión anterior de RepoDeck no pierda ninguna.

## Current state

- **Architecture**: capas `app → features → ui → services → core`, comprobadas por `tests/arquitectura.rs`. `docs/arquitectura.md` → «Dónde va un agente nuevo» dice dónde va cada parte.
- **In flight**: ramas remotas revisadas el 2026-12-28. `feat/verificaciones-agente` sigue en curso en otra sesión y cambia archivos que esta función también toca: `src/services/agent/mod.rs`, `src/services/guard.rs`, `src/services/tools.rs`, `src/services/terminal/mod.rs`, `src/features/work/{agent,desk,overview,session,sidebar,workbench}.rs`, `src/app/mod.rs` y `locales/`. El código parte cuando esa rama esté en `main`. T1, T2 y T3 no tocan `src/` y pueden ir antes.
- `src/core/provider.rs` — `Provider` tiene una sola variante. Sumar otra hace que el compilador señale cada `match`.
- `src/core/conversations.rs`, `src/services/storage/conversations.rs` — la lista se lee completa o no se lee; un agente desconocido la vacía y al guardar se borra.
- `src/services/agent/mod.rs` — `Session` ya es común y `Link` separa lo propio de cada programa. Supone que el identificador se conoce al abrir.
- `src/services/agent/options.rs` — modelos, esfuerzos y permisos son listas fijas por agente.
- `src/services/agent/claude/status_line.rs` — pone una línea de estado solo para la sesión y conserva la de la persona.
- `src/services/tools.rs` — `Tool::ALL` exige Claude Code, y la bienvenida no deja seguir si falta.
- `src/features/work/new_agent.rs`, `desk.rs`, `src/app/home.rs`, `src/features/repo/detail.rs` — usan `Provider::default()`.
- `src/core/rules/signature.rs` — ya reconoce las firmas de Codex y Antigravity.

## Quality gates

| Gate | Command | Where | Baseline |
|---|---|---|---|
| Tests | `cargo test --config .github/pruebas.toml --locked --no-fail-fast` | `here` | not measured — se mide al empezar, sobre la base definitiva |
| Lint | `cargo clippy --config .github/pruebas.toml --locked --workspace --all-targets -- -D warnings` | `here` | not measured — se mide al empezar |
| Format | `cargo fmt --check` | `here` | not measured — se mide al empezar |
| Types | `cargo check --locked --workspace` | `here` | not measured — se mide al empezar |
| Pruebas en macOS y Linux | «Revisión», en el PR | `pipeline-only` | — |

**Base**: `main` @ se anota al empezar, con `feat/verificaciones-agente` ya fusionada — rama propia `feat/codex-antigravity`.

**Integration**: un PR a `main`, que fusiona el usuario; pide que «Revisión» pase en Linux y macOS. Los commits llevan 20 archivos como máximo y no llevan coautoría de IA. Un solo PR, para que no se publique una versión que ofrezca un agente a medias.

**Task span**: — a task is claimed for at most 7 days

## Components

### C1 — Las conversaciones de cualquier agente

- **Implements**: R6, R7
- **Where**: `src/core/provider.rs`, `src/core/conversations.rs`, `src/services/storage/conversations.rs`, `src/services/storage/mod.rs`
- **What**: `conversations` sigue guardando solo las de Claude Code, igual que hoy. Una clave nueva, `agent_conversations`, guarda las demás con el agente como texto (`codex`, `antigravity`). Al leer, las de un agente desconocido quedan aparte, no se ofrecen y se vuelven a guardar tal cual. Una entrada que no se entiende no arrastra a las demás.
- **Reuses**: `Conversations::note`, `forget`, `of_folder`, `of_workspace`; `eframe::get_value` y `set_value`
- **Duplicates**: — none
- **Depends on**: —

### C2 — La sesión común, sin suponer Claude Code

- **Implements**: R2, R5, R9, E4, E9
- **Where**: `src/services/agent/mod.rs`, `src/services/agent/options.rs`, `src/services/terminal/signals.rs`
- **What**: el identificador pasa a ser opcional hasta que el programa lo informe; mientras falte, la conversación no se guarda ni se ofrece retomar. Los modelos y sus esfuerzos pueden venir del programa, y si no responde queda solo «El de siempre». `state=clear` borra el estado informado. Una versión que no informa queda «Abierta», sin inventar.
- **Reuses**: `Link`, `Notice`, `Facts`, `Activity`, `Options`, `services/task.rs`
- **Duplicates**: — none
- **Depends on**: —

### C3 — Codex

- **Implements**: R1, R2, R5, R6, R8, E4, E5, E6, E7, E8, E9
- **Where**: `src/services/agent/codex/mod.rs`, `src/services/agent/codex/options.rs`
- **What**: abre `codex --no-daemon -C <carpeta>` con el pedido, y `codex resume <id>` con las mismas opciones para retomar. Sin `--no-daemon`, un servidor ya abierto podría correr los comandos sin las variables de RepoDeck. Permisos: «Pregunta antes» usa `-s read-only -a on-request`; «Acepta ediciones», `-s workspace-write -a on-request`; «Automático», `--approve-for-me`. La explicación de cada uno es propia de Codex, porque con el segundo también corre comandos dentro de la carpeta sin preguntar. No hay modo plan, y `danger-full-access` nunca se ofrece. Con `-c`, solo para la sesión, pide el identificador en el título de la terminal y define una por una las variables de RepoDeck para los comandos, aunque la persona filtre las que llevan `KEY`. Si el título llega recortado, el identificador se completa con el nombre del archivo de la conversación, sin leer su contenido.
- **Reuses**: `services/guard.rs::variables`, `Terminal::title`, el pedido copiado de `Session::take_refused_draft`
- **Duplicates**: — none
- **Depends on**: C2

### C4 — Antigravity

- **Implements**: R1, R2, R5, R6, R8, E4, E5, E6, E7, E8, E9
- **Where**: `src/services/agent/antigravity/mod.rs`, `src/services/agent/antigravity/options.rs`, `src/services/agent_status.rs`, `src/main.rs`
- **What**: abre `agy --no-server -i <pedido>` y retoma con `agy --no-server --conversation <id>`, por el mismo motivo que en Codex. `--settings` le pone, solo en esa sesión, una línea de estado que entrega el identificador, el título, el modelo y el contexto usado. Esos datos traen también el correo de la cuenta: los recibe `repodeck status`, un modo sin ventana que guarda solo los campos necesarios y descarta el resto antes de escribir nada. La línea de estado de la persona se conserva.
- **Reuses**: el orden de `src/services/agent/claude/status_line.rs` y el modo sin ventana de `repodeck hook` en `src/main.rs`
- **Duplicates**: — none; la carpeta temporal y la línea de la persona se sacan de `claude/status_line.rs` a una parte común
- **Depends on**: C2

### C5 — Qué agente está listo

- **Implements**: R3, R10, E1, E3, E4
- **Where**: `src/services/agent/readiness.rs`, `src/services/tools.rs`
- **What**: `Readiness` es listo, sin instalar, sin sesión, versión antigua o no se pudo comprobar, con el motivo. Pregunta con `claude auth status`, `codex login status` y `agy login --status`, en segundo plano y con límite de tiempo, y usa solo el código de salida: lo que escriben no se guarda ni se muestra. `Tool::ALL` pasa a exigir Git y GitHub CLI, más al menos un agente.
- **Reuses**: `Tools::run`, `probe`, `install_url`, `services/task.rs`
- **Duplicates**: — none
- **Depends on**: —

### C6 — La recomendación

- **Implements**: R4, E1, E2, E3
- **Where**: `src/core/recommendation.rs`
- **What**: función sin pantalla que recibe las conversaciones, el lugar y qué agentes están listos, y entrega el agente con su motivo, o ninguno. Orden: último del repo, último del workspace, Claude Code, Codex, Antigravity. Uno que no se pudo comprobar solo se recomienda si no hay otro listo.
- **Reuses**: `Conversations::of_folder`, `of_workspace`
- **Duplicates**: — none
- **Depends on**: C1

### C7 — «Nuevo agente»

- **Implements**: R2, R4, R11, E1, E2, E8
- **Where**: `src/features/work/new_agent.rs`, `src/features/work/desk.rs`, `src/features/work/workbench.rs`, `src/features/work/settings.rs`, `src/app/home.rs`, `src/features/repo/detail.rs`, `locales/`
- **What**: el selector de agente con el recomendado elegido y su motivo, los ajustes de cada agente y el aviso de `CLAUDE.md`, según el diseño aprobado. Cambiar de agente borra lo elegido del anterior. Los botones que piden algo «con Claude» siguen con Claude Code.
- **Reuses**: `ui/style`, `pick` y los selectores de `new_agent.rs`
- **Duplicates**: — none
- **Depends on**: C3, C4, C5, C6

### C8 — Ajustes, la bienvenida y lo que necesita Claude Code

- **Implements**: R3, R10, E1, E3, E4
- **Where**: `src/features/settings.rs`, `src/features/settings/agents.rs`, `src/features/welcome.rs`, `src/features/panel/studio/talk.rs`, `src/features/repo/detail/notices.rs`, `src/features/specs.rs`, `src/features/home/card.rs`, `locales/`
- **What**: la sección «Agentes» de Ajustes, con «Iniciar sesión» en una terminal que corre el inicio del propio programa. La bienvenida pide al menos uno. Lo que solo funciona con Claude Code lo dice y enlaza a su instalación antes de abrirse.
- **Reuses**: `welcome::tool_name`, `say_missing`, `services/terminal`, el orden de `ui/signin.rs`
- **Duplicates**: — none
- **Depends on**: C5

### C9 — La fila, la terminal y los textos

- **Implements**: R5, R6, R9, E3, E5, E6
- **Where**: `src/features/work/session.rs`, `src/features/work/agent.rs`, `src/features/work/conversation.rs`, `src/features/work/dialog.rs`, `src/features/work/new_agent.rs`, `src/features/repo/detail/history.rs`, `locales/`
- **What**: cada texto de sesión recibe el nombre de su agente. Una sesión de Codex o Antigravity muestra su terminal, sin la vista de conversación. Cada conversación guardada dice de qué agente es. Si el agente ya no la tiene, se ofrece una nueva con el mismo.
- **Reuses**: `Provider::name`, `Session::is_forgotten`, `conversation_row`
- **Duplicates**: — none
- **Depends on**: C2

## Build order

1. Comprobar los programas reales y aprobar el diseño (T1, T2 y T3), sin tocar `src/`
2. C1, C2, C5
3. C3, C4, C6
4. C9
5. C7, C8

## Data changes, delivery & dependencies

- **Data changes**: una clave nueva, `agent_conversations`, en los datos que la app guarda en el computador
- **Mechanism**: el guardado de `eframe`, por clave; el proyecto no usa migraciones
- **Target**: disposable local — el guardado en memoria de las pruebas y una carpeta temporal
- **Reversal**: volver a la versión anterior. Esa versión lee `conversations` como siempre y no toca la clave nueva, así que al actualizar otra vez vuelven todas
- **Existing rows**: nada que hacer; las guardadas son de Claude Code y siguen en su lugar
- **Required data**: — ninguno
- **Compatibility during rollout**: cada persona tiene una sola versión abierta; las dos direcciones se prueban en T4
- **Volume**: 500 conversaciones como máximo entre las dos claves
- **Data integrity**: una prueba guarda, lee con la forma anterior, vuelve a leer con la nueva y compara que estén todas
- **Data lifecycle**: borrar los datos de la app borra también la clave nueva, y `keys_left` la revisa

- **Delivery**: — ships with the normal release

- **Dependencies**: ninguna nueva en el código. En ejecución, dos programas que instala la persona:
  - `codex` · new · 0.180.0 o más nuevo, el que se probó · R1
  - `agy` · new · 1.6.4 o más nuevo, el que se probó · R1
  - **Stand-ins**: las pruebas automáticas usan un `codex` y un `agy` de mentira, como ya se hace con `claude`. T1 y T2 dejan escrito lo que respondió cada programa real, y `tests/agentes_reales.rs`, que se corre a mano antes de cada entrega, comprueba que siga igual. No corre en GitHub, porque necesita una cuenta.

## Risks

| Risk | Mitigation |
|---|---|
| Antigravity no hace lo que dice su documentación | T1 y T2 lo comprueban antes de escribir código. Lo que no se cumpla vuelve a la spec |
| La línea de estado de Antigravity entrega el correo de la cuenta y R3 dice que RepoDeck no lo lee | `repodeck status` lo descarta sin guardarlo ni mostrarlo, y una prueba lo comprueba. Si OSC 7501 u otra vía entrega el identificador, se prefiere esa en T2 |
| Codex marca `-c` como «Deprecated» | Se usa solo para el identificador y las variables. Si deja de existir, Codex abre igual y la app dice que no podrá retomar o que las reglas pueden no regir |
| `codex debug models` cambia o falta | Queda «El de siempre», que usa lo que la persona tiene en Codex |
| La persona ya define variables en su configuración de Codex | Comprobado en T1: definidas una por una, las suyas se conservan |
| Dos sesiones de Codex abiertas a la vez en el mismo repo | El identificador sale del título de cada terminal; el nombre del archivo solo lo completa |
| `feat/verificaciones-agente` tarda en llegar a `main` | T1, T2 y T3 no dependen de ella; el resto espera, para no resolver dos veces los mismos conflictos |
