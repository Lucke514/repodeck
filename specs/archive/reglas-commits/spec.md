<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Spec: Reglas de commits

> Status: implemented
> Owner: Lucas Gonzalez
> Sign-off: — the session's user holds all of these
> Tracking: — this project tracks work in the repo only
> Last updated: 2026-12-28

## Objective

El equipo escribe una vez sus reglas para los commits y RepoDeck las hace cumplir en todo lo que se abre desde él, con cualquier agente. Hoy solo se le piden al agente, que puede olvidarlas: lo que no cumple se descubre en la revisión, o llega a `main`.

## Users & scenarios

- **Quien define las reglas**: como responsable de un workspace, quiero fijar el formato del mensaje, el máximo de archivos, las ramas protegidas y qué pasa con la firma de los agentes, para no repetirlo en las instrucciones de cada agente.
- **Quien trabaja con agentes**: cuando un agente hace un commit que no cumple, quiero que reciba el motivo y lo corrija solo, para no revisar cada mensaje.
- **Quien colabora en el workspace**: al abrirlo en mi computador, quiero que rijan las mismas reglas sin configurar nada.
- **Quien escribe a mano**: si mi commit desde una terminal de RepoDeck no cumple, quiero saber qué regla falló y cómo corregirlo.
- **Surfaces**: UI (la sección «Reglas» de Configurar y la fila del agente), CLI (lo que Git muestra al rechazar) y configuración (el archivo de reglas).
- **Operational criteria**: Text & locale: R2, R5 · Operational signal: R10 · Degradation: E9 · Configuration: R1, E8
  - Accessibility (UI surface only): el proyecto revisa el contraste de cada tema con una prueba y da nombre a cada control para los lectores de pantalla. Keyboard reach: R2 · Focus behavior: R11 · Contrast: R2 · Error announcement: E8
- **Sensitive ground**: none touched

## Requirements

- **R1** — Las reglas de un workspace se guardan en un archivo que se comparte con él.
  - Given un workspace publicado con reglas, when otra persona lo clona y lo abre en RepoDeck, then rigen las mismas reglas sin configurar nada.
  - Given un workspace sin ese archivo, when alguien hace un commit o una subida, then todo funciona como hoy.
- **R2** — La sección «Reglas» de Configurar muestra y cambia cada regla, y reemplaza a «Atribución».
  - Given un workspace sin reglas, when la abro, then están apagadas y veo una propuesta para activar: quitar la firma de los agentes, mensajes `tipo: descripción`, 20 archivos como máximo y la rama principal de cada repo protegida.
  - Given que cambié una regla, when guardo, then rige desde el siguiente commit, también en las terminales y los agentes ya abiertos.
  - Given una «Atribución» ya configurada, when abro «Reglas», then ese ajuste sigue ahí y vale lo mismo que antes.
  - Todo se puede usar con el teclado, está en español y en inglés, y pasa la prueba de contraste en los seis temas.
- **R3** — Un repo puede tener un valor distinto para cualquier regla.
  - Given un máximo de 20 archivos y una excepción de 50 en `api`, when hay un commit de 30 archivos, then pasa en `api` y se rechaza en `web`.
  - En «Reglas» se ve qué repos tienen excepciones y cuáles son.
- **R4** — Un commit hecho desde RepoDeck queda sin la firma de los agentes cuando la regla está activa.
  - Given un mensaje con `Co-Authored-By` de un agente conocido, una línea de «generado con» o el enlace a su sesión, when se hace el commit, then el historial guarda el mensaje sin esas líneas y el commit no se rechaza.
  - Given un `Co-Authored-By` de una persona, when se hace el commit, then esa línea se conserva.
  - Vale para Claude Code, Codex y Antigravity desde esta entrega, aunque RepoDeck todavía abra solo Claude Code.
- **R5** — Un commit cuyo mensaje no tiene el formato pedido se rechaza y Git muestra el motivo.
  - Given los tipos `feat` y `fix`, when el mensaje es `cambios varios`, then no se crea el commit y la salida dice qué regla falló, el mensaje recibido, los tipos permitidos y un ejemplo válido.
  - Given el mismo caso, when el mensaje es `fix: corrige el total` o `fix(api): corrige el total`, then pasa.
  - La salida sale en el idioma elegido en RepoDeck.
- **R6** — Un commit con más archivos que el máximo se rechaza y Git muestra cuántos lleva y cuántos se permiten.
  - Un archivo movido o renombrado cuenta como uno, igual que lo cuenta Git.
- **R7** — Un commit hecho sobre una rama protegida se rechaza y Git dice cómo pasar el trabajo a otra rama.
- **R8** — Una subida que incumple las reglas se detiene antes de que salga algo del computador.
  - Given un commit que entró con `--no-verify`, `cherry-pick`, `rebase` o `revert` y no cumple, when se hace `git push`, then no se sube nada y la salida nombra cada commit y la regla que falla.
  - Given una rama protegida, when se intenta subir a ella o borrarla en el remoto, then se detiene, sin importar desde qué rama local.
  - Solo se revisan los commits que el remoto todavía no tiene.
- **R9** — Los hooks propios de cada repo siguen corriendo, y RepoDeck no cambia ningún archivo ni ajuste de Git del repo.
  - Given un repo con husky, lefthook o hooks en `.git/hooks`, when se hace un commit o una subida, then corren con la misma entrada, y si uno falla, Git se detiene igual que hoy.
  - Las reglas se revisan antes que esos hooks. Lo que un hook del repo cambie después se revisa al subir (R8).
  - Given las herramientas lefthook, pre-commit, husky y Git LFS, when se instalan desde una terminal de RepoDeck, then dejan sus hooks en el repo igual que hoy.
  - Given el mismo repo abierto fuera de RepoDeck, when se hace un commit, then no queda rastro de las reglas.
- **R10** — Cuando un agente termina, su fila muestra los commits de esa sesión que no cumplen.
  - Given un commit que no cumple, when el agente termina, then la fila dice cuántos hay y, al abrirla, cuáles son, qué regla falla en cada uno y si ya se subieron.
  - Given que ya vi esos commits, when pulso la fila otra vez, then voy directo al agente, y la lista sigue en «Todos los agentes».
  - Given que todos cumplen, when termina, then la fila se ve como hoy.
- **R11** — Desde ese aviso se pueden deshacer los commits que no cumplen sin perder sus cambios.
  - Given que son los últimos de la rama y no se han subido, when elijo deshacerlos y confirmo, then salen del historial y sus cambios quedan listos para un commit nuevo.
  - La confirmación nombra los commits y parte con el foco en «Cancelar».
- **R12** — Un cambio en las reglas hecho fuera de Configurar no rige hasta que una persona lo acepta en RepoDeck.
  - Given un agente que edita el archivo de reglas, when intenta un commit, then siguen rigiendo las anteriores y RepoDeck muestra qué cambió, para aceptarlo o rechazarlo.
  - Given un cambio que llega con un pull, when abro el workspace, then pasa lo mismo.
  - Given un cambio por aceptar, when estoy en el workspace, then la barra lateral lo avisa y lleva a «Reglas».
  - Given un cambio por aceptar, when lo rechazo, then el archivo vuelve a las últimas reglas aceptadas.
  - La primera vez que se abre un workspace en un computador, sus reglas rigen de inmediato, salvo que el archivo esté mal escrito. En ese caso no se pueden hacer commits ni subidas hasta corregirlo y aceptarlo en RepoDeck.
- **R13** — Con reglas activas, RepoDeck pide Git 2.54 o más nuevo para trabajar en ese workspace.
  - Given un Git anterior, when intento abrir un agente o correr un script, then no se abre y veo la versión que tengo, la que hace falta y cómo actualizarla.
  - Given el mismo caso, when abro una terminal, then se abre, para poder actualizar, y el aviso dice que ahí las reglas no rigen.
  - Given un workspace sin reglas, when el Git es anterior, then todo funciona como hoy.

**Minimum shippable**: R1, R2, R4, R5, R6, R7, R8, R9, R13, E1, E2, E3, E4, E6, E8, E9

## Non-goals

- Cubrir lo que se hace fuera de RepoDeck: otro editor, otra terminal o la web de GitHub. Para eso están las reglas de GitHub.
- Impedir que alguien se salte los controles a propósito, por ejemplo quitando la variable de entorno, usando `git push --no-verify` o creando commits por la API de GitHub. Lo que quede en el repo local se muestra en R10; lo creado por la API, no.
- Correr pruebas u otras verificaciones antes de dar un agente por listo: es `verificaciones-agente`.
- Cambiar el historial que ya está en el remoto.
- Reglas para el texto de los pull requests. La opción actual de «Atribución» para los PR se conserva igual.
- Que RepoDeck le pida solo al agente corregir lo que muestra R10. Al rechazar un commit o una subida, el agente ya recibe el motivo.
- Escribir reglas propias con expresiones regulares.

## Edge cases & error behavior

- **E1** — When el commit une dos ramas, the system no revisa el formato ni la cantidad de archivos, pero sí la rama protegida y la firma.
- **E2** — When el repo todavía no tiene commits, the system permite el primero en cualquier rama y con cualquier cantidad de archivos, y permite subir una rama protegida si todavía no existe en el remoto.
- **E3** — When el mensaje es el que Git escribe para `revert`, the system lo acepta como válido.
- **E4** — When el mensaje empieza con `fixup!`, `squash!` o `amend!`, the system acepta el commit y detiene la subida mientras siga ahí.
- **E5** — When el commit es del repo del workspace y no de uno de sus repos, the system aplica el formato, el máximo y la firma, y solo protege su rama principal si alguien lo activa.
- **E6** — When al quitar la firma el mensaje queda vacío, the system rechaza el commit y pide un mensaje.
- **E7** — When dos agentes trabajaron a la vez en el mismo repo, the system muestra el commit que no cumple en los dos y lo dice.
- **E8** — When el archivo de reglas está mal escrito, the system sigue con las últimas reglas aceptadas y muestra en «Reglas» el archivo y la línea del error, sin guardar nada encima. Si nunca hubo reglas aceptadas, rechaza el commit y explica por qué.
- **E9** — When RepoDeck no puede revisar un commit o una subida, por ejemplo porque la app se movió, the system lo rechaza y dice que hay que reabrir la terminal.
- **E10** — When un commit que no cumple ya se subió, o tiene encima otro que sí cumple, the system lo muestra y explica por qué no ofrece deshacerlo.
- **E11** — When el commit usa la carpeta de otro worktree o un submódulo del repo, the system aplica las reglas de ese repo.
- **E12** — When un commit cambia 20 archivos, the system suma menos de 300 ms a lo que tarda Git, medido en el entorno de pruebas del proyecto.

## Decisions

- 2026-12-27 Las reglas se hacen cumplir en Git y no en cada agente — because así valen para cualquier agente, también los que se sumen después.
- 2026-12-27 La firma se quita en vez de rechazar el commit — because corregirla no necesita al agente y evita un intento perdido.
- 2026-12-28 Una subida que no cumple se bloquea (respuesta del usuario) — because se comprobó con Git 2.43 que `--no-verify`, `cherry-pick`, `rebase` y `revert` no pasan por el control del mensaje, y que la subida sí pasa por el suyo en todos esos casos.
- 2026-12-28 Las reglas valen para agentes, terminales y scripts abiertos en RepoDeck (respuesta del usuario).
- 2026-12-28 Las reglas son del workspace, con excepciones por repo (respuesta del usuario).
- 2026-12-28 Los controles se agregan por variables de entorno, con los hooks por configuración de Git 2.54 — because se comprobó con esa versión que se suman a los del repo, corren antes y no estorban a lefthook, pre-commit, husky ni Git LFS. La alternativa, reemplazar `core.hooksPath`, falló: lefthook borró el control de RepoDeck y pre-commit no quiso instalarse.
- 2026-12-28 El usuario aprobó la spec ajustada, el plan, las tareas y las 11 pantallas («Aprobar y programar»).
- 2026-12-28 «La primera vez» (R12) es la primera vez que se abre el workspace en un computador, tenga reglas o no — because unas reglas que llegan después con un pull también son un cambio externo. Borrar el archivo también lo es: si no, un agente podría apagarlas así.
- 2026-12-28 E4 vale con la regla de formato activa — because sin ella ningún mensaje se revisa. Las ramas adicionales protegidas no valen para el repo del workspace, por E5.
- 2026-12-28 La firma de Antigravity se reconoce solo por su nombre — because no se conoce un correo suyo. Se confirma en la etapa de ese agente.
- 2026-12-28 Con un Git anterior, correr un script y abrir una terminal muestran el mismo aviso que abrir un agente, cada uno con su título, y solo las instrucciones de ese sistema (aprobado con las pantallas).
- 2026-12-28 «Activar reglas» guarda la propuesta de inmediato — because ya muestra completo lo que activa. Los cambios posteriores usan «Guardar».
- 2026-12-28 La firma en los commits es un solo control: quitarla, la de Claude Code o una propia — because «Ninguna» y «quitarla» harían lo mismo. Con las otras dos opciones, la regla R4 queda apagada para todos los agentes.
- 2026-12-28 Se pide Git 2.54 cuando hay reglas activas (respuesta del usuario) — because las versiones anteriores ignoran esos controles sin avisar.
- 2026-12-28 Las reglas se revisan antes que los hooks del repo (cambia R9) — because Git corre último el del repo. Si ese hook cambia el mensaje, lo detecta la subida.
- 2026-12-28 El commit y la subida que hace la propia app al publicar un workspace no pasan por las reglas — because los pide la persona en una pantalla que ya muestra qué sube.
- 2026-12-28 Un cambio externo de las reglas pide aceptarlo (R12) — because, si no, un agente podría relajarlas para que su commit pase. Es lo mismo que ya se hace con los scripts.
- 2026-12-28 La rama principal del workspace parte sin protección (E5) — because `docs/workspace-en-github.md` indica subir ahí los cambios del workspace.
- 2026-12-28 Si no se puede revisar, se rechaza (E9) — because dejar pasar en silencio rompería la garantía.
- 2026-12-28 El usuario aprobó la spec antes del plan, que se presenta después junto con las tareas y el diseño.
- 2026-12-28 La sección «Reglas», el aviso de la fila, la confirmación y la aceptación de cambios se dibujan en Claude Design y se aprueban antes del código — because lo pide `AGENTS.md`.
- 2026-12-28 Pulsar la fila abre la lista de commits solo la primera vez, y otra vez si aparece uno nuevo que no cumple (respuesta del usuario) — because un commit ya subido no se puede deshacer y el paso extra se repetiría en cada clic.
- 2026-12-28 No se deshace un commit en un repo donde trabaja un agente — because podría mezclar sus cambios con los del agente.
- 2026-12-28 Si el archivo estaba mal escrito la primera vez que se abrió, hay que aceptarlo cuando se corrija (cambia R12; aprobado por el usuario junto con los estados nuevos de «Reglas») — because, si no, un agente podía apagar las reglas al corregirlo.

## Open questions

Ninguna.

## Success criteria

- **SC1** — En los 30 días siguientes a activar las reglas en el workspace de RepoDeck, ningún commit nuevo hecho desde la app llega a GitHub con la firma de un agente, un formato inválido o más archivos que el máximo · **Signal**: historial de Git · **Read at**: `git log` del repo en GitHub · **Emitted by**: already exists
- **SC2** — Claude Code, sin ayuda, corrige y repite un commit rechazado por el formato en al menos 9 de 10 intentos · **Signal**: resultado de la prueba con Claude Code real · **Read at**: la salida de esa prueba en un computador con sesión iniciada · **Emitted by**: la prueba con Claude Code real que sumará el plan
