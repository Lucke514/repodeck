# Avisos

> Estado: activa
> Última actualización: 2026-12-30

## Qué hace

Cuando estás en otra app, RepoDeck te avisa con una notificación del sistema si un agente te espera o termina. En
la app, una bandeja muestra quién te espera sin sacarte de lo que estás mirando.

## Notificaciones del sistema

Llegan solo con RepoDeck en segundo plano, es decir, cuando ninguna de sus ventanas tiene el teclado.

- **Te espera:** pide permiso, te hizo una pregunta o pide que inicies sesión. Avisa si sigue así 2 segundos.
- **Terminó o se cortó.** Si el agente cambió repos con [verificaciones](verificaciones-agente.md), llega un solo
  aviso, cuando acaban, con el resultado: «Terminó, verificado» o, por ejemplo, «Falla Pruebas». Si se cortó por
  [su límite](codex-antigravity.md#cómo-se-reconoce-el-límite), lo dice.

No hay aviso si cierras o reinicias tú el agente, ni por las terminales y los scripts. Tampoco si el agente no
informa su estado, como con un [Claude Code anterior](pantalla-trabajo.md#lo-que-conviene-saber).

Cada aviso dice el título del agente, qué pasó, el repo y el workspace. No incluye respuestas, comandos ni código.
El título puede ser el comienzo de tu pedido, y según tu sistema se ve con la pantalla bloqueada.

Hay un aviso por agente: el nuevo reemplaza al anterior. Se retira cuando ves a ese agente, cuando deja de servir
o al cerrar RepoDeck.

### Al pulsarlo

RepoDeck pasa al frente y muestra al agente, aunque sea de otro workspace. Si el agente ya se cerró, deja lo que
estabas viendo. Con una ventana o pregunta abierta, como Ajustes o Nuevo agente, va al agente cuando la cierras. La
paleta de comandos se cierra sola.

## La bandeja

Si alguien te espera, **Todos los agentes** abre una bandeja con los de todos los workspaces, primero el que lleva
más tiempo. Cada uno dice qué espera, hace cuánto y dónde está, y **Ir** te lleva a él.

**Ver todos los agentes** abre la [pantalla completa](pantalla-trabajo.md#varios-a-la-vista). Esc o un clic fuera
cierran la bandeja. Si nadie espera, el botón lleva directo a esa pantalla.

## Elegir qué se avisa

En [Ajustes](inicio.md#ajustes), **Avisos del sistema** los apaga todos o deja elegir **Cuando me esperan** y
**Cuando terminan** (incluye los que se cortan). Los dos parten activados y lo que elijas vale al guardar.

Apagarlos no cambia la bandeja ni los números de las pestañas.

macOS pide el permiso al abrir el primer agente. Si no los permites, Ajustes lo dice y explica cómo activarlos.

## Lo que conviene saber

- **En macOS, con `cargo run` no hay avisos.** Solo funcionan con la app empaquetada.
- **En Linux hace falta un servicio de notificaciones.** Si no hay, Ajustes lo dice.
- **Algunos escritorios de Linux muestran el aviso y no dicen cuál se pulsó.** Ahí el clic no lleva al agente, y
  Ajustes no lo advierte.
- **En Linux con Wayland, el escritorio puede no traer la ventana al frente** al pulsar un aviso.
