# Codex y Antigravity

> Historial de la spec: [specs/in-progress/codex-antigravity](../specs/in-progress/codex-antigravity/),
> [specs/in-progress/actualizar-agentes](../specs/in-progress/actualizar-agentes/) y
> [specs/in-progress/seguir-con-otro-agente](../specs/in-progress/seguir-con-otro-agente/)
> Estado: activa
> Última actualización: 2026-12-30

## Qué hace

Además de Claude Code, RepoDeck abre Codex y Antigravity en un repo o en todo el workspace. Cada uno es su programa
sin modificar, en su terminal y con tu cuenta.

Antigravity 1.6.4 se probó con una cuenta real: sus estados, los permisos de comandos, retomar, sus modelos y las
variables con que se aplican las reglas de commits.

| Agente | Comando | Versión |
|---|---|---|
| Claude Code | `claude` | [2.1.295 o posterior para ver su estado](pantalla-trabajo.md#lo-que-conviene-saber) |
| Codex | `codex` | 0.180.0 o posterior |
| Antigravity | `agy` | 1.6.4 o posterior |

Un Codex o un Antigravity más antiguo se puede abrir igual, y RepoDeck dice qué versión hace falta. Si no acepta una
opción que RepoDeck necesita, la sesión se corta y lo dice.

Te basta con tener uno de los tres.

## Elegir un agente

**Nuevo agente** y el inicio de un workspace llegan con un agente recomendado, ya elegido, y el motivo. Nada se abre
hasta que pulsas **Empezar**.

Se recomienda, en este orden:

1. el último que usaste en ese repo;
2. el último que usaste en el workspace;
3. si no hay ninguno de esos, el primero disponible: Claude Code, Codex y después Antigravity.

El historial son las conversaciones guardadas, así que una que quitaste de la lista no cuenta. La recomendación se
calcula en tu computador.

- Uno sin instalar o sin sesión no se recomienda y no se puede elegir.
- Uno que no se pudo comprobar se puede abrir, y solo se recomienda si no hay otro.
- Si eliges otro, se mantiene aunque cambies de repo.
- Si ninguno está listo, RepoDeck lo dice y ofrece **Abrir Ajustes**.

## Ajustes de cada agente

Se ofrece lo que cada programa acepta. Lo que no eliges queda como lo tengas en el programa. Al cambiar de agente, lo
que habías elegido para el otro se borra.

| Agente | Modelo | Esfuerzo | Permisos |
|---|---|---|---|
| Claude Code | Sí | Sí | Pregunta antes, Acepta ediciones, Planifica, Automático |
| Codex | Los que entrega `codex debug models` | Los que acepta el modelo | Pregunta antes, Acepta ediciones, Automático |
| Antigravity | Los que entrega `agy models` | Es parte del modelo. Aparte, solo si no eliges uno | Pregunta antes, Acepta ediciones, Planifica, Automático |

Los permisos no significan lo mismo en los tres:

| Permiso | En Codex | En Antigravity |
|---|---|---|
| Pregunta antes | Solo lee. Para cambiar archivos o hacer algo más, pide permiso | Puede editar archivos del repo sin preguntar. Pide permiso para los comandos |
| Acepta ediciones | Edita y corre comandos dentro de la carpeta sin preguntar. Para salir de ella, pide permiso | Edita sin preguntar. Lo demás, según tus ajustes de Antigravity |
| Planifica | No existe | Solo lee y propone un plan antes de cambiar algo |
| Automático | Trabaja dentro de la carpeta, y Codex revisa solo cada permiso que pida | Necesita el entorno aislado de Antigravity. Si no está disponible, sigue pidiendo permiso |

Nunca se ofrece el modo que actúa sin ningún permiso.

## Qué ves de cada uno

De Claude Code ves la conversación y la terminal. De Codex y Antigravity ves solo su terminal: ahí escribes, respondes
sus permisos y sus preguntas. RepoDeck no lee sus conversaciones.

La fila de cada agente dice lo que el programa informa, por ejemplo **Trabajando**, **Pide permiso**, **Terminó**,
**Se cortó** o [**Llegó a su límite**](#seguir-con-otro-agente). Si no informa nada, dice **Abierto**. Si Codex o Antigravity pide confiar en la carpeta, su fila queda esperando y
respondes en la terminal.

En el encabezado, Antigravity informa su modelo, esfuerzo, permisos y contexto usado. De Codex ves lo que elegiste
al abrirlo, y con eso vuelve si lo reinicias, aunque después lo hayas cambiado en su terminal.

A un Codex o Antigravity abierto no se le puede
[enviar un fallo de verificación](verificaciones-agente.md#enviar-un-fallo-al-agente): copia la salida y pégala en su
terminal.

## Retomar

Cada conversación guardada dice de qué agente es, y **Retomar** la abre con ese mismo, aunque el recomendado sea otro.
Las guardadas antes de esta función son de Claude Code.

- La conversación se guarda cuando ya tiene algo y el programa informó cuál es.
- Codex se retoma en la carpeta actual del repo, sin preguntar cuál usar.
- Si abres una conversación anterior dentro de Codex con `/resume`, RepoDeck no la guarda.
- Si el agente ya no la tiene, lo dice y ofrece empezar una nueva con él.

## Seguir con otro agente

Puedes pasar un trabajo de un agente a otro, por ejemplo cuando te quedas sin cupo. Sirve entre los tres, Claude Code
incluido.

### Cómo se usa

Hay dos caminos, y los dos abren la misma ventana:

- **Al llegar al límite:** en la barra de abajo, pulsa **Seguir con otro agente**. Ahí también puedes **Reintentar** o
  **Cerrar**.
- **Cuando quieras:** pulsa **Reiniciar**, elige **Con otro agente** y **Continuar**. Si el programa se cortó y ya no
  está abierto, **Con otro agente** está en la barra de abajo.

En la ventana:

1. Elige el agente. Llega uno recomendado, con el motivo, en el mismo orden de [Elegir un agente](#elegir-un-agente).
   No se recomienda el que dejas ni uno que llegó a su límite. A este último lo puedes elegir igual, porque el cupo
   pudo volver.
2. Revisa el mensaje y edítalo. Lo que borres no se envía. Si cambias de agente, tu edición se conserva.
3. Elige modelo, esfuerzo y permisos. Parten como en **Nuevo agente**: no se copian los del agente anterior.
4. Pulsa **Seguir con …**. Hasta ese momento no se envía nada.

El agente anterior se detiene y después se abre el otro, en la misma carpeta. Así no trabajan los dos sobre los mismos
archivos, y el anterior no sigue solo cuando vuelve su cupo. Si todavía estaba trabajando, se detiene donde esté.

- Si ningún otro está listo, la ventana muestra qué le falta a cada uno y ofrece **Abrir Ajustes**.
- Si el otro no se puede abrir, lo dice y puedes **Reintentar** con el mismo mensaje, o elegir otro. Si cancelas, el
  mensaje sigue ahí en **Con otro agente**, hasta que retomes el anterior, empieces de cero o vuelva a trabajar.
- El otro cuenta como abierto cuando empieza a trabajar. Antes de eso puede preguntarte si confías en la carpeta o
  pedirte iniciar sesión: ya se ve como un agente más, y respondes en su terminal. Si se cierra sin haber empezado,
  vuelve el anterior con la ventana y el error. Uno que no informa nada y se cierra después de un minuto no vuelve atrás.
  Si pulsas **Detener**, **Reiniciar** o cambias sus ajustes, el anterior ya no vuelve.
- Nunca corren dos a la vez. Si el programa anterior no termina de cerrarse en 5 segundos, no se abre nada y RepoDeck lo
  dice. Al intentarlo de nuevo, vuelve a esperarlo. Lo mismo al retomar, empezar de cero o cambiar los ajustes.

### Qué recibe el otro agente

| Viene de | Recibe |
|---|---|
| Claude Code | Tus pedidos en orden, su última respuesta, la rama y los nombres de los archivos sin commit |
| Codex o Antigravity | Solo el pedido con que se abrió, si lo hubo, la rama y los nombres de los archivos sin commit |

En un trabajo de todo el workspace van los archivos de cada repo con cambios. Con cambios, el mensaje pide revisarlos
antes de seguir y no deshacerlos. En un trabajo de un repo sin cambios, dice en qué rama está.

Los comandos que Claude Code resuelve solo, como `/usage`, no cuentan como pedidos ni su salida como respuesta. Uno que
le pide algo al agente, como una skill, sí cuenta.

- **No van** el contenido de los archivos, la salida de los comandos ni las imágenes.
- **Tiene 20.000 caracteres como máximo.** Si no cabe, se recorta y dice que se quitó una parte.
- El otro agente tampoco recibe lo que está en [Lo que no reciben](#lo-que-no-reciben).

**Revisa el mensaje antes de enviarlo.** Sale de tu conversación o de tu repo y va al servicio del otro agente. Tus
pedidos y la última respuesta pueden traer datos privados, y RepoDeck no los quita.

Si no puede leer la conversación o los cambios, arma el mensaje con lo que tiene y dice qué falta. Si no hay nada que
citar, lo escribes tú.

### La conversación anterior

Queda guardada y la puedes [retomar](#retomar), por ejemplo cuando vuelva el cupo. No se entera de lo que hizo el otro,
pero el código ya habrá cambiado. La fila nueva conserva el nombre del trabajo hasta que el otro agente le ponga uno. El
comienzo del mensaje enviado no cuenta como nombre.

Si el programa no informó cuál era la conversación, no se puede retomar, y la ventana lo dice.

### Cómo se reconoce el límite

La fila y la barra de abajo dicen que llegó a su límite, con el mensaje del programa, que suele traer la hora en que
vuelve el cupo. El [aviso del sistema](avisos.md) también lo dice.

| Agente | Qué pasa |
|---|---|
| Claude Code | Lo informa el programa. También cuenta un error de facturación de la cuenta |
| Codex | Se reconoce por el error «■ You've hit your usage limit» en su terminal |
| Antigravity | No se reconoce |

RepoDeck recuerda qué programa llegó a su límite, aunque esa sesión ya no esté, y no lo recomienda. Lo olvida cuando
una sesión de ese programa vuelve a trabajar, a las 5 horas o al cerrar RepoDeck.

- **Antigravity, y cualquier límite que RepoDeck no reconozca, dicen «Se cortó»** o lo que informe el programa. Usa
  **Con otro agente**, en **Reiniciar** o en la barra de abajo.
- Claude Code y Codex se probaron con un servicio simulado, no con una cuenta que llegó a su límite de verdad. Si una
  versión nueva cambia su aviso, vas a ver «Se cortó».

## Comprobar e iniciar sesión

**Ajustes**, en la sección **Agentes**, muestra cómo está cada uno. Si está instalado, muestra también su versión, cuando
la puede leer, y el botón [**Actualizar**](#actualizar-un-agente).

| Dice | Qué más ofrece |
|---|---|
| Comprobando | Nada, espera un momento |
| Listo | Nada |
| No está instalado | **Cómo instalarlo** |
| Sin sesión | **Iniciar sesión** |
| No se pudo comprobar, con el motivo | **Volver a revisar** |
| Tienes una versión y hace falta otra | Nada |

**Iniciar sesión** corre `claude auth login`, `codex login` o `agy login` en una terminal. Al cerrarla, con
**Volver a Ajustes** o Escape, se comprueba de nuevo. También se comprueba al abrir Ajustes y al volver a la ventana
con Ajustes abierto.

Para saber si hay sesión, RepoDeck corre `claude auth status`, `codex login status` o `agy login --status` y solo mira
el código de salida. Lo que escriben esos comandos no se guarda ni se muestra, y RepoDeck no guarda tu cuenta.

Antigravity además manda el correo de la cuenta en los datos de su línea de estado. RepoDeck los recibe para saber cuál
es la conversación, guarda solo los [campos que usa](arquitectura.md#codex-y-antigravity) y el correo no queda en
ningún archivo suyo. Si tienes tu propia línea de estado, sigue recibiendo los datos completos.

## Actualizar un agente

**Actualizar** corre el actualizador del propio programa en una terminal dentro de Ajustes:

| Agente | Comando |
|---|---|
| Claude Code | `claude update` |
| Codex | `codex update` |
| Antigravity | `agy update` |

Cada programa decide cómo actualizarse según cómo lo instalaste. Si te pide algo, respóndelo en esa terminal. RepoDeck
no actualiza nada sin que pulses el botón, y **no avisa si salió una versión nueva**.

En la pantalla de trabajo, el aviso de un agente con una versión antigua también ofrece **Actualizar**. Abre Ajustes con
la actualización de ese agente.

- **Con agentes de ese programa abiertos**, en cualquier workspace, pregunta antes. Siguen con la versión anterior hasta
  que los reinicies, y podrían cortarse. Eliges **Cancelar** o **Actualizar igual**.
- **Mientras corre**, ni Escape ni un clic fuera la cortan. Solo **Detener**, y el programa puede quedar a medias. Si
  cierras RepoDeck, pregunta antes.
- **Al terminar**, RepoDeck vuelve a leer la versión y con eso dice el resultado: de cuál a cuál pasó, o que sigue en la
  misma. Seguir en la misma puede ser normal: por ejemplo, Homebrew puede ir atrasado.
- **Si la nueva todavía no alcanza** para ver su estado, lo dice y repite qué versión hace falta.
- **Si no puede leer la versión**, ofrece **Volver a revisar**.

### Si falla

Si el actualizador termina con error, la terminal queda a la vista para que leas el motivo. Puedes pulsar **Reintentar**,
o **Cómo actualizarlo**, que abre la página oficial del agente para que sigas sus pasos.

Un Codex anterior al 0.128.0 no sabe actualizarse solo. RepoDeck lo dice y ofrece **Cómo actualizarlo**.

## Reglas de commits

Las [reglas de commits](reglas-commits.md) rigen en los tres. Para que sea así, Codex se abre con `--no-daemon` y
Antigravity con `--no-server`: un servidor compartido correría los comandos sin las reglas.

### Un límite en Codex

Si en la configuración de Codex definiste `include_only` en `shell_environment_policy`, Codex puede quitar las
variables con que RepoDeck aplica las reglas. Git sigue funcionando, pero **las reglas no rigen en sus commits**.

Para revisarlo:

1. Abre la configuración de Codex, por lo general `~/.codex/config.toml`.
2. Busca `include_only` dentro de `shell_environment_policy`.
3. Si está, quítalo y abre un Codex nuevo desde RepoDeck.

Para comprobarlo, en un workspace con reglas pídele a ese Codex que corra
`git config --get-regexp '^hook\.repodeck-'`. Si no muestra nada, las reglas no le llegan.

El filtro que quita las variables con `KEY` en el nombre (`ignore_default_excludes = false`) no afecta: RepoDeck las
define de nuevo solo para esa sesión.

## Lo que no reciben

Codex y Antigravity no reciben el `CLAUDE.md` del workspace: cada uno lee sus propias instrucciones, como `AGENTS.md`.
**Nuevo agente** lo avisa si el workspace tiene `CLAUDE.md`. Tampoco reciben las skills, los subagentes, los permisos
ni [los ajustes que el workspace entrega a cada repo](../README.md#qué-llega-a-cada-repo).

## Lo que sigue siendo solo de Claude Code

- La vista de conversación y responder permisos desde RepoDeck.
- El asistente de [Configurar](configurar.md), y todo lo que configura en `.claude/`.
- **Abrir con Claude**, **Resolver con Claude**, **Seguir con Claude** y los demás botones que piden algo a Claude.

Sin Claude Code instalado, esos botones lo dicen y enlazan a su instalación.

## Qué queda guardado

Las conversaciones de Codex y Antigravity se guardan en los datos de la app, bajo una clave aparte
(`agent_conversations`). Las de Claude Code siguen donde estaban. Así, si vuelves a una versión anterior de RepoDeck, no
pierdes las de Claude Code, y las demás vuelven al actualizar. Lo que se guarda de cada una está en
[Pantalla de trabajo](pantalla-trabajo.md#qué-queda-guardado).

## Cómo funciona por dentro

Está en [Arquitectura](arquitectura.md#codex-y-antigravity).
