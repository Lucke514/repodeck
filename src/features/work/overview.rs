//! Los agentes de todos los workspaces abiertos, agrupados por lo que necesitan.

use eframe::egui::{
    self, Align, Label, Layout, RichText, TextWrapMode, Ui, WidgetText, accesskit::Role, vec2,
};
use rust_i18n::t;

use super::checks::Summary;
use super::{Desk, Session, broken_commits, check_results};
use crate::core::dates;
use crate::core::i18n;
use crate::features::action::{
    Action, AgentAction, ChecksAction, Closing, CommitsAction, NavAction,
};
use crate::services::agent::{Activity, Session as AgentSession};
use crate::ui::style;
use crate::ui::theme::colors;

const PLACE_WIDTH: f32 = 170.0;
const SINCE_WIDTH: f32 = 84.0;
/// Lo menos que ocupa el título de un agente con los botones al lado.
const TITLE_WIDTH: f32 = 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Waiting,
    Working,
    Ended,
}

impl Group {
    const ALL: [Self; 3] = [Self::Waiting, Self::Working, Self::Ended];

    fn of(activity: Activity) -> Self {
        match activity {
            Activity::Waiting(_) => Self::Waiting,
            // Uno que no informa su estado puede estar trabajando.
            Activity::Working | Activity::Open => Self::Working,
            Activity::Idle | Activity::Done | Activity::Cut | Activity::Closed => Self::Ended,
        }
    }

    fn title(self) -> String {
        match self {
            Self::Waiting => t!("overview.waiting"),
            Self::Working => t!("overview.working"),
            Self::Ended => t!("overview.ended"),
        }
        .into_owned()
    }
}

/// Cuántos esperan a la persona, en todos los workspaces.
pub fn waiting(desks: &[Desk]) -> usize {
    desks.iter().map(Desk::waiting).sum()
}

/// Los agentes que esperan a la persona, en todos los workspaces: primero el que lleva más tiempo.
pub fn waiting_sessions(desks: &[Desk]) -> Vec<(&Desk, &Session)> {
    let mut found: Vec<_> = desks
        .iter()
        .flat_map(|desk| desk.sessions.iter().map(move |session| (desk, session)))
        .filter(|(_, session)| session.waits())
        .collect();
    found.sort_by_key(|(_, session)| session.since);
    found
}

pub fn show(ui: &mut Ui, desks: &[Desk], actions: &mut Vec<Action>) {
    let mut agents: Vec<_> = desks
        .iter()
        .flat_map(|desk| desk.sessions.iter().map(move |session| (desk, session)))
        .filter_map(|(desk, session)| {
            let agent = session.agent()?;
            let group = Group::of(session.activity());
            let buttons = buttons(desk, session, agent, group);
            Some((desk, session, agent, group, buttons))
        })
        .collect();
    let frame = egui::Frame::new().inner_margin(24);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        // El canal va en el margen de la página.
        .content_margin(0.0)
        .show(ui, |ui| {
            frame.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                header(ui, waiting(desks), actions);
                if agents.is_empty() {
                    ui.label(t!("overview.none"));
                }
                // El mismo para todas las filas: así las columnas quedan alineadas.
                let widths = agents.iter().map(|(.., buttons)| {
                    let names: Vec<_> = buttons.iter().map(|button| &*button.text).collect();
                    style::width_of(ui, &names)
                });
                let room = widths.fold(0.0, f32::max);
                for group in Group::ALL {
                    let rows: Vec<_> = agents
                        .iter_mut()
                        .filter(|(.., of, _)| *of == group)
                        .collect();
                    if rows.is_empty() {
                        continue;
                    }
                    ui.add_space(14.0);
                    let title = RichText::new(group.title()).size(18.0);
                    ui.label(title.color(colors().strong));
                    table(ui, |ui| {
                        for (index, (desk, session, agent, _, buttons)) in
                            rows.into_iter().enumerate()
                        {
                            if index > 0 {
                                let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 1.0));
                                ui.painter().rect_filled(rect, 0.0, colors().line);
                            }
                            ui.push_id(session.id, |ui| {
                                let buttons = std::mem::take(buttons);
                                row(ui, desk, session, agent, group, (buttons, room), actions);
                            });
                        }
                    });
                }
            });
        });
}

fn header(ui: &mut Ui, waiting: usize, actions: &mut Vec<Action>) {
    style::trailing(ui, |ui| {
        if style::primary(ui, true, t!("work.new_agent")).clicked() {
            actions.push(Action::Agent(AgentAction::AskNew(None)));
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let title = match waiting {
                0 => t!("overview.nobody_waits").into_owned(),
                count => i18n::count("tabs.waiting", count),
            };
            line(ui, RichText::new(title).size(28.0).color(colors().strong));
        });
    });
}

fn table(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(colors().card)
        .stroke(egui::Stroke::new(1.0, colors().line))
        .corner_radius(10)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            content(ui);
        });
}

pub(super) fn line(ui: &mut Ui, text: RichText) {
    ui.add(Label::new(text).wrap_mode(TextWrapMode::Truncate));
}

/// Dos líneas, una sobre otra, del ancho pedido.
fn lines(ui: &mut Ui, width: f32, top: f32, title: RichText, detail: impl Into<WidgetText>) {
    ui.allocate_ui_with_layout(vec2(width, 40.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.add_space(top);
        line(ui, title);
        ui.add(Label::new(detail).wrap_mode(TextWrapMode::Truncate));
    });
}

fn row(
    ui: &mut Ui,
    desk: &Desk,
    session: &Session,
    agent: &AgentSession,
    group: Group,
    (mut buttons, room): (Vec<Button>, f32),
    actions: &mut Vec<Action>,
) {
    let margin = egui::Margin::symmetric(16, 12);
    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        // Sin lugar para el título al lado, los botones van debajo.
        let others = PLACE_WIDTH + SINCE_WIDTH + 40.0;
        let is_narrow = ui.available_width() - room - others < TITLE_WIDTH;
        // El alto se fija antes: así cada columna queda al medio de la fila.
        let size = vec2(ui.available_width(), 40.0);
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if !is_narrow {
                let buttons = std::mem::take(&mut buttons);
                let size = vec2(room, 40.0);
                ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
                    ui.set_width(room);
                    put(ui, session, buttons, actions);
                });
                ui.add_space(8.0);
            }
            let since = session.seconds();
            ui.allocate_ui_with_layout(
                vec2(SINCE_WIDTH, 40.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_width(SINCE_WIDTH);
                    // El que trabaja lleva un rato así; a los demás les pasó algo hace un rato.
                    let text = match group {
                        Group::Working => dates::span(since),
                        _ => dates::elapsed(since),
                    };
                    line(ui, RichText::new(text));
                },
            );
            ui.add_space(8.0);
            let workspace = style::strong(desk.workspace.name());
            lines(ui, PLACE_WIDTH, 3.0, workspace, session.place());
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                check_results::icon(&desk.checks, session).show(ui);
                let title = RichText::new(session.title()).size(16.0);
                let detail = match agent.reason() {
                    Some(reason) if group != Group::Working => {
                        format!("{}: {reason}", session.state())
                    }
                    _ => session.state(),
                };
                let width = ui.available_width();
                let detail: WidgetText = match check_results::row_note(&desk.checks, session, true)
                {
                    Some((warning, color)) => {
                        let warning = (&*warning, color);
                        style::warned(ui, &detail, warning, width).0.into()
                    }
                    None => detail.into(),
                };
                lines(ui, width, 0.0, title.color(colors().strong), detail);
            });
        });
        if is_narrow {
            ui.add_space(8.0);
            let size = vec2(ui.available_width(), 34.0);
            ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                put(ui, session, buttons, actions);
            });
        }
    });
}

struct Button {
    primary: bool,
    text: String,
    action: Action,
}

/// Los de una fila, desde la derecha.
fn buttons(desk: &Desk, session: &Session, agent: &AgentSession, group: Group) -> Vec<Button> {
    let id = session.id;
    let mut buttons = Vec::new();
    let mut put = |primary: bool, text: std::borrow::Cow<'_, str>, action: Action| {
        buttons.push(Button {
            primary,
            text: text.into_owned(),
            action,
        });
    };
    if agent.terminal.is_running() {
        if group == Group::Ended {
            let close = Action::Nav(NavAction::Close(Closing::Session(id)));
            put(false, t!("work.close"), close);
        } else {
            let stop = Action::Agent(AgentAction::Stop(id));
            put(false, t!("agent.stop"), stop);
            let restart = Action::Agent(AgentAction::AskRestart(id, None));
            put(false, t!("agent.restart"), restart);
        }
    } else if agent.can_resume() && !agent.is_forgotten() {
        let resume = Action::Agent(AgentAction::Resume(id));
        put(false, t!("agent.resume"), resume);
    } else {
        let close = Action::Nav(NavAction::Close(Closing::Session(id)));
        put(false, t!("work.close"), close);
    }
    let go = Action::Nav(NavAction::Select(id));
    put(group == Group::Waiting, t!("overview.go"), go);
    if broken_commits::summary(session, true).is_some() {
        let see = Action::Commits(CommitsAction::Show {
            id,
            from_row: false,
        });
        put(false, t!("commits.see"), see);
    }
    let mark = check_results::mark(&desk.checks, session);
    if mark.is_some_and(|mark| mark.summary == Summary::Unaccepted) {
        let review = Action::Checks(ChecksAction::Review(id));
        put(false, t!("checks.review_commands"), review);
    } else if check_results::has_results(&desk.checks, session) {
        let see = Action::Checks(ChecksAction::Show {
            id,
            from_row: false,
        });
        put(false, t!("checks.see"), see);
    }
    buttons
}

fn put(ui: &mut Ui, session: &Session, buttons: Vec<Button>, actions: &mut Vec<Action>) {
    for button in buttons {
        let shown = if button.primary {
            style::primary(ui, true, &button.text)
        } else {
            style::secondary(ui, &button.text)
        };
        // La misma palabra se repite en cada fila: se lee también de cuál es.
        let name = format!("{}, {}", button.text, session.title());
        style::name(&shown, Role::Button, &name);
        if shown.clicked() {
            let mut action = button.action;
            // Al cancelar lo que abra, el teclado vuelve a este botón.
            if let Action::Agent(AgentAction::AskRestart(_, opener)) = &mut action {
                *opener = Some(shown.id);
            }
            actions.push(action);
        }
    }
}
