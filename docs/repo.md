# Vista de un repo

> Estado: activa
> Última actualización: 2026-12-26

## Qué hace

Muestra en qué rama está un repo y qué cambió sin commit, trae cambios y deja retomar las conversaciones tenidas en
él. Se abre pulsando el repo en la barra lateral. RepoDeck no hace push desde aquí.

## Cómo se usa

- El encabezado dice la rama y los commits por subir o por traer, según la última consulta a GitHub.
- **Nuevo agente aquí** y **Terminal** parten en la carpeta del repo.
- **Cambios sin commit** lista los archivos, incluidos los nuevos, con sus líneas. Al elegir uno se ve qué cambió, y
  **Abrir en el editor** lo abre con el programa que usas. De una imagen o un binario se dice el tamaño. Un cambio
  muy largo no se muestra.
- Si hay agentes en el repo, salen arriba con un botón **Ir**.
- El ícono del reloj abre **Conversaciones anteriores**, con buscador y **Retomar**.

## Traer cambios

- **Pull** consulta GitHub y avanza tu rama. Si tu rama y la de GitHub tienen commits distintos, te ofrece unirlas.
- La flecha al lado de **Pull** abre las ramas, para traer otra. Antes de traerla dice cuántos commits son y si
  tocará o chocará con lo que tienes sin commit.
- Si el pull toca algo que tienes sin commit, RepoDeck lo guarda en `git stash` y lo vuelve a poner encima.
- Con un agente trabajando en el repo, o en todo el workspace, pide confirmar.
- Usa tu `git`, así que corren tus hooks y tus credenciales.

## Cuando algo queda a medias

| Qué pasó | Qué ofrece |
|---|---|
| La unión chocó en algunos archivos | **Resolver con Claude** o **Deshacer el pull** |
| Ya no queda nada por resolver | **Terminar el merge** o **Deshacer el pull** |
| Un hook rechazó el commit | El mensaje, **Resolver con Claude** o **Deshacer el pull** |
| Tus cambios sin commit chocaron con lo que llegó | Siguen en `git stash`; **Entendido** y, si hay conflictos, **Resolver con Claude** |

**Deshacer el pull** solo aparece si el merge lo partió RepoDeck, y pide confirmar antes de actuar. Con un merge a medias que partiste tú o un rebase,
no trae nada hasta que termine. **Resolver con Claude** abre un agente con el pedido escrito, sin enviarlo.

## El Pull de la barra lateral

El de **Repos**, en la barra lateral, es otro: corre `repos.sh` sobre todos los repos y solo avanza en
fast-forward.
