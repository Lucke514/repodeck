//! «Verificaciones»: los comandos de cada repo y la pregunta para aceptarlos. Nada corre sin que
//! alguien lo acepte en este computador, y guardar aquí solo acepta lo que la persona escribió o ya
//! había aceptado.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui::{self, Align, Frame, Layout, Margin, RichText, Ui, vec2};
use rust_i18n::t;

use super::broken;
use crate::core::checks::{self, Change, Check, Checks, Origin};
use crate::core::config_file::{ConfigFile, SaveError};
use crate::core::i18n;
use crate::core::rules::file::misses_comma;
use crate::services::accepted_checks::{AcceptedChecks, State, Unknown, commands};
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

/// Desde este ancho las tarjetas van en dos columnas.
const TWO_COLUMNS: f32 = 760.0;
const NAME_WIDTH: f32 = 104.0;
const FIELD_HEIGHT: f32 = 36.0;
/// Cuánto espera «Aceptar» después de que cambia la lista, en segundos.
const SETTLE: f64 = 1.0;

/// Por qué no se guardó.
pub enum Failure {
    /// El archivo cambió mientras se editaba: qué dice ahora de lo que cambió.
    Changed {
        changes: Vec<String>,
        disk: Box<Checks>,
    },
    Failed(String),
}

/// Lo que la sección le pide al panel.
pub enum Asked {
    Open(PathBuf),
    /// La persona no aceptó los comandos.
    Declined,
    Failed(String),
}

/// Una verificación en los campos.
struct Row {
    /// Para que el foco siga a la fila al ordenar.
    key: u64,
    name: String,
    command: String,
}

/// Un control que recibe el teclado la próxima vez que se dibuje.
#[derive(Clone, PartialEq, Eq)]
enum Focus {
    Name(u64),
    Up(u64),
    Down(u64),
    Add(String),
}

/// Lo que la persona respondió a la pregunta que se le mostró.
pub struct Answer {
    accepts: bool,
    shown: Question,
}

/// Los comandos de un repo que esperan que alguien los acepte.
type Question = Vec<(String, Vec<Check>)>;

#[derive(Default)]
pub struct ChecksSection {
    root: PathBuf,
    accepted: Option<AcceptedChecks>,
    /// Lo último que se leyó.
    states: Option<Result<BTreeMap<String, State>, Unknown>>,
    /// Lo que había al llenar los campos, y qué estaba aceptado entonces.
    loaded: Checks,
    loaded_states: BTreeMap<String, State>,
    draft: BTreeMap<String, Vec<Row>>,
    next_key: u64,
    /// Lo que la persona no quiso aceptar: no se vuelve a preguntar mientras no cambie.
    declined: Question,
    /// La pregunta que está a la vista.
    asked: Question,
    /// Cuándo cambió la lista que estaba a la vista, mientras no se responda.
    changed: Option<f64>,
    /// Lo del archivo que la persona ya decidió reemplazar.
    kept: Option<Checks>,
    focus: Option<Focus>,
    /// Los comandos que la persona guardó sin que estuvieran en el archivo: los escribió ella.
    written: BTreeSet<(String, String)>,
    /// Se guardó o se aceptó algo, y la app todavía no lo sabe.
    wrote: bool,
}

impl ChecksSection {
    /// Lee la primera vez: el panel recién ahí sabe dónde está lo aceptado.
    pub fn connect(&mut self, root: &Path, accepted: AcceptedChecks) {
        if self.accepted.is_none() {
            root.clone_into(&mut self.root);
            self.accepted = Some(accepted);
            self.refresh();
        }
    }

    /// Mira el archivo. Lo que la persona está editando no se toca.
    pub fn refresh(&mut self) {
        let Some(accepted) = &self.accepted else {
            return;
        };
        let states = accepted.read(&self.root);
        if let Ok(states) = &states
            && !self.is_dirty()
        {
            let declared = states
                .iter()
                .filter(|(_, state)| !state.checks().is_empty());
            let declared = declared.map(|(repo, state)| (repo.clone(), state.checks().to_vec()));
            let loaded = Checks {
                repos: declared.collect(),
            };
            if loaded != self.loaded {
                self.loaded = loaded;
                self.draft.clear();
            }
            self.loaded_states = states.clone();
        }
        self.states = Some(states);
    }

    /// Si desde la última vez que se preguntó se guardó o se aceptó algo.
    pub fn take_written(&mut self) -> bool {
        std::mem::take(&mut self.wrote)
    }

    fn differs(&self, repo: &str, rows: &[Row]) -> bool {
        let loaded = self.loaded.repos.get(repo).map_or(&[][..], Vec::as_slice);
        let now = rows.iter().map(|row| (&row.name, &row.command));
        let was = loaded.iter().map(|check| (&check.name, &check.command));
        !now.eq(was)
    }

    pub fn is_dirty(&self) -> bool {
        let mut draft = self.draft.iter();
        draft.any(|(repo, rows)| self.differs(repo, rows))
    }

    /// Descarta lo editado y muestra lo que hay en disco.
    pub fn reload(&mut self) {
        self.draft.clear();
        self.loaded = Checks::default();
        self.kept = None;
        self.refresh();
    }

    /// La persona deja lo que dice el archivo en los repos que cambiaron ahí. Lo editado en los
    /// demás se conserva.
    pub fn keep_file(&mut self, disk: &Checks) {
        let loaded = &self.loaded;
        self.draft
            .retain(|repo, _| loaded.repos.get(repo) == disk.repos.get(repo));
        self.loaded = disk.clone();
        self.kept = None;
        self.refresh();
        if let Some(Ok(states)) = &self.states {
            self.loaded_states.clone_from(states);
        }
    }

    /// La persona deja lo suyo sobre lo del archivo que se le mostró.
    pub fn keep_mine(&mut self, shown: Checks) {
        self.kept = Some(shown);
    }

    /// Las verificaciones de cada repo que se editó, completas y sin filas vacías.
    fn edited(&self) -> Result<Vec<(String, Vec<Check>)>, String> {
        let changed = self.draft.iter();
        let changed = changed.filter(|(repo, rows)| self.differs(repo, rows));
        changed
            .map(|(repo, rows)| {
                let loaded = self.loaded.repos.get(repo).map_or(&[][..], Vec::as_slice);
                // Lo que la persona no tocó queda tal cual; recortado pasaría por escrito por ella.
                let kept_name = |it: &str| loaded.iter().any(|check| check.name == it);
                let kept_command = |it: &str| commands(loaded).any(|command| command == it);
                let mut names = BTreeSet::new();
                let mut list = Vec::new();
                for row in rows {
                    let mut name = row.name.as_str();
                    if !kept_name(name) {
                        name = name.trim();
                    }
                    let mut command = row.command.as_str();
                    if !kept_command(command) {
                        command = command.trim();
                    }
                    let [blank_name, blank_command] =
                        [name, command].map(|it| it.trim().is_empty());
                    if blank_name && blank_command {
                        continue;
                    }
                    let repo = checks::visible(repo);
                    if blank_name || blank_command {
                        return Err(t!("checks.incomplete", repo = repo).into_owned());
                    }
                    if !names.insert(name) {
                        let name = checks::visible(name);
                        return Err(t!("checks.repeated", name = name, repo = repo).into_owned());
                    }
                    list.push(Check {
                        name: name.to_owned(),
                        command: command.to_owned(),
                    });
                }
                Ok((repo.clone(), list))
            })
            .collect()
    }

    /// Anota como escritos por la persona los comandos de `list` que no venían en el archivo.
    fn note_written(&mut self, repo: &str, list: &[Check]) {
        let loaded = self.loaded.repos.get(repo).map_or(&[][..], Vec::as_slice);
        let new = commands(list).filter(|command| !commands(loaded).any(|it| it == *command));
        let new = new.map(|command| (repo.to_owned(), command.clone()));
        self.written.extend(new);
    }

    /// Si guardar `list` puede aceptarla: cada comando ya estaba aceptado o lo escribió la persona.
    /// Uno que llegó por fuera y sigue ahí no se acepta de paso.
    fn may_accept(&self, repo: &str, list: &[Check]) -> bool {
        let accepted: Vec<&String> = match self.loaded_states.get(repo) {
            Some(State::Accepted(checks)) => commands(checks).collect(),
            Some(State::Pending { accepted, .. }) => accepted.iter().collect(),
            None => Vec::new(),
        };
        commands(list).all(|command| {
            let written = (repo.to_owned(), command.clone());
            accepted.contains(&command) || self.written.contains(&written)
        })
    }

    /// Guarda lo editado sobre lo que dice el archivo, y acepta lo que corresponde.
    pub fn save(&mut self) -> Result<(), Failure> {
        let mine = self.edited().map_err(Failure::Failed)?;
        let path = self.root.join(checks::PATH);
        let mut file = ConfigFile::read(path.clone()).map_err(Failure::Failed)?;
        let before = path.exists().then(|| file.text().to_owned());
        let mistake = |mistake: checks::Mistake| {
            let line = broken::mistake(mistake.line, false);
            Failure::Failed(format!("{} {line}", checks::PATH))
        };
        let disk = before.as_deref().map(checks::parse).transpose();
        let disk = disk.map_err(mistake)?.unwrap_or_default();
        if disk != self.loaded && self.kept.as_ref() != Some(&disk) {
            return Err(Failure::Changed {
                changes: said(&self.loaded, &disk),
                disk: Box::new(disk),
            });
        }
        let mut new = disk.clone();
        for (repo, list) in &mine {
            if list.is_empty() {
                new.repos.remove(repo);
            } else {
                new.repos.insert(repo.clone(), list.clone());
            }
        }
        if new != disk {
            let text = checks::edited(before.as_deref(), &new).map_err(mistake)?;
            match file.save(&text) {
                // Desde aquí el archivo es el de la persona, aunque falle anotar lo aceptado.
                Ok(()) => self.kept = Some(new.clone()),
                // Volvió a cambiar: se compara de nuevo.
                Err(SaveError::Changed) => return self.save(),
                Err(SaveError::Failed(err)) => return Err(Failure::Failed(err)),
            }
        }
        for (repo, list) in &mine {
            self.note_written(repo, list);
        }
        let may: Vec<_> = mine
            .iter()
            .filter(|(repo, list)| self.may_accept(repo, list))
            .collect();
        self.wrote = true;
        if let Some(accepted) = &self.accepted {
            for (repo, list) in may {
                accepted
                    .accept(&self.root, repo, list)
                    .map_err(Failure::Failed)?;
            }
        }
        self.reload();
        Ok(())
    }

    /// Lo que falta aceptar de los repos del workspace: lo aceptado antes y lo nuevo de cada uno.
    fn pending(&self, repos: &[String]) -> Vec<Pending> {
        let Some(Ok(states)) = &self.states else {
            return Vec::new();
        };
        repos
            .iter()
            .filter_map(|repo| match states.get(repo)? {
                State::Pending { accepted, new } => {
                    Some((repo.clone(), accepted.clone(), new.clone()))
                }
                State::Accepted(_) => None,
            })
            .collect()
    }

    /// Si hay comandos que preguntar ahora.
    pub fn asks(&self, repos: &[String]) -> bool {
        let pending = self.pending(repos).into_iter();
        let question: Question = pending.map(|(repo, _, new)| (repo, new)).collect();
        !self.is_dirty() && !question.is_empty() && question != self.declined
    }

    /// Si se ven los campos, y no un archivo roto o una pregunta.
    pub fn shows_form(&self, repos: &[String]) -> bool {
        matches!(self.states, Some(Ok(_))) && !self.asks(repos)
    }

    /// Lo que se ve en lugar de los campos cuando no se sabe qué se puede correr.
    pub fn notice(&mut self, ui: &mut Ui) -> Option<Asked> {
        match self.states.as_ref()? {
            Err(Unknown::Failed(err)) => {
                let title = t!("checks.cannot_read");
                let again = t!("panel.read_again");
                if style::notice(ui, colors().error, title, err, &[&again]).is_some() {
                    self.refresh();
                }
                None
            }
            Err(Unknown::Broken(mistake)) => {
                let line = mistake.line;
                self.broken(ui, line)
            }
            Ok(_) => None,
        }
    }

    fn broken(&mut self, ui: &mut Ui, line: usize) -> Option<Asked> {
        let path = self.root.join(checks::PATH);
        let text = checks::decode(fs::read(&path).unwrap_or_default()).0;
        let notice = broken::Broken {
            title: t!("checks.cannot_read").into_owned(),
            file: Path::new(checks::PATH),
            message: broken::mistake(line, misses_comma(&text)),
            excerpt: Some(broken::around(&text, line)),
            footnote: t!("checks.nothing_runs").into_owned(),
        };
        let mut answer = None;
        // En una ventana chica los botones quedan bajo el borde.
        super::scroll(ui, |ui| answer = notice.show(ui));
        match answer? {
            broken::Answer::Open => Some(Asked::Open(path)),
            broken::Answer::ReadAgain => {
                self.refresh();
                None
            }
        }
    }

    /// Los botones fijos de la pregunta, con una nota más corta en una ventana baja. Va antes de
    /// la lista; lo que responda se atiende con `respond`, ya dibujada.
    pub fn buttons(&mut self, ui: &mut Ui, repos: &[String], is_short: bool) -> Option<Answer> {
        let pending = self.pending(repos);
        let shown: Question = pending
            .iter()
            .map(|(repo, _, new)| (repo.clone(), new.clone()))
            .collect();
        let is_new = shown != self.asked;
        let now = ui.input(|input| input.time);
        if is_new && !self.asked.is_empty() {
            self.changed = Some(now);
        }
        self.asked.clone_from(&shown);
        let wait = self.changed.map_or(0.0, |at| (at + SETTLE - now).max(0.0));
        if wait > 0.0 {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(wait));
        }
        let names = i18n::list(&visible_names(&pending));
        let mut note = if is_short {
            t!("checks.reject_note_short", repos = names)
        } else {
            t!("checks.reject_note", repos = names)
        }
        .into_owned();
        if self.changed.is_some() {
            note = format!("{}\n{note}", t!("checks.list_changed"));
        }
        // Sin responder todavía, el teclado queda en «No aceptar».
        let accepts = super::answers(
            ui,
            "comandos por aceptar",
            Some(note),
            Some(t!("checks.reject").into_owned()),
            (t!("checks.accept").into_owned(), wait == 0.0),
            is_new,
        )?;
        // Lo que cambió justo ahora todavía no se ha visto.
        (!accepts || !is_new).then_some(Answer { accepts, shown })
    }

    /// Acepta exactamente lo que se dibujó, o anota que no se quiso.
    pub fn respond(&mut self, answer: Answer) -> Option<Asked> {
        let Answer { accepts, shown } = answer;
        if !accepts {
            self.declined = shown;
            self.forget_question();
            return Some(Asked::Declined);
        }
        let accepted = self.accepted.as_ref()?;
        for (repo, list) in &shown {
            if let Err(err) = accepted.accept(&self.root, repo, list) {
                return Some(Asked::Failed(err));
            }
        }
        self.wrote = true;
        self.forget_question();
        // El teclado sigue en los campos del primero que se aceptó.
        self.focus = shown.first().map(|(repo, _)| Focus::Add(repo.clone()));
        self.refresh();
        None
    }

    /// Lo que se pregunta.
    pub fn list(&self, ui: &mut Ui, repos: &[String]) {
        asked_list(ui, &self.pending(repos));
    }

    fn forget_question(&mut self) {
        self.asked.clear();
        self.changed = None;
    }

    /// Los campos de cada repo del workspace. Lo de los que ya no están se conserva sin mostrarlo.
    pub fn form(&mut self, ui: &mut Ui, repos: &[String]) {
        self.forget_question();
        style::heading(ui, t!("checks.title"));
        ui.label(t!("checks.intro"));
        ui.add_space(8.0);
        if repos.is_empty() {
            ui.label(t!("sidebar.no_repos"));
            return;
        }
        let columns = if ui.available_width() >= TWO_COLUMNS {
            2
        } else {
            1
        };
        ui.columns(columns, |places| {
            for (index, repo) in repos.iter().enumerate() {
                let place = &mut places[index % columns];
                // Las columnas estiran lo suyo; los botones no se estiran.
                place.vertical(|ui| {
                    self.card(ui, repo);
                    ui.add_space(8.0);
                });
            }
        });
    }

    fn card(&mut self, ui: &mut Ui, repo: &str) {
        let loaded = self.loaded.repos.get(repo).map_or(&[][..], Vec::as_slice);
        let (next_key, focus) = (&mut self.next_key, &mut self.focus);
        let rows = self.draft.entry(repo.to_owned()).or_insert_with(|| {
            let rows = loaded.iter().map(|check| {
                *next_key += 1;
                Row {
                    key: *next_key,
                    name: check.name.clone(),
                    command: check.command.clone(),
                }
            });
            rows.collect()
        });
        style::card(ui, |ui| {
            ui.push_id(repo, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(style::strong(checks::visible(repo)));
                let count = rows.len();
                let mut moved = None;
                let mut removed = false;
                for (at, row) in rows.iter_mut().enumerate() {
                    let pressed = ui.push_id(row.key, |ui| fields(ui, repo, at, count, row, focus));
                    moved = pressed.inner.map(|press| (at, press)).or(moved);
                }
                match moved {
                    Some((at, Press::Up)) => {
                        rows.swap(at, at - 1);
                        // Arriba del todo, «Subir» se apaga: el teclado pasa a «Bajar».
                        let key = rows[at - 1].key;
                        *focus = Some(if at == 1 {
                            Focus::Down(key)
                        } else {
                            Focus::Up(key)
                        });
                    }
                    Some((at, Press::Down)) => {
                        rows.swap(at, at + 1);
                        let key = rows[at + 1].key;
                        *focus = Some(if at + 2 == count {
                            Focus::Up(key)
                        } else {
                            Focus::Down(key)
                        });
                    }
                    Some((at, Press::Remove)) => {
                        rows.remove(at);
                        removed = true;
                    }
                    None => {}
                }
                if rows.is_empty() {
                    ui.label(t!("checks.none"));
                }
                let add = style::add(ui, t!("checks.add"));
                let name = format!("{}, {}", t!("checks.add"), checks::visible(repo));
                style::name(&add, egui::accesskit::Role::Button, &name);
                take(focus, &Focus::Add(repo.to_owned()), &add);
                if add.clicked() {
                    *next_key += 1;
                    rows.push(Row {
                        key: *next_key,
                        name: String::new(),
                        command: String::new(),
                    });
                    *focus = Some(Focus::Name(*next_key));
                }
                // Recién en el próximo cuadro «Agregar» queda en su lugar definitivo.
                if removed {
                    *focus = Some(Focus::Add(repo.to_owned()));
                }
            });
        });
    }
}

#[derive(Clone, Copy)]
enum Press {
    Up,
    Down,
    Remove,
}

/// Le da el teclado a `response` si lo estaba esperando.
fn take(focus: &mut Option<Focus>, wanted: &Focus, response: &egui::Response) {
    if focus.as_ref() == Some(wanted) {
        response.request_focus();
        *focus = None;
    }
}

/// Los campos de una verificación, con sus botones.
fn fields(
    ui: &mut Ui,
    repo: &str,
    at: usize,
    count: usize,
    row: &mut Row,
    focus: &mut Option<Focus>,
) -> Option<Press> {
    const BUTTON: f32 = 34.0;
    let mut pressed = None;
    let repo = checks::visible(repo);
    let number = (at + 1).to_string();
    let named = match row.name.trim() {
        "" => number.clone(),
        name => checks::visible(name),
    };
    let mut is_typing = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let room = ui.available_width() - NAME_WIDTH - 3.0 * BUTTON - 2.0 * 6.0;
        let row_layout = Layout::left_to_right(Align::Center);
        ui.allocate_ui_with_layout(vec2(NAME_WIDTH, FIELD_HEIGHT), row_layout, |ui| {
            ui.set_width(NAME_WIDTH);
            let hint = t!("checks.name_hint");
            let field = style::field(ui, ("verificación", row.key), &mut row.name, &hint);
            let label = t!("checks.name_of", number = number, repo = repo);
            style::field_name(ui, &field, &label);
            take(focus, &Focus::Name(row.key), &field);
        });
        ui.allocate_ui_with_layout(vec2(room, FIELD_HEIGHT), row_layout, |ui| {
            ui.set_width(room);
            let hint = t!("checks.command_hint");
            let field = style::code_field(ui, ("comando", row.key), &mut row.command, &hint);
            let label = t!("checks.command_of", name = named, repo = repo);
            style::field_name(ui, &field, &label);
            is_typing = field.has_focus();
        });
        ui.spacing_mut().item_spacing.x = 0.0;
        for (icon, press, enabled, label) in [
            (Icon::Raise, Press::Up, at > 0, "checks.up"),
            (Icon::Expand, Press::Down, at + 1 < count, "checks.down"),
            (Icon::Close, Press::Remove, true, "checks.remove"),
        ] {
            let button = ui.add_enabled_ui(enabled, |ui| {
                icon.button(ui, &t!(label, name = named, repo = repo))
            });
            let button = button.inner;
            match press {
                Press::Up => take(focus, &Focus::Up(row.key), &button),
                Press::Down => take(focus, &Focus::Down(row.key), &button),
                Press::Remove => {}
            }
            if button.clicked() {
                pressed = Some(press);
            }
        }
    });
    // En el campo, lo que no se ve seguiría escondido. Mientras se escribe, no: cada espacio
    // final movería lo de abajo.
    if !is_typing && checks::visible_command(&row.command) != row.command {
        ui.label(style::command(&row.command, colors().warn));
    }
    pressed
}

/// Cómo dice el archivo ahora cada repo que cambió.
fn said(was: &Checks, now: &Checks) -> Vec<String> {
    let repos: BTreeSet<_> = was.repos.keys().chain(now.repos.keys()).collect();
    repos
        .into_iter()
        .filter(|repo| was.repos.get(*repo) != now.repos.get(*repo))
        .map(|repo| {
            let list = now.repos.get(repo).into_iter().flatten();
            let list: Vec<_> = list
                .map(|check| {
                    format!(
                        "{}: {}",
                        checks::visible(&check.name),
                        checks::visible_command(&check.command)
                    )
                })
                .collect();
            let repo = checks::visible(repo);
            if list.is_empty() {
                t!("checks.now_none", repo = repo).into_owned()
            } else {
                t!("checks.now", repo = repo, checks = list.join(" · ")).into_owned()
            }
        })
        .collect()
}

/// Lo que espera respuesta: el repo, sus comandos aceptados antes y los de ahora.
type Pending = (String, Vec<String>, Vec<Check>);

fn visible_names(pending: &[Pending]) -> Vec<String> {
    let names = pending.iter().map(|(repo, ..)| checks::visible(repo));
    names.collect()
}

fn asked_list(ui: &mut Ui, pending: &[Pending]) {
    ui.spacing_mut().item_spacing.y = 6.0;
    style::heading(ui, t!("checks.to_accept"));
    ui.label(style::strong(t!("checks.warning")));
    let changes: Vec<_> = pending
        .iter()
        .map(|(repo, accepted, new)| (repo, checks::changes(accepted, new)))
        .collect();
    let count: usize = changes.iter().map(|(_, lines)| lines.len()).sum();
    let key = if count == 1 { "one" } else { "other" };
    ui.label(t!(format!("checks.count.{key}"), count = count));
    let names = visible_names(pending);
    let key = if names.len() == 1 { "one" } else { "other" };
    ui.label(t!(
        format!("checks.until_then.{key}"),
        repos = i18n::list(&names)
    ));
    ui.add_space(8.0);
    for (repo, lines) in &changes {
        asked_card(ui, repo, lines);
        ui.add_space(8.0);
    }
}

/// La tarjeta de un repo en la pregunta.
fn asked_card(ui: &mut Ui, repo: &str, changes: &[Change]) {
    Frame::new()
        .fill(colors().card)
        .stroke(egui::Stroke::new(1.0, colors().line))
        .corner_radius(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            let inside = || Frame::new().inner_margin(Margin::symmetric(16, 12));
            inside().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(style::strong(checks::visible(repo)));
            });
            for change in changes {
                style::rule(ui);
                inside().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    asked_row(ui, change);
                });
            }
        });
}

/// Qué es a la izquierda y los comandos a la derecha; si no caben, uno bajo el otro.
fn asked_row(ui: &mut Ui, change: &Change) {
    const LEFT: f32 = 204.0;
    let why = match change.origin {
        Origin::Arrived => t!("checks.origin.arrived"),
        Origin::Outside => t!("checks.origin.outside"),
        Origin::Removed => t!("checks.origin.removed"),
        Origin::Moved => t!("checks.origin.moved"),
    };
    let what = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        if let Some(check) = &change.check {
            ui.label(style::strong(checks::visible(&check.name)));
        }
        ui.label(why);
    };
    let commands = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        if let Some(before) = &change.before {
            command_line(ui, "-", &t!("checks.before"), before, colors().error);
        }
        if let Some(check) = &change.check {
            command_line(ui, "+", &t!("checks.after"), &check.command, colors().ok);
        }
    };
    if ui.available_width() < 2.0 * LEFT + 200.0 {
        what(ui);
        ui.add_space(6.0);
        commands(ui);
        return;
    }
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(LEFT);
            what(ui);
        });
        ui.vertical(commands);
    });
}

fn command_line(ui: &mut Ui, sign: &str, label: &str, command: &str, color: egui::Color32) {
    Frame::new()
        .fill(colors().tinted(color))
        .corner_radius(4)
        .inner_margin(Margin::symmetric(10, 2))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                // El color queda para el signo y el fondo: el texto se lee siempre.
                ui.label(RichText::new(sign).color(color));
                ui.label(style::strong(label));
                ui.vertical(|ui| {
                    let text = style::command(command, colors().strong);
                    ui.add(egui::Label::new(text).wrap());
                });
            });
        });
}
