//! Lo que se ve de las verificaciones de un agente: lo que dicen sus filas, la pantalla con las
//! salidas y el mensaje que se le envía con lo que falló.

use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, FontId, Frame, Id, Label, Layout, Margin, RichText, Stroke, Ui,
    accesskit::Role, vec2,
};
use rust_i18n::t;

use super::checks::{Item, Summary, Verification};
use super::{Desk, Session, broken_commits, sidebar};
use crate::core::checks::{self, Ending, Failure};
use crate::core::dates;
use crate::features::action::{Action, ChecksAction, NavAction};
use crate::services::accepted_checks::State;
use crate::services::agent::{Activity, Session as Agent};
use crate::services::check_run::{CheckRun, End};
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

/// Una línea más larga se muestra en varias: así dibujar no depende de su largo.
const WRAP: usize = 400;

/// Cómo está la verificación de un agente, en pocas palabras.
pub struct Mark {
    pub summary: Summary,
    /// El que reemplaza al del agente, si la verificación dice más.
    pub icon: Option<Icon>,
    pub text: String,
    pub color: Color32,
}

/// Con el agente trabajando o esperando, sus resultados todavía no dicen nada de él.
fn is_working(session: &Session) -> bool {
    let reopening = session.agent().is_some_and(Agent::is_reopening);
    matches!(session.reported(), Activity::Working | Activity::Waiting(_)) || reopening
}

pub fn mark(checks: &Verification, session: &Session) -> Option<Mark> {
    session.agent()?;
    if is_working(session) {
        return None;
    }
    let summary = checks.summary(session.id);
    let (icon, text, color) = match &summary {
        Summary::None => return None,
        Summary::Unaccepted => (None, t!("checks.row.unaccepted"), colors().warn),
        Summary::Verifying => (Some(Icon::Working), t!("checks.verifying"), colors().busy),
        Summary::Passed => (Some(Icon::Ready), t!("checks.passed"), colors().ok),
        Summary::Failed { check, .. } => {
            let text = t!("checks.row.failed", check = checks::visible(check));
            (Some(Icon::Error), text, colors().error)
        }
    };
    let text = text.into_owned();
    Some(Mark {
        summary,
        icon,
        text,
        color,
    })
}

/// El ícono de un agente en su fila y en su encabezado.
pub fn icon(checks: &Verification, session: &Session) -> Icon {
    let verification = mark(checks, session).and_then(|mark| mark.icon);
    verification_or(session.icon(), verification)
}

/// El de la verificación dice más que el del agente, salvo que este se haya cortado.
fn verification_or(own: Icon, verification: Option<Icon>) -> Icon {
    match (own, verification) {
        (Icon::Error, _) | (_, None) => own,
        (_, Some(verification)) => verification,
    }
}

/// Lo que pide atención en la fila de un agente: su verificación y sus commits. `long` cuando hay
/// espacio para nombrar las reglas.
pub fn row_note(checks: &Verification, session: &Session, long: bool) -> Option<(String, Color32)> {
    let commits = broken_commits::summary(session, long);
    match (mark(checks, session), commits) {
        (Some(mark), Some(commits)) => {
            let color = match mark.summary {
                Summary::Failed { .. } => mark.color,
                _ => colors().warn,
            };
            Some((format!("{} · {commits}", mark.text), color))
        }
        (Some(mark), None) => Some((mark.text, mark.color)),
        (None, commits) => commits.map(|commits| (commits, colors().warn)),
    }
}

/// Si hay resultados que ver, o algo que verificar.
pub fn has_results(checks: &Verification, session: &Session) -> bool {
    session.agent().is_some()
        && !is_working(session)
        && checks.repos_of(session.id).next().is_some()
}

/// El aviso bajo el encabezado del agente, que lleva a sus resultados.
pub fn banner(ui: &mut Ui, checks: &Verification, session: &Session, actions: &mut Vec<Action>) {
    if !has_results(checks, session) {
        return;
    }
    let id = session.id;
    let summary = checks.summary(id);
    let text = match &summary {
        Summary::None => t!("checks.banner.unverified"),
        Summary::Unaccepted => t!("checks.banner.unaccepted"),
        Summary::Verifying => t!("checks.banner.verifying"),
        Summary::Passed => t!("checks.banner.passed"),
        Summary::Failed { check, repo } => t!(
            "checks.banner.failed",
            check = checks::visible(check),
            repo = checks::visible(repo)
        ),
    };
    let (button, action) = if summary == Summary::Unaccepted {
        (t!("checks.review_commands"), ChecksAction::Review(id))
    } else {
        let show = ChecksAction::Show { id, from_row: true };
        (t!("checks.see"), show)
    };
    let frame = Frame::new()
        .fill(colors().panel)
        .inner_margin(Margin::symmetric(20, 10));
    egui::Panel::top(Id::unique(("verificaciones", id)))
        .frame(frame)
        .show(ui, |ui| {
            let room = style::width_of(ui, &[&button]);
            let said = |ui: &mut Ui| {
                ui.horizontal(|ui| {
                    match summary {
                        Summary::None => {
                            Icon::Idle.show(ui);
                        }
                        Summary::Unaccepted => style::warning_icon(ui),
                        Summary::Verifying => style::working_icon(ui),
                        Summary::Passed => style::check_icon(ui),
                        Summary::Failed { .. } => style::error_icon(ui),
                    }
                    ui.add(Label::new(style::strong(text)).wrap());
                });
            };
            style::entry(ui, room, said, |ui| {
                if style::secondary(ui, button).clicked() {
                    actions.push(Action::Checks(action));
                }
            });
        });
}

/// En qué está una verificación.
#[derive(Clone, Copy)]
enum Standing<'a> {
    Unaccepted,
    Waiting,
    NotRun,
    Ran(&'a CheckRun),
}

/// Una verificación de uno de los repos que cambió el agente.
struct Entry<'a> {
    repo: &'a str,
    /// Su lugar entre las del repo.
    at: usize,
    name: String,
    command: &'a str,
    standing: Standing<'a>,
}

impl Entry<'_> {
    fn end(&self) -> Option<&End> {
        match self.standing {
            Standing::Ran(run) => run.finished().map(|finished| &finished.end),
            _ => None,
        }
    }

    fn has_failed(&self) -> bool {
        self.end().is_some_and(|end| ending(end) != Ending::Code(0))
    }

    fn is_running(&self) -> bool {
        matches!(self.standing, Standing::Ran(run) if run.finished().is_none())
    }

    fn icon(&self) -> Icon {
        match self.standing {
            _ if self.is_running() => Icon::Working,
            _ if self.has_failed() => Icon::Error,
            Standing::Ran(_) if self.end() == Some(&End::Exited(0)) => Icon::Ready,
            _ => Icon::Idle,
        }
    }

    /// Su estado en la lista, con cuánto lleva o tardó.
    fn said(&self) -> String {
        let text = match self.standing {
            Standing::Unaccepted => t!("checks.item.unaccepted"),
            Standing::Waiting => t!("checks.item.waiting"),
            Standing::NotRun => t!("checks.item.not_run"),
            Standing::Ran(run) => {
                let (key, took) = match run.finished() {
                    None => ("checks.item.running", run.elapsed()),
                    Some(done) if done.end == End::Exited(0) => ("checks.item.passed", done.took),
                    Some(done) => ("checks.item.failed", done.took),
                };
                t!(key, took = dates::duration(took.as_secs()))
            }
        };
        text.into_owned()
    }
}

fn ending(end: &End) -> Ending {
    match end {
        End::Exited(code) => Ending::Code(*code),
        End::Signaled(signal) => Ending::Signal(*signal),
        End::TimedOut => Ending::TimedOut,
        // Una detenida no se muestra: su corrida se suelta sin ser el resultado.
        End::NotStarted(_) | End::Stopped => Ending::NotStarted,
    }
}

/// Las verificaciones de los repos que cambió el agente, en el orden en que corren.
fn entries(checks: &Verification, id: u64) -> Vec<Entry<'_>> {
    let mut entries = Vec::new();
    for repo in checks.repos_of(id) {
        let Some(state) = checks.declared(repo) else {
            continue;
        };
        let declared = state.checks();
        // Las que corren o, si no se espera otra corrida, el último resultado.
        let coming = checks.is_coming(repo);
        let report = checks.running_report(repo);
        let report = report.or_else(|| (!coming).then(|| checks.report(repo)).flatten());
        let missing = match state {
            _ if coming => Standing::Waiting,
            State::Pending { .. } => Standing::Unaccepted,
            State::Accepted(_) => Standing::NotRun,
        };
        match report {
            Some(report) => {
                for (at, Item { check, run }) in report.items.iter().enumerate() {
                    // Con el nombre que tiene hoy: no es parte de lo que se ejecuta.
                    let name = declared.get(at).map_or(&check.name, |now| &now.name);
                    entries.push(Entry {
                        repo,
                        at,
                        name: name.clone(),
                        command: &check.command,
                        standing: run.as_ref().map_or(Standing::Waiting, Standing::Ran),
                    });
                }
            }
            None => {
                for (at, check) in declared.iter().enumerate() {
                    entries.push(Entry {
                        repo,
                        at,
                        name: check.name.clone(),
                        command: &check.command,
                        standing: missing,
                    });
                }
            }
        }
    }
    entries
}

/// Los fallos que valen para lo que hay en cada repo.
fn current_failures<'a>(checks: &Verification, entries: &'a [Entry<'a>]) -> Vec<&'a Entry<'a>> {
    let failed = entries.iter().filter(|entry| entry.has_failed());
    failed
        .filter(|entry| checks.is_current(entry.repo))
        .collect()
}

/// Por qué no se le puede enviar un fallo al agente ahora. `is_sent`: retomarlo con esto todavía
/// espera a Git.
fn send_blocked(
    checks: &Verification,
    session: &Session,
    entries: &[Entry<'_>],
    is_sent: bool,
) -> Option<String> {
    let agent = session.agent()?;
    let is_running = agent.terminal.is_running();
    let is_asking = agent.ask().is_some() || agent.demand().is_some();
    let verifying = entries.iter().any(|entry| checks.is_coming(entry.repo));
    // El mensaje solo se arma si hay algo enviado con que compararlo.
    let was_sent = || {
        let mut sent = agent.sent().peekable();
        sent.peek().is_some() && {
            let message = failures_message(checks, entries);
            sent.any(|sent| sent == message.trim())
        }
    };
    let text = if matches!(session.reported(), Activity::Waiting(_)) || is_asking {
        t!("checks.send.waiting")
    } else if is_working(session) {
        t!("checks.send.working")
    } else if is_sent || was_sent() {
        t!("checks.send.sent")
    } else if is_running && session.reported() == Activity::Open {
        t!("checks.send.unknown")
    } else if agent.is_forgotten() {
        t!("agent.forgotten", agent = agent.provider().name())
    } else if verifying {
        t!("checks.send.verifying")
    } else if checks.is_looking() {
        t!("checks.send.looking")
    } else if current_failures(checks, entries).is_empty() {
        t!("checks.send.stale")
    } else if is_running && !agent.has_conversation() {
        // No se sabe qué hay escrito en su terminal.
        t!("checks.send.unreadable", agent = agent.provider().name())
    } else if is_running && !agent.is_input_empty() {
        t!("checks.send.typed")
    } else {
        return None;
    };
    Some(text.into_owned())
}

/// Por qué «Verificar ahora» está apagado.
fn verify_blocked(
    checks: &Verification,
    session: &Session,
    entries: &[Entry<'_>],
) -> Option<String> {
    let accepted =
        |entry: &Entry<'_>| matches!(checks.declared(entry.repo), Some(State::Accepted(_)));
    let text = if is_working(session) {
        t!("checks.verify.working")
    } else if entries.iter().any(|entry| checks.is_coming(entry.repo)) {
        t!("checks.verify.verifying")
    } else if !entries.iter().any(accepted) {
        t!("checks.verify.unaccepted")
    } else {
        return None;
    };
    Some(text.into_owned())
}

/// El mensaje con lo que falló, si ahora se puede enviar.
pub fn message(desk: &Desk, id: u64, is_sent: bool) -> Option<String> {
    let session = desk.session(id)?;
    let entries = entries(&desk.checks, id);
    let blocked = send_blocked(&desk.checks, session, &entries, is_sent);
    blocked
        .is_none()
        .then(|| failures_message(&desk.checks, &entries))
}

/// Lo que se le envía: cada fallo que vale para lo que hay.
fn failures_message(checks: &Verification, entries: &[Entry<'_>]) -> String {
    let failed: Vec<_> = current_failures(checks, entries)
        .into_iter()
        .filter_map(|entry| {
            let Standing::Ran(run) = entry.standing else {
                return None;
            };
            let end = &run.finished()?.end;
            let output = match end {
                End::NotStarted(said) => said.clone(),
                _ => run.log().text,
            };
            Some((entry, ending(end), output))
        })
        .collect();
    let failures: Vec<_> = failed
        .iter()
        .map(|(entry, ending, output)| Failure {
            repo: entry.repo,
            name: &entry.name,
            command: entry.command,
            ending: *ending,
            output,
        })
        .collect();
    checks::message(&failures)
}

/// La salida que se ve, copiada solo cuando cambia.
struct Output {
    /// La corrida, cuánto había escrito y si ya terminó.
    key: (u64, u64, bool),
    text: String,
    lines: Vec<String>,
    cut: bool,
}

impl Output {
    fn read(run: &CheckRun, key: (u64, u64, bool)) -> Self {
        let log = run.log();
        let text = match run.finished().map(|finished| &finished.end) {
            Some(End::NotStarted(said)) => said.clone(),
            _ => log.text,
        };
        let lines = text.lines().flat_map(wrapped).collect();
        Self {
            key,
            text,
            lines,
            cut: log.cut,
        }
    }
}

/// La línea en trozos de a lo más `WRAP` caracteres.
fn wrapped(mut line: &str) -> Vec<String> {
    let mut parts = Vec::new();
    while let Some((at, _)) = line.char_indices().nth(WRAP) {
        parts.push(line[..at].to_owned());
        line = &line[at..];
    }
    parts.push(line.to_owned());
    parts
}

/// La pantalla de resultados de un agente.
#[derive(Default)]
pub struct Results {
    /// La que se ve, por su repo y su lugar: con la que abrió o la que eligió la persona.
    selected: Option<(String, usize)>,
    output: Option<Output>,
}

impl Results {
    /// `back` es lo que hace «Volver».
    pub fn show(
        &mut self,
        ui: &mut Ui,
        desk: &Desk,
        (session, is_sent): (&Session, bool),
        back: Action,
        actions: &mut Vec<Action>,
    ) {
        let entries = entries(&desk.checks, session.id);
        if entries.iter().any(Entry::is_running) {
            // Para contar lo que lleva.
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        Frame::new().inner_margin(24).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.spacing_mut().item_spacing.y = 12.0;
            header(ui, desk, (session, is_sent), &entries, back, actions);
            ui.add_space(4.0);
            if entries.is_empty() {
                nothing(ui, desk, session.id, actions);
                return;
            }
            self.panes(ui, &desk.checks, session.id, &entries, actions);
        });
    }

    fn panes(
        &mut self,
        ui: &mut Ui,
        checks: &Verification,
        id: u64,
        entries: &[Entry<'_>],
        actions: &mut Vec<Action>,
    ) {
        let chosen = self.selected.as_ref().and_then(|(repo, at)| {
            let is_it = |entry: &Entry<'_>| entry.repo == repo && entry.at == *at;
            entries.iter().position(is_it)
        });
        // Al abrir: la que falló, la que corre o la primera. Después no cambia sola.
        let chosen = chosen
            .or_else(|| entries.iter().position(Entry::has_failed))
            .or_else(|| entries.iter().position(Entry::is_running))
            .unwrap_or(0);
        let mut selected = chosen;
        let height = ui.available_height().max(160.0);
        let width = if ui.available_width() >= 880.0 {
            280.0
        } else {
            220.0
        };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.allocate_ui_with_layout(vec2(width, height), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                selected = list(ui, entries, chosen).unwrap_or(chosen);
            });
            let room = vec2(ui.available_width(), height);
            ui.allocate_ui_with_layout(room, Layout::top_down(Align::Min), |ui| {
                self.detail(ui, checks, id, &entries[chosen], actions);
            });
        });
        let entry = &entries[selected];
        self.selected = Some((entry.repo.to_owned(), entry.at));
    }

    fn detail(
        &mut self,
        ui: &mut Ui,
        checks: &Verification,
        id: u64,
        entry: &Entry<'_>,
        actions: &mut Vec<Action>,
    ) {
        let output = match entry.standing {
            Standing::Ran(run) => {
                let (serial, received) = run.revision();
                let key = (serial, received, run.finished().is_some());
                if self.output.as_ref().is_none_or(|output| output.key != key) {
                    self.output = Some(Output::read(run, key));
                }
                self.output.as_ref()
            }
            _ => None,
        };
        card(colors().card).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.spacing_mut().item_spacing.y = 0.0;
            let height = ui.available_height();
            Frame::new()
                .inner_margin(Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // Un comando muy largo se desplaza, sin dejar sin lugar a la salida.
                    egui::ScrollArea::vertical()
                        .id_salt("comando")
                        .max_height(height * 0.6)
                        .show(ui, |ui| {
                            about(ui, checks, id, entry, output, actions);
                        });
                });
            let Some(output) = output else { return };
            style::rule(ui);
            if output.cut {
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 8))
                    .show(ui, |ui| ui.label(t!("checks.cut")));
                style::rule(ui);
            }
            written(ui, entry, output);
        });
    }
}

fn card(fill: Color32) -> Frame {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, colors().line))
        .corner_radius(10)
}

fn header(
    ui: &mut Ui,
    desk: &Desk,
    (session, is_sent): (&Session, bool),
    entries: &[Entry<'_>],
    back: Action,
    actions: &mut Vec<Action>,
) {
    let checks = &desk.checks;
    let id = session.id;
    let title = match checks.summary(id) {
        _ if checks.unknown().is_some() => t!("checks.cannot_read").into_owned(),
        Summary::Unaccepted => t!("checks.row.unaccepted").into_owned(),
        _ if entries.is_empty() => t!("checks.nothing").into_owned(),
        Summary::None => t!("checks.unverified").into_owned(),
        Summary::Verifying => t!("checks.verifying").into_owned(),
        Summary::Passed => t!("checks.passed").into_owned(),
        Summary::Failed { check, .. } => {
            t!("checks.row.failed", check = checks::visible(&check)).into_owned()
        }
    };
    let verifying = entries.iter().any(|entry| checks.is_coming(entry.repo));
    let can_send = verifying || entries.iter().any(Entry::has_failed);
    let send = can_send.then(|| send_blocked(checks, session, entries, is_sent));
    let verify = (!entries.is_empty()).then(|| verify_blocked(checks, session, entries));
    let names = [
        Some(t!("commits.back")),
        verify.as_ref().map(|_| t!("checks.verify_now")),
        send.as_ref().map(|_| t!("checks.send_to_agent")),
    ];
    let names: Vec<_> = names.iter().flatten().map(|name| &**name).collect();
    let room = style::width_of(ui, &names);
    let parts = [
        session.title(),
        desk.workspace.name(),
        broken_commits::since(session),
    ];
    style::entry(
        ui,
        room,
        |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new(title).size(28.0).color(colors().strong));
            ui.label(parts.join(" · "));
        },
        |ui| {
            if style::secondary(ui, t!("commits.back")).clicked() {
                actions.push(back);
            }
            if let Some(blocked) = &verify {
                let button = ui.add_enabled_ui(blocked.is_none(), |ui| {
                    style::secondary(ui, t!("checks.verify_now"))
                });
                if button.inner.clicked() {
                    actions.push(Action::Checks(ChecksAction::VerifyNow(id)));
                }
            }
            if let Some(blocked) = &send {
                let text = t!("checks.send_to_agent");
                if style::primary(ui, blocked.is_none(), text).clicked() {
                    actions.push(Action::SendFailures(id));
                }
            }
        },
    );
    // Lo que se apaga dice por qué. Verificando, con decirlo una vez basta.
    let mut said = Vec::new();
    match &send {
        Some(None) => {
            let count = current_failures(checks, entries).len();
            let key = if count == 1 { "one" } else { "other" };
            let sending = t!(format!("checks.sending.{key}"), count = count);
            said.push(sending.into_owned());
        }
        Some(Some(why)) => said.push(why.clone()),
        None => {}
    }
    // Con el agente trabajando, los dos se apagan por lo mismo.
    let is_said = verifying || (is_working(session) && send.is_some());
    if let Some(Some(why)) = verify
        && !is_said
    {
        said.push(why);
    }
    if !said.is_empty() {
        ui.with_layout(Layout::top_down(Align::Max), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for text in said {
                ui.add(Label::new(text).wrap());
            }
        });
    }
}

/// Sin ningún repo con verificaciones entre los que cambió, o sin poder saberlo.
fn nothing(ui: &mut Ui, desk: &Desk, id: u64, actions: &mut Vec<Action>) {
    let (detail, button) = if desk.checks.unknown().is_some() {
        (t!("checks.nothing_runs"), t!("checks.review_file"))
    } else if desk.checks.summary(id) == Summary::Unaccepted {
        // Se quitaron comandos aceptados.
        (t!("checks.verify.unaccepted"), t!("checks.review_commands"))
    } else {
        (t!("checks.nothing_detail"), t!("checks.add"))
    };
    style::card(ui, |ui| {
        ui.label(detail);
        ui.add_space(8.0);
        if style::secondary(ui, button).clicked() {
            actions.push(Action::Checks(ChecksAction::Review(id)));
        }
    });
}

/// Las verificaciones por repo. Responde cuál eligió la persona.
fn list(ui: &mut Ui, entries: &[Entry<'_>], chosen: usize) -> Option<usize> {
    let mut picked = None;
    card(colors().card)
        .inner_margin(Margin::symmetric(1, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical()
                .id_salt("verificaciones")
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (index, entry) in entries.iter().enumerate() {
                        if index == 0 || entries[index - 1].repo != entry.repo {
                            if index > 0 {
                                ui.add_space(6.0);
                                style::rule(ui);
                                ui.add_space(6.0);
                            }
                            let repo = checks::visible(entry.repo);
                            Frame::new()
                                .inner_margin(Margin::symmetric(16, 2))
                                .show(ui, |ui| ui.label(RichText::new(repo).size(13.0)));
                        }
                        let name = checks::visible(&entry.name);
                        let detail = entry.said();
                        let on = index == chosen;
                        let row = sidebar::Row {
                            icon: Some(entry.icon()),
                            title: &name,
                            detail: &detail,
                            warning: None,
                            on,
                            height: 44.0,
                        };
                        let response = row.show(ui, ("verificación", entry.repo, entry.at));
                        // El nombre se repite entre repos: se lee también de cuál es.
                        response.widget_info(|| {
                            let repo = checks::visible(entry.repo);
                            let label = format!("{name}, {repo}. {detail}");
                            egui::WidgetInfo::selected(Role::Button, true, on, label)
                        });
                        if response.clicked() {
                            picked = Some(index);
                        }
                    }
                });
        });
    picked
}

/// Qué se corrió y cómo terminó.
fn about(
    ui: &mut Ui,
    checks: &Verification,
    id: u64,
    entry: &Entry<'_>,
    output: Option<&Output>,
    actions: &mut Vec<Action>,
) {
    ui.spacing_mut().item_spacing.y = 8.0;
    let title = format!(
        "{} · {}",
        checks::visible(&entry.name),
        checks::visible(entry.repo)
    );
    let copy = t!("checks.copy_output");
    let text = output
        .map(|output| &output.text)
        .filter(|it| !it.is_empty());
    let room = text.map_or(0.0, |_| style::width_of(ui, &[&copy]));
    style::entry(
        ui,
        room,
        |ui| {
            style::heading(ui, title);
        },
        |ui| {
            if let Some(text) = text
                && style::compact(ui, copy).clicked()
            {
                ui.ctx().copy_text(text.clone());
            }
        },
    );
    ui.add(Label::new(style::command(entry.command, colors().strong)).wrap());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        match entry.standing {
            Standing::Unaccepted => {
                ui.colored_label(colors().warn, t!("checks.not_accepted"));
            }
            Standing::Waiting => {
                ui.label(t!("checks.item.waiting"));
            }
            Standing::NotRun => {
                ui.label(t!("checks.item.not_run"));
            }
            Standing::Ran(run) => status(ui, run),
        }
    });
    if matches!(entry.standing, Standing::Unaccepted)
        && style::secondary(ui, t!("checks.review_commands")).clicked()
    {
        actions.push(Action::Checks(ChecksAction::Review(id)));
    }
    if !matches!(entry.standing, Standing::Ran(_)) || checks.is_coming(entry.repo) {
        return;
    }
    if !checks.is_current(entry.repo) {
        ui.colored_label(colors().warn, t!("checks.stale"));
    }
    if checks.report(entry.repo).is_some_and(|it| it.changed_files) {
        ui.colored_label(colors().warn, t!("checks.changed_files"));
    }
}

fn status(ui: &mut Ui, run: &CheckRun) {
    let Some(finished) = run.finished() else {
        ui.colored_label(colors().busy, t!("checks.running"));
        let elapsed = dates::duration(run.elapsed().as_secs());
        ui.label(t!("checks.so_far", took = elapsed));
        return;
    };
    let took = dates::duration(finished.took.as_secs());
    match ending(&finished.end) {
        Ending::Code(0) => {
            ui.colored_label(colors().ok, t!("checks.item.passed", took = took));
        }
        Ending::TimedOut => {
            ui.colored_label(colors().error, Ending::TimedOut.words());
        }
        ending => {
            ui.colored_label(colors().error, ending.words());
            ui.label(t!("checks.took", took = took));
        }
    }
}

/// Lo que escribió, siguiendo el final mientras la persona esté abajo. Se recorre también con las
/// flechas.
fn written(ui: &mut Ui, entry: &Entry<'_>, output: &Output) {
    let area = ui.available_rect_before_wrap();
    let id = Id::unique(("salida", entry.repo, entry.at));
    let name = t!(
        "checks.output_of",
        name = checks::visible(&entry.name),
        repo = checks::visible(entry.repo)
    );
    let (focus, delta) = style::scroll_keys(ui, id, area, &name);
    Frame::new()
        .inner_margin(Margin::symmetric(16, 8))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if output.lines.is_empty() {
                if !entry.is_running() {
                    ui.label(t!("checks.no_output"));
                }
                ui.allocate_space(ui.available_size());
                return;
            }
            let font = FontId::monospace(13.0);
            let height = ui.fonts_mut(|fonts| fonts.row_height(&font));
            // Mientras corre, lo poco que haya va abajo, donde seguirá apareciendo.
            let used = output.lines.len() as f32 * height;
            if entry.is_running() {
                ui.add_space((ui.available_height() - used).max(0.0));
            }
            egui::ScrollArea::both()
                .id_salt(id)
                .auto_shrink(false)
                .stick_to_bottom(true)
                .show_rows(ui, height, output.lines.len(), |ui, shown| {
                    for line in &output.lines[shown] {
                        let text = RichText::new(line).font(font.clone());
                        ui.add(Label::new(text).extend());
                    }
                    if delta != 0.0 {
                        ui.scroll_with_delta(vec2(0.0, delta));
                    }
                });
        });
    style::focus_ring(ui, area, &focus);
}

/// Para «Volver»: al agente, si se llegó desde él, o a la lista de todos.
pub fn back(id: u64, from_row: bool) -> Action {
    Action::Nav(if from_row {
        NavAction::Select(id)
    } else {
        NavAction::ShowAll
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_agent_is_not_covered_by_a_passing_check() {
        let shown = verification_or;
        assert!(shown(Icon::Error, Some(Icon::Ready)) == Icon::Error);
        assert!(shown(Icon::Idle, Some(Icon::Ready)) == Icon::Ready);
        assert!(shown(Icon::Ready, None) == Icon::Ready);
    }
}
