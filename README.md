<div align="center">

<img src="packaging/repodeck.png" width="128" alt="Logo de RepoDeck">

# RepoDeck

App de escritorio para trabajar con Claude Code, Codex o Antigravity sobre varios repositorios a la vez.

**Español** · [English](README.en.md)

</div>

> **En beta.** Esta página describe `main`. La versión publicada, 0.1.0, todavía no trae todo y solo abre Claude Code.
> Lo que le falta, como Codex y Antigravity, está en «Sin publicar» de [CHANGELOG.md](CHANGELOG.md).

## Qué es

Cuando un producto está repartido en varios repos, trabajar con un agente obliga a saltar entre carpetas y
terminales. Cuesta ver qué cambió en cada repo, cuál agente te espera y mantener la misma configuración en todos.
RepoDeck junta eso en una ventana. Está pensada para quienes desarrollan software con IA.

Un **workspace** es una carpeta con la lista de sus repos (`workspace.repos`) y la configuración compartida para
Claude (`CLAUDE.md`, `.claude/`). Cada repo se clona adentro y conserva su propio historial; el workspace los ignora
en git. Más en [El workspace](docs/workspace.md).

Cada agente es su programa sin modificar, en una terminal y con tu cuenta.

## Qué hace hoy

**Workspaces y repos**

- Abre un workspace existente o crea uno desde la plantilla de `template/`.
- Muestra tus workspaces en tarjetas, con las líneas sin commit de cada uno, y se deja a tu gusto: nombre, idioma,
  carpeta y seis temas de color. Más en [Bienvenida, inicio y Ajustes](docs/inicio.md).
- Muestra la rama, los commits por subir o traer y los cambios locales de cada repo. En la
  [vista de un repo](docs/repo.md) ves qué código cambió, haces pull y retomas conversaciones.
- Se conecta a tu GitHub con `gh`: eliges tus repos de una lista y los clona. También los agrega por url. Más en
  [Conexión con GitHub](docs/conexion-github.md).
- Publica el [workspace en GitHub](docs/workspace-en-github.md), privado o público, si quieres.
- Clona los repos que falten y los actualiza solo en fast-forward.

**Agentes**

- Tiene varios workspaces abiertos, cada uno con sus agentes, en la raíz o dentro de un repo, y dice cuál te
  espera. Más en [Pantalla de trabajo](docs/pantalla-trabajo.md).
- Abre Claude Code, Codex o Antigravity y te recomienda cuál usar. Más en [Codex y Antigravity](docs/codex-antigravity.md).
- Pasa un trabajo a otro agente, por ejemplo cuando uno llega a su límite, y antes te muestra lo que va a recibir. Más
  en [Seguir con otro agente](docs/codex-antigravity.md#seguir-con-otro-agente).
- Avisa con una notificación del sistema cuando un agente te espera o termina y estás en otra app. Más en
  [Avisos](docs/avisos.md).

**Configuración, reglas y verificaciones**

- Configura lo que Claude recibe en cada workspace (firma, permisos, instrucciones, skills, subagentes, scripts y
  SDD) y muestra sus specs. Más en [Configurar un workspace](docs/configurar.md).
- Hace cumplir las reglas del equipo en los commits y las subidas que se hacen desde la app. Más en
  [Reglas de commits](docs/reglas-commits.md).
- Corre las pruebas u otros comandos de cada repo cuando un agente termina, después de que los aceptas. Más en
  [Verificaciones de cada repo](docs/verificaciones-agente.md).

**Revisión y uso diario**

- Junta los cambios sin commit de todos los repos para comentarlos por línea y enviarlos a un agente. Más en
  [Cambios sin commit](docs/revision-cambios.md).
- Con un atajo, lleva a un agente, repo o workspace y hace acciones comunes. Más en
  [Paleta de comandos](docs/paleta.md) y en la [lista de atajos](docs/pantalla-trabajo.md#atajos).
- Se usa en español o en inglés. Más en [Idiomas](docs/desarrollo.md#idiomas).
- Avisa cuando hay una versión nueva y se actualiza con un botón.

## Empezar

Funciona en **macOS 11 o posterior** y en **Linux x86_64 (Ubuntu 22.04 o posterior)**.

1. Instala Git, GitHub CLI y al menos un agente. Necesitas además una cuenta de GitHub.
2. Baja el archivo de tu sistema desde [Releases](https://github.com/Lucke514/repodeck/releases) e instálalo.
3. Abre RepoDeck, conecta tu GitHub y crea o abre un workspace.

Requisitos, pasos por sistema y problemas frecuentes: [Instalación](docs/instalacion.md).

## Documentación

| Página | Qué trae |
|---|---|
| [Instalación](docs/instalacion.md) | Requisitos, pasos, actualizar y desinstalar |
| [El workspace](docs/workspace.md) | Sus archivos y qué ajustes llegan a cada repo |
| [Bienvenida, inicio y Ajustes](docs/inicio.md) | La primera vez, las tarjetas, los temas y tus datos |
| [Pantalla de trabajo](docs/pantalla-trabajo.md) | Agentes, conversación, barra lateral y atajos |
| [Codex y Antigravity](docs/codex-antigravity.md) | Elegir, retomar, cambiar y actualizar agentes |
| [Vista de un repo](docs/repo.md) | Rama, cambios, pull y conversaciones |
| [Cambios sin commit](docs/revision-cambios.md) | Revisar y comentar lo de todos los repos |
| [Configurar un workspace](docs/configurar.md) | Lo que recibe Claude y las specs |
| [Reglas de commits](docs/reglas-commits.md) | Firma, formato, máximo de archivos y ramas protegidas |
| [Verificaciones de cada repo](docs/verificaciones-agente.md) | Comandos que corren cuando un agente termina |
| [Avisos](docs/avisos.md) | Notificaciones del sistema y bandeja |
| [Paleta de comandos](docs/paleta.md) | Llegar a algo con el teclado |
| [Conexión con GitHub](docs/conexion-github.md) | La sesión de `gh` y qué se guarda |
| [Workspace en GitHub](docs/workspace-en-github.md) | Publicar el workspace |
| [Versiones y actualización](docs/actualizaciones.md) | Cómo se publica, firma e instala cada versión |
| [Desarrollo](docs/desarrollo.md) | Compilar, probar y agregar un idioma |
| [Arquitectura](docs/arquitectura.md) | Cómo está ordenado el código |
| [Hoja de ruta](docs/hoja-de-ruta.md) | Lo que está planeado |

## Limitaciones conocidas

- Los emojis a color se ven como un recuadro.
- No funciona en Windows.

## Colaborar

Lee [CONTRIBUTING.md](CONTRIBUTING.md) y [Desarrollo](docs/desarrollo.md). Para avisar de una vulnerabilidad, sigue
[SECURITY.md](SECURITY.md). Lo que viene está en la [hoja de ruta](docs/hoja-de-ruta.md).

Los cambios de interfaz parten en el diseño, en [Claude Design](https://claude.ai/artifact/WWzdnNx1HER2LceGdQJnFm), y
después pasan al código. El enlace pide acceso.

## Licencia

[GPL-3.0](LICENSE). Puedes usar, estudiar y modificar RepoDeck. Si distribuyes una versión, modificada
o no, debes entregar también su código fuente bajo esta misma licencia.
