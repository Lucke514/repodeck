//! Enviar los comentarios a un agente, y preguntar antes de perderlos, con un `claude` de mentira.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers, ViewportEvent, ViewportId, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;
use repodeck::core::profile::Profile;
use repodeck::core::rules::{RuleSet, Rules};
use repodeck::services::accepted_rules::AcceptedRules;
use repodeck::services::notices::Click;

use super::comun::agentes::{arguments, install, opened};
use super::comun::taller::Setup;
use super::comun::{Saved, choose, click, expect, has, reach, start_agent, wait};
use super::{click_part, comment, expect_gone, expect_part, is_focused, press, tab_to, write};

const INTRO: &str = "Revisé los cambios sin commit.";
const SENDING: &str = "Enviado. Esperando que lo reciba.";
const UNCONFIRMED: &str = "No se confirmó que lo recibiera. Los comentarios siguen aquí.";
const GONE: &str = "Ese agente se cerró. Elige otro.";
const PERMISSION: &str = "Pide permiso. Respóndele y podrás enviar.";

/// Un workspace con un archivo nuevo en `api` y otro en `web`.
struct Shop {
    setup: Setup,
    root: PathBuf,
    harness: Harness<'static, App>,
}

fn shop() -> Shop {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api", "web"]);
    fs::write(root.join("api/a.txt"), "uno\n").unwrap();
    fs::write(root.join("web/b.txt"), "dos\n").unwrap();
    let harness = setup.open(&root);
    Shop {
        setup,
        root,
        harness,
    }
}

impl Shop {
    /// Empieza un agente, en `repo` o en todo el workspace, y espera que informe su estado.
    fn agent(&mut self, title: &str, repo: Option<&str>) -> String {
        start_agent(&mut self.harness, title, repo);
        let folder = repo.unwrap_or("ws").to_owned();
        self.setup.arguments(&mut self.harness, &folder, 1);
        expect_part(
            &mut self.harness,
            &format!("{title}. Claude Code, sin actividad"),
        );
        folder
    }

    fn review(&mut self) {
        click_part(&mut self.harness, "Cambios. 2 archivos");
        expect_part(&mut self.harness, "Comentar la línea 1: + ");
    }

    fn comment_api(&mut self, text: &str) {
        click_part(&mut self.harness, "a.txt. +");
        comment(&mut self.harness, "+ uno", text);
    }

    fn comment_web(&mut self, text: &str) {
        click_part(&mut self.harness, "b.txt. +1 −0");
        comment(&mut self.harness, "+ dos", text);
    }

    /// Le dice al agente de `folder` qué hacer, y espera que lo haga.
    fn order(&mut self, folder: &str, order: &str) {
        self.setup.order(folder, order);
        let taken = self.setup.computer.path(&format!("orden-{folder}"));
        assert!(wait(|| !taken.exists()));
        self.harness.run_steps(10);
    }

    /// Deja al agente de `folder` anotando todo lo que le escriban.
    fn listen(&mut self, folder: &str) {
        self.order(folder, "traga");
        let ready = self.setup.computer.path(&format!("listo-{folder}"));
        assert!(wait(|| ready.exists()));
    }

    /// Lo que le llegó, como se escribió.
    fn heard(&mut self, folder: &str) -> String {
        let path = self.setup.computer.path(&format!("todo-{folder}"));
        let harness = &mut self.harness;
        assert!(wait(|| {
            harness.step();
            path.exists()
        }));
        let heard = fs::read_to_string(path).unwrap();
        heard.replace('\u{15}', "").replace('\r', "\n")
    }

    /// Con qué pedido se abrió por vez número `times` el de `folder`.
    fn prompt(&mut self, folder: &str, times: usize) -> String {
        let arguments = self.setup.arguments(&mut self.harness, folder, times);
        let from = arguments.iter().position(|it| it == "--").unwrap() + 1;
        let to = arguments.iter().position(|it| it.starts_with("clave="));
        arguments[from..to.unwrap()].join("\n")
    }

    /// El agente anota en su conversación que recibió `text`, como Claude Code.
    fn receives(&mut self, folder: &str, text: &str) {
        let path = self.setup.dir.path().join(format!("{folder}.jsonl"));
        let said = serde_json::json!({"type": "user", "message": {"content": text.trim()}});
        fs::write(&path, format!("{said}\n")).unwrap();
        let event =
            serde_json::json!({"hook_event_name": "UserPromptSubmit", "transcript_path": path});
        self.order(folder, &format!("avisa {event}"));
    }

    /// Espera a que `program` se abra en el workspace con ese comentario en su pedido.
    fn gets(&mut self, program: &str, text: &str) {
        let (setup, harness) = (&self.setup, &mut self.harness);
        let quoted = format!("> {text}");
        assert!(wait(|| {
            harness.step();
            arguments(setup, program, "ws").contains(&quoted)
        }));
    }

    fn disabled(&mut self, button: &str) -> bool {
        expect(&mut self.harness, button);
        let node = self.harness.get_by_label(button);
        node.accesskit_node().is_disabled()
    }

    /// No se puede enviar, se dice `why` y el comentario sigue.
    fn blocked(&mut self, why: &str) {
        expect(&mut self.harness, why);
        assert!(self.disabled("Enviar 1 comentario"), "{why}");
        expect(&mut self.harness, "api/a.txt:1. cambia");
    }

    fn free(&mut self, why: &str) {
        expect_gone(&mut self.harness, why);
        assert!(!self.disabled("Enviar 1 comentario"), "{why}");
    }

    /// Quedó sin confirmar: el comentario sigue y se puede enviar de nuevo.
    fn kept_unconfirmed(&mut self) {
        expect(&mut self.harness, UNCONFIRMED);
        expect(&mut self.harness, "api/a.txt:1. cambia");
        assert!(!self.disabled("Enviar 1 comentario"));
    }

    /// Espera a que un envío sin respuesta se dé por no confirmado.
    fn wait_unconfirmed(&mut self) {
        let start = Instant::now();
        while !has(&self.harness, UNCONFIRMED) && start.elapsed() < Duration::from_secs(40) {
            self.harness.step();
            std::thread::sleep(Duration::from_millis(50));
        }
        let took = start.elapsed();
        assert!(took > Duration::from_secs(15), "{took:?}");
    }

    /// Abre «Nuevo agente» con los comentarios y entrega el mensaje que trae escrito.
    fn new_agent(&mut self) -> String {
        click_part(&mut self.harness, "Enviar 1 comentario");
        expect(&mut self.harness, "¿Qué quieres que haga?");
        self.harness.run_steps(3);
        let written = self.harness.get_by_role(Role::MultilineTextInput);
        written.accesskit_node().value().unwrap_or_default()
    }

    /// Reemplaza el pedido escrito en «Nuevo agente».
    fn rewrite(&mut self, text: &str) {
        self.harness.get_by_role(Role::MultilineTextInput).focus();
        self.harness.run_steps(2);
        self.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        let written = self.harness.get_by_role(Role::MultilineTextInput);
        written.type_text(text);
        self.harness.run_steps(3);
    }

    /// Elige en la lista de a quién enviar.
    fn pick(&mut self, option: &str) {
        click_part(&mut self.harness, "Enviar a: ");
        expect_part(&mut self.harness, option);
        // Las filas de la barra lateral dicen lo mismo: la de la lista está a la derecha.
        self.harness
            .get_all_by_label_contains(option)
            .find(|node| node.rect().left() > 300.0)
            .unwrap()
            .click();
        self.harness.run_steps(3);
    }
}

#[test]
fn everything_goes_in_one_message_and_only_what_arrived_is_deleted() {
    let mut shop = shop();
    let folder = shop.agent("Moneda", Some("api"));
    shop.review();
    shop.comment_api("cambia esto @secreto");
    shop.comment_web("y esto");
    expect(&mut shop.harness, "Enviar a: Moneda");
    // Lo que se está escribiendo no va.
    click_part(&mut shop.harness, "+ dos");
    write(&mut shop.harness, "a medias");

    shop.listen(&folder);
    click(&mut shop.harness, "Enviar 2 comentarios");
    // Se muestra el agente.
    expect_gone(&mut shop.harness, "Cambios sin commit");
    let heard = shop.heard(&folder);
    assert!(heard.trim().starts_with(INTRO), "{heard}");
    assert_eq!(heard.matches(INTRO).count(), 1);
    for part in [
        "Comentario 1 de 2",
        "api: a.txt",
        "> cambia esto",
        "Comentario 2 de 2",
        "web: b.txt",
        "> y esto",
    ] {
        assert!(heard.contains(part), "falta «{part}» en {heard}");
    }
    // Sin `@` que adjunte.
    assert!(
        heard.contains("\\@secreto") && !heard.contains("a medias"),
        "{heard}"
    );

    // Haberlo escrito no basta: siguen, y no se envían dos veces.
    click_part(&mut shop.harness, "Cambios. 2 archivos");
    expect(&mut shop.harness, SENDING);
    assert!(shop.disabled("Enviar 2 comentarios"));
    // Los que se agregan o cambian después se quedan.
    shop.comment_api("uno más");
    shop.harness
        .get_all_by_label("Cambiar: api/a.txt:1")
        .next()
        .unwrap()
        .click();
    shop.harness.run_steps(3);
    write(&mut shop.harness, " cambiado");
    click(&mut shop.harness, "Agregar comentario");
    expect(
        &mut shop.harness,
        "api/a.txt:1. cambia esto @secreto cambiado",
    );

    // Claude Code envuelve lo pegado en una etiqueta, y puede cambiar sus espacios.
    let noted = format!("<pasted_content id=\"1\">\n{heard}\n</pasted_content id=\"1\">");
    shop.receives(&folder, &noted);
    expect_gone(&mut shop.harness, "web/b.txt:1. y esto");
    expect(
        &mut shop.harness,
        "api/a.txt:1. cambia esto @secreto cambiado",
    );
    expect(&mut shop.harness, "api/a.txt:1. uno más");
    assert!(!has(&shop.harness, SENDING));
    click_part(&mut shop.harness, "b.txt. +1 −0");
    expect(&mut shop.harness, "Comentario");
    assert_eq!(super::written(&shop.harness), "a medias");
}

#[test]
fn the_first_choice_is_the_last_agent_seen_in_a_commented_repo() {
    let mut shop = shop();
    shop.agent("Todo", None);
    shop.agent("De api", Some("api"));
    shop.agent("De web", Some("web"));
    shop.review();
    shop.comment_web("cambia");
    expect(&mut shop.harness, "Enviar a: De web");
    shop.comment_api("cambia");
    // De los dos con comentarios, el último que se vio.
    expect(&mut shop.harness, "Enviar a: De web");
    click_part(&mut shop.harness, "De api. Claude Code, sin actividad");
    shop.review();
    expect(&mut shop.harness, "Enviar a: De api");
    // Lo elegido por la persona se conserva aunque vea otro.
    shop.pick("Todo. Claude Code, sin actividad, todo el workspace");
    click_part(&mut shop.harness, "De web. Claude Code, sin actividad");
    shop.review();
    expect(&mut shop.harness, "Enviar a: Todo");

    // Cerrado el elegido, no salta solo a otro.
    click_part(&mut shop.harness, "Todo. Claude Code, sin actividad");
    shop.harness.run_steps(5);
    let mods = if cfg!(target_os = "macos") {
        Modifiers::COMMAND
    } else {
        Modifiers::CTRL | Modifiers::SHIFT
    };
    shop.harness.key_press_modifiers(mods, Key::W);
    expect_gone(&mut shop.harness, "Todo. Claude Code, sin actividad");
    shop.review();
    expect(&mut shop.harness, GONE);
    expect(&mut shop.harness, "Enviar a: Elige un agente");
    assert!(shop.disabled("Enviar 2 comentarios"));
    shop.pick("De api. ");
    expect_gone(&mut shop.harness, GONE);
    assert!(!shop.disabled("Enviar 2 comentarios"));
}

#[test]
fn without_a_fitting_agent_a_whole_workspace_one_or_a_new_one_is_chosen() {
    let mut shop = shop();
    shop.review();
    shop.comment_api("cambia");
    expect(&mut shop.harness, "Enviar a: Nuevo agente");
    shop.agent("De web", Some("web"));
    shop.review();
    expect(&mut shop.harness, "Enviar a: Nuevo agente");
    shop.agent("Todo", None);
    shop.review();
    expect(&mut shop.harness, "Enviar a: Todo");
}

#[test]
fn a_busy_agent_is_not_sent_to_and_says_why() {
    let mut shop = shop();
    let folder = shop.agent("Moneda", Some("api"));
    shop.review();
    shop.comment_api("cambia");
    shop.free(PERMISSION);
    for (order, why) in [
        ("trabaja", "Está trabajando. Podrás enviar cuando termine."),
        ("permiso", PERMISSION),
        (
            "pregunta",
            "Te hizo una pregunta. Respóndele y podrás enviar.",
        ),
    ] {
        shop.order(&folder, order);
        shop.blocked(why);
        shop.order(&folder, "termina");
        shop.free(why);
    }
    let typed = "Hay algo escrito en su terminal. Envíalo o bórralo y podrás enviar.";
    shop.order(&folder, "escribe a medias");
    shop.blocked(typed);
    shop.order(&folder, "limpia");
    shop.free(typed);
}

#[test]
fn an_agent_that_does_not_report_its_state_is_not_sent_to() {
    let mut shop = shop();
    fs::write(shop.setup.computer.path("mudo"), "").unwrap();
    start_agent(&mut shop.harness, "Moneda", Some("api"));
    shop.setup.arguments(&mut shop.harness, "api", 1);
    shop.review();
    shop.comment_api("cambia");
    shop.blocked("No informa su estado: no se sabe si está libre.");
}

#[test]
fn what_is_not_confirmed_is_kept_and_can_be_sent_again() {
    let mut shop = shop();
    let folder = shop.agent("Moneda", Some("api"));
    shop.review();
    shop.comment_api("cambia");
    shop.listen(&folder);
    click(&mut shop.harness, "Enviar 1 comentario");
    shop.heard(&folder);
    click_part(&mut shop.harness, "Cambios. 2 archivos");
    expect(&mut shop.harness, SENDING);

    // Nunca anota haberlo recibido.
    shop.wait_unconfirmed();
    shop.kept_unconfirmed();

    for file in ["listo", "todo"] {
        fs::remove_file(shop.setup.computer.path(&format!("{file}-{folder}"))).unwrap();
    }
    shop.listen(&folder);
    click(&mut shop.harness, "Enviar 1 comentario");
    let heard = shop.heard(&folder);
    assert!(heard.contains("> cambia"), "{heard}");
    shop.receives(&folder, &heard);
    shop.review();
    expect_gone(&mut shop.harness, "api/a.txt:1. cambia");
}

#[test]
fn a_closed_agent_resumes_with_the_comments_and_one_that_dies_keeps_them() {
    let mut shop = shop();
    let folder = shop.agent("Moneda", Some("api"));
    shop.order(&folder, "sale 0");
    shop.review();
    shop.comment_api("cambia");
    click(&mut shop.harness, "Enviar 1 comentario");
    let prompt = shop.prompt(&folder, 2);
    assert!(
        prompt.starts_with(INTRO) && prompt.contains("> cambia"),
        "{prompt}"
    );
    // Termina sin haberlo anotado: se sabe sin esperar el plazo.
    shop.order(&folder, "sale 1");
    let start = Instant::now();
    shop.review();
    shop.kept_unconfirmed();
    assert!(start.elapsed() < Duration::from_secs(10));

    click(&mut shop.harness, "Enviar 1 comentario");
    let prompt = shop.prompt(&folder, 3);
    shop.receives(&folder, &prompt);
    shop.review();
    expect_gone(&mut shop.harness, "api/a.txt:1. cambia");
}

#[test]
fn a_new_agent_opens_with_the_message_written_and_takes_the_comments_when_it_gets_it() {
    let mut shop = shop();
    shop.review();
    shop.comment_api("cambia");
    click(&mut shop.harness, "Enviar 1 comentario");
    expect(&mut shop.harness, "¿Qué quieres que haga?");
    let written = shop.harness.get_by_role(Role::MultilineTextInput);
    let written = written.accesskit_node().value().unwrap_or_default();
    assert!(
        written.starts_with(INTRO) && written.contains("> cambia"),
        "{written}"
    );
    assert!(
        !shop.setup.computer.path("opened").exists(),
        "no se envió nada"
    );

    // Cancelar los deja.
    click(&mut shop.harness, "Cancelar");
    expect(&mut shop.harness, "api/a.txt:1. cambia");
    assert!(!shop.disabled("Enviar 1 comentario"));

    click(&mut shop.harness, "Enviar 1 comentario");
    click(&mut shop.harness, "Empezar");
    let prompt = shop.prompt("ws", 1);
    assert_eq!(prompt, written.trim());
    click_part(&mut shop.harness, "Cambios. 2 archivos");
    expect(&mut shop.harness, SENDING);
    expect(&mut shop.harness, "api/a.txt:1. cambia");

    shop.receives("ws", &prompt);
    expect_gone(&mut shop.harness, "api/a.txt:1. cambia");
}

#[test]
fn a_codex_o_antigravity_se_les_envia_al_abrirlos_y_cuenta_cuando_trabajan() {
    for (name, program, orders) in [("Codex", "codex", "ws"), ("Antigravity", "agy", "agy-ws")] {
        let mut shop = shop();
        install(&shop.setup);
        shop.review();
        shop.comment_api("cambia");
        click(&mut shop.harness, "Enviar 1 comentario");
        click(&mut shop.harness, &format!("{name}, Listo"));
        click(&mut shop.harness, "Empezar");
        shop.gets(program, "cambia");
        click_part(&mut shop.harness, "Cambios. 2 archivos");
        // Abrirse con el mensaje no basta.
        expect(&mut shop.harness, SENDING);
        expect(&mut shop.harness, "api/a.txt:1. cambia");
        shop.order(orders, "trabaja");
        expect_gone(&mut shop.harness, "api/a.txt:1. cambia");
        shop.order(orders, "termina");

        // Abierto, no se sabe qué hay escrito en su terminal.
        shop.comment_api("otra vez");
        shop.pick(&format!("{name}, "));
        let why = format!(
            "A {name} no se le puede enviar mientras está abierto. Elige otro agente o uno nuevo."
        );
        expect(&mut shop.harness, &why);
        assert!(shop.disabled("Enviar 1 comentario"));

        // Cerrado, se retoma con ellos. Lo que hizo antes no cuenta.
        shop.order(orders, "sale 0");
        expect_gone(&mut shop.harness, &why);
        // Con un comentario y un título largo, el botón se ve entero.
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0));
        let button = shop.harness.get_by_label("Enviar 1 comentario").rect();
        assert!(window.contains_rect(button), "{button:?}");
        click(&mut shop.harness, "Enviar 1 comentario");
        shop.gets(program, "otra vez");
        click_part(&mut shop.harness, "Cambios. 2 archivos");
        expect(&mut shop.harness, SENDING);
        expect(&mut shop.harness, "api/a.txt:1. otra vez");
        shop.order(orders, "trabaja");
        expect_gone(&mut shop.harness, "api/a.txt:1. otra vez");
    }
}

#[test]
fn a_new_agent_started_without_the_message_leaves_the_comments() {
    let mut shop = shop();
    shop.review();
    shop.comment_api("cambia");
    click(&mut shop.harness, "Enviar 1 comentario");
    expect(&mut shop.harness, "¿Qué quieres que haga?");
    shop.harness.run_steps(3);
    let written = shop.harness.get_by_role(Role::MultilineTextInput);
    written.focus();
    shop.harness.run_steps(2);
    shop.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    let written = shop.harness.get_by_role(Role::MultilineTextInput);
    written.type_text("otra cosa");
    shop.harness.run_steps(3);
    click(&mut shop.harness, "Empezar");
    assert_eq!(shop.prompt("ws", 1), "otra cosa");

    click_part(&mut shop.harness, "Cambios. 2 archivos");
    expect(&mut shop.harness, "api/a.txt:1. cambia");
    assert!(!has(&shop.harness, SENDING));
    assert!(!has(&shop.harness, UNCONFIRMED));
}

#[test]
fn a_comment_is_changed_in_its_box_and_removed_without_asking() {
    let mut shop = shop();
    shop.review();
    shop.comment_api("primero");
    shop.comment_api("segundo");

    click_part(&mut shop.harness, "Cambiar: api/a.txt:1");
    expect(&mut shop.harness, "Agregar comentario");
    assert_eq!(super::written(&shop.harness), "primero");
    assert!(super::box_has_keyboard(&shop.harness));
    // En su lugar va el cuadro; cancelar deja el anterior.
    assert!(!has(&shop.harness, "primero"));
    write(&mut shop.harness, " más");
    click(&mut shop.harness, "Cancelar");
    expect(&mut shop.harness, "primero");
    expect(&mut shop.harness, "api/a.txt:1. primero");

    // Vacío no se puede.
    click_part(&mut shop.harness, "Cambiar: api/a.txt:1");
    expect(&mut shop.harness, "Comentario");
    shop.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    press(&mut shop.harness, Key::Backspace);
    assert!(!super::can_add(&shop.harness));
    write(&mut shop.harness, "otro");
    click(&mut shop.harness, "Agregar comentario");
    expect(&mut shop.harness, "api/a.txt:1. otro");
    expect_gone(&mut shop.harness, "api/a.txt:1. primero");

    // Quitar con el teclado, que pasa al que sigue y al final al código.
    for (text, left) in [("otro", 2), ("segundo", 1)] {
        assert!(has(
            &shop.harness,
            &format!(
                "Enviar {left} comentario{}",
                if left == 1 { "" } else { "s" }
            )
        ));
        tab_to(&mut shop.harness, "Quitar: api/a.txt:1");
        press(&mut shop.harness, Key::Enter);
        expect_gone(&mut shop.harness, &format!("api/a.txt:1. {text}"));
    }
    shop.harness.run_steps(3);
    assert!(is_focused(&shop.harness, "Código que cambió"));
    assert!(!has(&shop.harness, "Enviar a"));
}

#[test]
fn choosing_and_sending_work_with_the_keyboard() {
    let mut shop = shop();
    let folder = shop.agent("Moneda", Some("api"));
    shop.agent("De web", Some("web"));
    shop.review();
    shop.comment_api("cambia");
    expect(&mut shop.harness, "Enviar a: Moneda");

    tab_to(&mut shop.harness, "Enviar a: Moneda");
    press(&mut shop.harness, Key::Enter);
    expect_part(&mut shop.harness, "Nuevo agente, Enviar a");
    // Parte en lo elegido; las flechas y Enter eligen otro.
    assert!(is_focused(
        &shop.harness,
        "Moneda. Claude Code, sin actividad, api"
    ));
    press(&mut shop.harness, Key::ArrowDown);
    press(&mut shop.harness, Key::Enter);
    expect(&mut shop.harness, "Enviar a: De web");
    assert!(is_focused(&shop.harness, "Enviar a: De web"));
    press(&mut shop.harness, Key::Enter);
    press(&mut shop.harness, Key::ArrowUp);
    press(&mut shop.harness, Key::Enter);
    expect(&mut shop.harness, "Enviar a: Moneda");

    shop.listen(&folder);
    tab_to(&mut shop.harness, "Enviar 1 comentario");
    press(&mut shop.harness, Key::Enter);
    assert!(shop.heard(&folder).contains("> cambia"));
}

#[test]
fn at_the_minimum_size_the_send_button_stays_in_view() {
    let mut shop = shop();
    let long = "fila.\n".repeat(80);
    fs::write(shop.root.join("api/a.txt"), format!("uno\n{long}")).unwrap();
    shop.agent("Moneda", Some("api"));
    shop.harness.set_size(egui::vec2(760.0, 460.0));
    shop.review();
    for n in 1..=4 {
        shop.comment_api(&format!("nota {n}"));
    }
    shop.order("api", "permiso");
    expect(&mut shop.harness, PERMISSION);
    shop.harness.run_steps(5);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(760.0, 460.0));
    let rect = |harness: &Harness<'_, App>, part: &str| {
        harness
            .get_all_by_label_contains(part)
            .next()
            .unwrap()
            .rect()
    };
    for part in [PERMISSION, "Enviar a: ", "Enviar 4 comentarios"] {
        let it = rect(&shop.harness, part);
        assert!(window.contains_rect(it), "{part}: {it:?}");
    }
    // Lista, código y comentarios, cada uno con su lugar y sin taparse.
    let list = rect(&shop.harness, "a.txt. +81 −0");
    let code = rect(&shop.harness, "Código que cambió");
    let foot = rect(&shop.harness, "a.txt:1. nota 1");
    let button = rect(&shop.harness, "Enviar 4 comentarios");
    assert!(list.right() <= code.left() + 1.0, "{list:?} {code:?}");
    assert!(code.bottom() <= foot.top() && foot.bottom() < button.top());
    assert!(code.height() > 60.0, "{code:?}");
    // Los comentarios se desplazan sin mover el resto.
    super::scroll(&mut shop.harness, "a.txt:1. nota 1", 200.0);
    assert_eq!(rect(&shop.harness, "a.txt. +81 −0"), list);
    assert_eq!(rect(&shop.harness, "Enviar 4 comentarios"), button);
    assert!(rect(&shop.harness, "a.txt:1. nota 4").top() < button.top());
}

#[test]
fn an_agent_that_lost_its_conversation_is_not_sent_to() {
    let mut shop = shop();
    let folder = shop.agent("Moneda", Some("api"));
    shop.order(&folder, "dice No conversation found with session ID: x");
    shop.order(&folder, "sale 1");
    shop.review();
    shop.comment_api("cambia");
    shop.blocked("Claude Code ya no tiene esta conversación.");
}

#[test]
fn a_new_agent_that_waits_for_git_is_not_given_up() {
    let mut shop = shop();
    let computer = &shop.setup.computer;
    let accepted = AcceptedRules::new(computer.path("datos"));
    let shown = accepted.open(&shop.root).unwrap();
    let rules = Rules {
        shared: RuleSet::proposed(),
        ..Rules::default()
    };
    accepted.save(&shop.root, &shown, &rules).unwrap();
    let old = computer.path("viejo");
    let git = "[ -e OLD ] && v=2.30.0 || v=2.54.0\n\
               [ \"$1\" = --version ] && { echo \"git version $v\"; exit; }\n\
               PATH=/usr/bin:/bin exec git \"$@\"";
    computer.program("git", &git.replace("OLD", &old.display().to_string()));
    fs::write(&old, "").unwrap();

    shop.review();
    shop.comment_api("cambia");
    shop.new_agent();
    click(&mut shop.harness, "Empezar");
    expect(&mut shop.harness, "Volver a revisar");
    // Más que el plazo para confirmar.
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(22) {
        shop.harness.step();
        std::thread::sleep(Duration::from_millis(100));
    }
    fs::remove_file(&old).unwrap();
    click(&mut shop.harness, "Volver a revisar");
    let prompt = shop.prompt("ws", 1);
    shop.review();
    expect(&mut shop.harness, SENDING);
    assert!(!has(&shop.harness, UNCONFIRMED));
    shop.receives("ws", &prompt);
    expect_gone(&mut shop.harness, "api/a.txt:1. cambia");
}

#[test]
fn a_new_agent_takes_only_the_comments_left_in_its_edited_message() {
    let mut shop = shop();
    shop.review();
    shop.comment_api("cambia");
    shop.comment_api("otra");
    shop.comment_web("cambia");
    click(&mut shop.harness, "Enviar 3 comentarios");
    expect(&mut shop.harness, "¿Qué quieres que haga?");
    shop.harness.run_steps(3);
    let written = shop.harness.get_by_role(Role::MultilineTextInput);
    let written = written.accesskit_node().value().unwrap_or_default();
    // Quita el primero, cambia el segundo y deja el tercero, que dice lo mismo que el quitado.
    let parts: Vec<_> = written.split("\n\n").collect();
    let [intro, _, changed, kept] = parts[..] else {
        panic!("{written}");
    };
    let edited = format!("{intro}\n\n{changed} todo\n\n{kept}");
    shop.rewrite(&edited);
    click(&mut shop.harness, "Empezar");
    let prompt = shop.prompt("ws", 1);
    assert_eq!(prompt, edited);
    click_part(&mut shop.harness, "Cambios. 2 archivos");
    expect(&mut shop.harness, SENDING);

    shop.receives("ws", &prompt);
    expect_gone(&mut shop.harness, "web/b.txt:1. cambia");
    expect(&mut shop.harness, "api/a.txt:1. cambia");
    expect(&mut shop.harness, "api/a.txt:1. otra");
}

#[test]
fn what_was_not_confirmed_is_said_until_sending_or_choosing_again() {
    let mut shop = shop();
    shop.review();
    shop.comment_api("cambia");
    shop.new_agent();
    // En un repo sin comentarios: la elección inicial sigue siendo «Nuevo agente».
    choose(&mut shop.harness, "Dónde trabaja", "web");
    click(&mut shop.harness, "Empezar");
    shop.prompt("web", 1);
    shop.order("web", "sale 1");
    shop.review();
    expect(&mut shop.harness, "Enviar a: Nuevo agente");
    shop.kept_unconfirmed();
    // La elección inicial pasa a otro agente.
    shop.agent("Otro", Some("api"));
    shop.review();
    expect(&mut shop.harness, "Enviar a: Otro");
    shop.kept_unconfirmed();
    shop.pick("Nuevo agente, Enviar a");
    expect_gone(&mut shop.harness, UNCONFIRMED);
}

#[test]
fn what_was_chosen_by_hand_is_forgotten_once_delivered() {
    let mut shop = shop();
    shop.agent("Todo", None);
    shop.agent("De api", Some("api"));
    shop.review();
    shop.comment_api("cambia");
    shop.pick("Todo. Claude Code, sin actividad, todo el workspace");
    shop.listen("ws");
    click(&mut shop.harness, "Enviar 1 comentario");
    let heard = shop.heard("ws");
    shop.receives("ws", &heard);
    shop.review();
    expect_gone(&mut shop.harness, "api/a.txt:1. cambia");
    shop.comment_api("otra");
    expect(&mut shop.harness, "Enviar a: De api");
}

#[test]
fn a_question_about_comments_that_arrive_is_withdrawn_without_closing() {
    let mut shop = shop();
    let folder = shop.agent("Moneda", Some("api"));
    shop.review();
    shop.comment_api("cambia");
    shop.listen(&folder);
    click(&mut shop.harness, "Enviar 1 comentario");
    let heard = shop.heard(&folder);
    let title = "Hay 1 comentario sin enviar en ws";
    click(&mut shop.harness, "Cerrar ws");
    expect(&mut shop.harness, title);

    shop.receives(&folder, &heard);
    expect_gone(&mut shop.harness, title);
    shop.harness.run_steps(5);
    expect(&mut shop.harness, "Cerrar ws");
}

#[test]
fn a_system_notice_waits_while_a_new_agent_is_open_with_the_comments() {
    let mut shop = shop();
    shop.agent("Moneda", Some("api"));
    shop.review();
    shop.comment_api("cambia");
    shop.pick("Nuevo agente, Enviar a");
    let written = shop.new_agent();

    shop.setup.computer.notices.click(Click::Agent(0));
    shop.harness.run_steps(5);
    let field = shop.harness.get_by_role(Role::MultilineTextInput);
    assert_eq!(field.accesskit_node().value(), Some(written));
    click(&mut shop.harness, "Empezar");
    // Ya sin la ventana, va al agente del aviso, y los comentarios salieron con el nuevo.
    expect_gone(&mut shop.harness, "Cambios sin commit");
    let prompt = shop.prompt("ws", 1);
    click_part(&mut shop.harness, "Cambios. 2 archivos");
    expect(&mut shop.harness, SENDING);
    shop.receives("ws", &prompt);
    expect_gone(&mut shop.harness, "api/a.txt:1. cambia");
}

fn ask_to_close(harness: &mut Harness<'_, App>) {
    let viewports = &mut harness.input_mut().viewports;
    let root = viewports.entry(ViewportId::ROOT).or_default();
    root.events.push(ViewportEvent::Close);
    harness.run_steps(4);
}

#[test]
fn closing_asks_before_losing_comments_and_counts_what_is_half_written() {
    let mut shop = shop();
    shop.review();
    shop.comment_api("cambia");
    click_part(&mut shop.harness, "b.txt. +1 −0");
    click_part(&mut shop.harness, "+ dos");
    write(&mut shop.harness, "a medias");
    let title = "Hay 2 comentarios sin enviar en ws";

    click(&mut shop.harness, "Cerrar ws");
    expect(&mut shop.harness, title);
    for part in ["api/a.txt:1", "web/b.txt:1", "Si cierras, se pierden."] {
        expect(&mut shop.harness, part);
    }
    // El teclado parte en «Cancelar».
    shop.harness.run_steps(3);
    assert!(is_focused(&shop.harness, "Cancelar"));
    press(&mut shop.harness, Key::Enter);
    expect_gone(&mut shop.harness, title);
    expect(&mut shop.harness, "api/a.txt:1. cambia");

    ask_to_close(&mut shop.harness);
    expect(&mut shop.harness, title);
    press(&mut shop.harness, Key::Escape);
    expect_gone(&mut shop.harness, title);

    click(&mut shop.harness, "Cerrar ws");
    tab_to(&mut shop.harness, "Cerrar y perderlos");
    press(&mut shop.harness, Key::Enter);
    expect_gone(&mut shop.harness, "Cambios sin commit");
}

#[test]
fn with_agents_working_one_question_says_both_things() {
    let mut shop = shop();
    let folder = shop.agent("Moneda", Some("api"));
    shop.order(&folder, "trabaja");
    shop.review();
    shop.comment_api("cambia");
    for close in ["Cerrar ws", ""] {
        if close.is_empty() {
            ask_to_close(&mut shop.harness);
        } else {
            click(&mut shop.harness, close);
        }
        expect_part(&mut shop.harness, "Hay 1 agente sin terminar");
        expect(&mut shop.harness, "Hay 1 comentario sin enviar");
        expect(&mut shop.harness, "api/a.txt:1");
        expect(&mut shop.harness, "Si cierras, se pierde.");
        click(&mut shop.harness, "Seguir trabajando");
        expect(&mut shop.harness, "api/a.txt:1. cambia");
    }
}

#[test]
fn erasing_the_data_does_not_lose_comments_without_saying_it() {
    let mut shop = shop();
    let mut saved = Saved::with_language("es");
    let profile = Profile {
        name: "Ana".into(),
        ..Profile::default()
    };
    eframe::set_value(&mut saved, "profile", &profile);
    shop.harness = shop.setup.open_with(&saved, &shop.root);
    shop.review();
    shop.comment_api("cambia");
    // Con la sección de avisos, el botón de borrar no cabe en la ventana de siempre.
    shop.harness.set_size(egui::vec2(1280.0, 1000.0));
    click(&mut shop.harness, "RepoDeck");
    click(&mut shop.harness, "Ajustes de Ana");
    // «Borrar mis datos» está al final de Ajustes.
    reach(&mut shop.harness, "Borrar mis datos de este computador");
    click(&mut shop.harness, "Borrar mis datos");
    expect(&mut shop.harness, "Hay 1 comentario sin enviar en ws");
    click(&mut shop.harness, "Cancelar");
    click_part(&mut shop.harness, "ws");
    expect(&mut shop.harness, "api/a.txt:1. cambia");
}

#[test]
fn seguir_con_otro_agente_no_borra_ni_entrega_los_comentarios() {
    let mut shop = shop();
    install(&shop.setup);
    // Sin esto, Codex le pone de nombre el pedido.
    fs::write(shop.setup.computer.path("sin-nombre"), "").unwrap();
    let folder = shop.agent("Moneda", Some("api"));
    shop.review();
    shop.comment_api("cambia esto");
    click_part(&mut shop.harness, "Moneda. Claude Code");
    click(&mut shop.harness, "Reiniciar");
    click(&mut shop.harness, "Con otro agente");
    click(&mut shop.harness, "Continuar");
    expect(&mut shop.harness, "Seguir con Codex");
    let harness = &mut shop.harness;
    assert!(wait(|| {
        harness.step();
        let button = harness.get_by_label("Seguir con Codex");
        !button.accesskit_node().is_disabled()
    }));
    click(&mut shop.harness, "Seguir con Codex");
    expect_part(&mut shop.harness, "Moneda. Codex, sin actividad");
    let sent = opened(&mut shop.harness, &shop.setup, "codex", &folder);
    assert!(!sent.join("\n").contains("cambia esto"), "{sent:?}");
    click_part(&mut shop.harness, "Cambios. 2 archivos");
    expect(&mut shop.harness, "api/a.txt:1. cambia esto");
}
