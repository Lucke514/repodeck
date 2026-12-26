# Workspace multirepo

Esta carpeta agrupa varios repositorios para trabajar con Claude Code sobre todos a la vez.
La lista está en `workspace.repos`: una línea `<carpeta> <url>` por repo.

- Cada carpeta listada es un repo independiente, con su historial, sus ramas y sus PR. Este
  repo solo versiona la configuración compartida y las specs, y los ignora.
- Un cambio que cruza varios repos es una rama y un PR por repo.
- Antes de escribir código en un repo, lee su propio `CLAUDE.md`: en ese repo manda sobre este.
- Para operar git en un repo usa `git -C <carpeta>`.
- `sh repos.sh clone` clona los que falten, `sh repos.sh pull` los actualiza (solo
  fast-forward) y `sh repos.sh status` resume su estado.
- Las specs del workspace van en `specs/`, según su estado. Si hay una skill de SDD activada, ella
  dice qué va en cada carpeta y cuándo moverla.

## Scripts

Los scripts del workspace están en `.claude/scripts/`. Se corren desde esta carpeta:

- Python: `python3 .claude/scripts/<nombre>.py`.
- SH: `sh .claude/scripts/<nombre>.sh`.
- Rust: un solo archivo, sin dependencias. Compílalo fuera del workspace, por ejemplo con
  `rustc -o /tmp/<nombre> .claude/scripts/<nombre>.rs`.

El primer comentario de cada uno dice qué hace.

## Repos

<!-- Qué es cada repo, su stack y cómo se relaciona con los demás. -->
