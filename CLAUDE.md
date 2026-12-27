@AGENTS.md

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

## Spec-driven

Con la skill spec-driven, el slug de la función va en el nombre de la rama y no como prefijo del
mensaje: usa `feat: …`, no `<slug>: …`.
