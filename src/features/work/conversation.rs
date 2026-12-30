//! La conversación con un agente en bloques: lo que se pidió, lo que hizo y lo que pregunta. Lo mismo
//! que muestra su terminal, que sigue corriendo y se puede ver cuando se quiera.

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Id, Key, Label, Layout, Margin, Modifiers, RichText,
    ScrollArea, Sense, Stroke, TextEdit, TextWrapMode, Ui, WidgetInfo, accesskit::Role, vec2,
};
use rust_i18n::t;

use super::Session;
use crate::core::diff::{Change, Line};
use crate::core::i18n;
use crate::core::place;
use crate::core::transcript::{Block, Kind, Outcome, Tool};
use crate::services::agent::{Activity, Ask, Demand, Place, Response, Session as AgentSession};
use crate::services::terminal::Need;
use crate::ui::icons::Icon;
use crate::ui::markdown;
use crate::ui::style;
use crate::ui::theme::colors;

/// Cuántos bloques se ven de entrada, y cuántos más cada vez que se piden los anteriores.
const STEP: usize = 150;
/// Las líneas de una salida o de un cambio que se ven sin pedir el resto.
const SHORT: usize = 12;
const SIDE: i8 = 20;
/// Cuánto tiene que verse vacía la terminal para quitar el aviso: mientras se dibuja, la pantalla
/// pasa por estados que no son.
const SETTLED: Duration = Duration::from_millis(300);

/// Cómo se está viendo la conversación de una sesión.
#[derive(Default)]
pub struct Chat {
    /// Se ve la terminal.
    is_terminal: bool,
    /// Se pasó a la terminal porque el agente pide algo ahí.
    was_moved: bool,
    /// La persona fue a la terminal a ver lo que dejó a medio escribir.
    is_visit: bool,
    /// Lo que quiso enviar espera a que no haya nada escrito en la terminal: la última vez que se
    /// vio algo ahí.
    held: Option<Instant>,
    /// La persona volvió a la conversación sin responderlo.
    stays: bool,
    text: String,
    /// Ya se copió aquí el pedido con que se abrió.
    has_draft: bool,
    /// La opción marcada de la pregunta a la vista, y las elegidas si admite varias.
    choice: usize,
    picked: Vec<usize>,
    /// De qué pregunta son las de arriba.
    ask: Option<(u64, String)>,
    /// Los bloques que se ven completos.
    whole: HashSet<usize>,
    /// Cuántos bloques más que `STEP` se ven.
    earlier: usize,
    /// El alto de lo dibujado la última vez, para dejarlo abajo cuando no llena el espacio.
    height: f32,
}

impl Chat {
    /// Si se ve la terminal. En una mitad no se elige: se ve solo cuando hace falta.
    pub fn shows_terminal(&self, is_half: bool) -> bool {
        self.is_terminal && (!is_half || self.was_moved || self.is_visit)
    }

    /// Lleva a la terminal cuando el agente pide algo ahí, y de vuelta cuando ya está.
    fn settle(&mut self, demand: Option<Demand>) {
        if demand.is_none() {
            self.stays = false;
            if std::mem::take(&mut self.was_moved) {
                self.is_terminal = false;
            }
        } else if !self.is_terminal && !self.stays {
            self.is_terminal = true;
            self.was_moved = true;
        }
    }

    fn show_terminal(&mut self, on: bool) {
        self.is_terminal = on;
        self.was_moved = false;
        self.is_visit = false;
        self.stays = !on;
    }
}

fn names() -> [Cow<'static, str>; 2] {
    [t!("chat.title"), t!("work.terminal")]
}

/// Lo que ocupa `views`.
pub fn views_width(ui: &Ui) -> f32 {
    let names = names();
    style::segmented_width(ui, &[&names[0], &names[1]])
}

/// Elige entre la conversación y la terminal.
pub fn views(ui: &mut Ui, chat: &mut Chat) {
    let names = names();
    let current = usize::from(chat.is_terminal);
    if let Some(chosen) = style::segmented(ui, &[&names[0], &names[1]], Some(current), 28.0) {
        chat.show_terminal(chosen == 1);
    }
}

/// Por qué se está viendo la terminal, y cómo volver: el agente pide algo ahí o, en una mitad, la
/// persona fue a ver lo que dejó escrito.
pub fn demand(ui: &mut Ui, session: &mut Session, is_half: bool) {
    let id = session.id;
    let Some(agent) = session.agent() else {
        return;
    };
    let demand = agent.demand();
    let (name, readable) = (agent.provider().name(), agent.has_conversation());
    let reported = session.reported();
    let chat = &mut session.chat;
    chat.settle(demand);
    let why = match demand.filter(|_| chat.was_moved) {
        Some(Demand::Trust) => t!("chat.trust", agent = name),
        Some(Demand::Other) => t!("chat.only_there", agent = name),
        // En una mitad no están las dos vistas para elegir.
        None if chat.is_visit && is_half => t!("work.terminal"),
        // De los que no tienen conversación, lo que espera llega con su estado.
        None if !readable => match reported {
            Activity::Waiting(Need::Permission) => t!("chat.permission", agent = name),
            Activity::Waiting(Need::Trust) => t!("chat.trust", agent = name),
            _ => return,
        },
        None => return,
    };
    let frame = Frame::new()
        .fill(colors().card)
        .inner_margin(Margin::symmetric(SIDE, 10));
    egui::Panel::top(Id::unique(("pide", id)))
        .frame(frame)
        .show(ui, |ui| {
            // Sin conversación no hay a dónde volver.
            let button = t!("chat.back");
            let room = match readable {
                true => style::width_of(ui, &[&button]),
                false => 0.0,
            };
            style::entry(
                ui,
                room,
                |ui| {
                    ui.horizontal(|ui| {
                        Icon::Waiting.show(ui);
                        ui.add(Label::new(style::strong(why)).wrap());
                    });
                },
                |ui| {
                    if readable && style::secondary(ui, button.clone()).clicked() {
                        session.chat.show_terminal(false);
                    }
                },
            );
        });
}

/// Qué se está mirando.
pub struct Scene<'a> {
    pub keyboard: Id,
    pub interactive: bool,
    pub branch: Option<&'a str>,
}

/// La conversación completa. Responde el pedido para una sesión que ya terminó.
pub fn show(ui: &mut Ui, session: &mut Session, scene: &Scene<'_>) -> Option<String> {
    let id = session.id;
    let activity = session.activity();
    let super::Work::Agent(agent) = &mut session.work else {
        return None;
    };
    let chat = &mut session.chat;
    if !chat.has_draft
        && let Some(draft) = agent.draft()
    {
        chat.has_draft = true;
        chat.text = draft.to_owned();
    }
    let ask = agent.ask().map(|ask| {
        let question = ask.question().map(|question| question.text.clone());
        (ask.number, question.unwrap_or_default())
    });
    if chat.ask != ask {
        chat.ask = ask;
        chat.choice = 0;
        chat.picked.clear();
    }

    let background = colors().terminal.background;
    let frame = Frame::new().fill(background).inner_margin(Margin {
        left: SIDE,
        right: SIDE,
        top: 10,
        bottom: 14,
    });
    let mut left = None;
    egui::Panel::bottom(Id::unique(("pedido", id)))
        .frame(frame)
        .show(ui, |ui| left = request(ui, chat, agent, scene, activity));
    let frame = Frame::new().fill(background);
    egui::CentralPanel::default().frame(frame).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let room = ui.available_height();
        ScrollArea::vertical()
            .id_salt(("conversación", id))
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            // El canal va en el margen de cada bloque.
            .content_margin(0.0)
            .show(ui, |ui| {
                ui.add_space((room - chat.height).max(0.0));
                let top = ui.cursor().top();
                blocks(ui, chat, agent, activity);
                let height = ui.cursor().top() - top;
                if (height - chat.height).abs() > 0.5 {
                    chat.height = height;
                    ui.ctx().request_repaint();
                }
            });
    });
    left
}

/// Un bloque, con su separación del que sigue.
fn part(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .inner_margin(Margin::symmetric(SIDE, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
            ui.spacing_mut().interact_size.y = 18.0;
            content(ui);
        });
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 1.0));
    let line = Stroke::new(1.0, colors().line.gamma_multiply(0.6));
    ui.painter().hline(rect.x_range(), rect.center().y, line);
}

fn blocks(ui: &mut Ui, chat: &mut Chat, agent: &mut AgentSession, activity: Activity) {
    let place = agent.place().clone();
    let all = agent.blocks();
    let first = all.len().saturating_sub(STEP + chat.earlier);
    if first > 0 {
        part(ui, |ui| {
            if style::compact(ui, t!("chat.earlier")).clicked() {
                chat.earlier += STEP;
            }
        });
    }
    let mut opening = first == 0;
    let title = format!("{} · claude", place::shorten(&place.cwd));
    let mut index = first;
    while index < all.len() {
        // Lo que se leyó seguido va junto.
        let is_read = |block: &Block| {
            matches!(
                block,
                Block::Tool(Tool {
                    kind: Kind::Read(_) | Kind::Search(_),
                    ..
                })
            )
        };
        let mut end = index + 1;
        if is_read(&all[index]) {
            end += all[end..].iter().take_while(|block| is_read(block)).count();
        }
        part(ui, |ui| {
            if std::mem::take(&mut opening) {
                ui.label(code(&title, colors().text));
            }
            for (at, block) in all.iter().enumerate().take(end).skip(index) {
                one(ui, &mut chat.whole, at, block, &place);
            }
        });
        index = end;
    }
    if opening {
        part(ui, |ui| {
            ui.label(code(&title, colors().text));
        });
    }
    for text in agent.sent() {
        part(ui, |ui| prompt(ui, text, colors().text));
    }
    let said = all.iter().rev().find_map(|block| match block {
        Block::Error(text) => Some(text.trim_end_matches('.')),
        _ => None,
    });
    if activity == Activity::Cut
        && let Some(reason) = agent.reason()
        && said != Some(reason.trim_end_matches('.'))
    {
        boxed(ui, colors().error, |ui| {
            ui.add(Label::new(code(&reason, colors().error)).wrap());
        });
    }
    let answer = agent.ask().and_then(|ask| question(ui, chat, ask, &place));
    if let Some(answer) = answer {
        respond(chat, agent, answer);
    }
}

/// Un recuadro que pide atención.
fn boxed(ui: &mut Ui, color: Color32, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(colors().panel)
        .stroke(Stroke::new(1.0, color))
        .corner_radius(8)
        .inner_margin(12)
        .outer_margin(Margin::symmetric(SIDE, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            content(ui);
        });
}

fn code(text: &str, color: Color32) -> RichText {
    style::code(text).color(color)
}

/// Un texto con partes de distinto color, que puede ocupar varias líneas.
fn line(ui: &mut Ui, parts: &[(&str, Color32)]) {
    let mut job = egui::text::LayoutJob::default();
    let font = egui::FontId::monospace(13.0);
    for (text, color) in parts {
        let format = egui::TextFormat::simple(font.clone(), *color);
        job.append(text, 0.0, format);
    }
    ui.add(Label::new(job).wrap());
}

fn prompt(ui: &mut Ui, text: &str, color: Color32) {
    line(ui, &[("> ", colors().accent), (text, color)]);
}

/// Algo que dice o hace el agente, con su punto a la izquierda.
fn step(ui: &mut Ui, color: Color32, content: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (rect, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 3.5, color);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
    });
}

fn one(ui: &mut Ui, whole: &mut HashSet<usize>, index: usize, block: &Block, place: &Place) {
    match block {
        Block::Prompt(text) | Block::LocalCommand(text) => prompt(ui, text, colors().strong),
        Block::Text(text) | Block::LocalOutput(text) => {
            step(ui, colors().ok, |ui| markdown::show_fixed(ui, text))
        }
        Block::Interrupted => step(ui, colors().warn, |ui| {
            line(ui, &[(&t!("chat.interrupted"), colors().text)]);
        }),
        Block::Error(text) => boxed(ui, colors().error, |ui| {
            ui.add(Label::new(code(text, colors().error)).wrap());
        }),
        Block::Tool(tool) => {
            ui.push_id(index, |ui| tool_block(ui, whole, index, tool, place))
                .inner
        }
    }
}

/// Un archivo, contado desde donde trabaja el agente.
fn path(path: &str, place: &Place) -> String {
    let path = Path::new(path);
    for root in [&place.root, &place.cwd] {
        if let Ok(rest) = path.strip_prefix(root) {
            return rest.display().to_string();
        }
    }
    place::shorten(path)
}

fn tool_block(ui: &mut Ui, whole: &mut HashSet<usize>, index: usize, tool: &Tool, place: &Place) {
    let (strong, file) = (colors().strong, colors().busy);
    let failed = tool.outcome.as_ref().filter(|outcome| outcome.failed);
    let color = match &tool.outcome {
        None => colors().busy,
        Some(outcome) if outcome.failed => colors().error,
        Some(_) => colors().ok,
    };
    let mut show_failure = true;
    match &tool.kind {
        Kind::Read(file_path) => step(ui, color, |ui| {
            let name = path(file_path, place);
            line(
                ui,
                &[(&t!("chat.read"), strong), (" ", strong), (&name, file)],
            );
        }),
        Kind::Search(pattern) => step(ui, color, |ui| {
            let what = [
                (&*t!("chat.search"), strong),
                (" ", strong),
                (pattern, file),
            ];
            line(ui, &what);
        }),
        Kind::Edit { path: name, lines } => {
            step(ui, color, |ui| line(ui, &[(&t!("chat.edit"), strong)]));
            ui.add_space(4.0);
            change(ui, whole, index, &path(name, place), lines);
        }
        Kind::Run(command) => {
            show_failure = false;
            run(ui, whole, index, tool, command, color, place);
        }
        Kind::Plan(plan) => {
            // Un plan que no se aprobó no es un error.
            show_failure = false;
            step(ui, color, |ui| {
                line(ui, &[(&t!("chat.plan"), colors().text)]);
                markdown::show_fixed(ui, plan);
            });
        }
        Kind::Questions(questions) => step(ui, color, |ui| {
            for question in questions {
                line(ui, &[(&question.text, strong)]);
                if let Some(answer) = &question.answer {
                    line(ui, &[("> ", colors().accent), (answer, colors().text)]);
                }
            }
        }),
        Kind::Other { name, about } => step(ui, color, |ui| {
            line(ui, &[(name, strong), (" ", strong), (about, colors().text)]);
        }),
    }
    if let Some(outcome) = failed.filter(|_| show_failure) {
        output(ui, whole, index, &outcome.text);
    }
}

/// Un comando y lo que respondió.
fn run(
    ui: &mut Ui,
    whole: &mut HashSet<usize>,
    index: usize,
    tool: &Tool,
    command: &str,
    color: Color32,
    place: &Place,
) {
    let folder = path(&tool.folder, place);
    let elsewhere = Path::new(&tool.folder) != place.cwd && !folder.is_empty();
    let place = match elsewhere {
        true => format!(" {}", t!("chat.in", folder = folder)),
        false => String::new(),
    };
    let copy = t!("chat.copy");
    let room = style::width_of(ui, &[&copy]);
    style::entry(
        ui,
        room,
        |ui| {
            step(ui, color, |ui| {
                let what = [
                    (&*t!("chat.run"), colors().strong),
                    (" ", colors().strong),
                    (command, colors().warn),
                    (&place, colors().text),
                ];
                line(ui, &what);
            });
        },
        |ui| {
            if style::small(ui, copy.clone()).clicked() {
                ui.copy_text(command.to_owned());
            }
        },
    );
    match &tool.outcome {
        None => {}
        Some(Outcome { text, failed }) if !text.trim().is_empty() => {
            if *failed {
                verdict(ui, Icon::Error, &t!("chat.failed"), colors().error);
            }
            output(ui, whole, index, text);
        }
        Some(Outcome { failed: true, .. }) => {
            verdict(ui, Icon::Error, &t!("chat.failed"), colors().error);
        }
        Some(_) => verdict(ui, Icon::Ready, &t!("chat.no_errors"), colors().ok),
    }
}

fn verdict(ui: &mut Ui, icon: Icon, text: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        icon.show(ui);
        ui.label(code(text, color));
    });
}

/// Un recuadro con su contenido pegado al borde.
fn sheet(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .stroke(Stroke::new(1.0, colors().line))
        .corner_radius(6)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            content(ui);
        });
}

/// Lo que respondió un comando: el comienzo y, si se pide, el resto.
fn output(ui: &mut Ui, whole: &mut HashSet<usize>, index: usize, text: &str) {
    let count = text.lines().count();
    let is_whole = count <= SHORT || whole.contains(&index);
    sheet(ui, |ui| {
        let shown: String = match is_whole {
            true => text.to_owned(),
            false => text.lines().take(SHORT).collect::<Vec<_>>().join("\n"),
        };
        Frame::new()
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(Label::new(code(&shown, colors().text)).wrap());
            });
        rest(ui, whole, index, count, Some(text));
    });
}

/// El pie de algo largo: cuánto falta, y cómo verlo o copiarlo.
fn rest(ui: &mut Ui, whole: &mut HashSet<usize>, index: usize, count: usize, text: Option<&str>) {
    if count <= SHORT {
        return;
    }
    let is_whole = whole.contains(&index);
    let radius = CornerRadius {
        sw: 5,
        se: 5,
        ..CornerRadius::ZERO
    };
    Frame::new()
        .fill(colors().panel)
        .corner_radius(radius)
        .inner_margin(Margin {
            left: 12,
            right: 6,
            top: 4,
            bottom: 4,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if !is_whole {
                    let missing = i18n::count("chat.missing", count - SHORT);
                    ui.label(code(&missing, colors().text));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(text) = text
                        && style::small(ui, t!("chat.copy")).clicked()
                    {
                        ui.copy_text(text.to_owned());
                    }
                    let name = match is_whole {
                        true => t!("chat.less"),
                        false => t!("chat.all"),
                    };
                    if style::compact(ui, name).clicked() && !whole.remove(&index) {
                        whole.insert(index);
                    }
                });
            });
        });
}

/// Un archivo y las líneas que cambian.
fn change(ui: &mut Ui, whole: &mut HashSet<usize>, index: usize, name: &str, lines: &[Line]) {
    sheet(ui, |ui| {
        let radius = CornerRadius {
            nw: 5,
            ne: 5,
            ..CornerRadius::ZERO
        };
        Frame::new()
            .fill(colors().panel)
            .corner_radius(radius)
            .inner_margin(Margin::symmetric(10, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(Label::new(code(name, colors().busy)).wrap());
            });
        let is_whole = lines.len() <= SHORT || whole.contains(&index);
        let shown = if is_whole { lines.len() } else { SHORT };
        for line in &lines[..shown] {
            change_line(ui, line);
        }
        rest(ui, whole, index, lines.len(), None);
    });
}

fn change_line(ui: &mut Ui, line: &Line) {
    let (sign, color) = match line.change {
        Change::Same => (' ', colors().text),
        Change::Added => ('+', colors().ok),
        Change::Removed => ('-', colors().error),
    };
    let fill = match line.change {
        Change::Same => Color32::TRANSPARENT,
        _ => color.gamma_multiply(0.12),
    };
    Frame::new()
        .fill(fill)
        .inner_margin(Margin::symmetric(10, 0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Lo que no cabe sigue bajo el texto, no bajo el número.
            let number = format!("{:>4}  {sign} ", line.number);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(code(&number, color));
                ui.vertical(|ui| ui.add(Label::new(code(&line.text, color)).wrap()));
            });
        });
}

/// Lo que se elige para responder, en orden.
enum Choice {
    Send(Response),
    /// Una de varias que se pueden elegir a la vez.
    Pick,
    /// Hay que escribirla.
    Write,
}

/// Las opciones de lo que pregunta: su texto, su explicación y qué pasa al elegirla.
fn choices(ask: &Ask) -> Vec<(String, String, Choice)> {
    let plain = |text: Cow<'_, str>, choice| (text.into_owned(), String::new(), choice);
    if let Some(question) = ask.question() {
        let options = question.options.iter().map(|(name, detail)| {
            let choice = match question.many {
                true => Choice::Pick,
                false => Choice::Send(Response::Answer(name.clone())),
            };
            (name.clone(), detail.clone(), choice)
        });
        let other = plain(t!("chat.other_answer"), Choice::Write);
        return options.chain([other]).collect();
    }
    let mut all = vec![plain(t!("chat.yes"), Choice::Send(Response::Allow))];
    if ask.can_allow_in_session() {
        let choice = Choice::Send(Response::AllowInSession);
        all.push(plain(t!("chat.yes_in_session"), choice));
    }
    all.push(plain(t!("chat.no"), Choice::Write));
    all
}

/// Lo que el agente espera que se decida, con sus opciones.
fn question(ui: &mut Ui, chat: &mut Chat, ask: &Ask, place: &Place) -> Option<Response> {
    let options = choices(ask);
    if let Kind::Plan(plan) = &ask.kind {
        part(ui, |ui| {
            step(ui, colors().ok, |ui| {
                line(ui, &[(&t!("chat.plan"), colors().text)]);
                markdown::show_fixed(ui, plan);
            });
        });
    }
    // Lo que se va a cambiar, antes de decidir.
    if let Kind::Edit { path: name, lines } = &ask.kind {
        part(ui, |ui| {
            change(ui, &mut chat.whole, usize::MAX, &path(name, place), lines);
        });
    }
    let mut chosen = None;
    boxed(ui, colors().accent, |ui| {
        heading(ui, ask, place);
        for (index, (name, detail, choice)) in options.iter().enumerate() {
            let is_picked = chat.picked.contains(&index);
            let mark = match choice {
                Choice::Pick if is_picked => "[x] ",
                Choice::Pick => "[ ] ",
                _ => "",
            };
            if option(ui, index, chat.choice == index, mark, name, detail) {
                chat.choice = index;
                chosen = pick(chat, choice, index);
            }
        }
        let is_many = options.iter().any(|(_, _, it)| matches!(it, Choice::Pick));
        if is_many && style::primary(ui, !chat.picked.is_empty(), t!("chat.answer")).clicked() {
            chosen = Some(all_picked(chat, &options));
        }
    });
    chosen
}

fn heading(ui: &mut Ui, ask: &Ask, place: &Place) {
    let strong = colors().strong;
    let around = |ui: &mut Ui, text: &str, what: &str, color: Color32| {
        // El texto dice dónde va lo que se nombra, porque cambia con el idioma.
        let (before, after) = text.split_once("{}").unwrap_or((text, ""));
        line(ui, &[(before, strong), (what, color), (after, strong)]);
    };
    match &ask.kind {
        Kind::Edit { path: name, .. } => {
            let name = path(name, place);
            around(ui, &t!("chat.ask_edit"), &name, colors().busy);
        }
        Kind::Read(name) => {
            let name = path(name, place);
            around(ui, &t!("chat.ask_read"), &name, colors().busy);
        }
        Kind::Run(command) => around(ui, &t!("chat.ask_run"), command, colors().warn),
        Kind::Search(what) => around(ui, &t!("chat.ask_search"), what, colors().busy),
        Kind::Plan(_) => line(ui, &[(&t!("chat.ask_plan"), strong)]),
        Kind::Questions(_) => {
            let text = ask.question().map_or("", |question| &question.text);
            line(ui, &[(text, strong)]);
        }
        Kind::Other { name, about } => {
            around(ui, &t!("chat.ask_other"), name, colors().busy);
            if !about.is_empty() {
                line(ui, &[(about, colors().text)]);
            }
        }
    }
}

/// Una opción de la pregunta. Responde si se eligió con el mouse.
fn option(ui: &mut Ui, index: usize, on: bool, mark: &str, name: &str, detail: &str) -> bool {
    let (fill, color) = match on {
        true => (colors().selected, colors().strong),
        false => (Color32::TRANSPARENT, colors().text),
    };
    let inner = Frame::new()
        .fill(fill)
        .corner_radius(4)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let arrow = if on { "❯ " } else { "  " };
            let text = format!("{arrow}{}. {mark}{name}", index + 1);
            let detail = match detail.is_empty() {
                true => String::new(),
                false => format!(" · {detail}"),
            };
            let parts = [(text, color), (detail, colors().text)];
            let mut job = egui::text::LayoutJob::default();
            for (text, color) in parts {
                let font = egui::FontId::monospace(13.0);
                job.append(&text, 0.0, egui::TextFormat::simple(font, color));
            }
            // El texto lo dice la opción completa.
            let galley = {
                job.wrap.max_width = ui.available_width();
                ui.fonts_mut(|fonts| fonts.layout_job(job))
            };
            let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
            ui.painter().galley(rect.min, galley, color);
        });
    let id = ui.scope_id().with(("opción", index));
    let response = ui.interact(inner.response.rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
    if response.hovered() && !on {
        let line = Stroke::new(1.0, colors().line);
        let rect = response.rect;
        ui.painter()
            .rect_stroke(rect, 4.0, line, egui::StrokeKind::Inside);
    }
    style::focus_ring(ui, response.rect, &response);
    response.clicked()
}

/// Elegir una opción: responde, la marca o espera a que se escriba.
fn pick(chat: &mut Chat, choice: &Choice, index: usize) -> Option<Response> {
    match choice {
        Choice::Send(response) => Some(response.clone()),
        Choice::Pick => {
            match chat.picked.iter().position(|picked| *picked == index) {
                Some(at) => {
                    chat.picked.remove(at);
                }
                None => chat.picked.push(index),
            }
            None
        }
        Choice::Write => None,
    }
}

fn all_picked(chat: &Chat, options: &[(String, String, Choice)]) -> Response {
    let mut picked = chat.picked.clone();
    picked.sort_unstable();
    let names: Vec<_> = picked.iter().map(|at| &*options[*at].0).collect();
    Response::Answer(names.join(", "))
}

fn respond(chat: &mut Chat, agent: &mut AgentSession, response: Response) {
    agent.respond(response);
    chat.text.clear();
}

/// Dónde trabaja y la línea donde se le escribe. Responde el pedido para una sesión que terminó.
fn request(
    ui: &mut Ui,
    chat: &mut Chat,
    agent: &mut AgentSession,
    scene: &Scene<'_>,
    activity: Activity,
) -> Option<String> {
    let options = agent.ask().map(choices);
    let is_question = agent.ask().is_some_and(|ask| ask.question().is_some());
    ui.spacing_mut().interact_size.y = 18.0;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        let folder = place::shorten(&agent.place().cwd);
        for text in [Some(&*folder), scene.branch].into_iter().flatten() {
            chip(ui, text);
        }
    });
    ui.add_space(2.0);

    // Las flechas y el número eligen mientras no se escribe otra cosa.
    let has_keyboard = ui.memory(|memory| memory.has_focus(scene.keyboard));
    let mut response = None;
    if has_keyboard
        && chat.text.is_empty()
        && let Some(options) = &options
    {
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        if pressed(Key::ArrowDown) {
            chat.choice = (chat.choice + 1) % options.len();
        }
        if pressed(Key::ArrowUp) {
            chat.choice = (chat.choice + options.len() - 1) % options.len();
        }
        if let Some(index) = digit(ui, options.len()) {
            chat.choice = index;
            response = pick(chat, &options[index].2, index);
        }
        if options.iter().any(|(_, _, it)| matches!(it, Choice::Pick)) && pressed(Key::Space) {
            let index = chat.choice;
            pick(chat, &options[index].2, index);
        }
    }
    if has_keyboard && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
        if options.is_some() && !is_question {
            response = Some(Response::Deny(String::new()));
        } else if activity == Activity::Working {
            agent.interrupt();
        }
    }
    // Mayúsculas y Enter agrega una línea.
    let sends =
        has_keyboard && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));

    let hint = match &options {
        Some(_) if is_question => t!("chat.hint_question"),
        Some(_) => t!("chat.hint_permission"),
        None => t!("chat.hint"),
    };
    if let Some(seen) = chat.held {
        if agent.has_typed() {
            chat.held = Some(Instant::now());
        } else if seen.elapsed() >= SETTLED {
            chat.held = None;
        }
        ui.ctx().request_repaint_after(SETTLED);
    }
    if chat.held.is_some() {
        held(ui, chat);
    }
    field(ui, chat, scene, &hint);

    if sends && response.is_none() {
        let text = chat.text.trim().to_owned();
        response = match &options {
            None if text.is_empty() => None,
            // Enviarlo borraría lo que hay escrito ahí.
            None if agent.has_typed() => {
                chat.held = Some(Instant::now());
                ui.ctx().request_repaint();
                None
            }
            None => {
                chat.text.clear();
                if !agent.terminal.is_running() {
                    return Some(text);
                }
                agent.say(ui.ctx(), &text);
                None
            }
            Some(_) if !text.is_empty() && is_question => Some(Response::Answer(text)),
            Some(_) if !text.is_empty() => Some(Response::Deny(text)),
            Some(options) if !chat.picked.is_empty() => Some(all_picked(chat, options)),
            Some(options) => match &options[chat.choice.min(options.len() - 1)].2 {
                Choice::Write if !is_question => Some(Response::Deny(String::new())),
                choice => {
                    let index = chat.choice;
                    pick(chat, choice, index)
                }
            },
        };
    }
    if let Some(response) = response {
        respond(chat, agent, response);
    }
    None
}

/// Por qué no se envió, y cómo ir a verlo.
fn held(ui: &mut Ui, chat: &mut Chat) {
    let see = t!("chat.see_terminal");
    let room = style::width_of(ui, &[&see]);
    let why = |ui: &mut Ui| {
        ui.horizontal(|ui| {
            style::warning_icon(ui);
            ui.add(Label::new(style::strong(t!("chat.typed"))).wrap());
        });
    };
    let clicked = style::entry(ui, room, why, |ui| {
        style::secondary(ui, see.clone()).clicked()
    });
    if clicked {
        chat.show_terminal(true);
        chat.is_visit = true;
    }
    ui.add_space(2.0);
}

/// Un número escrito, si hay una opción con él.
fn digit(ui: &Ui, count: usize) -> Option<usize> {
    ui.input_mut(|input| {
        let at = input.events.iter().position(|event| {
            let egui::Event::Text(text) = event else {
                return false;
            };
            let number = text.parse::<usize>();
            number.is_ok_and(|number| (1..=count).contains(&number))
        })?;
        let egui::Event::Text(text) = input.events.remove(at) else {
            return None;
        };
        Some(text.parse::<usize>().ok()? - 1)
    })
}

fn chip(ui: &mut Ui, text: &str) {
    // Lo que no cabe junto al anterior va debajo; solo en su propia fila se corta.
    let font = egui::FontId::monospace(12.0);
    let width = style::line(ui, text, font, colors().text, f32::INFINITY)
        .size()
        .x;
    if width + 14.0 > ui.available_size_before_wrap().x && ui.cursor().left() > ui.max_rect().left()
    {
        ui.end_row();
    }
    Frame::new()
        .stroke(Stroke::new(1.0, colors().line))
        .corner_radius(4)
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| {
            let text = RichText::new(text).monospace().size(12.0);
            ui.add(Label::new(text).wrap_mode(TextWrapMode::Truncate));
        });
}

fn field(ui: &mut Ui, chat: &mut Chat, scene: &Scene<'_>, hint: &str) {
    let has_keyboard = ui.memory(|memory| memory.has_focus(scene.keyboard));
    let border = if has_keyboard {
        colors().accent
    } else {
        colors().line
    };
    Frame::new()
        .fill(colors().panel)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(10, 9))
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.label(code(">", colors().accent));
                let edit = TextEdit::multiline(&mut chat.text)
                    .id(scene.keyboard)
                    .font(egui::FontId::monospace(13.0))
                    .text_color(colors().strong)
                    .hint_text(style::code(hint))
                    .desired_rows(1)
                    .desired_width(f32::INFINITY)
                    .interactive(scene.interactive)
                    .frame(Frame::NONE)
                    .margin(Margin::ZERO);
                let response = ScrollArea::vertical()
                    .id_salt(("texto", scene.keyboard))
                    .max_height(180.0)
                    .show(ui, |ui| ui.add(edit))
                    .inner;
                response.widget_info(|| {
                    let mut info = WidgetInfo::labeled(Role::MultilineTextInput, true, hint);
                    info.current_text_value = Some(chat.text.clone());
                    info
                });
                // Como en la terminal: si nadie tiene el teclado, se le escribe al agente.
                if scene.interactive && ui.memory(|memory| memory.focused().is_none()) {
                    response.request_focus();
                }
            });
        });
}
