# Conexión con GitHub

> Estado: activa
> Última actualización: 2026-12-31

## Qué hace

RepoDeck usa la sesión de [GitHub CLI](https://cli.github.com) (`gh`) para mostrar tus repos, agregarlos
a un workspace y clonarlos. Claude trabaja siempre sobre la carpeta clonada, nunca sobre el repo remoto.

## Cómo se usa

1. Instala `git`, `gh` y al menos un agente ([requisitos](instalacion.md#requisitos)). La primera pantalla dice qué falta.
2. Pulsa **Conectar con GitHub** y sigue los tres pasos: copia el código, presiona Enter y autoriza en tu
   navegador. Si ya usas `gh`, RepoDeck toma esa sesión.
3. Escribe cómo te llamas y pulsa **Empezar**.
4. En el inicio, pulsa **Elegir repos de GitHub**, marca los que quieras y elige la carpeta. En un
   workspace abierto, la misma lista sale en **Agregar repo**.

Los repos marcados se clonan en una terminal, con `repos.sh`. La lista trae los tuyos, los de tus
organizaciones y aquellos en los que colaboras.

Para un repo de otro servidor, o uno que no aparece, usa la pestaña **Por url**.

## Qué se guarda

- En tu computador: tu nombre, tu usuario y tu foto.
- En ningún servidor: RepoDeck no tiene uno.
- Tu contraseña y tu token los maneja `gh`. RepoDeck no los lee ni los guarda.

## Lo que conviene saber

- **Un repo de tu organización no aparece.** Puede que la organización limite las aplicaciones. Pide que
  aprueben GitHub CLI, o agrégalo por su url.
- **Git no puede clonar tus repos privados.** RepoDeck te ofrece usar la cuenta de `gh`. Si aceptas, corre
  `gh auth setup-git`, que cambia la configuración de Git en todo tu computador.
- **Dos repos con el mismo nombre.** Te pide otra carpeta para uno de ellos.
- **La carpeta `specs` está reservada** para las especificaciones del workspace.
- **Sin conexión o con la sesión vencida**, tus workspaces siguen funcionando. Solo se pausa la lista.
- **Solo github.com.** Todavía no sirve con GitHub Enterprise Server.

Para cerrar la sesión, corre `gh auth logout` en una terminal.
