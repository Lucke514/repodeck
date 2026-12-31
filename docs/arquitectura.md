# Arquitectura

## Carpetas

| Carpeta | Qué hay |
| --- | --- |
| `src/core/` | La lógica: workspace, git, skills, subagentes, specs y ajustes. Sin egui ni pantallas. |
| `src/services/` | Lo que habla con afuera: GitHub, los agentes de programación, el proceso de la terminal, actualizaciones, programas, las notificaciones del sistema y lo que la app guarda. |
| `src/ui/` | Lo que comparten las pantallas: tema, controles (`style/`), íconos, Markdown y la vista de la terminal. |
| `src/features/` | Las pantallas, cada una con lo que hace: `home`, `welcome`, `work`, `panel`, `repo`, `publish`, `settings`, `specs` y `palette`. |
| `src/app/` | La ventana: arma las piezas, las mantiene al día y reparte las acciones. |

## Qué puede usar cada una

```
app  →  features  →  ui  →  services  →  core
```

Cada carpeta puede usar las que están a su derecha. `tests/arquitectura.rs` falla si `core/` usa egui,
eframe, `ui`, `features` o `app`; si `services/` o `ui/` usan `features` o `app`, o si `features/` usa
`app`.

`services::agent::claude`, `codex` y `antigravity`, lo propio de cada programa, solo se ven dentro de `services/`:
desde una pantalla no compila. Las pantallas usan la sesión común de `services::agent`. El asistente que redacta borradores de
`.claude/` recibe lo que necesita de `services/draft_session.rs`. La excepción es `ClaudeLaunch`, público para
`tests/claude_real.rs`: la prueba lo prohíbe en `ui/`, `features/` y `app/`.

Hay dos excepciones a la flecha, que la prueba no prohíbe:

- `services/terminal` pide a `ui/terminal` los colores con que contesta al programa.
- `services/` usa `egui::Context` para pedir que la ventana se vuelva a dibujar.

## Cómo fluye una acción

1. Una pantalla dibuja y no toca `App`: deja lo que se pide en una lista de `Action`
   (`features/action.rs`), o devuelve su propio `Request`.
2. Al terminar de dibujar, `app/dispatch.rs` reparte cada acción a quien la atiende.
3. Quien la atiende cambia su estado: casi todo lo de los workspaces y los agentes está en
   `features/work/workbench.rs`. Lo que cruza varias funciones, como crear un workspace al agregar repos,
   se arma en `app/`.

Lo que corre en segundo plano va en un `Task<T>` (`services/task.rs`): se lanza con `Task::spawn` y se
pregunta con `poll` en cada cuadro.

## Las reglas de commits

Qué hacen está en [Reglas de commits](reglas-commits.md). El mismo programa tiene un modo sin ventana,
`repodeck hook <evento>`: Git lo llama, revisa las reglas aceptadas y termina con 0, o con 1 y el motivo.

| Pieza | Dónde |
| --- | --- |
| Las reglas, la revisión de un commit y las firmas | `core/rules/{mod,check,signature}.rs` |
| Leer y guardar `.repodeck/rules.json` | `core/rules/file.rs` |
| Las reglas aceptadas en este computador y el idioma | `services/accepted_rules.rs` |
| El modo `repodeck hook` (lo despacha `main.rs`) | `services/git_hook.rs` |
| Las variables de cada terminal | `services/guard.rs` |
| Los commits que no cumplen | `core/rules/{history,log}.rs` y `features/work/broken_commits.rs` |
| Deshacerlos | `services/undo_commits.rs` |
| La sección «Reglas» | `features/panel/rules.rs` y `rules/` |
| El aviso de Git anterior | `features/work/git_gate.rs` |

Las terminales de un workspace se abren solo con `Guard::spawn`, que les pone las variables de los hooks, haya
reglas o no. `tests/arquitectura.rs` falla si otro archivo usa `Terminal::spawn`; la excepción es
`ui/signin.rs`, la de iniciar sesión en GitHub o en un agente y la de actualizar un agente.

## Las verificaciones

Qué hacen está en [Verificaciones de cada repo](verificaciones-agente.md). Cada comando corre sin terminal, en su
propio grupo de procesos, con un vigilante que lo corta si RepoDeck muere sin cerrarlo. Para saber si un repo cambió se calcula una huella de su contenido con un índice y unos
objetos de Git en una carpeta temporal.

| Pieza | Dónde |
| --- | --- |
| Leer y guardar `.repodeck/checks.json` y el mensaje para el agente | `core/checks.rs` |
| Lo común con el archivo de reglas | `core/shared_file.rs` |
| Los comandos aceptados en este computador | `services/accepted_checks.rs` |
| La huella del contenido | `services/fingerprint.rs` |
| Correr y detener un comando | `services/check_run.rs` |
| Cuándo se verifica, la cola y los resultados | `features/work/checks.rs` |
| La fila, la pantalla de resultados y el envío | `features/work/check_results.rs` |
| La sección «Verificaciones» y la pregunta para aceptar | `features/panel/checks.rs` |

## Codex y Antigravity

Qué hacen está en [Codex y Antigravity](codex-antigravity.md). Los dos informan su estado por OSC 7501, que lee la
terminal. Codex pone en el título de la terminal cuál es la conversación. Antigravity lo entrega por una línea de
estado que RepoDeck le pone solo para esa sesión, con `--settings`.

Esa línea corre `repodeck status <archivo>`, un subcomando interno y sin ventana. Guarda en el archivo solo el
identificador y el título de la conversación, el modelo, el esfuerzo, el contexto usado y el modo, y pasa la entrada
completa a la línea de estado de la persona, si tiene una.

A Codex, las variables de las reglas se le definen además con `-c shell_environment_policy.set`.

| Pieza | Dónde |
| --- | --- |
| Abrir y retomar cada uno | `services/agent/{codex,antigravity}/` |
| Modelos, esfuerzos y permisos | `services/agent/options.rs` |
| Si está instalado y con sesión | `services/agent/readiness.rs` |
| Lo común de las líneas de estado | `services/agent/status_line.rs` |
| El modo `repodeck status` (lo despacha `main.rs`) | `services/agent_status.rs` |
| La recomendación | `core/recommendation.rs` |
| Las conversaciones guardadas | `services/storage/conversations.rs` |
| La sección «Agentes» de Ajustes | `features/settings/agents.rs` |
| Actualizar un agente | `features/settings/agent_update.rs` |
| El mensaje para seguir con otro agente | `core/handoff.rs` |
| La ventana «Seguir con otro agente» | `features/work/continue_with.rs` |
| Detener uno, abrir el otro y volver atrás | `features/work/session.rs` |
| Los que llegaron a su límite | `features/work/limits.rs` y `Session::limit()` |

## Dónde va un agente nuevo

1. Una variante de `Provider`, su nombre y su código de guardado, en `core/provider.rs`. El compilador señala
   los `match` que faltan. `Provider::ALL` es también el orden de la recomendación.
2. Lo propio de su programa, en `services/agent/<agente>/`, declarado con `pub(super) mod` como los demás.
3. Su conexión en `services/agent/mod.rs`, y sus modelos, esfuerzos y permisos en
   `services/agent/options.rs`.
4. Cómo saber si hay sesión y cómo iniciarla, en `services/agent/readiness.rs`.
5. Si se va a mostrar su conversación, la lectura, en `core/transcript/`.
6. La explicación de sus permisos en `locales/`, y la de cada modelo en `settings.about` si la app la escribe.
   Si falta, nada avisa al compilar.
7. Su programa, en `services/tools.rs`: cómo se comprueba, dónde se instala y si entra en `Tool::ALL`.
8. Sus firmas de commit, en `core/rules/signature.rs`.
9. Cómo avisa que llegó a su límite, en `services/agent/<agente>/`. Sin eso, su corte dice «Se cortó».

## Dónde va una pantalla nueva

1. Su carpeta o archivo en `features/`, con su estado y una función que la dibuja.
2. Si vive dentro de un workspace, una variante de `View` (`features/work/desk.rs`). Si va encima de todo,
   una de `Overlay` (`app/overlays.rs`).
3. Lo que pida, como variantes de `Action` o como su `Request`.
4. La lógica sin pantalla, en `core/` o `services/`.

Los controles salen de `ui/style` y los colores de `ui/theme`.
