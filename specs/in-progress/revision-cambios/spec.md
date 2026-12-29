<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Spec: Revisión de cambios

> Status: approved
> Owner: Lucas Gonzalez
> Sign-off: — the session's user holds all of these
> Tracking: — this project tracks work in the repo only
> Last updated: 2026-12-28

## Objective

En una sola pantalla se leen los cambios sin commit de todos los repos del workspace, se comentan por línea y los comentarios se envían juntos a un agente. Hoy hay que abrir cada repo por separado y explicarle al agente a mano qué archivo y qué línea corregir.

## Users & scenarios

- **Quien revisa a un agente**: cuando un trabajo tocó varios repos, quiero leer todo junto antes de hacer commit.
- **Quien pide correcciones**: quiero comentar sobre la línea y enviar todo de una vez, para no describir dónde está cada cosa.
- **Quien trabaja con varios agentes**: quiero elegir cuál recibe los comentarios.
- **Surfaces**: UI (la fila «Cambios» de la barra lateral y la pantalla «Cambios sin commit»).
- **Operational criteria**: Load & volume: E7 · Text & locale: R9 · Operational signal: R7 · Degradation: E1, E2
  - Accessibility (UI surface only): el proyecto revisa el contraste de cada tema con una prueba y da nombre a cada control para los lectores de pantalla. Keyboard reach: R9 · Focus behavior: R4 · Contrast: R9 · Error announcement: E1, E4
- **Sensitive ground**: none touched

## Requirements

- **R1** — La barra lateral tiene una fila «Cambios» con el número de archivos sin commit del workspace, que abre la pantalla.
  - Given 3 archivos cambiados en `api` y 1 en `web`, then la fila dice «4 archivos».
  - Given que no hay ninguno, then la fila sigue ahí sin número, y la pantalla dice que todo tiene commit.
- **R2** — La pantalla lista los archivos sin commit de todos los repos, agrupados por repo, con su rama y sus líneas.
  - Cuentan los archivos cambiados, preparados, borrados y los nuevos que Git no ignora. Un repo sin cambios no aparece.
  - Arriba se ve el total de líneas, archivos y repos.
  - Given que un agente cambia un archivo con la pantalla abierta, then la lista y el código se ponen al día en 5 segundos o menos, sin mover lo que estoy leyendo.
- **R3** — Al elegir un archivo se ve qué cambió, igual que en la vista de un repo.
  - Los casos de imagen, binario, cambio muy largo y archivo muy grande dicen lo mismo que ahí.
- **R4** — Se puede comentar cualquier línea del código que se muestra: agregada, quitada o sin cambios.
  - Given una línea, when la elijo, then se abre un cuadro debajo, con el teclado en él, «Cancelar» y «Agregar comentario».
  - Given un cuadro con texto, when elijo otro archivo y vuelvo, then el texto sigue ahí.
  - Un comentario vacío no se puede agregar.
- **R5** — Los comentarios agregados se ven bajo su línea, en un número junto a su archivo y en una lista al pie, y se pueden cambiar o quitar antes de enviarlos.
  - Given uno de la lista del pie, when lo pulso, then se muestra su archivo y su línea.
- **R6** — Los comentarios se envían a un agente que la persona elige entre los abiertos del workspace.
  - Parte elegido el último agente visto que trabaja en un repo con comentarios; si no hay, uno que trabaja en todo el workspace; si tampoco, «Nuevo agente».
  - Given 3 comentarios, then el botón dice «Enviar 3 comentarios».
  - Al final de la lista está «Nuevo agente», que abre su pantalla con el mensaje ya escrito y sin enviar. Los comentarios se borran cuando ese agente parte; si la persona vuelve sin empezarlo, siguen ahí.
  - Given que no hay agentes abiertos, then «Nuevo agente» parte elegido.
  - Nada se envía sin que la persona pulse ese botón.
- **R7** — El agente recibe todos los comentarios en un solo mensaje y con eso parte a trabajar.
  - Cada uno lleva el repo, la ruta, el número de línea, el texto de esa línea y el comentario completo. Si la línea fue quitada, lo dice.
  - El código va delimitado como dato, y ningún `@` del mensaje adjunta archivos.
  - When se envía, then se muestra ese agente. Los comentarios se borran cuando el agente los recibe, y si no los recibe, siguen en la pantalla.
- **R8** — Los comentarios sin enviar se conservan mientras el workspace esté abierto, y RepoDeck pregunta antes de perderlos.
  - Given comentarios sin enviar, when voy a otra pantalla o a otro workspace y vuelvo, then están todos.
  - Given comentarios sin enviar, when cierro el workspace o la app, then RepoDeck dice cuántos son y pide confirmar. No se guardan en disco.
- **R9** — Todo se puede usar con el teclado, está en español y en inglés, y pasa la prueba de contraste en los seis temas.

**Minimum shippable**: R1, R2, R3, R4, R5, R6, R7, R8, R9, E1, E2, E3, E4, E5, E6

## Non-goals

- Hacer commit, descartar cambios o subirlos desde esta pantalla.
- Revisar commits ya hechos, ramas o pull requests.
- Comentar un rango de líneas, un archivo completo, una imagen o un binario.
- Guardar los comentarios en el repo, en GitHub o para otra persona.
- Reemplazar la vista de un repo, que sigue igual.
- Que otro agente revise los cambios: está en «Para después» de la hoja de ruta.
- Marcar si el agente resolvió cada comentario.

## Edge cases & error behavior

- **E1** — When Git falla o no responde en un repo, the system lo muestra en su grupo con el motivo y sigue mostrando los demás.
- **E2** — When un repo no está clonado, the system no lo muestra. When tiene archivos por resolver de una unión, lo dice en su grupo y lleva a la vista del repo.
- **E3** — When el archivo cambia después de comentar, the system mueve el comentario con su línea si el texto de esa línea sigue una sola vez en lo que se muestra. Si no, lo conserva en la lista del pie con el aviso «La línea cambió» y lo envía con el texto original.
- **E4** — When el agente trabaja, espera una respuesta, tiene algo a medio escribir en su terminal o no informa su estado, the system no envía, dice por qué junto al botón y conserva los comentarios.
- **E5** — When el agente elegido se cierra, the system conserva los comentarios y pide elegir otro.
- **E6** — When una línea comentada tiene más de 500 caracteres, the system envía los primeros 500 y lo indica. El comentario nunca se corta.
- **E7** — When hay 20 repos y 500 archivos sin commit, the system dibuja la pantalla en menos de 16 ms por cuadro después de leerlos, medido en el entorno de pruebas del proyecto.
- **E8** — When la ventana tiene el tamaño mínimo (760 × 460), the system deja a la vista el botón de enviar y desplaza la lista, el código y los comentarios por separado.

## Decisions

- 2026-12-28 El diseño de partida es Claude Design, «Propuestas», C1 a C3. Según la sesión original, el usuario aprobó la propuesta; esa respuesta no está en el repo ni en el chat del proyecto.
- 2026-12-28 Comprobado, tablero C3 — los comentarios se envían a «Moneda en los pedidos», que en la misma imagen está pidiendo permiso. Las verificaciones no dejan enviar en ese estado, porque el mensaje se cruzaría con la pregunta. El tablero se corrige.
- 2026-12-28 Comprobado, envío — `feat/verificaciones-agente` ya reconoce lo escrito a medias en la terminal y quita los `@` de un mensaje; se reutiliza.
- 2026-12-28 Falta dibujar: cambiar y quitar un comentario, sin cambios, un repo con error, «La línea cambió», el botón apagado con su motivo, la ventana mínima y la versión en inglés.
- 2026-12-28 A un agente ocupado no se le envía: se dice por qué y los comentarios esperan, sin cola (respuesta del usuario; E4).
- 2026-12-28 Los comentarios se pueden enviar a un agente nuevo, con el mensaje escrito para confirmarlo (respuesta del usuario; cambia R6).
- 2026-12-28 Los comentarios sin enviar no se guardan en disco, y se pregunta antes de cerrar (respuesta del usuario; cambia R8).
- 2026-12-28 El usuario aprobó todas las recomendaciones y pidió implementar («con todas, implementalo todo»). Con eso la spec queda aprobada y el plan y las tareas no esperan otra revisión. Sí esperan su visto bueno las pantallas que no ha visto y cualquier dependencia nueva.
- 2026-12-29 El usuario aprobó las pantallas nuevas: A4, A5, B4, C3 corregido y C4 a C8, en español e inglés («Aprobar todas»).
- 2026-12-29 Un comentario cuya línea se repite solo se mueve si sus líneas vecinas no dejan dudas; ante la duda queda como «La línea cambió» (E3).
- 2026-12-29 Si la persona edita el mensaje en «Nuevo agente», el envío sigue a ese agente y, cuando recibe su pedido, borra solo los comentarios cuyo bloque (lugar, línea y texto) venga entero; sin ninguno, no borra nada.

## Open questions

Ninguna.

## Success criteria

- **SC1** — Claude Code, con tres comentarios en dos repos, cambia los tres lugares pedidos en al menos 9 de 10 intentos · **Signal**: resultado de la prueba con Claude Code real · **Read at**: la salida de esa prueba en un computador con sesión iniciada · **Emitted by**: la prueba con Claude Code real que sumará el plan
