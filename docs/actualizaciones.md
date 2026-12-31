# Versiones y actualización

> Estado: vigente
> Última actualización: 2026-12-31

## Qué hace

Cada versión de RepoDeck se publica desde GitHub Actions, firmada, con los archivos para macOS y Linux.
La app consulta la última al abrir y cada 24 horas. Si hay una nueva, muestra un botón que la descarga,
comprueba la firma y la instala. Con sesiones o terminales abiertas no corta nada: espera a que reinicies.
El botón aparece arriba en el inicio, al pie de la barra lateral y en Ajustes, donde además puedes buscar a mano.

## Publicar una versión

1. En tu PR, antes de subir la versión, pasa en [CHANGELOG.md](../CHANGELOG.md) lo de «Sin publicar» a una sección con
   el número nuevo, por ejemplo `## 0.2.0`. Será el texto de la versión, y sin ella las pruebas fallan.
2. Cambia `version` en `Cargo.toml` y corre `cargo check` para que `Cargo.lock` quede igual.
3. La revisión del PR dice qué va a pasar: «RepoDeck 0.2.0: se publica al fusionar».
4. Espera a que la revisión termine bien y fusiona en `main`. El workflow **Publicar** arma los paquetes, los firma y
   publica.

Para macOS, cada procesador se compila en su propia máquina, a la vez, y otra une los dos programas y arma el paquete.
El programa que firma está aparte, en `tools/signing`, para no compilar la app al publicar.

Las pruebas no se repiten si `main` quedó idéntico a lo que ya probó el PR. Si fusionas antes de que terminen, si `main`
avanzó o si subes directo a `main`, se corren al publicar y piden una máquina macOS más.

Cuando a GitHub le faltan máquinas macOS, abandona el trabajo a los 15 minutos y lo marca como cancelado, con el aviso
«The job was not acquired by Runner». Usa **Re-run failed jobs**: repite solo lo que faltó.

Si la versión ya existe, fusionar no publica nada. Si algo falla, no queda nada a la vista: corrige y repite el
workflow. Para probar los paquetes en tu computador, sin publicar:

```bash
cargo install cargo-about --version 0.9.3 --locked --features cli
sh scripts/package.sh
```

En macOS hace falta Python 3.10 o posterior. La ventana que se abre con el `.dmg` está en `packaging/dmg/`: el fondo sale
de `fondo.svg`, y `ventana.py` fija el tamaño y los iconos. Si cambias el SVG, vuelve a exportar `fondo.png` a 660 × 420
y `fondo@2x.png` al doble.

## Retirar una versión

En la página de la versión, márcala como **pre-release**. La app deja de ofrecerla en su próxima consulta. Quien ya la
instaló recibe la siguiente, que necesita un número mayor. No borres la etiqueta: es lo que evita que se publique otra vez.

## Preparar el repo

Se hace una sola vez, antes de publicar la primera versión. Necesita [GitHub CLI](https://cli.github.com) con la cuenta
dueña del repo. Corre todo en la raíz de tu copia de RepoDeck.

**1. Crear la llave que firma.** La privada queda en tu carpeta personal; la pública, en `release-key.pub`.

```bash
cargo run -p signing -- new-key ~/repodeck-llave.txt
```

Respalda `~/repodeck-llave.txt` en tu gestor de contraseñas. No lo subas ni se lo pases a nadie. Si se pierde, quienes ya
instalaron RepoDeck tendrán que bajar a mano la versión siguiente. `release-key.pub` sí va en el repo.

**2. Guardarla en GitHub**, en un entorno que solo acepta `main`.

```bash
gh api -X PUT repos/Lucke514/repodeck/environments/publicar --input - <<'JSON'
{ "deployment_branch_policy": { "protected_branches": false, "custom_branch_policies": true } }
JSON
gh api -X POST repos/Lucke514/repodeck/environments/publicar/deployment-branch-policies -f name=main
gh secret set REPODECK_SIGNING_KEY --env publicar --repo Lucke514/repodeck < ~/repodeck-llave.txt
```

Con la llave respaldada, borra el archivo: `rm ~/repodeck-llave.txt`.

**3. Activar las publicaciones inmutables.** En el repo: **Settings**, sección **Releases**, **Enable release immutability**.
Desde ahí, nadie puede cambiar los archivos de una versión publicada ni mover su etiqueta.

**4. Proteger `main`**, para que todo entre por un PR. Sin esto, quien pueda subir directo a `main` también puede publicar.

```bash
gh api -X POST repos/Lucke514/repodeck/rulesets --input - <<'JSON'
{
  "name": "main",
  "target": "branch",
  "enforcement": "active",
  "conditions": { "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] } },
  "rules": [
    { "type": "deletion" },
    { "type": "non_fast_forward" },
    {
      "type": "pull_request",
      "parameters": {
        "required_approving_review_count": 0,
        "dismiss_stale_reviews_on_push": false,
        "require_code_owner_review": false,
        "require_last_push_approval": false,
        "required_review_thread_resolution": false
      }
    }
  ]
}
JSON
```

**5. Recibir avisos de seguridad en privado**, como pide [SECURITY.md](../SECURITY.md).

```bash
gh api -X PUT repos/Lucke514/repodeck/private-vulnerability-reporting
```

## Lo que conviene saber

- La app solo se reemplaza si la armó el workflow. Si la compilaste, avisa que hay una versión nueva y se actualiza con `git pull`.
- La consulta va a la API de GitHub sin tu cuenta ni datos de tus workspaces. GitHub acepta 60 por hora desde una misma conexión.
- La firma incluye el nombre del archivo, que lleva la versión: un archivo viejo no puede pasar por uno nuevo.
- Los paquetes de macOS no llevan la firma pagada de Apple. Por eso la primera vez hay que autorizarlos, y macOS puede volver a pedir los permisos de carpetas después de actualizar.

## Si algo falla

- **Apagarla**: en la pestaña **Actions**, desactiva el workflow **Publicar**. Las versiones ya publicadas siguen ahí.
- **Dónde se ve**: en **Actions**, la ejecución dice en qué paso se detuvo. En la app, el aviso dice qué pasó y sigue la versión anterior.
- **«falta REPODECK_SIGNING_KEY»** o **«la llave no es la pareja de release-key.pub»**: repite los pasos 1 y 2.
