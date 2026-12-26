# Workspace en GitHub

> Estado: activa
> Última actualización: 2026-12-26

## Qué hace

Cada workspace que creas parte como un repo de Git en tu computador. Si quieres, RepoDeck lo publica en
GitHub, privado o público, en tu perfil o en una organización. Publicar es opcional.

## Cómo se usa

1. Con el workspace abierto, pulsa **Publicar** en la barra lateral.
2. Elige el dueño, el nombre y si será privado o público. Parte en privado.
3. Revisa **Archivos que van a subir** y desmarca lo que no quieras. Eso queda en `.gitignore`.
4. Pulsa **Publicar como privado** o **Publicar como público**.

Un workspace que ya tenías y no usa Git muestra **Iniciar Git**. Ese botón crea el repo local, sin commits.

## Qué sube

Suben la lista de repos, `CLAUDE.md`, los ajustes compartidos de `.claude/`, las skills, los subagentes,
los scripts y las specs. **No suben** los repos clonados ni `.claude/settings.local.json`.

Los archivos que por su nombre pueden tener secretos, como `.env` o `*.pem`, salen primero y desmarcados.
RepoDeck no revisa el contenido: mira tú los ajustes y los scripts antes de hacerlo público.

## Después de publicar

RepoDeck publica una vez. Los cambios siguientes los subes con Git, desde una terminal en la raíz:

```bash
git add -A
git commit -m "docs: actualiza las instrucciones"
git push
```

Si `git push` pide usuario y contraseña, corre antes `gh auth setup-git`.

Para usarlo en otro computador, clónalo, ábrelo con **Abrir workspace** y clona los repos que falten:

```bash
gh repo clone <dueño>/<workspace>
```

## Lo que conviene saber

- **Un archivo que ya está en un commit** se publicaría aunque lo desmarques. En ese caso RepoDeck no
  publica hasta que salga de la historia, y te ofrece resolverlo con Claude.
- **Ya hay un repo con ese nombre.** Te pide otro y no toca el que existe.
- **La subida falla después de crear el repo.** Reintentar usa ese mismo repo.
- **La organización no te deja crear repos.** Lo dice y tu workspace queda igual.
- **La carpeta está dentro de otro repo.** Avisa antes de crear el workspace.
- **Git no sabe tu nombre o tu correo.** Los pide y los guarda solo en ese workspace.

Para cambiar la visibilidad o borrar el repo, hazlo en GitHub.
