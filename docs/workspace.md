# El workspace

**Español** · [English](en/workspace.md)

> Estado: activa
> Última actualización: 2026-12-31

## Sus archivos

```
mi-workspace/
  workspace.repos   una línea "<carpeta> <url>" por repo
  repos.sh          clone, pull y status, también sin la app
  CLAUDE.md         instrucciones compartidas para Claude
  .claude/          ajustes compartidos de Claude Code, en settings.json
  .repodeck/        reglas de commits (rules.json) y verificaciones (checks.json), si las usas
  specs/            especificaciones por estado: backlog, in-progress y archive
  api/  web/ ...    los repos, ignorados por el .gitignore
```

Los botones de clonar y de pull ejecutan `repos.sh` (o `workspace.sh`, si el workspace ya tiene
uno) en una terminal, que queda en la lista de agentes. Abre solo workspaces en los que confíes: ese script corre en tu máquina.

Al abrir un workspace que ya existe no cambia ningún archivo. Ningún repo puede usar la carpeta `specs`.

Un workspace nuevo parte como repo de Git. Más detalles en [Conexión con GitHub](conexion-github.md) y
[Workspace en GitHub](workspace-en-github.md).

## Qué llega a cada repo

Claude Code lee los ajustes solo de la carpeta donde parte la sesión, así que un repo no ve los del
workspace. Cuando abres Claude en un repo desde RepoDeck, la app le pasa estos, si el repo no los define (a
[Codex y Antigravity](codex-antigravity.md#lo-que-no-reciben) no les llegan):

- la atribución de commits, de PR y del enlace a la sesión, cada una por separado;
- el modelo y el idioma en que responde Claude.

Por ejemplo, para quitar la firma de los commits en todos los repos, en `.claude/settings.json`:

```json
{
  "attribution": { "commit": "" }
}
```

Lo que pongas en `.claude/settings.local.json` vale solo para ti y manda sobre lo compartido. Un cambio
rige en las sesiones que abras después. Si abres `claude` en otra terminal, el repo no los recibe.

Un repo que solo tiene `AGENTS.md` lo conserva: la app le pide a Claude que lea los dos archivos, salvo
que ya hayas elegido otra cosa en tu configuración personal.
