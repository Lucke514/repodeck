# Configurar un workspace y sus specs

> Estado: activa
> Última actualización: 2026-12-28

## Qué hace

**Configurar**, en la barra lateral, cambia lo que Claude recibe en un workspace sin editar los archivos a mano.
**Specs** muestra las especificaciones del workspace por estado. Las reglas y las verificaciones valen con cualquier
agente; lo demás que se configura es para Claude Code. Mira
[lo que no reciben Codex y Antigravity](codex-antigravity.md#lo-que-no-reciben).

## Configurar

| Sección | Qué se hace |
|---|---|
| Reglas | [Reglas de commits](reglas-commits.md) del workspace, y la firma en commits, pull requests y enlace a la sesión |
| Verificaciones | Los comandos que comprueban cada repo. Ver [Verificaciones de cada repo](verificaciones-agente.md) |
| Modelo y permisos | Modelo, idioma de las respuestas, modo al empezar y reglas de permisos, para el equipo o solo para ti |
| Instrucciones | El `CLAUDE.md` del workspace |
| Skills | Cargarlas desde una carpeta, un repo de Git o tus skills personales; revisarlas, apagarlas y quitarlas |
| Subagentes | Crearlos, cargarlos, editarlos y quitarlos, con las herramientas que pueden usar |
| Scripts | Guardar y correr tareas en `.py`, `.sh` o `.rs`. Antes de correr uno nuevo o cambiado pide revisarlo |
| SDD | Activar el desarrollo guiado por specs, con la skill `spec-driven` que trae RepoDeck u otra cargada |
| Sugerencias | Pedir a Claude cambios al `CLAUDE.md` y a los ajustes, y revisarlos antes de aplicarlos |

Las skills, los subagentes y los scripts también se pueden crear conversando con Claude: a un lado está el chat, con
sus preguntas en botones, y al otro el borrador. Nada llega al workspace hasta que lo guardas. Si Claude cambia algo
que ya existe, antes de guardar ves qué se agrega y qué se quita. En **Sugerencias**, cada cambio dice para qué sirve
y eliges cuáles incluir. Esas conversaciones gastan de tu plan, o se cobran a tu clave de API
si tu terminal define `ANTHROPIC_API_KEY`.

Si cierras con cambios sin guardar, RepoDeck pregunta antes. Lo que cambias rige en las
sesiones que abras después; las reglas de commits, desde el siguiente commit.

## Specs

Muestra las specs en Backlog, En proceso y Archivadas, y abre su `spec.md`, plan y tareas. Desde una puedes abrirla en
tu editor o **Seguir con Claude**. RepoDeck solo las lee: las mueve la skill que dirige SDD.
