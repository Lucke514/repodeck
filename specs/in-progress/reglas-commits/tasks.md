# Tasks: Reglas de commits

> Spec: [spec.md](./spec.md) · Plan: [plan.md](./plan.md)
> Status: approved
> Last updated: 2026-12-28

## T1 — Comprobar el mecanismo con Git 2.54

- [x] Done
- **Owner**: —
- **Component**: C4 · **Implements**: R9
- **Files**: `tests/reglas.rs`, `tests/comun/reglas.rs`
- **Do**: Pruebas con un programa de mentira que fijen lo que se espera de Git: los hooks por variables de entorno se suman a los del repo, corren antes y reciben la misma entrada.
- **Acceptance**: Con un Git anterior la prueba falla y dice qué versión hace falta. Los hooks de `.git/hooks` y los de `core.hooksPath` siguen corriendo.
- **Verify**: `cargo test --test reglas git_`
- **Notes**: `tests/reglas.rs` (`git_…`) y `tests/comun/reglas.rs`. Clean-code: 0 hits · close calls: none

## T2 — Las reglas, las firmas y la revisión

- [x] Done
- **Owner**: —
- **Component**: C1 · **Implements**: R3, R4, R5, R6, R7, E1, E3, E4, E5, E6
- **Files**: `src/core/rules/mod.rs`, `src/core/rules/check.rs`, `src/core/rules/signature.rs`, `src/core/mod.rs`
- **Do**: Tipos de las reglas, valores por repo, revisión de un commit y quitar firmas.
- **Acceptance**: Cada regla acepta y rechaza lo que dice la spec. Una coautoría de una persona se conserva.
- **Verify**: `cargo test --lib core::rules`
- **Notes**: `src/core/rules/{mod,check,signature}.rs`. `null` en un repo apaga la regla. Clean-code: 0 hits · close calls: none

## T3 — El archivo compartido y las reglas aceptadas

- [x] Done
- **Owner**: —
- **Component**: C2 · **Implements**: R1, R12, E8
- **Files**: `src/core/rules/file.rs`, `src/services/accepted_rules.rs`, `src/services/mod.rs`, `src/app/erase.rs`, `tests/reglas.rs`
- **Do**: Leer y guardar `.repodeck/rules.json` conservando comentarios, y llevar aparte las aceptadas.
- **Acceptance**: Un cambio externo queda pendiente y siguen las anteriores. Cambiar solo espacios o comentarios no pide aceptar. Un archivo roto no se pisa. Al publicar el workspace, el archivo está entre los que suben.
- **Verify**: `cargo test --lib core::rules::file` y `cargo test --test reglas archivo_`
- **Notes**: `src/core/rules/file.rs` y `src/services/accepted_rules.rs`; también `core/claude_settings` (`find`, `input` visibles en el crate) y `tests/ajustes.rs`. La app llama a `open` y `set_language` desde T6. Clean-code: 0 hits · close calls: none

## T4 — `repodeck hook` al hacer un commit

- [x] Done
- **Owner**: —
- **Component**: C3 · **Implements**: R4, R5, R6, R7, E1, E2, E9, E11
- **Files**: `src/services/git_hook.rs`, `src/main.rs`, `locales/es.json`, `locales/en.json`, `tests/reglas.rs`
- **Do**: Atender `pre-commit`, `pre-merge-commit` y `commit-msg`, con la salida en los dos idiomas.
- **Acceptance**: Con repos reales: un commit con firma queda limpio; uno sin formato, con archivos de más o en una rama protegida no se crea y dice por qué. Vale en un worktree y en un submódulo.
- **Verify**: `cargo test --test reglas commit_`
- **Notes**: `src/services/git_hook.rs`, `src/main.rs` y la parte de `src/services/guard.rs` que arma las variables. Clean-code: 0 hits · close calls: none

## T5 — `repodeck hook` al subir

- [x] Done
- **Owner**: —
- **Component**: C3 · **Implements**: R8, E2, E3, E4
- **Files**: `src/services/git_hook.rs`, `locales/es.json`, `locales/en.json`, `tests/reglas.rs`
- **Do**: Revisar en `pre-push` los commits que el remoto no tiene y las ramas de destino.
- **Acceptance**: Lo que entró con `--no-verify`, `cherry-pick`, `rebase` o `revert` se detiene y se nombra. Subir a una rama protegida o borrarla se detiene. Un commit que ya estaba en el remoto no se revisa.
- **Verify**: `cargo test --test reglas subida_`
- **Notes**: `src/services/git_hook.rs`; nombra 10 commits y cuenta el resto. Clean-code: 0 hits · close calls: none

## T6 — Las terminales del workspace reciben las reglas

- [x] Done
- **Owner**: —
- **Component**: C4 · **Implements**: R8, R9, R13, E9
- **Files**: `src/services/guard.rs`, `src/app/mod.rs`, `src/ui/preferences.rs`, `src/services/tools.rs`, `src/services/agent/mod.rs`, `src/services/agent/claude/mod.rs`, `src/services/draft_session.rs`, `src/features/work/workbench.rs`, `src/features/work/git_gate.rs`, `src/features/panel/mod.rs`, `tests/reglas.rs`
- **Do**: Anotar las reglas al abrir un workspace y el idioma al elegirlo, pasar las variables en los cinco lugares y comprobar la versión de Git antes de abrir un agente o un script.
- **Acceptance**: Lo abierto antes de activar las reglas también las cumple. La terminal de inicio de sesión en GitHub no las recibe. Los ajustes que la persona ya pasaba por `GIT_CONFIG_COUNT` se conservan. El repo queda sin cambios.
- **Verify**: `cargo test --test reglas terminal_`
- **Notes**: `Guard::spawn` es la única forma de abrir una terminal de un workspace, y `tests/arquitectura.rs` lo exige. También `src/features/work/git_gate.rs` (aviso de R13) y la espera del asistente en `src/features/panel/`. Límite: al cerrar el aviso se pierde el pedido escrito. Clean-code: 0 hits · close calls: none

## T7 — La sección «Reglas»

- [x] Done
- **Owner**: —
- **Component**: C5 · **Implements**: R2, R3, R13, E5
- **Files**: `src/features/panel/rules.rs`, `src/features/panel/attribution.rs`, `src/features/panel/mod.rs`, `locales/es.json`, `locales/en.json`, `tests/panel.rs`
- **Do**: Activar, cambiar, guardar y descartar reglas y excepciones, según el diseño aprobado.
- **Acceptance**: Todo funciona con el teclado y en los dos idiomas. Una atribución ya configurada sigue igual. La propuesta no se activa sola.
- **Verify**: `cargo test --test panel reglas_` y `cargo test --test temas`
- **Notes**: La sección se repartió en `src/features/panel/rules.rs` y `rules/{form,exceptions,words}.rs`. «Apagar en …» no estaba dibujado y lo pide R3. Una excepción «no se quita» no devuelve la firma de Claude Code en ese repo, porque ese ajuste es del workspace. Clean-code: 0 hits · close calls: none

## T8 — Aceptar un cambio externo y mostrar un archivo roto

- [x] Done
- **Owner**: —
- **Component**: C5 · **Implements**: R12, E8
- **Files**: `src/features/panel/rules.rs`, `src/features/panel/broken.rs`, `src/features/work/sidebar.rs`, `locales/es.json`, `locales/en.json`, `tests/panel.rs`
- **Do**: Mostrar qué cambió, aceptar o rechazar, y avisarlo desde el workspace.
- **Acceptance**: Hasta aceptar rigen las anteriores. Rechazar devuelve el archivo a las aceptadas. Un archivo roto muestra su línea.
- **Verify**: `cargo test --test panel reglas_externas`
- **Notes**: El aviso sale del refresco en segundo plano que ya tenía el workspace (`src/features/work/desk.rs`). El diff muestra juntas las líneas quitadas y después las agregadas, como el resto de la app. Clean-code: 0 hits · close calls: none

## T9 — Los commits de cada agente que no cumplen

- [x] Done
- **Owner**: —
- **Component**: C6 · **Implements**: R10, E7, E10
- **Files**: `src/core/rules/history.rs`, `src/features/work/session.rs`, `src/features/work/overview.rs`, `src/features/work/broken_commits.rs`, `locales/es.json`, `locales/en.json`, `tests/work.rs`
- **Do**: Reconocer los commits de la sesión y mostrar los que no cumplen en su fila y en su detalle.
- **Acceptance**: Aparecen los hechos con `--no-verify` y con `rebase`; no aparecen los que llegaron con un pull. Leerlos no detiene la ventana.
- **Verify**: `cargo test --lib core::rules::history` y `cargo test --test work reglas_`
- **Notes**: La lectura de commits que tenía `src/services/git_hook.rs` pasó a `src/core/rules/log.rs` y la usan los dos. No se muestran los commits que no están en ninguna rama. «A la vez» es que el otro agente trabajaba en ese momento. Clean-code: 0 hits · close calls: none

## T10 — Deshacer esos commits

- [x] Done
- **Owner**: —
- **Component**: C7 · **Implements**: R11, E10
- **Files**: `src/services/undo_commits.rs`, `src/features/work/broken_commits.rs`, `src/features/work/dialog.rs`, `locales/es.json`, `locales/en.json`, `tests/work.rs`
- **Do**: Confirmar y deshacer, comprobando todo de nuevo antes de tocar la rama.
- **Acceptance**: Los cambios quedan listos para un commit nuevo y no se pierde ningún archivo. No se ofrece si ya se subió o tiene otro encima. Si la rama avanzó, no hace nada y lo dice.
- **Verify**: `cargo test --test work deshacer_commits`
- **Notes**: Usa `git update-ref` con el commit que se mostró en vez de `git reset --soft`: deja el índice y los archivos igual, y no mueve la rama si avanzó. No se ofrece para un merge, el primer commit, uno que está en varias ramas ni uno cuya rama no está abierta. Tampoco deshace donde trabaja un agente. Clean-code: 0 hits · close calls: none

## T11 — Medir, y probar con Claude Code real

- [x] Done
- **Owner**: —
- **Component**: C3 · **Implements**: E12, R4, R5
- **Files**: `tests/reglas.rs`, `tests/claude_real.rs`
- **Do**: La medición de E12 y una prueba, ignorada por defecto, en que Claude Code hace un commit desde RepoDeck con un servidor de mentira. SC2 lo corre el usuario con su sesión.
- **Acceptance**: Las reglas suman menos de 300 ms. El commit de Claude Code queda sin coautoría.
- **Verify**: `cargo test --release --test reglas tiempo -- --ignored --nocapture` y `cargo test --test claude_real -- --ignored`
- **Notes**: E12: 4,6 ms con Git solo y 25,2 ms con las reglas (mediana de 20 commits de 20 archivos, `--release`, Git 2.54): suman 20,7 ms. Claude Code 2.1.358 deja el commit sin firma y corrige uno rechazado. SC2 lo corre el usuario con su sesión. Clean-code: 0 hits · close calls: none

## T12 — Documentar y dejar el diseño al día

- [x] Done
- **Owner**: —
- **Component**: — · **Implements**: all (documentation)
- **Files**: `docs/reglas-commits.md`, `docs/configurar.md`, `docs/arquitectura.md`, `docs/hoja-de-ruta.md`, `README.md`, `CHANGELOG.md`, `tests/capturas/configurar.rs`
- **Do**: Escribir la página de la función con sus límites, actualizar lo que hoy nombra «Atribución», sumar las capturas y pasar los tableros aprobados a «App hoy».
- **Acceptance**: La documentación describe lo que la app hace y cada ejemplo funciona. Cada tablero coincide con su captura.
- **Verify**: correr cada ejemplo y `cargo test --test capturas -- --ignored`
- **Notes**: Los ejemplos de `docs/reglas-commits.md` se corrieron con el programa en repos reales. Los 11 tableros están en «App hoy», con su versión en inglés (versión 1798467332-7839 del diseño). `ReglasGitAnterior` y `ReglasRechazo` no tienen captura: se compararon con el código. Clean-code: 0 hits · close calls: none

---

## Gaps found in verification

---

## Verification reports

### Verification report — reglas-commits — 2026-12-28 — pass 1

Change set: `18f6a8a`
Converged: no — awaiting la decisión del usuario sobre R12 y el estado nuevo de «cambio externo»

Las pruebas están en `tests/reglas.rs`, `tests/panel.rs` y `tests/work.rs`. Todas pasaron en la corrida de la línea `Gates`.

| Req | Verdict | Evidence (case · assertion · clause) |
|---|---|---|
| R1 | met | `archivo_de_reglas_sube_al_publicar_el_workspace` · `archivo_las_primeras_reglas_rigen_de_inmediato` · `commit_sin_reglas_todo_sigue_igual` |
| R2 | met | `reglas_se_activan_solo_cuando_se_pide` · `reglas_cada_una_se_cambia_y_se_guarda` · `terminal_abierta_antes_de_activar_las_reglas_tambien_las_cumple` · `reglas_una_atribucion_antigua_queda_igual` · `reglas_activar_conserva_la_firma_propia` · teclado: `reglas_el_foco_sigue_a_las_excepciones` · contraste: `everything_reads_well_in_every_theme` |
| R3 | met | `commit_con_archivos_de_mas_se_rechaza_salvo_la_excepcion` · `reglas_las_excepciones_de_cada_repo` · `reglas_lo_escrito_en_una_excepcion_no_sale_de_ella` |
| R4 | met | `commit_queda_sin_la_firma_y_el_hook_del_repo_la_ve_quitada` · `commit_sin_la_firma_conserva_lo_que_no_la_toca` · `people_and_prose_stay` (personas y prosa se conservan) · Claude Code real: `a_commit_from_repodeck_follows_the_rules` |
| R5 | met | `commit_sin_formato_no_se_crea_y_dice_por_que` · `commit_con_un_mensaje_que_parte_con_numeral` · `commit_en_el_idioma_elegido` |
| R6 | met | `commit_con_archivos_de_mas_se_rechaza_salvo_la_excepcion` · `commit_cuenta_una_vez_un_archivo_renombrado` · `commit_y_subida_de_una_rama_huerfana_no_son_los_primeros` |
| R7 | met | `commit_en_una_rama_protegida_se_rechaza` · `commit_protege_la_principal_que_dice_el_remoto` · `commit_de_un_repo_que_es_submodulo_del_workspace_usa_sus_reglas` |
| R8 | met | `subida_detiene_y_nombra_lo_que_entro_sin_revisar` · `subida_a_una_rama_protegida_o_su_borrado_se_detiene` · `subida_no_revisa_lo_que_el_remoto_ya_tiene` · `subida_y_fila_leen_los_commits_sin_reemplazos` |
| R9 | met | `git_suma_los_hooks_a_los_de_git_hooks` · `git_suma_los_hooks_a_los_de_un_hookspath_propio` · `commit_sigue_corriendo_el_hook_del_repo_y_si_falla_se_detiene` · `subida_pasa_por_el_hook_del_repo_y_si_falla_se_detiene` · `commit_y_subida_no_cambian_nada_del_repo` · a mano, con el programa y Git 2.54: lefthook, pre-commit, husky y Git LFS se instalan; en cada repo se rechazó un commit malo y pasó uno bueno sin firma, y el hook propio corrió en los tres que traen uno para el commit |
| R10 | met | `reglas_marca_lo_hecho_aqui_y_no_lo_que_llego` · `reglas_la_fila_abre_la_lista_una_sola_vez` · `reglas_sin_nada_que_decir_la_fila_se_ve_como_siempre` |
| R11 | met | `deshacer_commits_conserva_los_cambios_en_cada_repo` (también el foco en «Cancelar») · `deshacer_commits_no_toca_una_rama_que_cambio_y_dice_cual` · `deshacer_no_toca_un_repo_con_conflictos_sin_resolver` |
| R12 | spec drift | Cumple cada caso: `reglas_externas_*`, `archivo_un_cambio_externo_queda_pendiente_y_siguen_las_anteriores`, `commit_siguen_las_aceptadas_aunque_cambie_el_archivo`. La última frase ya no vale siempre: si el archivo estaba mal escrito la primera vez que se abrió, hay que aceptar lo que venga después (`archivo_roto_al_abrir_por_primera_vez_pide_aceptar_lo_que_llegue`). Sin eso, un agente podía apagar las reglas al corregirlo |
| R13 | met | `terminal_con_git_anterior_no_abre_un_agente_hasta_que_alcanza` · `terminal_con_git_anterior_se_abre_despues_del_aviso` · `terminal_avisa_al_activar_las_reglas_con_un_git_anterior` · `terminal_con_git_anterior_y_sin_reglas_todo_sigue_igual` |
| E1 | met | `commit_de_un_merge_solo_responde_por_la_rama_y_la_firma` · `commit_corregido_de_un_merge_se_acepta` |
| E2 | met | `commit_primero_de_un_repo_pasa_en_main_y_con_cualquier_cantidad` · `subida_a_un_remoto_vacio_permite_el_primer_commit_en_main` · `subida_de_un_repo_nuevo_con_varias_ramas_permite_su_primer_commit` |
| E3 | met | `what_git_writes_for_a_revert_is_valid` |
| E4 | met | `commit_fixup_se_puede_hacer` · `subida_de_una_firma_o_un_fixup_se_detiene` |
| E5 | met | `commit_del_workspace_protege_su_principal_solo_si_se_activa` |
| E6 | met | `commit_sin_mensaje_tras_quitar_la_firma` |
| E7 | met | `reglas_dos_agentes_a_la_vez_lo_dicen_y_no_dejan_deshacer` |
| E8 | met | `reglas_un_archivo_roto_muestra_su_linea_y_no_se_pisa` · `archivo_roto_no_cambia_lo_que_rige_ni_se_pisa` · `archivo_que_no_es_utf8_no_apaga_las_aceptadas` · `commit_con_las_reglas_rotas_sin_aceptadas_se_rechaza` |
| E9 | met | `commit_no_se_puede_revisar_y_se_rechaza` · `commit_sin_el_programa_ni_el_archivo_se_rechaza_si_habia_reglas_aceptadas` |
| E10 | met | `reglas_dice_lo_subido_lo_cubierto_la_rama_y_lo_que_no_pudo_leer` · `deshacer_commits_no_se_ofrece_para_el_primero_un_merge_ni_dos_ramas` · `deshacer_no_se_ofrece_si_el_clon_no_trae_la_rama` |
| E11 | met | `commit_en_un_worktree_de_fuera_usa_las_reglas_del_repo` · `commit_en_un_submodulo_usa_las_reglas_del_repo` |
| E12 | met | `tiempo_que_suman_las_reglas_a_un_commit`: 4,5 ms con Git solo y 24,8 ms con las reglas, 20,3 ms más |

Coverage: UI (R2, R10–R13), CLI (R5–R8), configuración (R1, E8) · sensitive ground: none touched · keyboard R2 · focus R11 · contrast R2 · error announcement E8
Gates: tests 480 pasan, 0 fallan, 77 ignoradas (baseline 324, 0, 71) · capturas 69 pasan · Claude Code real 5 pasan · lint 0 avisos · format 0 · types 0 errores · Pipeline: ⏳ pending, corre al abrir el PR
Attribution: no failure required attribution
Tests removed: 1 — `attribution_and_unsaved_changes`, de la sección «Atribución» que R2 reemplaza; la cubren `reglas_una_atribucion_antigua_queda_igual` y `reglas_se_descartan`
Clean-code sweep: 0 hits
Shortcuts declared: none
Dead-code sweep: 0 hits (todo lo `pub` nuevo de `src/` y las claves nuevas de `locales/` tienen quien los use) · Reuses y Duplicates del plan sin copias nuevas
Excluded from inventory: none
Docs: `docs/reglas-commits.md` ✅ · README y CHANGELOG ✅ · ejemplos corridos ✅
Integration: not opened yet
Data & delivery: none
Success criteria: SC1 pending rollout check · SC2 pending, lo corre el usuario con su sesión de Claude Code
Superseded: none
Deferred: none
Waived: none
Gaps filed: none — lo que hallaron las dos revisiones se corrigió antes de este informe; R12 pide cambiar la spec, no el código
