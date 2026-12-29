# Paleta de comandos

> Estado: activa
> Última actualización: 2026-12-29

## Qué hace

Con un atajo y unas letras llegas a un agente, un repo o un workspace de los que tienes abiertos, o haces una
acción común.

## Cómo se usa

Ábrela con **⌘K** en macOS o **Ctrl+Shift+K** en Linux, desde la pantalla de trabajo o el inicio. No tiene botón.
No se abre en la bienvenida ni con otra ventana o pregunta encima, como Ajustes o una confirmación.

Muévete con ↑ y ↓ (o Tab) y abre con Enter o con un clic. Esc, el mismo atajo o un clic fuera la cierran, y el
teclado vuelve a donde estaba.

### Sin escribir nada

- **Te esperan:** los agentes que te esperan en todos los workspaces, primero el que lleva más tiempo.
- **Lo último:** hasta cinco agentes y repos que viste desde que abriste RepoDeck y que no te esperan. Cierra con
  **Nuevo agente**, si estás en un workspace.

Si no hay nada de eso, muestra las acciones generales.

### Al escribir

Los resultados van en **Agentes**, **Repos**, **Workspaces** y **Acciones**. Cada palabra tiene que estar en el
nombre, el repo o el workspace de la fila. No importan las mayúsculas ni las tildes (la ñ sí), pero no se perdonan
errores de escritura. Las terminales y los scripts no aparecen.

### Qué puedes hacer

Cada fila hace lo mismo que su botón en la app, en su workspace. Las que tienen atajo lo muestran.

- **En un repo:** Nuevo agente, Abrir una terminal y Pull. Pull muestra la vista del repo y pide confirmar en los
  mismos casos que [ahí](repo.md). Un repo sin clonar no tiene estas acciones.
- **En el workspace a la vista:** Nuevo agente, Abrir una terminal, Configurar, Specs, [Cambios](revision-cambios.md) y
  Agregar repo.
- **Siempre:** Ajustes y, con algún workspace abierto, Todos los agentes.

En el inicio no hay un workspace a la vista, así que sus acciones no aparecen. Nada de lo que cierra, detiene,
borra o deshace está en la paleta.

Si en Configurar hay cambios sin guardar y lo elegido sale de esa pantalla, RepoDeck pregunta antes, como siempre.
