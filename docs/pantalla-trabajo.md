# Pantalla de trabajo

> Estado: activa
> Última actualización: 2026-12-31

## Qué hace

Trabajas en varios workspaces a la vez, cada uno en su pestaña, con varios agentes en cada uno. Un agente es
Claude Code, [Codex o Antigravity](codex-antigravity.md) sin modificar, en una terminal y con tu cuenta. RepoDeck
muestra cuál te espera y deja cambiar los ajustes de uno sin tocar los demás. De Claude Code muestra además lo
conversado.

## Cómo se usa

### Workspaces y agentes

- **Abrir otro workspace** (`+`) suma una pestaña. El número de una pestaña dice cuántos agentes te esperan.
- **Nuevo agente** pide qué hacer (puede quedar vacío), dónde (un repo o todo el workspace), qué agente, modelo,
  esfuerzo y permisos. Llega con [un agente recomendado](codex-antigravity.md#elegir-un-agente).
- La barra lateral lista los agentes, con su estado: te espera (por un permiso, una pregunta o para iniciar sesión),
  trabajando, listo, se cortó o sin actividad. Las terminales y `repos.sh` también están en la lista.
- El ícono de terminal junto a **Agentes** abre una en la raíz del workspace.
- Para cerrar un agente: su atajo, el clic del medio o **Cerrar** en el menú de su fila. Si al cerrar un agente,
  un workspace o la app hay agentes trabajando o esperando, RepoDeck los nombra y pide confirmar.

### Un agente

El encabezado muestra el modelo, el esfuerzo, los permisos y el contexto usado, según lo que informa el agente.
«De siempre» significa que no lo elegiste y el agente no lo dice. Lo que sigue describe un agente de Claude Code;
de los otros está en [Qué ves de cada uno](codex-antigravity.md#qué-ves-de-cada-uno).

- **Conversación** o **Terminal:** son dos vistas del mismo agente. Cambia entre ellas cuando quieras.
- **Cambiar los ajustes:** pulsa cualquiera de los tres. Valen solo para ese agente. La sesión se cierra y se
  vuelve a abrir con la misma conversación, así que los permisos que diste «en esta sesión» se piden de nuevo.
  Si Claude está trabajando, el cambio espera a que termine y se puede cancelar.
- **Reiniciar:** sigue la misma conversación, empieza de cero o
  [sigue con otro agente](codex-antigravity.md#seguir-con-otro-agente).
- **Detener:** corta la sesión. Después puedes retomarla.

El modo que nunca pregunta (`bypassPermissions`) no se ofrece.

### La conversación

Muestra lo que pediste, lo que Claude respondió y lo que hizo: archivos que leyó, líneas que cambió y comandos.

- Escribe abajo y presiona Enter para enviar (con Shift, agrega una línea). Con Esc interrumpes a Claude.
- Si hay algo a medio escribir en la terminal del agente, tu mensaje no se envía para no borrarlo. Envíalo o
  bórralo ahí y vuelve a presionar Enter.
- Los permisos y las preguntas se responden ahí mismo: elige una opción o escribe tu respuesta.
- Lo que solo se responde en Claude Code, como confiar en la carpeta, muestra la terminal. Después puedes volver.

### La barra lateral

Además de los agentes, tiene **Cambios**, para [revisar y comentar lo que está sin commit](revision-cambios.md),
**Configurar** y **Specs** ([más](configurar.md)), **Publicar** el workspace
([más](workspace-en-github.md)), y los repos, con **Refrescar**, **Pull**, clonar los que falten y **Agregar repo**.
Pulsar un repo abre [su vista](repo.md). Al pie están el idioma y tu perfil.

Con [reglas de commits](reglas-commits.md), la barra también avisa **Las reglas cambiaron** cuando hay un cambio
por aceptar, y la fila de un agente que terminó dice cuántos commits no cumplen. Pulsar esa fila abre la
primera vez la lista de esos commits; después te lleva directo al agente.

Con [verificaciones](verificaciones-agente.md), la fila de un agente también dice si pasaron.

### Varios a la vista

- **Todos los agentes**, arriba a la derecha, los junta de todos los workspaces: te esperan, trabajando y
  terminaron. Desde cada fila puedes ir a él, reiniciarlo, detenerlo, retomarlo o cerrarlo. Si tiene commits que
  no cumplen las reglas, también **Ver commits**.
  Si alguno te espera, el botón abre primero la [bandeja](avisos.md#la-bandeja).
- **Ver dos a la vez** pone otro agente al lado, de cualquier workspace. Con la `×` sale de la vista y sigue
  trabajando. Con la ventana angosta no se ofrece.

### Retomar una conversación

Un workspace sin nada elegido ofrece las tres últimas conversaciones. Puedes retomarlas o quitarlas de la
lista; quitarlas no las borra del agente. Cada una [se retoma con su agente](codex-antigravity.md#retomar).

### Tu perfil

Al pie de la barra lateral, tu usuario abre una tarjeta con tu descripción, repos públicos, seguidores y
organizaciones. Se piden a GitHub cada vez que la abres y no se guardan. Desde ella se abre
[Ajustes](inicio.md#ajustes).

## Atajos

| macOS | Linux | |
|---|---|---|
| ⌘K | Ctrl+Shift+K | Abrir o cerrar la [paleta de comandos](paleta.md) |
| ⌘T | Ctrl+Shift+T | Nuevo agente |
| ⌘Enter | Ctrl+Enter | Empezar el agente que estás escribiendo |
| ⌘W | Ctrl+Shift+W | Cerrar el agente a la vista |
| ⌘1–9 | Ctrl+Shift+1–9 | Ir a un agente por su número en la lista |
| ⌘B | Ctrl+Shift+B | Llevar el teclado a la barra lateral; después, Tab |
| Ctrl+Tab | Ctrl+Tab | Workspace siguiente (con Shift, el anterior) |
| Shift+Enter | Shift+Enter | Salto de línea en Claude |
| Shift + arrastrar | Shift + arrastrar | Seleccionar texto si el programa usa el mouse |

## Qué recibe Claude Code

RepoDeck abre `claude` en la carpeta elegida y le pasa, solo para esa sesión:

- el modelo, el esfuerzo y los permisos que elegiste (`--model`, `--effort`, `--permission-mode`);
- el identificador de la conversación (`--session-id` o `--resume`) y el pedido;
- lo que el workspace entrega a cada repo (ver [Qué llega a cada repo](workspace.md#qué-llega-a-cada-repo));
- el tema `dark-ansi` (o `light-ansi` con Catppuccin Latte), para que use los colores de la terminal;
- avisos (hooks) al enviar un pedido, al terminar y al pedir permiso o preguntar, a un servidor que solo
  escucha en tu computador. Su clave va en la variable `REPODECK_KEY`, no en los argumentos;
- una línea de estado que anota el modelo, el esfuerzo y el contexto en una carpeta temporal solo tuya. Si
  tenías una propia, se sigue ejecutando;
- las variables con que Git revisa las [reglas de commits](reglas-commits.md#cómo-funciona-por-dentro). Las
  reciben también las terminales y los scripts del workspace.

La conversación se lee del archivo que Claude Code guarda en tu computador (en `~/.claude/projects`).

Tus ajustes de Claude Code y los del workspace no cambian. Lo que reciben los otros agentes está en
[Codex y Antigravity](codex-antigravity.md).

## Qué queda guardado

De cada conversación, en los datos de la app en tu computador: agente, identificador, título, workspace, carpeta,
rama y fecha. Se guardan hasta 500. Si el agente no le puso título, es el comienzo de tu primer pedido.
RepoDeck no guarda lo conversado.

## Lo que conviene saber

- **El estado de los agentes necesita Claude Code 2.1.295 o posterior.** Con uno anterior aparecen como
  abiertos y se pueden usar, pero un cambio de ajustes no espera a que Claude termine: cierra la sesión al aplicarlo.
- **Claude Code hace una pregunta propia**, como si confías en la carpeta: respóndela en la terminal.
- **Una conversación que Claude Code ya borró** lo dice al retomarla y ofrece quitarla.
- **Cerrar RepoDeck detiene los agentes.** No siguen en segundo plano.
- **Si estás en otra app, los [avisos](avisos.md)** te dicen cuándo un agente te espera o termina.
- **Con reglas de commits hace falta [Git 2.54](reglas-commits.md#git-254)** para abrir agentes y scripts.
