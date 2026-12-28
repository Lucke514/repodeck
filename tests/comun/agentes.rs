//! Un `codex` de mentira, que responde como el de verdad: su título, sus estados, lo que dice
//! cuando no puede abrir y lo que contesta a las preguntas sueltas.

use std::fs;

use super::taller::Setup;

/// Los nombres en mayúsculas los pone `install`. Cada identificador nuevo parte distinto, como los
/// de verdad.
const FAKE: &str = r#"
case "$*" in
--version) echo 'codex-cli 0.180.0'; exit 0 ;;
'login status') exit 0 ;;
'debug models') echo 'WARNING: sin red' >&2; cat ROOT/modelos; exit 0 ;;
esac
here=$(basename "$PWD")
printf '%s\n' "$@" > ROOT/codex-$here.tmp; mv ROOT/codex-$here.tmp ROOT/codex-$here
if [ -e ROOT/antiguo ]; then
    echo "error: unexpected argument '--no-daemon' found" >&2
    exit 2
fi
resumed= id= prompt= after=
[ "$1" = resume ] && resumed=si
for argument; do
    case $after in
    value) ;;
    prompt) prompt=$argument ;;
    *) case $argument in
        --) after=prompt; continue ;;
        --*) ;;
        -*) after=value; continue ;;
        *) id=$argument ;;
        esac ;;
    esac
    after=
done
if [ -e ROOT/falla ]; then
    echo "ERROR: $(cat ROOT/falla) $id" >&2
    exit 1
fi
say() { printf '\033]7501;state=%s:app=codex%s\033\\' "$1" "$2"; }
short() { printf '%.29s...' "$1"; }
title() { printf '\033]0;%s | %s\007' "$(short "$1")" "$2"; }
new_id() { printf '%08x-0d9b-7573-aafc-f7f91901d0ad' "$1"; }
if [ $resumed ]; then
    title "$id" "Moneda en los pedidos"
else
    id=$(new_id $$)
    # Los dos llegan juntos, con y sin nombre.
    if [ -n "$prompt" ]; then
        printf '\033]0;%s | %s\007\033]0;%s | %s\007' "$(short "$id")" "$id" "$(short "$id")" "$prompt | ..."
    else
        title "$id" "$id"
    fi
fi
if [ -e ROOT/desconfia ]; then
    say blocked ":kind=permission:id=startup/trust"
    read -r answer
    echo "$answer" > ROOT/respuesta-$here
fi
say idle
echo "codex en $here"
while :; do
    if [ -s ROOT/orden-$here ]; then
        read -r order rest < ROOT/orden-$here
        rm ROOT/orden-$here
        case $order in
        trabaja) say working ;;
        permiso) say blocked ":kind=permission" ;;
        termina) say done ;;
        nueva) id=$(new_id $(($$ + 100000))); title "$id" "$id" ;;
        otra) id=$(new_id $(($$ + 200000))); title "$id" "$rest" ;;
        nombre) title "$id" "$rest" ;;
        esac
    fi
    sleep 0.03
done
"#;

const MODELS: &str = r#"{"models":[
{"slug":"gpt-a","display_name":"GPT A","visibility":"list","supported_reasoning_levels":[{"effort":"low"},{"effort":"high"},{"effort":"ultra"}]},
{"slug":"gpt-b","display_name":"GPT B","visibility":"list","supported_reasoning_levels":[{"effort":"low"}]},
{"slug":"oculto","display_name":"Oculto","visibility":"hide","supported_reasoning_levels":[]}]}"#;

/// Suma `codex` a los programas del taller.
pub fn install(setup: &Setup) {
    let root = setup.computer.path("").display().to_string();
    let text = FAKE.replace("ROOT", root.trim_end_matches('/'));
    setup.computer.program("codex", &text);
    fs::write(setup.computer.path("modelos"), MODELS).unwrap();
}

/// Con qué argumentos se abrió por última vez el `codex` de `folder`.
pub fn arguments(setup: &Setup, folder: &str) -> Vec<String> {
    let path = setup.computer.path(&format!("codex-{folder}"));
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}
