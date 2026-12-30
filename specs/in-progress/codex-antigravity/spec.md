<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Spec: Codex y Antigravity

> Status: approved
> Owner: Lucas Gonzalez
> Sign-off: — the session's user holds all of these: el contenido de la spec · lo que toca el inicio de sesión de cada agente (R3)
> Tracking: — this project tracks work in the repo only
> Last updated: 2026-12-28

## Objective

Desde RepoDeck se puede trabajar con Codex y Antigravity igual que con Claude Code, y al crear un agente la app recomienda cuál usar y la persona confirma. Hoy solo abre Claude Code: quien paga otro agente tiene que salir de RepoDeck y pierde el estado, las conversaciones y las reglas del equipo.

## Users & scenarios

- **Quien usa varios agentes**: al empezar un trabajo, quiero ver cuál me recomienda la app y por qué, para confirmarlo o elegir otro sin pensarlo cada vez.
- **Quien trabaja con Codex o Antigravity**: quiero ver en la barra lateral si trabaja, terminó o me espera, para no revisar cada terminal.
- **Quien vuelve otro día**: quiero retomar una conversación con el mismo agente con que la tuve.
- **Quien prueba un agente nuevo**: quiero saber si está instalado y con sesión iniciada, y qué hacer si no.
- **Surfaces**: UI («Nuevo agente», Ajustes, la bienvenida, la fila del agente y las conversaciones guardadas) y configuración (lo que la app guarda en el computador).
- **Operational criteria**: Text & locale: R4, R9, R10, R11 · Operational signal: R5 · Degradation: E3, E4, E5 · Configuration: R3, E1
  - Accessibility (UI surface only): el proyecto revisa el contraste de cada tema con una prueba y da nombre a cada control para los lectores de pantalla. Keyboard reach: R4 · Focus behavior: R4 · Contrast: R4 · Error announcement: E3
- **Sensitive ground**: la sesión iniciada en cada agente
  - Access control: R3 · Traceability: non-goal · Data handling: R3 · Data lifecycle: non-goal · Repeat-request correctness: non-goal

## Requirements

- **R1** — RepoDeck abre Codex y Antigravity en un repo o en todo el workspace, en una terminal suya y con el programa sin modificar.
  - Given Codex instalado y con sesión, when lo elijo en `api` y escribo un pedido, then se abre en la carpeta de `api` y parte con ese pedido. Lo mismo vale para Antigravity.
  - Given cualquiera de los dos, when se abre y se cierra, then los ajustes personales de ese programa y los archivos del repo quedan como estaban, salvo lo que el propio programa guarde.
- **R2** — «Nuevo agente» ofrece de cada agente solo los modelos, esfuerzos y permisos que ese programa acepta.
  - Given que cambio de Claude Code a Codex, when miro los ajustes, then veo los de Codex y no queda elegido ninguno de Claude Code.
  - Given cualquier agente, then nunca se ofrece el modo que actúa sin pedir ningún permiso.
- **R3** — Ajustes muestra de cada agente si está instalado y si tiene la sesión iniciada.
  - Given Antigravity instalado y sin sesión, when abro Ajustes, then lo dice y ofrece «Iniciar sesión», que abre el inicio del propio programa en una terminal.
  - Given Codex sin instalar, then lo dice y enlaza a su página oficial de instalación.
  - Given que inicié sesión fuera de RepoDeck, when vuelvo a Ajustes, then el estado se comprueba de nuevo.
  - RepoDeck no lee, no copia ni guarda claves, tokens ni el correo de la cuenta: solo le pregunta al programa si hay sesión.
- **R4** — «Nuevo agente» muestra un agente recomendado, ya elegido y con el motivo en una frase, y nada se abre hasta que la persona confirma.
  - Se recomienda, entre los que están listos, el último que usé en ese repo; si no hay, el último que usé en el workspace; si no hay, Claude Code, y si no está listo, Codex y después Antigravity.
  - Given que lo último que usé en `api` fue Codex y en `web` fue Antigravity, when elijo `api`, then recomienda Codex y el motivo dice que es el último que usé ahí.
  - Given que Codex es el recomendado, when abro «Nuevo agente», then está elegido, veo el motivo y puedo cambiarlo antes de empezar.
  - Given que elegí otro, when confirmo, then se abre el que elegí.
  - Given que cambio de repo y la persona no ha elegido agente, then la recomendación se actualiza. Si ya eligió, se respeta su elección.
  - La recomendación sale en el momento, sin enviar el pedido ni el código a ningún servicio.
  - El foco sigue partiendo en el pedido. Todo se puede usar con el teclado, está en español y en inglés, y pasa la prueba de contraste en los seis temas.
- **R5** — La fila de cada agente dice si está libre, trabaja, espera a la persona, terminó o se cortó, sea del agente que sea.
  - Given Codex pidiendo permiso para un comando, then su fila dice que espera un permiso, y al responder vuelve a decir que trabaja.
  - Given Codex o Antigravity esperando un permiso o una respuesta, when abro su fila, then veo su terminal, que es donde se responde.
  - Given Antigravity que termina su respuesta, then su fila dice «Terminó».
- **R6** — Una conversación guardada se retoma con el agente con que se tuvo.
  - Given una conversación de Codex, when pulso «Retomar» en el inicio del workspace o en las conversaciones del repo, then se abre Codex con ella, aunque el recomendado sea otro.
  - Given una guardada antes de esta entrega, then se retoma con Claude Code.
  - Cada conversación de la lista dice de qué agente es.
- **R7** — Una versión de RepoDeck que encuentra una conversación de un agente que no conoce conserva todas las conversaciones guardadas.
  - Given una lista con dos de Claude Code y una de un agente desconocido, when abro y cierro RepoDeck, then las dos se pueden retomar y la tercera sigue guardada con su agente original.
  - Given esa tercera, then no se ofrece retomarla ni se abre con otro agente.
- **R8** — Las reglas de commits rigen en lo que hacen Codex y Antigravity.
  - Given una regla de formato activa, when Codex intenta un commit que no cumple, then Git lo rechaza y Codex recibe el motivo. Lo mismo vale para Antigravity.
  - Given un Codex configurado para quitar las variables con `KEY`, `SECRET` o `TOKEN` en el nombre, when corre cualquier comando de Git, then funciona y las reglas rigen.
  - Given la regla que quita la firma, when Codex o Antigravity hacen un commit, then el historial lo guarda sin la firma que ese programa agrega.
- **R9** — Los textos de una sesión y de una conversación nombran al agente que corresponde.
  - Given un Codex recién abierto y sin título, then su fila dice «Codex» y no «Claude».
  - Given cualquier aviso, botón o confirmación sobre una sesión, then nombra a su agente, en español y en inglés.
  - Lo que solo existe en Claude Code, como los subagentes de `.claude/`, sigue nombrándolo.
- **R10** — RepoDeck se puede usar con uno solo de los tres agentes, sea cual sea.
  - Given solo Codex instalado, when paso por la bienvenida, then puedo seguir, y Claude Code y Antigravity aparecen como opcionales.
  - Given ningún agente instalado, when paso por la bienvenida, then pide al menos uno y enlaza a la instalación de los tres.
  - Given que falta Claude Code, when llego a algo que solo funciona con él, como el asistente de Configurar, then lo dice y enlaza a su instalación, en vez de fallar al abrirlo.
- **R11** — «Nuevo agente» avisa que Codex y Antigravity no reciben el `CLAUDE.md` del workspace.
  - Given un workspace con `CLAUDE.md`, when elijo Codex o Antigravity, then veo que ese agente lee sus propias instrucciones, como `AGENTS.md`.
  - Given Claude Code, o un workspace sin `CLAUDE.md`, then no aparece el aviso.

**Minimum shippable**: R1, R2, R3, R4, R5, R6, R7, R8, R9, R10, E1, E2, E3, E4, E5, E6

## Non-goals

- Pasar un trabajo de un agente a otro al llegar a su límite: es `seguir-con-otro-agente`.
- Mostrar el uso o el cupo de cada agente. Está en «Para después» de la hoja de ruta.
- Elegir el agente sin que la persona confirme.
- Instalar o actualizar los programas, o iniciar sesión por la persona.
- Las versiones de escritorio, web o en la nube de Codex y Antigravity: solo sus programas de terminal.
- Llevar a Codex o Antigravity las skills, los subagentes y los permisos de `.claude/`.
- Que el asistente de Configurar y los botones que hoy dicen «con Claude» usen otro agente. Siguen abriendo Claude Code.
- Registrar quién inició sesión y cuándo, y borrar o exportar esos datos: cada programa administra los suyos. Aquí no hay cobros ni pedidos que se puedan repetir.
- Mostrar la conversación de Codex y Antigravity como la de Claude Code: en esta entrega se ve su terminal.
- Responder sus permisos con los botones de RepoDeck.
- Pasarles las instrucciones del `CLAUDE.md` del workspace, o crear un `AGENTS.md` por la persona.
- Recomendar según lo que dice el pedido, o según una preferencia del equipo.
- Ofrecer otros agentes además de estos tres.

## Edge cases & error behavior

- **E1** — When un agente no está instalado o no tiene sesión, the system lo muestra en «Nuevo agente» con lo que falta, no lo recomienda y no deja empezar con él.
- **E2** — When ningún agente está listo, the system no recomienda ninguno y lleva a Ajustes.
- **E3** — When no se puede saber si hay sesión, por ejemplo porque el programa no responde o el llavero del sistema está bloqueado, the system dice «No se pudo comprobar» con el motivo, permite abrirlo igual y no lo recomienda si hay otro listo.
- **E4** — When el programa es tan antiguo que no informa su estado o no acepta una opción que RepoDeck necesita, the system lo abre igual si puede, dice qué versión hace falta y no muestra un estado inventado.
- **E5** — When el agente ya no tiene la conversación que se quiere retomar, the system lo dice y ofrece empezar una nueva con ese mismo agente.
- **E6** — When el programa pide confiar en la carpeta al abrirse, the system muestra que espera a la persona y no responde por ella.
- **E7** — When la carpeta de una conversación cambió de lugar, the system la retoma en la carpeta actual del repo, sin que el programa pregunte cuál usar.
- **E8** — When se pide abrir un agente nuevo con un texto escrito y sin enviar, y el programa no tiene esa opción, the system lo deja escrito en su terminal o copiado para pegarlo, y nunca lo envía solo.
- **E9** — When dos agentes distintos trabajan en el mismo repo, the system mantiene separados su estado y su conversación.

## Decisions

- 2026-12-28 La app recomienda qué agente usar y la persona confirma (respuesta del usuario, recogida en la hoja de ruta).
- 2026-12-28 Los commits van sin coautoría de IA (respuesta del usuario; ya está en `AGENTS.md`).
- 2026-12-28 La etapa 3 se reparte en dos entregas (respuesta del usuario), según `specs/backlog/otros-agentes/scope.md` — because abrir y recomendar agentes sirve por sí solo, y pasar un trabajo a otro depende de eso.
- 2026-12-28 Propuesta: esta spec se aprueba antes del plan y las tareas, como `reglas-commits`. Los cambios visuales se dibujan en Claude Design y se aprueban antes del código — because lo pide `AGENTS.md`.
- 2026-12-28 Comprobado, inicio de sesión — `codex login status` termina con 0 si hay sesión y con 1 si no (corrido con Codex 0.180.0, y en <https://learn.chatgpt.com/docs/developer-commands?surface=cli>). `agy login --status` hace lo mismo según <https://antigravity.google/docs/install/>.
- 2026-12-28 Comprobado, retomar — Codex usa `codex resume <id>` y responde «No saved session found with ID» si no la tiene; si la carpeta es otra, pregunta cuál usar, salvo que se le indique (corrido). Antigravity usa `agy --conversation <id>` según <https://antigravity.google/docs/cli/reference/>. Los dos crean su propio identificador, y RepoDeck lo conoce recién con la sesión abierta.
- 2026-12-28 Comprobado, estado — Codex 0.180.0 informa `idle`, `working`, `blocked` y `done` por OSC 7501, el protocolo que RepoDeck ya lee (corrido con un servicio simulado). Antigravity lo anuncia desde octubre de 2026 en <https://antigravity.google/docs/changelog/>, y además entrega su estado a la línea de estado, que se puede definir solo para una sesión con `--settings` (<https://antigravity.google/docs/cli/statusline/>).
- 2026-12-28 Comprobado, permisos — Codex deja responder un permiso desde afuera con un hook `PermissionRequest`, pero antes la persona tiene que revisar y aceptar ese hook en Codex; aceptado una vez, no lo vuelve a pedir mientras no cambie (corrido, y en <https://learn.chatgpt.com/docs/hooks>). Antigravity no tiene un hook de permisos: `PreToolUse` corre antes de cada herramienta, haga falta permiso o no, y se configura en archivos de la persona o del repo (<https://antigravity.google/docs/hooks/>).
- 2026-12-28 Comprobado, conversaciones perdidas (R7) — la lista guardada se lee completa o no se lee: un agente desconocido da un error, `Conversations::load` lo convierte en una lista vacía y `save` la borra del disco. Hoy pasaría al volver a una versión anterior. Las versiones ya publicadas no se pueden corregir desde aquí.
- 2026-12-28 Comprobado, nombre (R9) — `work.untitled` dice «Claude» en `locales/es.json` y `locales/en.json`, y lo usa `src/features/work/session.rs` para todo agente sin título. Hay más textos de sesión que lo nombran.
- 2026-12-28 Comprobado, retomar con el agente guardado (R6) — las dos listas de conversaciones ya pasan el agente guardado; falta que exista más de uno. En cambio, los demás botones que abren un agente usan siempre el predeterminado.
- 2026-12-28 Comprobado, variables con `KEY` (R8) — Codex no las quita por defecto; las quita si la persona pone `ignore_default_excludes = false`. En ese caso se pierden las `GIT_CONFIG_KEY_n` con que RepoDeck aplica las reglas y todo comando de Git falla con «missing config key GIT_CONFIG_KEY_0» (corrido). Definirlas de nuevo con `shell_environment_policy.set`, solo para esa sesión, lo resuelve (corrido). La documentación de Antigravity no dice que las quite.
- 2026-12-28 Lo de Antigravity se comprobó en su documentación, sin correr el programa — because su descarga está en un sitio que el entorno de esta sesión no permite. La primera tarea del plan lo comprueba con el programa real antes de escribir código, y lo que no se cumpla vuelve a esta spec.
- 2026-12-28 Se recomienda el último agente usado en el repo, después el último del workspace y, si no hay, Claude Code (respuesta del usuario) — because el motivo siempre se explica en una frase y no agrega nada que configurar.
- 2026-12-28 Los permisos de Codex y Antigravity se responden en su terminal, con aviso de RepoDeck (respuesta del usuario) — because los dos funcionan igual y no hay que aceptar un hook en Codex.
- 2026-12-28 De Codex y Antigravity se ve solo la terminal en esta entrega (respuesta del usuario) — because la documentación de Codex avisa que el formato de sus conversaciones puede cambiar.
- 2026-12-28 El `CLAUDE.md` del workspace no se les pasa por ahora, y la app lo avisa (respuesta del usuario) — because no se comprobó cómo hacerlo en Antigravity sin escribir en los repos.
- 2026-12-28 RepoDeck se puede usar sin Claude Code, con al menos uno de los tres agentes (respuesta del usuario) — because, si no, quien solo paga otro agente no pasa de la bienvenida.
- 2026-12-28 Si el que tocaría recomendar no está listo, se sigue con el siguiente del mismo orden, y sin Claude Code, con Codex y después Antigravity — because la recomendación siempre tiene que servir para empezar.
- 2026-12-28 La spec queda aprobada (respuesta del usuario). El plan y las tareas se muestran antes de programar.
- 2026-12-28 Comprobado, modelos (R2) — `codex debug models` entrega los modelos de Codex y los esfuerzos de cada uno, también sin sesión iniciada (corrido con Codex 0.180.0). `agy models` lista los de Antigravity según <https://antigravity.google/docs/cli/reference/>.
- 2026-12-28 El plan y las 16 tareas quedan aprobados (respuesta del usuario). El código va en `feat/codex-antigravity`, cuando `feat/verificaciones-agente` esté en `main`.
- 2026-12-28 Las pantallas quedan aprobadas (respuesta del usuario): Claude Design, «Propuestas», F1 a F8, con su versión en inglés.
- 2026-12-28 El código avanza en paralelo con las verificaciones, sobre `feat/verificaciones-agente` y sin editarla (respuesta del usuario: «porque no avanzas en paralelo con todo?»). Reemplaza la espera a que esa rama esté en `main`.

## Open questions

Ninguna.

## Success criteria

- **SC1** — En los 30 días siguientes a la entrega, Lucas completa al menos un trabajo con Codex y uno con Antigravity, de principio a fin y sin salir de RepoDeck · **Signal**: las conversaciones guardadas con cada agente · **Read at**: la lista de conversaciones de RepoDeck en su computador · **Emitted by**: la lista de R6
- **SC2** — En esos 30 días, la persona empieza con el agente recomendado, sin cambiarlo, en al menos 8 de cada 10 agentes nuevos · **Signal**: cuántas veces cambia la recomendación · **Read at**: RepoDeck, en el uso diario · **Emitted by**: la recomendación de R4
