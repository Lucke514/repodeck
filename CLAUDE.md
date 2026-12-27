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
2. Con el diseño aprobado, lleva el cambio a `src/features/`, `src/ui/` o
   `src/ui/terminal/view.rs`, según `docs/arquitectura.md`.
3. Si el código termina distinto, deja «App hoy» igual a lo que quedó en la app.

Si no puedes abrir el diseño, dilo antes de tocar la interfaz.

## Agentes

Opus decide y revisa; el resto lo hacen modelos más livianos. Están en `.claude/agents/`:

| Agente | Modelo | Para qué |
| --- | --- | --- |
| `Explore` | Haiku | Buscar en varios archivos |
| `verificador` | Haiku | Correr formato, Clippy y pruebas, y mirar las GitHub Actions |
| `programador` | Sonnet | Implementar una tarea ya decidida, con sus pruebas |
| `disenador` | Sonnet | Dibujar y poner al día Claude Design |
| `documentador` | Sonnet | Documentación y textos de la app |
| `revisor` | Opus | Revisar un cambio antes de abrir su PR |

- La sesión principal planifica, reparte, revisa lo que vuelve y hace los commits.
- Lo que tome un par de comandos se hace directo: encargarlo cuesta más.
- Dos agentes a la vez, solo si no tocan los mismos archivos y no compilan los dos.
- `general-purpose` y `Plan` heredan el modelo de la sesión: si usas uno, pásale `model: sonnet`.

## Commits

- **Tamaño**: máximo 20 archivos modificados por commit. Si el cambio toca más, divídelo en commits
  que se entiendan por separado.
- **Autoría**: sin coautoría de IA. Ningún commit lleva `Co-Authored-By` por haberse hecho con IA,
  aunque tu herramienta lo agregue por defecto.
- **Mensaje**: `tipo: descripción breve`, según Conventional Commits. Los tipos son `feat`, `fix`,
  `docs`, `refactor`, `test` y `chore`. Por ejemplo, `feat: agrega el tema Dárcula`.

Con la skill spec-driven, el slug de la función va en el nombre de la rama y no como prefijo del
mensaje: usa `feat: …`, no `<slug>: …`.
