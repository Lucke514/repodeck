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
