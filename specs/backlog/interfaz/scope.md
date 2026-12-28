<!-- Row Status enum: pending | in-progress | done | deferred | abandoned -->

# Scope: Interfaz

> Last updated: 2026-12-28

La etapa 4 de la [hoja de ruta](../../../docs/hoja-de-ruta.md), repartida según las tres propuestas dibujadas en Claude Design, página «Propuestas»: A (avisos), B (paleta) y C (revisión). El reparto y el orden esperan la aprobación de Lucas. El punto «Aspecto» de esa etapa no tiene tableros y queda fuera.

| Slug | Responsibility | Depends-on | Rank | Status |
|---|---|---|---|---|
| paleta | Ir a un agente o repo y hacer acciones comunes escribiendo | — | 1 | pending |
| avisos | Avisar fuera de la app y mostrar quién espera sin salir de la pantalla | — | 2 | pending |
| revision-cambios | Revisar los cambios sin commit de todos los repos y comentarlos a un agente | — | 3 | pending |

## Qué se puede programar en paralelo

Comparado el 2026-12-28 con los archivos que cambia `feat/verificaciones-agente` y los que nombra el plan de `codex-antigravity`. Es una propuesta: cada plan la confirma. «Ya» supone la spec, el plan y las pantallas aprobados.

| Parte | Cuándo | Por qué |
|---|---|---|
| Paleta: la búsqueda y su ventana | Ya | Son archivos nuevos. La ventana entra por `src/app/overlays.rs`, que ninguna de las dos ramas cambia |
| Avisos: la bandeja | Ya | Vive en `src/features/work/tabs.rs`, que ninguna de las dos cambia |
| Avisos: comprobar los avisos en macOS y Linux | Ya | Es una prueba aparte, sin tocar la app |
| Revisión: leer los cambios de todos los repos y armar el mensaje | Ya | Son archivos nuevos, sobre `src/core/review.rs`, que ninguna de las dos cambia |
| Paleta: el atajo y las acciones | Ya, sobre `feat/verificaciones-agente` | Tocan `workbench.rs` y `dispatch.rs`, que esa rama cambia. `codex-antigravity` también toca `workbench.rs`: conviene un cambio pequeño |
| Avisos: cuándo se envía cada uno | Ya, sobre `feat/verificaciones-agente` | Depende de saber si un agente terminó verificado |
| Revisión: la pantalla, la fila «Cambios» y el envío | Ya, sobre `feat/verificaciones-agente` | Tocan `sidebar.rs` y `desk.rs`, que esa rama cambia (`codex-antigravity` también toca `desk.rs`), y el envío usa la protección de lo escrito en la terminal |
| Avisos: la sección de Ajustes | Después de Codex y Antigravity | Los dos cambian `src/features/settings.rs` |
| Revisión: enviar a Codex y Antigravity | Después de Codex y Antigravity | Hace falta saber cómo recibe un mensaje cada programa |

Las tres agregan textos a `locales/`, igual que las otras dos ramas. Esos choques son de líneas nuevas y se resuelven al integrar.
