# RepoDeck

Entorno gráfico, escrito en Rust, para trabajar con Claude Code, Codex o Antigravity sobre varios repositorios a la
vez.

Un **workspace** es una carpeta con la lista de sus repos (`workspace.repos`) y la configuración
compartida para Claude (`CLAUDE.md`, `.claude/`). Cada repo se clona adentro y conserva su propio
historial; el workspace los ignora en git.

> En desarrollo. Esta es la primera beta. Lo que está planeado: [hoja de ruta](docs/hoja-de-ruta.md).

## Qué hace hoy

- Abre un workspace existente o crea uno desde la plantilla de `template/`.
- Muestra tus workspaces en tarjetas, con las líneas sin commit de cada uno, y se deja a tu gusto: nombre, idioma,
  carpeta y seis temas de color. Más en [Bienvenida, inicio y Ajustes](docs/inicio.md).
- Muestra la rama, los commits por subir o traer y los cambios locales de cada repo. En la
  [vista de un repo](docs/repo.md) ves qué código cambió, haces pull y retomas conversaciones.
- Configura lo que Claude recibe en cada workspace (firma, permisos, instrucciones, skills, subagentes, scripts y
  SDD) y muestra sus specs. Más en [Configurar un workspace](docs/configurar.md).
- Hace cumplir las reglas del equipo en los commits y las subidas que se hacen desde la app. Más en
  [Reglas de commits](docs/reglas-commits.md).
- Corre las pruebas u otros comandos de cada repo cuando un agente termina, después de que los aceptas. Más en
  [Verificaciones de cada repo](docs/verificaciones-agente.md).
- Avisa con una notificación del sistema cuando un agente te espera o termina y estás en otra app. Más en
  [Avisos](docs/avisos.md).
- Se conecta a tu GitHub con `gh`: eliges tus repos de una lista y los clona. También los agrega por url.
- Publica el workspace en GitHub, privado o público, si quieres.
- Clona los repos que falten y los actualiza solo en fast-forward.
- Tiene varios workspaces abiertos, cada uno con sus agentes, en la raíz o dentro de un repo, y dice cuál te
  espera. Más en [Pantalla de trabajo](docs/pantalla-trabajo.md).
- Abre Claude Code, Codex o Antigravity y te recomienda cuál usar. Más en [Codex y Antigravity](docs/codex-antigravity.md).
- Pasa un trabajo a otro agente, por ejemplo cuando uno llega a su límite, y antes te muestra lo que va a recibir. Más
  en [Seguir con otro agente](docs/codex-antigravity.md#seguir-con-otro-agente).
- Junta los cambios sin commit de todos los repos para comentarlos por línea y enviarlos a un agente. Más en
  [Cambios sin commit](docs/revision-cambios.md).
- Con un atajo, lleva a un agente, repo o workspace y hace acciones comunes. Más en
  [Paleta de comandos](docs/paleta.md).
- Se usa en español o en inglés.
- Avisa cuando hay una versión nueva y se actualiza con un botón.

## Instalar

Baja el archivo de tu sistema desde [Releases](https://github.com/Lucke514/repodeck/releases). Necesitas `git`,
[GitHub CLI](https://cli.github.com) (`gh`) y al menos un agente en el PATH de tu shell:
[Claude Code](https://code.claude.com) (`claude`), [Codex](https://learn.chatgpt.com/docs/codex/cli) (`codex`) o
[Antigravity](https://antigravity.google/docs/install/) (`agy`). Además, una cuenta de GitHub. Solo si activas [reglas de commits](docs/reglas-commits.md#git-254), Git tiene
que ser 2.54 o más nuevo.

La primera vez, RepoDeck revisa que estén Git, GitHub CLI, al menos un agente y tu sesión de GitHub. Sin eso no se puede empezar.
Tu nombre y tu foto quedan solo en tu computador.

**macOS 11 o posterior.** Abre el `.dmg` y arrastra RepoDeck a Aplicaciones. La primera vez, macOS avisa que no pudo
comprobar la app, porque no lleva la firma pagada de Apple: ve a **Ajustes del Sistema > Privacidad y seguridad** y pulsa
**Abrir igualmente**.

**Linux x86_64, Ubuntu 22.04 o posterior.** En la carpeta donde bajaste el `.tar.gz`:

```bash
tar -xzf repodeck-*-linux-x86_64.tar.gz
cd repodeck-*-linux-x86_64
install -Dm755 repodeck ~/.local/bin/repodeck
install -Dm644 repodeck.png ~/.local/share/icons/hicolor/512x512/apps/repodeck.png
install -Dm644 repodeck.desktop ~/.local/share/applications/repodeck.desktop
sed -i "s|^Exec=.*|Exec=$HOME/.local/bin/repodeck|" ~/.local/share/applications/repodeck.desktop
```

Cuando salga otra versión, RepoDeck muestra un botón para actualizarse. Si tienes sesiones abiertas, no las corta.
Cómo se publica y se firma cada una está en [docs/actualizaciones.md](docs/actualizaciones.md).

## Desarrollo

Para compilarla necesitas también [rustup](https://rustup.rs), que instala solo la versión de
`rust-toolchain.toml`. Antes de colaborar, lee [CONTRIBUTING.md](CONTRIBUTING.md).

```bash
sh dev.sh [workspace]           # levanta la app y la recarga al guardar
cargo run --release             # versión optimizada
cargo test
cargo clippy --workspace --all-targets
cargo test --test claude_real -- --ignored --skip three_comments   # con Claude Code instalado; no usa tu cuenta
cargo test --test claude_real three_comments -- --ignored --nocapture   # con tu sesión de Claude Code; gasta de tu plan
cargo test --test github gh_real -- --ignored   # con tu sesión de gh; solo lee tu cuenta
```

La recarga reinicia la app: corta las sesiones que tenga abiertas.

Cómo está ordenado el código y dónde va cada cosa: [docs/arquitectura.md](docs/arquitectura.md).

## Diseño

Las pantallas de la app están en [Claude Design](https://claude.ai/artifact/WWzdnNx1HER2LceGdQJnFm).
Los cambios de interfaz parten ahí y después pasan al código. El enlace pide acceso.

## El workspace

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

Un workspace nuevo parte como repo de Git. Más detalles en [Conexión con GitHub](docs/conexion-github.md) y
[Workspace en GitHub](docs/workspace-en-github.md).

### Qué llega a cada repo

Claude Code lee los ajustes solo de la carpeta donde parte la sesión, así que un repo no ve los del
workspace. Cuando abres Claude en un repo desde RepoDeck, la app le pasa estos, si el repo no los define (a
[Codex y Antigravity](docs/codex-antigravity.md#lo-que-no-reciben) no les llegan):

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

## Atajos

| macOS | Linux | |
|---|---|---|
| ⌘K | Ctrl+Shift+K | Paleta de comandos |
| ⌘T | Ctrl+Shift+T | Nuevo agente |
| ⌘W | Ctrl+Shift+W | Cerrar el agente a la vista |
| ⌘1–9 | Ctrl+Shift+1–9 | Ir a un agente |
| Ctrl+Tab | Ctrl+Tab | Workspace siguiente |
| Shift+Enter | Shift+Enter | Salto de línea en Claude |
| Shift + arrastrar | Shift + arrastrar | Seleccionar texto si el programa usa el mouse |

## Idiomas

La app parte en el idioma del sistema, o en inglés si no lo trae. Se cambia en la bienvenida, en Ajustes, arriba a
la derecha en el inicio o al pie de la barra lateral. La elección queda en tu computador.

Cada idioma es un archivo de `locales/`. Para agregar uno:

1. Copia `locales/es.json` con el código del idioma, por ejemplo `locales/pt.json`.
2. Traduce los textos, incluido `language.name`, que es el nombre que muestra el selector. Deja igual
   las claves y lo que va entre `%{` y `}`.
3. Corre `cargo test`: avisa si falta, sobra o quedó vacío algún texto.

Al compilar, el idioma aparece en el selector. Siguen solo en español `repos.sh`, con lo que escribe al
clonar y hacer pull, y los demás archivos de un workspace nuevo.

## Limitaciones conocidas

- Los emojis a color se ven como un recuadro.
- No funciona en Windows.

## Licencia

[GPL-3.0](LICENSE). Puedes usar, estudiar y modificar RepoDeck. Si distribuyes una versión, modificada
o no, debes entregar también su código fuente bajo esta misma licencia.
