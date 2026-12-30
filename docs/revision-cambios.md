# Cambios sin commit

> Estado: activa
> Última actualización: 2026-12-29

## Qué hace

Junta en una pantalla los cambios sin commit de todos los repos del workspace. Comentas por línea y envías todos
los comentarios juntos a un agente. Desde aquí no se hace commit ni se descartan cambios.

## Cómo se usa

Ábrela con **Cambios**, en la barra lateral, o desde la [paleta de comandos](paleta.md). La fila dice cuántos
archivos sin commit hay.

### Qué archivos salen

Los cambiados, preparados, borrados y los nuevos que Git no ignora, agrupados por repo, con su rama y sus líneas.
Arriba está el total. Mientras la miras, se vuelve a leer cada pocos segundos.

El código se ve como en la [vista de un repo](repo.md), y ahí mismo se explica qué pasa con imágenes, binarios y
cambios muy largos. Sin líneas a la vista, no hay dónde comentar.

- Un repo sin cambios o sin clonar no sale.
- Si Git falla o no responde en un repo, su grupo dice por qué. Los demás siguen.
- Si un repo tiene archivos por resolver, su grupo ofrece **Ver** el repo en vez de listarlos.

### Comentar

Pulsa una línea agregada, quitada o sin cambios. Debajo se abre un cuadro: escribe y pulsa **Agregar
comentario**, o **Cancelar**. Un comentario vacío no se puede agregar. Lo escrito sin agregar sigue ahí si cambias
de archivo, pero no se envía.

El comentario queda bajo su línea, su archivo muestra cuántos tiene y todos salen en la lista del pie. Al pulsar
uno de la lista vas a su línea. Con sus botones lo puedes **Cambiar** o **Quitar**.

### Con el teclado

1. Llega a **Cambios** con ⌘B (Ctrl+Shift+B en Linux) y Tab, o usa la [paleta](paleta.md).
2. Con Tab llega a un archivo y pulsa Enter.
3. Con Tab llega a una línea. ↑ y ↓ cambian de línea; ← y → desplazan el código.
4. Enter abre el cuadro. Dentro, Enter agrega un salto de línea y Tab lleva a los botones.

Para cambiar o quitar, llega con Tab a la lista del pie. Enter sobre un comentario muestra su línea, y el Tab
siguiente lleva a **Cambiar** y **Quitar**.

### Si la línea cambia

El comentario se mueve con su línea si se puede saber con certeza cuál es: porque su texto sigue una sola vez, o
porque las líneas vecinas la distinguen de otras iguales. Si no, queda en la lista del pie con **La línea
cambió**. Se envía igual, con el texto que tenía la línea y ese aviso.

## Enviar

En **Enviar a** eliges un agente del workspace o **Nuevo agente**. Parte elegido un agente que trabaja en un repo
con comentarios, primero el que viste más recién. Si no hay, uno que trabaja en todo el workspace, y si tampoco,
**Nuevo agente**.

El botón **Enviar comentarios** manda un solo mensaje y te muestra a ese agente. Si está detenido, retoma su
conversación. Nada se envía sin que pulses el botón.

Cada comentario va con su repo, archivo, número y texto de la línea. El código va marcado como dato, y ningún `@`
adjunta archivos. De una línea de más de 500 caracteres van los primeros 500. Tu comentario va entero.

### Cuándo no se puede

El motivo sale junto al botón, y los comentarios se conservan:

- el agente está trabajando;
- espera tu respuesta, como un permiso o una pregunta;
- tiene algo a medio escribir en su terminal;
- no informa su estado (ver [Claude Code anterior](pantalla-trabajo.md#lo-que-conviene-saber)) o ya no tiene su
  conversación;
- es [Codex o Antigravity](codex-antigravity.md) y está abierto: elige otro o uno nuevo;
- el agente elegido se cerró: elige otro;
- hay un envío que todavía no se confirma.

No hay cola: envía cuando esté libre.

### Cuándo se borran

Los comentarios se borran cuando el mensaje aparece en la conversación del agente. Con Codex y Antigravity, cuya
conversación no se lee, cuando se ponen a trabajar en él. Si eso no pasa en 20 segundos,
sin contar lo que tarde en esperarte, o el agente se detiene, verás **No se confirmó que lo recibiera** y siguen
ahí. Antes de reenviar, mira su conversación y su terminal. Si el mensaje sí llegó, quita los comentarios a mano
para no repetirlo.

### Con un agente nuevo

Se abre **Nuevo agente** con el mensaje ya escrito, sin enviar. Los comentarios se borran cuando ese agente lo
recibe. Si cierras la ventana sin empezarlo, siguen ahí.

Puedes editar el mensaje. Solo se borran los comentarios cuyo bloque sigue entero: repo y archivo, línea, código y
comentario. Si cambias o quitas algo de un bloque, ese comentario se queda. El título «Comentario 1 de 3» no
cuenta.

## Lo que conviene saber

- **Los comentarios no se guardan en disco.** Siguen mientras el workspace esté abierto, aunque mires otra cosa.
- **RepoDeck pregunta antes de perderlos** al cerrar el workspace o la app, al reiniciar para actualizar y al
  borrar tus datos. Dice cuántos son y dónde están, contando los que escribiste y no agregaste.
