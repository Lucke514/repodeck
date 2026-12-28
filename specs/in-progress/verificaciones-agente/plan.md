<!-- Status enum: draft | in-review | approved | implemented | superseded | abandoned -->

# Plan: Verificaciones de cada repo

> Spec: [spec.md](./spec.md)
> Status: approved
> Last updated: 2026-12-28

## Approach

Las verificaciones viven en `.repodeck/checks.json`, aparte de las reglas, y corren sin terminal: un proceso por comando, con su salida capturada, sin entrada y en su propio grupo, para detenerlo con todo lo que lanzó. Se prefirió a una terminal como la de los scripts porque hay que leer la salida, recortarla y enviarla. Para saber si un repo cambió se calcula una huella de su contenido con un índice temporal de Git: da lo mismo antes y después de hacer commit, y no toca el repo.

## Current state

- **Architecture**: capas `app → features → ui → services → core`, comprobadas por `tests/arquitectura.rs`. La lógica sin pantalla va en `core/`; lo que habla con afuera, en `services/`.
- **In flight**: `fix/indicadores-de-carga` toca `src/ui/icons.rs`, `src/ui/style/` y `CHANGELOG.md`; se integra antes de T6. En `main` no hay otra spec en curso.
- `src/core/rules/file.rs` — lee y guarda el JSON compartido, con comentarios y con la línea del error; sirve de modelo para C1.
- `src/services/accepted_rules.rs` — lo aceptado en este computador, por workspace; sirve de modelo para C2.
- `src/services/tools.rs` — `Tools::stream` ya corre un programa con el entorno del shell de la persona, en su propio grupo y sin entrada; C4 parte de ahí.
- `src/core/git.rs` — `run` corre Git con un límite de tiempo; C3 lo usa.
- `src/features/work/broken_commits.rs` — `Audit::note` ya distingue cuándo un agente trabaja y cuándo termina; C5 se engancha en el mismo punto de `Session::poll`.
- `src/features/work/{desk,workbench,sidebar,overview}.rs` — el estado de cada workspace y sus filas; cambian en C5, C6 y C7.
- `src/features/panel/{mod,rules}.rs` — las secciones de Configurar; se suma una en C6.

## Quality gates

| Gate | Command | Where | Baseline |
|---|---|---|---|
| Tests | `cargo test --config .github/pruebas.toml --locked` | `here` | 480 pasan, 0 fallan, 77 ignoradas (Git 2.54) |
| Lint | `cargo clippy --config .github/pruebas.toml --locked --workspace --all-targets -- -D warnings` | `here` | 0 avisos |
| Format | `cargo fmt --check` | `here` | 0 archivos por formatear |
| Types | `cargo check --locked --workspace` | `here` | 0 errores |
| Pruebas en macOS y Linux | «Revisión», en el PR | `pipeline-only` | — |

**Base**: `main` @ `2953628` — rama propia de la función, `feat/verificaciones-agente`.

**Integration**: un PR a `main`, que fusiona el usuario; pide que «Revisión» pase en Linux y macOS. Los commits llevan 20 archivos como máximo y no llevan coautoría de IA.

**Task span**: — a task is claimed for at most 7 days

**Measurements**: `cargo test --release --test verificaciones tiempo -- --ignored --nocapture` → comportamiento nuevo, sin valor actual @ repo de 20.000 archivos y salida de 100 MB, mediana de 20 corridas, en el entorno de desarrollo (E5). Una prueba manual previa de la huella dio 39 ms con 20.000 archivos sin cambios.

## Components

### C1 — Archivo de verificaciones

- **Implements**: R1, R9, E8, E12
- **Where**: `src/core/checks.rs`
- **What**: `Check{name, command}`; por nombre de repo, una lista en orden. Lee y guarda `.repodeck/checks.json` conservando los comentarios y los repos que no están, y da la línea de un error.
- **Reuses**: `core/config_file.rs` y el lector de `core/rules/file.rs`; lo que sea igual se extrae, no se copia.
- **Duplicates**: — none
- **Depends on**: —

### C2 — Comandos aceptados

- **Implements**: R2, E8
- **Where**: `src/services/accepted_checks.rs`
- **What**: guarda en la carpeta de datos, por workspace y repo, los comandos aceptados. Responde, por repo, si están aceptados, si falta aceptarlos (con lo anterior y lo nuevo) o si el archivo no se puede leer. A diferencia de las reglas, lo que llega la primera vez no está aceptado. Se borra con «Borrar datos».
- **Reuses**: `accepted_rules::key` y la escritura segura de `core/config_file.rs`.
- **Duplicates**: — none
- **Depends on**: C1

### C3 — Huella del contenido

- **Implements**: R3, R8, E3, E4
- **Where**: `src/services/fingerprint.rs`
- **What**: el `write-tree` de todo lo que Git no ignora, con el índice y los objetos en una carpeta temporal. Si no se puede calcular, el repo cuenta como cambiado y no se reutiliza ningún resultado.
- **Reuses**: `core::git::run` y su límite de tiempo.
- **Duplicates**: — none
- **Depends on**: —

### C4 — Correr un comando

- **Implements**: R5, R7, R10, E1, E2, E5, E9, E10
- **Where**: `src/services/check_run.rs`, `src/services/tools.rs`
- **What**: carga el entorno del shell de la persona y corre el comando con `/bin/sh` en la carpeta del repo, sin entrada. Une salida y errores en orden de llegada, quita los códigos de color y conserva solo el final. Se detiene por pedido o a los 10 minutos, con todo su grupo de procesos. No lleva las variables de los hooks de RepoDeck: las pruebas de muchos proyectos crean repos de Git, y las reglas las harían fallar.
- **Reuses**: el arranque y el grupo de procesos de `Tools::stream`, extraídos a una función común.
- **Duplicates**: — none
- **Depends on**: —

### C5 — Cuándo se verifica y con qué resultado

- **Implements**: R3, R4, R7, R8, R9, E3, E4, E7, E10, E11, E12
- **Where**: `src/features/work/checks.rs`, `src/features/work/{session,desk,workbench}.rs`
- **What**: toma la huella cuando el agente empieza a trabajar y la compara al terminar. Lleva los repos que tocó cada agente, un resultado por repo y contenido, y una cola común a todos los workspaces que atiende dos repos a la vez. Un repo que quedó sin verificar sigue pendiente hasta que se verifica, aunque el turno siguiente no cambie nada.
- **Reuses**: `services/pool.rs`, `services/task.rs` y el aviso de cambio de estado que ya recibe `Audit::note`.
- **Duplicates**: — none
- **Depends on**: C2, C3, C4

### C6 — Configurar y aceptar

- **Implements**: R1, R2, E8, E12
- **Where**: `src/features/panel/checks.rs`, `src/features/panel/mod.rs`, `locales/{es,en}.json`
- **What**: la sección «Verificaciones» y la pregunta para aceptar. Esta dice que los comandos correrán solos, con los permisos de la persona, y que también correrán código escrito por el agente.
- **Reuses**: el guardado, los cambios sin guardar y la pantalla de cambios externos de `features/panel/rules.rs`.
- **Duplicates**: — none
- **Depends on**: C1, C2

### C7 — Filas, resultados y envío

- **Implements**: R4, R5, R6, R8, E1, E2, E4, E5, E6, E7
- **Where**: `src/features/work/{check_results,sidebar,overview}.rs`, `src/features/action.rs`, `src/app/dispatch.rs`, `locales/{es,en}.json`
- **What**: el estado en la fila y en «Todos los agentes», la pantalla con las salidas, «Verificar ahora» y «Enviar al agente».
- **Reuses**: el aviso y la pantalla de `broken_commits.rs`, `Session::say` y `Session::resume_with`.
- **Duplicates**: — none
- **Depends on**: C5

## Build order

1. C1, C3, C4
2. C2
3. C5
4. C6
5. C7

## Data changes, delivery & dependencies

- **Data changes**: — dos archivos nuevos, `.repodeck/checks.json` en el workspace y los aceptados en la carpeta de datos; no cambia nada de lo ya guardado. Una versión anterior de RepoDeck no los lee.
- **Delivery**: — ships with the normal release
- **Dependencies**: `tempfile` 3.27.0 pasa de las pruebas a la app, para las carpetas temporales de la huella (R3). Ya venía en la app por `self_update`; no cambia ninguna versión.

## Risks

| Risk | Mitigation |
|---|---|
| Un comando aceptado como `npm test` corre también las pruebas que escribió el agente, sin que el agente pida permiso | La pregunta para aceptar lo dice con esas palabras, está en la documentación, y sin aceptar no corre nada |
| La huella inicial se calcula después de que el agente ya escribió | Se pide apenas empieza el turno, antes de que responda el modelo. Si tarda demasiado, el repo cuenta como cambiado |
| Correr pruebas pesadas mientras la persona trabaja | Dos repos a la vez en todo RepoDeck, y nada se repite si el contenido es igual |
| Un proceso que se separa de su grupo queda corriendo al detener | Se documenta como límite; es el mismo de las terminales |
| Los cambios dentro de un submódulo no cambian la huella del repo que lo contiene | Se documenta como límite; un submódulo que es repo del workspace se verifica por su cuenta |
| Las pruebas dependen de tiempos y fallan en macOS, como pasó con las reglas | Las pruebas esperan un hecho, no un tiempo, y se repiten con demoras forzadas antes del PR |
