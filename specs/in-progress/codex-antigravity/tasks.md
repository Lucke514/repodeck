# Tasks: Codex y Antigravity

> Spec: [spec.md](./spec.md) · Plan: [plan.md](./plan.md)
> Status: approved
> Last updated: 2026-12-28

T1, T2 y T3 no tocan `src/`. El resto se programa sobre `feat/verificaciones-agente`, sin editarla.

## T1 — Comprobar los programas sin una cuenta

- [x] Done
- **Owner**: —
- **Component**: C3, C4, C5 · **Implements**: R1, R2, R3, R8, E4, E5, E7
- **Files**: `specs/in-progress/codex-antigravity/comprobado.md`
- **Do**: Correr `codex` y `agy` reales en una carpeta desechable: opciones, código de salida sin sesión, lista de modelos, qué pasa con una opción o conversación que no existe, y qué queda escrito en la carpeta. En Codex, además, con un servicio simulado: el identificador en el título, y que las variables de la persona se conservan.
- **Acceptance**: Cada supuesto de C3, C4 y C5 queda con el comando, lo que respondió y la versión. Lo que no se cumple vuelve a la spec antes de seguir.
- **Verify**: los comandos anotados en `comprobado.md`, corridos otra vez
- **Notes**: `comprobado.md`. Los supuestos se cumplen. Se suman `--no-daemon` y `--no-server`, para que las reglas de commits rijan siempre. Clean-code: 0 hits · close calls: none

## T2 — Comprobar Antigravity con una sesión iniciada

- [x] Done
- **Owner**: —
- **Component**: C4 · **Implements**: R1, R5, R6, R8, E5, E6
- **Files**: `specs/in-progress/codex-antigravity/comprobado.md`
- **Do**: Con la cuenta del usuario, en su computador y en un repo desechable: estados que informa, espera de permiso, confiar en la carpeta, identificador, retomar, variables de Git y la firma de sus commits. Consume un poco de su cupo, así que se hace con su permiso.
- **Acceptance**: Se ve cada estado de R5, y se sabe de dónde sale el identificador sin guardar el correo.
- **Verify**: la salida de cada paso, anotada sin datos de la cuenta
- **Notes**: Hecho en el Mac de Lucke, con su permiso y un solo pedido. Lo comprobado está en `comprobado.md`. No aparecieron `error` ni `blocked:kind=question`.

## T3 — Dibujar las pantallas en Claude Design

- [x] Done
- **Owner**: —
- **Component**: C7, C8, C9 · **Implements**: R3, R4, R9, R10, R11, E1, E2, E3, E4, E5
- **Files**: el diseño de RepoDeck en Claude Design
- **Do**: Dibujar en «Propuestas»: «Nuevo agente» con la recomendación y su motivo, el aviso de `CLAUDE.md`, un agente que no está listo y ninguno listo; «Agentes» en Ajustes con sus cinco estados; la bienvenida; la fila y las conversaciones con su agente; y lo que necesita Claude Code.
- **Acceptance**: El usuario aprueba los tableros. Sin esa aprobación no parten T11, T12, T13 ni T14.
- **Verify**: aprobación del usuario, anotada en Decisions
- **Notes**: tableros `Agentes*` en «Propuestas», F1 a F8, en español e inglés. El inicio del workspace también recomienda y deja elegir el agente. Clean-code: 0 hits · close calls: none

## T4 — Guardar conversaciones de cualquier agente sin perder ninguna

- [x] Done
- **Owner**: —
- **Component**: C1 · **Implements**: R6, R7
- **Files**: `src/core/conversations.rs`, `src/services/storage/conversations.rs`, `src/services/storage/mod.rs`
- **Do**: Sumar la clave `agent_conversations`, conservar las de un agente desconocido y las entradas que no se entienden, y agregar la clave a lo que se revisa al borrar.
- **Acceptance**: Dos de Claude Code y una desconocida siguen después de abrir y cerrar. Una lista escrita por la versión nueva se lee con la forma anterior y al volver están todas. Las guardadas antes son de Claude Code.
- **Verify**: `cargo test --lib conversations`
- **Notes**: Además `src/core/provider.rs`, con el código de cada agente, y `tests/ajustes.rs`. Cada conversación nueva va por separado, para que una que no se entiende no arrastre a las demás. Clean-code: 0 hits · close calls: none

## T5 — Que la sesión común no suponga Claude Code

- [x] Done
- **Owner**: —
- **Component**: C2 · **Implements**: R2, R5, E4
- **Files**: `src/services/agent/mod.rs`, `src/services/agent/options.rs`, `src/services/terminal/signals.rs`
- **Do**: Identificador opcional, modelos y esfuerzos que pueden venir del programa, y `state=clear`. Sin agentes nuevos todavía.
- **Acceptance**: Claude Code funciona igual que antes. Una sesión sin identificador no se guarda. Un programa que no informa queda «Abierta».
- **Verify**: `cargo test --lib services::agent`, `cargo test --lib signals` y `cargo test --test work`
- **Notes**: Además `src/features/work/{agent,overview,settings,new_agent,workbench}.rs`, que leen el catálogo y no ofrecen retomar sin identificador. Leer el catálogo del programa en segundo plano queda para T7, el primero que lo usa. Clean-code: 0 hits · close calls: none

## T6 — Saber qué agente está listo

- [x] Done
- **Owner**: —
- **Component**: C5 · **Implements**: R3, R10, E1, E3, E4
- **Files**: `src/services/agent/readiness.rs`, `src/services/tools.rs`, `src/services/agent/mod.rs`
- **Do**: Comprobar instalación, versión y sesión de cada agente en segundo plano, y separar lo obligatorio de «al menos un agente».
- **Acceptance**: Con programas de mentira: listo, sin instalar, sin sesión, antiguo, y uno que no responde queda «no se pudo comprobar». Lo que escribe el programa, que puede traer el correo, no aparece en ningún resultado.
- **Verify**: `cargo test --lib readiness` y `cargo test --lib tools`
- **Notes**: Además `src/services/guard.rs`, que comparte el lector de versiones, y `locales/`. Uno antiguo y sin sesión se muestra sin sesión, porque E1 manda sobre E4. Las filas de Codex y Antigravity van con su variante, en T7 y T9. Clean-code: 0 hits · close calls: none

## T7 — Abrir Codex y seguir su estado

- [x] Done
- **Owner**: —
- **Component**: C2, C3 · **Implements**: R1, R2, R5, E4, E6, E8, E9
- **Files**: `src/core/provider.rs`, `src/services/agent/codex/mod.rs`, `src/services/agent/codex/options.rs`, `src/services/agent/mod.rs`, `src/services/agent/options.rs`, `src/services/tools.rs`, `src/features/work/settings.rs`, `locales/es.json`, `locales/en.json`, `tests/agentes.rs`, `tests/comun/agentes.rs`
- **Do**: La variante `Codex` y su conexión: abrir en un repo o en el workspace, con modelo, esfuerzo y permisos, y la explicación de cada permiso en `locales/`. Un `codex` de mentira que responde como el real.
- **Acceptance**: Parte con el pedido en la carpeta elegida. La fila pasa por trabaja, espera un permiso y terminó. Confiar en la carpeta queda esperando a la persona. Un pedido sin enviar se copia. Ninguna combinación usa `danger-full-access`. No cambia ningún archivo de la persona ni del repo.
- **Verify**: `cargo test --test agentes codex_abre`
- **Notes**: El identificador y el nombre salen del título de la terminal (`session-id` y `thread-title`), sin leer archivos de Codex: cambia lo que decía C3. Los modelos se leen de `codex debug models` al abrir los ajustes. Comprobado con Codex 0.180.0 real y un servicio simulado: los dos títulos, y un pedido que empieza con `-`. Además `src/features/work/{agent,dialog,screen,workbench}.rs`, `src/services/terminal/mod.rs` y `src/ui/style/inputs.rs`. Clean-code: 0 hits · close calls: `Mode::Plan`, que Codex no ofrece, usa los argumentos de «Pregunta antes»

## T8 — Retomar Codex

- [x] Done
- **Owner**: —
- **Component**: C3 · **Implements**: R6, E5, E7, E9
- **Files**: `src/services/agent/codex/mod.rs`, `tests/agentes.rs`, `tests/comun/agentes.rs`
- **Do**: Conocer el identificador, guardarlo y retomar en la carpeta actual del repo.
- **Acceptance**: Dos sesiones en el mismo repo guardan identificadores distintos. Una carpeta movida no hace que Codex pregunte. Una conversación perdida se reconoce y no se confunde con otro error.
- **Verify**: `cargo test --test agentes codex_retoma`
- **Notes**: Una conversación abierta dentro de Codex con `/resume` no entrega su identificador completo, así que no se guarda ni se retoma con el de la anterior. Clean-code: 0 hits · close calls: none

## T9 — Abrir y retomar Antigravity

- [x] Done
- **Owner**: —
- **Component**: C4 · **Implements**: R1, R2, R5, R6, E4, E5, E6, E7, E8, E9
- **Files**: `src/core/provider.rs`, `src/services/agent/antigravity/mod.rs`, `src/services/agent/antigravity/options.rs`, `src/services/agent/status_line.rs`, `src/services/agent/claude/status_line.rs`, `src/services/agent_status.rs`, `src/main.rs`, `tests/agentes.rs`
- **Do**: La variante `Antigravity` y su conexión, con `repodeck status` para su línea de estado, según lo que mostraron T1 y T2.
- **Acceptance**: Lo mismo que T7 y T8, con un `agy` de mentira. El correo que trae la línea de estado no queda en ningún archivo. La línea de estado de la persona sigue funcionando.
- **Verify**: `cargo test --test agentes antigravity_`
- **Notes**: Código y pruebas listos, con un `agy` de mentira. Contra el 1.6.4 real y sin cuenta: acepta las opciones, y `repodeck status` recibe los datos. Queda abierta hasta T2, que confirma lo que pasa con una sesión: el modelo (`agy models` no se ha visto, así que no se ofrecen modelos), los permisos, y cuándo cambia `conversation_id`. Clean-code: 0 hits · close calls: none

## T10 — Que las reglas de commits rijan en los dos

- [x] Done
- **Owner**: —
- **Component**: C3, C4 · **Implements**: R8
- **Files**: `src/services/guard.rs`, `src/services/agent/codex/mod.rs`, `tests/reglas.rs`, `src/core/rules/signature.rs`
- **Do**: Pasar las variables de RepoDeck a los comandos de Codex aunque la persona filtre las que llevan `KEY`, y comprobar las firmas reales que se vieron en T1 y T2.
- **Acceptance**: Un commit que no cumple se rechaza con su motivo, con y sin el filtro. `git status` funciona con el filtro. La firma de cada programa se quita y una coautoría de una persona se conserva.
- **Verify**: `cargo test --test reglas agentes_` y `cargo test --lib signature`
- **Notes**: Codex está hecho y probado en `tests/reglas.rs`; sin el arreglo, la prueba falla. Antigravity también, con su `agy` de mentira. Queda abierta hasta ver en T2 la firma real de Antigravity

## T11 — Recomendar un agente y elegirlo en «Nuevo agente»

- [x] Done
- **Owner**: —
- **Component**: C6, C7 · **Implements**: R2, R4, R11, E1, E2, E3, E8
- **Files**: `src/core/recommendation.rs`, `src/features/work/new_agent.rs`, `src/features/work/desk.rs`, `src/features/work/settings.rs`, `src/features/work/workbench.rs`, `src/app/home.rs`, `src/features/repo/detail.rs`, `locales/es.json`, `locales/en.json`, `tests/work.rs`
- **Do**: La función de recomendación con sus pruebas, y el selector según el diseño aprobado.
- **Acceptance**: Cada caso de R4 da el agente y el motivo esperados. Cambiar de repo actualiza la recomendación solo si la persona no eligió. No queda un ajuste del agente anterior. El foco parte en el pedido, todo se usa con el teclado y pasa el contraste en los seis temas.
- **Verify**: `cargo test --lib recommendation`, `cargo test --test work nuevo_agente` y `cargo test --test temas`
- **Notes**: Un agente que aún se comprueba compite como listo, para que lo elegido no salte. Sin historial el motivo es «Es el primero disponible.», que no estaba en el tablero: falta mostrárselo a Lucke. Un agente antiguo se puede abrir y dice su versión (E4). Pendiente para T12: que «Abrir Ajustes» no cierre la ventana ni pierda el pedido. Clean-code: 0 hits · close calls: none

## T12 — «Agentes» en Ajustes

- [x] Done
- **Owner**: —
- **Component**: C8 · **Implements**: R3, E1, E3, E4
- **Files**: `src/features/settings.rs`, `src/features/settings/agents.rs`, `src/app/mod.rs`, `locales/es.json`, `locales/en.json`, `tests/inicio.rs`
- **Do**: Mostrar el estado de cada agente, el enlace a su instalación e «Iniciar sesión» en una terminal con el programa real. Al volver a Ajustes se comprueba de nuevo.
- **Acceptance**: Los cinco estados se ven y se leen en los dos idiomas. Cerrar el inicio de sesión vuelve a comprobar. No se muestra ni guarda nada de la cuenta.
- **Verify**: `cargo test --test inicio agentes_`
- **Notes**: El inicio de sesión vive en `src/ui/signin.rs`, el único archivo que puede abrir terminales sin reglas. Escape vuelve a Ajustes, porque la terminal se queda con Tab. Si se pide comprobar mientras se pregunta, se pregunta otra vez al terminar. Incluye el aviso de versión antigua en la cabecera (E4). Falta probarlo con los programas reales. Clean-code: 0 hits · close calls: none

## T13 — Usar RepoDeck con uno solo de los tres

- [x] Done
- **Owner**: —
- **Component**: C8 · **Implements**: R10
- **Files**: `src/features/welcome.rs`, `src/features/panel/studio/talk.rs`, `src/features/repo/detail/notices.rs`, `src/features/specs.rs`, `src/features/home/card.rs`, `locales/es.json`, `locales/en.json`, `tests/bienvenida.rs`, `tests/studio.rs`
- **Do**: La bienvenida pide al menos un agente. Lo que solo funciona con Claude Code lo dice antes de abrirse.
- **Acceptance**: Con solo Codex se puede seguir. Sin ninguno, enlaza a los tres. Sin Claude Code, el asistente y cada botón «con Claude» explican qué falta y enlazan a su instalación.
- **Verify**: `cargo test --test bienvenida` y `cargo test --test studio sin_claude`
- **Notes**: La decisión de avisar que falta Claude Code está en un solo lugar, `Workbench::lacks_claude`; el asistente pasa siempre por él. `Tool::ALL` suma Codex y Antigravity, y `needed()` dice qué falta de verdad. Para lo que no es el asistente, la frase es «Esto usa Claude Code, y no está instalado. Lo demás funciona con el agente que tienes.». Suite completa: 704 pasan. Clean-code: 0 hits · close calls: «Resolverlo con Claude» de Publicar cierra su ventana antes del aviso

## T14 — Nombrar al agente correcto

- [x] Done
- **Owner**: —
- **Component**: C9 · **Implements**: R5, R6, R9, E3, E5, E6
- **Files**: `src/features/work/session.rs`, `src/features/work/agent.rs`, `src/features/work/conversation.rs`, `src/features/work/dialog.rs`, `src/features/work/new_agent.rs`, `src/features/repo/detail/history.rs`, `locales/es.json`, `locales/en.json`, `tests/work.rs`, `tests/idiomas.rs`
- **Do**: Pasar el nombre del agente a cada texto de sesión y de conversación, mostrar solo la terminal en Codex y Antigravity, y decir de qué agente es cada conversación. Además, lo que T7 dejó anotado: el motivo por el que no se le envía un fallo de verificación a un Codex abierto, el cambio de ajustes cuando no se conoce la conversación, y el enlace a los permisos del workspace, que Codex no lee.
- **Acceptance**: Con una sesión de Codex abierta, ningún aviso, botón ni confirmación dice «Claude», en los dos idiomas. Una conversación perdida ofrece una nueva con el mismo agente.
- **Verify**: `cargo test --test work nombra_` y `cargo test --test idiomas`
- **Notes**: Las filas y cabeceras nombran a su agente también con Claude Code, como en el diseño. Sin saber qué conversación está a la vista, cambiar ajustes o reiniciar dice que se abre una nueva. A un Codex o Antigravity abierto no se le envía un fallo: el botón dice por qué. Falta el caso «Una versión anterior» del tablero F8, que va con T12. Clean-code: 0 hits · close calls: none

## T15 — Probar los tres programas reales

- [ ] Done
- **Owner**: —
- **Component**: C3, C4, C5 · **Implements**: R1, R3, R5, R6, R8, E9
- **Files**: `tests/agentes_reales.rs`
- **Do**: Pruebas que se corren a mano y repiten lo de T1 y T2 desde RepoDeck: abrir, ver el estado, responder un permiso, hacer un commit que no cumple y retomar. Usan la cuenta del usuario, así que las corre él.
- **Acceptance**: Pasan en el computador del usuario, y los programas de mentira responden lo mismo que los reales.
- **Verify**: `cargo test --test agentes_reales -- --ignored`
- **Notes**: Ajustado a lo que hizo el programa real en T2: modelos de `agy models`, modelo que se vuelve a pasar al retomar desde la sesión, espera de un segundo antes de mostrar que falta la sesión, y conversación perdida con el programa abierto. Los arreglos se probaron con el programa de mentira. Clean-code: 0 hits · close calls: «Pregunta antes» y «Acepta ediciones» casi no se distinguen en Antigravity

## T16 — Documentar y dejar el diseño al día

- [ ] Done
- **Owner**: —
- **Component**: — · **Implements**: all (documentation)
- **Files**: `docs/codex-antigravity.md`, `docs/arquitectura.md`, `docs/hoja-de-ruta.md`, `docs/pantalla-trabajo.md`, `docs/reglas-commits.md`, `docs/inicio.md`, `README.md`, `CHANGELOG.md`, `tests/capturas/`
- **Do**: Escribir la página de la función con sus límites y versiones mínimas, actualizar lo que hoy dice que solo hay Claude Code, sumar las capturas y pasar los tableros aprobados a «App hoy».
- **Acceptance**: La documentación describe lo que la app hace, cada ejemplo funciona y cada tablero coincide con su captura.
- **Verify**: correr cada ejemplo y `cargo test --test capturas -- --ignored`
- **Notes**: Escrita la documentación y sumadas las capturas `AgentesNuevo`, `AgentesInicio`, `AgentesAjustes` y `AgentesAjustesEstados`. Falta pasar los tableros a «App hoy»: se hace cuando la rama llegue a `main`, como con los de las verificaciones.

---

## Gaps found in verification

---

## Verification reports
