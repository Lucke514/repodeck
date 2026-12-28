//! Los agentes que no son Claude Code, cada uno con un programa de mentira que responde como el
//! de verdad.

mod comun;

use std::fs;
use std::path::Path;

use eframe::egui::Context;
use egui_kittest::Harness;
use repodeck::app::{App, Environment};
use repodeck::core::provider::Provider;
use repodeck::services::agent::{Activity, Effort, Mode, Options, Place, Session, Start};
use repodeck::services::terminal::Need;

use comun::agentes::{arguments, install};
use comun::taller::Setup;
use comun::{Saved, click, contents, expect, has, wait};

/// El que guarda la prueba de retomar.
const SAVED_ID: &str = "01a2beae-0d9b-7573-aafc-f7f91901d0ad";

struct Codex {
    setup: Setup,
    root: std::path::PathBuf,
    environment: Environment,
    ctx: Context,
}

impl Codex {
    fn new() -> Self {
        let setup = Setup::new();
        install(&setup);
        let root = setup.workspace("ws", &["api"]);
        let environment = setup.computer.environment();
        Self {
            setup,
            root,
            environment,
            ctx: Context::default(),
        }
    }

    /// Una sesión en `api`, sin ventana.
    fn open(&self, options: Options, start: Start) -> Session {
        let place = Place {
            root: self.root.clone(),
            cwd: self.root.join("api"),
        };
        let (tools, guard) = (&self.environment.tools, &self.environment.guard);
        Session::open(
            &self.ctx,
            tools,
            guard,
            Provider::Codex,
            place,
            options,
            start,
        )
        .unwrap()
    }

    fn order(&self, order: &str) {
        self.setup.order("api", order);
    }

    fn flag(&self, name: &str, text: &str) {
        fs::write(self.setup.computer.path(name), text).unwrap();
    }

    fn until(&self, session: &mut Session, done: impl Fn(&Session) -> bool) {
        let ready = wait(|| {
            session.poll(&self.ctx);
            done(session)
        });
        assert!(
            ready,
            "{:?} «{}» {}",
            session.activity(),
            session.title(),
            session.terminal.text()
        );
    }
}

fn prompt(text: &str) -> Start {
    Start::New(text.into())
}

fn resume(id: &str) -> Start {
    Start::Resume {
        id: id.into(),
        title: "Moneda".into(),
        prompt: String::new(),
    }
}

fn pair(arguments: &[String], flag: &str, value: &str) -> bool {
    arguments
        .windows(2)
        .any(|pair| pair[0] == flag && pair[1] == value)
}

fn path(dir: &Path) -> String {
    dir.display().to_string()
}

#[test]
fn codex_abre_con_el_pedido_en_la_carpeta_elegida() {
    let codex = Codex::new();
    let before = contents(&codex.root);
    let options = Options {
        model: Some("gpt-a".into()),
        effort: Some(Effort::High),
        mode: Some(Mode::Auto),
    };
    let mut session = codex.open(options, prompt("agrega el campo moneda"));
    codex.until(&mut session, |session| session.activity() == Activity::Idle);
    codex.until(&mut session, |session| session.id().is_some());
    // Los dos títulos llegaron juntos: se aprendió el identificador y el nombre.
    codex.until(&mut session, |session| {
        session.title() == "agrega el campo moneda | ..."
    });
    assert_eq!(session.id().map(str::len), Some(36));
    assert!(!session.has_conversation());
    assert!(!session.is_input_empty());
    assert!(!session.is_unmet());

    let said = arguments(&codex.setup, "api");
    assert_eq!(said[0], "--no-daemon");
    assert!(pair(&said, "-C", &path(&codex.root.join("api"))));
    assert!(pair(&said, "-m", "gpt-a"));
    assert!(pair(&said, "-c", "model_reasoning_effort=\"high\""));
    assert!(said.contains(&"--approve-for-me".to_owned()));
    assert!(pair(&said, "--", "agrega el campo moneda"));
    assert!(!said.iter().any(|argument| argument.contains("danger")));
    session.stop();
    assert_eq!(contents(&codex.root), before);
}

#[test]
fn codex_abre_y_espera_a_la_persona_para_confiar_en_la_carpeta() {
    let codex = Codex::new();
    codex.flag("desconfia", "");
    let mut session = codex.open(Options::default(), prompt("moneda"));
    let waits = Activity::Waiting(Need::Permission);
    codex.until(&mut session, |session| session.activity() == waits);
    for _ in 0..20 {
        session.poll(&codex.ctx);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(session.activity(), waits);
    assert!(session.demand().is_none() && session.ask().is_none());
    assert!(!codex.setup.computer.path("respuesta-api").exists());
    session.terminal.send(b"1\r".to_vec());
    codex.until(&mut session, |session| session.activity() == Activity::Idle);
}

#[test]
fn codex_abre_sin_enviar_un_pedido_escrito_y_lo_devuelve_para_copiarlo() {
    let codex = Codex::new();
    let mut session = codex.open(Options::default(), Start::Draft("revisa los pagos".into()));
    codex.until(&mut session, |session| session.activity() == Activity::Idle);
    assert_eq!(
        session.take_refused_draft().as_deref(),
        Some("revisa los pagos")
    );
    assert_eq!(session.take_refused_draft(), None);
    let said = arguments(&codex.setup, "api");
    assert!(!said.iter().any(|argument| argument.contains("pagos")));
}

#[test]
fn codex_abre_una_version_antigua_y_dice_cual_hace_falta() {
    let codex = Codex::new();
    codex.flag("antiguo", "");
    let mut session = codex.open(Options::default(), prompt("moneda"));
    codex.until(&mut session, |session| session.activity() == Activity::Cut);
    let reason = session.reason().unwrap();
    assert!(reason.contains("0.180.0"), "{reason}");
    assert!(!session.is_forgotten());
}

#[test]
fn codex_retoma_solo_con_el_identificador_de_la_conversacion_a_la_vista() {
    let codex = Codex::new();
    let mut first = codex.open(Options::default(), prompt(""));
    codex.until(&mut first, |session| session.id().is_some());
    let id = first.id().unwrap().to_owned();
    // Sin nombre ni pedido, el identificador no se muestra.
    assert_eq!(first.title(), "");

    let mut second = codex.open(Options::default(), prompt("pagos"));
    codex.until(&mut second, |session| session.id().is_some());
    assert_ne!(second.id(), Some(&*id));
    second.stop();

    codex.order("nueva");
    codex.until(&mut first, |session| {
        session.id().is_some_and(|new| new != id)
    });
    codex.order("otra Pagos | en web");
    codex.until(&mut first, |session| session.title() == "Pagos | en web");
    assert_eq!(first.id(), None);
    codex.order("trabaja");
    codex.until(&mut first, |session| {
        session.activity() == Activity::Working
    });
    assert!(!first.can_resume());
}

#[test]
fn codex_retoma_una_perdida_sin_confundirla_con_otro_error() {
    let codex = Codex::new();
    for (message, forgotten) in [
        ("No saved session found with ID", true),
        ("Failed to load configuration", false),
    ] {
        codex.flag("falla", message);
        let mut session = codex.open(Options::default(), resume(SAVED_ID));
        codex.until(&mut session, |session| session.activity() == Activity::Cut);
        assert_eq!(session.is_forgotten(), forgotten, "{message}");
    }
}

/// Las de Claude Code y las de Codex, como quedan guardadas.
fn saved(root: &Path) -> Saved {
    let mut saved = Saved::with_language("es");
    let conversation = serde_json::json!({
        "id": SAVED_ID, "title": "Moneda", "workspace": root, "folder": root.join("api"),
        "branch": null, "date": 9, "provider": "codex",
    });
    eframe::set_value(
        &mut saved,
        "agent_conversations",
        &vec![conversation.to_string()],
    );
    saved
}

fn row(state: &str) -> String {
    format!("Moneda en los pedidos. {state}, api")
}

/// La app con la conversación guardada, ya retomada.
fn resumed(codex: &Codex, saved: &Saved) -> Harness<'static, App> {
    let mut harness = codex.setup.open_with(saved, &codex.root);
    click(&mut harness, "Retomar");
    expect(&mut harness, &row("Sin actividad"));
    harness
}

#[test]
fn codex_retoma_en_la_carpeta_actual_y_su_fila_dice_lo_que_hace() {
    let codex = Codex::new();
    let mut saved = saved(&codex.root);
    let mut harness = resumed(&codex, &saved);
    let said = arguments(&codex.setup, "api");
    assert_eq!(said[0], "resume");
    assert!(pair(&said, "-C", &path(&codex.root.join("api"))));
    assert_eq!(said.last().map(String::as_str), Some(SAVED_ID));
    // Se ve su terminal, sin otra vista que elegir.
    assert!(!has(&harness, "Conversación"));

    for (order, state) in [
        ("trabaja", "Trabajando"),
        ("permiso", "Pide permiso"),
        ("trabaja", "Trabajando"),
    ] {
        codex.order(order);
        expect(&mut harness, &row(state));
    }
    // Se dice «Terminó» mientras la persona no lo mira.
    click(&mut harness, "api. main, limpio");
    codex.order("termina");
    expect(&mut harness, &row("Terminó"));
    click(&mut harness, &row("Terminó"));

    // Otra conversación en la misma sesión queda guardada aparte, con su identificador.
    codex.order("nueva");
    codex.order("trabaja");
    codex.order("nombre Pagos");
    expect(&mut harness, "Pagos. Trabajando, api");
    let noted = wait(|| {
        harness.step();
        eframe::App::save(harness.state_mut(), &mut saved);
        let dump = saved.dump();
        dump.contains("Pagos") && dump.contains(SAVED_ID)
    });
    assert!(noted, "{}", saved.dump());
    assert_eq!(saved.dump().matches("-0d9b-7573-aafc-").count(), 2);
}

#[test]
fn codex_retoma_con_los_modelos_y_permisos_que_se_eligen() {
    let codex = Codex::new();
    let saved = saved(&codex.root);
    let mut harness = resumed(&codex, &saved);
    click(&mut harness, "Modelo de siempre");
    expect(&mut harness, "GPT A");
    assert!(!has(&harness, "Oculto") && !has(&harness, "Planifica"));
    click(&mut harness, "GPT A");
    click(&mut harness, "Alto");
    // Uno que no acepta ese esfuerzo lo borra.
    click(&mut harness, "GPT B");
    click(&mut harness, "Acepta ediciones");
    expect(
        &mut harness,
        "Edita y corre comandos dentro de la carpeta sin preguntar. Para salir de ella, te pide permiso.",
    );
    click(&mut harness, "Aplicar");
    let applied = wait(|| {
        harness.step();
        arguments(&codex.setup, "api").contains(&"gpt-b".to_owned())
    });
    assert!(applied);
    let said = arguments(&codex.setup, "api");
    assert!(pair(&said, "-s", "workspace-write"));
    assert!(!said.iter().any(|argument| argument.contains("effort")));
}
