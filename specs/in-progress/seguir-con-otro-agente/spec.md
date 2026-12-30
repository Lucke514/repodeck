<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Spec: Seguir con otro agente

> Status: approved
> Owner: Lucas Gonzalez
> Sign-off: — the session's user holds all of these: el contenido de la spec · lo que se envía de una conversación a otro agente (R4, R5)
> Tracking: — this project tracks work in the repo only
> Last updated: 2026-12-30

## Objective

Cuando un agente llega a su límite, la persona pasa el trabajo a otro sin salir de RepoDeck ni explicarlo de nuevo. Hoy la app solo dice «Se cortó» y ofrece retomar con el mismo agente, que sigue sin cupo.

## Users & scenarios

- **Quien se queda sin cupo a mitad de un trabajo**: quiero que otro agente lo siga desde donde quedó, para no esperar horas ni volver a contar todo.
- **Quien quiere cambiar de agente sin haber llegado al límite**: quiero pasarle el trabajo a otro cuando el que uso no avanza.
- **Quien trabaja con código de un cliente**: quiero ver qué sale de una conversación antes de que lo reciba otro servicio.
- **Surfaces**: UI (la barra de un agente que ya no sigue, la ventana «Seguir con otro agente», «Reiniciar», la fila del agente y el aviso del sistema)
- **Operational criteria**: Text & locale: R9 · Operational signal: R1, R8 · Degradation: E1, E2, E3 · Partial failure: E4
  - Accessibility (UI surface only): el proyecto revisa el contraste de cada tema con una prueba y da nombre a cada control para los lectores de pantalla. Keyboard reach: R9 · Focus behavior: R9 · Contrast: R9 · Error announcement: E4
- **Sensitive ground**: lo conversado puede traer datos privados, y pasa de un servicio a otro
  - Access control: R5 · Traceability: R7 · Data handling: R4, R5 · Data lifecycle: non-goal · Repeat-request correctness: E5

## Requirements

- **R1** — RepoDeck distingue a un agente que llegó a su límite de uno que se cortó por otra causa.
  - Given Claude Code o Codex sin cupo a mitad de un trabajo, then su fila y la barra de abajo dicen que llegó a su límite, con el mensaje del propio programa, que suele traer la hora en que vuelve.
  - Given un corte por falta de red o por un error del servicio, then sigue diciendo «Se cortó».
  - Given que el agente vuelve a trabajar, solo o porque la persona le escribe, then deja de decir que llegó a su límite.
- **R2** — Un agente en su límite ofrece «Seguir con otro agente».
  - Given uno en su límite, when miro la barra de abajo, then la acción principal es «Seguir con otro agente», y también puedo reintentar o cerrar.
- **R3** — La ventana «Seguir con otro agente» recomienda uno, ya elegido y con el motivo, y nada se abre hasta que la persona confirma.
  - Se recomienda en el orden de «Nuevo agente», sin contar el que se deja ni otro que esté en su límite.
  - Given Claude Code en su límite y Codex como el último usado antes en `api`, then recomienda Codex y lo dice.
  - Given que Codex también llegó a su límite, then recomienda Antigravity. Codex dice que llegó a su límite y se puede elegir igual, porque el cupo pudo volver.
  - Given el agente que se deja, then se ve y no se puede elegir.
  - Modelo, esfuerzo y permisos parten como en «Nuevo agente»: no se copian los del agente anterior.
- **R4** — El otro agente recibe un mensaje con lo que se pidió, lo último que respondió el anterior y los cambios sin commit.
  - Given una conversación de Claude Code, then el mensaje trae los pedidos de la persona en orden, la última respuesta, la rama y los nombres de los archivos sin commit, y le pide revisar esos cambios sin deshacerlos.
  - Given una de Codex o de Antigravity, then trae el pedido con que se abrió, si lo hubo, la rama y los archivos, y la ventana avisa que falta lo demás.
  - Given un trabajo en todo el workspace, then trae los archivos de cada repo con cambios.
  - No trae el contenido de los archivos, la salida de los comandos ni las imágenes.
  - El mensaje tiene 20.000 caracteres como máximo. Si no cabe, conserva el primer pedido, los últimos y la última respuesta, y dice que se quitó una parte.
  - Lo citado va delimitado, y ningún `@` adjunta archivos.
- **R5** — La persona ve y edita el mensaje completo antes de que se envíe.
  - Given la ventana abierta, then dice de dónde sale el texto y a qué agente se envía, y nada sale del computador hasta pulsar «Seguir con …».
  - Given que borro una parte, then el otro agente no la recibe.
  - Given que cambio de agente después de editar, then se conserva lo editado.
- **R6** — Al confirmar, el agente anterior se detiene y después se abre el otro, en la misma carpeta.
  - Given Claude Code en `api`, when confirmo Codex, then se abre Codex en `api`, con el mensaje enviado, y queda en el lugar del anterior.
  - Given el anterior esperando que vuelva su cupo, then ya no sigue solo: nunca trabajan los dos sobre los mismos archivos por este cambio.
- **R7** — La conversación anterior queda guardada y la nueva conserva el nombre del trabajo.
  - Given que pasé «Moneda en los pedidos» a Codex, then la fila nueva dice «Moneda en los pedidos» mientras Codex no le ponga otro nombre.
  - Given que vuelve el cupo, then la conversación con Claude Code se puede retomar desde las guardadas, y cada una dice de qué agente es.
- **R8** — El aviso del sistema de un agente que se cortó dice cuando fue por su límite.
  - Given los avisos activos y el agente fuera de la vista, when llega a su límite, then el aviso lo dice y al pulsarlo se abre ese agente.
- **R9** — Todo lo nuevo se usa con el teclado, está en español y en inglés, y pasa la prueba de contraste en los seis temas.
  - Given que abro la ventana, then el foco parte en el mensaje; al cancelar, vuelve al botón que la abrió.
- **R10** — «Reiniciar» ofrece seguir con otro agente aunque no haya un límite.
  - Given un agente abierto, when pulso «Reiniciar», then puedo elegir «Con otro agente» y llego a la misma ventana.
  - Given que está trabajando, then la ventana dice que se va a detener.
  - Es también la salida cuando RepoDeck no reconoce el límite.

**Minimum shippable**: R1, R2, R3, R4, R5, R6, R7, R9, R10, E1, E2, E4, E5

## Non-goals

- Pasar el trabajo sin que la persona confirme, o dejarlo programado.
- Mostrar cuánto cupo queda o avisar antes de llegar al límite.
- Leer los archivos de conversación de Codex y Antigravity.
- Pedirle un resumen al agente anterior: sin cupo no puede responder.
- Llevar al otro agente las skills, los permisos aceptados o las instrucciones del `CLAUDE.md`. La ventana avisa lo último, como «Nuevo agente».
- Pasarle a la conversación original lo que hizo el otro. Al retomarla, el código ya está cambiado.
- Quitar solo lo privado del mensaje: la persona lo revisa.
- Borrar o exportar lo conversado: cada programa guarda lo suyo, y RepoDeck no guarda el mensaje.

## Edge cases & error behavior

- **E1** — When ningún otro agente está listo, the system lo dice, muestra qué le falta a cada uno y ofrece «Abrir Ajustes». El trabajo queda como estaba.
- **E2** — When no se puede leer la conversación o los cambios, the system arma el mensaje con lo que tiene y dice qué falta. Sin nada que citar, el mensaje queda para que la persona lo escriba, y no deja seguir vacío.
- **E3** — When el programa cambia cómo avisa su límite, the system dice «Se cortó», como hoy, y no inventa un límite.
- **E4** — When el otro agente no se puede abrir, the system lo dice, conserva el mensaje para reintentar y deja la conversación anterior lista para retomar.
- **E5** — When se confirma dos veces seguidas, the system abre un solo agente.
- **E6** — When el agente anterior vuelve a trabajar o se cierra con la ventana abierta, the system conserva el mensaje y muestra su estado al día.
- **E7** — When la conversación anterior no se puede retomar, porque el programa no informó cuál es, the system lo dice en la ventana en vez de prometer que queda guardada.

## Decisions

- 2026-12-28 La app recomienda el agente y la persona confirma (respuesta del usuario).
- 2026-12-29 Comprobado, Claude Code 2.1.358 con un servicio simulado que responde 429: avisa `StopFailure` con `error: "rate_limit"` y el mensaje, e informa `state=error` con el mismo texto por OSC 7501. Hoy RepoDeck no escucha `StopFailure`.
- 2026-12-29 Comprobado, Codex 0.180.0 con un servicio simulado que responde `usage_limit_reached`: informa `state=error` sin mensaje, y en la pantalla queda «You've hit your usage limit … try again at …». No tiene un hook para esto (<https://learn.chatgpt.com/docs/hooks>).
- 2026-12-29 Antigravity, solo según su documentación: su línea de estado trae `quota`, con lo que queda y cuándo vuelve, y `agent_state: error` (<https://antigravity.google/docs/cli/statusline/>). Qué informa al agotarse no se ha visto. Hasta verlo, vale «Se cortó» y la salida de R10.
- 2026-12-29 Con una cuenta de claude.ai, Claude Code espera y sigue solo cuando vuelve el cupo (<https://code.claude.com/docs/en/interactive-mode>). Por eso el anterior se detiene antes de abrir el otro. Con una cuenta real no se ha visto qué estado informa mientras espera: es la primera tarea.
- 2026-12-29 Propuesta: el anterior se detiene — because, si queda abierto, los dos pueden cambiar los mismos archivos.
- 2026-12-29 Propuesta: el mensaje lo arma RepoDeck con lo que ya lee, y la persona lo edita — because el agente sin cupo no puede resumir, y así se ve todo lo que sale.
- 2026-12-29 Propuesta: de Codex y Antigravity va solo el primer pedido y los cambios — because la documentación de Codex dice que el formato de sus conversaciones no es estable.
- 2026-12-29 Propuesta: también se puede pasar el trabajo sin un límite, desde «Reiniciar» — because es el mismo camino y cubre los límites que no se reconozcan.
- 2026-12-29 Propuesta: el spec, el plan, las tareas y las pantallas se aprueban juntos — because el usuario pidió avanzar rápido.
- 2026-12-29 Propuesta, pantallas: Claude Design, «Propuestas», `SeguirLimite`, `SeguirVentana`, `SeguirReiniciar` y `SeguirEstados`, con su versión en inglés.
- 2026-12-30 Aprobación: el usuario escribió «continua con todo», sin elegir una opción en la tarjeta. Se lee como aprobar la spec, el plan, las tareas y las pantallas, incluida la entrada desde «Reiniciar» (R10). Se le avisó de esta lectura para que pueda corregirla.

## Open questions

Ninguna.

## Success criteria

- **SC1** — En los 30 días siguientes a la entrega, Lucas pasa al menos un trabajo a otro agente al llegar a un límite y lo termina sin salir de RepoDeck · **Signal**: dos conversaciones del mismo trabajo, de agentes distintos · **Read at**: las conversaciones guardadas en su computador · **Emitted by**: C4
- **SC2** — En esos trabajos, el segundo agente no pide que le expliquen de nuevo qué hacer en al menos 4 de cada 5 · **Signal**: su primera respuesta · **Read at**: RepoDeck, en el uso diario · **Emitted by**: C2
