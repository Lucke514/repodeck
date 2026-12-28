//! «Reglas»: lo que se revisa en cada commit y cada subida, y la firma de Claude Code. Un cambio
//! del archivo hecho fuera de aquí se acepta o se rechaza antes de seguir.

mod exceptions;
mod form;
mod words;

use std::path::{Path, PathBuf};
use std::{fs, io};

use eframe::egui::{self, Frame, Ui};
use rust_i18n::t;

use super::attribution::Attribution;
use super::broken;
use crate::core::claude_settings::EditError;
use crate::core::config_file::{self, SaveError};
use crate::core::diff;
use crate::core::rules::file::{self, Mistake};
use crate::core::rules::{RuleSet, Rules, is_branch_name, is_type_name};
use crate::core::settings_files::{self, Files, Scope};
use crate::services::accepted_rules::{AcceptedRules, Reading, State};
use crate::services::guard::Guard;
use crate::ui::style;
use crate::ui::theme::colors;

/// Por qué no se guardó.
#[derive(Debug)]
pub enum Failure {
    /// El archivo de reglas cambió mientras se editaba: en qué, en palabras, y lo que dice.
    Rules {
        changes: Vec<String>,
        disk: Box<Rules>,
    },
    Settings(EditError),
}

/// Adónde va el teclado al cambiar de pantalla.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Back,
    Change,
}

/// Lo que la sección le pide al panel.
pub enum Asked {
    /// Guardar la propuesta.
    Activate,
    Open(PathBuf),
    Failed(String),
}

#[derive(Default)]
pub struct RulesSection {
    root: PathBuf,
    accepted: Option<AcceptedRules>,
    /// Lo último que se leyó del disco.
    reading: Option<Reading>,
    /// No se pudo leer.
    error: Option<String>,
    /// Las que regían cuando se empezó a editar.
    saved: Rules,
    draft: Rules,
    /// Se pasó de no tener reglas a tenerlas, y nadie lo ha preguntado.
    turned_on: bool,
    /// Lo del archivo que la persona ya decidió reemplazar.
    kept: Option<Rules>,
    focus: Option<Focus>,
    pub attribution: Attribution,
    /// El repo cuyas excepciones se están viendo.
    repo: Option<String>,
    /// Lo escrito para agregar un tipo y una rama.
    new_type: String,
    new_branch: String,
}

fn failed(err: String) -> Failure {
    Failure::Settings(EditError::Failed(err))
}

/// Deja un archivo como estaba antes.
fn restore(path: &Path, text: Option<&str>) -> Result<(), String> {
    match text {
        Some(text) => config_file::write(path, text),
        None => match fs::remove_file(path) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => {
                Err(t!("error.write", path = path.display(), err = err).into_owned())
            }
            _ => Ok(()),
        },
    }
}

/// Las reglas que hay que cumplir según lo leído.
fn in_force(reading: &Reading) -> Rules {
    reading.state.in_force().unwrap_or_default()
}

fn same(one: &Rules, other: &Rules) -> bool {
    one.clone().normalized() == other.clone().normalized()
}

impl RulesSection {
    /// Lee las reglas la primera vez: el panel recién ahí sabe dónde están las aceptadas.
    pub fn connect(&mut self, root: &Path, guard: &Guard) {
        if self.accepted.is_none() {
            root.clone_into(&mut self.root);
            self.accepted = Some(guard.accepted());
            self.refresh();
        }
    }

    /// Mira el archivo. Lo que la persona está editando no se toca.
    pub fn refresh(&mut self) {
        let Some(accepted) = &self.accepted else {
            return;
        };
        match accepted.open(&self.root) {
            Ok(reading) => {
                if !self.rules_dirty() {
                    self.saved = in_force(&reading);
                    self.draft = self.saved.clone();
                }
                self.reading = Some(reading);
                self.error = None;
            }
            Err(err) => {
                self.reading = None;
                self.error = Some(err);
            }
        }
    }

    pub fn is_pending(&self) -> Option<bool> {
        let reading = self.reading.as_ref()?;
        Some(reading.state.awaits_acceptance())
    }

    /// Si hay reglas que cumplir, y se sabe cuáles.
    fn applies(&self) -> bool {
        let rules = self.reading.as_ref().map(in_force);
        rules.is_some_and(|rules| rules != Rules::default())
    }

    /// Si desde la última vez que se preguntó pasó a haberlas.
    pub fn take_turned_on(&mut self) -> bool {
        std::mem::take(&mut self.turned_on)
    }

    fn rules_dirty(&self) -> bool {
        !same(&self.saved, &self.draft)
            || is_type_name(self.new_type.trim())
            || is_branch_name(self.new_branch.trim())
    }

    pub fn is_dirty(&self) -> bool {
        self.rules_dirty() || self.attribution.is_dirty()
    }

    /// Si se ven los controles, y no un archivo roto o un cambio por aceptar. Con algo a medio
    /// editar, el cambio se muestra al guardar.
    pub fn shows_form(&self) -> bool {
        match self.reading.as_ref().map(|reading| &reading.state) {
            None | Some(State::Broken { .. } | State::BrokenUnaccepted { .. }) => false,
            Some(State::Pending { .. } | State::Unaccepted { .. }) => self.rules_dirty(),
            Some(State::Absent | State::InForce(_)) => true,
        }
    }

    /// Si se están viendo las excepciones de un repo.
    pub fn in_exceptions(&self) -> bool {
        self.repo.is_some() && self.shows_form()
    }

    pub fn leave_exceptions(&mut self) {
        self.add_new();
        self.repo = None;
        self.focus = Some(Focus::Change);
    }

    /// Deja la propuesta lista para guardar y devuelve lo que había. Con una firma propia en los
    /// commits, se conserva y la regla de firma no se activa.
    pub fn propose(&mut self) -> (Rules, Attribution) {
        let before = (self.draft.clone(), self.attribution.clone());
        self.draft.shared = RuleSet::proposed();
        if self.attribution.signs_with_own_text() {
            self.draft.shared.signature = None;
        } else {
            self.attribution.hide_in_commits();
        }
        before
    }

    /// Quita la propuesta que no se pudo guardar.
    pub fn withdraw(&mut self, (draft, attribution): (Rules, Attribution)) {
        (self.draft, self.attribution) = (draft, attribution);
    }

    /// Descarta lo editado en las reglas. La atribución no se toca.
    pub fn reload(&mut self) {
        self.clear_new();
        self.kept = None;
        self.draft = self.saved.clone();
        self.refresh();
    }

    pub fn discard(&mut self, files: &Files) {
        self.reload();
        self.attribution.load(files);
    }

    /// La persona deja las suyas sobre las del archivo que se le mostraron.
    pub fn keep_mine(&mut self, shown: Rules) {
        self.kept = Some(shown);
    }

    /// Después de guardar.
    pub fn saved(&mut self, files: &Files) {
        self.kept = None;
        self.saved = self.draft.clone();
        let applied = self.applies();
        self.refresh();
        self.turned_on |= !applied && self.applies();
        self.attribution.load(files);
    }

    /// Guarda las reglas y la atribución, las dos o ninguna. Responde si ya rige todo: cambiaron
    /// las reglas y no la atribución.
    pub fn save(&mut self, root: &Path) -> Result<bool, Failure> {
        self.add_new();
        let writing = match &self.accepted {
            Some(accepted) if self.rules_dirty() => Some((accepted, self.on_disk(accepted, root)?)),
            _ => None,
        };
        let signing = self.attribution.is_dirty();
        let settings = settings_files::path(root, Scope::Shared);
        let before = config_file::read(&settings).map_err(failed)?;
        // La atribución primero: si choca con el disco, no queda media firma guardada.
        self.attribution.save(root).map_err(Failure::Settings)?;
        let Some((accepted, now)) = writing else {
            return Ok(false);
        };
        if let Err(failure) = self.write(accepted, root, now) {
            if signing {
                restore(&settings, before.as_deref()).map_err(failed)?;
            }
            return Err(failure);
        }
        Ok(!signing)
    }

    /// Lo que dice el archivo, si se le puede guardar encima.
    fn on_disk(&self, accepted: &AcceptedRules, root: &Path) -> Result<Reading, Failure> {
        let now = accepted.read(root).map_err(failed)?;
        let disk = match &now.state {
            State::Absent => Rules::default(),
            State::InForce(rules)
            | State::Pending { new: rules, .. }
            | State::Unaccepted { new: rules } => rules.clone(),
            State::Broken { line, .. } | State::BrokenUnaccepted { line } => {
                let mistake = broken::mistake(*line, false);
                return Err(failed(format!("{} {mistake}", file::PATH)));
            }
        };
        let was_shown = self.kept.as_ref().is_some_and(|kept| same(kept, &disk));
        if !was_shown && !same(&disk, &self.saved) {
            return Err(Failure::Rules {
                changes: words::changes(&self.saved, &disk),
                disk: Box::new(disk),
            });
        }
        Ok(now)
    }

    fn write(
        &self,
        accepted: &AcceptedRules,
        root: &Path,
        mut shown: Reading,
    ) -> Result<(), Failure> {
        loop {
            match accepted.save(root, &shown, &self.draft) {
                Ok(()) => return Ok(()),
                Err(SaveError::Failed(err)) => return Err(failed(err)),
                // Si solo cambiaron comentarios o espacios, se guarda sobre lo nuevo.
                Err(SaveError::Changed) => shown = self.on_disk(accepted, root)?,
            }
        }
    }

    /// Lo que se ve en lugar de los controles: el archivo roto o el cambio por aceptar.
    pub fn notice(&mut self, ui: &mut Ui) -> Option<Asked> {
        if let Some(err) = &self.error {
            let title = t!("rules.cannot_read");
            if style::notice(ui, colors().error, title, err, &[&t!("panel.read_again")]).is_some() {
                self.refresh();
            }
            return None;
        }
        let reading = self.reading.as_ref()?;
        match reading.state {
            State::Broken { line, .. } => {
                self.broken(ui, Mistake { line }, t!("rules.still_in_force").into())
            }
            State::BrokenUnaccepted { line } => {
                self.broken(ui, Mistake { line }, t!("rules.nothing_in_force").into())
            }
            State::Pending { .. } | State::Unaccepted { .. } => self.pending(ui),
            State::Absent | State::InForce(_) => None,
        }
    }

    fn broken(&mut self, ui: &mut Ui, mistake: Mistake, footnote: String) -> Option<Asked> {
        let path = self.root.join(file::PATH);
        let text = self.reading.as_ref().and_then(Reading::file)?;
        let comma = file::misses_comma(text);
        let notice = broken::Broken {
            title: t!("rules.cannot_read").into_owned(),
            file: Path::new(file::PATH),
            message: broken::mistake(mistake.line, comma),
            excerpt: Some(broken::around(text, mistake.line)),
            footnote,
        };
        match notice.show(ui)? {
            broken::Answer::Open => Some(Asked::Open(path)),
            broken::Answer::ReadAgain => {
                self.refresh();
                None
            }
        }
    }

    /// El cambio hecho fuera de aquí, para aceptarlo o rechazarlo.
    fn pending(&mut self, ui: &mut Ui) -> Option<Asked> {
        let reading = self.reading.as_ref()?;
        // Sin nada aceptado no hay adónde volver: no se ofrece rechazar.
        let (accepted, new) = match &reading.state {
            State::Pending { accepted, new } => (Some(accepted.clone()), new),
            State::Unaccepted { new } => (None, new),
            _ => return None,
        };
        let rejects = accepted.is_some();
        let mut answer = None;
        egui::Panel::bottom("cambio de reglas")
            .show_separator_line(false)
            .frame(Frame::new())
            .show(ui, |ui| {
                style::rule_across(ui);
                ui.add_space(8.0);
                let (reject, accept) = (t!("rules.reject"), t!("rules.accept"));
                let buttons: &[&str] = if rejects {
                    &[&reject, &accept]
                } else {
                    &[&accept]
                };
                let room = style::width_of(ui, buttons);
                style::entry(
                    ui,
                    room,
                    |ui| {
                        if rejects {
                            ui.label(t!("rules.reject_note"));
                        }
                    },
                    |ui| {
                        if rejects && style::secondary(ui, reject).clicked() {
                            answer = Some(false);
                        }
                        if style::primary(ui, true, accept).clicked() {
                            answer = Some(true);
                        }
                    },
                );
            });
        let subtitle = if rejects {
            t!("rules.previous_in_force")
        } else {
            t!("rules.nothing_until_accepted")
        };
        let mut sentences = words::changes(&accepted.unwrap_or_default(), new);
        if reading.file().is_none() {
            sentences.insert(0, t!("rules.file_deleted").into_owned());
        }
        let lines = diff::lines(
            reading.accepted_file().unwrap_or_default(),
            reading.file().unwrap_or_default(),
        );
        super::scroll(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            style::heading(ui, t!("rules.changed_outside"));
            ui.label(subtitle);
            ui.add_space(14.0);
            style::card(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(style::code(file::PATH));
                for sentence in sentences {
                    ui.label(sentence);
                }
                ui.add_space(12.0);
                style::diff_lines(ui, &lines);
            });
            ui.add_space(8.0);
        });
        self.answer(answer?)
    }

    /// Acepta o rechaza lo que se mostró. Si el archivo cambió otra vez, se vuelve a mostrar.
    fn answer(&mut self, accept: bool) -> Option<Asked> {
        let (accepted, shown) = (self.accepted.as_ref()?, self.reading.as_ref()?);
        let done = if accept {
            accepted
                .accept(&self.root, shown)
                .map_err(SaveError::Failed)
        } else {
            accepted.reject(&self.root, shown)
        };
        let applied = self.applies();
        self.refresh();
        self.turned_on |= !applied && self.applies();
        match done {
            Err(SaveError::Failed(err)) => Some(Asked::Failed(err)),
            Ok(()) | Err(SaveError::Changed) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El archivo cambia entre que se lee y se escribe.
    #[test]
    fn a_change_while_writing_says_what_changed() {
        rust_i18n::set_locale("es");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(file::PATH);
        config_file::write(&path, r#"{"maxFiles": 20}"#).unwrap();
        let accepted = AcceptedRules::new(dir.path().join("datos"));
        let mut section = RulesSection {
            saved: file::parse(r#"{"maxFiles": 20}"#).unwrap(),
            ..RulesSection::default()
        };
        section.draft = file::parse(r#"{"maxFiles": 99}"#).unwrap();
        let shown = accepted.open(dir.path()).unwrap();
        config_file::write(&path, r#"{"maxFiles": 7}"#).unwrap();
        let failure = section.write(&accepted, dir.path(), shown).unwrap_err();
        let Failure::Rules { changes, .. } = failure else {
            panic!("{failure:?}");
        };
        assert_eq!(changes, ["El máximo pasa de 20 a 7 archivos."]);

        // Si solo cambió un comentario, se guarda y se conserva.
        config_file::write(&path, "{\"maxFiles\": 20}").unwrap();
        let shown = accepted.open(dir.path()).unwrap();
        config_file::write(&path, "// Nota.\n{\"maxFiles\": 20}").unwrap();
        section.write(&accepted, dir.path(), shown).unwrap();
        let written = config_file::read(&path).unwrap().unwrap();
        assert!(
            written.contains("Nota") && written.contains("99"),
            "{written}"
        );
    }
}
