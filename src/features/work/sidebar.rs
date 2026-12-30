//! La barra lateral de un workspace: sus agentes, sus repos y los accesos a lo demás.

use eframe::egui::{
    self, Align, Color32, FontId, Frame, Layout, Margin, Painter, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, TextWrapMode, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use rust_i18n::t;

use super::checks::Verification;
use super::{Desk, Session, View, Work, broken_commits, check_results};
use crate::core::git::{self, RepoState};
use crate::core::i18n;
use crate::core::workspace::Repo;
use crate::features::action::{Action, AgentAction, Closing, CommitsAction, NavAction, ViewAction};
use crate::features::panel::Section;
use crate::services::accepted_checks::State;
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

/// Lo del pie, que es de la persona y no del workspace.
pub type Footer<'a> = &'a mut dyn FnMut(&mut Ui, &mut Vec<Action>);

pub fn show(ui: &mut Ui, desk: &mut Desk, footer: Footer<'_>, actions: &mut Vec<Action>) {
    egui::Panel::bottom("persona")
        .show_separator_line(true)
        .show(ui, |ui| {
            ui.add_space(4.0);
            footer(ui, actions);
            ui.add_space(4.0);
        });

    ui.add_space(12.0);
    style::trailing(ui, |ui| {
        if style::secondary(ui, t!("sidebar.configure")).clicked() {
            actions.push(Action::View(ViewAction::Configure(Section::default())));
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(10.0);
            let name = RichText::new(desk.workspace.name()).size(18.0);
            let name = name.color(colors().strong);
            ui.add(egui::Label::new(name).wrap_mode(TextWrapMode::Truncate))
                .on_hover_text(desk.workspace.root.display().to_string());
        });
    });
    if let Some(request) = desk.published.show(ui) {
        actions.push(Action::Publish(request));
    }
    ui.add_space(2.0);
    let new = style::wide(ui, true, Some(Icon::Add), t!("work.new_agent"));
    if std::mem::take(&mut desk.enter_sidebar) {
        new.request_focus();
    }
    if new.clicked() {
        actions.push(Action::Agent(AgentAction::AskNew(None)));
    }
    let on = matches!(desk.view, View::Specs(_));
    let doing = match desk.specs_in_progress {
        0 => String::new(),
        count => t!("sidebar.in_progress", count = count).into_owned(),
    };
    let title = t!("specs.title");
    let document = |painter: &Painter, rect| Icon::Document.paint(painter, rect, colors().text);
    if menu_row(ui, document, &title, colors().strong, &doing, on).clicked() {
        actions.push(Action::View(ViewAction::ShowSpecs));
    }
    let on = matches!(desk.view, View::Changes);
    let count = desk.uncommitted_files();
    let note = match count {
        0 => String::new(),
        count => i18n::count("repo.files", count),
    };
    let title = t!("review.nav");
    let mark = |painter: &Painter, rect| Icon::Changes.paint_state(painter, rect);
    let changes = menu_row(ui, mark, &title, colors().strong, &note, on);
    if on {
        let line = Stroke::new(1.0, colors().accent);
        ui.painter()
            .rect_stroke(changes.rect, 6.0, line, StrokeKind::Inside);
    }
    if changes.clicked() {
        actions.push(Action::View(ViewAction::ShowChanges));
    }
    if desk.rules_changed {
        let title = t!("sidebar.rules_changed");
        let review = t!("panel.review");
        let row = menu_row(ui, style::warning, &title, colors().strong, &review, false);
        if row.clicked() {
            actions.push(Action::View(ViewAction::Configure(Section::Rules)));
        }
    }
    let is_pending = |repo: &Repo| {
        let state = desk.checks.declared(&repo.name);
        matches!(state, Some(State::Pending { .. }))
    };
    // Sin poder leer lo declarado o lo aceptado, nada corre; si se puede, puede faltar aceptar.
    let checks_notice = if desk.checks.unknown().is_some() {
        Some(t!("sidebar.checks_stopped"))
    } else {
        let pending = desk.workspace.repos.iter().any(is_pending);
        pending.then(|| t!("sidebar.to_accept"))
    };
    if let Some(title) = checks_notice {
        let review = t!("panel.review");
        let row = menu_row(ui, style::warning, &title, colors().strong, &review, false);
        if row.clicked() {
            actions.push(Action::View(ViewAction::Configure(Section::Checks)));
        }
    }
    if let Some(error) = &desk.error {
        ui.colored_label(colors().error, error);
    }

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            section(ui, &t!("work.agents"), |ui| {
                let terminal = Icon::Terminal.sized_button(ui, &t!("work.open_terminal"), 26.0);
                if terminal.clicked() {
                    actions.push(Action::Agent(AgentAction::StartShell(
                        desk.workspace.root.clone(),
                    )));
                }
            });
            if desk.sessions.is_empty() {
                Frame::new()
                    .inner_margin(Margin::symmetric(8, 0))
                    .show(ui, |ui| {
                        ui.label(t!("work.no_agents"));
                    });
            }
            for session in &desk.sessions {
                let on = desk.view.is_session(session.id);
                agent_row(ui, &desk.checks, session, on, actions);
            }
            ui.add_space(8.0);
            repos(ui, desk, actions);
        });
}

fn section(ui: &mut Ui, title: &str, buttons: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_height(28.0);
        ui.add_space(8.0);
        ui.label(RichText::new(title).size(13.0));
        ui.with_layout(Layout::right_to_left(Align::Center), buttons);
    });
}

fn agent_row(
    ui: &mut Ui,
    checks: &Verification,
    session: &Session,
    on: bool,
    actions: &mut Vec<Action>,
) {
    let commits = broken_commits::summary(session, false);
    let title = session.title();
    let is_quiet = matches!(session.work, Work::Shell(_)) && session.terminal().is_running();
    // Lo que dice la verificación o no cumple va en lugar de dónde trabaja.
    let warning = check_results::row_note(checks, session, false);
    let detail = if warning.is_some() {
        session.named_state()
    } else if is_quiet {
        session.place()
    } else {
        format!("{}, {}", session.named_state(), session.place())
    };
    let row = Row {
        icon: Some(check_results::icon(checks, session)),
        title: &title,
        detail: &detail,
        warning: warning.as_ref().map(|(text, color)| (&**text, *color)),
        on,
        height: AGENT_HEIGHT,
    };
    let response = row.show(ui, ("agente", session.id));
    if response.clicked() {
        let id = session.id;
        // La lista se abre sola una vez: con todo visto, el clic va al agente.
        actions.push(if commits.is_some() && session.audit.has_news() {
            Action::Commits(CommitsAction::Show { id, from_row: true })
        } else {
            Action::Nav(NavAction::Select(id))
        });
    }
    let mut close = response.middle_clicked();
    response.context_menu(|ui| {
        if ui.button(t!("work.close")).clicked() {
            close = true;
            ui.close();
        }
    });
    if close {
        actions.push(Action::Nav(NavAction::Close(Closing::Session(session.id))));
    }
}

/// Una fila de dos líneas, con un ícono al comienzo.
pub struct Row<'a> {
    pub icon: Option<Icon>,
    pub title: &'a str,
    pub detail: &'a str,
    /// Lo que pide atención, al final del detalle, y su color.
    pub warning: Option<(&'a str, Color32)>,
    pub on: bool,
    pub height: f32,
}

/// El alto de la fila de un agente.
const AGENT_HEIGHT: f32 = 44.0;

impl Row<'_> {
    pub fn show(&self, ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug) -> Response {
        let size = vec2(ui.available_width(), self.height);
        let (_, rect) = ui.allocate_space(size);
        let response = ui.interact(rect, ui.scope_id().with(id), Sense::click());
        response.widget_info(|| {
            let mut label = format!("{}. {}", self.title, self.detail);
            if let Some((warning, _)) = self.warning {
                label = format!("{label} · {warning}");
            }
            WidgetInfo::selected(Role::Button, true, self.on, label)
        });
        fill(ui, rect, self.on, &response);
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let mut left = rect.left() + 10.0;
        if let Some(icon) = self.icon {
            let icon_rect =
                Rect::from_center_size(pos2(left + 8.0, rect.center().y), vec2(16.0, 16.0));
            icon.paint_state(ui.painter(), icon_rect);
            left += 26.0;
        }
        let width = rect.right() - 10.0 - left;
        let title = style::line(
            ui,
            self.title,
            FontId::proportional(14.0),
            colors().strong,
            width,
        );
        let (detail, is_cut) = match self.warning {
            Some((warning, color)) => {
                let warning = (warning, colors().warning_on(color, self.on));
                style::warned(ui, self.detail, warning, width)
            }
            None => {
                let font = FontId::proportional(14.0);
                let line = style::line(ui, self.detail, font, colors().text, width);
                let is_cut = line.elided;
                (line, is_cut)
            }
        };
        let top = rect.center().y - (title.size().y + detail.size().y) / 2.0;
        ui.painter()
            .galley(pos2(left, top), title.clone(), colors().strong);
        ui.painter()
            .galley(pos2(left, top + title.size().y), detail, colors().text);
        if title.elided || is_cut {
            let mut full = format!("{}\n{}", self.title, self.detail);
            if let Some((warning, _)) = self.warning {
                full = format!("{full} · {warning}");
            }
            return response.on_hover_text(full);
        }
        response
    }
}

fn fill(ui: &Ui, rect: Rect, on: bool, response: &Response) {
    let color = if on {
        colors().selected
    } else if response.hovered() {
        colors().button
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 6.0, color);
    style::focus_ring(ui, rect, response);
}

fn repos(ui: &mut Ui, desk: &mut Desk, actions: &mut Vec<Action>) {
    section(ui, &t!("sidebar.repos"), |ui| {
        let refresh = style::quiet(ui, t!("sidebar.refresh"));
        if refresh.on_hover_text(t!("sidebar.refresh_hint")).clicked() {
            actions.push(Action::View(ViewAction::Refresh));
        }
        let pull = style::quiet(ui, t!("sidebar.pull"));
        if pull.on_hover_text(t!("sidebar.pull_hint")).clicked() {
            actions.push(Action::Agent(AgentAction::Script("pull")));
        }
    });
    if desk.workspace.repos.is_empty() {
        Frame::new()
            .inner_margin(Margin::symmetric(8, 0))
            .show(ui, |ui| {
                ui.label(t!("sidebar.no_repos"));
            });
    }
    for repo in &desk.workspace.repos {
        let on = desk.view.is_repo(&repo.name);
        let response = repo_row(ui, repo, desk.states.get(&repo.name), on);
        if desk.focus_repo.as_ref() == Some(&repo.name) {
            response.request_focus();
            desk.focus_repo = None;
        }
        if response.clicked() {
            actions.push(Action::View(ViewAction::ShowRepo(repo.name.clone())));
        }
    }
    let add = menu_row(
        ui,
        |painter: &Painter, rect| Icon::Add.paint(painter, rect, colors().text),
        &t!("add_repo.title"),
        colors().text,
        "",
        false,
    );
    if add.clicked() {
        actions.push(Action::PickRepos);
    }
    let missing = desk
        .states
        .values()
        .filter(|state| matches!(state, RepoState::Missing))
        .count();
    if missing > 0 {
        ui.add_space(6.0);
        let text = i18n::count("sidebar.clone_missing", missing);
        if style::wide(ui, false, None, text).clicked() {
            actions.push(Action::Agent(AgentAction::Script("clone")));
        }
    }
}

/// Una fila que lleva a otra parte, con una nota a la derecha si hay algo que contar.
pub(super) fn menu_row(
    ui: &mut Ui,
    mark: impl FnOnce(&Painter, Rect),
    text: &str,
    color: Color32,
    note: &str,
    on: bool,
) -> Response {
    let size = vec2(ui.available_width(), 34.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        let label = if note.is_empty() {
            text.to_owned()
        } else {
            format!("{text}. {note}")
        };
        WidgetInfo::selected(Role::Button, true, on, label)
    });
    fill(ui, rect, on, &response);
    let middle = rect.center().y;
    let at = pos2(rect.left() + 18.0, middle);
    let icon_rect = Rect::from_center_size(at, vec2(16.0, 16.0));
    mark(ui.painter(), icon_rect);
    ui.painter().text(
        pos2(rect.left() + 36.0, middle),
        egui::Align2::LEFT_CENTER,
        text,
        FontId::proportional(14.0),
        color,
    );
    ui.painter().text(
        pos2(rect.right() - 10.0, middle),
        egui::Align2::RIGHT_CENTER,
        note,
        FontId::proportional(14.0),
        colors().text,
    );
    response
}

/// En qué está un repo, en palabras, y con qué color.
pub fn state_of(state: Option<&RepoState>) -> (String, Color32) {
    let (text, color) = match state {
        None => (t!("repo.reading"), colors().text),
        Some(RepoState::Missing) => (t!("repo.missing"), colors().text),
        Some(RepoState::Error(_)) => (t!("repo.error"), colors().error),
        Some(RepoState::Ready(git::Status { changes: 0, .. })) => (t!("repo.clean"), colors().ok),
        Some(RepoState::Ready(status)) => {
            let text = i18n::count("repo.changes", status.changes);
            return (text, colors().warn);
        }
    };
    (text.into_owned(), color)
}

/// Ancho de la flecha de los commits por subir o traer.
const ARROW: f32 = 12.0;

fn repo_row(ui: &mut Ui, repo: &Repo, state: Option<&RepoState>, on: bool) -> Response {
    let size = vec2(ui.available_width(), 30.0);
    let (_, rect) = ui.allocate_space(size);
    let response = ui.interact(
        rect,
        ui.scope_id().with(("repo", &repo.name)),
        Sense::click(),
    );
    let (text, color) = state_of(state);
    let (mut branch, mut commits) = (String::new(), Vec::new());
    let mut hints = vec![repo.url.clone()];
    if let Some(RepoState::Ready(status)) = state {
        let detached = || t!("repo.detached").into_owned();
        branch = status.branch.clone().unwrap_or_else(detached);
        for (count, icon, hint) in [
            (status.ahead, Icon::Up, "repo.ahead"),
            (status.behind, Icon::Down, "repo.behind"),
        ] {
            if count > 0 {
                commits.push((icon, count.to_string()));
                hints.push(i18n::count(hint, count as usize));
            }
        }
    }
    if let Some(RepoState::Error(err)) = state {
        hints.push(err.clone());
    }
    response.widget_info(|| {
        let mut label = format!("{}. ", repo.name);
        if !branch.is_empty() {
            label.push_str(&format!("{branch}, "));
        }
        label.push_str(&text);
        for (icon, count) in &commits {
            let arrow = if *icon == Icon::Up { '↑' } else { '↓' };
            label.push_str(&format!(" {arrow}{count}"));
        }
        WidgetInfo::selected(Role::Button, true, on, label)
    });
    fill(ui, rect, on, &response);
    if ui.is_rect_visible(rect) {
        let font = FontId::proportional(14.0);
        let put = |ui: &Ui, x: f32, text: &str, color: Color32, width: f32| {
            let line = style::line(ui, text, font.clone(), color, width);
            let at = pos2(x, rect.center().y - line.size().y / 2.0);
            let end = x + line.size().x;
            ui.painter().galley(at, line, color);
            end
        };
        let measure = |text: &str| {
            let line = style::line(ui, text, font.clone(), color, f32::INFINITY);
            line.size().x
        };
        let arrows: f32 = commits
            .iter()
            .map(|(_, it)| measure(it) + ARROW + 4.0)
            .sum();
        // El estado va entero a la derecha; el nombre y la rama se cortan antes.
        let state_left = rect.right() - 10.0 - measure(&text) - arrows;
        let mut end = put(ui, state_left, &text, color, f32::INFINITY);
        for (icon, count) in &commits {
            let center = pos2(end + 4.0 + ARROW / 2.0, rect.center().y);
            let place = Rect::from_center_size(center, Vec2::splat(16.0));
            icon.paint(ui.painter(), place, colors().text);
            let left = end + 4.0 + ARROW;
            end = put(ui, left, count, colors().text, f32::INFINITY);
        }
        let left = rect.left() + 10.0;
        let end = put(
            ui,
            left,
            &repo.name,
            colors().strong,
            state_left - 8.0 - left,
        );
        let room = state_left - 8.0 - (end + 8.0);
        if room > 20.0 {
            put(ui, end + 8.0, &branch, colors().text, room);
        }
    }
    response.on_hover_text(hints.join("\n"))
}
