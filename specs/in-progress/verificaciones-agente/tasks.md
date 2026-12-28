<!-- Task box states and anchors: see .claude/skills/spec-driven/assets/tasks-template.md -->

# Tasks: Verificaciones de cada repo

> Spec: [spec.md](./spec.md) · Plan: [plan.md](./plan.md)
> Status: approved
> Last updated: 2026-12-28

## T1 — Leer y guardar las verificaciones

- [x] Done
- **Owner**: —
- **Component**: C1 · **Implements**: R1, R9, E8, E12
- **Files**: `src/core/checks.rs`, `src/core/rules/file.rs`, `tests/verificaciones.rs`
- **Do**: El archivo compartido: leerlo, guardarlo y decir la línea de un error. Extraer lo común con el de reglas.
- **Acceptance**: Guarda y vuelve a leer lo mismo, en orden; conserva comentarios y repos ausentes; un error dice su línea y no se pisa.
- **Verify**: `cargo test --test verificaciones archivo`
- **Notes**: 2026-12-28, `9a678e8`. Lo común con las reglas pasó a `core/shared_file.rs`, que no estaba en Files; las pruebas de reglas pasan sin cambios. Pruebas `archivo_*`. Clean-code: none · close calls: la lista de verificaciones se sincroniza aparte de la de reglas, porque aquí el orden importa.

## T2 — Huella del contenido

- [x] Done
- **Owner**: —
- **Component**: C3 · **Implements**: R3, E3, E4
- **Files**: `src/services/fingerprint.rs`, `tests/verificaciones.rs`
- **Do**: Calcularla con índice y objetos temporales.
- **Acceptance**: Igual antes y después del commit; cambia con un archivo editado, nuevo o borrado; no cambia con uno ignorado; `.git` queda idéntico; sirve en un repo sin commits y en un worktree.
- **Verify**: `cargo test --test verificaciones huella`
- **Notes**: 2026-12-28, `09c0c03`, con el ajuste en el commit de T5. `core/git.rs` ahora deja armar el comando y leer los avisos; `tempfile` pasa a dependencia normal (`Cargo.lock` no cambia). La huella suma la de cada repo presente dentro (submódulo, worktree o clon), con el mismo plazo; uno sin clonar cuenta por su commit anotado, y si la de alguno no se puede calcular no se sabe la del repo (cambiado al hacer T5; antes daba «no se sabe»). Límites: los filtros `clean` del repo (como Git LFS) sí corren y pueden escribir lo suyo; si vence el plazo, un filtro puede seguir vivo. La prueba de lo ilegible no comprueba nada como administrador; se corrió además como usuario sin privilegios. Pruebas `huella_*`. Clean-code: none · close calls: none.

## T3 — Correr y detener un comando

- [x] Done
- **Owner**: —
- **Component**: C4 · **Implements**: R5, R7, R10, E1, E2, E5, E9, E10
- **Files**: `src/services/check_run.rs`, `src/services/tools.rs`, `tests/verificaciones.rs`
- **Do**: Correrlo con el entorno del shell de la persona, capturar el final de la salida y detener el grupo.
- **Acceptance**: Usa el PATH que carga el shell; un comando que no existe es un fallo; se corta por tiempo y por pedido sin dejar procesos; una salida de 100 MB no llena la memoria; no recibe entrada ni las variables de los hooks.
- **Verify**: `cargo test --test verificaciones comando`
- **Notes**: 2026-12-28, `09c0c03`. `guard::unhook` quita las variables de los hooks. Lleva las mismas variables que `Tools` para que nada pregunte (`QUIET`). `CheckRun`, `End`, `Finished`, `Log`, `LIMIT` y `KEPT` no tienen uso en la app hasta T5 y T7. Pruebas `comando_*` y las unitarias de `check_run`. Clean-code: none · close calls: un retorno de carro reemplaza la línea, para que las barras de avance se lean.

## T4 — Aceptar los comandos en este computador

- [x] Done
- **Owner**: —
- **Component**: C2 · **Implements**: R2, E8
- **Files**: `src/services/accepted_checks.rs`, `src/app/erase.rs`, `tests/verificaciones.rs`
- **Do**: Guardar lo aceptado por workspace y repo, y comparar.
- **Acceptance**: Lo que llega la primera vez no está aceptado; un cambio externo deja solo ese repo sin verificar; un archivo roto no acepta nada; «Borrar datos» lo borra.
- **Verify**: `cargo test --test verificaciones aceptar`
- **Notes**: 2026-12-28, `09c0c03`. Se compara la lista ordenada de comandos de cada repo; el nombre no cuenta. La lectura, el guardado y el borrado del JSON comunes con las reglas pasaron a `core/config_file.rs`. `AcceptedChecks::read` y `accept` no tienen uso en la app hasta T5 y T6. Pruebas `aceptar_*`. Clean-code: none · close calls: none.

## T5 — Decidir cuándo se verifica

- [x] Done
- **Owner**: —
- **Component**: C5 · **Implements**: R3, R4, R7, R8, R9, E3, E4, E7, E10, E11, E12
- **Files**: `src/features/work/checks.rs`, `src/features/work/session.rs`, `src/features/work/desk.rs`, `src/features/work/workbench.rs`, `tests/verificaciones.rs`
- **Do**: Huellas por turno, repos tocados, cola de dos repos, resultados por contenido y detención.
- **Acceptance**: Corre solo lo que cambió; no repite un contenido ya verificado; se detiene si el agente sigue y vuelve a correr al terminar; dos agentes comparten resultado; un agente cortado no verifica solo; cerrar detiene todo.
- **Verify**: `cargo test --test verificaciones agente`
- **Notes**: 2026-12-28, en el commit que marca esta tarea. Fuera de Files: `services/agent/mod.rs` (lo que hacía antes de reabrirse por un cambio de ajustes), `app/{mod,workspaces}.rs` y `features/mod.rs` (`App::verification`, oculto, para las pruebas). Una corrida se detiene cuando vuelve a trabajar quien cambió el repo, salvo que trabaje en otro y otro agente que no trabaja espere el resultado. De trabajar a «Sin actividad» cuenta como terminado. No se limpian las carpetas temporales de huella que deje un cierre a la mitad. `verify_now`, `summary`, `repos_of`, `report` y `unknown` no tienen uso en la app hasta T6 y T7. La prueba de «Borrar mis datos» pasa a un proceso aparte: cambiaba el idioma de las demás. Pruebas `agente_*`. Clean-code: none · close calls: una verificación encolada que espera a otro agente se muestra como «Verificando».

## T6 — Sección «Verificaciones» y aceptación

- [x] Done
- **Owner**: —
- **Component**: C6 · **Implements**: R1, R2, E8, E12
- **Files**: `src/features/panel/checks.rs`, `src/features/panel/mod.rs`, `src/features/work/workbench.rs`, `locales/es.json`, `locales/en.json`, `tests/verificaciones.rs`
- **Do**: La sección de Configurar y la pregunta para aceptar, según los tableros aprobados.
- **Acceptance**: Agrega, cambia, ordena y quita con mouse y teclado; el foco no parte en aceptar; guardar en Configurar acepta; contraste en los seis temas.
- **Verify**: `cargo test --test verificaciones configurar && cargo test --test temas`
- **Notes**: 2026-12-28, en el commit que marca esta tarea. Fuera de Files: `core/{checks,i18n}.rs` (lo que se muestra de un comando y lo que cambió), `features/panel/rules.rs` (el pie de la pregunta, ahora común), `features/work/{sidebar,screen,checks}.rs`, `ui/{icons,theme}.rs` y `ui/style/`, y `tests/capturas/`. La pregunta muestra solo lo que cambió o llegó. Guardar acepta un repo solo si cada comando ya estaba aceptado o lo escribió la persona: uno sin aceptar no se acepta de paso. Las pruebas `configurar_*` están en `tests/verificaciones/configurar.rs`. Clean-code: none · close calls: «Comandos por aceptar» y el pie de las reglas comparten `panel::answers`.

## T7 — Filas, resultados y «Enviar al agente»

- [x] Done
- **Owner**: —
- **Component**: C7 · **Implements**: R4, R5, R6, R8, E1, E2, E4, E5, E6, E7
- **Files**: `src/features/work/check_results.rs`, `src/features/work/sidebar.rs`, `src/features/work/overview.rs`, `src/features/action.rs`, `src/app/dispatch.rs`, `locales/es.json`, `locales/en.json`, `tests/verificaciones.rs`
- **Do**: El estado en las filas, la pantalla de salidas, «Verificar ahora» y el envío.
- **Acceptance**: Cada estado se ve en la fila y en «Todos los agentes»; el mensaje lleva repo, comando, código y el final, con 200 líneas o 16 KB como máximo; no se envía si el agente trabaja; retoma uno cerrado.
- **Verify**: `cargo test --test verificaciones resultados`
- **Notes**: 2026-12-28, en el commit que marca esta tarea. Fuera de Files: `core/{checks,dates}.rs` (el mensaje y sus pruebas), `services/check_run.rs` (cuánto lleva y si la salida cambió), `features/work/{agent,broken_commits,checks,workbench}.rs`, `app/mod.rs`, `ui/` y `tests/capturas/`. Difiere del diseño: hay «Copiar salida»; el aviso de archivos cambiados dice «Al verificar», porque se sabe por repo y no por comando. La ayuda `Agents::end` de las pruebas admite la fila que dice el resultado en lugar de dónde trabaja. Las pruebas `resultados_*` están en `tests/verificaciones/resultados.rs`. Clean-code: none · close calls: none.

## T8 — Medir y probar con Claude Code

- [x] Done
- **Owner**: —
- **Component**: — · **Implements**: R3, R6, E5
- **Files**: `tests/verificaciones.rs`, `tests/claude_real.rs`
- **Do**: Medir la huella y una salida grande, y probar el envío a Claude Code real.
- **Acceptance**: Las medidas quedan en el informe; el mensaje llega entero a Claude Code.
- **Verify**: `cargo test --release --test verificaciones tiempo -- --ignored --nocapture && cargo test --test claude_real -- --ignored`
- **Notes**: 2026-12-28, sin commit todavía. Fuera de Files: `tests/verificaciones/tiempo.rs` (las medidas) y `tests/{reglas,comun/mod}.rs` (la mediana, ahora común). Medidas en release, mediana (p95) de 20, en el entorno de desarrollo: huella de 20.000 archivos 74 ms (82) sin cambios, 115 ms (126) con 100 cambiados y 114 ms (119) con un repo de 1.000 archivos dentro; un comando que escribe 100 MB, 211 ms (242), retiene 256 KiB de salida y la memoria del proceso sube 2,7 MiB como máximo; un cuadro de resultados con 256 KB de salida, 0,16 ms sin salida nueva y 1,5 ms (1,8) con salida nueva en cada uno; un cuadro sin verificaciones, antes (`2953628`) 0,14 ms en un agente y 0,077 ms en «Todos los agentes», después 0,14 y 0,079 ms. Los cuadros son los de las pruebas, sin pintar. Claude Code 2.1.358 contra un modelo de mentira, sin cuenta: el mensaje de tamaño máximo llega entero, pegado y al retomar, y no corre órdenes. Falla su última comprobación: ver «Gaps». No se probó con un modelo de verdad (SC2).

## T9 — Documentar y poner al día el diseño

- [ ] Done
- **Owner**: —
- **Component**: — · **Implements**: all (documentation)
- **Files**: `docs/verificaciones-agente.md`, `docs/arquitectura.md`, `README.md`, `CHANGELOG.md`, `tests/capturas/`
- **Do**: Escribir la guía, con el aviso de que corre código escrito por el agente y los límites. Sumar las capturas y pasar los tableros a «App hoy».
- **Acceptance**: Cada ejemplo corre tal como está escrito; las capturas coinciden con los tableros.
- **Verify**: `cargo test --test capturas -- --ignored`
- **Notes**: —

---

## Gaps found in verification

- [ ] **Claude Code adjunta los archivos que nombra la salida** (R6, E5). Una `@ruta` precedida de un espacio o al comienzo de una línea, también dentro del bloque de ```, hace que Claude Code 2.1.358 lea el archivo y lo mande al modelo, aunque esté fuera del workspace (ruta absoluta, `~/` o `../`), pegada o al retomar. No pasa con `\@`, con `@` seguido de un espacio de ancho cero, entre comillas invertidas, comillas o paréntesis, ni pegada a una palabra. Falta decidir qué hace el mensaje. Lo comprueba `claude_real`: `the_failures_arrive_whole_as_one_message_and_nothing_in_them_runs`.

---

## Verification reports
