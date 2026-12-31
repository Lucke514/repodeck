# Tasks: Seguir con otro agente

> Spec: [spec.md](./spec.md) · Plan: [plan.md](./plan.md)
> Status: approved
> Last updated: 2026-12-30

## T1 [P] — Ver un límite real

- [ ] Done
- **Owner**: —
- **Component**: C1 · **Implements**: R1, E3
- **Files**: `specs/in-progress/seguir-con-otro-agente/comprobado.md`
- **Do**: Anotar lo corrido con servicios simulados. Cuando una cuenta del usuario llegue a su límite en el uso diario, anotar qué informa cada programa, sin datos de la cuenta. No se gasta cupo a propósito.
- **Acceptance**: Se sabe qué informa Claude Code mientras espera el cupo, y si Antigravity se puede reconocer. No detiene a las demás tareas.
- **Verify**: lo anotado, con la versión de cada programa
- **Notes**: 2026-12-30, anotado lo simulado en `comprobado.md`. Falta ver un límite real, que depende del uso diario.

## T2 [P] — Reconocer el límite de cada programa

- [x] Done
- **Owner**: —
- **Component**: C1 · **Implements**: R1, E3
- **Files**: `src/services/agent/mod.rs`, `src/services/agent/claude/mod.rs`, `src/services/agent/codex/mod.rs`, `src/services/agent/antigravity/mod.rs`, `src/services/agent_status.rs`
- **Do**: Sumar `StopFailure` y `Session::limit()`, y borrarlo cuando el agente vuelve a trabajar.
- **Acceptance**: Un límite se distingue de un error de red en Claude Code y en Codex.
- **Verify**: `cargo test agent` con los avisos capturados el 2026-12-29 y un programa de prueba
- **Notes**: 2026-12-30, hecho. Antigravity queda sin reconocer hasta verlo (T1): su corte dice «Se cortó». Sin código muerto ni duplicado.

## T3 [P] — Armar el mensaje

- [x] Done
- **Owner**: —
- **Component**: C2 · **Implements**: R4, E2
- **Files**: `src/core/handoff.rs`, `src/core/mod.rs`, `locales/es.json`, `locales/en.json`
- **Do**: Escribir la función y sus textos.
- **Acceptance**: Cada criterio de R4 tiene su prueba, también el máximo y el `@`.
- **Verify**: `cargo test handoff`, que incluye `the_message_fits`
- **Notes**: 2026-12-30, hecho. Lo citado va entre cercas, algo que el tablero no muestra: hay que ponerlo al día. Sin código muerto ni duplicado.

## T4 — La ventana «Seguir con otro agente»

- [x] Done
- **Owner**: —
- **Component**: C3 · **Implements**: R3, R5, R9, E1, E2, E6, E7
- **Files**: `src/features/work/continue_with.rs`, `src/features/work/new_agent.rs`, `src/features/work/dialog.rs`, `src/features/work/mod.rs`, `locales/`
- **Do**: Compartir las piezas de «Nuevo agente» y dibujar `SeguirVentana` y `SeguirEstados`.
- **Acceptance**: Cada estado del tablero se ve igual en la app, se usa con el teclado y está en los dos idiomas.
- **Verify**: `cargo test --test seguir`, `cargo test --test temas`, `cargo test --test idiomas` y las capturas junto a los tableros
- **Notes**: 2026-12-30, hecho. Los avisos de lo que no se pudo leer no estaban en los tableros. Sin código muerto ni duplicado.

## T5 — Detener uno y abrir el otro

- [x] Done
- **Owner**: —
- **Component**: C4 · **Implements**: R6, R7, E4, E5
- **Files**: `src/features/action.rs`, `src/features/work/workbench.rs`, `src/services/agent/mod.rs`, `tests/seguir.rs`
- **Do**: La acción nueva, el título del trabajo y qué queda si el otro no se abre.
- **Acceptance**: Nunca corren los dos a la vez, y dos confirmaciones abren un solo agente.
- **Verify**: `cargo test --test seguir` con programas de prueba
- **Notes**: 2026-12-30, hecho. El anterior se guarda hasta que el otro informa o pasan 5 s. Sin código muerto ni duplicado.

## T6 — La barra, «Reiniciar», la fila y el aviso

- [x] Done
- **Owner**: —
- **Component**: C5 · **Implements**: R1, R2, R8, R10
- **Files**: `src/features/work/agent.rs`, `src/features/work/closing.rs`, `src/features/work/session.rs`, `src/features/work/notices.rs`, `locales/`
- **Do**: Dibujar `SeguirLimite` y `SeguirReiniciar`, y los textos de la fila y del aviso.
- **Acceptance**: Desde las dos entradas se llega a la ventana, también en la ventana mínima.
- **Verify**: `cargo test --test seguir`, `cargo test --test avisos` y las capturas
- **Notes**: 2026-12-30, hecho. En un agente que se cortó y ya no está abierto, donde no hay «Reiniciar», la barra ofrece «Con otro agente». Sin código muerto ni duplicado.

## T7 — Documentar

- [ ] Done
- **Owner**: —
- **Component**: — · **Implements**: all (documentation)
- **Files**: `docs/codex-antigravity.md`, `docs/hoja-de-ruta.md`, `README.md`, `CHANGELOG.md`, `tests/capturas/taller.rs`
- **Do**: Explicar cómo pasar un trabajo, qué recibe el otro agente y qué no. Sumar las capturas y pasar los tableros a «App hoy» cuando esté en `main`.
- **Acceptance**: La guía describe lo que hace la app, con sus límites.
- **Verify**: seguir la guía en la app
- **Notes**: 2026-12-30, escrita la documentación y las capturas. Falta pasar los tableros a «App hoy», cuando esté en `main`.

---

## Gaps found in verification

---

## Verification reports

### 2026-12-30

- **Gates**: formato y Clippy sin avisos; 948 pruebas pasan, 0 fallan y 105 están ignoradas (base: 892).
- **Revisión**: encontró 13 puntos, todos corregidos. Los más graves: podía abrirse otro agente con el anterior vivo, se recomendaba uno que ya había llegado a su límite, y el mensaje se perdía si el otro se cerraba antes de empezar.
- **Requisitos**: R1 a R10 y E1 a E7 tienen pruebas en `tests/seguir.rs`, `tests/avisos/` y las de `core::handoff` y `services::agent`, con programas de prueba.
- **Sin comprobar**: un límite con una cuenta real (T1), Antigravity en su límite, y la función con los tres programas reales.
- **Converged**: no — falta T1, pasar los tableros a «App hoy» (T7) y que esté en `main`.
