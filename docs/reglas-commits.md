# Reglas de commits

> Historial de la spec: [specs/archive/reglas-commits](../specs/archive/reglas-commits/)
> Estado: activa
> Última actualización: 2026-12-28

## Qué hace

El equipo escribe una vez cómo deben ser sus commits y RepoDeck lo revisa en cada commit y cada subida hechos en
lo que abres desde la app: agentes, terminales y scripts. Las reglas son del workspace, así que rigen igual para
quien lo abra en RepoDeck.

Sirve para que un commit que no cumple no llegue a `main` sin que nadie lo note. No reemplaza las reglas de
GitHub: revisa [los límites](#límites).

## Activar

1. En la barra lateral, entra a **Configurar** y abre **Reglas**.
2. Lee la **Propuesta para empezar**.
3. Pulsa **Activar reglas**. Se guarda de inmediato.

La propuesta es:

- quitar la firma de los agentes;
- mensajes con la forma `tipo: descripción`, con los tipos `feat`, `fix`, `docs`, `refactor`, `test` y `chore`;
- 20 archivos como máximo por commit;
- la rama principal de cada repo protegida.

Al activarla, también se quita la firma de Claude Code en los ajustes compartidos (`.claude/settings.json`).
Si ya tenías escrita una firma propia para los commits, se conserva y la propuesta no incluye quitarla.

Después cambia lo que quieras y pulsa **Guardar**. Las reglas rigen desde el siguiente commit, también en las
terminales y los agentes que ya tenías abiertos. Para que le lleguen a tu equipo, sube el workspace con su
[archivo de reglas](#el-archivo-de-reglas).

Para apagarlas, desmarca todo (en la firma, elige otra opción que no sea **Quitarla**), quita las excepciones y
guarda.

## Las reglas

### Firma de los agentes

El control **Firma de los agentes en los commits** tiene tres opciones: **Quitarla**, **La de Claude Code** y
**Escribir la mía**. La regla solo está activa con **Quitarla**. Vale para Claude Code, Codex y Antigravity.

Con la regla, el commit no se rechaza: se crea sin estas líneas.

- El `Co-Authored-By` de uno de esos agentes.
- La línea «Generated with …» de uno de ellos.
- El enlace a una sesión de Claude Code.

El `Co-Authored-By` de una persona se conserva. Si al quitar la firma no queda mensaje, el commit se rechaza.

En la misma sección siguen los ajustes de **Pull requests** y **Enlace a la sesión** de Claude Code. No son
reglas: nada se revisa en los pull requests. Sin reglas activas, los tres ajustes aparecen bajo **Atribución**.

### Formato del mensaje

**Mensajes con la forma `tipo: descripción`**. La primera línea parte con uno de tus tipos, con ámbito y `!`
opcionales: `fix: corrige el total`, `fix(api): corrige el total` o `feat(api)!: cambia la respuesta`.

No se revisa el formato en:

- un commit que une dos ramas (merge);
- el mensaje que escribe `git revert`;
- un `fixup!`, `squash!` o `amend!`: el commit se crea, pero la subida se detiene mientras siga ahí.

### Máximo de archivos

**Máximo de archivos por commit**. Un archivo movido o renombrado cuenta como uno. No se aplica a un merge ni al
primer commit de un repo.

Con `git commit --amend`, al hacer el commit solo se cuentan los archivos que agregas. La subida cuenta todos.

### Ramas protegidas

No se hacen commits en ellas, no se sube a ellas y no se borran en el remoto. Puedes marcar:

- **La principal de cada repo**: la que dice el remoto y, si no se sabe, `main` o `master`;
- **La principal de este workspace**: la del repo del workspace. Parte apagada, porque ahí se suben
  [los cambios del workspace](workspace-en-github.md);
- **Otra rama**: por su nombre exacto. Vale para los repos, no para el repo del workspace.

El primer commit de un repo se permite en cualquier rama, y también subir una rama protegida que el remoto aún no
tiene. Solo cuenta como primero el de un repo sin ningún commit. El de una rama huérfana (`git switch --orphan`) en un
repo con historia sí se revisa, también con el máximo de archivos.

En el repo del workspace se aplican la firma, el formato y el máximo. Su rama principal solo se protege si la
marcas.

## Excepciones por repo

Un repo puede tener su propio valor en cualquier regla. En **Excepciones por repo**, pulsa **Cambiar excepciones**
y elige el repo. En cada regla puedes usar **Cambiar en …**, **Apagar en …** o **Usar el del workspace**. Después,
**Guardar**.

Por ejemplo, con un máximo de 20 y una excepción de 50 en `api`, un commit de 30 archivos pasa en `api` y se
rechaza en `web`.

Un worktree o un submódulo usa las reglas de su repo.

## El archivo de reglas

Las reglas se guardan en `.repodeck/rules.json`, en la raíz del workspace. Puedes editarlo a mano, pero el cambio
[hay que aceptarlo](#cambios-hechos-fuera-de-configurar). Admite comentarios y comas al final.

```jsonc
{
  // Lo que acordó el equipo.
  "signature": "remove",
  "types": ["feat", "fix", "docs", "refactor", "test", "chore"],
  "maxFiles": 20,
  "protectedBranches": { "main": true, "workspace": false, "others": ["release"] },
  "repos": {
    "api": { "maxFiles": 50 },
    "web": { "types": null, "protectedBranches": { "main": true } }
  }
}
```

| Clave | Qué significa |
|---|---|
| `signature` | `"remove"` quita la firma de los agentes. Es el único valor |
| `types` | Los tipos que acepta un mensaje. Al menos uno, sin espacios ni `(`, `)`, `!` o `:` |
| `maxFiles` | Máximo de archivos por commit. Un número mayor que cero |
| `protectedBranches.main` | Protege la rama principal de cada repo |
| `protectedBranches.workspace` | Protege la rama principal del repo del workspace. No va dentro de `repos` |
| `protectedBranches.others` | Otras ramas de los repos, por su nombre |
| `repos` | Excepciones, por el nombre de la carpeta de cada repo. Usa las mismas claves |

Una regla que no está, está apagada. Dentro de `repos`:

- **ausente**: el repo hereda lo del workspace;
- **`null`**: la regla se apaga en ese repo;
- **con un valor**: reemplaza al del workspace. `protectedBranches` se reemplaza entero: en el ejemplo, `web` no
  protege `release`.

Una clave desconocida o un valor inválido cuenta como [archivo mal escrito](#archivo-mal-escrito).

## Cuando se rechaza un commit

El commit no se crea y la salida de Git dice por qué. El agente la recibe como la de cualquier comando, y tú la
ves en la terminal. Sale en el idioma elegido en RepoDeck.

```text
RepoDeck no creó el commit: el mensaje no tiene la forma tipo: descripción.

Tu mensaje:  cambios varios
Tipos:       feat, fix, docs, refactor, test, chore
Ejemplo:     feat: agrega el total a los pedidos
```

Con demasiados archivos:

```text
RepoDeck no creó el commit: lleva 30 archivos y el máximo es 20.
Divídelo en commits más pequeños.
```

En una rama protegida:

```text
RepoDeck no creó el commit: la rama main está protegida.
Pasa el trabajo a otra rama con git switch -c <nombre> y haz el commit ahí.
```

Las reglas se revisan antes que los hooks propios del repo.

## Subidas

Al hacer `git push` se revisan las ramas de destino y, en las ramas y etiquetas que subes, los commits que todavía no
están en ningún remoto que tu copia conozca. Así se detiene también lo que entró con `--no-verify`, `cherry-pick`,
`rebase` o `revert`. Si algo no cumple, no se sube nada. Las notas de Git (`git notes`) no se revisan.

```text
RepoDeck no subió nada: no se cumplen las reglas.

  1a2b3c4 cambios varios: el mensaje no tiene la forma tipo: descripción
Tipos: feat, fix, docs, refactor, test, chore
Corrige esos commits y vuelve a subir.
```

Se nombran hasta 10 commits y se cuenta el resto. Para una rama protegida, el mensaje pide subir a otra rama y
abrir un pull request.

## Cambios hechos fuera de Configurar

Si el archivo cambia o se borra fuera de **Reglas** (lo edita un agente o llega con un pull), siguen rigiendo las
anteriores. La barra lateral muestra **Las reglas cambiaron**, con **Revisar**.

En **Las reglas cambiaron fuera de Configurar** ves qué cambió. Elige:

- **Aceptar el cambio**: rigen las nuevas;
- **Rechazar**: el archivo vuelve a las últimas que aceptaste.

Cambiar solo comentarios, espacios u orden no pide nada. La primera vez que abres un workspace en un computador,
sus reglas rigen de inmediato, salvo que el archivo esté [mal escrito](#archivo-mal-escrito). Cada computador guarda
lo que aceptó en los datos de la app.

### Archivo mal escrito

**Reglas** muestra **No pudimos leer las reglas**, con la línea del error, y no guarda nada encima. Un archivo que no
es UTF-8 también cuenta como mal escrito. Siguen las últimas que aceptaste.

Si nunca aceptaste ninguna, no se pueden hacer commits ni subidas hasta corregirlo. Si además ya estaba mal escrito la
primera vez que abriste el workspace, después de corregirlo hay que aceptarlo en **Configurar** → **Reglas**, y hasta
entonces siguen bloqueados. Ahí no hay **Rechazar**, porque no hay nada anterior.

## Commits que no cumplen

Cuando un agente termina, RepoDeck revisa los commits creados en este computador desde que lo abriste, en los
repos del workspace. No cuenta los que llegaron con un pull.

Si alguno no cumple, su fila dice cuántos hay. Pulsa la fila, o **Ver commits** en **Todos los agentes**. Ahí ves
cada commit, qué regla falla y si se puede deshacer. Si otro agente trabajaba a la vez en ese repo, también lo
dice.

La fila abre esa lista solo la primera vez, o cuando aparece otro commit que no cumple. Después lleva directo al
agente, y la lista sigue en **Ver commits**.

Con un agente que [no informa su estado](codex-antigravity.md#qué-ves-de-cada-uno), la revisión espera a que la
sesión termine.

### Deshacerlos

El botón **Deshacer N commits** pide confirmar y parte en **Cancelar**. Los commits salen del historial y sus
cambios quedan listos para un commit nuevo.

Solo se ofrece para los últimos de una rama abierta. No se ofrece si el commit:

- ya se subió, o no se sabe si se subió;
- tiene encima otro que se queda;
- une dos ramas;
- no tiene un commit anterior (el primero del repo o de una rama huérfana);
- está en más de una rama;
- está en una rama que no está abierta (cámbiate a ella).

Tampoco se deshace nada en un repo si la rama cambió desde que se mostró, si hay un merge, rebase, cherry-pick o
revert sin terminar, si hay conflictos sin resolver o si un agente está trabajando ahí.

## Git 2.54

Con reglas activas necesitas Git 2.54 o más nuevo. Los anteriores ignoran estos controles sin avisar. Sin reglas
no cambia nada.

Con un Git anterior, o si no se puede leer su versión, no se abren agentes, terminales ni scripts en ese workspace.
El aviso (**Actualiza Git para abrir un agente**, por ejemplo) muestra tu versión y la que hace falta.

El aviso también sale al activar, guardar o aceptar las primeras reglas, aunque ya tengas agentes o terminales
abiertos. Con ese Git, ahí no se revisan.

Para actualizar:

1. Pulsa **Abrir una terminal**. Ahí las reglas no rigen.
2. En macOS, corre `brew install git`. En Linux depende de tu distribución.
3. Comprueba con `git --version` y pide de nuevo lo que querías abrir.

Si actualizas por fuera, con el aviso todavía abierto, **Volver a revisar** sigue con lo que habías pedido. Al
cerrar el aviso, también con **Abrir una terminal**, se pierde el pedido que habías escrito.

## Límites

- **Solo lo que abres desde RepoDeck.** En otra terminal, otro editor o la web de GitHub no hay reglas.
- **`--no-verify` se salta la revisión del commit.** La subida lo detiene. `git push --no-verify` salta también
  esa. Si fue un agente, los commits igual aparecen en [su fila](#commits-que-no-cumplen).
- **Otro Git más viejo.** Si un agente llama a un Git anterior a 2.54 que está en tu computador, ese commit no se
  revisa.
- **Tu shell.** Si su configuración fija `GIT_CONFIG_COUNT` con un número propio, pisa el de RepoDeck y las reglas
  pueden quedar sin efecto.
- **Excepción «no se quita».** El commit conserva la firma que traiga, pero no hace que Claude Code firme en ese
  repo: ese ajuste es del workspace.
- **Repos fuera de la lista.** Un repo independiente clonado dentro de otro no se revisa.
- **Varios remotos.** Un commit que ya está en un remoto no se revisa al subirlo a otro. Así puedes traer a tu copia
  de GitHub (fork) lo que otros hicieron en el repo original.
- **Clones de una sola rama.** Con `git clone --single-branch` o `--depth`, tu copia no sabe qué hay en las demás
  ramas del remoto. Al subir puede revisar commits de otra persona que ya estaban ahí. Y en una rama que no trae del
  remoto no se sabe si un commit ya se subió, así que no se ofrece deshacerlo.
- **Commits sueltos.** Los que no están en ninguna rama no aparecen en la fila del agente.
- **Antigravity.** Su coautoría se reconoce solo por el nombre. La versión 1.6.4 no firmó el commit que hizo en la
  prueba con una sesión real.
- **Codex con `include_only`.** Las reglas pueden no regir en sus commits. Mira
  [cómo revisarlo](codex-antigravity.md#un-límite-en-codex).
- **Lo que publica RepoDeck.** El commit y la subida de [publicar el workspace](workspace-en-github.md) no se
  revisan.
- **Firmas nuevas.** Solo se quitan las que RepoDeck conoce.

## Cómo funciona por dentro

RepoDeck agrega cuatro hooks de Git (`pre-commit`, `pre-merge-commit`, `commit-msg` y `pre-push`) por variables de
entorno, solo en las terminales del workspace. Cada uno llama a `repodeck hook <evento>`.

Los hooks propios del repo siguen corriendo, y no se cambia ningún archivo ni ajuste de Git del repo. Si la app ya
no está donde estaba, el commit se rechaza y hay que reabrir la terminal desde RepoDeck. Pasa si el workspace tiene
archivo de reglas, o si se borró y había reglas aceptadas.

Más en [Arquitectura](arquitectura.md#las-reglas-de-commits).
