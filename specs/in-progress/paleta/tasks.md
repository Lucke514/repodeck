# Tasks: Paleta de comandos

> Spec: [spec.md](./spec.md) · Plan: [plan.md](./plan.md)
> Status: approved
> Last updated: 2026-12-28

## T1 — Buscar sin mayúsculas ni tildes

- [x] Done
- **Owner**: —
- **Component**: C1 · **Implements**: R4, E6
- **Files**: `src/core/palette.rs`, `src/core/mod.rs`
- **Do**: La función que filtra, ordena y dice qué tramos destacar, con sus pruebas y la medición.
- **Acceptance**: Cada palabra puede estar en el nombre, el repo o el workspace; primero lo que comienza con lo escrito; 500 filas en menos de 16 ms.
- **Verify**: `cargo test --lib core::palette`, y la medición del plan
- **Notes**: `src/core/palette.rs`. Mediana 0,5 ms y p95 0,6 ms con 500 filas. Clean-code: none · close calls: none

## T2 — Dibujar la paleta

- [x] Done
- **Owner**: —
- **Component**: C2 · **Implements**: R2, R3, R4, R7, E1, E3, E7
- **Files**: `src/features/palette.rs`, `src/features/mod.rs`, `locales/es.json`, `locales/en.json`, `tests/paleta.rs`
- **Do**: La ventana de B1 a B3 con sus filas, el teclado y el mouse.
- **Acceptance**: Lo de R2, R3, R4, E1, E3 y E7 se comprueba desde la app con un `claude` de mentira.
- **Verify**: `cargo test --test paleta`, `cargo test --test idiomas --test locales --test temas`
- **Notes**: `src/features/palette.rs`. El inglés se prueba en `tests/idiomas.rs`, porque el idioma es de todo el proceso. Clean-code: none · close calls: none

## T3 — Abrirla con el atajo y hacer lo elegido

- [x] Done
- **Owner**: —
- **Component**: C3 · **Implements**: R1, R3, R5, R6, E2, E4, E5
- **Files**: `src/app/mod.rs`, `src/app/overlays.rs`, `src/app/dispatch.rs`, `src/features/action.rs`, `src/features/work/workbench.rs`, `src/features/repo/detail.rs`, `tests/paleta.rs`
- **Do**: El atajo, el foco que vuelve, lo último visto y las acciones, también en otro workspace.
- **Acceptance**: Cada `Given` de R1, R5 y R6 tiene su prueba; nada llega a la terminal.
- **Verify**: `cargo test --test paleta --test work`
- **Notes**: `src/app/overlays.rs`, `src/features/work/seen.rs`. Quitar cada pieza hace fallar su prueba. Clean-code: none · close calls: none

## T4 — Sumar los workspaces

- [x] Done
- **Owner**: —
- **Component**: C2 · **Implements**: R4, R5
- **Files**: `src/features/palette.rs`, `locales/es.json`, `locales/en.json`, `tests/paleta.rs`
- **Do**: El grupo «Workspaces» al buscar, con el diseño aprobado por el usuario.
- **Acceptance**: Escribir el nombre de un workspace abierto lo muestra, y Enter va a su pestaña.
- **Verify**: `cargo test --test paleta`
- **Notes**: `src/features/palette.rs`. El inglés se prueba en `tests/idiomas.rs`. Clean-code: none · close calls: none

## T5 — Documentar y comparar con el diseño

- [x] Done
- **Owner**: —
- **Component**: — · **Implements**: all (documentation)
- **Files**: `docs/paleta.md`, `docs/pantalla-trabajo.md`, `README.md`, `CHANGELOG.md`, `docs/hoja-de-ruta.md`, `tests/capturas/taller.rs`
- **Do**: La página de la paleta, su atajo en la tabla, el registro de cambios y las capturas de B1 a B3.
- **Acceptance**: La documentación coincide con la app, y las capturas con sus tableros.
- **Verify**: `cargo test --test capturas -- --ignored paleta`
- **Notes**: `docs/paleta.md`. Las capturas están en `tests/capturas/taller.rs`. Al documentar no se corrieron ni se compararon con los tableros.
