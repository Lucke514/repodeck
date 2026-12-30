//! El `claude` de mentira que escribe en el borrador de una conversación.

/// Encuentra su borrador en los permisos que recibe, anota el turno como lo haría el hook y
/// escribe según el pedido. Después cada línea que recibe es otro turno.
pub const FAKE_CLAUDE: &str = r##"#!/bin/sh
case "$1" in --version|auth) exit 0 ;; esac
printf '%s\n' "$@" > "$HOME/$(basename "$(dirname "$PWD")")"
session=$(printf '%s\n' "$@" | sed -n -e '/^--session-id$/{n;p;q;}' -e '/^--resume$/{n;p;q;}')
mkdir -p "$HOME/.claude/projects/ws"
said="$HOME/.claude/projects/ws/$session.jsonl"
says() { printf '{"type":"%s","message":{"role":"%s","content":[{"type":"text","text":"%s"}]}}\n' "$1" "$1" "$2" >> "$said"; }
for arg; do
  url=$(printf '%s' "$arg" | sed -n 's|.*"url":"\(http://127[^"]*\)".*|\1|p')
  [ -n "$url" ] && hook=$url
  found=$(printf '%s' "$arg" | sed -n 's|.*"Read(/\(/[^*]*\)/\*\*)".*|\1|p')
  [ -n "$found" ] && draft=$found
  last=$arg
done
log="$draft/../turnos"
says user "$last"
cd "$draft" || exit 1
echo + >> "$log"
case "$last" in
  *duda*)
    /usr/bin/curl -s -H "authorization: Bearer $REPODECK_KEY" "$hook" -d '{"hook_event_name":"PermissionRequest","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Hoy conviven dos formatos. ¿Cuál dejamos?","multiSelect":false,"options":[{"label":"data, error y meta","description":"El de api"},{"label":"Solo los datos","description":""}]}]}}' > respuesta.json ;;
  *fall*) echo "sin conexión"; exit 1 ;;
  *skill*)
    mkdir -p respuestas-api
    printf -- '---\nname: respuestas-api\ndescription: Da el mismo formato.\n---\n\n1. Responde con data y error.\n' > respuestas-api/SKILL.md ;;
  *rol*)
    printf -- '---\nname: seguridad\ndescription: Antes de abrir un pull request.\ntools: Read, Grep, Glob\n---\n\n## Rol\n\nRevisor de seguridad\n\n## Qué hace\n\n- Busca datos sensibles\n\n## Qué entrega\n\nUna lista corta\n' > seguridad.md ;;
  *script*) printf '# Saluda a todos.\nprint("hola")\n' > saludar.py ;;
  *editar*) printf '# Saluda a todos.\nprint("chao")\n' > saludar.py ;;
  *despacio*) sleep 30 ;;
  *regla*) printf '\n- Los commits usan feat, fix o chore.\n' >> CLAUDE.md ;;
  *permiso*)
    printf '{"permissions": {"allow": ["Bash(git push *)"]}}\n' > settings.json
    printf '\n- Avisa en el pull request.\n' >> CLAUDE.md ;;
esac
says assistant "Listo, está en el borrador"
echo - >> "$log"
while read -r line; do
  echo + >> "$log"
  says user "$(printf '%s' "$line" | tr -d '\000-\037')"
  printf '2. Agrega meta.\n' >> respuestas-api/SKILL.md
  echo - >> "$log"
done
"##;
