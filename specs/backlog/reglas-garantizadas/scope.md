<!-- Row Status enum: pending | in-progress | done | deferred | abandoned -->

# Scope: Reglas garantizadas

> Last updated: 2026-12-28

Que el trabajo de cualquier agente cumpla las reglas del equipo sin depender de que el agente quiera seguirlas. El reparto en dos entregas viene del plan que se aprobó el 2026-12-27.

| Slug | Responsibility | Depends-on | Rank | Status |
|---|---|---|---|---|
| reglas-commits | Hacer cumplir las reglas del equipo en los commits y en lo que se sube | — | 1 | done |
| verificaciones-agente | Correr las verificaciones de cada repo, como sus pruebas, antes de dar un agente por listo | reglas-commits | 2 | in-progress |
