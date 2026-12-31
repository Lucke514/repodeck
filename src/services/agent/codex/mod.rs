//! Codex: con qué se abre y qué se entiende del título de su terminal. Su estado lo informa por
//! OSC 7501, que lee la terminal, y sus conversaciones no se leen.

pub(super) mod options;

use std::io;

use eframe::egui::Context;
use serde_json::Value;

use crate::core::theme;
use crate::services::agent::{Catalog, Notice, Options, Place, Start};
use crate::services::guard::Guard;
use crate::services::terminal::{State, Status, Terminal};
use crate::services::tools::Tools;

/// La versión con que se probó. Una anterior puede no aceptar lo que RepoDeck le pide.
pub(super) const MIN_VERSION: [u32; 3] = [0, 180, 0];
/// La primera que sabe actualizarse. Una anterior toma `update` como un pedido y abre una sesión.
pub(super) const UPDATES_FROM: [u32; 3] = [0, 128, 0];
/// Que el título diga cuál es la conversación y cómo se llama.
const TITLE: &str = r#"tui.terminal_title=["session-id","thread-title"]"#;
/// Cuántos caracteres del identificador muestra el título antes de recortarlo.
const PREFIX: usize = 29;

/// Cómo empieza lo que dice al llegar al límite, con cualquiera de los dos apóstrofos.
const LIMIT: [&str; 2] = ["You’ve hit your usage limit", "You've hit your usage limit"];
/// Con qué empieza, en la pantalla, un pedido enviado y la línea donde se escribe.
const PROMPT: char = '›';
/// La marca con que empieza, en la pantalla, la línea de un error.
const ERROR: char = '■';
/// Lo más largo que puede ser el aviso del límite hasta decir cuándo volver.
const NOTICE: usize = 400;

/// La conexión con un Codex abierto.
pub(super) struct Link {
    /// El comienzo del identificador de la conversación a la vista, si ya se sabe.
    prefix: Option<String>,
}

impl Link {
    /// Entrega además el identificador de la conversación, que solo se sabe al retomar.
    pub(super) fn open(
        ctx: &Context,
        tools: &Tools,
        guard: &Guard,
        place: &Place,
        options: &Options,
        start: Start,
    ) -> io::Result<(Self, Terminal, Option<String>)> {
        let id = match &start {
            Start::Resume { id, .. } => Some(id.clone()),
            Start::New(_) | Start::Draft(_) => None,
        };
        // Su filtro puede quitar también las que la app heredó, y sin ellas todo Git falla.
        let mut variables = guard.inherited();
        variables.extend(guard.variables(&place.root));
        let argv = argv(place, options, &variables, start);
        let argv: Vec<_> = argv.iter().map(String::as_str).collect();
        let command = tools.command(&argv).drawn_for(theme::current());
        let terminal = guard.spawn(ctx, command, &place.root, &place.cwd)?;
        let prefix = id.as_deref().and_then(|id| id.get(..PREFIX));
        let prefix = prefix.map(str::to_owned);
        Ok((Self { prefix }, terminal, id))
    }

    /// Lo que dicen los títulos que puso desde la última vez.
    pub(super) fn hear(&mut self, titles: &[String]) -> Vec<Notice> {
        let mut notices = Vec::new();
        for (prefix, rest) in titles.iter().filter_map(|title| parts(title)) {
            // Otra conversación, por `/new` o `/resume`.
            if let Some(before) = self.prefix.replace(prefix.to_owned())
                && before != prefix
            {
                notices.push(Notice::Conversation(None));
            }
            // Mientras no tiene nombre, el título repite el identificador completo.
            if is_id(rest) && rest.starts_with(prefix) {
                notices.push(Notice::Conversation(Some(rest.to_owned())));
            } else if !rest.is_empty() {
                notices.push(Notice::Named(rest.to_owned()));
            }
        }
        notices
    }
}

/// Con `state=error`, que no trae mensaje, si fue por el límite: se sabe por lo que quedó en la
/// pantalla. Sin ese estado, o si ahí no está, no dice nada.
pub(super) fn limit_notice(terminal: &Terminal) -> Option<Notice> {
    if terminal.report()?.state != State::Error {
        return None;
    }
    limit(&terminal.text()).map(|said| Notice::Limit(Some(said)))
}

/// El aviso del límite que hay en la pantalla: su oración y, si sigue, hasta la que dice cuándo
/// volver. Uno viejo que sigue más arriba no cuenta: solo se mira desde el penúltimo `›`, que es el
/// último pedido enviado, porque el último es la línea donde se escribe.
fn limit(screen: &str) -> Option<String> {
    let lines: Vec<_> = screen.lines().map(str::trim_start).collect();
    let prompts = lines.iter().enumerate().rev();
    let mut prompts = prompts.filter(|(_, line)| line.starts_with(PROMPT));
    let from = prompts.nth(1).map_or(0, |(at, _)| at);
    // El aviso empieza su línea con la marca de error: una respuesta que lo cite no la lleva. El
    // ancho de la terminal parte las líneas donde quiere.
    let mut marked = (from..lines.len())
        .rev()
        .filter(|&at| lines[at].starts_with(ERROR));
    let (text, start) = marked.find_map(|at| {
        let words = lines[at..].iter().flat_map(|line| line.split_whitespace());
        let text = words.skip(1).collect::<Vec<_>>().join(" ");
        let start = LIMIT.iter().find(|start| text.starts_with(**start))?;
        Some((text, start.len()))
    })?;
    // Un punto seguido de otra cosa es parte de una dirección o de un número.
    let sentence = |from: usize| {
        let end = text[from..].match_indices('.');
        let mut end = end.map(|(dot, _)| from + dot + 1);
        end.find(|&end| text[end..].is_empty() || text[end..].starts_with(' '))
    };
    let first = sentence(0).unwrap_or(start);
    let again = text.to_ascii_lowercase().find("try again at ");
    let end = again
        .and_then(sentence)
        .filter(|&end| end <= NOTICE)
        .unwrap_or(first);
    Some(text[..end].to_owned())
}

/// Con qué se abre. Lo que la persona escribió va después de `--`, para que no se tome como opción.
/// Un pedido sin enviar no se pasa: Codex no tiene cómo dejarlo escrito.
fn argv(
    place: &Place,
    options: &Options,
    variables: &[(String, String)],
    start: Start,
) -> Vec<String> {
    let mut argv = vec!["codex".to_owned()];
    if matches!(start, Start::Resume { .. }) {
        argv.push("resume".into());
    }
    argv.extend(["--no-daemon".into(), "-C".into()]);
    argv.push(place.cwd.display().to_string());
    argv.extend(options::arguments(options));
    argv.extend(["-c".into(), TITLE.into()]);
    for (name, value) in variables {
        argv.extend(["-c".into(), for_commands(name, value)]);
    }
    match start {
        Start::New(prompt) if !prompt.trim().is_empty() => {
            argv.extend(["--".into(), prompt.trim().to_owned()]);
        }
        Start::New(_) | Start::Draft(_) => {}
        Start::Resume { id, prompt, .. } => {
            argv.push(id);
            if !prompt.is_empty() {
                argv.extend(["--".into(), prompt]);
            }
        }
    }
    argv
}

/// Define una variable para los comandos que corre Codex. Las hereda de su terminal, pero la persona
/// puede tener un filtro que quita las que llevan `KEY` en el nombre, y sin `GIT_CONFIG_KEY_0` todo
/// Git falla. Van de a una, para conservar las que ella define.
fn for_commands(name: &str, value: &str) -> String {
    // Un texto de JSON también lo es de TOML.
    format!("shell_environment_policy.set.{name}={}", Value::from(value))
}

/// El comienzo del identificador y lo que le sigue, en un título como `01a2…f7f91... | nombre`.
fn parts(title: &str) -> Option<(&str, &str)> {
    let (first, rest) = title.split_once(" | ")?;
    let prefix = first.strip_suffix("...")?;
    let is_prefix = prefix.len() == PREFIX && prefix.bytes().all(is_id_byte);
    is_prefix.then_some((prefix, rest.trim()))
}

fn is_id_byte(byte: u8) -> bool {
    byte.is_ascii_hexdigit() || byte == b'-'
}

/// Un UUID completo.
fn is_id(text: &str) -> bool {
    let lengths = text.split('-').map(str::len);
    lengths.eq([8, 4, 4, 4, 12]) && text.bytes().all(is_id_byte)
}

/// Codex avisa en la terminal que ya no tiene la conversación que se le pidió retomar.
pub(super) fn is_forgotten(screen: &str) -> bool {
    screen.contains("No saved session found with ID")
}

/// Terminó porque no conoce una de las opciones con que se abrió.
pub(super) fn is_outdated(status: Status, screen: &str) -> bool {
    status == Status::Exited(Some(2)) && screen.contains("unexpected argument")
}

/// Le pregunta a Codex qué modelos tiene, así que bloquea: se llama desde un `Task`.
pub(super) fn read_catalog(tools: &Tools) -> Catalog {
    match tools.run_brief(&["codex", "debug", "models"]) {
        Ok(output) if output.ok() => options::catalog(&output.stdout),
        _ => Catalog::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "01a2beae-0d9b-7573-aafc-f7f91901d0ad";
    const OTHER: &str = "01a2bf00-1111-7222-8333-444455556666";

    fn heard(link: &mut Link, titles: &[String]) -> Vec<String> {
        let notices = link.hear(titles).into_iter();
        let said = notices.map(|notice| match notice {
            Notice::Conversation(id) => format!("id {}", id.unwrap_or_default()),
            Notice::Named(name) => format!("nombre {name}"),
            Notice::Asked(_) | Notice::Mode(_) | Notice::Limit(_) | Notice::NoLimit => {
                unreachable!()
            }
        });
        said.collect()
    }

    fn title(id: &str, rest: &str) -> String {
        format!("{}... | {rest}", &id[..PREFIX])
    }

    #[test]
    fn the_title_gives_the_id_and_then_the_name() {
        let mut link = Link { prefix: None };
        let both = [title(ID, ID), title(ID, "moneda | a todos ...")];
        assert_eq!(
            heard(&mut link, &both),
            [format!("id {ID}"), "nombre moneda | a todos ...".to_owned()]
        );
        // Otra conversación: hasta que llegue su identificador completo no se sabe cuál es.
        assert_eq!(
            heard(&mut link, &[title(OTHER, "pagos")]),
            ["id ".to_owned(), "nombre pagos".to_owned()]
        );
        assert_eq!(
            heard(&mut link, &[title(ID, ID)]),
            ["id ".to_owned(), format!("id {ID}")]
        );
    }

    #[test]
    fn another_title_says_nothing() {
        let mut link = Link { prefix: None };
        let titles = ["codex", "api | web", "01a2... | hola", ""].map(str::to_owned);
        assert!(heard(&mut link, &titles).is_empty());
    }

    #[test]
    fn the_limit_is_read_from_the_screen() {
        let said = "You’ve hit your usage limit. Visit https://chatgpt.com/codex/settings/usage \
                    to purchase more credits or try again at 9:18 PM.";
        let screen = format!("› agrega moneda\n\n■ {said}\n\n› Escribe algo\n  100% left");
        assert_eq!(limit(&screen).as_deref(), Some(said));
        // Partido por el ancho, y con el apóstrofo recto.
        let narrow = "■ You've hit your\n  usage limit. Try\n  again at 9:18\n  PM.\n› ";
        assert_eq!(
            limit(narrow).as_deref(),
            Some("You've hit your usage limit. Try again at 9:18 PM.")
        );
        let short = "■ You’ve hit your usage limit. Upgrade to Pro.\n› ";
        assert_eq!(
            limit(short).as_deref(),
            Some("You’ve hit your usage limit.")
        );
        // Sin punto, queda el comienzo.
        let cut = "■ You've hit your usage limit ñandú";
        assert_eq!(limit(cut).as_deref(), Some("You've hit your usage limit"));
        for other in [
            "■ stream disconnected before completion\n› ",
            "■ Selected model is at capacity. Please try again at 9:18 PM.\n› ",
            // Una respuesta que cita el aviso no empieza su línea con la marca.
            "• Decía «You've hit your usage limit. Try again at 9:18 PM.»\n› ",
            "• You've hit your usage limit. Try again at 9:18 PM.\n› ",
            "",
        ] {
            assert_eq!(limit(other), None, "{other}");
        }
        // Uno viejo, con otro pedido y otro error después.
        let old = format!("{screen}\n› sigue\n■ stream disconnected\n› ");
        assert_eq!(limit(&old), None);
    }

    #[test]
    fn a_variable_keeps_quotes_and_line_breaks() {
        assert_eq!(
            for_commands("GIT_CONFIG_VALUE_1", "'/l\\a app'\n\"ñ\""),
            r#"shell_environment_policy.set.GIT_CONFIG_VALUE_1="'/l\\a app'\n\"ñ\"""#
        );
    }

    #[test]
    fn what_the_person_writes_is_never_an_option() {
        let place = Place {
            root: "/ws".into(),
            cwd: "/ws/api".into(),
        };
        let options = Options::default();
        let new = argv(&place, &options, &[], Start::New("--yolo".into()));
        assert_eq!(new[..4], ["codex", "--no-daemon", "-C", "/ws/api"]);
        assert_eq!(new[new.len() - 2..], ["--", "--yolo"]);
        let start = Start::Resume {
            id: ID.into(),
            title: String::new(),
            prompt: "-h".into(),
        };
        let resumed = argv(&place, &options, &[], start);
        assert_eq!(
            resumed[..5],
            ["codex", "resume", "--no-daemon", "-C", "/ws/api"]
        );
        assert_eq!(resumed[resumed.len() - 3..], [ID, "--", "-h"]);
        let draft = argv(&place, &options, &[], Start::Draft("secreto".into()));
        assert!(!draft.contains(&"secreto".to_owned()));
    }
}
