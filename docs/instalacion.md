# Instalación

**Español** · [English](en/installation.md)

> Estado: activa
> Última actualización: 2026-12-31

Estos pasos son para la app publicada. Para compilarla desde el código, mira [Desarrollo](desarrollo.md).

## Requisitos

| Qué | Detalle |
|---|---|
| Sistema | macOS 11 o posterior, o Linux x86_64 con Ubuntu 22.04 o posterior. Windows no está soportado |
| [Git](https://git-scm.com/downloads) | Comando `git`. Solo si activas [reglas de commits](reglas-commits.md#git-254) tiene que ser 2.54 o más nuevo |
| [GitHub CLI](https://cli.github.com) | Comando `gh` |
| Cuenta de GitHub | En github.com |
| Al menos un agente | Uno de los tres de abajo |

| Agente | Comando | Versión mínima |
|---|---|---|
| [Claude Code](https://code.claude.com) | `claude` | 2.1.295 para [ver su estado](pantalla-trabajo.md#lo-que-conviene-saber) |
| [Codex](https://learn.chatgpt.com/docs/codex/cli) | `codex` | 0.180.0 |
| [Antigravity](https://antigravity.google/docs/install/) | `agy` | 1.6.4 |

> **La versión 0.1.0 necesita Claude Code en particular.** Codex y Antigravity todavía no se han publicado.

## Comprobar que están en el PATH

RepoDeck busca los programas en el PATH de tu shell. Abre una terminal nueva y corre:

```bash
git --version
gh --version
claude --version   # o codex --version, o agy --version
```

Basta con que responda uno de los agentes.

## Qué archivo bajar

En [Releases](https://github.com/Lucke514/repodeck/releases):

| Sistema | Archivo |
|---|---|
| macOS (Apple Silicon e Intel) | `repodeck-<versión>-macos.dmg` |
| Linux x86_64 | `repodeck-<versión>-linux-x86_64.tar.gz` |

## macOS

1. Abre el `.dmg` y arrastra RepoDeck a Aplicaciones.
2. Abre RepoDeck. La primera vez, macOS avisa que no pudo comprobar la app, porque no lleva la firma pagada de Apple.
3. Ve a **Ajustes del Sistema > Privacidad y seguridad** y pulsa **Abrir igualmente**.

## Linux

En la carpeta donde bajaste el `.tar.gz`:

```bash
tar -xzf repodeck-*-linux-x86_64.tar.gz
cd repodeck-*-linux-x86_64
install -Dm755 repodeck ~/.local/bin/repodeck
install -Dm644 repodeck.png ~/.local/share/icons/hicolor/512x512/apps/repodeck.png
install -Dm644 repodeck.desktop ~/.local/share/applications/repodeck.desktop
sed -i "s|^Exec=.*|Exec=$HOME/.local/bin/repodeck|" ~/.local/share/applications/repodeck.desktop
```

## Primer arranque

RepoDeck revisa que estén Git, GitHub CLI, al menos un agente y tu sesión de GitHub. Sin eso no se puede empezar.
Conecta tu GitHub, escribe tu nombre, elige la carpeta para tus workspaces y pulsa **Empezar**. Tu nombre y tu foto
quedan solo en tu computador.

Qué más se elige ahí está en [Bienvenida, inicio y Ajustes](inicio.md#la-primera-vez).

## Actualizar

Cuando sale otra versión, RepoDeck muestra un botón para actualizarse. Si tienes sesiones abiertas, no las corta. Cómo
se publica y se firma cada una está en [Versiones y actualización](actualizaciones.md).

Los agentes se actualizan aparte: [Actualizar un agente](codex-antigravity.md#actualizar-un-agente).

## Desinstalar

Si también quieres borrar tus datos, pulsa antes **Borrar mis datos de este computador**, en Ajustes. Qué borra y dónde
quedan está en [Tus datos](inicio.md#tus-datos).

- **macOS:** borra RepoDeck de Aplicaciones.
- **Linux:** borra los tres archivos que instalaste.

```bash
rm ~/.local/bin/repodeck
rm ~/.local/share/icons/hicolor/512x512/apps/repodeck.png
rm ~/.local/share/applications/repodeck.desktop
```

## Problemas frecuentes

- **Dice que un programa no está instalado.** Comprueba que responda en una [terminal nueva](#comprobar-que-están-en-el-path)
  y pulsa **Volver a revisar**.
- **En macOS dice que falta Git, pero `/usr/bin/git` existe.** El Git de Apple no sirve hasta que instalas sus
  herramientas de línea de comandos.
- **Pide mover RepoDeck a Aplicaciones.** La abriste desde el `.dmg` o desde donde macOS la aísla. Muévela y vuelve a
  abrirla.
- **No puede escribir en la carpeta al actualizar.** Baja la versión nueva y reemplázala a mano.
- **macOS vuelve a pedir permisos de carpetas** después de actualizar. Puede pasar porque el paquete no lleva la firma
  pagada de Apple.
- **Un repo de tu organización no aparece, o Git no clona tus repos privados.** Mira
  [Conexión con GitHub](conexion-github.md#lo-que-conviene-saber).
- **Pide actualizar Git.** Pasa con reglas de commits: [Git 2.54](reglas-commits.md#git-254).
