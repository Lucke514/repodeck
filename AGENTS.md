# RepoDeck

App de escritorio en Rust (egui) para trabajar con Claude Code sobre varios repos a la vez. Es para
desarrolladores y profesionales del desarrollo de software que usan IA.

Cómo se colabora en el proyecto: [CONTRIBUTING.md](CONTRIBUTING.md).

## Comprobar un cambio

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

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

Para comparar, esto guarda en `target/capturas/` una imagen de cada pantalla, con el nombre de su
tablero:

```bash
cargo test --test capturas -- --ignored
```

Si no puedes abrir el diseño, dilo antes de tocar la interfaz.

## Commits

- **Tamaño**: máximo 20 archivos modificados por commit. Si el cambio toca más, divídelo en commits
  que se entiendan por separado.
- **Autoría**: sin coautoría de IA. Ningún commit lleva `Co-Authored-By` por haberse hecho con IA,
  aunque tu herramienta lo agregue por defecto.
- **Mensaje**: `tipo: descripción breve`, según Conventional Commits. Los tipos son `feat`, `fix`,
  `docs`, `refactor`, `test` y `chore`. Por ejemplo, `feat: agrega el tema Dárcula`.
