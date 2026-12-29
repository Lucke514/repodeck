# Bienvenida, inicio y Ajustes

## La primera vez

La bienvenida reúne en una pantalla la cuenta de GitHub, tu nombre, el idioma, la carpeta para tus workspaces, el
[tema](#temas) y los programas que hacen falta: Git, GitHub CLI y al menos un agente (Claude Code,
[Codex o Antigravity](codex-antigravity.md)). «Empezar» crea la carpeta, que parte en `~/workspaces`, y la
bienvenida no vuelve a aparecer. Si la carpeta es un archivo, no es una ruta completa o no se puede escribir en
ella, lo dice y no sigue hasta que elijas otra.

## El inicio

Arriba están el idioma, tu foto (Ajustes) y el aviso cuando hay una versión nueva; si ya tienes workspaces, también
**Abrir otra carpeta**. Con workspaces abiertos, conserva sus pestañas.

Sin workspaces, ofrece las tres maneras de tener el primero: elegir repos de GitHub, usar una carpeta o abrir un
workspace que ya tienes.

Después muestra una tarjeta por cada workspace que abriste y no quitaste, el último primero. Cada una dice cuándo
lo abriste, las líneas y los archivos sin commit de todos sus repos, y hasta tres repos: primero los que tienen algo
que contar (error de Git, sin clonar, cambios, commits por traer o por subir).

- **Abrir con Claude** abre el workspace y parte un agente en su raíz, sin pedido. **Abrir** (o **Ir**, si ya está
  abierto) lleva a su pestaña.
- **Más opciones** permite quitarlo de recientes. La carpeta no se toca.
- Los repos se leen al entrar al inicio y al volver a la ventana, de a cuatro, y solo de las tarjetas a la vista. Leer
  no usa la red ni cambia nada. Un repo que no responde en 20 segundos lo dice en su fila.

Cuando algo no está como se espera:

| La tarjeta dice | Qué ofrece |
|---|---|
| No encontramos esta carpeta | **Buscarla**, para decir dónde quedó (conserva su fecha), o **Quitar** |
| RepoDeck no puede leer esta carpeta | **Reintentar** o **Quitar** |
| Le falta la lista de sus repos | **Convertirla en workspace** o **Quitar** |
| `workspace.repos` tiene un error | **Abrir**, que muestra el motivo, o **Quitar** |

Una carpeta que no es un workspace se puede convertir en uno: se crean los archivos que faltan y los tuyos quedan
igual. Un workspace no puede ser la carpeta que junta a todos: ahí RepoDeck pide el nombre de una carpeta nueva
adentro.

## Con el teclado

Las tarjetas y sus acciones se recorren con Tab. Al quitar un workspace, el teclado pasa a la tarjeta que ocupa su
lugar (o a la anterior, si era la última); sin tarjetas, a la primera manera de tener otra.

## Ajustes

Se abre con tu foto, arriba en el inicio, o desde la tarjeta de tu perfil al pie de la barra lateral. Cambia tu
nombre, el idioma, la carpeta para los workspaces nuevos y el tema, muestra la cuenta de GitHub y el
[estado de cada agente](codex-antigravity.md#comprobar-e-iniciar-sesión), y busca versiones nuevas. El idioma y el tema se ven al elegirlos; **Cancelar** deja todo como antes. Al cerrar, el teclado vuelve al
botón de tu foto o de tu perfil.

Ahí también eliges los [avisos del sistema](avisos.md#elegir-qué-se-avisa).

## Temas

Darcula (de partida), Dracula, Nord, Catppuccin Mocha, Tokyo Night y Catppuccin Latte. El tema rige en la app, en
las terminales y en las sesiones de Claude Code que abre RepoDeck, sin cambiar el que elegiste en Claude Code.
Sus licencias y los tonos ajustados están en [`packaging/temas.txt`](../packaging/temas.txt).

## Tus datos

Quedan solo en este computador, en `~/Library/Application Support/repodeck` (macOS) o
`~/.local/share/repodeck` (Linux): nombre, usuario y foto de GitHub, idioma, tema, carpeta para los workspaces, los
workspaces recientes con su fecha, las conversaciones para retomar, qué scripts revisaste y qué comandos de
[verificaciones](verificaciones-agente.md) aceptaste.

**Borrar mis datos de este computador**, en Ajustes, borra todo eso y vuelve a la bienvenida. No toca tus
workspaces ni sus repos, las conversaciones que guardan tus agentes ni la sesión de `gh`. Si hay agentes trabajando,
pregunta antes; si algo no se pudo borrar, lo dice.
