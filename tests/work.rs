//! La pantalla de trabajo, con un `claude` de mentira que informa su estado como el de verdad.

mod comun;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    Key, Modifiers,
    accesskit::{Role, Toggled},
};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;
use repodeck::core::profile::Profile;
use tempfile::TempDir;

use comun::github::Computer;
use comun::{
    Saved, app_with, choose, click, expect, has, on_screen, origin, start_agent as start, wait,
};

const SIZE: [f32; 2] = [1280.0, 800.0];

/// Anota con qué lo abren y después hace lo que diga `orden-<carpeta>`, una palabra por vez.
const FAKE: &str = r#"
here=$(basename "$PWD")
printf '%s\n' "$@" > ROOT/args-$here.tmp; echo "clave=${REPODECK_KEY:+si}" >> ROOT/args-$here.tmp
mv ROOT/args-$here.tmp ROOT/args-$here
echo "$here" >> ROOT/opened
line=$(printf '%s\n' "$@" | sed -n "s/.*\"command\":\"cat > '\([^']*\)'\".*/\1/p")
url=$(printf '%s\n' "$@" | sed -n 's/.*"url":"\(http[^"]*\)".*/\1/p' | head -1)
say() { printf '\033]7501;state=%s:app=claude-code%s\033\\' "$1" "$2"; }
say idle
echo "claude en $here"
while :; do
    if [ -s ROOT/orden-$here ]; then
        read -r order rest < ROOT/orden-$here
        rm ROOT/orden-$here
        case $order in
        trabaja) say working; echo trabajando ;;
        termina) say done ;;
        permiso) say blocked ":kind=permission" ;;
        pregunta) say blocked ":kind=question" ;;
        falla) say error ":msg=$rest" ;;
        titulo) printf '\033]0;✳ %s\007' "$rest" ;;
        datos) printf '%s' "$rest" > "$line" ;;
        dice) echo "$rest" ;;
        menu) clear; printf '%s\n' "$rest" ' ❯ 1. Yes' '   2. No' ;;
        limpia) clear ;;
        avisa) { /usr/bin/curl -s -H "authorization: Bearer $REPODECK_KEY" -d "$rest" "$url" > ROOT/respuesta-$here.tmp
            mv ROOT/respuesta-$here.tmp ROOT/respuesta-$here; } & ;;
        escucha) read -r heard; printf '%s' "$heard" > ROOT/oido-$here ;;
        sale) exit $rest ;;
        esac
    fi
    sleep 0.03
done
"#;

struct Setup {
    computer: Computer,
    dir: TempDir,
}

impl Setup {
    fn new() -> Self {
        let computer = Computer::new();
        let root = computer.path("").display().to_string();
        computer.program("claude", &FAKE.replace("ROOT", root.trim_end_matches('/')));
        Self {
            computer,
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn workspace(&self, name: &str, repos: &[&str]) -> PathBuf {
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

    fn open(&self, root: &Path) -> Harness<'static, App> {
        self.open_with(&Saved::with_language("es"), root)
    }

    fn open_with(&self, saved: &Saved, root: &Path) -> Harness<'static, App> {
        let environment = self.computer.environment();
        app_with(saved, Some(root.to_owned()), SIZE, environment)
    }

    /// Le dice qué hacer al agente que trabaja en `folder`.
    fn order(&self, folder: &str, order: &str) {
        let path = self.computer.path(&format!("orden-{folder}"));
        assert!(wait(|| !path.exists()), "no hizo la orden anterior");
        fs::write(path, format!("{order}\n")).unwrap();
    }

    /// Con qué argumentos se abrió por última vez el de `folder`, que ya tiene que haberse abierto
    /// `times` veces.
    fn arguments(&self, harness: &mut Harness<'_, App>, folder: &str, times: usize) -> Vec<String> {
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

/// Espera un texto que contenga `part`.
fn expect_part(harness: &mut Harness<'_, App>, part: &str) {
    let found = wait(|| {
        harness.step();
        on_screen(harness).iter().any(|text| text.contains(part))
    });
    assert!(found, "falta «{part}» entre {:#?}", on_screen(harness));
}

fn value_after<'a>(arguments: &'a [String], flag: &str) -> Option<&'a str> {
    let at = arguments.iter().position(|argument| argument == flag)?;
    arguments.get(at + 1).map(String::as_str)
}

fn row(title: &str, detail: &str) -> String {
    format!("{title}. {detail}")
}

fn save(harness: &mut Harness<'_, App>, saved: &mut Saved) {
    eframe::App::save(harness.state_mut(), saved);
}

#[test]
fn an_agent_starts_with_its_request_and_its_own_settings() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    click(&mut harness, "Nuevo agente");
    expect(&mut harness, "¿Qué quieres que haga?");
    choose(&mut harness, "Modelo", "Sonnet");
    choose(&mut harness, "Permisos", "Planifica");
    click(&mut harness, "Cancelar");

    // Lo que se eligió y se canceló no queda.
    start(&mut harness, "-- arregla $HOME; el «pago»", Some("api"));
    let arguments = setup.arguments(&mut harness, "api", 1);
    assert_eq!(value_after(&arguments, "--model"), None);
    assert_eq!(
        value_after(&arguments, "--"),
        Some("-- arregla $HOME; el «pago»")
    );
    assert!(arguments.contains(&"clave=si".to_owned()));
    let settings = value_after(&arguments, "--settings").unwrap();
    let settings: serde_json::Value = serde_json::from_str(settings).unwrap();
    assert_eq!(settings["theme"], "dark-ansi");
    // La clave no se ve en los argumentos, que puede leer cualquiera en el equipo.
    let hook = &settings["hooks"]["Stop"][0]["hooks"][0];
    assert_eq!(hook["headers"]["Authorization"], "Bearer $REPODECK_KEY");

    click(&mut harness, "Nuevo agente");
    choose(&mut harness, "Modelo", "Sonnet");
    choose(&mut harness, "Permisos", "Planifica");
    harness.get_all_by_label("Empezar").last().unwrap().click();
    let arguments = setup.arguments(&mut harness, "ws", 1);
    assert_eq!(value_after(&arguments, "--model"), Some("sonnet"));
    assert_eq!(value_after(&arguments, "--permission-mode"), Some("plan"));
    assert_eq!(value_after(&arguments, "--"), None);
}

#[test]
fn the_sidebar_says_what_each_agent_needs() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api", "web"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    start(&mut harness, "Pagos", Some("web"));
    for (order, state) in [
        ("trabaja", "Trabajando"),
        ("permiso", "Pide permiso"),
        ("pregunta", "Te hizo una pregunta"),
        ("trabaja", "Trabajando"),
        ("falla TGltaXRl", "Se cortó"),
        ("termina", "Terminó"),
    ] {
        setup.order("api", order);
        expect(&mut harness, &row("Moneda", &format!("{state}, api")));
        let waiting = has(&harness, "ws, 1 agente te espera");
        assert_eq!(
            waiting,
            state.contains("Pide") || state.contains("pregunta")
        );
    }
    // Al abrirlo deja de ser novedad.
    click(&mut harness, &row("Moneda", "Terminó, api"));
    expect(&mut harness, &row("Moneda", "Sin actividad, api"));

    setup.order("api", "titulo Moneda en los pedidos");
    expect(
        &mut harness,
        &row("Moneda en los pedidos", "Sin actividad, api"),
    );
    let data = r#"datos {"model":{"id":"claude-opus-5-6","display_name":"Opus 5.6"},"effort":{"level":"high"},"context_window":{"used_percentage":42}}"#;
    setup.order("api", data);
    for text in ["Modelo Opus 5.6", "Esfuerzo Alto", "42%"] {
        expect(&mut harness, text);
    }
}

#[test]
fn two_workspaces_keep_working_side_by_side() {
    let setup = Setup::new();
    let (one, two) = (
        setup.workspace("uno", &["api"]),
        setup.workspace("dos", &["web"]),
    );
    let mut harness = setup.open(&one);
    start(&mut harness, "Moneda", Some("api"));
    setup.order("api", "trabaja");
    expect(&mut harness, &row("Moneda", "Trabajando, api"));

    setup.computer.will_pick(&two);
    click(&mut harness, "Abrir otro workspace");
    click(&mut harness, "Abrir otra carpeta");
    expect(&mut harness, "dos");
    assert!(!has(&harness, &row("Moneda", "Trabajando, api")));
    // Pide algo mientras se mira el otro.
    setup.order("api", "permiso");
    expect(&mut harness, "uno, 1 agente te espera");
    click(&mut harness, "uno, 1 agente te espera");
    expect(&mut harness, &row("Moneda", "Pide permiso, api"));

    // Abrir uno que ya está abierto lleva a su pestaña.
    setup.computer.will_pick(&two);
    click(&mut harness, "Abrir otro workspace");
    click(&mut harness, "Abrir otra carpeta");
    harness.run_steps(3);
    let tabs = harness.get_all_by_role(Role::Tab).count();
    assert_eq!(tabs, 2);

    // Si desaparece una carpeta, lo dice, y el otro sigue igual.
    fs::rename(&two, setup.dir.path().join("movido")).unwrap();
    click(&mut harness, "Refrescar");
    expect(&mut harness, "La carpeta de este workspace ya no está");
    click(&mut harness, "uno, 1 agente te espera");
    expect(&mut harness, &row("Moneda", "Pide permiso, api"));
}

#[test]
fn a_change_waits_for_claude_and_reopens_only_that_agent() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api", "web"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Pagos", Some("web"));
    start(&mut harness, "Moneda", Some("api"));
    let first = setup.arguments(&mut harness, "api", 1);
    let id = value_after(&first, "--session-id").unwrap().to_owned();
    setup.order("api", "trabaja");
    expect(&mut harness, &row("Moneda", "Trabajando, api"));

    let change = |harness: &mut Harness<'_, App>| {
        click(harness, "Modelo de siempre");
        click(harness, "Sonnet. Tareas más livianas y acotadas");
        click(harness, "Bajo");
        click(harness, "Aplicar");
        expect(harness, "El cambio se aplica cuando Claude termine.");
    };
    change(&mut harness);
    click(&mut harness, "Cancelar el cambio");
    assert!(!has(&harness, "El cambio se aplica cuando Claude termine."));
    change(&mut harness);
    setup.order("api", "termina");
    let second = setup.arguments(&mut harness, "api", 2);
    assert_eq!(value_after(&second, "--resume"), Some(&*id));
    assert_eq!(value_after(&second, "--model"), Some("sonnet"));
    assert_eq!(value_after(&second, "--effort"), Some("low"));
    assert_eq!(value_after(&second, "--"), None);
    // El título sigue, y el otro agente no se enteró.
    expect(&mut harness, &row("Moneda", "Sin actividad, api"));
    setup.arguments(&mut harness, "web", 1);

    // Claude Code dejó rigiendo otra cosa.
    let other = r#"datos {"model":{"id":"claude-haiku-5-5","display_name":"Haiku 5.5"},"effort":{"level":"low"}}"#;
    setup.order("api", other);
    expect(&mut harness, "Modelo Haiku 5.5");
    expect_part(&mut harness, "no aceptó todo lo que elegiste");
}

#[test]
fn restarting_keeps_the_conversation_or_starts_over() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    let first = setup.arguments(&mut harness, "api", 1);
    let id = value_after(&first, "--session-id").unwrap().to_owned();

    click(&mut harness, "Reiniciar");
    expect(&mut harness, "Reiniciar «Moneda»");
    harness
        .get_all_by_label("Reiniciar")
        .last()
        .unwrap()
        .click();
    let same = setup.arguments(&mut harness, "api", 2);
    assert_eq!(value_after(&same, "--resume"), Some(&*id));

    click(&mut harness, "Reiniciar");
    click(&mut harness, "Empezar de cero");
    harness
        .get_all_by_label("Reiniciar")
        .last()
        .unwrap()
        .click();
    let new = setup.arguments(&mut harness, "api", 3);
    assert_eq!(value_after(&new, "--resume"), None);
    assert_ne!(value_after(&new, "--session-id"), Some(&*id));

    // Sin nada conversado no hay qué retomar: Claude Code lo rechazaría.
    click(&mut harness, "Reiniciar");
    harness
        .get_all_by_label("Reiniciar")
        .last()
        .unwrap()
        .click();
    let empty = setup.arguments(&mut harness, "api", 4);
    assert_eq!(value_after(&empty, "--resume"), None);
}

#[test]
fn a_session_that_ends_can_be_resumed_now_or_later() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut saved = Saved::with_language("es");
    let mut harness = setup.open_with(&saved, &root);
    start(&mut harness, "Moneda", Some("api"));
    let first = setup.arguments(&mut harness, "api", 1);
    let id = value_after(&first, "--session-id").unwrap().to_owned();
    setup.order("api", "dice Llegaste al límite");
    setup.order("api", "sale 1");
    expect(&mut harness, "Esta sesión se cortó");
    expect_part(
        &mut harness,
        "Llegaste al límite. La conversación está guardada.",
    );
    click(&mut harness, "Retomar");
    let second = setup.arguments(&mut harness, "api", 2);
    assert_eq!(value_after(&second, "--resume"), Some(&*id));

    click(&mut harness, "Detener");
    expect(&mut harness, "Esta sesión se cerró");
    harness.get_all_by_label("Cerrar").last().unwrap().click();
    expect(&mut harness, "O retoma una conversación");
    save(&mut harness, &mut saved);
    drop(harness);

    // Se recuerda cuál es, nunca lo que se dijo.
    let kept = eframe::Storage::get_string(&saved, "conversations").unwrap();
    assert!(kept.contains(&id) && kept.contains("Moneda") && !kept.contains("límite"));
    let mut harness = setup.open_with(&saved, &root);
    expect(&mut harness, "Moneda");
    click(&mut harness, "Retomar");
    let third = setup.arguments(&mut harness, "api", 3);
    assert_eq!(value_after(&third, "--resume"), Some(&*id));
    expect(&mut harness, &row("Moneda", "Sin actividad, api"));

    // Claude Code ya la borró.
    setup.order("api", "dice No conversation found with session ID: x");
    setup.order("api", "sale 1");
    expect(&mut harness, "Claude Code ya no tiene esta conversación.");
    click(&mut harness, "Quitar de la lista");
    expect(&mut harness, "¿En qué trabajamos?");
    assert!(!has(&harness, "Moneda"));
}

#[test]
fn closing_names_who_would_be_interrupted() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api", "web"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    start(&mut harness, "Pagos", Some("web"));
    setup.order("api", "trabaja");
    setup.order("web", "termina");
    expect(&mut harness, &row("Moneda", "Trabajando, api"));
    expect(&mut harness, &row("Pagos", "Sin actividad, web"));

    click(&mut harness, "Cerrar ws");
    expect(&mut harness, "Hay 1 agente sin terminar en ws");
    click(&mut harness, "Seguir trabajando");
    expect(&mut harness, &row("Moneda", "Trabajando, api"));
    click(&mut harness, "Cerrar ws");
    click(&mut harness, "Detener y cerrar");
    expect(&mut harness, "Abrir otra carpeta");
}

#[test]
fn everything_works_without_a_mouse() {
    let setup = Setup::new();
    let (one, two) = (
        setup.workspace("uno", &["api"]),
        setup.workspace("dos", &["web"]),
    );
    let mut harness = setup.open(&one);
    let mods = if cfg!(target_os = "macos") {
        Modifiers::COMMAND
    } else {
        Modifiers::CTRL | Modifiers::SHIFT
    };
    let press = |harness: &mut Harness<'_, App>, mods, key| {
        harness.key_press_modifiers(mods, key);
        harness.run_steps(3);
    };
    // El foco parte en el pedido.
    for title in ["Moneda", "Pagos"] {
        press(&mut harness, mods, Key::T);
        harness.run_steps(3);
        harness.event(eframe::egui::Event::Text(title.into()));
        press(&mut harness, Modifiers::COMMAND, Key::Enter);
        expect_part(&mut harness, &format!("{title}. "));
    }
    let shown = |harness: &Harness<'_, App>| {
        let mut rows = harness.get_all_by_role(Role::Button);
        let on = rows.find(|node| node.accesskit_node().toggled() == Some(Toggled::True));
        on.unwrap().accesskit_node().label().unwrap()
    };
    assert!(shown(&harness).starts_with("Pagos"));
    press(&mut harness, mods, Key::Num1);
    assert!(shown(&harness).starts_with("Moneda"));

    setup.computer.will_pick(&two);
    click(&mut harness, "Abrir otro workspace");
    click(&mut harness, "Abrir otra carpeta");
    expect(&mut harness, "¿En qué trabajamos?");
    press(&mut harness, Modifiers::CTRL, Key::Tab);
    assert!(shown(&harness).starts_with("Moneda"));
    // Lo que se escribe va al agente: el foco volvió a su terminal.
    setup.order("uno", "termina");
    expect_part(&mut harness, "Sin actividad, todo el workspace");
    press(&mut harness, mods, Key::W);
    assert!(shown(&harness).starts_with("Pagos"));
}

/// Guarda imágenes de la pantalla para compararlas con el diseño:
/// `cargo test --test work -- --ignored`
#[test]
fn all_the_agents_are_together_and_each_can_be_handled_from_its_row() {
    let setup = Setup::new();
    let first = setup.workspace("uno", &["api"]);
    let second = setup.workspace("dos", &["web"]);
    let mut harness = setup.open(&first);
    start(&mut harness, "Moneda", Some("api"));
    setup.order("api", "permiso");
    click(&mut harness, "Abrir otro workspace");
    setup.computer.will_pick(&second);
    click(&mut harness, "Abrir otra carpeta");
    start(&mut harness, "Pagos", Some("web"));
    setup.order("web", "trabaja");

    click(&mut harness, "Todos los agentes, 1 agente te espera");
    for text in ["Te esperan", "Trabajando", "Pide permiso", "uno", "recién"] {
        expect(&mut harness, text);
    }
    assert!(!has(&harness, "Terminaron"));

    click(&mut harness, "Detener, Pagos");
    expect(&mut harness, "Terminaron");
    click(&mut harness, "Retomar, Pagos");
    let arguments = setup.arguments(&mut harness, "web", 2);
    assert!(value_after(&arguments, "--resume").is_some());
    assert!(has(&harness, "Te esperan"), "sigue en la misma vista");

    // Va al agente, aunque sea de otro workspace.
    click(&mut harness, "Ir, Moneda");
    expect(&mut harness, "api, rama main");
}

#[test]
fn two_agents_of_different_workspaces_are_seen_at_once() {
    let setup = Setup::new();
    let first = setup.workspace("uno", &["api"]);
    let second = setup.workspace("dos", &["web"]);
    let mut harness = setup.open(&first);
    start(&mut harness, "Moneda", Some("api"));
    assert!(!has(&harness, "Ver dos a la vez"), "no hay con quién");
    click(&mut harness, "Abrir otro workspace");
    setup.computer.will_pick(&second);
    click(&mut harness, "Abrir otra carpeta");
    start(&mut harness, "Pagos", Some("web"));

    let pair = |harness: &mut Harness<'_, App>| {
        click(harness, "Ver dos a la vez");
        click(harness, "Moneda. uno, api");
        expect(harness, "uno, api");
        expect(harness, "dos, web");
    };
    pair(&mut harness);
    click(&mut harness, "Sacar «Moneda» de la vista");
    expect(&mut harness, "web, rama main");
    // Al sacarlo no se detiene.
    click(&mut harness, "uno");
    expect(&mut harness, &row("Moneda", "Sin actividad, api"));
    click(&mut harness, "dos");

    pair(&mut harness);
    click(&mut harness, "Sacar «Pagos» de la vista");
    expect(&mut harness, "api, rama main");
    click(&mut harness, "dos");
    pair(&mut harness);
    // Ya no caben los dos: queda el de la izquierda, que tiene el teclado.
    harness.set_size([900.0, 700.0].into());
    expect(&mut harness, "web, rama main");
    assert!(!has(&harness, "Ver dos a la vez"));
}

#[test]
fn everything_is_reached_with_the_keyboard() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    let mods = if cfg!(target_os = "macos") {
        Modifiers::COMMAND
    } else {
        Modifiers::CTRL | Modifiers::SHIFT
    };
    // La terminal se queda con Tab; este atajo sale de ella.
    harness.key_press_modifiers(mods, Key::B);
    harness.run_steps(3);
    let new = harness.get_all_by_label("Nuevo agente").next().unwrap();
    assert!(new.is_focused());
    harness.key_press(Key::Tab);
    harness.run_steps(3);
    assert!(harness.get_by_label("Specs").is_focused());
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(!harness.get_by_label("Specs").is_focused());
}

/// Lo que Claude Code avisa cuando pide permiso para usar una herramienta.
fn asks(tool: &str, input: &serde_json::Value) -> String {
    let event = serde_json::json!({
        "hook_event_name": "PermissionRequest",
        "tool_name": tool,
        "tool_input": input,
        "permission_suggestions": [{"type": "setMode", "mode": "acceptEdits", "destination": "localSettings"}],
    });
    format!("avisa {event}")
}

/// Lo que recibió Claude Code como respuesta.
fn decision(setup: &Setup, harness: &mut Harness<'_, App>) -> serde_json::Value {
    let path = setup.computer.path("respuesta-api");
    let answered = wait(|| {
        harness.step();
        path.exists()
    });
    assert!(answered, "sin respuesta: {:#?}", on_screen(harness));
    let answer: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    fs::remove_file(path).unwrap();
    answer["hookSpecificOutput"]["decision"].clone()
}

/// Guarda lo conversado como Claude Code, y le avisa a la app dónde está.
fn talk(setup: &Setup, lines: &[serde_json::Value]) {
    let path = setup.dir.path().join("conversacion.jsonl");
    let lines: Vec<_> = lines.iter().map(|line| format!("{line}\n")).collect();
    fs::write(&path, lines.concat()).unwrap();
    let event = serde_json::json!({"hook_event_name": "Stop", "transcript_path": path});
    setup.order("api", &format!("avisa {event}"));
}

fn used(id: &str, name: &str, input: &serde_json::Value, cwd: &Path) -> serde_json::Value {
    let part = serde_json::json!({"type": "tool_use", "id": id, "name": name, "input": input});
    serde_json::json!({"type": "assistant", "cwd": cwd, "message": {"content": [part]}})
}

fn result(id: &str, content: &str, details: serde_json::Value) -> serde_json::Value {
    let part = serde_json::json!({"type": "tool_result", "tool_use_id": id, "content": content});
    serde_json::json!({"type": "user", "message": {"content": [part]}, "toolUseResult": details})
}

/// La conversación del diseño.
fn sample(root: &Path) -> Vec<serde_json::Value> {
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

#[test]
fn the_conversation_shows_what_was_done_and_long_outputs_are_cut() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "agrega moneda", Some("api"));
    // Lo que se pidió se ve antes de que Claude Code lo anote.
    expect_part(&mut harness, "> agrega moneda");
    let mut lines = sample(&root);
    let output: Vec<_> = (1..=140).map(|n| format!("linea {n}.")).collect();
    let command = serde_json::json!({"command": "npm test -- --verbose"});
    lines.push(used("5", "Bash", &command, &root.join("api")));
    lines.push(result("5", &output.join("\n"), serde_json::Value::Null));
    talk(&setup, &lines);
    for part in [
        "muéstralo en web",
        "Reviso primero",
        "Leer web/app/pedidos/page.tsx",
        "@Column({ default: 'CLP' })",
        "Ejecutar npm test",
        "sin errores",
        "linea 12.",
        "Faltan 128 líneas",
    ] {
        expect_part(&mut harness, part);
    }
    assert!(
        !on_screen(&harness)
            .iter()
            .any(|text| text.contains("linea 13."))
    );
    click(&mut harness, "Ver todo");
    expect_part(&mut harness, "linea 140.");
    click(&mut harness, "Ver menos");
    expect(&mut harness, "Faltan 128 líneas");
}

#[test]
fn a_permission_is_answered_in_the_conversation() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "hola", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    let edit = asks(
        "Edit",
        &serde_json::json!({"file_path": root.join("web/page.tsx"), "old_string": "a", "new_string": "b"}),
    );

    setup.order("api", &edit);
    expect_part(&mut harness, "¿Edito web/page.tsx?");
    click(&mut harness, "Sí");
    assert_eq!(decision(&setup, &mut harness)["behavior"], "allow");
    harness.run_steps(3);
    assert!(!has(&harness, "Sí"));

    // Con el teclado, y solo por esta sesión aunque Claude Code proponga guardarlo.
    setup.order("api", &edit);
    expect_part(&mut harness, "¿Edito web/page.tsx?");
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    let answer = decision(&setup, &mut harness);
    assert_eq!(answer["updatedPermissions"][0]["destination"], "session");

    // Lo que se escribe es un «no» con lo que hay que cambiar.
    setup.order("api", &edit);
    expect_part(&mut harness, "¿Edito web/page.tsx?");
    harness.event(eframe::egui::Event::Text("usa otro nombre".into()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    let answer = decision(&setup, &mut harness);
    assert_eq!(answer["behavior"], "deny");
    assert_eq!(answer["message"], "usa otro nombre");
}

#[test]
fn several_questions_are_answered_one_by_one() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "hola", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    let option = |name: &str| serde_json::json!({"label": name, "description": "x"});
    let input = serde_json::json!({"questions": [
        {"question": "¿Dónde?", "options": [option("En cada pedido"), option("En la cuenta")]},
        {"question": "¿Cuáles?", "multiSelect": true, "options": [option("CLP"), option("USD"), option("EUR")]},
        {"question": "¿Cuándo?", "options": [option("Hoy"), option("Mañana")]},
    ]});
    setup.order("api", &asks("AskUserQuestion", &input));
    expect(&mut harness, "¿Dónde?");
    // El número de la opción también la elige.
    harness.event(eframe::egui::Event::Text("2".into()));
    expect(&mut harness, "¿Cuáles?");
    click(&mut harness, "EUR");
    click(&mut harness, "CLP");
    click(&mut harness, "Responder");
    expect(&mut harness, "¿Cuándo?");
    harness.event(eframe::egui::Event::Text("el lunes".into()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    let answers = &decision(&setup, &mut harness)["updatedInput"]["answers"];
    let expected = serde_json::json!({"¿Dónde?": "En la cuenta", "¿Cuáles?": "CLP, EUR", "¿Cuándo?": "el lunes"});
    assert_eq!(*answers, expected);
}

#[test]
fn what_only_the_terminal_can_answer_takes_the_person_there_and_back() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "hola", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    let trust = "Responde aquí. Claude Code pide confiar en esta carpeta.";
    setup.order("api", "menu Do you trust the files in this folder?");
    expect(&mut harness, trust);
    setup.order("api", "limpia");
    let back = wait(|| {
        harness.step();
        !has(&harness, trust)
    });
    assert!(back);
    expect_part(&mut harness, "· claude");

    // Quien vuelve sin responder se queda en la conversación.
    setup.order("api", "menu Do you trust the files in this folder?");
    expect(&mut harness, trust);
    click(&mut harness, "Volver a la conversación");
    expect_part(&mut harness, "· claude");
    std::thread::sleep(Duration::from_millis(1200));
    harness.run_steps(5);
    assert!(!has(&harness, trust));
}

#[test]
fn a_request_written_in_the_conversation_reaches_claude() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "hola", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    setup.order("api", "escucha");
    harness.event(eframe::egui::Event::Text("sigue con web".into()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    let heard = setup.computer.path("oido-api");
    let arrived = wait(|| {
        harness.step();
        heard.exists()
    });
    assert!(arrived);
    assert!(
        fs::read_to_string(heard)
            .unwrap()
            .ends_with("sigue con web")
    );
    expect_part(&mut harness, "> sigue con web");
    // La misma línea sirve para escribirle a la terminal cuando se elige verla.
    click(&mut harness, "Terminal");
    harness.run_steps(3);
    assert!(
        !on_screen(&harness)
            .iter()
            .any(|text| text.contains("· claude"))
    );
    click(&mut harness, "Conversación");
    expect_part(&mut harness, "· claude");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn screenshots() {
    let setup = Setup::new();
    let root = setup.workspace("mi-workspace", &["api", "web", "landing", "infra"]);
    fs::write(root.join("api/nuevo.ts"), "").unwrap();
    let mut saved = Saved::with_language("es");
    let profile = Profile {
        name: "Ana Rojas".into(),
        login: Some("ana".into()),
        ..Profile::default()
    };
    eframe::set_value(&mut saved, "profile", &profile);
    setup.computer.set("signed-in", true);
    let account = r#"{"login":"ana","id":7,"bio":"Construyo herramientas para equipos de producto. Valparaíso.","public_repos":24,"followers":132}"#;
    fs::write(setup.computer.path("account"), account).unwrap();
    fs::write(setup.computer.path("orgs"), "acme\nequipo-datos\n").unwrap();
    let environment = setup.computer.environment();
    let mut harness = Harness::builder()
        .with_size(SIZE)
        .with_pixels_per_point(1.5)
        .wgpu()
        .build_eframe(|cc| {
            App::with_environment(&cc.egui_ctx, Some(&saved), Some(root.clone()), environment)
        });
    let shot = |harness: &mut Harness<'_, App>, name: &str| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(700) {
            harness.step();
            std::thread::sleep(Duration::from_millis(30));
        }
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/capturas");
        fs::create_dir_all(&folder).unwrap();
        let picture = harness.render().unwrap();
        picture.save(folder.join(format!("{name}.png"))).unwrap();
    };
    shot(&mut harness, "vacio");
    click(&mut harness, "Nuevo agente");
    shot(&mut harness, "nuevo-agente");
    click(&mut harness, "Cancelar");
    start(&mut harness, "Revisar dependencias", None);
    setup.order("mi-workspace", "trabaja");
    start(&mut harness, "Pruebas de pago", Some("web"));
    setup.order("web", "trabaja");
    start(&mut harness, "Textos de la portada", Some("landing"));
    setup.order("landing", "pregunta");
    start(&mut harness, "Moneda en los pedidos", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    setup.order("api", "dice \u{1b}[31mrojo \u{1b}[32mverde \u{1b}[34mazul");
    setup.order(
        "api",
        r#"datos {"model":{"id":"claude-opus-5-6","display_name":"Opus 5.6"},"effort":{"level":"high"},"context_window":{"used_percentage":42}}"#,
    );
    talk(&setup, &sample(&root));
    setup.order("api", "permiso");
    let page = root.join("web/app/pedidos/page.tsx");
    let page = serde_json::json!({"file_path": page, "old_string": "  <Total valor={pedido.total} />", "new_string": "  <Total valor={pedido.total} moneda={pedido.moneda} />"});
    setup.order("api", &asks("Edit", &page));
    setup.order("mi-workspace", "termina");
    shot(&mut harness, "agente");
    click(&mut harness, "@ana");
    shot(&mut harness, "perfil");
    click(&mut harness, "@ana");
    click(&mut harness, "Todos los agentes, 2 agentes te esperan");
    shot(&mut harness, "todos");
    click(&mut harness, "mi-workspace, 2 agentes te esperan");
    click(&mut harness, "Ver dos a la vez");
    click(&mut harness, "Pruebas de pago. mi-workspace, web");
    shot(&mut harness, "dos");
    click(&mut harness, "Sacar «Pruebas de pago» de la vista");
    click(&mut harness, "Modelo Opus 5.6");
    shot(&mut harness, "ajustes");
    click(&mut harness, "Cancelar");
    click(&mut harness, "Reiniciar");
    shot(&mut harness, "reiniciar");
    click(&mut harness, "Cancelar");
    click(&mut harness, "Cerrar mi-workspace");
    shot(&mut harness, "cierre");
    click(&mut harness, "Seguir trabajando");
    setup.order("api", "falla TGxlZ2FzdGUgYWwgbMOtbWl0ZSBkZSB0dSBwbGFuLg==");
    shot(&mut harness, "cortada");
}
