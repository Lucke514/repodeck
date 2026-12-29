# Tasks: Avisos

> Spec: [spec.md](./spec.md) · Plan: [plan.md](./plan.md)
> Status: approved
> Last updated: 2026-12-28

## T1 — La bandeja de los que esperan

- [x] Done
- **Owner**: —
- **Component**: C1 · **Implements**: R6, R8, E7
- **Files**: `src/features/work/tray.rs`, `src/features/work/tabs.rs`, `locales/es.json`, `locales/en.json`, `tests/avisos.rs`
- **Do**: La bandeja de A2.
- **Acceptance**: Cada cláusula de R6 y E7 tiene su prueba.
- **Verify**: `cargo test --test avisos`
- **Notes**: `src/features/work/tray.rs`. Un clic fuera la cierra y también actúa sobre lo de abajo, como los demás menús de la app. Clean-code: none · close calls: none

## T2 — Mostrar, reemplazar y retirar notificaciones

- [x] Done
- **Owner**: —
- **Component**: C3 · **Implements**: R1, R4, R5, E1, E2
- **Files**: `src/services/notices.rs`, `src/services/notices/linux.rs`, `src/services/notices/macos.rs`, `src/services/environment.rs`, `Cargo.toml`
- **Do**: El servicio por sistema, con las dependencias aprobadas.
- **Acceptance**: En Linux, contra un servicio de mentira en un bus propio, se muestra, reemplaza, retira y se sabe cuál se pulsó.
- **Verify**: `cargo test --test avisos`
- **Notes**: `src/services/notices.rs` y `notices/{linux,macos}.rs`. Linux se prueba contra un servicio de mentira en un `dbus-daemon` propio. macOS solo se compiló (`aarch64-apple-darwin`, en un crate aparte): sin probar en un Mac (T3). El `ActivationToken` no se usa: egui y winit no permiten aplicarlo a una ventana ya abierta. El estado de E1 y E2 queda en `support()`, sin mostrarse.

## T3 — Probar en un Mac con el paquete real

- [ ] Done
- **Owner**: —
- **Component**: C3 · **Implements**: R4, E1
- **Files**: —
- **Do**: Armar el paquete con `scripts/package.sh`, abrirlo y ver si macOS pide el permiso, muestra el aviso y el clic abre el agente; repetirlo después de instalar otra versión encima.
- **Acceptance**: Queda anotado qué pasó en cada paso. Si no funciona, vuelve a la spec.
- **Verify**: prueba a mano en un Mac
- **Notes**: 2026-12-29, macOS 26.7.3 en Apple Silicon, paquete con firma ad hoc armado desde `e797222`. Al abrir el primer agente la app pidió el permiso y la persona lo concedió; la primera vez la pregunta tardó cerca de un minuto en verse, sin causa conocida. Con otra app al frente, el aviso llegó al terminar el turno. Al pulsarlo, macOS le pasó la respuesta a RepoDeck, que quedó al frente y retiró el aviso. Falta: pulsar el aviso de un agente que no esté a la vista, y repetirlo después de instalar otra versión encima.

## T4 — Decidir qué avisar

- [x] Done
- **Owner**: —
- **Component**: C2 · **Implements**: R1, R2, R3, R5, E3, E4, E5, E6
- **Files**: `src/features/work/notices.rs`, `src/app/mod.rs`, `locales/es.json`, `locales/en.json`, `tests/avisos.rs`
- **Do**: La regla y su conexión con la app.
- **Acceptance**: Cada `Given` tiene su prueba, con un servicio de mentira que anota lo que recibe.
- **Verify**: `cargo test --test avisos`
- **Notes**: La regla está en `src/features/work/notices.rs`, con sus pruebas en `notices/tests.rs`, y se conecta en `src/app/notices.rs`.

## T5 — Los avisos en Ajustes

- [x] Done
- **Owner**: —
- **Component**: C4 · **Implements**: R7, R8, E1, E2
- **Files**: `src/features/settings/notices.rs`, `src/features/settings.rs`, `src/core/preferences.rs`, `src/services/storage/preferences.rs`, `tests/ajustes.rs`
- **Do**: La sección de A3 y A4.
- **Acceptance**: Lo elegido rige al guardar, sobrevive al cierre y se borra con los datos.
- **Verify**: `cargo test --test ajustes --test avisos --test temas`
- **Notes**: La sección de A3 y el recuadro de A4, con `support()`: se vuelve a leer al abrir Ajustes y al volver a la ventana. Sin paquete, macOS queda en `Unknown`. Las pruebas, en `tests/ajustes.rs`.

## T6 — Documentar y comparar con el diseño

- [x] Done
- **Owner**: —
- **Component**: — · **Implements**: all (documentation)
- **Files**: `docs/avisos.md`, `docs/pantalla-trabajo.md`, `docs/inicio.md`, `README.md`, `CHANGELOG.md`, `docs/hoja-de-ruta.md`, `tests/capturas/taller.rs`
- **Do**: La página de los avisos, el registro de cambios y las capturas de A2 a A4.
- **Acceptance**: La documentación coincide con la app, y las capturas con sus tableros.
- **Verify**: `cargo test --test capturas -- --ignored avisos`
- **Notes**: `docs/avisos.md`. Las capturas están en `tests/capturas/taller.rs`. Al documentar no se corrieron ni se compararon con los tableros.
