<!-- Task box states and anchors: see .claude/skills/spec-driven/assets/tasks-template.md -->

# Tasks: Verificaciones de cada repo

> Spec: [spec.md](./spec.md) · Plan: [plan.md](./plan.md)
> Status: in-review
> Last updated: 2026-12-28

## T1 — Leer y guardar las verificaciones

- [ ] Done
- **Owner**: —
- **Component**: C1 · **Implements**: R1, R9, E8, E12
- **Files**: `src/core/checks.rs`, `src/core/rules/file.rs`, `tests/verificaciones.rs`
- **Do**: El archivo compartido: leerlo, guardarlo y decir la línea de un error. Extraer lo común con el de reglas.
- **Acceptance**: Guarda y vuelve a leer lo mismo, en orden; conserva comentarios y repos ausentes; un error dice su línea y no se pisa.
- **Verify**: `cargo test --test verificaciones archivo`
- **Notes**: —

## T2 — Huella del contenido

- [ ] Done
- **Owner**: —
- **Component**: C3 · **Implements**: R3, E3, E4
- **Files**: `src/services/fingerprint.rs`, `tests/verificaciones.rs`
- **Do**: Calcularla con índice y objetos temporales.
- **Acceptance**: Igual antes y después del commit; cambia con un archivo editado, nuevo o borrado; no cambia con uno ignorado; `.git` queda idéntico; sirve en un repo sin commits y en un worktree.
- **Verify**: `cargo test --test verificaciones huella`
- **Notes**: —

## T3 — Correr y detener un comando

- [ ] Done
- **Owner**: —
- **Component**: C4 · **Implements**: R5, R7, R10, E1, E2, E5, E9, E10
- **Files**: `src/services/check_run.rs`, `src/services/tools.rs`, `tests/verificaciones.rs`
- **Do**: Correrlo con el entorno del shell de la persona, capturar el final de la salida y detener el grupo.
- **Acceptance**: Usa el PATH que carga el shell; un comando que no existe es un fallo; se corta por tiempo y por pedido sin dejar procesos; una salida de 100 MB no llena la memoria; no recibe entrada ni las variables de los hooks.
- **Verify**: `cargo test --test verificaciones comando`
- **Notes**: —

## T4 — Aceptar los comandos en este computador

- [ ] Done
- **Owner**: —
- **Component**: C2 · **Implements**: R2, E8
- **Files**: `src/services/accepted_checks.rs`, `src/app/erase.rs`, `tests/verificaciones.rs`
- **Do**: Guardar lo aceptado por workspace y repo, y comparar.
- **Acceptance**: Lo que llega la primera vez no está aceptado; un cambio externo deja solo ese repo sin verificar; un archivo roto no acepta nada; «Borrar datos» lo borra.
- **Verify**: `cargo test --test verificaciones aceptar`
- **Notes**: —

## T5 — Decidir cuándo se verifica

- [ ] Done
- **Owner**: —
- **Component**: C5 · **Implements**: R3, R4, R7, R8, R9, E3, E4, E7, E10, E11, E12
- **Files**: `src/features/work/checks.rs`, `src/features/work/session.rs`, `src/features/work/desk.rs`, `src/features/work/workbench.rs`, `tests/verificaciones.rs`
- **Do**: Huellas por turno, repos tocados, cola de dos repos, resultados por contenido y detención.
- **Acceptance**: Corre solo lo que cambió; no repite un contenido ya verificado; se detiene si el agente sigue y vuelve a correr al terminar; dos agentes comparten resultado; un agente cortado no verifica solo; cerrar detiene todo.
- **Verify**: `cargo test --test verificaciones agente`
- **Notes**: —

## T6 — Sección «Verificaciones» y aceptación

- [ ] Done
- **Owner**: —
- **Component**: C6 · **Implements**: R1, R2, E8, E12
- **Files**: `src/features/panel/checks.rs`, `src/features/panel/mod.rs`, `src/features/work/workbench.rs`, `locales/es.json`, `locales/en.json`, `tests/verificaciones.rs`
- **Do**: La sección de Configurar y la pregunta para aceptar, según los tableros aprobados.
- **Acceptance**: Agrega, cambia, ordena y quita con mouse y teclado; el foco no parte en aceptar; guardar en Configurar acepta; contraste en los seis temas.
- **Verify**: `cargo test --test verificaciones configurar && cargo test --test temas`
- **Notes**: —

## T7 — Filas, resultados y «Enviar al agente»

- [ ] Done
- **Owner**: —
- **Component**: C7 · **Implements**: R4, R5, R6, R8, E1, E2, E4, E5, E6, E7
- **Files**: `src/features/work/check_results.rs`, `src/features/work/sidebar.rs`, `src/features/work/overview.rs`, `src/features/action.rs`, `src/app/dispatch.rs`, `locales/es.json`, `locales/en.json`, `tests/verificaciones.rs`
- **Do**: El estado en las filas, la pantalla de salidas, «Verificar ahora» y el envío.
- **Acceptance**: Cada estado se ve en la fila y en «Todos los agentes»; el mensaje lleva repo, comando, código y el final, con 200 líneas o 16 KB como máximo; no se envía si el agente trabaja; retoma uno cerrado.
- **Verify**: `cargo test --test verificaciones resultados`
- **Notes**: —

## T8 — Medir y probar con Claude Code

- [ ] Done
- **Owner**: —
- **Component**: — · **Implements**: R3, R6, E5
- **Files**: `tests/verificaciones.rs`, `tests/claude_real.rs`
- **Do**: Medir la huella y una salida grande, y probar el envío a Claude Code real.
- **Acceptance**: Las medidas quedan en el informe; el mensaje llega entero a Claude Code.
- **Verify**: `cargo test --release --test verificaciones tiempo -- --ignored --nocapture && cargo test --test claude_real -- --ignored`
- **Notes**: —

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

---

## Verification reports
