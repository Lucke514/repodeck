# Hoja de ruta

> Estado: plan
> Última actualización: 2026-12-30

Esto es un plan, no una lista de lo que la app hace hoy. Puede cambiar. Lo que ya funciona está en el
[README](../README.md#qué-hace-hoy) y en [CHANGELOG.md](../CHANGELOG.md).

## Etapas

| Etapa | Objetivo | Estado |
|---|---|---|
| 0 | La versión 0.1.0 publicada | Lista |
| 1 | Base: normas del repo, código neutral al agente y diseño al día | Lista |
| 2 | Reglas del equipo garantizadas | En curso |
| 3 | Codex y Antigravity, con recomendación de cuál usar | En curso |
| 4 | Interfaz: aspecto, paleta, revisión y avisos | En curso |

## Etapa 0: publicar la 0.1.0

- Dejar lista la firma de las versiones y publicar la primera.

## Etapa 1: base

- Normas del repo: versión fija de Rust, avisos de compilación, guías para colaborar, registro de
  cambios, plantillas y política de seguridad.
- Código neutral al agente: separar lo común de lo que es propio de Claude Code. En esta etapa la app se
  comportaba igual y ofrecía solo Claude Code.
- Diseño al día: componentes y propuestas con el aspecto actual, y capturas para compararlo con la app.

## Etapa 2: reglas garantizadas

Las reglas del equipo van en un archivo compartido del workspace.

- Programado, todavía sin publicar: las [reglas de commits](reglas-commits.md), con el aviso y la opción de
  deshacer cuando un commit de la sesión no cumple.
- Programado, todavía sin publicar: las [verificaciones de cada repo](verificaciones-agente.md), por ejemplo sus
  pruebas, cuando un agente termina.
- Las reglas valen para lo que se abre desde RepoDeck.

## Etapa 3: Codex y Antigravity

Va en dos entregas.

- Programado, todavía sin publicar: [Codex y Antigravity](codex-antigravity.md) junto a Claude Code, con su
  estado en Ajustes y la recomendación de cuál usar.
- Programado, todavía sin publicar: [actualizar los agentes](codex-antigravity.md#actualizar-un-agente) desde
  RepoDeck. Falta probarlo en un Mac.
- Falta probar los tres agentes reales desde RepoDeck.
- Programado, todavía sin publicar: [seguir un trabajo con otro agente](codex-antigravity.md#seguir-con-otro-agente),
  por ejemplo cuando uno llega a su límite. Falta ver un límite con una cuenta real.

## Etapa 4: interfaz

Cada cambio se dibuja y se aprueba antes de programarlo.

- Aspecto: espacios, tipografía, estados vacíos e iconos.
- Programada, todavía sin publicar: la [paleta de comandos](paleta.md), para ir a un agente, repo o workspace y
  hacer acciones comunes.
- Programada, todavía sin publicar: la [revisión de los cambios sin commit](revision-cambios.md) de todos los
  repos, con comentarios al agente.
- Programado, todavía sin publicar: los [avisos](avisos.md), con notificaciones del sistema y una bandeja con los
  agentes que te esperan. Falta probarlos en un Mac.

## Para después

Ideas sin etapa ni compromiso:

- Una copia de trabajo (worktree) por agente.
- Retomar al abrir los agentes que estaban abiertos.
- Una misma tarea en varios repos, con sus pull requests enlazados.
- Que otro agente revise el cambio antes que tú.
- Uso y cupo por agente y por workspace.
- Asignar agentes desde las specs y ver su avance.
- Un servidor MCP para que un agente abra agentes en otros repos.
- Soporte para Windows.
