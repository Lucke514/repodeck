//! La pantalla de un workspace: su barra lateral y lo que se eligió ver.

use eframe::egui::{self, TextureHandle, Ui};

use super::dialog::Dialog;
use super::profile_card::{self, Card};
use super::{Desk, View, Workbench, agent, new_agent, repo, review, sidebar};
use crate::core::conversations::Conversations;
use crate::core::preferences::Preferences;
use crate::core::profile::Profile;
use crate::core::scripts::Reviewed;
use crate::features::action::{Action, AgentAction, ViewAction, update_notice};
use crate::features::panel;
use crate::features::specs;
use crate::services::environment::Environment;
use crate::services::update::Updater;
use crate::ui::signin::SignIn;
use crate::ui::style;
use crate::ui::theme::colors;

/// Con menos espacio que esto, dos agentes no caben uno al lado del otro.
const MIN_FOR_TWO: f32 = 760.0;

/// Lo de la app que esta pantalla muestra o usa.
pub struct Shell<'a> {
    pub environment: &'a mut Environment,
    pub updater: &'a Updater,
    pub profile: &'a Profile,
    pub photo: Option<&'a TextureHandle>,
    pub preferences: &'a mut Preferences,
    pub conversations: &'a Conversations,
    pub reviewed: &'a mut Reviewed,
}

/// Dibuja el workspace número `index`. Si la persona pidió Ajustes, responde con el botón del que
/// salió el pedido.
pub fn show(
    ui: &mut Ui,
    bench: &mut Workbench,
    shell: Shell<'_>,
    index: usize,
    interactive: bool,
    actions: &mut Vec<Action>,
) -> Option<egui::Id> {
    let Shell {
        environment,
        updater,
        profile,
        photo,
        preferences,
        conversations,
        reviewed,
    } = shell;
    let desk = &mut bench.desks[index];
    let mut asked = None;
    egui::Panel::left("repos")
        .default_size(272.0)
        .min_size(220.0)
        .show(ui, |ui| {
            let mut footer = |ui: &mut Ui, actions: &mut Vec<Action>| {
                update_notice(ui, updater, actions);
                let card = bench.card.as_mut();
                asked = footer(ui, profile, photo, card, preferences);
            };
            sidebar::show(ui, desk, &mut footer, actions);
        });
    let mut settings = None;
    match asked {
        Some(profile_card::Request::Open) => {
            bench.card = Some(Card::open(ui.ctx(), &environment.tools));
        }
        Some(profile_card::Request::Close) => bench.card = None,
        Some(profile_card::Request::Connect) => {
            bench.card = None;
            let signin = SignIn::start(ui.ctx(), &environment.tools);
            bench.dialog = Some(Dialog::SignIn(signin));
        }
        Some(profile_card::Request::Settings(opener)) => settings = Some(opener),
        None => {}
    }
    let frame = egui::Frame::new().fill(colors().panel);
    let content = egui::CentralPanel::default().frame(frame);
    let fits_two = ui.available_width() >= MIN_FOR_TWO;
    if let Some(pair) = bench.pair() {
        if fits_two {
            content.show(ui, |ui| show_pair(ui, bench, pair, interactive, actions));
            return settings;
        }
        // Al achicarse la ventana queda el que tiene el teclado.
        let right = agent::keyboard(pair.1);
        let has_right = ui.memory(|memory| memory.has_focus(right));
        bench.unpair(if has_right { pair.0 } else { pair.1 });
    }
    let index = bench.front().unwrap_or(index);
    let shown = bench.desks[index].shown().map(|session| session.id);
    let others = shown.filter(|_| fits_two).map(|id| others(bench, id));
    let others = others.unwrap_or_default();
    let desk = &mut bench.desks[index];
    content.show(ui, |ui| match &mut desk.view {
        _ if desk.is_gone => agent::gone(ui, desk),
        View::Session(id) => {
            let id = *id;
            let look = agent::Look {
                readiness: &bench.readiness,
                interactive,
                is_half: false,
                others: &others,
            };
            agent::show(ui, desk, id, &bench.catalogs, &look, actions);
        }
        View::Repo(name) => {
            let name = name.clone();
            repo::show(ui, desk, &name, &environment.tools, conversations, actions);
        }
        View::Start => {
            let agents = new_agent::Agents {
                readiness: &bench.readiness,
                catalogs: &mut bench.catalogs,
                conversations,
                tools: &environment.tools,
            };
            new_agent::start_view(ui, desk, agents, actions);
        }
        View::Changes => review::show(ui, desk, bench.seen.list(), actions),
        View::Panel(_) => show_panel(ui, desk, environment, reviewed, actions),
        View::Specs(view) => match view.show(ui) {
            Some(specs::Request::Close) => desk.show_last(),
            Some(specs::Request::Agent(prompt)) => actions.push(desk.ask(prompt)),
            Some(specs::Request::Edit(path)) => {
                actions.push(Action::View(ViewAction::EditFile(path)));
            }
            Some(specs::Request::Sdd) => {
                let section = panel::Section::Sdd;
                actions.push(Action::View(ViewAction::Configure(section)));
            }
            None => {}
        },
    });
    settings
}

/// Dos agentes, uno al lado del otro.
fn show_pair(
    ui: &mut Ui,
    bench: &mut Workbench,
    pair: (u64, u64),
    interactive: bool,
    actions: &mut Vec<Action>,
) {
    let rect = ui.available_rect_before_wrap();
    let (left, right) = rect.split_left_right_at_fraction(0.5);
    for (id, half) in [(pair.0, left), (pair.1, right)] {
        if let Some(index) = bench.desk_of(id) {
            let look = agent::Look {
                readiness: &bench.readiness,
                interactive,
                is_half: true,
                others: &[],
            };
            let desk = &mut bench.desks[index];
            let half = egui::UiBuilder::new().id_salt(id).max_rect(half);
            ui.scope_builder(half, |ui| {
                agent::show(ui, desk, id, &bench.catalogs, &look, actions);
            });
        }
    }
    let line = egui::Stroke::new(1.0, colors().line);
    ui.painter().vline(rect.center().x, rect.y_range(), line);
}

/// Los demás agentes, para ver uno a la vez que `id`.
fn others(bench: &Workbench, id: u64) -> Vec<agent::Other> {
    let sessions = bench
        .desks
        .iter()
        .flat_map(|desk| desk.sessions.iter().map(move |session| (desk, session)));
    sessions
        .filter(|(_, session)| session.id != id && session.agent().is_some())
        .map(|(desk, session)| agent::Other {
            id: session.id,
            title: session.title(),
            place: format!("{}, {}", desk.workspace.name(), session.place()),
        })
        .collect()
}

/// El pie de la barra lateral: quién usa la app y en qué idioma.
fn footer(
    ui: &mut Ui,
    profile: &Profile,
    photo: Option<&TextureHandle>,
    card: Option<&mut Card>,
    preferences: &mut Preferences,
) -> Option<profile_card::Request> {
    style::trailing(ui, |ui| {
        preferences.language_list(ui);
        let width = ui.available_width();
        profile_card::show(ui, width, profile, photo, card)
    })
}

fn show_panel(
    ui: &mut Ui,
    desk: &mut Desk,
    environment: &mut Environment,
    reviewed: &mut Reviewed,
    actions: &mut Vec<Action>,
) {
    let repos = desk.workspace.repos.iter();
    let repos: Vec<_> = repos.map(|repo| repo.name.clone()).collect();
    let View::Panel(panel) = &mut desk.view else {
        return;
    };
    let mut host = panel::Host {
        tools: &environment.tools,
        guard: &environment.guard,
        repos: &repos,
        reviewed,
    };
    let request = panel.show(ui, &mut host);
    let wrote_checks = panel.take_checks_written();
    // La barra lateral lo sabe al momento, sin esperar a releer el workspace.
    desk.rules_changed = panel.rules_pending().unwrap_or(desk.rules_changed);
    if panel.take_rules_turned_on() {
        actions.push(Action::Agent(AgentAction::CheckGit));
    }
    if request.is_none() && !panel.is_leaving() {
        desk.after_panel = None;
    }
    match request {
        Some(panel::Request::Close) => {
            desk.show_last();
            actions.extend(desk.after_panel.take());
        }
        Some(panel::Request::PickFolder(title)) => {
            panel.picked((environment.pick_folder)(&title, false, None));
        }
        Some(panel::Request::PickFile(title, kinds)) => {
            panel.picked((environment.pick_file)(&title, kinds));
        }
        Some(panel::Request::Claude(prompt)) => {
            // La conversación termina aquí: sigue en la sesión nueva.
            desk.show_last();
            actions.push(desk.ask(prompt));
        }
        Some(panel::Request::Edit(path)) => {
            actions.push(Action::View(ViewAction::EditFile(path)));
        }
        Some(panel::Request::Assistant) => {
            actions.push(Action::Agent(AgentAction::Assistant));
        }
        Some(panel::Request::Run { label, argv }) => {
            actions.push(Action::Agent(AgentAction::Run { label, argv }));
        }
        None => {}
    }
    // Lo aceptado corre lo pendiente, y el aviso de la barra lateral se quita.
    if wrote_checks {
        desk.reread(ui.ctx());
    }
}
