# RepoDeck

App de escritorio en Rust (egui) para trabajar con Claude Code sobre varios repos a la vez. Es para
desarrolladores y profesionales del desarrollo de software que usan IA.

## Diseño

El diseño de la interfaz está en Claude Design: <https://claude.ai/artifact/WWzdnNx1HER2LceGdQJnFm>

- **App hoy**: las pantallas y los estados de la app tal como están en el código.
- **Base visual**: colores, tipografía, controles y medidas, más los componentes que comparten las
  pantallas (barra lateral y pestañas).
- **Propuestas**: ideas que no están en la app. No implementes ninguna sin que te la pidan.

Un cambio visual o de UX parte ahí y después pasa al código:

1. Cambia el diseño y muéstralo para que lo aprueben.
2. Con el diseño aprobado, lleva el cambio a `src/app.rs` o `src/terminal/view.rs`.
3. Si el código termina distinto, deja «App hoy» igual a lo que quedó en la app.

Si no puedes abrir el diseño, dilo antes de tocar la interfaz.
