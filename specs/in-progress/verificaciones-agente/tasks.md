<!-- Task box states and anchors: see .claude/skills/spec-driven/assets/tasks-template.md -->

# Tasks: Verificaciones de cada repo

> Spec: [spec.md](./spec.md) · Plan: [plan.md](./plan.md)
> Status: approved
> Last updated: 2026-12-29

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
- **Notes**: 2026-12-28. Fuera de Files: `tests/verificaciones/tiempo.rs` (las medidas) y `tests/{reglas,comun/mod}.rs` (la mediana, ahora común). Medidas en release, mediana (p95) de 20, en el entorno de desarrollo: huella de 20.000 archivos 74 ms (82) sin cambios, 115 ms (126) con 100 cambiados y 114 ms (119) con un repo de 1.000 archivos dentro; un comando que escribe 100 MB, 211 ms (242), retiene 256 KiB de salida y la memoria del proceso sube 2,7 MiB como máximo; un cuadro de resultados con 256 KB de salida, 0,16 ms sin salida nueva y 1,5 ms (1,8) con salida nueva en cada uno; un cuadro sin verificaciones, antes (`2953628`) 0,14 ms en un agente y 0,077 ms en «Todos los agentes», después 0,14 y 0,079 ms. Los cuadros son los de las pruebas, sin pintar. Claude Code 2.1.358 contra un modelo de mentira, sin cuenta: el mensaje de tamaño máximo llega entero, pegado y al retomar, y no corre órdenes. Claude Code adjuntaba el archivo o el recurso MCP que nombrara una `@` de la salida: `checks::message` les pone `\` delante, y se comprobó que así no se adjunta. No se probó con un modelo de verdad (SC2).

## T9 — Documentar y poner al día el diseño

- [x] Done
- **Owner**: —
- **Component**: — · **Implements**: all (documentation)
- **Files**: `docs/verificaciones-agente.md`, `docs/arquitectura.md`, `README.md`, `CHANGELOG.md`, `tests/capturas/`
- **Do**: Escribir la guía, con el aviso de que corre código escrito por el agente y los límites. Sumar las capturas y pasar los tableros a «App hoy».
- **Acceptance**: Cada ejemplo corre tal como está escrito; las capturas coinciden con los tableros.
- **Verify**: `cargo test --test capturas -- --ignored`
- **Notes**: 2026-12-29, en el commit que marca esta tarea. El ejemplo de la guía corrió tal como está escrito, con npm. Los tableros `Verif*` están en «App hoy» y «En inglés» (versión 1798518294-7508), comparados con las capturas.

---

## Gaps found in verification

## G1 — Cumplir E3 y E4 si otro agente trabaja en otro repo

- [x] Done
- **Owner**: —
- **Component**: C5 · **Implements**: E3, E4
- **Files**: `src/features/work/checks.rs`, `tests/verificaciones.rs`, `docs/verificaciones-agente.md`
- **Do**: Contar solo a quienes trabajan en ese repo, como dice la spec. Si otro agente trabajaba en otra parte, el resultado vale, y al terminar su turno se verifica de nuevo solo si el repo cambió mientras trabajaba (R3).
- **Acceptance**: Spec, guía, código y pruebas dicen lo mismo; un comando que cambia archivos mientras otro agente trabaja en otro repo muestra su resultado al terminar; lo que un agente cambia en un repo ajeno durante una corrida se verifica cuando termina.
- **Verify**: `cargo test --test verificaciones agente`
- **Notes**: 2026-12-29, en el commit que marca esta tarea. Cerrada con G8 y G9: solo el agente del repo o de todo el workspace quita el valor a un resultado; lo que cambia otro se verifica al terminar su turno.

## G2 — Volver a correr lo que se detuvo

- [x] Done
- **Owner**: —
- **Component**: C5 · **Implements**: R7
- **Files**: `src/features/work/checks.rs`, `tests/verificaciones.rs`
- **Do**: Dejar pendiente el repo cuya corrida se detuvo porque el agente volvió a trabajar.
- **Acceptance**: Una corrida pedida con «Verificar ahora» y detenida corre de nuevo al terminar, aunque el turno no cambie nada.
- **Verify**: `cargo test --test verificaciones agente`
- **Notes**: 2026-12-28, en el commit que marca esta tarea. Lo detenido queda pendiente y conserva lo pedido con «Verificar ahora». `agente_dos_comparten_una_corrida` ahora espera esa corrida. Un repo que sale del workspace queda en la cola y recupera su estado al volver.

## G3 — No pisar una huella nueva con una vieja

- [x] Done
- **Owner**: —
- **Component**: C5 · **Implements**: R4
- **Files**: `src/features/work/checks.rs`, `tests/verificaciones.rs`
- **Do**: Ignorar, para cada repo, la mirada que empezó antes que la ya anotada.
- **Acceptance**: Una mirada inicial lenta de otro agente no quita «Verificado».
- **Verify**: `cargo test --test verificaciones agente`
- **Notes**: 2026-12-28, en el commit que marca esta tarea. Cada mirada lleva un número al partir.

## G4 — Ordenar sin romper los comentarios

- [x] Done
- **Owner**: —
- **Component**: C1 · **Implements**: R1
- **Files**: `src/core/checks.rs`
- **Do**: Que un elemento nunca quede detrás de un comentario `//` en la misma línea.
- **Acceptance**: Los tres formatos del informe se guardan en el orden pedido, con sus comentarios y sin repetir nada.
- **Verify**: `cargo test --lib core::checks`
- **Notes**: 2026-12-28, en el commit que marca esta tarea. Regresión de `67d37ca`. Si lo ordenado no se lee igual a lo pedido, se guarda con `sync_list`.

## G5 — Cubrir lo que ninguna prueba nota

- [x] Done
- **Owner**: —
- **Component**: C5, C7 · **Implements**: R4, R9, E5
- **Files**: `tests/verificaciones.rs`, `tests/verificaciones/resultados.rs`
- **Do**: Probar el estado en «Todos los agentes», el indicador que se mueve, el máximo de dos entre dos workspaces y el aviso de salida cortada.
- **Acceptance**: Cada prueba falla al quitar lo que comprueba.
- **Verify**: `cargo test --test verificaciones`
- **Notes**: 2026-12-28, en el commit que marca esta tarea. Cada prueba se comprobó rompiendo lo que cubre.

## G6 — Quitar la regla repetida

- [x] Done
- **Owner**: —
- **Component**: C5 · **Implements**: R7
- **Files**: `src/features/work/checks.rs`, `src/features/work/workbench.rs`
- **Do**: Dejar en un solo lugar «otro agente lo espera» y la búsqueda del workspace de una sesión.
- **Acceptance**: Cada regla está una vez; las pruebas pasan sin cambios.
- **Verify**: `cargo test --test verificaciones`
- **Notes**: 2026-12-28, en el commit que marca esta tarea. Quedan `is_awaited` y `desk_of`. «Enviar al agente» y el cuadro de la conversación usan además una sola regla para lo que hay a medio escribir.

## G7 — Ajustar la guía y el plazo de la huella

- [x] Done
- **Owner**: —
- **Component**: C3 · **Implements**: R3, E6
- **Files**: `docs/verificaciones-agente.md`, `src/services/fingerprint.rs`
- **Do**: Completar las razones del botón apagado. Que el reintento respete `limit`, o que el comentario diga lo que hace.
- **Acceptance**: La guía y el comentario coinciden con el código.
- **Verify**: `cargo test --test verificaciones huella`
- **Notes**: 2026-12-28, en el commit que marca esta tarea. El reintento respeta `limit` (`Tools::run_until`). El mensaje para el agente solo se arma si hay algo enviado con que compararlo.

## G8 — Contar solo a quien trabaja en el repo

- [x] Done
- **Owner**: —
- **Component**: C5 · **Implements**: E3, E4
- **Files**: `src/features/work/checks.rs`, `tests/verificaciones.rs`, `docs/verificaciones-agente.md`
- **Do**: Que un agente de otro repo no cuente por haber coincidido con un cambio ajeno.
- **Acceptance**: Tras coincidir un turno, un comando que cambia archivos muestra su resultado mientras el otro trabaja, y los turnos del otro no suman corridas sin tope.
- **Verify**: `cargo test --test verificaciones agente`
- **Notes**: 2026-12-28, en el commit que marca esta tarea. `workers` cuenta solo con `is_in`, al partir la corrida y al empezar a trabajar.

## G9 — Decidir qué pasa si no se sabe quién cambió el repo

- [x] Done
- **Owner**: —
- **Component**: C5, C7 · **Implements**: R3, R4, E3, E4
- **Files**: `specs/in-progress/verificaciones-agente/spec.md`, `src/features/work/checks.rs`, `src/features/work/check_results.rs`, `locales/es.json`, `locales/en.json`, `tests/verificaciones.rs`, `docs/verificaciones-agente.md`
- **Do**: Cumplir R3 y E4 como quedaron el 2026-12-29 (decisión del usuario): el resultado se muestra y se verifica otra vez al terminar ese agente. Quitar la segunda vez única y el resultado en duda.
- **Acceptance**: Spec, guía, código y pruebas dicen lo mismo; la fila no calla un fallo; los avisos de la pantalla no se contradicen.
- **Verify**: `cargo test --test verificaciones`
- **Notes**: 2026-12-29, en el commit que marca esta tarea. Cada resultado recuerda con qué contenido partió y qué turnos se cruzaron. Uno de ellos que termina bien con el repo cambiado pide otra corrida, salvo que haya quedado como al partir. Se quitaron la segunda vez única y el resultado en duda. Un resultado de antes de un cambio ya no muestra además «El resultado vale».

## G10 — Un agente cortado no quita el resultado de otro

- [x] Done
- **Owner**: —
- **Component**: C5 · **Implements**: R4, E4
- **Files**: `src/features/work/checks.rs`, `tests/verificaciones.rs`
- **Do**: Conservar el resultado si el turno que terminó se cortó y el contenido es el ya verificado.
- **Acceptance**: Moneda sigue «Verificado» cuando Web se corta sin haber cambiado `api`.
- **Verify**: `cargo test --test verificaciones agente`
- **Notes**: 2026-12-28, en el commit que marca esta tarea. Un turno cortado no toca el resultado que ya cubre ese contenido. El que se corta durante una corrida queda como antes: depende de G9.

## G11 — Probar lo que ninguna prueba nota

- [x] Done
- **Owner**: —
- **Component**: C5, C7 · **Implements**: R4, E3, E4, E6
- **Files**: `tests/verificaciones.rs`, `tests/verificaciones/resultados.rs`, `src/services/agent/claude/screen.rs`
- **Do**: Cubrir al que ya trabajaba cuando parte la corrida, el turno que termina durante ella, la huella más nueva al comparar y la línea de escritura que no se reconoce. Contar como escrita una línea recortada.
- **Acceptance**: Cada prueba falla al quitar lo que comprueba.
- **Verify**: `cargo test --test verificaciones && cargo test --lib screen`
- **Notes**: 2026-12-29, en el commit que marca esta tarea. Cubiertos el que ya trabajaba al partir, el turno que termina durante la corrida, la huella más nueva al comparar, la línea que no se reconoce y la línea recortada, que cuenta como escrita. Cada prueba se comprobó rompiendo lo que cubre.

## G12 — Verificar otra vez aunque el agente siga con otro pedido

- [x] Done
- **Owner**: —
- **Component**: C5 · **Implements**: R3, R4
- **Files**: `src/features/work/checks.rs`, `tests/verificaciones.rs`
- **Do**: Al comparar un turno que terminó bien, pedir la corrida aunque su agente ya trabaje, si ese agente no la bloquea.
- **Acceptance**: Un agente de otro repo que termina y sigue enseguida no deja sin estado la fila del que espera, y la corrida parte aunque su turno siguiente se corte.
- **Verify**: `cargo test --test verificaciones agente`
- **Notes**: 2026-12-29, en el commit que marca esta tarea. `agente_de_otro_repo_que_sigue_enseguida_no_retrasa_la_otra_corrida` falla sin el arreglo.

---

## Verification reports

### Verification report — verificaciones-agente — 2026-12-28 — pass 1

Change set: `ee202ec`
Converged: no — G1 a G7 abiertas, T9 sin marcar y «Revisión» pendiente

| Req | Verdict | Evidence (case · assertion · clause) |
|---|---|---|
| R1 | partially met | `configurar_guardar_acepta_lo_que_se_escribio` — parte sin verificaciones, agrega y queda en el archivo compartido; `configurar_lo_que_la_persona_ordena_o_quita_con_el_teclado_queda_aceptado` — ordena y quita con teclado; `archivo_se_lee_en_su_orden_y_se_guarda_igual` — otra lectura ve lo mismo; `agente_sin_verificaciones_no_lanza_nada` — nada corre solo; `ui::theme::tests::everything_reads_well_in_every_theme` — contraste; runner: `ok` en cada una; CN: las dos `configurar_*` fallan. Falta: ordenar falla con ciertos comentarios (G4) |
| R2 | met | `aceptar_lo_que_llega_la_primera_vez_no_esta_aceptado`, `aceptar_un_cambio_externo_deja_solo_ese_repo_sin_verificar`, `agente_sin_los_comandos_aceptados_no_corre_nada` — recién clonado o cambiado por fuera no corre; `configurar_guardar_acepta_lo_que_se_escribio` — lo escrito queda aceptado; `configurar_agregar_junto_a_un_comando_sin_aceptar_no_lo_acepta` — guardar no acepta lo ajeno; `configurar_la_pregunta_acepta_lo_que_muestra_y_corre_lo_pendiente` — el foco parte en «No aceptar»; runner: `ok`; CN: fallan las 4 que se corrieron con el cambio |
| R3 | met | `agente_verifica_lo_que_cambio_y_no_repite_un_contenido` — corre solo lo cambiado, nada tras una pregunta y no repite; `huella_es_igual_antes_y_despues_del_commit_y_no_toca_el_repo` y `huella_cambia_con_un_archivo_editado_nuevo_o_borrado_y_no_con_uno_ignorado` — qué cuenta como cambio; runner: `ok`; CN: la primera falla sin detectar cambios. Al quitar «no repite» falla `agente_dos_comparten_una_corrida`, no la primera |
| R4 | partially met | `resultados_un_fallo_se_ve_en_la_fila_en_el_agente_y_en_su_pantalla` — «Falla Pruebas» y el repo; `resultados_la_salida_se_lee_mientras_corre` — «Verificando»; `resultados_mientras_se_compara_un_turno_no_se_muestra_el_anterior` — «Verificado»; `agente_sin_verificaciones_no_lanza_nada` — sin verificaciones; runner: `ok`; CN: fallan las 3 `resultados_*`. Falta: una huella vieja quita «Verificado» (G3); nada comprueba «Todos los agentes» ni que el indicador se mueva: al romperlos pasan 107 de 107 (G5) |
| R5 | met | `resultados_la_salida_se_lee_mientras_corre` — se lee mientras corre; `resultados_un_fallo_se_ve_en_la_fila_en_el_agente_y_en_su_pantalla` — comando, código y salida; runner: `ok`; CN: fallan las 2. Cuánto tardó solo se comprueba por el prefijo «Falló · » |
| R6 | met | `resultados_enviar_al_agente_le_pega_lo_que_fallo_y_vuelve_a_el` — llega y parte a trabajar (agente de mentira); `core::checks::tests::each_failure_is_told_with_its_repo_command_and_ending` — repo, comando, código, final y varias juntas; `core::checks::tests::escape_sequences_are_removed_even_in_two_pieces` — sin colores; `claude_real::the_failures_arrive_whole_as_one_message_and_nothing_in_them_runs` — Claude Code 2.1.358 con modelo de mentira; runner: `ok`; CN: la primera falla. «Nunca por su cuenta»: CN con envío automático → 17 fallan. Sin probar con un modelo de verdad |
| R7 | partially met | `agente_que_vuelve_a_trabajar_detiene_lo_suyo_sin_contarlo_como_fallo` — se detiene, no cuenta como fallo y corre de nuevo; `comando_muestra_la_salida_mientras_corre_y_se_detiene_con_todo` — sin procesos vivos; runner: `ok`; CN: la primera falla. Falta: lo pedido con «Verificar ahora» no corre de nuevo si el turno no cambia nada (G2) |
| R8 | met | `agente_verifica_lo_que_cambio_y_no_repite_un_contenido` — segunda corrida sin cambios; `resultados_de_antes_de_un_cambio_lo_dicen_y_no_se_envian` — con el botón; runner: `ok`; CN: la primera falla |
| R9 | partially met | `agente_corre_dos_repos_a_la_vez_en_toda_la_app_y_todas_las_de_cada_uno` — corren todas aunque falle la primera; `agente_un_repo_que_sale_del_workspace_deja_la_cola` — un tercero espera; `agente_que_vuelve_a_trabajar_detiene_lo_suyo_sin_contarlo_como_fallo` — el orden; runner: `ok`; CN: sin «corren todas» falla la primera, con tres lugares falla la segunda. Falta: el máximo entre dos workspaces no tiene prueba; se cumple, comprobado con una temporal (G5) |
| R10 | met | `comando_corre_en_su_carpeta_con_el_path_del_shell` — carpeta y PATH del shell; runner: `ok`; CN: falla sin la carpeta y sin el PATH. A mano: el ejemplo de la guía usó el Node 22.24.0 del PATH del shell. Sin probar con un administrador de versiones real |
| E1 | met | `comando_que_no_existe_o_no_se_puede_ejecutar_es_un_fallo` — fallo con lo que dijo la terminal; runner: `ok`; CN: falla |
| E2 | met | `comando_se_corta_por_tiempo`, `agente_con_un_comando_que_se_pasa_del_tiempo_falla_y_no_deja_procesos` — fallo por tiempo y sin procesos, con un límite corto de prueba; runner: `ok`; CN: fallan las 2 |
| E3 | spec drift | `agente_que_cambia_el_repo_mientras_se_verifica_deja_sin_valor_el_resultado` cumple la cláusula; runner: `ok`; CN: falla. El código también descarta el resultado si el otro agente trabaja en otro repo; la spec dice «ahí» (G1) |
| E4 | spec drift | `agente_con_un_comando_que_cambia_archivos_vale_el_resultado` — vale, lo dice y no repite, sin otros agentes; runner: `ok`; CN: falla. Con un agente trabajando en otro repo, el resultado se descarta (G1) |
| E5 | partially met | `comando_con_100_mb_de_salida_conserva_solo_el_final` — conserva el final; `core::checks::tests::only_the_end_is_sent_and_no_character_is_split` — límite de lo que se envía; `services::check_run::tests::only_the_end_of_a_long_output_is_kept` — memoria; runner: `ok`; CN: fallan las 3. Falta: ninguna prueba busca el aviso «se cortó» en pantalla (G5) |
| E6 | met | `resultados_no_se_envia_si_el_agente_trabaja_o_espera` — no deja y dice por qué; `resultados_enviar_a_un_agente_cerrado_retoma_su_conversacion`; runner: `ok`; CN: la primera falla |
| E7 | met | `agente_dos_comparten_una_corrida` — una corrida y los dos la muestran; runner: `ok`; CN: falla al quitar «no repite un contenido» |
| E8 | met | `aceptar_con_un_archivo_roto_no_hay_nada_aceptado`, `agente_sin_los_comandos_aceptados_no_corre_nada`, `configurar_con_el_archivo_roto_dice_la_linea_y_no_guarda_encima`; runner: `ok`; CN: fallan las 3 |
| E9 | met | `comando_no_recibe_entrada`; runner: `ok`; CN: falla |
| E10 | met | `agente_al_cerrar_no_quedan_procesos`, `comando_al_soltarlo_no_queda_corriendo`, `comando_no_queda_corriendo_si_repodeck_muere_sin_cerrar`; runner: `ok`; CN: fallan las 3. Solo en Linux |
| E11 | met | `agente_cortado_o_cerrado_no_verifica_solo` — no corre solo y «Verificar ahora» sirve; runner: `ok`; CN: falla |
| E12 | met | `agente_no_corre_lo_de_un_repo_fuera_del_workspace_ni_sin_clonar`, `agente_en_un_repo_sin_clonar_no_corre_nada_ahi`, `archivo_al_guardar_conserva_comentarios_y_repos_ausentes`; runner: `ok`; CN: fallan las 2 primeras |

Coverage: none — la spec no tiene líneas de cobertura
Gates: tests, lint y format: los corrió la sesión principal en `ee202ec` (607 pasan, 88 ignoradas, 0 avisos, formato bien) · en esta pasada: `--test verificaciones` 107 pasan, 0 fallan, 5 ignoradas; `--lib` filtrado a verificaciones 23 pasan; `temas` 5; `arquitectura` 3; `claude_real` 6 de 7 (filtro `the_`); capturas de verificaciones 4 · types: no se corrió aparte, Clippy ya compila todo · base actual `d7f6382`: 484 pasan, 0 fallan, 77 ignoradas, 0 avisos · Pipeline: «Revisión» en Linux y macOS pendiente, sin PR
Attribution: none — ningún fallo en las corridas
Tests removed: none
Clean-code sweep: 2 — regla repetida en `src/features/work/checks.rs:530` y `:553`; búsqueda del workspace repetida en `src/features/work/workbench.rs` (G6)
Shortcuts declared: none
Dead-code sweep: none (alcance: este árbol)
Excluded from inventory: none
Docs: `docs/verificaciones-agente.md` con dos imprecisiones (G2, G7) · `docs/arquitectura.md`, `README.md` y `CHANGELOG.md` coinciden · ejemplo corrido con npm · capturas sin comparar con los tableros (T9)
Integration: pending — falta abrir el PR a `main` y que pase «Revisión»; lo fusiona el usuario
Data & delivery: sin migraciones ni flags · medidas en release, Linux, mediana (p95) de 20: huella de 20.000 archivos 64,8 ms (72,1), 108,8 (110,5) con 100 cambiados y 111,1 (118,7) con un repo de 1.000 dentro; huella inicial de 20 repos 146,6 ms (157,5); comando de 100 MB 241 ms (272), retiene 256 KiB; cuadro de resultados con 256 KB 0,186 ms y 1,77 (2,13) con salida nueva; cuadro sin verificaciones 0,146 ms en un agente y 0,079 en «Todos los agentes»
Success criteria: SC1 pendiente, 30 días de uso · SC2 pendiente, requiere un modelo de verdad
Superseded: none
Deferred: none
Waived: none
Gaps filed: G1 (E3 y E4, decide la persona), G2 (R7), G3 (R4), G4 (R1), G5 (pruebas de R4, R9 y E5), G6 (repetido), G7 (guía y plazo)

### Verification report — verificaciones-agente — 2026-12-28 — pass 2

Change set: `3bf0576`
Converged: no — G1 reabierta, G8 a G11 abiertas, T9 sin marcar y «Revisión» pendiente

Solo las filas que cambian de veredicto respecto de la pasada 1.

| Req | Verdict | Evidence (case · assertion · clause) |
|---|---|---|
| R1 | met | `core::checks::tests::reordering_never_leaves_an_item_behind_a_line_comment` — los tres formatos de G4; `core::checks::tests::reordering_reads_as_asked_with_any_comments_commas_and_line_ends` — queda en el orden pedido, con cada comentario una vez; runner: `ok`; CN: la segunda falla sin el salto de línea |
| R3 | spec drift | Con el contenido igual al último verificado, corre otra vez si un agente de otro repo terminó y el repo cambió durante la corrida; si pasa de nuevo, ni corre ni vale. Un cambio real de un tercer agente queda sin verificar (G9). Lo demás sigue como en la pasada 1 |
| R7 | met | `agente_que_vuelve_a_trabajar_no_pierde_lo_pedido_con_verificar_ahora` — la tercera corrida parte aunque el turno no cambie nada; `agente_dos_comparten_una_corrida` — lo pedido sigue en pie para el otro; runner: `ok`; CN: fallan las 2 |
| R9 | met | `agente_corre_dos_repos_a_la_vez_en_toda_la_app_y_todas_las_de_cada_uno` — la del otro workspace no parte con los dos lugares ocupados; runner: `ok`; CN: falla con el máximo por workspace |
| E5 | met | `resultados_una_salida_larga_dice_que_se_corto` — el aviso se ve en pantalla; runner: `ok`; CN: falla |

Sin cambio de veredicto, con otra razón: R4 partially met — G3 y G5 cerradas, pero la fila calla cuando el resultado queda en duda, también si falló, y cuando otro agente se corta (G9, G10) · E3 spec drift — «Verificado» mientras trabaja el agente de otro repo que lo cambió, y a la segunda no verifica de nuevo (G9) · E4 spec drift — se descarta si el otro agente coincidió antes con un cambio (G8); vuelve a correr una vez (G9)

Coverage: none — la spec no tiene líneas de cobertura
Gates: las suites completas, `claude_real`, capturas, format y lint los corrió la sesión principal (620 pasan, 89 ignoradas) · en esta pasada, en un worktree en `3bf0576`: 22 roturas, con `--test verificaciones` (113 pruebas) o `--lib core::checks` (12) en cada una; 16 detectadas y 6 no · Pipeline: «Revisión» en Linux y macOS pendiente, sin PR
Attribution: none — los únicos fallos fueron los provocados
Tests removed: none — `agente_de_otro_repo_que_cambia_el_que_se_verifica_tambien_deja_sin_valor_el_resultado` pasó a `agente_de_otro_repo_que_cambia_el_que_se_verifica_lo_verifica_al_terminar`, con otra expectativa, por G1
Clean-code sweep: none — G6 cerrada
Shortcuts declared: none
Dead-code sweep: none (alcance: el diff de `3bf0576`)
Excluded from inventory: el encabezado y la conversación que trajo el PR 15, salvo `claude::input` y `has_typed`
Docs: `docs/verificaciones-agente.md` describe la segunda vez y el resultado en duda, que la spec no contempla (G9) · los textos de la pantalla se contradicen en ese caso (G9)
Integration: pending — falta abrir el PR a `main` y que pase «Revisión»; lo fusiona el usuario
Data & delivery: sin migraciones ni flags · medidas sin repetir, valen las de la pasada 1 sobre `ee202ec`
Success criteria: SC1 pendiente, 30 días de uso · SC2 pendiente, requiere un modelo de verdad
Superseded: none
Deferred: none
Waived: none
Gaps filed: G1 reabierta · G8 (E3, E4), G9 (R3, R4, E3, E4; decide el usuario), G10 (R4, E4), G11 (pruebas y línea recortada)

### Verification report — verificaciones-agente — 2026-12-29 — pass 3

Change set: `07c9ae7`
Converged: no — G12 abierta, T9 sin marcar y «Revisión» pendiente

«CN»: se rompió el código y la prueba falló. «Pasada 1» y «pasada 2» remiten a la evidencia de esos informes; sus pruebas siguen pasando en este árbol.

| Req | Verdict | Evidence (case · assertion · clause) |
|---|---|---|
| R1 | met | pasada 2 |
| R2 | met | pasada 1 |
| R3 | partially met | `agente_de_otro_repo_que_cambia_el_que_se_verifica_lo_verifica_al_terminar`, `agente_de_otro_repo_que_termina_durante_la_corrida_pide_otra` — corre otra vez al terminar el otro; `agente_de_otro_repo_en_cada_corrida_no_deja_nada_sin_verificar` — una por turno, y se prueba lo último; `agente_que_no_coincidio_con_la_corrida_no_repite_un_contenido` — no repite; runner: `ok`; CN: fallan las tres primeras. Falta: no parte si el agente ya sigue con otro pedido (G12). Lo demás, pasada 1 |
| R4 | partially met | pasadas 1 y 2; ya no hay resultados en duda. `agente_de_otro_que_se_corta_no_quita_el_verificado` — la fila conserva «Verificado»; runner: `ok`; CN: falla. Falta: la fila queda sin estado en el caso de G12 |
| R5 | met | pasada 1 |
| R6 | met | pasada 1. Sin probar con un modelo de verdad |
| R7 | met | pasada 2; CN repetido: fallan `agente_que_vuelve_a_trabajar_no_pierde_lo_pedido_con_verificar_ahora` y `agente_dos_comparten_una_corrida` |
| R8 | met | pasada 1 |
| R9 | met | pasada 2 |
| R10 | met | pasada 1. Sin probar con un administrador de versiones real |
| E1 | met | pasada 1 |
| E2 | met | pasada 1 |
| E3 | met | `agente_que_cambia_el_repo_mientras_se_verifica_deja_sin_valor_el_resultado`, `agente_del_repo_que_ya_trabajaba_al_partir_deja_sin_valor_el_resultado` — no vale y verifica de nuevo cuando terminan; runner: `ok`; CN: fallan las 2 |
| E4 | met | `agente_con_un_comando_que_cambia_archivos_vale_el_resultado` — vale, lo dice y no repite; `agente_que_coincidio_antes_y_trabaja_en_otro_repo_no_quita_el_resultado`, `agente_de_otro_repo_que_ya_trabajaba_al_partir_no_quita_el_resultado` — vale con otro trabajando en otra parte; `agente_de_otro_repo_que_se_corta_no_pide_nada_ni_quita_el_resultado` — vale si se corta; runner: `ok`; CN: fallan las 3 últimas, y la primera en la pasada 1 |
| E5 | met | pasadas 1 y 2 |
| E6 | met | pasada 1, más `resultados_no_se_envia_sin_reconocer_la_linea_donde_se_escribe` y `only_an_input_known_to_be_empty_is_free` con la línea recortada; runner: `ok`; CN: fallan las 2 |
| E7 | met | `agente_dos_comparten_una_corrida`, pasada 1 |
| E8 | met | pasada 1 |
| E9 | met | pasada 1 |
| E10 | met | pasada 1. Solo en Linux |
| E11 | met | pasada 1 |
| E12 | met | pasadas 1 y 2 |

Coverage: none — la spec no tiene líneas de cobertura
Gates: las suites completas, `claude_real`, capturas, format y lint los corrió la sesión principal en este árbol (636 pasan) · en esta pasada, en un worktree: 15 roturas, 14 con `--test verificaciones` (125 pruebas) y 1 con `--lib screen`, todas detectadas; 84 secuencias al azar sin «Verificado» falso · Pipeline: «Revisión» en Linux y macOS pendiente, sin PR
Attribution: none — los únicos fallos fueron los provocados
Tests removed: 1 — `agente_con_un_comando_que_cambia_archivos_y_otros_trabajando_no_repite_sin_fin`, que fijaba la segunda vez única y el resultado en duda; la reemplazan las pruebas de R3 y E4 de esta tabla (decisión del usuario, 2026-12-29)
Clean-code sweep: none
Shortcuts declared: none
Dead-code sweep: none (alcance: el diff de verificaciones desde `ae5a26f`)
Excluded from inventory: la paleta de comandos (PR 17); no usa las verificaciones
Docs: `docs/verificaciones-agente.md` coincide con el código, salvo G12 · capturas sin comparar con los tableros en esta pasada (T9)
Integration: pending — falta abrir el PR a `main` y que pase «Revisión»; lo fusiona el usuario
Data & delivery: sin migraciones ni flags · medidas sin repetir, valen las de la pasada 1 sobre `ee202ec`
Success criteria: SC1 pendiente, 30 días de uso · SC2 pendiente, requiere un modelo de verdad
Superseded: none
Deferred: none
Waived: none
Gaps filed: G12 (R3, R4) · cerradas G1, G8, G9, G10 y G11

Después de la pasada 3: G12 y T9 cerradas. Con el arreglo de G12 pasan todas las suites (637, 91 ignoradas), formato y Clippy. Para converger falta «Revisión» en el PR, con macOS.
