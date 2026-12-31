//! Un `codex` y un `agy` de mentira, que responden como los de verdad: su título o su línea de
//! estado, sus estados, lo que dicen cuando no pueden abrir y lo que contestan a las preguntas
//! sueltas.

use std::fs;
use std::path::Path;

use egui_kittest::Harness;
use repodeck::app::App;
use repodeck::core::provider::Provider;

use super::taller::Setup;
use super::{Saved, wait};

/// El que guarda la prueba de retomar.
pub const SAVED_ID: &str = "01a2beae-0d9b-7573-aafc-f7f91901d0ad";

/// Los nombres en mayúsculas los pone `install`. Cada identificador nuevo parte distinto, como los
/// de verdad.
const FAKE: &str = r#"
case "$*" in
--version) echo 'codex-cli 0.180.0'; exit 0 ;;
'login status') exit 0 ;;
'debug models') echo 'WARNING: sin red' >&2; cat ROOT/modelos; exit 0 ;;
esac
here=$(basename "$PWD")
echo "$here" >> ROOT/opened-codex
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
        # Como el de verdad, con el comienzo del pedido en una línea.
        name=$(printf '%s' "$prompt" | tr '\n' ' ')
        if [ ${#name} -gt 40 ]; then name="$(printf '%.40s' "$name")..."; fi
        printf '\033]0;%s | %s\007\033]0;%s | %s\007' "$(short "$id")" "$id" "$(short "$id")" "$name"
    else
        title "$id" "$id"
    fi
fi
# Duda de la carpeta y se cierra, sin llegar a empezar.
if [ -e ROOT/duda ]; then
    say blocked ":kind=permission:id=startup/trust"
    while [ ! -e ROOT/rechaza ]; do sleep 0.03; done
    exit 0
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
        limite) echo '■ You’ve hit your usage limit. Try again at 9:18 PM.'; say error ;;
        sale) exit $rest ;;
        nueva) id=$(new_id $(($$ + 100000))); title "$id" "$id" ;;
        otra) id=$(new_id $(($$ + 200000))); title "$id" "$rest" ;;
        nombre) title "$id" "$rest" ;;
        esac
    fi
    sleep 0.03
done
"#;

/// Como `FAKE`, para Antigravity. Corre de verdad el comando de `statusLine` que recibe, con lo
/// que le escribiría, correo incluido, y deja en `linea-<carpeta>` lo que se vería.
const AGY: &str = r#"
case "$*" in
--version) echo '1.6.4'; exit 0 ;;
'login --status') exit 0 ;;
models)
    echo 'Fetching available models...' >&2
    [ ! -e ROOT/sin-sesion ] || exit 1
    cat ROOT/modelos-agy; exit 0 ;;
esac
here=$(basename "$PWD")
printf '%s\n' "$@" > ROOT/agy-$here.tmp; mv ROOT/agy-$here.tmp ROOT/agy-$here
if [ -e ROOT/antiguo ]; then
    echo 'flags provided but not defined: -no-server' >&2
    exit 2
fi
id= prompt= settings='{}' mode= model= effort=low
while [ $# -gt 0 ]; do
    case $1 in
    --no-server) shift; continue ;;
    --conversation) id=$2 ;;
    -i) prompt=$2 ;;
    --settings) settings=$2 ;;
    --mode) mode=$2 ;;
    --model) model=$2 ;;
    --effort) effort=$2 ;;
    *) echo "flags provided but not defined: $1" >&2; exit 2 ;;
    esac
    shift 2
done
if [ -e ROOT/falla ]; then
    cat ROOT/falla >&2
    exit 1
fi
line=$(printf '%s' "$settings" | python3 -I -c 'import json,sys; print(json.load(sys.stdin).get("statusLine", {}).get("command", ""), end="")')
[ -e ROOT/sin-auto ] && [ "$mode" = auto ] && mode=
known() { awk -F '\t' -v id="$1" '$1 == id { print $2 }' ROOT/modelos-agy; }
if [ -n "$model" ] && [ -z "$(known "$model")" ]; then
    echo "warning: unknown model \"$model\"" >&2
    model=
fi
# El esfuerzo es parte del modelo.
if [ -n "$model" ]; then effort=${model##*-}; else model=gemini-4-neon-$effort; fi
display=$(known "$model")
say() { printf '\033]7501;state=%s:app=antigravity%s\033\\' "$1" "$2"; }
new_id() { printf '%08x-1111-7222-8333-444455556666' "$1"; }
field() { [ -z "$2" ] || printf ',"%s":"%s"' "$1" "$2"; }
# Con el identificador y el modelo que se le pasen.
status() {
    printf '{"cwd":"%s","email":"persona@example.com","plan_tier":"plan-secreto","conversation_id":"%s"%s,"model":{"id":"%s","display_name":"%s","effort":"%s"},"context_window":{"used_percentage":41.6},"agent_state":"idle"%s}' \
        "$PWD" "$1" "$(field conversation_title "$name")" "$2" "$display" "$effort" "$(field cycle_mode "$mode")" |
        sh -c "$line" > ROOT/linea-$here.tmp
    mv ROOT/linea-$here.tmp ROOT/linea-$here
}
name=$(printf '%s' "$prompt" | tr '\n"\\' '   ' | cut -c1-40)
if [ -n "$id" ] && [ -e ROOT/perdida ]; then
    echo "warning: conversation \"$id\" not found"
    id=$(new_id $$)
    name=
elif [ -n "$id" ]; then
    name='Moneda en los pedidos'
elif [ -n "$prompt" ]; then
    id=$(new_id $$)
fi
if [ -e ROOT/duda ]; then
    say blocked ":kind=auth:msg=U2lnbiBpbiByZXF1aXJlZA=="
    while [ ! -e ROOT/rechaza ]; do sleep 0.03; done
    exit 0
fi
if [ -e ROOT/desconfia ]; then
    say blocked ":kind=permission:id=startup/trust:msg=VHJ1c3QgdGhpcyBmb2xkZXI/"
    read -r answer
    echo "$answer" > ROOT/respuesta-agy-$here
fi
# Pide iniciar sesión por un momento, aunque la haya.
say blocked ":kind=auth:msg=U2lnbiBpbiByZXF1aXJlZA=="
sleep 0.05
say idle
echo "agy en $here"
# Al partir no dice la conversación, y pone el nombre donde va el identificador.
status '' "$display"
sleep 0.05
status "$id" "$model"
while :; do
    if [ -s ROOT/orden-agy-$here ]; then
        read -r order rest < ROOT/orden-agy-$here
        rm ROOT/orden-agy-$here
        case $order in
        trabaja) [ -n "$id" ] || id=$(new_id $$); say working ;;
        permiso) say blocked ":kind=permission" ;;
        termina) say done ;;
        sale) exit $rest ;;
        nueva) id=$(new_id $(($$ + 100000))); name= ;;
        nombre) name=$rest ;;
        acceso) say blocked ":kind=auth:msg=U2lnbiBpbiByZXF1aXJlZA==" ;;
        esac
        status "$id" "$model"
    fi
    sleep 0.03
done
"#;

const MODELS: &str = r#"{"models":[
{"slug":"gpt-a","display_name":"GPT A","visibility":"list","supported_reasoning_levels":[{"effort":"low"},{"effort":"high"},{"effort":"ultra"}]},
{"slug":"gpt-b","display_name":"GPT B","visibility":"list","supported_reasoning_levels":[{"effort":"low"}]},
{"slug":"oculto","display_name":"Oculto","visibility":"hide","supported_reasoning_levels":[]}]}"#;

/// Como los entrega `agy models`.
const AGY_MODELS: &str = "gemini-4-neon-low\tGemini Neon (Low)
gemini-4-neon-medium\tGemini Neon (Medium)
gemini-4-neon-high\tGemini Neon (High)
";

/// Suma `codex` y `agy` a los programas del taller.
pub fn install(setup: &Setup) {
    let root = setup.computer.path("").display().to_string();
    for (name, fake) in [("codex", FAKE), ("agy", AGY)] {
        let text = fake.replace("ROOT", root.trim_end_matches('/'));
        setup.computer.program(name, &text);
    }
    fs::write(setup.computer.path("modelos"), MODELS).unwrap();
    fs::write(setup.computer.path("modelos-agy"), AGY_MODELS).unwrap();
}

/// Con qué argumentos se abrió por última vez el `program` de `folder`.
pub fn arguments(setup: &Setup, program: &str, folder: &str) -> Vec<String> {
    let path = setup.computer.path(&format!("{program}-{folder}"));
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

/// Como `arguments`, pero espera a que se abra: la cabecera sale antes que el programa.
pub fn opened(
    harness: &mut Harness<'_, App>,
    setup: &Setup,
    program: &str,
    folder: &str,
) -> Vec<String> {
    let mut said = Vec::new();
    wait(|| {
        harness.step();
        said = arguments(setup, program, folder);
        !said.is_empty()
    });
    said
}

/// Una conversación de `provider` en `api`, como queda guardada, para quien usa la app en `code`.
pub fn saved(root: &Path, provider: Provider, code: &str) -> Saved {
    let mut saved = Saved::with_language(code);
    let conversation = serde_json::json!({
        "id": SAVED_ID, "title": "Moneda", "workspace": root, "folder": root.join("api"),
        "branch": null, "date": 9, "provider": provider.code(),
    });
    eframe::set_value(
        &mut saved,
        "agent_conversations",
        &vec![conversation.to_string()],
    );
    saved
}
