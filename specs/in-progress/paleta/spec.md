<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Spec: Paleta de comandos

> Status: approved
> Owner: Lucas Gonzalez
> Sign-off: — the session's user holds all of these
> Tracking: — this project tracks work in the repo only
> Last updated: 2026-12-28

## Objective

Con un atajo y unas letras se llega a cualquier agente o repo de los workspaces abiertos, o se hace una acción común. Hoy hay que buscarlo con el mouse, cambiar de pestaña o recordar un atajo distinto para cada cosa, y los atajos con número solo llegan a los nueve primeros del workspace a la vista.

## Users & scenarios

- **Quien tiene varios agentes**: cuando uno me espera en otro workspace, quiero llegar a él sin buscar su pestaña.
- **Quien trabaja con el teclado**: quiero abrir una terminal o un agente en un repo escribiendo su nombre, sin soltar el teclado.
- **Quien no recuerda los atajos**: quiero encontrar la acción por su nombre y ver ahí su atajo.
- **Surfaces**: UI (la ventana de la paleta, sobre la pantalla de trabajo y el inicio).
- **Operational criteria**: Load & volume: E6 · Text & locale: R7 · Degradation: E3
  - Accessibility (UI surface only): el proyecto revisa el contraste de cada tema con una prueba y da nombre a cada control para los lectores de pantalla. Keyboard reach: R2 · Focus behavior: R6 · Contrast: R7 · Error announcement: E1
- **Sensitive ground**: none touched

## Requirements

- **R1** — Un atajo abre la paleta desde cualquier lugar de la pantalla de trabajo y del inicio: ⌘K en macOS y Ctrl+Shift+K en Linux.
  - Given el teclado en la terminal de un agente o en un cuadro de texto, when uso el atajo, then se abre la paleta y nada llega a la terminal ni al cuadro.
  - Given la paleta abierta, when uso el atajo otra vez, then se cierra.
- **R2** — La paleta se maneja completa con el teclado y también con el mouse.
  - Given la paleta abierta, then el cursor está en el buscador y la primera fila está elegida.
  - When uso ↑ o ↓, then cambia la fila elegida, se desplaza la lista si hace falta y de la última se pasa a la primera. Enter la abre, Esc cierra y un clic en una fila también la abre.
- **R3** — Sin nada escrito, la paleta muestra «Te esperan» y «Lo último».
  - «Te esperan» lista los agentes que esperan a la persona en todos los workspaces abiertos, el que lleva más tiempo primero, cada uno con su estado, su repo y su workspace.
  - «Lo último» lista hasta cinco agentes y repos que la persona vio desde que abrió RepoDeck y que no están ya en «Te esperan», el último visto primero, y termina con «Nuevo agente».
  - Given que nadie espera, then «Te esperan» no aparece.
- **R4** — Al escribir, la paleta muestra lo que coincide, agrupado en «Agentes», «Repos», «Workspaces» y «Acciones».
  - Cada palabra escrita tiene que estar en el nombre, el repo o el workspace de la fila, sin distinguir mayúsculas ni tildes. Lo que coincide se destaca.
  - Given que escribo `api`, then veo los agentes que trabajan en `api`, el repo `api` y las acciones para `api`.
  - Dentro de cada grupo, van primero las filas cuyo nombre comienza con lo escrito.
  - Given dos repos con el mismo nombre en workspaces distintos, then cada fila dice su workspace.
- **R5** — Abrir una fila hace lo mismo que su botón en la app.
  - Un agente o un repo se abre en su workspace, que pasa a estar a la vista. Un workspace muestra su pestaña.
  - Las acciones de un repo son «Nuevo agente en», «Abrir una terminal en» y «Pull en». Pull muestra la vista de ese repo y pide confirmar en los mismos casos que hoy.
  - Las acciones generales son «Nuevo agente», «Abrir una terminal», «Todos los agentes», «Configurar», «Specs», «Agregar repo» y «Ajustes», para el workspace a la vista.
  - Una fila que tiene atajo lo muestra, con las teclas del sistema en que corre.
  - Nada que cierre, detenga, borre o deshaga aparece en la paleta.
- **R6** — Al cerrar la paleta sin elegir, el teclado vuelve a donde estaba.
  - Given que escribía en la conversación de un agente, when abro la paleta y pulso Esc, then sigo escribiendo ahí y mi texto está completo.
- **R7** — La paleta está en español y en inglés, y pasa la prueba de contraste en los seis temas.

**Minimum shippable**: R1, R2, R3, R4, R5, R6, R7, E1, E2, E3, E4

## Non-goals

- Buscar dentro de las conversaciones, los archivos o los commits.
- Buscar conversaciones anteriores o workspaces que no están abiertos.
- Escribir el pedido de un agente en la paleta.
- Perdonar errores de escritura: `pedios` no encuentra «pedidos».
- Cambiar los atajos.
- Un botón para abrirla: en esta entrega se conoce por la documentación. No está en los tableros.

## Edge cases & error behavior

- **E1** — When nada coincide, the system dice «Nada coincide con» y lo escrito, sugiere qué probar, y Enter no hace nada.
- **E2** — When el panel de Configurar tiene cambios sin guardar, the system pregunta antes de salir, igual que hoy, y después sigue a lo elegido.
- **E3** — When un agente o un repo desaparece con la paleta abierta, the system quita su fila y conserva la elegida; si era esa, elige la siguiente.
- **E4** — When hay otra ventana encima, como Ajustes o una confirmación, o se está en la bienvenida, the system no abre la paleta.
- **E5** — When no hay ningún workspace abierto, the system muestra solo «Ajustes».
- **E6** — When hay 500 agentes y repos, the system filtra en menos de 16 ms por letra, medido en el entorno de pruebas del proyecto.
- **E7** — When la ventana tiene el tamaño mínimo (760 × 460), the system muestra la paleta completa y desplaza la lista; un nombre largo se corta con «…».

## Decisions

- 2026-12-28 El diseño de partida es Claude Design, «Propuestas», B1 a B3. Según la sesión original, el usuario aprobó la propuesta; esa respuesta no está en el repo ni en el chat del proyecto.
- 2026-12-28 Comprobado, atajos — ⌘K y Ctrl+Shift+K no los usa la app hoy (`src/features/work/workbench.rs`, `src/features/panel/mod.rs`).
- 2026-12-28 Comprobado, tableros — la hoja de ruta dice que la paleta va a «un agente, repo o workspace», y los tableros solo muestran agentes, repos y acciones. Por eso el grupo «Workspaces» se dibuja antes de programarlo.
- 2026-12-28 Propuesta: las acciones que interrumpen o borran quedan fuera — because un Enter apurado no debe costar trabajo.
- 2026-12-28 La paleta lista también los workspaces abiertos, al buscar y solo los que tienen pestaña (respuesta del usuario; cambia R4 y R5).
- 2026-12-28 El usuario aprobó todas las recomendaciones y pidió implementar («con todas, implementalo todo»). Con eso la spec queda aprobada y el plan y las tareas no esperan otra revisión. Sí esperan su visto bueno las pantallas que no ha visto y cualquier dependencia nueva.
- 2026-12-29 El usuario aprobó las pantallas nuevas: A4, A5, B4, C3 corregido y C4 a C8, en español e inglés («Aprobar todas»).

## Open questions

Ninguna.

## Success criteria

- **SC1** — En los 30 días siguientes a la entrega, Lucas usa la paleta para cambiar de agente o de repo al menos una vez en 8 de cada 10 días de trabajo con RepoDeck · **Signal**: lo que él cuenta, porque la app no mide el uso · **Read at**: una pregunta a los 30 días · **Emitted by**: already exists
