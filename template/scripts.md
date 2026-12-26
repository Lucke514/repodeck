## Scripts

Los scripts del workspace están en `.claude/scripts/`. Se corren desde esta carpeta:

- Python: `python3 .claude/scripts/<nombre>.py`.
- SH: `sh .claude/scripts/<nombre>.sh`.
- Rust: un solo archivo, sin dependencias. Compílalo fuera del workspace, por ejemplo con
  `rustc -o /tmp/<nombre> .claude/scripts/<nombre>.rs`.

El primer comentario de cada uno dice qué hace.
