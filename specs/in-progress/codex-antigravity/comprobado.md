# Lo comprobado en Codex y Antigravity

> Spec: [spec.md](./spec.md) · Plan: [plan.md](./plan.md) · Tarea: T1
> Corrido el 2026-12-28 en Linux, sin una cuenta: Codex 0.180.0 con un servicio de modelos simulado, y Antigravity 1.6.4 con la suma de verificación de su descarga comprobada.

## Codex 0.180.0

| Qué | Comando | Resultado |
|---|---|---|
| Sesión | `codex login status` | Sin sesión, termina con 1 |
| Modelos | `codex debug models` | Un JSON con cada modelo y sus esfuerzos, también sin sesión |
| Estado | `codex` en una terminal que responde OSC 7501 | `idle`, `working`, `blocked:kind=permission`, `done`; `clear` al cerrar |
| Confiar en la carpeta | `codex` en una carpeta nueva | `blocked:kind=permission:id=startup/trust`. No parte con el pedido hasta que la persona responde |
| Identificador | `-c 'tui.terminal_title=["session-id"]'` | El título trae los primeros 29 caracteres. El completo está en el nombre `sessions/AAAA/MM/DD/rollout-…-<id>.jsonl` |
| Identificador y nombre | `-c 'tui.terminal_title=["session-id","thread-title"]'` | Al abrir, el título trae el recortado y el completo; 0,1 s después, el recortado y el nombre. Visto en 4 de 4 veces. Al retomar llega directo el nombre |
| Pedido que empieza con `-` | `codex … -- "-hola"` y `codex resume … <id> -- "-hola"` | Llega como pedido |
| Retomar una que no existe | `codex resume 00000000-…` | «No saved session found with ID …», termina con 1 |
| Opción que no existe | `codex --nada` | «unexpected argument», termina con 2 |
| Variables, sin filtro | un comando de Git | Llegan todas |
| Variables, con `ignore_default_excludes = false` | un comando de Git | Falta `GIT_CONFIG_KEY_0` y Git falla |
| Lo mismo, definiéndolas por nombre | `-c 'shell_environment_policy.set.GIT_CONFIG_KEY_0="…"'` | Git funciona, y las variables que la persona define en `set` se conservan |
| Lo mismo, con `include_only` en la configuración de la persona | `-c 'shell_environment_policy.include_only=["PATH"]'` | Codex quita también las definidas por nombre: Git funciona y las reglas no rigen. Es un límite, y va en la documentación (T16) |
| Firma | texto del programa | Agrega `Co-authored-by: Codex <noreply@openai.com>`, que las reglas ya quitan |
| Archivos del repo | `git status` al terminar | Sin cambios |
| Servidor compartido | `--no-daemon` | Codex puede usar un servidor en segundo plano. Con esta opción corre solo, y es como se hicieron las pruebas |

## Antigravity 1.6.4

| Qué | Comando | Resultado |
|---|---|---|
| Versión | `agy --version` | `1.6.4` |
| Sesión | `agy login --status` | Sin sesión, termina con 1 |
| Modelos | `agy models` | Sin sesión no los entrega y termina con 1 |
| Esfuerzos y modos | `agy --help` | `none`, `low`, `medium`, `high`, `xhigh`, `max`; `accept-edits`, `auto`, `plan` |
| Estado | `agy -i hola` en una terminal que responde OSC 7501 | Pregunta por el protocolo e informa `blocked:kind=auth` sin sesión. El registro de cambios dice que `title` trae el título de la conversación |
| Línea de estado | `--settings '{"statusLine":…}'` | Corre solo en esa sesión y entrega un JSON con `conversation_id`, `model`, `context_window` y `agent_state`. Sin sesión no trae correo |
| Línea de estado de RepoDeck | `--settings` con `repodeck status <archivo>` | Recibe los datos y guarda solo los que usa. No se crea `settings.json` en la carpeta de la persona |
| Retomar una que no existe | `agy --conversation 00000000-… -p hola` | «conversation "…" not found», termina con 1. En la terminal se comprueba en T2 |
| Opción que no existe | `agy --no-such-option` | «flags provided but not defined», termina con 2 |
| Archivos del repo | `git status` al terminar | Sin cambios |
| Servidor compartido | `--no-server` | Si la persona activó `sharedServer`, los comandos corren en otro proceso, que no tendría las variables de RepoDeck. Con esta opción corre solo |

## Lo que cambia en el plan

- RepoDeck abre Codex con `--no-daemon` y Antigravity con `--no-server`. Sin eso, un servidor ya abierto podría correr los comandos sin las reglas de commits.
- Las variables de Codex se definen una por una, para conservar las de la persona.
- `auto` en Antigravity necesita su entorno aislado y no está en las cuentas de empresa. Si no está disponible, el programa sigue en su modo normal, y RepoDeck lo dice (<https://antigravity.google/docs/cli/reference/>).
- `none` es un esfuerzo que RepoDeck no conoce: no se ofrece.
- La versión mínima de cada uno queda en la que se probó, 0.180.0 y 1.6.4. Una anterior se abre igual, con el aviso de E4.

## Antigravity 1.6.4 con la cuenta del usuario (T2)

Probado el 2026-12-28 en su Mac, con su permiso, en un repo temporal y con un solo pedido. No se anotó nada de la cuenta.

| Qué | Resultado |
|---|---|
| Confiar en la carpeta | Informa `blocked:kind=permission` con el mensaje «Trust this folder?» |
| Estados | `idle`, `working`, `blocked:kind=permission` por cada comando, `working`, `done` y, al tocar una tecla, `idle` |
| Al abrir | Puede informar `blocked:kind=auth` por centésimas de segundo aunque haya sesión |
| Permiso «Pregunta antes» | Con `toolPermission: request-review` creó un archivo sin preguntar. Solo preguntó por los comandos |
| Identificador | Viene en `conversation_id` de la línea de estado, vacío al abrir. No hace falta leer el correo, que llega en `email` |
| Modelo | `model.id` trae por un momento el nombre visible. El esfuerzo es parte del modelo |
| `agy models` | Una línea por modelo, identificador, tabulador y nombre |
| `--model` con uno que no existe | No falla: avisa y usa otro |
| Retomar | Vuelve con todo lo conversado y el mismo identificador, pero no con el mismo modelo |
| Retomar una que no existe | Escribe `warning: conversation "…" not found` y sigue abierto con una nueva |
| Variables de Git | Llegan a sus comandos, y el hook definido con ellas corrió |
| Firma de sus commits | Ninguna |
| `cycle_mode` | `plan`, `accept-edits` y `auto`. En el modo normal no viene |

No se vieron `error` ni `blocked:kind=question`.
