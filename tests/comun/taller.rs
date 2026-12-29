//! El taller de las pruebas: un workspace con un `claude` de mentira que informa su estado como el
//! de verdad, y que hace lo que la prueba le va diciendo.

use std::fs;
use std::path::{Path, PathBuf};

use egui_kittest::Harness;
use repodeck::app::App;
use tempfile::TempDir;

use super::github::Computer;
use super::{Saved, app_with, origin, wait};

const SIZE: [f32; 2] = [1280.0, 800.0];

/// Anota con qué lo abren y después hace lo que diga `orden-<carpeta>`, una palabra por vez.
const FAKE: &str = r#"
# Preguntan si está listo: como uno con sesión.
case "$1" in --version|auth) exit 0 ;; esac
here=$(basename "$PWD")
printf '%s\n' "$@" > ROOT/args-$here.tmp; echo "clave=${REPODECK_KEY:+si}" >> ROOT/args-$here.tmp
mv ROOT/args-$here.tmp ROOT/args-$here
env > ROOT/env-$here
echo "$here" >> ROOT/opened
line=$(printf '%s\n' "$@" | sed -n "s/.*\"command\":\"cat > '\([^']*\)'\".*/\1/p")
url=$(printf '%s\n' "$@" | sed -n 's/.*"url":"\(http[^"]*\)".*/\1/p' | head -1)
say() { printf '\033]7501;state=%s:app=claude-code%s\033\\' "$1" "$2"; }
# La línea donde se escribe, entre dos rayas: vacía, o con lo que se le pase.
box() { printf '────\n❯ %b\n────\n' "$1"; }
[ -e ROOT/mudo ] || say idle
echo "claude en $here"
box
while :; do
    if [ -s ROOT/orden-$here ]; then
        read -r order rest < ROOT/orden-$here
        rm ROOT/orden-$here
        case $order in
        trabaja) say working; echo trabajando ;;
        termina) say done ;;
        permiso) say blocked ":kind=permission" ;;
        pregunta) say blocked ":kind=question" ;;
        olvida) say clear ;;
        falla) say error ":msg=$rest" ;;
        titulo) printf '\033]0;✳ %s\007' "$rest" ;;
        datos) printf '%s' "$rest" > "$line" ;;
        dice) echo "$rest" ;;
        menu) clear; printf '%s\n' "$rest" ' ❯ 1. Yes' '   2. No' ;;
        limpia) clear; box ;;
        tapa) clear; echo "$rest" ;;
        escribe) clear; box "$rest" ;;
        ejemplo) clear; box "\\033[7mT\\033[0;2mry \"$rest\"\\033[0m" ;;
        avisa) { /usr/bin/curl -s -H "authorization: Bearer $REPODECK_KEY" -d "$rest" "$url" > ROOT/respuesta-$here.tmp
            mv ROOT/respuesta-$here.tmp ROOT/respuesta-$here; } & ;;
        escucha) read -r heard; printf '%s' "$heard" > ROOT/oido-$here ;;
        traga) stty raw -echo; : > ROOT/listo-$here
            { dd bs=1 count=1 2>/dev/null; stty min 0 time 10; cat; } > ROOT/todo-$here.tmp
            stty sane; mv ROOT/todo-$here.tmp ROOT/todo-$here ;;
        sale) exit $rest ;;
        corre) { eval "$rest" > ROOT/salida-$here.tmp 2>&1; mv ROOT/salida-$here.tmp ROOT/salida-$here; } ;;
        esac
    fi
    sleep 0.03
done
"#;

/// Dónde quedan los workspaces de una prueba. En las capturas se ve su ruta: va en la carpeta
/// personal de mentira y con el nombre de la prueba, igual en cada corrida.
fn folder() -> TempDir {
    if env!("CARGO_CRATE_NAME") != "capturas" {
        return tempfile::tempdir().unwrap();
    }
    let test = std::thread::current().name().unwrap().replace("::", "-");
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    // Una prueba puede tener más de uno a la vez.
    let name = (1..)
        .map(|n| format!("{test}-{n}"))
        .find(|name| !home.join(name).exists())
        .unwrap();
    tempfile::Builder::new()
        .prefix(&name)
        .rand_bytes(0)
        .tempdir_in(home)
        .unwrap()
}

pub struct Setup {
    pub computer: Computer,
    pub dir: TempDir,
}

impl Setup {
    pub fn new() -> Self {
        let computer = Computer::new();
        let root = computer.path("").display().to_string();
        computer.program("claude", &FAKE.replace("ROOT", root.trim_end_matches('/')));
        Self {
            computer,
            dir: folder(),
        }
    }

    pub fn workspace(&self, name: &str, repos: &[&str]) -> PathBuf {
        let root = self.dir.path().join(name);
        fs::create_dir(&root).unwrap();
        let manifest: String = repos.iter().map(|repo| format!("{repo} u\n")).collect();
        fs::write(root.join("workspace.repos"), manifest).unwrap();
        fs::write(root.join("repos.sh"), "sleep 60\n").unwrap();
        for repo in repos {
            origin(&root.join(repo));
        }
        root.canonicalize().unwrap()
    }

    pub fn open(&self, root: &Path) -> Harness<'static, App> {
        self.open_with(&Saved::with_language("es"), root)
    }

    pub fn open_with(&self, saved: &Saved, root: &Path) -> Harness<'static, App> {
        let environment = self.computer.environment();
        app_with(saved, Some(root.to_owned()), SIZE, environment)
    }

    /// Le dice qué hacer al agente que trabaja en `folder`.
    pub fn order(&self, folder: &str, order: &str) {
        let path = self.computer.path(&format!("orden-{folder}"));
        assert!(wait(|| !path.exists()), "no hizo la orden anterior");
        fs::write(path, format!("{order}\n")).unwrap();
    }

    /// Con qué argumentos se abrió por última vez el de `folder`, que ya tiene que haberse abierto
    /// `times` veces.
    pub fn arguments(
        &self,
        harness: &mut Harness<'_, App>,
        folder: &str,
        times: usize,
    ) -> Vec<String> {
        let opened = self.computer.path("opened");
        let count = || {
            let text = fs::read_to_string(&opened).unwrap_or_default();
            text.lines().filter(|line| *line == folder).count()
        };
        let ready = wait(|| {
            harness.step();
            count() >= times
        });
        assert!(ready, "se abrió {} veces", count());
        let text = fs::read_to_string(self.computer.path(&format!("args-{folder}"))).unwrap();
        text.lines().map(str::to_owned).collect()
    }
}

/// Lo que Claude Code avisa cuando pide permiso para usar una herramienta.
pub fn asks(tool: &str, input: &serde_json::Value) -> String {
    let event = serde_json::json!({
        "hook_event_name": "PermissionRequest",
        "tool_name": tool,
        "tool_input": input,
        "permission_suggestions": [{"type": "setMode", "mode": "acceptEdits", "destination": "localSettings"}],
    });
    format!("avisa {event}")
}

/// Guarda lo conversado como Claude Code, y le avisa a la app dónde está.
pub fn talk(setup: &Setup, lines: &[serde_json::Value]) {
    let path = setup.dir.path().join("conversacion.jsonl");
    let lines: Vec<_> = lines.iter().map(|line| format!("{line}\n")).collect();
    fs::write(&path, lines.concat()).unwrap();
    let event = serde_json::json!({"hook_event_name": "Stop", "transcript_path": path});
    setup.order("api", &format!("avisa {event}"));
}

pub fn used(id: &str, name: &str, input: &serde_json::Value, cwd: &Path) -> serde_json::Value {
    let part = serde_json::json!({"type": "tool_use", "id": id, "name": name, "input": input});
    serde_json::json!({"type": "assistant", "cwd": cwd, "message": {"content": [part]}})
}

pub fn result(id: &str, content: &str, details: serde_json::Value) -> serde_json::Value {
    let part = serde_json::json!({"type": "tool_result", "tool_use_id": id, "content": content});
    serde_json::json!({"type": "user", "message": {"content": [part]}, "toolUseResult": details})
}

/// La conversación del diseño.
pub fn sample(root: &Path) -> Vec<serde_json::Value> {
    let (api, web) = (
        root.join("api/src/pedidos/pedido.entity.ts"),
        root.join("web/app/pedidos/page.tsx"),
    );
    let patch = serde_json::json!({"structuredPatch": [{"oldStart": 18, "newStart": 18,
        "lines": ["   total: number;", "+  @Column({ default: 'CLP' })", "+  moneda: string;"]}]});
    vec![
        serde_json::json!({"type": "user", "message": {"content": "Agrega el campo «moneda» a los pedidos en api y muéstralo en web"}}),
        serde_json::json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "Reviso primero cómo están los pedidos en los dos repos."}]}}),
        used("1", "Read", &serde_json::json!({"file_path": api}), root),
        used("2", "Read", &serde_json::json!({"file_path": web}), root),
        result("1", "x", serde_json::Value::Null),
        result("2", "x", serde_json::Value::Null),
        used(
            "3",
            "Edit",
            &serde_json::json!({"file_path": api, "old_string": "a", "new_string": "b"}),
            root,
        ),
        result("3", "listo", patch),
        used(
            "4",
            "Bash",
            &serde_json::json!({"command": "npm test"}),
            &root.join("api"),
        ),
        result("4", "", serde_json::Value::Null),
    ]
}
