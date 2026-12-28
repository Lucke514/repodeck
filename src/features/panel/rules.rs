//! «Reglas»: lo que se revisa en cada commit y cada subida, y la firma de Claude Code. Un cambio
//! del archivo hecho fuera de aquí se acepta o se rechaza antes de seguir.

mod exceptions;
mod form;
mod words;

use std::path::{Path, PathBuf};

use eframe::egui::{self, Frame, Ui};
use rust_i18n::t;

use super::attribution::Attribution;
use super::broken;
use crate::core::claude_settings::EditError;
use crate::core::config_file::SaveError;
use crate::core::diff;
use crate::core::rules::file::{self, Mistake};
use crate::core::rules::{RuleSet, Rules, is_branch_name, is_type_name};
use crate::core::settings_files::Files;
use crate::services::accepted_rules::{AcceptedRules, Reading, State};
use crate::services::guard::Guard;
use crate::ui::style;
use crate::ui::theme::colors;

/// Por qué no se guardó.
pub enum Failure {
    /// El archivo de reglas cambió mientras se editaba: en qué, en palabras.
    Rules(Vec<String>),
    Settings(EditError),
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
    pub attribution: Attribution,
    /// El repo cuyas excepciones se están viendo.
    repo: Option<String>,
    /// Lo escrito para agregar un tipo y una rama.
    new_type: String,
    new_branch: String,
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
        Some(matches!(reading.state, State::Pending { .. }))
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
            Some(State::Pending { .. }) => self.rules_dirty(),
            Some(State::Absent | State::InForce(_)) => true,
        }
    }

    /// Deja la propuesta lista para guardar.
    pub fn propose(&mut self) {
        self.draft.shared = RuleSet::proposed();
        self.attribution.hide_in_commits();
    }

    pub fn discard(&mut self, files: &Files) {
        self.clear_new();
        self.draft = self.saved.clone();
        self.refresh();
        self.attribution.load(files);
    }

    /// Después de guardar.
    pub fn saved(&mut self, files: &Files) {
        self.saved = self.draft.clone();
        self.refresh();
        self.attribution.load(files);
    }

    /// Guarda las reglas y la atribución. Responde si cambiaron las reglas. Con `force`, lo elegido
    /// le gana a lo que haya cambiado en disco.
    pub fn save(&mut self, root: &Path, force: bool) -> Result<bool, Failure> {
        self.add_new();
        let failed = |err| Failure::Settings(EditError::Failed(err));
        let mut writing = None;
        if let Some(accepted) = &self.accepted
            && self.rules_dirty()
        {
            let now = accepted.read(root).map_err(failed)?;
            let disk = match &now.state {
                State::Absent => Rules::default(),
                State::InForce(rules) | State::Pending { new: rules, .. } => rules.clone(),
                State::Broken { line, .. } | State::BrokenUnaccepted { line } => {
                    let mistake = broken::mistake(*line, false);
                    return Err(failed(format!("{} {mistake}", file::PATH)));
                }
            };
            if !force && !same(&disk, &self.saved) {
                return Err(Failure::Rules(words::changes(&self.saved, &disk)));
            }
            writing = Some((accepted, now));
        }
        // La atribución primero: si choca con el disco, no queda media firma guardada.
        self.attribution
            .save(root, force)
            .map_err(Failure::Settings)?;
        let Some((accepted, now)) = writing else {
            return Ok(false);
        };
        match accepted.save(root, &now, &self.draft) {
            Ok(()) => Ok(true),
            Err(SaveError::Changed) => Err(Failure::Rules(Vec::new())),
            Err(SaveError::Failed(err)) => Err(failed(err)),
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
            State::Pending { .. } => self.pending(ui),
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
        let State::Pending { accepted, new } = &reading.state else {
            return None;
        };
        let mut answer = None;
        egui::Panel::bottom("cambio de reglas")
            .show_separator_line(false)
            .frame(Frame::new())
            .show(ui, |ui| {
                style::rule_across(ui);
                ui.add_space(8.0);
                let (reject, accept) = (t!("rules.reject"), t!("rules.accept"));
                let room = style::width_of(ui, &[&reject, &accept]);
                style::entry(
                    ui,
                    room,
                    |ui| {
                        ui.label(t!("rules.reject_note"));
                    },
                    |ui| {
                        if style::secondary(ui, reject).clicked() {
                            answer = Some(false);
                        }
                        if style::primary(ui, true, accept).clicked() {
                            answer = Some(true);
                        }
                    },
                );
            });
        let mut sentences = words::changes(accepted, new);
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
            ui.label(t!("rules.previous_in_force"));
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
        self.refresh();
        match done {
            Err(SaveError::Failed(err)) => Some(Asked::Failed(err)),
            Ok(()) | Err(SaveError::Changed) => None,
        }
    }
}
