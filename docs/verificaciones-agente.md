# Verificaciones de cada repo

> Historial de la spec: [specs/in-progress/verificaciones-agente](../specs/in-progress/verificaciones-agente/)
> Estado: activa
> Última actualización: 2026-12-28

## Qué hace

Cada repo dice con qué comandos se comprueba su trabajo, como `npm test`. Cuando un agente termina y cambió el
repo, RepoDeck los corre y su fila dice si pasaron.

**Ojo: al aceptar los comandos, corren solos en tu computador, con tus permisos. También corren código que escribió
el agente.** Por ejemplo, `npm test` ejecuta las pruebas que el agente acaba de escribir, sin pedirte permiso.
Acepta solo en workspaces en los que confíes.

## Activar

1. En la barra lateral, entra a **Configurar** y abre **Verificaciones**.
2. En la tarjeta de un repo, pulsa **Agregar verificación**.
3. Escribe un nombre y un comando. Cada repo puede tener varias, y las flechas cambian su orden.
4. Pulsa **Guardar**.

Lo que escribes ahí queda aceptado en tu computador. Para que le llegue a tu equipo, sube el workspace con su
[archivo de verificaciones](#el-archivo-de-verificaciones).

Para que corran solas necesitas
[Claude Code 2.1.295 o posterior](pantalla-trabajo.md#lo-que-conviene-saber). Con uno anterior, RepoDeck no sabe
cuándo termina el agente: usa **Verificar ahora** después de cerrar su sesión.

## El archivo de verificaciones

Las verificaciones se guardan en `.repodeck/checks.json`, en la raíz del workspace. Admite comentarios y comas al
final. Este ejemplo sirve si el `package.json` de cada repo tiene esos scripts:

```jsonc
{
  "repos": {
    "api": [
      { "name": "Pruebas", "command": "npm test" },
      { "name": "Lint", "command": "npm run lint" }
    ],
    "web": [
      { "name": "Pruebas", "command": "npm test" },
      { "name": "Compilación", "command": "npm run build" }
    ]
  }
}
```

- `repos` usa el nombre de la carpeta de cada repo.
- Cada verificación lleva `name` y `command`, los dos con texto.
- En un mismo repo no se repiten los nombres.
- El orden de la lista es el orden en que corren.
- Lo declarado para un repo que no está en el workspace se conserva.

Cada comando corre con `/bin/sh` en la carpeta de su repo, con el entorno que carga tu shell, como en una terminal
de RepoDeck. No recibe lo que escribas: si pide algo, termina solo o por tiempo. Lleva `NO_COLOR=1`.

Si el archivo está mal escrito, **Verificaciones** muestra **No pudimos leer las verificaciones**, con la línea del
error, y la barra lateral lo avisa. No corre ninguna nueva ni se guarda encima.

## Aceptar los comandos

Un comando no corre en un computador hasta que alguien lo acepta ahí, también la primera vez. Así, abrir un
workspace que clonaste no ejecuta nada.

Cuando falta aceptar, la barra lateral muestra **Comandos por aceptar**. Pulsa **Revisar**. Ves cada comando y por
qué se pregunta: llegó con el workspace, cambió o se quitó fuera de Configurar, o cambió de lugar. Se ven también
los espacios de los extremos y lo que no se dibuja, y junto a cada letra de otra escritura que parece latina va su
código. La lista se recorre con las flechas, AvPág, Inicio y Fin. Si cambia mientras la miras, avisa y **Aceptar**
espera un momento.

- **Aceptar estos comandos**: desde ahí corren solos.
- **No aceptar**: no corre nada de los repos que se preguntaban y el archivo queda igual.

Se vuelve a pedir si un comando cambia, se agrega, se quita o cambia de lugar, también si se quitan todos los de un
repo o se borra el archivo. Cambiar solo el nombre no pide nada. Lo que quitas en Configurar no se pregunta.
Si guardas en Configurar un repo que todavía tiene un comando que llegó por fuera y no aceptaste, ese repo sigue
sin aceptar.

## Cuándo corren

RepoDeck compara el contenido de cada repo con verificaciones al empezar y al terminar el turno de un agente.
Cuentan los commits nuevos, los cambios sin commit y los archivos nuevos que Git no ignora. Si cambió, corren sus
verificaciones. Lo que tú cambies mientras el agente trabaja también cuenta.

- Si falla una, las demás del repo corren igual.
- Si dos agentes cambiaron el mismo repo, se verifica una vez y los dos ven el resultado.
- Si el contenido es igual al de la última verificación, no corren de nuevo y vale ese resultado.
- Si el agente vuelve a trabajar, por lo general se detienen las de los repos que cambió, y corren cuando termina.
  Una detenida no cuenta como fallo, y lo que habías pedido con **Verificar ahora** también se corre.
- Si el contenido cambió durante la verificación mientras trabajaba un agente en el repo o en todo el workspace,
  el resultado no vale y se verifica de nuevo cuando termine.
- Si solo trabajaban otros, el resultado vale y se muestra. RepoDeck no puede saber quién hizo un cambio: cuando
  termine bien un turno que coincidió con la verificación y en el que el repo cambió, se verifica otra vez, salvo
  que haya quedado como estaba al partir. Cada turno pide a lo más una.
- Un turno cortado no pide nada ni quita el resultado.

No corren solas:

- si el agente solo respondió y no cambió nada;
- si el agente se cortó o se cerró antes de terminar;
- si los cambios los hiciste tú, hasta que un agente termine otro turno;
- en terminales y scripts;
- en un repo sin aceptar, sin clonar o fuera del workspace.

**Verificar ahora** corre las de los repos que cambió ese agente, aunque nada haya cambiado desde la última vez.

## Lo que dice la fila

El estado aparece en la fila del agente y en **Todos los agentes**, cuando el agente no está trabajando ni esperando
una respuesta.

| La fila dice | Qué significa |
|---|---|
| Verificando | Corren o esperan su turno |
| Verificado | Pasaron todas. Si el agente se cortó, su ícono sigue siendo el de error |
| Falla Pruebas | Falló esa verificación. Si fallan varias, se nombra una |
| Comandos sin aceptar | Cambió un repo cuyos comandos faltan por aceptar |
| (nada) | No cambió repos con verificaciones o no hay un resultado que valga |

Bajo el encabezado del agente, **Ver resultados** abre la lista por repo. En cada verificación ves el comando, el
código con que terminó, cuánto tardó y lo que escribió, también mientras corre. **Copiar salida** la copia. Si la
salida es muy larga, se muestra el final y se avisa.

Un comando que no existe cuenta como fallo. Si aparece **Al verificar cambiaron archivos del repo**, el resultado
vale. Ese aviso también sale si fuiste tú quien cambió algo mientras corría.

## Enviar un fallo al agente

En los resultados, pulsa **Enviar al agente**. Junto al botón se dice cuántos fallos van. Recibe, en un solo
mensaje, todos los fallos vigentes: repo, nombre, comando, cómo terminó y el final de la salida. El nombre, el
comando y la salida van delimitados como datos; del nombre van hasta 100 caracteres y del comando, 500. Entre todos
se envían como máximo 200 líneas o 16 KB de salida. Con eso parte a trabajar. Si su sesión estaba cerrada, retoma la conversación. En el mensaje, cada `@`
que no sigue a una letra o un número lleva `\` delante, para que el agente no adjunte archivos.

RepoDeck nunca lo envía solo. El botón se apaga, y dice por qué, cuando:

- el agente trabaja o espera una respuesta;
- quedan verificaciones corriendo;
- RepoDeck todavía está revisando qué cambió en algún turno;
- el repo cambió después del resultado: hay que verificar de nuevo;
- ya se le envió y todavía no lo recibe;
- hay algo escrito en su terminal, porque enviar lo borraría. El texto gris de ejemplo no cuenta. Si RepoDeck no
  reconoce la línea donde se escribe, tampoco envía;
- el agente no informa su estado;
- su conversación ya no se puede retomar.

## Límites

- **10 minutos por comando.** Después se detiene y cuenta como fallo.
- **Dos repos a la vez**, entre todos los workspaces. Los comandos de un mismo repo corren uno tras otro.
- **Los resultados no se guardan.** Se pierden al cerrar RepoDeck o el workspace, y ahí se detiene lo que corría.
- **Procesos separados.** Al detener o terminar, se corta el grupo del comando, también si RepoDeck muere sin
  cerrar. Un proceso que se separa de su grupo puede quedar corriendo.
- **Filtros de Git.** Para saber si un repo cambió, RepoDeck no toca el repo, pero los filtros como Git LFS sí
  corren y pueden escribir lo suyo.
- **Sin reglas de commits.** Los comandos no llevan las [reglas de commits](reglas-commits.md) de RepoDeck, porque
  muchas pruebas crean repos.
- **Un fallo no bloquea la subida.** Solo se avisa.
- **Cambios tuyos entre turnos.** No corren nada. RepoDeck los ve cuando un agente empieza otro turno: ahí el
  resultado anterior deja de valer. Con **Verificar ahora** se comprueban.
- **Al empezar un turno**, RepoDeck mira los repos en una fracción de segundo. Lo que el agente alcance a cambiar
  antes de esa mirada no cuenta como cambio.
- **Otros worktrees.** Un worktree del mismo repo que esté dentro de él no cuenta, porque los comandos corren en la
  carpeta principal: lo que un agente cambie ahí no se verifica.
- **Carpetas temporales.** Para saber si un repo cambió, los archivos nuevos que Git no ignora se copian a una
  carpeta temporal, que se borra al terminar. Si RepoDeck muere a mitad, queda ahí: conviene ignorar los archivos
  grandes.
- **Lo aceptado no está protegido.** Se guarda en `accepted-checks.json`, en
  [los datos de la app](inicio.md#tus-datos). Cualquier programa con tus permisos puede cambiarlo, también un
  agente.

## Cómo funciona por dentro

Está en [Arquitectura](arquitectura.md#las-verificaciones).
