<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Spec: Avisos

> Status: approved
> Owner: Lucas Gonzalez
> Sign-off: — the session's user holds all of these
> Tracking: — this project tracks work in the repo only
> Last updated: 2026-12-28

## Objective

RepoDeck avisa con una notificación del sistema cuando un agente espera a la persona o termina y ella está en otra app, y una bandeja muestra quién espera sin salir de la pantalla. Hoy hay que volver a RepoDeck a mirar, y un agente puede quedar detenido por un permiso sin que nadie lo note.

## Users & scenarios

- **Quien trabaja en otra app**: cuando un agente me necesita, quiero enterarme y llegar a él con un clic.
- **Quien está con un agente**: cuando otro me espera, quiero ver cuál es y hace cuánto, sin perder lo que tengo a la vista.
- **Quien no quiere interrupciones**: quiero apagar los avisos, o recibir solo los de agentes que me esperan.
- **Surfaces**: UI (la notificación del sistema, la bandeja y la sección de Ajustes) y configuración (lo elegido, guardado en el computador).
- **Operational criteria**: Load & volume: E4 · Text & locale: R8 · Operational signal: E1 · Degradation: E1, E2 · Configuration: R7
  - Accessibility (UI surface only): el proyecto revisa el contraste de cada tema con una prueba y da nombre a cada control para los lectores de pantalla. Keyboard reach: R8 · Focus behavior: R6 · Contrast: R8 · Error announcement: E1
- **Sensitive ground**: none touched

## Requirements

- **R1** — Con RepoDeck en segundo plano, llega una notificación del sistema cuando un agente pasa a esperar a la persona.
  - Segundo plano es que ninguna ventana de RepoDeck tiene el teclado.
  - Given un agente que pide permiso, hace una pregunta o necesita iniciar sesión, then llega una notificación, sea de Claude Code o de otro agente que informe su estado.
  - Given RepoDeck en primer plano, then no llega ninguna.
- **R2** — Con RepoDeck en segundo plano, llega una notificación cuando un agente termina o se corta.
  - Given un agente que cambió repos con verificaciones, then llega una sola, cuando acaban, con el resultado: «Terminó, verificado» o «Falla Pruebas».
  - Given un agente que cierra o detiene la persona, then no llega ninguna.
- **R3** — La notificación dice el título del agente, qué pasó, su repo y su workspace.
  - Por ejemplo: «Moneda en los pedidos» y «Pide permiso, api en mi-workspace».
  - No incluye lo que respondió el agente, el comando que quiere correr ni código.
- **R4** — Al pulsar la notificación, RepoDeck pasa al frente y muestra ese agente.
  - Given un agente de un workspace que no está a la vista, then se muestra su workspace.
- **R5** — Una notificación deja de estar cuando ya no sirve.
  - Given un agente con una notificación a la vista, when cambia otra vez de estado, then la nueva reemplaza a la anterior.
  - Given que la persona ve ese agente en RepoDeck, then su notificación se retira.
- **R6** — Si alguien espera, «Todos los agentes» abre una bandeja con los agentes que esperan en todos los workspaces, sin cambiar lo que está a la vista.
  - Cada fila dice el título, qué espera, hace cuánto, su workspace y su repo, y tiene «Ir». El que lleva más tiempo va primero.
  - «Ver todos los agentes» lleva a la pantalla de hoy. Si nadie espera, el botón lleva directo a ella.
  - Given la bandeja abierta, when pulso Esc o fuera de ella, then se cierra y el teclado vuelve al botón.
- **R7** — Ajustes tiene «Avisos del sistema», para apagarlos todos o elegir «Cuando me esperan» y «Cuando terminan» por separado.
  - Parten activados los dos. macOS pide el permiso al abrir el primer agente, no al abrir la app.
  - Lo elegido rige al guardar, se conserva al cerrar la app y se borra con «Borrar mis datos de este computador».
  - Given los avisos apagados, then la bandeja y los números de las pestañas siguen igual.
- **R8** — Todo se puede usar con el teclado, está en español y en inglés, y la bandeja y Ajustes pasan la prueba de contraste en los seis temas.

**Minimum shippable**: R1, R3, R4, R6, R7, R8, E1, E2, E3

## Non-goals

- Avisar en el teléfono, por correo o en otro computador.
- Responder un permiso desde la notificación.
- Avisar con RepoDeck cerrado: al cerrarlo se detienen los agentes.
- Avisar cuando termina un script o una terminal.
- Elegir avisos por agente o por workspace, horarios o sonidos. «No molestar» lo maneja el sistema.
- Un número en el ícono del Dock o de la barra de tareas.

## Edge cases & error behavior

- **E1** — When el sistema no permite los avisos de RepoDeck, the system lo dice en esa sección de Ajustes, con cómo permitirlos, y no vuelve a pedirlo por su cuenta.
- **E2** — When el escritorio de Linux no tiene un servicio de notificaciones, o no informa los clics, the system sigue funcionando y Ajustes dice qué falta.
- **E3** — When se pulsa la notificación de un agente que ya se cerró, the system pasa al frente y deja lo que estaba a la vista.
- **E4** — When 10 agentes terminan a la vez, the system envía una notificación por agente, no repite ninguna y la pantalla no se detiene.
- **E5** — When un agente deja de esperar antes de 2 segundos, the system no avisa.
- **E6** — When un agente no informa su estado, the system no avisa por él.
- **E7** — When nadie espera, the system no abre una bandeja vacía. Si dejan de esperar con la bandeja abierta, la cierra.

## Decisions

- 2026-12-28 El diseño de partida es Claude Design, «Propuestas», A1 a A3. Según la sesión original, el usuario aprobó la propuesta; esa respuesta no está en el repo ni en el chat del proyecto.
- 2026-12-28 Comprobado, firma en macOS — el paquete se firma sin una cuenta de Apple (`codesign --sign -` en `scripts/package.sh`). Hay reportes de apps firmadas así que reciben el permiso para notificar (<https://forum.xojo.com/t/macos-unusernotificationcentermbs-user-notifications-works-during-debug-but-dont-work-for-build-app/83588>) y otros de apps que fallan. No se probó con RepoDeck. La primera tarea del plan lo prueba en un Mac, también después de una actualización; si no funciona, vuelve a esta spec antes de programar.
- 2026-12-28 Comprobado, clic en macOS — la biblioteca `notify-rust` documenta la espera del clic solo para Linux (<https://docs.rs/notify-rust>), así que R4 pide otro camino en macOS. Cualquier dependencia nueva se aprueba con el plan.
- 2026-12-28 Comprobado, título — si Claude Code no le puso uno, es el comienzo del pedido (`docs/pantalla-trabajo.md`). Ese texto puede verse en la pantalla bloqueada, según lo que permita el sistema.
- 2026-12-28 Propuesta: un agente que se corta avisa con «Cuando terminan» — because también dejó de trabajar, y los tableros no tienen otra opción.
- 2026-12-28 Falta dibujar: Ajustes con los avisos bloqueados por el sistema, los textos de «se cortó» y de las verificaciones, y la versión en inglés.
- 2026-12-28 En un repo con verificaciones llega un solo aviso, al acabarlas (respuesta del usuario; cambia R2). Puede tardar lo que tarden los comandos.
- 2026-12-28 La bandeja se abre solo si alguien espera (respuesta del usuario; cambia R6).
- 2026-12-28 Los avisos parten activados, y macOS pide el permiso al abrir el primer agente (respuesta del usuario; cambia R7).
- 2026-12-28 El usuario aprobó todas las recomendaciones y pidió implementar («con todas, implementalo todo»). Con eso la spec queda aprobada y el plan y las tareas no esperan otra revisión. Sí esperan su visto bueno las pantallas que no ha visto y cualquier dependencia nueva.
- 2026-12-28 El usuario aprobó las dependencias `zbus` (Linux) y `objc2-user-notifications` 0.3.2 (macOS) («Aprobar las dos»).
- 2026-12-29 Con una ventana abierta, pulsar un aviso trae la app al frente y muestra el agente al cerrarla: cambiar de workspace por debajo haría que lo confirmado cayera en otro (R4).
- 2026-12-29 El usuario aprobó las pantallas nuevas: A4, A5, B4, C3 corregido y C4 a C8, en español e inglés («Aprobar todas»).

## Open questions

Ninguna.

## Success criteria

- **SC1** — En los 30 días siguientes a la entrega, Lucas deja activados los avisos de agentes que lo esperan · **Signal**: la opción en Ajustes · **Read at**: RepoDeck en su computador · **Emitted by**: la sección de R7
- **SC2** — En una versión publicada, la notificación llega y su clic abre el agente en macOS y en Linux · **Signal**: una prueba a mano con el paquete publicado · **Read at**: un Mac y un escritorio Linux · **Emitted by**: already exists
