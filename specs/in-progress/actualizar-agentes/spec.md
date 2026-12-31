<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Spec: Actualizar los agentes

> Status: approved
> Owner: Lucas Gonzalez
> Sign-off: — the session's user holds all of these
> Tracking: — this project tracks work in the repo only
> Last updated: 2026-12-29

## Objective

Desde RepoDeck se puede actualizar Claude Code, Codex y Antigravity con un botón. Hoy la app dice qué versión hace falta, pero manda a una página web: la persona tiene que saber cómo instaló cada programa y salir a una terminal.

## Users & scenarios

- **Quien tiene un agente antiguo**: cuando RepoDeck me dice que mi Codex no informa su estado, quiero actualizarlo ahí mismo.
- **Quien quiere estar al día**: quiero ver qué versión tengo de cada agente y actualizarla sin recordar tres comandos.
- **Surfaces**: UI (la sección «Agentes» de Ajustes y el aviso de versión antigua en la pantalla de trabajo).
- **Sensitive ground**: none touched

## Requirements

- **R1** — La sección «Agentes» de Ajustes muestra la versión instalada de cada agente y el botón «Actualizar».
  - Given Codex 0.158.0 instalado, when abro Ajustes, then su fila dice «0.158.0» y ofrece «Actualizar».
  - Given un agente instalado y sin sesión, then ofrece «Iniciar sesión» y también «Actualizar».
  - Given un agente sin instalar, then no ofrece «Actualizar» y sigue ofreciendo «Cómo instalarlo».
- **R2** — «Actualizar» corre el actualizador del propio programa, `claude update`, `codex update` o `agy update`, en una terminal dentro de Ajustes.
  - Given Codex instalado con npm o con Homebrew, when pulso «Actualizar», then corre `codex update`, y es Codex quien decide cómo actualizarse.
  - Given que el programa pide algo, como una contraseña, then se responde en esa terminal.
  - RepoDeck no corre nada sin que la persona pulse el botón.
- **R3** — Al terminar, RepoDeck vuelve a leer la versión y dice el resultado según lo que lee, no según lo que diga el programa.
  - Given que pasó de 0.158.0 a 0.180.0, then dice «Codex se actualizó de la 0.158.0 a la 0.180.0».
  - Given que terminó bien con la misma versión, then dice «Codex sigue en la 0.180.0» y no dice que se actualizó.
  - Given el resultado, then el estado del agente en Ajustes y en «Nuevo agente» queda al día sin reiniciar RepoDeck.
- **R4** — Si hay agentes de ese programa abiertos en RepoDeck, se pregunta antes de actualizar.
  - Given 2 agentes de Codex abiertos, when pulso «Actualizar», then dice cuántos hay, que siguen con la versión anterior hasta que los reinicies y que podrían cortarse, y ofrece «Cancelar» y «Actualizar igual».
  - Given agentes abiertos solo de otro programa, then no pregunta.
- **R5** — El aviso de versión antigua de la pantalla de trabajo ofrece «Actualizar», que abre Ajustes con la actualización de ese agente, pasando por R4.
- **R6** — Todo se usa con el teclado, está en español y en inglés, cada botón dice de qué agente es a un lector de pantalla y los colores pasan la prueba de contraste de los seis temas.

**Minimum shippable**: R1, R2, R3, R4, R6, E1, E2, E3

## Non-goals

- Avisar que salió una versión nueva de un agente. Habría que consultar a tres servicios desde la app: queda para una entrega siguiente.
- Actualizar sola, o los tres con un solo botón.
- Instalar un agente que no está, desinstalarlo, elegir su versión o volver a una anterior.
- Actualizar Git o GitHub CLI.
- Actualizar las apps de escritorio o las extensiones de esos agentes.

## Edge cases & error behavior

- **E1** — When el actualizador termina con error, the system dice que no se pudo actualizar, deja la terminal a la vista con su motivo y ofrece «Reintentar» y «Cómo actualizarlo», que abre la página oficial.
- **E2** — When el programa es tan antiguo que no conoce `update`, o no sabe cómo se instaló, the system lo trata como E1.
- **E3** — When la actualización está en curso, the system no la corta con Escape ni con un clic fuera: solo con «Detener», que avisa que el programa puede quedar a medias.
- **E4** — When la versión no se puede leer al terminar, the system dice «No se pudo comprobar la versión» y ofrece «Volver a revisar».
- **E5** — When el programa se actualizó pero sigue bajo la versión que RepoDeck necesita, the system dice de qué versión a cuál pasó y debajo repite el aviso «Tienes la X. Desde la Y te mostramos su estado».
- **E6** — When se cierra RepoDeck con una actualización en curso, the system pregunta antes, como con una terminal abierta.

## Decisions

- 2026-12-29 Comprobado con los programas reales, en Linux: los tres tienen `update` — Claude Code 2.1.358, Codex 0.158.0 y 0.180.0, y Antigravity 1.6.5.
- 2026-12-29 Comprobado, Codex con npm — `codex update` en la 0.158.0 corre `npm install -g @openai/codex` y queda en la 0.180.0. Ya al día, reinstala y dice igual «Update ran successfully», con código 0: por eso R3 lee la versión.
- 2026-12-29 Comprobado, errores — si npm falla o Codex no reconoce su instalación, termina con 1 y lo explica. `claude update` sin poder descargar también termina con 1. `agy update` ya al día termina con 0.
- 2026-12-29 Comprobado, Homebrew — el programa de Codex trae `brew upgrade --cask codex` entre sus formas de actualizarse. No se corrió: falta probarlo en un Mac (T5).
- 2026-12-29 Homebrew puede ir atrasado. El canal estable de Claude Code va cerca de una semana atrás (<https://code.claude.com/docs/en/setup>), así que «sigue en la misma versión» es un resultado normal.
- 2026-12-29 Propuesta: usar el actualizador de cada programa y no comandos propios de npm o Homebrew — because cada uno sabe cómo se instaló, y adivinarlo podría dejar dos copias.
- 2026-12-29 Propuesta: preguntar si hay agentes abiertos (R4) — because npm reemplaza los archivos del programa mientras corre, y la guía de Claude Code advierte que una sesión puede cortarse si su archivo desaparece.
- 2026-12-29 Reemplaza, solo en lo de actualizar, el no-objetivo «Instalar o actualizar los programas» de `codex-antigravity` (pedido del usuario: «el proyecto deberia poder actualizar esos CLI desde claude agy y codex»).
- 2026-12-29 Pantallas propuestas en Claude Design, página «Propuestas», «Actualizar los agentes»: `ActualizarAgentes` y `ActualizarAgentesEstados`, con su versión en inglés. Se aprueban junto con esta spec.
- 2026-12-29 La spec y las pantallas quedan aprobadas (respuesta del usuario: «Aprobar y programar»).
- 2026-12-29 Comprobado, Codex sin `update` (E2) — la 0.105.0 y la 0.125.0 toman «update» como pedido y abren una sesión, sin error; la 0.128.0, la publicada después de la 0.125.0, ya lo conoce. Con una anterior no se corre nada: se dice que no sabe actualizarse y se ofrece «Cómo actualizarlo».
- 2026-12-29 Textos y pasos que no estaban en las pantallas aprobadas, por confirmar con el usuario: «Codex 0.125.0 no sabe actualizarse solo.», la pregunta al cerrar RepoDeck («Codex se está actualizando»), «Comprobando» antes y después de actualizar, y que Escape pase el teclado a «Detener».
- 2026-12-29 Esos cuatro detalles se quedan como están programados para no frenar la entrega. El usuario los conoce, no los confirmó uno por uno y puede pedir cambiarlos.
- 2026-12-29 Comprobado en el Mac del usuario, Homebrew — Codex se actualizó desde la app y quedó en la 0.180.0.
- 2026-12-29 La barra de desplazamiento tiene su propio espacio en toda la app, en este mismo PR (diseño `BarraDeScroll`, «Aprobar y programar»; en su Mac: «si, ya se ve bien»).

## Open questions

Ninguna.

## Tasks

Parte cuando el usuario apruebe esta spec y las pantallas.

**Gates**: los de `specs/in-progress/codex-antigravity/plan.md` (formato, Clippy, tipos y pruebas). Baseline 2026-12-29 en `b39be9f`: formato, Clippy y pruebas en verde.

**Measurements**: — none

**Base**: `feat/codex-antigravity`, o `main` si el PR 16 ya se fusionó. La función usa su sección «Agentes» y su comprobación de versiones.

**Integration**: un PR propio a `main`, después del PR 16, que fusiona el usuario.

**Task span**: — a task is claimed for at most 7 days

**In flight**: `codex-antigravity` crea los archivos que esta función cambia. No se edita su rama.

**Data changes**: — none · **Delivery**: — ships with the normal release · **Dependencies**: — none

## T1 — Versión instalada y comando de cada agente

- [x] Done
- **Owner**: —
- **Implements**: R1, R2, E4
- **Files**: `src/services/agent/readiness.rs`
- **Do**: conservar la versión leída junto al estado, también sin sesión, y sumar el comando para actualizar junto al de iniciar sesión.
- **Acceptance**: la versión se conoce con y sin sesión, y no se conserva ningún otro texto del programa.
- **Verify**: `cargo test readiness`, con programas de mentira
- **Notes**: versión junto al estado, `update_command` y `updates_itself`

## T2 — La actualización en Ajustes

- [x] Done
- **Owner**: —
- **Implements**: R1, R2, R3, R4, R6, E1, E2, E3, E4, E5
- **Files**: `src/ui/signin.rs`, `src/features/settings/agents.rs`, `src/features/settings/agent_update.rs`, `src/features/settings.rs`, `locales/es.json`, `locales/en.json`
- **Do**: la fila con versión y botón, la pregunta si hay agentes abiertos, la terminal y el resultado. La terminal con marco se comparte con el inicio de sesión.
- **Acceptance**: cada resultado de R3 y de los casos borde se ve como en las pantallas aprobadas.
- **Verify**: `cargo test agent_update`, con un actualizador de mentira que cambia la versión, no la cambia, falla o no conoce `update`; más las pruebas de contraste e idiomas
- **Notes**: `agent_update.rs`; la terminal con marco quedó en `AgentTerminal`. `tests/actualizar_agentes.rs`, 17 pruebas

## T3 — El aviso de la pantalla de trabajo y el cierre

- [x] Done
- **Owner**: —
- **Implements**: R5, E6
- **Files**: `src/features/work/agent.rs`, `src/features/action.rs`, `src/app/dispatch.rs`, `src/app/mod.rs`
- **Do**: el botón del aviso abre Ajustes en esa actualización, y el cierre de la app la cuenta como algo en curso.
- **Acceptance**: desde el aviso se llega a la actualización con un clic, y cerrar la app a mitad pregunta.
- **Verify**: `cargo test`, con una prueba de cada camino
- **Notes**: `App::question` decide en un solo lugar si se pregunta antes de cerrar

## T4 — Documentar y dejar el diseño al día

- [ ] Done
- **Owner**: —
- **Implements**: all (documentation)
- **Files**: `docs/codex-antigravity.md`, `CHANGELOG.md`, `tests/capturas.rs`
- **Do**: explicar cómo actualizar y qué hacer si falla, sumar las capturas y pasar los tableros a «App hoy».
- **Acceptance**: la guía describe lo que hace la app y las capturas calzan con los tableros.
- **Verify**: `cargo test --test capturas -- --ignored`
- **Notes**: guía, registro de cambios y capturas listos; falta pasar los tableros a «App hoy», cuando esté en `main`

## T5 — Probar en un Mac con los programas reales

- [ ] Done
- **Owner**: —
- **Implements**: R2, R3, R4
- **Files**: — ninguno
- **Do**: actualizar los tres desde la app, con Codex instalado como lo tenga el usuario.
- **Acceptance**: la versión que muestra Ajustes es la que responde `--version` en una terminal.
- **Verify**: prueba a mano, con el usuario
- **Notes**: Codex con Homebrew, comprobado; faltan Claude Code y Antigravity
