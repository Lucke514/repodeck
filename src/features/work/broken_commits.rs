//! Los commits de un agente que no cumplen las reglas: cuándo se revisan, la pantalla que los
//! muestra y la pregunta antes de deshacerlos.

use std::collections::HashSet;
use std::path::Path;

use eframe::egui::{
    self, Align, Context, Frame, Label, Layout, Margin, RichText, Stroke, TextWrapMode, Ui, vec2,
};
use rust_i18n::t;

use super::{Desk, Session};
use crate::core::dates;
use crate::core::i18n;
use crate::core::rules::check::Broken;
use crate::core::rules::history::{Checked, Cut, Fate, Faulty};
use crate::features::action::{Action, CommitsAction};
use crate::services::accepted_rules::AcceptedRules;
use crate::services::agent::Activity;
use crate::services::task::Task;
use crate::services::undo_commits::{self, Stopped};
use crate::ui::style;
use crate::ui::theme::colors;

/// Desde y hasta cuándo, en segundos desde 1970. Sin final, sigue.
type Span = (u64, Option<u64>);

/// Un commit que no cumple, por su repo y su hash, o un repo que no se pudo revisar, sin hash.
type Item = (String, Option<String>);

/// Lo que se sabe de los commits de un agente desde que se abrió.
pub struct Audit {
    since: u64,
    /// Los ratos en que trabajó.
    spans: Vec<Span>,
    /// Terminó o se pidió verlo: falta revisar.
    due: bool,
    reading: Task<Checked>,
    pub found: Checked,
    /// Lo que la persona ya vio en la pantalla de commits.
    seen: HashSet<Item>,
    undoing: Task<Vec<(String, Stopped)>>,
    /// Lo que no se pudo deshacer la última vez.
    failures: Vec<String>,
}

impl Audit {
    pub fn new(now: u64) -> Self {
        Self {
            since: now,
            // Al abrirlo todavía no se sabe qué hace: cuenta como trabajando.
            spans: vec![(now, None)],
            due: false,
            reading: Task::default(),
            found: Checked::default(),
            seen: HashSet::new(),
            undoing: Task::default(),
            failures: Vec::new(),
        }
    }

    /// Cambió lo que hace el agente.
    pub fn note(&mut self, before: Activity, activity: Activity, now: u64) {
        let is_busy = matches!(
            activity,
            Activity::Open | Activity::Working | Activity::Waiting(_)
        );
        // Quien al abrirse informa que no hace nada no ha trabajado.
        if before == Activity::Open && activity == Activity::Idle {
            self.spans.pop_if(|span| span.1.is_none());
        }
        let open = self.spans.last_mut().filter(|span| span.1.is_none());
        match open {
            Some(span) if !is_busy => span.1 = Some(now),
            None if is_busy => self.spans.push((now, None)),
            _ => {}
        }
        if !is_busy {
            self.due = true;
        }
    }

    /// Al volver a mirar: se relee, y lo que no se pudo deshacer antes ya no viene al caso.
    pub fn reread(&mut self) {
        self.failures.clear();
        self.due = true;
    }

    /// Revisa en otro hilo cuando toca, y recibe lo que llegó. Responde si se movió una rama.
    pub fn poll(&mut self, ctx: &Context, accepted: &AcceptedRules, root: &Path) -> bool {
        let mut undone = false;
        if let Some(failed) = self.undoing.poll() {
            self.failures = failed
                .into_iter()
                .map(|(repo, why)| failure(&repo, &why))
                .collect();
            self.due = true;
            undone = true;
        }
        if std::mem::take(&mut self.due) {
            let (accepted, root, since) = (accepted.clone(), root.to_owned(), self.since);
            // Lo que se estuviera leyendo ya es viejo.
            self.reading = Task::spawn(ctx, move || undo_commits::review(&accepted, &root, since));
        }
        if let Some(found) = self.reading.poll() {
            self.found = found;
        }
        undone
    }

    /// Deshace `cuts`. Los que tocan un repo en que trabaja un agente no se intentan.
    pub fn undo(
        &mut self,
        ctx: &Context,
        accepted: &AcceptedRules,
        root: &Path,
        cuts: Vec<Cut>,
        is_busy: impl Fn(&Cut) -> bool,
    ) {
        if self.undoing.is_running() {
            return;
        }
        let (blocked, cuts): (Vec<_>, Vec<_>) = cuts.into_iter().partition(is_busy);
        let blocked: Vec<_> = blocked
            .into_iter()
            .map(|cut| (cut.place, Stopped::Busy))
            .collect();
        let (accepted, root, since) = (accepted.clone(), root.to_owned(), self.since);
        self.failures.clear();
        self.undoing = Task::spawn(ctx, move || {
            let mut failed = undo_commits::undo(&accepted, &root, since, &cuts);
            failed.extend(blocked);
            failed
        });
    }

    /// Hay algo que no cumple o no se pudo revisar y todavía no se ha visto.
    pub fn has_news(&self) -> bool {
        items(&self.found).any(|item| !self.seen.contains(&item))
    }

    /// Lo que hay ahora está a la vista.
    pub fn see(&mut self) {
        if self.has_news() {
            self.seen.extend(items(&self.found));
        }
    }

    /// Trabajaba en ese momento.
    fn was_working_at(&self, time: u64) -> bool {
        was_working(&self.spans, time)
    }
}

fn items(found: &Checked) -> impl Iterator<Item = Item> {
    let commits = found.commits.iter();
    let commits = commits.map(|commit| (commit.place.clone(), Some(commit.hash.clone())));
    let unread = found.unread.iter().map(|(place, _)| (place.clone(), None));
    commits.chain(unread)
}

fn was_working(spans: &[Span], time: u64) -> bool {
    spans
        .iter()
        .any(|&(from, to)| from <= time && to.is_none_or(|to| time <= to))
}

/// Un agente que ya se cerró: otro puede haber trabajado a la vez que él.
pub struct Worked {
    title: String,
    repo: Option<String>,
    spans: Vec<Span>,
}

impl Worked {
    pub fn of(session: &Session) -> Self {
        Self {
            title: session.title(),
            repo: session.repo.clone(),
            spans: session.audit.spans.clone(),
        }
    }
}

/// Lo que la fila de un agente dice de sus commits, si hay algo que decir y ya terminó. `long`
/// cuando hay espacio para nombrar las reglas.
pub fn summary(session: &Session, long: bool) -> Option<String> {
    let found = &session.audit.found;
    if session.agent().is_none() || session.is_busy() || found.is_clean() {
        return None;
    }
    Some(match found.commits.len() {
        0 => t!("commits.unread_in", repos = unread_places(found)).into_owned(),
        count if long => i18n::count("commits.title", count),
        count => i18n::count("commits.row", count),
    })
}

fn unread_places(found: &Checked) -> String {
    let mut places: Vec<_> = found.unread.iter().map(|(place, _)| &**place).collect();
    places.dedup();
    places.join(", ")
}

fn failure(repo: &str, why: &Stopped) -> String {
    match why {
        Stopped::Moved => t!("commits.failed.moved", repo = repo),
        Stopped::Unfinished => t!("commits.failed.unfinished", repo = repo),
        Stopped::Busy => t!("commits.failed.busy", repo = repo),
        Stopped::Git(err) => t!("commits.failed.git", repo = repo, err = err),
    }
    .into_owned()
}

/// Cuántos se pueden deshacer.
fn undoable(cuts: &[Cut]) -> usize {
    cuts.iter().map(|cut| cut.commits.len()).sum()
}

/// La pantalla de los commits de `session`. `back` es lo que hace «Volver».
pub fn show(ui: &mut Ui, desk: &Desk, session: &Session, back: Action, actions: &mut Vec<Action>) {
    let frame = Frame::new().inner_margin(24);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        // El canal va en el margen de la página.
        .content_margin(0.0)
        .show(ui, |ui| {
            frame.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 20.0;
                header(ui, desk, session, back, actions);
                let audit = &session.audit;
                for failure in &audit.failures {
                    ui.colored_label(colors().error, failure);
                }
                for (place, err) in &audit.found.unread {
                    ui.colored_label(colors().warn, t!("commits.unread", repo = place, err = err));
                }
                if !audit.found.commits.is_empty() {
                    list(ui, desk, session);
                }
                let count = undoable(&audit.found.cuts);
                if count > 0 {
                    style::trailing(ui, |ui| {
                        let text = i18n::count("commits.undo", count);
                        let free = !audit.undoing.is_running();
                        if style::primary(ui, free, text).clicked() {
                            let ask = CommitsAction::AskUndo(session.id);
                            actions.push(Action::Commits(ask));
                        }
                    });
                }
            });
        });
}

fn header(ui: &mut Ui, desk: &Desk, session: &Session, back: Action, actions: &mut Vec<Action>) {
    let found = &session.audit.found;
    let title = match found.commits.len() {
        0 if found.unread.is_empty() => t!("commits.clean").into_owned(),
        0 => t!("commits.unread_title", repos = unread_places(found)).into_owned(),
        count => i18n::count("commits.title", count),
    };
    // El alto del título y su detalle: así «Volver» queda al medio.
    let size = vec2(ui.available_width(), 58.0);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        if style::secondary(ui, t!("commits.back")).clicked() {
            actions.push(back);
        }
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new(title).size(28.0).color(colors().strong));
            let parts = [session.title(), desk.workspace.name(), since(session)];
            ui.label(parts.join(" · "));
        });
    });
}

/// En qué está el agente o hace cuánto terminó, para el título de sus pantallas.
pub fn since(session: &Session) -> String {
    if session.is_busy() {
        return session.state().to_lowercase();
    }
    let when = dates::elapsed(session.since.elapsed().as_secs());
    t!("commits.ended", when = when).into_owned()
}

fn list(ui: &mut Ui, desk: &Desk, session: &Session) {
    Frame::new()
        .fill(colors().card)
        .stroke(Stroke::new(1.0, colors().line))
        .corner_radius(10)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (index, commit) in session.audit.found.commits.iter().enumerate() {
                if index > 0 {
                    style::rule(ui);
                }
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 6.0;
                        item(ui, commit, &others(desk, session, commit));
                    });
            }
        });
}

fn item(ui: &mut Ui, commit: &Faulty, others: &[String]) {
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(width, 18.0),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let place = format!("{} · {}", commit.place, commit.branch);
            ui.scope(|ui| {
                ui.set_max_width(width * 0.4);
                ui.add(Label::new(place).wrap_mode(TextWrapMode::Truncate));
            });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.label(style::code(short(&commit.hash)).color(colors().text));
                let subject = style::code(&commit.subject);
                ui.add(Label::new(subject).wrap_mode(TextWrapMode::Truncate));
            });
        },
    );
    for broken in &commit.broken {
        ui.colored_label(colors().warn, why(broken));
    }
    ui.label(fate(commit.fate));
    for title in others {
        let text = t!("commits.together", title = title, repo = commit.place);
        ui.label(text);
    }
}

fn short(hash: &str) -> &str {
    hash.get(..7).unwrap_or(hash)
}

/// Los demás agentes que trabajaban en ese repo cuando se hizo el commit.
fn others(desk: &Desk, session: &Session, commit: &Faulty) -> Vec<String> {
    // Uno de todo el workspace también toca sus repos.
    let touches = |repo: &Option<String>| repo.is_none() || *repo == commit.member;
    let open = desk
        .sessions
        .iter()
        .filter(|other| other.id != session.id && other.agent().is_some())
        .filter(|other| touches(&other.repo) && other.audit.was_working_at(commit.time))
        .map(Session::title);
    let closed = desk
        .closed
        .iter()
        .filter(|other| touches(&other.repo) && was_working(&other.spans, commit.time))
        .map(|other| other.title.clone());
    open.chain(closed).collect()
}

fn why(broken: &Broken) -> String {
    match broken {
        Broken::EmptyMessage => t!("commits.why.empty"),
        Broken::Signature => t!("commits.why.signature"),
        Broken::Format { types, .. } => {
            let form = if types.len() == 1 { "one" } else { "other" };
            let key = format!("commits.why.format.{form}");
            t!(key, types = types.join(", "))
        }
        Broken::Unsquashed { .. } => t!("commits.why.unsquashed"),
        Broken::TooManyFiles { files, max } => t!("commits.why.files", files = files, max = max),
        Broken::ProtectedBranch { branch } => t!("commits.why.protected", branch = branch),
    }
    .into_owned()
}

fn fate(fate: Fate) -> String {
    match fate {
        Fate::Undoable => t!("commits.fate.undoable"),
        Fate::Pushed => t!("commits.fate.pushed"),
        Fate::Unknown => t!("commits.fate.unknown"),
        Fate::Merge => t!("commits.fate.merge"),
        Fate::First => t!("commits.fate.first"),
        Fate::Shared => t!("commits.fate.shared"),
        Fate::Closed => t!("commits.fate.closed"),
        Fate::Covered => t!("commits.fate.covered"),
    }
    .into_owned()
}

/// Lo que se está por deshacer, tal como se mostró.
pub struct Undo {
    pub id: u64,
    cuts: Vec<Cut>,
    /// El commit, su título y su repo.
    items: Vec<(String, String, String)>,
    /// «Cancelar» todavía no recibe el teclado.
    focus: bool,
}

impl Undo {
    pub fn of(session: &Session) -> Self {
        let found = &session.audit.found;
        let cuts = found.cuts.clone();
        let items = cuts.iter().flat_map(|cut| &cut.commits).map(|hash| {
            let commit = found.commits.iter().find(|commit| commit.hash == *hash);
            let subject = commit.map(|commit| commit.subject.clone());
            let place = commit.map(|commit| commit.place.clone());
            (
                short(hash).to_owned(),
                subject.unwrap_or_default(),
                place.unwrap_or_default(),
            )
        });
        Self {
            id: session.id,
            items: items.collect(),
            cuts,
            focus: true,
        }
    }

    /// Pregunta. Responde si la ventana sigue abierta.
    pub fn dialog(&mut self, ctx: &Context, actions: &mut Vec<Action>) -> bool {
        let focus = std::mem::take(&mut self.focus);
        let count = self.items.len();
        let modal = style::modal(ctx, "deshacer-commits", 412.0, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let title = i18n::count("commits.ask", count);
            ui.label(RichText::new(title).size(18.0).color(colors().strong));
            self.list(ui);
            ui.label(i18n::count("commits.ask_detail", count));
            style::trailing(ui, |ui| {
                // Cancelar es la acción principal y la que recibe el teclado.
                let cancel = style::primary(ui, true, t!("confirm.cancel"));
                if focus {
                    cancel.request_focus();
                }
                let undo = style::secondary(ui, i18n::count("commits.undo", count));
                (undo.clicked(), cancel.clicked())
            })
        });
        let (undo, cancel) = modal.inner;
        if undo {
            let cuts = std::mem::take(&mut self.cuts);
            actions.push(Action::Commits(CommitsAction::Undo(self.id, cuts)));
        }
        !(undo || cancel || modal.should_close())
    }

    fn list(&self, ui: &mut Ui) {
        Frame::new()
            .stroke(Stroke::new(1.0, colors().line))
            .corner_radius(6)
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // Con muchos, la lista se desplaza y los botones quedan a la vista.
                let room = (ui.ctx().content_rect().height() - 260.0).max(60.0);
                let area = egui::ScrollArea::vertical().max_height(room);
                style::scroll_in_margin(ui, vec2(12.0, 0.0), area, |ui| {
                    for (hash, subject, place) in &self.items {
                        style::trailing(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            ui.label(style::code(place).color(colors().text));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.label(style::code(hash).color(colors().text));
                                let subject = style::code(subject);
                                ui.add(Label::new(subject).wrap_mode(TextWrapMode::Truncate));
                            });
                        });
                    }
                });
            });
    }
}
