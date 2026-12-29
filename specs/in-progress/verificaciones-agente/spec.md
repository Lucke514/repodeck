<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Spec: Verificaciones de cada repo

> Status: approved
> Owner: Lucas Gonzalez
> Sign-off: — the session's user holds all of these
> Tracking: — this project tracks work in the repo only
> Last updated: 2026-12-29

## Objective

Cada repo declara cómo se comprueba su trabajo, por ejemplo con `npm test`, y RepoDeck lo corre cuando un agente termina. Hoy «Terminó» solo significa que el agente dejó de escribir: para saber si lo que hizo funciona hay que correr las pruebas a mano.

## Users & scenarios

- **Quien trabaja con agentes**: cuando un agente termina, quiero ver en su fila si las verificaciones pasaron, para revisar primero lo que funciona.
- **Quien recibe un fallo**: quiero ver la salida y enviársela al agente con un botón, para no copiarla a mano.
- **Quien define las verificaciones**: como responsable de un workspace, quiero declararlas una vez por repo, para que valgan para todo el equipo y cualquier agente.
- **Quien clona un workspace**: quiero ver qué comandos trae antes de que corran en mi computador.
- **Surfaces**: UI (la sección «Verificaciones» de Configurar, la fila del agente y la salida), background job (los comandos que corren solos) y configuración (el archivo compartido).
- **Operational criteria**: Load & volume: R9, E5 · Text & locale: R1, R4 · Operational signal: R4 · Degradation: E1, E2, E5 · Configuration: R1, E8
  - Accessibility (UI surface only): el proyecto revisa el contraste de cada tema con una prueba y da nombre a cada control para los lectores de pantalla. Keyboard reach: R1 · Focus behavior: R2 · Contrast: R1 · Error announcement: R4
- **Sensitive ground**: none touched

## Requirements

- **R1** — La sección «Verificaciones» de Configurar muestra, agrega, cambia, ordena y quita las verificaciones de cada repo, cada una con un nombre y un comando.
  - Given un workspace sin verificaciones, when la abro, then veo sus repos sin ninguna y nada corre solo.
  - Given que agregué «Pruebas» con `npm test` en `api`, when guardo, then queda en un archivo que se comparte con el workspace, y otra persona que lo clona la ve igual.
  - Todo se puede usar con el teclado, está en español y en inglés, y pasa la prueba de contraste en los seis temas.
- **R2** — Un comando no corre en un computador hasta que una persona lo acepta ahí.
  - Given un workspace recién clonado con verificaciones, when lo abro, then no corre ninguna, y RepoDeck muestra los comandos para aceptarlos.
  - Given un comando que cambió fuera de Configurar, por un agente o un pull, when un agente termina, then ese repo no se verifica y la fila lo dice, hasta que acepte el cambio.
  - Given que agregué o cambié el comando en Configurar, when guardo, then ya está aceptado en este computador.
  - Given un repo con otro comando sin aceptar que no escribí en Configurar, when guardo, then no se acepta ninguno de ese repo y RepoDeck vuelve a preguntar.
  - Al pedir la aceptación, el foco no parte en el botón que acepta.
- **R3** — Cuando un agente termina, RepoDeck corre las verificaciones de los repos cuyo contenido cambió mientras trabajaba.
  - Given un agente que cambió `api` y no `web`, when termina, then corren las de `api` y no las de `web`.
  - Given un agente que solo respondió una pregunta, when termina, then no corre nada.
  - Given un repo cuyo contenido es igual al de la última verificación, when un agente termina, then no corre otra vez y vale ese resultado.
  - Given un repo que cambió durante su verificación, when termina un agente de otro repo que trabajó en ese lapso y el repo cambió durante su turno, then corre otra vez, a lo más una por cada turno que termina.
  - Cuentan los commits nuevos, los cambios sin commit y los archivos nuevos que Git no ignora.
- **R4** — La fila del agente dice si sus verificaciones están corriendo, pasaron o fallaron.
  - Given verificaciones en curso, then dice «Verificando» con un indicador que se mueve.
  - Given que todas pasaron, then dice «Verificado».
  - Given que falló «Pruebas» en `api`, then dice «Falla Pruebas», y al abrir el detalle se ve el repo.
  - Given un repo sin verificaciones, then la fila se ve como hoy.
  - El mismo estado se ve en «Todos los agentes».
- **R5** — La salida de cada verificación se puede leer mientras corre y después.
  - Given una que falló, when abro su salida, then veo el comando, el código con que terminó, cuánto tardó y lo que escribió.
- **R6** — «Enviar al agente» le manda al agente lo que falló.
  - Given que falló `npm test` en `api`, when lo pulso, then el agente recibe el repo, el comando, el código y el final de la salida, sin códigos de color, y parte a trabajar.
  - Given que fallaron varias, then recibe todas en un solo mensaje.
  - RepoDeck nunca lo envía por su cuenta.
- **R7** — Si el agente vuelve a trabajar, las verificaciones en curso de los repos que cambió se detienen y corren de nuevo cuando termina.
  - Given una verificación detenida así, then no se cuenta como fallo y no quedan procesos suyos corriendo.
- **R8** — «Verificar ahora» corre las verificaciones de los repos que cambió el agente aunque nada haya cambiado desde la última vez.
- **R9** — Corren como máximo dos repos a la vez, y las de un mismo repo, una después de otra en el orden declarado.
  - Given que falla la primera, then las demás corren igual, para mostrar todo lo que hay que arreglar.
- **R10** — Los comandos corren en la carpeta del repo y encuentran los mismos programas que una terminal de RepoDeck.
  - Given Node instalado con un administrador de versiones que la persona carga en su terminal, when corre `npm test`, then usa ese mismo Node.

**Minimum shippable**: R1, R2, R3, R4, R5, R6, R7, R9, R10, E1, E2, E3, E4, E5, E8

## Non-goals

- Bloquear commits o subidas cuando una verificación falla. Un fallo solo se avisa.
- Enviar el fallo al agente sin que la persona lo pida. Queda para otra entrega.
- Avisar con una notificación del sistema: es parte de «Enterarme sin mirar», en la etapa de interfaz.
- Verificar los cambios que una persona hace fuera de un agente.
- Proponer comandos leyendo `package.json` o `Cargo.toml`.
- Verificar solo los archivos que cambiaron: el comando decide qué corre.
- Conservar los resultados al cerrar RepoDeck.

## Edge cases & error behavior

- **E1** — When un comando no existe o no se puede ejecutar, the system lo cuenta como fallo y muestra lo que dijo la terminal.
- **E2** — When una verificación pasa de 10 minutos, the system la detiene con todos sus procesos, la cuenta como fallo y dice que se acabó el tiempo.
- **E3** — When el contenido del repo cambia durante la verificación y había un agente trabajando ahí, the system no da el resultado por bueno y verifica de nuevo cuando ese agente termina.
- **E4** — When el propio comando cambia archivos del repo y ningún agente trabajaba ahí, the system vale el resultado, dice que cambiaron archivos y no vuelve a correr solo, salvo lo que dice R3 si trabajaba un agente de otro repo. Si ese agente se corta, el resultado sigue valiendo.
- **E5** — When la salida es muy larga, the system conserva el final, dice que se cortó y sigue respondiendo. Al agente le envía como máximo las últimas 200 líneas o 16 KB, lo que sea menos.
- **E6** — When el agente está trabajando o espera una respuesta, the system no permite «Enviar al agente» y dice por qué. When se cerró, el envío retoma su conversación.
- **E7** — When dos agentes cambiaron el mismo repo, the system lo verifica una sola vez y muestra el resultado en los dos.
- **E8** — When el archivo compartido está mal escrito, the system no corre ninguna verificación nueva ni guarda encima, y muestra el archivo y la línea.
- **E9** — When un comando espera que alguien escriba, the system no le da entrada: termina por su cuenta o por tiempo.
- **E10** — When se cierra RepoDeck o el workspace, the system detiene las verificaciones con todos sus procesos.
- **E11** — When un agente se corta o se cierra antes de terminar, the system no verifica solo, y «Verificar ahora» sigue disponible.
- **E12** — When el repo que declara verificaciones ya no está en el workspace o no está clonado, the system no corre nada ahí y conserva lo declarado.

## Decisions

- 2026-12-28 Corren solas al terminar, solo si el repo cambió, y también con un botón (respuesta del usuario) — because un agente «termina» en cada respuesta, y correr todo cada vez gasta computador sin decir nada nuevo.
- 2026-12-28 La persona envía el fallo al agente (respuesta del usuario) — because cada envío gasta su cupo.
- 2026-12-28 Un fallo no bloquea la subida (respuesta del usuario) — because a veces se sube trabajo a medias para respaldarlo o para que GitHub lo pruebe.
- 2026-12-28 Los comandos piden aceptación también la primera vez, a diferencia de las reglas de commits — because aquí lo que llega con el workspace se ejecuta en el computador de quien lo abre.
- 2026-12-28 Las verificaciones son de cada repo, sin un valor común del workspace — because el comando depende de lo que usa cada repo.
- 2026-12-28 Se corren todas aunque falle una — because así el agente recibe de una vez todo lo que hay que arreglar.
- 2026-12-28 El límite es de 10 minutos y dos repos a la vez, sin opción para cambiarlos — because evita una configuración más; se revisa si alguien lo necesita.
- 2026-12-28 El usuario aprobó la spec, y después el plan, las tareas y los siete tableros de Claude Design (versión 1798478930-5db9).
- 2026-12-28 «Enviar al agente» y «Verificar ahora» esperan a que terminen todas las verificaciones en curso — because así el agente recibe todos los fallos juntos.
- 2026-12-28 La salida se muestra en un solo color — because casi todas las herramientas no colorean cuando no escriben en una terminal.
- 2026-12-28 El usuario aprobó `tempfile` como dependencia directa — because la app ya la incluía a través del actualizador.
- 2026-12-28 Se vuelve a pedir aceptación si un comando cambia, se quita o cambia de lugar, y no si solo cambia su nombre — because el nombre no ejecuta nada.
- 2026-12-28 Guardar en Configurar no acepta un repo que tiene otro comando sin aceptar: se vuelve a preguntar (respuesta del usuario) — because guardar aprobaría de paso un comando que quizás no miró.
- 2026-12-29 Si el repo cambia mientras se verifica y trabaja un agente de otro repo, el resultado se muestra y se verifica otra vez cuando ese agente termina (respuesta del usuario) — because RepoDeck no puede saber quién hizo el cambio, y «Verificado» tiene que ser confiable.

## Open questions

Ninguna.

## Success criteria

- **SC1** — En los 30 días siguientes a declarar verificaciones en el workspace de RepoDeck, al menos 9 de cada 10 veces que un agente termina con cambios su fila dice si pasaron, sin que nadie las corra a mano · **Signal**: la fila del agente · **Read at**: RepoDeck, en el uso diario · **Emitted by**: la fila de R4
- **SC2** — Claude Code corrige un fallo recibido con «Enviar al agente», sin más ayuda, en al menos 8 de 10 intentos · **Signal**: la verificación siguiente pasa · **Read at**: RepoDeck en un computador con sesión iniciada · **Emitted by**: la fila de R4
