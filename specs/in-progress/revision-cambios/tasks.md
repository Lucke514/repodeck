# Tasks: Revisión de cambios

> Spec: [spec.md](./spec.md) · Plan: [plan.md](./plan.md)
> Status: approved
> Last updated: 2026-12-28

## T1 — Los comentarios y el mensaje

- [x] Done
- **Owner**: —
- **Component**: C1 · **Implements**: R7, E3, E6
- **Files**: `src/core/comments.rs`, `src/core/quote.rs`, `src/core/checks.rs`, `locales/es.json`, `locales/en.json`
- **Do**: El comentario, el seguimiento de su línea y el mensaje.
- **Acceptance**: Cada cláusula de R7 sobre el mensaje, E3 y E6 tiene su prueba, también con texto que intenta cerrar el bloque o adjuntar un archivo.
- **Verify**: `cargo test --lib core::`
- **Notes**: «La línea cambió» se ve recién en T6; aquí va marcada en el comentario y en el mensaje.

## T2 — Leer los cambios de todos los repos

- [x] Done
- **Owner**: —
- **Component**: C2 · **Implements**: R2, R3, E1, E2
- **Files**: `src/services/changes_reader.rs`, `src/services/mod.rs`
- **Do**: El lector, con repos reales en las pruebas.
- **Acceptance**: Un repo que falla no oculta a los demás, y una respuesta atrasada no pisa una nueva.
- **Verify**: `cargo test --lib services::changes_reader`
- **Notes**: —

## T3 — La fila «Cambios», la lista y el código

- [x] Done
- **Owner**: —
- **Component**: C3 · **Implements**: R1, R2, R3, E7
- **Files**: `src/features/work/review.rs`, `src/features/repo/detail/changes.rs`, `src/features/work/sidebar.rs`, `src/features/work/desk.rs`, `src/features/work/screen.rs`, `tests/revision.rs`
- **Do**: Lo que muestra el tablero C1, sin comentar todavía.
- **Acceptance**: Cada cláusula de R1, R2 y R3 tiene su prueba, y dibujar 20 repos y 500 archivos toma menos de 16 ms por cuadro.
- **Verify**: `cargo test --test revision --test repo`
- **Notes**: El cuadro completo con 20 repos y 500 archivos, en release: p95 menor que 1 ms.

## T4 — Comentar una línea

- [x] Done
- **Owner**: —
- **Component**: C3 · **Implements**: R4, R5, R9, E3
- **Files**: `src/features/work/review.rs`, `src/features/repo/detail/changes.rs`, `tests/revision.rs`, `tests/idiomas.rs`
- **Do**: El cuadro del tablero C2 y los comentarios de C3.
- **Acceptance**: Todo se hace con el teclado, y un texto a medias sobrevive al cambio de archivo.
- **Verify**: `cargo test --test revision --test idiomas`
- **Notes**: Cambiar y quitar un comentario está probado en `core`, sin dibujar (T6).

## T5 — Elegir el agente y enviar

- [x] Done
- **Owner**: —
- **Component**: C4 · **Implements**: R6, R7, E4, E5
- **Files**: `src/features/work/review.rs`, `src/features/work/workbench.rs`, `src/features/action.rs`, `tests/revision.rs`
- **Do**: El pie de C3, la lista de C4 y el motivo de C5.
- **Acceptance**: Con un agente de mentira se comprueba el mensaje recibido, y que un envío que no llega conserva los comentarios.
- **Verify**: `cargo test --test revision`
- **Notes**: El envío está en `review/send.rs`. Que llegó se sabe por la conversación del agente; se esperan 20 s. Con un agente de mentira, en `tests/revision/envio.rs`.

## T6 — Los estados y la ventana mínima

- [x] Done
- **Owner**: —
- **Component**: C3 · **Implements**: R2, R5, E1, E2, E3, E8
- **Files**: `src/features/work/review.rs`, `tests/revision.rs`
- **Do**: Los tableros C6 y C7, cuando estén aprobados.
- **Acceptance**: Cada estado dibujado tiene su prueba.
- **Verify**: `cargo test --test revision`
- **Notes**: Cambiar y quitar un comentario quedaron probados dibujando.

## T7 — Preguntar antes de perderlos

- [x] Done
- **Owner**: —
- **Component**: C5 · **Implements**: R8
- **Files**: `src/features/work/closing.rs`, `src/app/dispatch.rs`, `src/app/overlays.rs`, `tests/revision.rs`
- **Do**: La pregunta del tablero C8, cuando esté aprobado.
- **Acceptance**: Cerrar el workspace o la app con comentarios sin enviar pregunta y dice cuántos son.
- **Verify**: `cargo test --test revision`
- **Notes**: La pregunta está en `closing::dialog` y también sale al actualizar y al borrar los datos.

## T8 — Documentar, comparar con el diseño y probar con Claude Code

- [ ] Done
- **Owner**: —
- **Component**: — · **Implements**: all (documentation)
- **Files**: `docs/revision-cambios.md`, `docs/pantalla-trabajo.md`, `README.md`, `CHANGELOG.md`, `docs/hoja-de-ruta.md`, `tests/capturas/taller.rs`, `tests/claude_real.rs`
- **Do**: La página, el registro de cambios, las capturas y la prueba de SC1 con Claude Code real, que se corre a mano.
- **Acceptance**: La documentación coincide con la app, y las capturas con sus tableros.
- **Verify**: `cargo test --test capturas -- --ignored revision`
- **Notes**: Hechas las capturas (`tests/capturas/revision.rs`) y escrita la prueba de SC1, sin correr. Documentación escrita. Falta correr la prueba con Claude Code real (`tests/claude_real.rs`, `three_comments_in_two_repos_change_the_three_places`).
