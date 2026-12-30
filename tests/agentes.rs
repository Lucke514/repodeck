//! Los agentes que no son Claude Code, cada uno con un programa de mentira que responde como el
//! de verdad. El de Antigravity corre la línea de estado con el programa de RepoDeck.

mod comun;

use std::fs;
use std::path::Path;
use std::sync::{PoisonError, RwLock};
use std::time::{Duration, Instant};

use eframe::egui::Context;
use egui_kittest::Harness;
use repodeck::app::{App, Environment};
use repodeck::core::provider::Provider;
use repodeck::services::agent::{Activity, Effort, Mode, Options, Place, Session, Start};
use repodeck::services::terminal::Need;

use comun::agentes::{SAVED_ID, arguments, install, saved};
use comun::taller::Setup;
use comun::{Saved, click, contents, expect, has, wait};

/// Los ajustes personales de Antigravity están en la carpeta personal, que comparten las pruebas:
/// la que los escribe corre sin las demás de Antigravity.
static PERSONAL: RwLock<()> = RwLock::new(());

struct Agent {
    setup: Setup,
    root: std::path::PathBuf,
    environment: Environment,
    ctx: Context,
    provider: Provider,
    _personal: Option<Box<dyn std::any::Any>>,
}

impl Agent {
    fn new(provider: Provider) -> Self {
        let setup = Setup::new();
        install(&setup);
        let root = setup.workspace("ws", &["api"]);
        let environment = setup.computer.environment();
        Self {
            setup,
            root,
            environment,
            ctx: Context::default(),
            provider,
            _personal: None,
        }
    }

    fn codex() -> Self {
        Self::new(Provider::Codex)
    }

    fn antigravity() -> Self {
        let lock = PERSONAL.read().unwrap_or_else(PoisonError::into_inner);
        let mut agent = Self::new(Provider::Antigravity);
        agent._personal = Some(Box::new(lock));
        agent
    }

    /// El programa de mentira.
    fn program(&self) -> &'static str {
        match self.provider {
            Provider::Antigravity => "agy",
            _ => "codex",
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
            self.provider,
            place,
            options,
            start,
        )
        .unwrap()
    }

    fn arguments(&self) -> Vec<String> {
        arguments(&self.setup, self.program(), "api")
    }

    fn order(&self, order: &str) {
        let folder = match self.provider {
            Provider::Antigravity => "agy-api",
            _ => "api",
        };
        self.setup.order(folder, order);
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
    let codex = Agent::codex();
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

    let said = codex.arguments();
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
    let codex = Agent::codex();
    codex.flag("desconfia", "");
    let mut session = codex.open(Options::default(), prompt("moneda"));
    let waits = Activity::Waiting(Need::Trust);
    codex.until(&mut session, |session| session.activity() == waits);
    for _ in 0..20 {
        session.poll(&codex.ctx);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(session.activity(), waits);
    assert!(session.demand().is_none() && session.ask().is_none());
    assert!(!codex.setup.computer.path("respuesta-api").exists());
    session.terminal.send(b"1\r".to_vec());
    codex.until(&mut session, |session| session.activity() == Activity::Idle);
}

#[test]
fn codex_abre_sin_enviar_un_pedido_escrito_y_lo_devuelve_para_copiarlo() {
    let codex = Agent::codex();
    let mut session = codex.open(Options::default(), Start::Draft("revisa los pagos".into()));
    codex.until(&mut session, |session| session.activity() == Activity::Idle);
    assert_eq!(
        session.take_refused_draft().as_deref(),
        Some("revisa los pagos")
    );
    assert_eq!(session.take_refused_draft(), None);
    let said = codex.arguments();
    assert!(!said.iter().any(|argument| argument.contains("pagos")));
}

#[test]
fn codex_abre_una_version_antigua_y_dice_cual_hace_falta() {
    let codex = Agent::codex();
    codex.flag("antiguo", "");
    let mut session = codex.open(Options::default(), prompt("moneda"));
    codex.until(&mut session, |session| session.activity() == Activity::Cut);
    let reason = session.reason().unwrap();
    assert!(reason.contains("0.180.0"), "{reason}");
    assert!(!session.is_forgotten());
}

#[test]
fn codex_retoma_solo_con_el_identificador_de_la_conversacion_a_la_vista() {
    let codex = Agent::codex();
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
    let codex = Agent::codex();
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

fn row(provider: Provider, state: &str) -> String {
    let state = state.to_lowercase();
    format!("Moneda en los pedidos. {}, {state}, api", provider.name())
}

/// La app con la conversación guardada, ya retomada.
fn resumed(agent: &Agent, saved: &Saved) -> Harness<'static, App> {
    let mut harness = agent.setup.open_with(saved, &agent.root);
    click(&mut harness, "Retomar");
    expect(&mut harness, &row(agent.provider, "Sin actividad"));
    harness
}

#[test]
fn codex_retoma_en_la_carpeta_actual_y_su_fila_dice_lo_que_hace() {
    let codex = Agent::codex();
    let mut saved = saved(&codex.root, Provider::Codex, "es");
    let mut harness = resumed(&codex, &saved);
    let said = codex.arguments();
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
        expect(&mut harness, &row(Provider::Codex, state));
    }
    // Se dice «Terminó» mientras la persona no lo mira.
    click(&mut harness, "api. main, limpio");
    codex.order("termina");
    expect(&mut harness, &row(Provider::Codex, "Terminó"));
    click(&mut harness, &row(Provider::Codex, "Terminó"));

    // Otra conversación en la misma sesión queda guardada aparte, con su identificador.
    codex.order("nueva");
    codex.order("trabaja");
    codex.order("nombre Pagos");
    expect(&mut harness, "Pagos. Codex, trabajando, api");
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
    let codex = Agent::codex();
    let saved = saved(&codex.root, Provider::Codex, "es");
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
        codex.arguments().contains(&"gpt-b".to_owned())
    });
    assert!(applied);
    let said = codex.arguments();
    assert!(pair(&said, "-s", "workspace-write"));
    assert!(!said.iter().any(|argument| argument.contains("effort")));
}

/// Lo que la línea de estado trae de la cuenta y no puede quedar en ninguna parte.
const PRIVATE: [&str; 2] = ["persona@example.com", "plan-secreto"];

fn is_private(text: &str) -> bool {
    PRIVATE.iter().any(|secret| text.contains(secret))
}

/// El ajuste con que se abrió el `agy` de `api`.
fn settings(agy: &Agent) -> serde_json::Value {
    let said = agy.arguments();
    let at = said.iter().position(|argument| argument == "--settings");
    serde_json::from_str(&said[at.unwrap() + 1]).unwrap()
}

#[test]
fn antigravity_abre_con_el_pedido_en_la_carpeta_elegida() {
    let agy = Agent::antigravity();
    let before = contents(&agy.root);
    let options = Options {
        model: Some("gemini-4-neon-high".into()),
        effort: None,
        mode: Some(Mode::Auto),
    };
    let mut session = agy.open(options, prompt("agrega el campo moneda"));
    agy.until(&mut session, |session| session.facts().model.is_some());
    agy.until(&mut session, |session| session.activity() == Activity::Idle);
    assert_eq!(session.id().map(str::len), Some(36));
    assert_eq!(session.title(), "agrega el campo moneda");
    assert_eq!(session.facts().context, Some(42));
    assert_eq!(session.current().effort, None);
    assert_eq!(session.current().mode, Some(Mode::Auto));
    assert!(!session.has_conversation());
    assert!(!session.is_input_empty());
    assert!(!session.is_unmet());

    let said = agy.arguments();
    assert_eq!(said[0], "--no-server");
    assert!(pair(&said, "--model", "gemini-4-neon-high"));
    assert!(!said.contains(&"--effort".to_owned()));
    assert!(pair(&said, "--mode", "auto"));
    assert!(pair(&said, "-i", "agrega el campo moneda"));
    assert!(!said.iter().any(|argument| argument.contains("dangerously")));
    session.stop();
    assert_eq!(contents(&agy.root), before);
}

#[test]
fn antigravity_abre_preguntando_o_avisa_si_no_entra_en_automatico() {
    let agy = Agent::antigravity();
    let mode = |mode| Options {
        mode: Some(mode),
        ..Options::default()
    };
    let mut session = agy.open(mode(Mode::Ask), prompt("moneda"));
    agy.until(&mut session, |session| session.facts().model.is_some());
    assert!(!session.is_unmet());
    assert!(!agy.arguments().contains(&"--mode".to_owned()));
    assert_eq!(settings(&agy)["toolPermission"], "request-review");
    session.stop();

    agy.flag("sin-auto", "");
    let mut session = agy.open(mode(Mode::Auto), prompt("moneda"));
    agy.until(&mut session, |session| session.facts().model.is_some());
    assert!(session.is_unmet());
    assert_eq!(session.current().mode, Some(Mode::Ask));
}

#[test]
fn antigravity_abre_y_espera_a_la_persona_para_confiar_en_la_carpeta() {
    let agy = Agent::antigravity();
    agy.flag("desconfia", "");
    let mut session = agy.open(Options::default(), prompt("moneda"));
    let waits = Activity::Waiting(Need::Trust);
    agy.until(&mut session, |session| session.activity() == waits);
    for _ in 0..20 {
        session.poll(&agy.ctx);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(session.activity(), waits);
    assert!(session.demand().is_none() && session.ask().is_none());
    assert!(!agy.setup.computer.path("respuesta-agy-api").exists());
    session.terminal.send(b"1\r".to_vec());
    agy.until(&mut session, |session| session.activity() == Activity::Idle);
}

#[test]
fn antigravity_abre_sin_enviar_un_pedido_escrito_y_lo_devuelve_para_copiarlo() {
    let agy = Agent::antigravity();
    let mut session = agy.open(Options::default(), Start::Draft("revisa los pagos".into()));
    agy.until(&mut session, |session| session.activity() == Activity::Idle);
    assert_eq!(
        session.take_refused_draft().as_deref(),
        Some("revisa los pagos")
    );
    assert_eq!(session.take_refused_draft(), None);
    let said = agy.arguments();
    assert!(!said.iter().any(|argument| argument.contains("pagos")));
}

#[test]
fn antigravity_abre_una_version_antigua_y_dice_cual_hace_falta() {
    let agy = Agent::antigravity();
    agy.flag("antiguo", "");
    let mut session = agy.open(Options::default(), prompt("moneda"));
    agy.until(&mut session, |session| session.activity() == Activity::Cut);
    let reason = session.reason().unwrap();
    assert!(
        reason.contains("Antigravity") && reason.contains("1.6.4"),
        "{reason}"
    );
    assert!(!session.is_forgotten());
}

#[test]
fn antigravity_abre_sin_dejar_el_correo_en_ninguna_parte() {
    let agy = Agent::antigravity();
    let mut session = agy.open(Options::default(), prompt("moneda"));
    agy.until(&mut session, |session| session.facts().model.is_some());

    let command = settings(&agy)["statusLine"]["command"].clone();
    let command = command.as_str().unwrap();
    let file = command.split("status '").nth(1).unwrap();
    let folder = Path::new(file.split('\'').next().unwrap())
        .parent()
        .unwrap();
    let kept = contents(folder);
    assert_eq!(kept.len(), 1);
    for text in kept.values() {
        let text = String::from_utf8_lossy(text);
        assert!(!is_private(&text), "{text}");
    }
    let shown = format!(
        "{} {:?} {:?}",
        session.title(),
        session.facts(),
        session.reason()
    );
    assert!(!is_private(&shown), "{shown}");

    let folder = folder.to_owned();
    drop(session);
    assert!(wait(|| !folder.exists()));
}

#[test]
fn antigravity_abre_y_la_linea_de_estado_de_la_persona_sigue_funcionando() {
    let lock = PERSONAL.write().unwrap_or_else(PoisonError::into_inner);
    let agy = Agent::new(Provider::Antigravity);
    let seen = agy.setup.computer.path("suya");
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
    let personal = home.join(".gemini/antigravity-cli/settings.json");
    fs::create_dir_all(personal.parent().unwrap()).unwrap();

    for enabled in [true, false] {
        let line = serde_json::json!({
            "command": format!("cat > '{}'", path(&seen)), "padding": 2, "enabled": enabled,
        });
        let text = serde_json::json!({ "statusLine": line }).to_string();
        fs::write(&personal, &text).unwrap();
        let _ = fs::remove_file(&seen);

        let mut session = agy.open(Options::default(), prompt("moneda"));
        agy.until(&mut session, |session| session.facts().model.is_some());
        let line = settings(&agy)["statusLine"].clone();
        if enabled {
            // La suya recibe todo lo que entrega Antigravity, tal cual.
            assert!(wait(|| {
                fs::read_to_string(&seen)
                    .is_ok_and(|seen| PRIVATE.map(|it| seen.contains(it)) == [true; 2])
            }));
            assert_eq!(line["padding"], 2);
        } else {
            assert_eq!(line["stack_with_default"], true);
            assert!(!seen.exists());
        }
        assert_eq!(fs::read_to_string(&personal).unwrap(), text);
        session.stop();
    }
    fs::remove_file(&personal).unwrap();
    drop(lock);
}

#[test]
fn antigravity_abre_junto_a_codex_sin_mezclar_estado_ni_conversacion() {
    let agy = Agent::antigravity();
    let codex = Agent {
        setup: Setup::new(),
        provider: Provider::Codex,
        root: agy.root.clone(),
        environment: agy.setup.computer.environment(),
        ctx: agy.ctx.clone(),
        _personal: None,
    };
    let mut first = agy.open(Options::default(), prompt("moneda"));
    let mut second = codex.open(Options::default(), prompt("pagos"));
    agy.until(&mut first, |session| session.id().is_some());
    codex.until(&mut second, |session| {
        session.id().is_some() && session.activity() == Activity::Idle
    });
    let ids = [first.id(), second.id()].map(|id| id.unwrap().to_owned());
    assert_ne!(ids[0], ids[1]);

    agy.order("permiso");
    agy.setup.order("api", "trabaja");
    let waits = Activity::Waiting(Need::Permission);
    agy.until(&mut first, |session| session.activity() == waits);
    codex.until(&mut second, |session| {
        session.activity() == Activity::Working
    });
    first.poll(&agy.ctx);
    assert_eq!(first.activity(), waits);
    assert_eq!([first.id(), second.id()], [Some(&*ids[0]), Some(&*ids[1])]);
    assert_eq!(first.title(), "moneda");
    assert!(second.title().starts_with("pagos"));
}

#[test]
fn antigravity_retoma_solo_con_el_identificador_de_la_conversacion_a_la_vista() {
    let agy = Agent::antigravity();
    let mut first = agy.open(Options::default(), prompt(""));
    // Antes de la primera no hay conversación que retomar.
    agy.until(&mut first, |session| session.facts().model.is_some());
    assert_eq!((first.id(), first.title()), (None, ""));
    agy.order("trabaja");
    agy.until(&mut first, Session::can_resume);
    let id = first.id().unwrap().to_owned();

    agy.order("nueva");
    agy.until(&mut first, |session| {
        session.id().is_some_and(|new| new != id)
    });
    assert!(!first.can_resume());
    assert_eq!(first.title(), "");
}

#[test]
fn antigravity_retoma_una_perdida_sin_confundirla_con_otro_error() {
    let agy = Agent::antigravity();
    agy.flag("falla", "model \"x\" not found");
    let mut failed = agy.open(Options::default(), resume(SAVED_ID));
    agy.until(&mut failed, |session| session.activity() == Activity::Cut);
    assert!(!failed.is_forgotten());
    fs::remove_file(agy.setup.computer.path("falla")).unwrap();

    // El de verdad no termina: avisa y sigue abierto con una conversación nueva.
    agy.flag("perdida", "");
    let mut session = agy.open(Options::default(), resume(SAVED_ID));
    agy.until(&mut session, Session::is_forgotten);
    for _ in 0..20 {
        session.poll(&agy.ctx);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(session.activity(), Activity::Cut);
    assert!(!session.terminal.is_running());
    assert_eq!(session.id(), Some(SAVED_ID));
    assert_eq!(session.title(), "Moneda");

    // Empezar de nuevo abre una conversación sin retomar la perdida.
    session.start_over();
    agy.until(&mut session, |session| session.facts().model.is_some());
    assert!(!session.is_forgotten());
    assert!(!agy.arguments().contains(&SAVED_ID.to_owned()));
}

#[test]
fn antigravity_retoma_sin_dar_por_perdida_por_lo_que_se_escribe_despues() {
    let agy = Agent::antigravity();
    let mut session = agy.open(Options::default(), resume(SAVED_ID));
    agy.until(&mut session, |session| session.facts().session.is_some());
    let lost = format!("warning: conversation \"{SAVED_ID}\" not found\r");
    session.terminal.send(lost.into_bytes());
    agy.until(&mut session, |session| {
        session.terminal.text().contains("not found")
    });
    session.poll(&agy.ctx);
    assert!(!session.is_forgotten());
    assert!(session.terminal.is_running());
}

#[test]
fn antigravity_abre_y_pide_iniciar_sesion_solo_si_dura() {
    let agy = Agent::antigravity();
    let waits = Activity::Waiting(Need::SignIn);
    let mut session = agy.open(Options::default(), prompt("moneda"));
    let shown = wait(|| {
        session.poll(&agy.ctx);
        assert_ne!(session.activity(), waits);
        session.activity() == Activity::Idle && session.facts().model.is_some()
    });
    assert!(shown);

    let asked = Instant::now();
    agy.order("acceso");
    agy.until(&mut session, |session| session.activity() == waits);
    assert!(asked.elapsed() >= Duration::from_secs(1));
}

#[test]
fn antigravity_retoma_en_la_carpeta_actual_y_su_fila_dice_lo_que_hace() {
    let agy = Agent::antigravity();
    let mut saved = saved(&agy.root, Provider::Antigravity, "es");
    let mut harness = resumed(&agy, &saved);
    let said = agy.arguments();
    assert_eq!(said[0], "--no-server");
    assert!(pair(&said, "--conversation", SAVED_ID));
    // Se ve su terminal, sin otra vista que elegir.
    assert!(!has(&harness, "Conversación"));

    for (order, state) in [
        ("trabaja", "Trabajando"),
        ("permiso", "Pide permiso"),
        ("trabaja", "Trabajando"),
    ] {
        agy.order(order);
        expect(&mut harness, &row(Provider::Antigravity, state));
    }
    // Se dice «Terminó» mientras la persona no lo mira.
    click(&mut harness, "api. main, limpio");
    agy.order("termina");
    expect(&mut harness, &row(Provider::Antigravity, "Terminó"));
    click(&mut harness, &row(Provider::Antigravity, "Terminó"));

    // Otra conversación en la misma sesión queda guardada aparte, con su identificador.
    agy.order("nueva");
    agy.order("trabaja");
    agy.order("nombre Pagos");
    expect(&mut harness, "Pagos. Antigravity, trabajando, api");
    let noted = wait(|| {
        harness.step();
        eframe::App::save(harness.state_mut(), &mut saved);
        let dump = saved.dump();
        dump.contains("Pagos") && dump.contains(SAVED_ID)
    });
    assert!(noted, "{}", saved.dump());
    let dump = saved.dump();
    assert_eq!(dump.matches("antigravity").count(), 2, "{dump}");
    assert!(!is_private(&dump), "{dump}");
    let data = agy.setup.computer.path("datos");
    if data.exists() {
        for text in contents(&data).values() {
            assert!(!is_private(&String::from_utf8_lossy(text)));
        }
    }
}

#[test]
fn antigravity_retoma_con_los_permisos_que_se_eligen() {
    let agy = Agent::antigravity();
    let saved = saved(&agy.root, Provider::Antigravity, "es");
    let mut harness = resumed(&agy, &saved);
    click(&mut harness, "Modelo Gemini Neon (Low)");
    expect(&mut harness, "Gemini Neon (High)");
    // El esfuerzo va en el modelo: no se ofrece aparte.
    assert!(!has(&harness, "Esfuerzo") && !has(&harness, "Alto"));
    click(&mut harness, "Gemini Neon (High)");
    click(&mut harness, "Acepta ediciones");
    expect(
        &mut harness,
        "Edita sin preguntar. Lo demás, según tus ajustes de Antigravity.",
    );
    click(&mut harness, "Aplicar");
    let applied = wait(|| {
        harness.step();
        pair(&agy.arguments(), "--mode", "accept-edits")
    });
    assert!(applied, "{:?}", agy.arguments());
    let said = agy.arguments();
    assert!(pair(&said, "--conversation", SAVED_ID));
    assert!(pair(&said, "--model", "gemini-4-neon-high"));
    assert!(!said.contains(&"--effort".to_owned()));
}
