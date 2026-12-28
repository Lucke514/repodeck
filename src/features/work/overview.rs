//! Los agentes de todos los workspaces abiertos, agrupados por lo que necesitan.

use std::time::Instant;

use eframe::egui::{
    self, Align, Label, Layout, RichText, TextWrapMode, Ui, WidgetText, accesskit::Role, vec2,
};
use rust_i18n::t;

use super::{Desk, Session, broken_commits};
use crate::core::dates;
use crate::core::i18n;
use crate::features::action::{Action, AgentAction, Closing, CommitsAction, NavAction};
use crate::services::agent::{Activity, Session as AgentSession};
use crate::ui::style;
use crate::ui::theme::colors;

const PLACE_WIDTH: f32 = 170.0;
const SINCE_WIDTH: f32 = 84.0;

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

pub fn show(ui: &mut Ui, desks: &[Desk], actions: &mut Vec<Action>) {
    let agents: Vec<_> = desks
        .iter()
        .flat_map(|desk| desk.sessions.iter().map(move |session| (desk, session)))
        .filter_map(|(desk, session)| Some((desk, session, session.agent()?)))
        .collect();
    let frame = egui::Frame::new().inner_margin(24);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            frame.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                header(ui, waiting(desks), actions);
                if agents.is_empty() {
                    ui.label(t!("overview.none"));
                }
                for group in Group::ALL {
                    let rows: Vec<_> = agents
                        .iter()
                        .filter(|(_, session, _)| Group::of(session.activity()) == group)
                        .collect();
                    if rows.is_empty() {
                        continue;
                    }
                    ui.add_space(14.0);
                    let title = RichText::new(group.title()).size(18.0);
                    ui.label(title.color(colors().strong));
                    table(ui, |ui| {
                        for (index, (desk, session, agent)) in rows.into_iter().enumerate() {
                            if index > 0 {
                                let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 1.0));
                                ui.painter().rect_filled(rect, 0.0, colors().line);
                            }
                            ui.push_id(session.id, |ui| {
                                row(ui, desk, session, agent, group, actions);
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

fn line(ui: &mut Ui, text: RichText) {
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
    actions: &mut Vec<Action>,
) {
    let margin = egui::Margin::symmetric(16, 12);
    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        // El alto se fija antes: así cada columna queda al medio de la fila.
        let size = vec2(ui.available_width(), 40.0);
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            buttons(ui, session, agent, group, actions);
            ui.add_space(8.0);
            let since = Instant::now().duration_since(session.since).as_secs();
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
                session.icon().show(ui);
                let title = RichText::new(session.title()).size(16.0);
                let detail = match agent.reason() {
                    Some(reason) if group != Group::Working => {
                        format!("{}: {reason}", session.state())
                    }
                    _ => session.state(),
                };
                let width = ui.available_width();
                let detail: WidgetText = match broken_commits::summary(session, true) {
                    Some(warning) => {
                        let warning = (&*warning, colors().warn);
                        style::warned(ui, &detail, warning, width).0.into()
                    }
                    None => detail.into(),
                };
                lines(ui, width, 0.0, title.color(colors().strong), detail);
            });
        });
    });
}

fn buttons(
    ui: &mut Ui,
    session: &Session,
    agent: &AgentSession,
    group: Group,
    actions: &mut Vec<Action>,
) {
    let id = session.id;
    let mut put = |ui: &mut Ui, primary: bool, text: String, action: Action| {
        let button = if primary {
            style::primary(ui, true, &text)
        } else {
            style::secondary(ui, &text)
        };
        // La misma palabra se repite en cada fila: se lee también de cuál es.
        let name = format!("{text}, {}", session.title());
        style::name(&button, Role::Button, &name);
        if button.clicked() {
            actions.push(action);
        }
    };
    if agent.terminal.is_running() {
        if group == Group::Ended {
            let close = Action::Nav(NavAction::Close(Closing::Session(id)));
            put(ui, false, t!("work.close").into_owned(), close);
        } else {
            let stop = Action::Agent(AgentAction::Stop(id));
            put(ui, false, t!("agent.stop").into_owned(), stop);
            let restart = Action::Agent(AgentAction::AskRestart(id));
            put(ui, false, t!("agent.restart").into_owned(), restart);
        }
    } else if agent.has_talked() && !agent.is_forgotten() {
        let resume = Action::Agent(AgentAction::Resume(id));
        put(ui, false, t!("agent.resume").into_owned(), resume);
    } else {
        let close = Action::Nav(NavAction::Close(Closing::Session(id)));
        put(ui, false, t!("work.close").into_owned(), close);
    }
    let go = Action::Nav(NavAction::Select(id));
    put(
        ui,
        group == Group::Waiting,
        t!("overview.go").into_owned(),
        go,
    );
    if broken_commits::summary(session, true).is_some() {
        let see = Action::Commits(CommitsAction::Show {
            id,
            from_row: false,
        });
        put(ui, false, t!("commits.see").into_owned(), see);
    }
}
