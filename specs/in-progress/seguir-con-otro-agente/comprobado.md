# Lo comprobado: Seguir con otro agente

Qué informa cada programa al llegar a su límite. Se corrió el 2026-12-29 con servicios simulados que
responden 429, sin gastar cupo de ninguna cuenta.

| Programa | Qué informa | Qué no se ha visto |
|---|---|---|
| Claude Code 2.1.358 | El hook `StopFailure`, con `"error": "rate_limit"` y el texto en `last_assistant_message`; y `state=error` por OSC 7501, con el mismo texto en `msg`: «API Error: Request rejected (429) · …» | Con una cuenta de claude.ai, qué estado informa mientras espera el cupo |
| Codex 0.180.0 | `state=error` por OSC 7501, sin mensaje. En la pantalla queda «You’ve hit your usage limit. … try again at 9:18 PM.», con apóstrofo tipográfico | Si vuelve a `idle` por sí solo o al escribir |
| Antigravity | No se corrió. Su documentación dice que la línea de estado trae `quota`, con lo que queda y cuándo vuelve, y `agent_state: error` | Todo: hasta verlo, un corte suyo dice «Se cortó» y se sigue desde «Reiniciar» |

## Con un límite real

Pendiente. Cuando una cuenta llegue a su límite en el uso diario, anotar aquí qué informó el programa
y su versión, sin datos de la cuenta. No se gasta cupo a propósito.
