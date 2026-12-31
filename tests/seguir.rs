//! Pasar el trabajo de un agente a otro, con un `claude`, un `codex` y un `agy` de mentira.

mod comun;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{Event, Key, Modifiers, accesskit::Role, accesskit::Toggled};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;
use repodeck::core::provider::Provider;

use comun::agentes::{arguments, install, opened, saved};
use comun::reglas::real_git;
use comun::taller::{Setup, sample, talk};
use comun::{
    Saved, choose, claude_row, click, expect, git, has, on_screen, reach, start_agent, wait,
};

const TITLE: &str = "Seguir con otro agente";
const JOB: &str = "Moneda en los pedidos";

struct Work {
    setup: Setup,
    root: PathBuf,
    harness: Harness<'static, App>,
}

impl Work {
    fn new() -> Self {
        Self::with(|_, _| Saved::with_language("es"))
    }

    fn with(saved: impl FnOnce(&Setup, &Path) -> Saved) -> Self {
        let setup = Setup::new();
        install(&setup);
        let root = setup.workspace("ws", &["api", "web"]);
        let saved = saved(&setup, &root);
        let harness = setup.open_with(&saved, &root);
        Self {
            setup,
            root,
            harness,
        }
    }

    /// Un Claude Code en `api` con este pedido, y ya respondido.
    fn claude(prompt: &str) -> Self {
        let mut work = Self::new();
        work.start_claude(prompt);
        work.answered(prompt);
        work
    }

    /// Lo que Claude Code guarda de la conversación.
    fn answered(&mut self, prompt: &str) {
        let lines = [
            serde_json::json!({"type": "user", "message": {"content": prompt}}),
            serde_json::json!({"type": "assistant", "message": {"content": [
                {"type": "text", "text": "Voy en eso."}]}}),
        ];
        talk(&self.setup, &lines);
        self.expect("Voy en eso.");
    }

    fn start_claude(&mut self, prompt: &str) {
        start_agent(&mut self.harness, prompt, Some("api"));
        self.setup.arguments(&mut self.harness, "api", 1);
        expect(&mut self.harness, "Reiniciar");
    }

    /// Abre la ventana desde «Reiniciar», y espera a que el mensaje esté armado.
    fn ask(&mut self) {
        self.open_window();
        self.written();
    }

    fn open_window(&mut self) {
        click(&mut self.harness, "Reiniciar");
        click(&mut self.harness, "Con otro agente");
        click(&mut self.harness, "Continuar");
        expect(&mut self.harness, TITLE);
    }

    /// Espera a que se sepa de los agentes y de los cambios.
    fn written(&mut self) {
        let ready = wait(|| {
            self.harness.step();
            let checking = ["Claude Code", "Codex", "Antigravity"]
                .iter()
                .any(|name| has(&self.harness, &format!("{name}, Comprobando")));
            let field = self
                .field()
                .map(|field| field.accesskit_node().is_disabled());
            !checking && field != Some(true)
        });
        assert!(ready, "{:#?}", on_screen(&self.harness));
        self.harness.run_steps(5);
    }

    /// El campo del mensaje, si está a la vista.
    fn field(&self) -> Option<egui_kittest::Node<'_>> {
        let mut fields = self.harness.query_all_by_role(Role::MultilineTextInput);
        fields.find(|field| {
            let label = field.accesskit_node().label();
            label.is_some_and(|label| label.starts_with("Lo que recibe"))
        })
    }

    fn message(&self) -> String {
        self.field().unwrap().accesskit_node().value().unwrap()
    }

    /// Cambia el mensaje por este.
    fn write(&mut self, text: &str) {
        self.field().unwrap().focus();
        self.harness.run_steps(2);
        self.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        self.harness.key_press(Key::Backspace);
        self.harness.run_steps(2);
        if !text.is_empty() {
            self.field().unwrap().type_text(text);
            self.harness.run_steps(2);
        }
    }

    fn expect(&mut self, text: &str) {
        expect(&mut self.harness, text);
    }

    /// Pulsa Ctrl+Enter en el próximo cuadro, sin uno antes solo para las teclas.
    fn confirm_next_frame(&mut self) {
        self.harness.input_mut().events.push(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        });
    }

    fn has(&self, text: &str) -> bool {
        has(&self.harness, text)
    }

    fn click(&mut self, text: &str) {
        click(&mut self.harness, text);
    }

    fn order(&self, folder: &str, order: &str) {
        self.setup.order(folder, order);
    }

    /// El pedido con que se abrió Codex en `folder`.
    fn sent(&mut self, folder: &str) -> String {
        let said = opened(&mut self.harness, &self.setup, "codex", folder);
        let at = said.iter().position(|it| it == "--").expect("sin pedido");
        said[at + 1..].join("\n")
    }

    fn codex_opened(&self) -> usize {
        let log = self.setup.computer.path("opened-codex");
        fs::read_to_string(log).map_or(0, |log| log.lines().count())
    }

    /// Claude Code avisa que llegó a su límite y queda cortado.
    fn reach_limit(&mut self) {
        let event = serde_json::json!({"hook_event_name": "StopFailure", "error": "rate_limit"});
        self.order("api", "trabaja");
        self.order("api", &format!("avisa {event}"));
        let answer = self.setup.computer.path("respuesta-api");
        assert!(wait(|| {
            self.harness.step();
            answer.exists()
        }));
        self.order("api", "falla c2luIGN1cG8=");
        self.expect(&claude_row(JOB, "Llegó a su límite, api"));
    }

    /// El agente a la vista tarda `seconds` en cerrarse, y deja `cerrado` al terminar.
    fn slow_to_close(&mut self, seconds: u64) -> PathBuf {
        let closed = self.setup.computer.path("cerrado");
        let trap = format!(
            "corre trap 'sleep {seconds}; : > {}; exit' HUP",
            closed.display()
        );
        self.order("api", &trap);
        let done = self.setup.computer.path("salida-api");
        assert!(wait(|| done.exists()));
        closed
    }

    fn is_on(&self, card: &str) -> bool {
        let node = self.harness.get_by_label(card);
        node.accesskit_node().toggled() == Some(Toggled::True)
    }

    fn is_disabled(&self, label: &str) -> bool {
        let node = self.harness.get_all_by_label(label).last().unwrap();
        node.accesskit_node().is_disabled()
    }
}

#[test]
fn seguir_recomienda_sin_contar_el_que_se_deja_y_no_abre_nada_solo() {
    // Codex es el último que se usó en `api`.
    let mut work = Work::with(|_, root| saved(root, Provider::Codex, "es"));
    click(&mut work.harness, "Nuevo agente");
    work.expect("¿Qué quieres que haga?");
    work.harness.run_steps(3);
    let prompt = work
        .harness
        .get_all_by_role(Role::MultilineTextInput)
        .last()
        .unwrap();
    prompt.type_text(JOB);
    choose(&mut work.harness, "Dónde trabaja", "api");
    reach(&mut work.harness, "Claude Code, Listo");
    work.harness
        .get_all_by_label("Empezar")
        .last()
        .unwrap()
        .click();
    work.setup.arguments(&mut work.harness, "api", 1);
    work.answered(JOB);
    work.ask();
    assert!(work.is_on("Codex, Recomendado"));
    work.expect("Es el último que usaste en api, después de Claude Code.");
    assert!(work.is_disabled("Claude Code, En uso"));
    assert!(!work.is_disabled("Antigravity, Listo"));
    work.expect("Moneda en los pedidos, en api, rama main");
    work.expect("Seguir con Codex");
    for _ in 0..20 {
        work.harness.step();
    }
    assert_eq!(work.codex_opened(), 0);
}

#[test]
fn seguir_no_recomienda_el_que_llego_a_su_limite_pero_deja_elegirlo() {
    let mut work = Work::new();
    start_agent(&mut work.harness, "pagos", Some("web"));
    work.setup.arguments(&mut work.harness, "web", 1);
    click(&mut work.harness, "Nuevo agente");
    work.expect("¿Qué quieres que haga?");
    reach(&mut work.harness, "Codex, Listo");
    work.harness
        .get_all_by_label("Empezar")
        .last()
        .unwrap()
        .click();
    opened(&mut work.harness, &work.setup, "codex", "ws");
    work.order("ws", "limite");
    work.expect("pagos. Claude Code, sin actividad, web");
    work.start_claude(JOB);
    work.answered(JOB);
    work.reach_limit();
    work.ask();
    assert!(work.is_on("Antigravity, Recomendado"));
    work.expect("Es el primero disponible.");
    assert!(work.is_disabled("Claude Code, Llegó a su límite"));
    assert!(!work.is_disabled("Codex, Llegó a su límite"));
    work.click("Codex, Llegó a su límite");
    assert!(work.is_on("Codex, Llegó a su límite"));
    work.expect("Elegiste Codex.");
    work.expect("Seguir con Codex");
    // La intro dice por qué no terminó.
    let message = work.message();
    assert!(
        message.starts_with(
            "Sigue un trabajo que empezó Claude Code y que no terminó porque llegó a su límite."
        ),
        "{message}"
    );
}

#[test]
fn seguir_arma_el_mensaje_con_los_pedidos_la_respuesta_y_los_archivos() {
    let mut work = Work::new();
    work.start_claude(JOB);
    let root = work.root.clone();
    let mut lines = sample(&root);
    lines.push(
        serde_json::json!({"type": "assistant", "message": {"content": [
        {"type": "text", "text": "Falta validar la moneda."}]}}),
    );
    talk(&work.setup, &lines);
    work.expect("Falta validar la moneda.");
    fs::write(root.join("api/moneda.sql"), "contenido secreto").unwrap();
    fs::write(root.join("web/pagina.tsx"), "x").unwrap();
    work.ask();
    let message = work.message();
    for part in [
        "Sigue un trabajo que empezó Claude Code.",
        "1. Agrega el campo «moneda» a los pedidos en api y muéstralo en web",
        "Lo último que respondió Claude Code:",
        "Falta validar la moneda.",
        "Cambios sin commit en api, rama main:",
        "- moneda.sql",
        "Revisa esos cambios antes de seguir y no los deshagas.",
    ] {
        assert!(message.contains(part), "{part}: {message}");
    }
    assert!(!message.contains("secreto") && !message.contains("pagina.tsx"));
    work.expect(
        "Sale de tu conversación con Claude Code y se envía a Codex. Revisa que no lleve nada \
         privado.",
    );
}

#[test]
fn seguir_de_todo_el_workspace_trae_los_archivos_de_cada_repo() {
    let mut work = Work::new();
    start_agent(&mut work.harness, JOB, None);
    work.setup.arguments(&mut work.harness, "ws", 1);
    fs::write(work.root.join("api/uno.txt"), "x").unwrap();
    fs::write(work.root.join("web/dos.txt"), "x").unwrap();
    work.ask();
    let message = work.message();
    assert!(
        message.contains("Cambios sin commit en api, rama main:\n- uno.txt"),
        "{message}"
    );
    assert!(
        message.contains("Cambios sin commit en web, rama main:\n- dos.txt"),
        "{message}"
    );
    work.expect("Moneda en los pedidos, en todo el workspace");
}

#[test]
fn seguir_desde_codex_trae_el_primer_pedido_y_dice_que_falta_lo_demas() {
    let mut work = Work::new();
    click(&mut work.harness, "Nuevo agente");
    work.expect("¿Qué quieres que haga?");
    work.harness.run_steps(3);
    let prompt = work
        .harness
        .get_all_by_role(Role::MultilineTextInput)
        .last()
        .unwrap();
    prompt.type_text(JOB);
    reach(&mut work.harness, "Codex, Listo");
    work.harness
        .get_all_by_label("Empezar")
        .last()
        .unwrap()
        .click();
    opened(&mut work.harness, &work.setup, "codex", "ws");
    work.ask();
    let message = work.message();
    assert!(
        message.contains("Sigue un trabajo que empezó Codex."),
        "{message}"
    );
    assert!(message.contains(JOB), "{message}");
    work.expect("RepoDeck no lee la conversación de Codex. Agrega lo que falte.");
    work.expect(
        "Sale de tu primer pedido y se envía a Claude Code. Revisa que no lleve nada privado.",
    );
}

#[test]
fn seguir_envia_lo_editado_aunque_despues_se_cambie_de_agente() {
    let mut work = Work::claude(JOB);
    fs::write(work.root.join("api/borrado.txt"), "x").unwrap();
    work.ask();
    assert!(work.message().contains("borrado.txt"));
    work.write("Solo esto");
    work.click("Antigravity, Listo");
    assert_eq!(work.message(), "Solo esto");
    work.click("Codex, Recomendado");
    assert_eq!(work.message(), "Solo esto");
    assert_eq!(work.codex_opened(), 0);
    work.click("Seguir con Codex");
    assert_eq!(work.sent("api"), "Solo esto");
}

#[test]
fn seguir_abre_el_otro_en_el_mismo_lugar_con_el_nombre_del_trabajo() {
    let mut work = Work::claude(JOB);
    start_agent(&mut work.harness, "pagos", Some("web"));
    work.setup.arguments(&mut work.harness, "web", 1);
    let first = claude_row(JOB, "Sin actividad, api");
    work.click(&first);
    work.ask();
    work.write("Otra primera línea");
    work.click("Seguir con Codex");
    assert_eq!(work.sent("api"), "Otra primera línea");
    let said = arguments(&work.setup, "codex", "api");
    // Los ajustes parten como en «Nuevo agente».
    assert!(!said.contains(&"-m".to_owned()), "{said:?}");
    let row = format!("{JOB}. Codex, sin actividad, api");
    work.expect(&row);
    assert!(!work.has(&first));
    let at = |work: &Work, label: &str| work.harness.get_by_label(label).rect().top();
    assert!(at(&work, &row) < at(&work, "pagos. Claude Code, sin actividad, web"));

    // Las dos conversaciones quedan guardadas, cada una con su agente.
    let mut saved = Saved::with_language("es");
    let noted = wait(|| {
        work.harness.step();
        eframe::App::save(work.harness.state_mut(), &mut saved);
        let dump = saved.dump();
        dump.matches(JOB).count() == 2 && dump.contains("Claude") && dump.contains("codex")
    });
    assert!(noted, "{}", saved.dump());

    // El nombre que le ponga después el programa manda.
    work.order("api", "nombre Pagos");
    work.expect("Pagos. Codex, sin actividad, api");
}

#[test]
fn seguir_no_abre_el_otro_hasta_que_el_anterior_termina() {
    let mut work = Work::claude(JOB);
    let closed = work.slow_to_close(2);
    work.ask();
    work.click("Seguir con Codex");
    work.expect(&claude_row(JOB, "Volviendo a abrir, api"));
    let started = wait(|| {
        work.harness.step();
        let opened = work.codex_opened() > 0;
        assert!(!opened || closed.exists(), "corren los dos a la vez");
        opened
    });
    assert!(started, "no se abrió Codex");
}

#[test]
fn seguir_no_abre_el_otro_si_el_anterior_no_termina_y_al_reintentar_lo_espera() {
    let mut work = Work::claude(JOB);
    let closed = work.slow_to_close(8);
    work.ask();
    work.write("Sigue esto");
    let asked = Instant::now();
    work.click("Seguir con Codex");
    let failed = "No se pudo abrir Codex. La conversación con Claude Code no se puede retomar.";
    let saved = "No se pudo abrir Codex. La conversación con Claude Code está guardada y la \
                 puedes retomar.";
    let shown = wait(|| {
        work.harness.step();
        work.has(failed) || work.has(saved)
    });
    assert!(shown, "{:#?}", on_screen(&work.harness));
    assert!(asked.elapsed() >= Duration::from_secs(4));
    assert!(!closed.exists() && work.codex_opened() == 0);
    assert!(work.has("El programa anterior no termina de cerrarse. Inténtalo de nuevo."));
    assert_eq!(work.message(), "Sigue esto");
    work.click("Reintentar");
    let started = wait(|| {
        work.harness.step();
        let opened = work.codex_opened() > 0;
        assert!(!opened || closed.exists(), "corren los dos a la vez");
        opened
    });
    assert!(started, "no se abrió Codex");
    assert_eq!(work.sent("api"), "Sigue esto");
}

/// Confirma con un Codex que no se puede abrir, y revisa que todo quede para reintentar.
fn fails(breaks: impl FnOnce(&Setup), mends: impl FnOnce(&Setup)) {
    let mut work = Work::claude(JOB);
    work.ask();
    work.write("Sigue esto");
    breaks(&work.setup);
    work.click("Seguir con Codex");
    work.expect(
        "No se pudo abrir Codex. La conversación con Claude Code está guardada y la puedes \
         retomar.",
    );
    assert_eq!(work.message(), "Sigue esto");
    assert!(work.is_on("Codex, Recomendado") || work.is_on("Codex, Listo"));
    assert!(work.has(&claude_row(JOB, "Se cerró, api")));
    assert!(work.has("Retomar"));
    // Cancelar no pierde el mensaje.
    work.click("Cancelar");
    mends(&work.setup);
    work.click("Con otro agente");
    assert_eq!(work.message(), "Sigue esto");
    // «Reintentar» es solo para el que falló.
    work.click("Antigravity, Listo");
    assert!(work.has("Seguir con Antigravity") && !work.has("Reintentar"));
    let codex = match work.has("Codex, Recomendado") {
        true => "Codex, Recomendado",
        false => "Codex, Listo",
    };
    work.click(codex);
    work.click("Reintentar");
    assert_eq!(work.sent("api"), "Sigue esto");
    work.expect(&format!("{JOB}. Codex, sin actividad, api"));
}

#[test]
fn seguir_vuelve_al_anterior_si_el_comando_del_otro_no_existe() {
    fails(
        |setup| setup.computer.install("codex", false),
        |setup| {
            fs::remove_file(setup.computer.path("codex-api")).ok();
            setup.computer.install("codex", true);
        },
    );
}

#[test]
fn seguir_vuelve_al_anterior_si_el_otro_termina_con_error_al_abrir() {
    fails(
        |setup| fs::write(setup.computer.path("antiguo"), "").unwrap(),
        |setup| {
            fs::remove_file(setup.computer.path("antiguo")).unwrap();
            fs::remove_file(setup.computer.path("codex-api")).unwrap();
        },
    );
}

#[test]
fn seguir_confirmado_dos_veces_abre_un_solo_agente() {
    let mut work = Work::claude(JOB);
    work.ask();
    let go = work.harness.get_by_label("Seguir con Codex");
    go.click();
    work.harness
        .key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    work.harness.run_steps(3);
    work.expect(&format!("{JOB}. Codex, sin actividad, api"));
    for _ in 0..30 {
        work.harness.step();
    }
    assert_eq!(work.codex_opened(), 1);
}

#[test]
fn seguir_sin_otro_agente_listo_lo_dice_y_lleva_a_ajustes() {
    let mut work = Work::claude(JOB);
    work.setup.computer.install("codex", false);
    work.setup.computer.install("agy", false);
    work.open_window();
    work.expect("Para seguir hace falta otro agente listo.");
    assert!(work.is_disabled("Claude Code, En uso"));
    assert!(work.has("Codex, No está instalado"));
    assert!(!work.has("Modelo y permisos") && work.field().is_none());
    work.click("Abrir Ajustes");
    work.expect("Tu nombre");
    assert!(work.has(&claude_row(JOB, "Sin actividad, api")));
}

#[test]
fn seguir_dice_lo_que_no_pudo_leer_y_no_deja_enviar_vacio() {
    let mut work = Work::new();
    work.start_claude("");
    fs::remove_file(work.root.join("api/.git/HEAD")).unwrap();
    work.ask();
    work.expect("No se pudo leer la conversación de Claude Code. Agrega lo que falte.");
    work.expect("No se pudieron leer los cambios de api. Agrega lo que falte.");
    assert_eq!(work.message(), "");
    assert!(work.is_disabled("Seguir con Codex"));
    work.write("   ");
    work.harness
        .key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    work.harness.run_steps(5);
    assert!(work.has(TITLE));
    work.write("Lo escribo yo");
    assert!(!work.is_disabled("Seguir con Codex"));
}

#[test]
fn seguir_conserva_el_mensaje_y_muestra_como_esta_el_anterior() {
    let mut work = Work::claude(JOB);
    work.ask();
    work.write("Mi mensaje");
    work.expect("Claude Code se cierra al empezar. Su conversación queda guardada.");
    work.order("api", "trabaja");
    work.expect("Claude Code está trabajando. Al empezar, se detiene donde esté.");
    work.expect("Claude Code, Trabajando");
    assert_eq!(work.message(), "Mi mensaje");
    work.order("api", "sale 0");
    work.expect("Claude Code, Se cerró");
    assert_eq!(work.message(), "Mi mensaje");
}

#[test]
fn seguir_no_promete_guardar_lo_que_no_se_puede_retomar() {
    let mut work = Work::new();
    work.start_claude("");
    work.ask();
    work.expect("Claude Code se cierra al empezar. Su conversación no se podrá retomar.");
    assert!(!work.has("Claude Code se cierra al empezar. Su conversación queda guardada."));
}

#[test]
fn seguir_parte_en_el_mensaje_y_al_cancelar_vuelve_al_boton() {
    let mut work = Work::claude(JOB);
    for cancel in [true, false] {
        work.ask();
        let focused = wait(|| {
            work.harness.step();
            work.field().unwrap().accesskit_node().is_focused()
        });
        assert!(focused, "el foco no está en el mensaje");
        match cancel {
            true => work.click("Cancelar"),
            false => work.harness.key_press(Key::Escape),
        }
        work.harness.run_steps(8);
        assert!(!work.has(TITLE));
        let button = work.harness.get_by_label("Reiniciar");
        assert!(button.accesskit_node().is_focused(), "cancelar: {cancel}");
    }
}

#[test]
fn seguir_se_confirma_con_el_teclado() {
    let mut work = Work::claude(JOB);
    work.ask();
    work.harness
        .key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    work.harness.run_steps(3);
    assert!(work.sent("api").contains(JOB));
}

#[test]
fn seguir_vuelve_con_el_mensaje_si_git_no_alcanza() {
    let setup = Setup::new();
    install(&setup);
    let git = format!("exec '{}' \"$@\"", real_git().display());
    setup.computer.program("git", &git);
    let root = setup.workspace("ws", &["api"]);
    fs::create_dir_all(root.join(".repodeck")).unwrap();
    fs::write(root.join(".repodeck/rules.json"), r#"{"types": ["feat"]}"#).unwrap();
    let harness = setup.open(&root);
    let mut work = Work {
        setup,
        root,
        harness,
    };
    work.start_claude(JOB);
    work.ask();
    work.write("Sigue esto");
    work.setup
        .computer
        .program("git", "echo git version 2.43.0");
    work.click("Seguir con Codex");
    work.expect("Actualiza Git para abrir un agente");
    work.harness.key_press(Key::Escape);
    work.harness.run_steps(5);
    work.expect(TITLE);
    assert_eq!(work.message(), "Sigue esto");
    assert_eq!(work.codex_opened(), 0);
}

const LIMITED: &str = "Claude Code llegó a su límite";
const OTHER: &str = "Con otro agente";

#[test]
fn en_su_limite_la_barra_ofrece_reintentar_o_seguir_con_otro() {
    let mut work = Work::claude(JOB);
    work.reach_limit();
    work.expect(LIMITED);
    work.expect("sin cupo. La conversación está guardada.");
    assert!(work.has("Reintentar") && work.has("Cerrar"));
    assert!(!work.has(OTHER) && !work.has("Empezar de cero"));
    work.click(TITLE);
    work.written();
    assert!(work.message().contains("llegó a su límite"));
    work.click("Cancelar");
    work.harness.run_steps(8);
    let button = work.harness.get_by_label(TITLE);
    assert!(button.accesskit_node().is_focused());
    // Vuelve a trabajar: ya no está en su límite.
    work.order("api", "trabaja");
    work.expect(&claude_row(JOB, "Trabajando, api"));
    assert!(!work.has(LIMITED) && !work.has(TITLE));
}

#[test]
fn un_corte_por_otra_causa_no_es_el_limite_pero_deja_seguir_con_otro() {
    let mut work = Work::claude(JOB);
    work.order("api", "falla c2luIHJlZA==");
    work.expect(&claude_row(JOB, "Se cortó, api"));
    assert!(!work.has(LIMITED) && !work.has(TITLE));
    // Ya terminado, «Reiniciar» no está.
    work.order("api", "sale 1");
    let ended = wait(|| {
        work.harness.step();
        !work.has("Reiniciar")
    });
    assert!(ended, "{:#?}", on_screen(&work.harness));
    work.click(OTHER);
    work.expect(TITLE);
    work.written();
    work.click("Seguir con Codex");
    work.expect(&format!("{JOB}. Codex, sin actividad, api"));
}

#[test]
fn uno_cerrado_no_ofrece_seguir_con_otro() {
    let mut work = Work::claude(JOB);
    work.order("api", "sale 0");
    work.expect(&claude_row(JOB, "Se cerró, api"));
    work.expect("Retomar");
    assert!(!work.has(OTHER) && !work.has(TITLE));
}

#[test]
fn seguir_en_la_vista_doble_deja_al_nuevo_en_su_lugar() {
    let mut work = Work::claude(JOB);
    start_agent(&mut work.harness, "pagos", Some("web"));
    work.setup.arguments(&mut work.harness, "web", 1);
    work.click("Ver dos a la vez");
    work.click(&format!("{JOB}. ws, api"));
    let left = |work: &Work, label: &str| work.harness.get_by_label(label).rect().left();
    let before = left(&work, "ws, Claude Code en api");
    let other = left(&work, "ws, Claude Code en web");
    let mut restarts: Vec<_> = work.harness.get_all_by_label("Reiniciar").collect();
    restarts.sort_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    let at = usize::from(before > other);
    restarts[at].click();
    work.click("Con otro agente");
    work.click("Continuar");
    work.expect("Moneda en los pedidos, en api, rama main");
    work.written();
    work.click("Seguir con Codex");
    work.expect("ws, Codex en api");
    assert_eq!(left(&work, "ws, Codex en api"), before);
    assert_eq!(left(&work, "ws, Claude Code en web"), other);
}

#[test]
fn seguir_no_avisa_del_que_se_deja() {
    let mut work = Work::claude(JOB);
    work.ask();
    work.order("api", "trabaja");
    work.expect("Claude Code, Trabajando");
    work.click("Seguir con Codex");
    // La app pasa a segundo plano antes de que el anterior termine.
    work.harness.input_mut().focused = false;
    work.expect(&format!("{JOB}. Codex, sin actividad, api"));
    std::thread::sleep(Duration::from_millis(1500));
    work.harness.run_steps(6);
    let shown = work.setup.computer.notices.shown();
    assert!(shown.is_empty(), "{shown:?}");
}

/// Un taller con reglas, para que abrir algo pregunte antes la versión de Git.
fn with_rules() -> Work {
    let setup = Setup::new();
    install(&setup);
    let git = format!("exec '{}' \"$@\"", real_git().display());
    setup.computer.program("git", &git);
    let root = setup.workspace("ws", &["api"]);
    fs::create_dir_all(root.join(".repodeck")).unwrap();
    fs::write(root.join(".repodeck/rules.json"), r#"{"maxFiles": 50}"#).unwrap();
    let harness = setup.open(&root);
    let mut work = Work {
        setup,
        root,
        harness,
    };
    work.start_claude(JOB);
    work
}

#[test]
fn el_limite_se_recuerda_aunque_la_sesion_ya_no_este() {
    let mut work = Work::claude(JOB);
    work.reach_limit();
    work.click(TITLE);
    work.written();
    work.click("Seguir con Codex");
    work.expect(&format!("{JOB}. Codex, sin actividad, api"));
    work.order("api", "limite");
    work.expect("Codex llegó a su límite");
    work.click(TITLE);
    work.written();
    assert!(work.is_on("Antigravity, Recomendado"));
    assert!(!work.is_disabled("Claude Code, Llegó a su límite"));
}

#[test]
fn la_tarjeta_del_que_se_deja_mira_su_propio_limite() {
    let mut work = Work::claude(JOB);
    start_agent(&mut work.harness, "pagos", Some("web"));
    work.setup.arguments(&mut work.harness, "web", 1);
    work.click(&claude_row(JOB, "Sin actividad, api"));
    work.reach_limit();
    work.click("pagos. Claude Code, sin actividad, web");
    work.ask();
    assert!(work.has("Claude Code, En uso"));
}

#[test]
fn reiniciar_no_abre_el_programa_con_el_anterior_vivo() {
    let mut work = Work::claude(JOB);
    let closed = work.slow_to_close(8);
    work.click("Reiniciar");
    work.harness
        .get_all_by_label("Reiniciar")
        .last()
        .unwrap()
        .click();
    let opened = |work: &Work| {
        let log = fs::read_to_string(work.setup.computer.path("opened")).unwrap();
        log.lines().count()
    };
    work.expect("El programa anterior no termina de cerrarse. Inténtalo de nuevo.");
    assert!(!closed.exists());
    assert_eq!(opened(&work), 1);
    work.click("Retomar");
    let started = wait(|| {
        work.harness.step();
        let started = opened(&work) > 1;
        assert!(!started || closed.exists(), "corren los dos a la vez");
        started
    });
    assert!(started, "no se volvió a abrir");
}

/// Pasa a un Codex que pregunta por la carpeta antes de recibir el pedido.
fn waits_to_trust() -> Work {
    let mut work = Work::claude(JOB);
    fs::write(work.setup.computer.path("duda"), "").unwrap();
    work.ask();
    work.write("Sigue esto");
    work.click("Seguir con Codex");
    // Apenas informa, se ve como un agente más.
    work.expect(&format!("{JOB}. Codex, pide permiso, api"));
    work
}

#[test]
fn seguir_vuelve_al_anterior_si_el_otro_se_cierra_sin_haber_empezado() {
    let mut work = waits_to_trust();
    fs::write(work.setup.computer.path("rechaza"), "").unwrap();
    work.expect(
        "No se pudo abrir Codex. La conversación con Claude Code está guardada y la puedes \
         retomar.",
    );
    assert_eq!(work.message(), "Sigue esto");
    assert!(work.has(&claude_row(JOB, "Se cerró, api")));
}

#[test]
fn detener_al_otro_antes_de_que_empiece_no_devuelve_al_anterior() {
    let mut work = waits_to_trust();
    work.click("Detener");
    work.expect(&format!("{JOB}. Codex, se cerró, api"));
    work.harness.run_steps(10);
    assert!(!work.has(TITLE));
    assert!(work.has(&format!("{JOB}. Codex, se cerró, api")));
}

#[test]
fn antigravity_tampoco_cambia_el_nombre_del_trabajo_por_el_del_mensaje() {
    let mut work = Work::claude(JOB);
    work.ask();
    work.click("Antigravity, Listo");
    work.click("Seguir con Antigravity");
    let row = format!("{JOB}. Antigravity, sin actividad, api");
    work.expect(&row);
    // Su nombre llega con la línea de estado, después.
    std::thread::sleep(Duration::from_millis(700));
    work.harness.run_steps(10);
    assert!(work.has(&row), "{:#?}", on_screen(&work.harness));
}

#[test]
fn seguir_dice_la_rama_de_un_repo_sin_cambios() {
    let mut work = Work::claude(JOB);
    work.ask();
    let message = work.message();
    assert!(
        message.contains("api está en la rama main, sin cambios sin commit."),
        "{message}"
    );
}

#[test]
fn el_mensaje_guardado_se_olvida_cuando_el_agente_vuelve_a_trabajar() {
    let mut work = with_rules();
    work.ask();
    work.write("Sigue esto");
    work.setup
        .computer
        .program("git", "echo git version 2.43.0");
    work.click("Seguir con Codex");
    work.expect("Actualiza Git para abrir un agente");
    // Con una terminal a la vista, el mensaje espera a que lo pidan.
    work.click("Abrir una terminal");
    work.click(&claude_row(JOB, "Sin actividad, api"));
    work.order("api", "trabaja");
    work.expect(&claude_row(JOB, "Trabajando, api"));
    work.ask();
    assert_ne!(work.message(), "Sigue esto");
}

#[test]
fn seguir_no_confirma_el_mensaje_en_el_cuadro_en_que_se_arma() {
    let mut work = Work::claude(JOB);
    // Git se queda leyendo los cambios mientras exista `frena`.
    let brake = work.setup.computer.path("frena");
    fs::write(&brake, "").unwrap();
    let hook = work.setup.computer.path("fsmonitor");
    let script = format!(
        "#!/bin/sh\nwhile [ -e '{}' ]; do sleep 0.02; done\nexit 1\n",
        brake.display()
    );
    fs::write(&hook, script).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let hook = hook.display().to_string();
    git(&work.root.join("api"), &["config", "core.fsmonitor", &hook]);
    work.open_window();
    let checked = wait(|| {
        work.harness.step();
        work.has("Codex, Recomendado")
    });
    assert!(checked);
    assert!(work.field().unwrap().accesskit_node().is_disabled());
    // Los cambios terminan de leerse sin que se dibuje nada.
    fs::remove_file(&brake).unwrap();
    std::thread::sleep(Duration::from_secs(2));
    work.confirm_next_frame();
    work.harness.run_steps(10);
    assert!(work.has(TITLE));
    assert!(!work.field().unwrap().accesskit_node().is_disabled());
    assert_eq!(work.codex_opened(), 0);
}

#[test]
fn seguir_no_confirma_un_agente_que_cambio_en_ese_cuadro() {
    let mut work = Work::new();
    click(&mut work.harness, "Nuevo agente");
    work.expect("¿Qué quieres que haga?");
    reach(&mut work.harness, "Codex, Listo");
    work.harness
        .get_all_by_label("Empezar")
        .last()
        .unwrap()
        .click();
    opened(&mut work.harness, &work.setup, "codex", "ws");
    work.start_claude(JOB);
    work.answered(JOB);
    work.ask();
    assert!(work.is_on("Codex, Recomendado"));
    // El límite de Codex llega justo cuando la persona confirma.
    work.order("ws", "limite");
    std::thread::sleep(Duration::from_secs(1));
    work.confirm_next_frame();
    work.harness.run_steps(10);
    assert!(work.has(TITLE));
    assert!(work.is_on("Antigravity, Recomendado"));
    assert!(!work.setup.computer.path("agy-api").exists());
}

#[test]
fn seguir_confirmado_otra_vez_mientras_se_cierra_el_anterior_no_cambia_nada() {
    let mut work = with_rules();
    work.slow_to_close(3);
    // La versión de Git tarda: las dos confirmaciones esperan a saberla.
    let git = format!(
        "case \"$1\" in --version) sleep 8 ;; esac; exec '{}' \"$@\"",
        real_git().display()
    );
    work.setup.computer.program("git", &git);
    for message in ["Primero", "Segundo"] {
        work.ask();
        work.write(message);
        work.click("Seguir con Codex");
    }
    assert_eq!(work.sent("api"), "Primero");
}

#[test]
fn reiniciar_sin_conversacion_ofrece_empezar_de_cero_o_con_otro_agente() {
    let mut work = Work::new();
    click(&mut work.harness, "Nuevo agente");
    work.expect("¿Qué quieres que haga?");
    reach(&mut work.harness, "Codex, Listo");
    work.harness
        .get_all_by_label("Empezar")
        .last()
        .unwrap()
        .click();
    opened(&mut work.harness, &work.setup, "codex", "ws");
    work.click("Reiniciar");
    work.expect("Con otro agente");
    assert!(work.has("Empezar de cero"));
    assert!(!work.has("Seguir la misma conversación"));
    work.click("Con otro agente");
    work.click("Continuar");
    work.expect(TITLE);
}
