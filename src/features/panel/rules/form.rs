//! Los controles de las reglas del workspace, y la propuesta para quien no tiene.

use std::num::NonZeroU32;

use eframe::egui::text::LayoutJob;
use eframe::egui::{self, Key, Ui};
use rust_i18n::t;

use super::{Asked, RulesSection, words};
use crate::core::rules::{ProtectedBranches, RuleSet, Rules, Types, is_branch_name, is_type_name};
use crate::ui::style;
use crate::ui::theme::colors;

/// Lo que se ve corrido bajo su casilla.
const INSET: f32 = 24.0;
const NEW_TYPE: &str = "nuevo tipo";
const NEW_BRANCH: &str = "otra rama";

impl RulesSection {
    pub fn form(&mut self, ui: &mut Ui, repos: &[String]) -> Option<Asked> {
        if self.repo.is_some() {
            self.exceptions(ui, repos);
            None
        } else if self.saved.clone().normalized() == Rules::default() {
            self.off(ui)
        } else {
            self.on(ui, repos);
            None
        }
    }

    /// Sin reglas: la propuesta, y al lado la atribución de siempre.
    fn off(&mut self, ui: &mut Ui) -> Option<Asked> {
        let mut asked = None;
        // La atribución cede ancho antes de pasar abajo: sus opciones caben en menos.
        let side = (ui.available_width() * 0.46).floor().min(440.0);
        columns(
            ui,
            self,
            (side, 40.0, 360.0),
            |ui, section| {
                intro(ui, t!("rules.title"), t!("rules.intro"));
                ui.add_space(12.0);
                if proposal(ui, !section.attribution.signs_with_own_text()) {
                    asked = Some(Asked::Activate);
                }
            },
            |ui, section| section.attribution.show(ui),
        );
        asked
    }

    fn on(&mut self, ui: &mut Ui, repos: &[String]) {
        columns(
            ui,
            self,
            (400.0, 32.0, 420.0),
            |ui, section| {
                intro(ui, t!("rules.title"), t!("rules.shared_intro"));
                ui.add_space(12.0);
                section.rules(ui);
            },
            |ui, section| {
                style::card(ui, |ui| {
                    let hint = t!("rules.session_url_hint");
                    section.attribution.rest(ui, &hint);
                });
                ui.add_space(12.0);
                section.exceptions_card(ui, repos);
            },
        );
    }

    fn rules(&mut self, ui: &mut Ui) {
        self.attribution
            .commit_rule(ui, &mut self.draft.shared.signature);
        ui.label(t!("rules.for_every_agent"));
        ui.add_space(12.0);

        let proposed = RuleSet::proposed();
        let text = words::with_form(
            |form| t!("rules.message_form", form = form).into_owned(),
            colors().strong,
        );
        if style::checkbox(ui, self.draft.shared.types.is_some(), text).clicked() {
            let saved = self.saved.shared.types.clone();
            self.draft.shared.types = match self.draft.shared.types {
                Some(_) => None,
                None => saved.or(proposed.types),
            };
            self.new_type.clear();
        }
        if self.draft.shared.types.is_some() {
            inset(ui, |ui| {
                types_editor(ui, &mut self.draft.shared.types, &mut self.new_type);
            });
        }
        ui.add_space(12.0);

        let max = &mut self.draft.shared.max_files;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            // La casilla queda al centro del campo.
            ui.set_row_height(36.0);
            let text = t!("rules.max_files");
            if style::checkbox(ui, max.is_some(), plain(&text)).clicked() {
                *max = match max {
                    Some(_) => None,
                    None => self.saved.shared.max_files.or(proposed.max_files),
                };
            }
            if let Some(max) = max {
                number_field(ui, "máximo", &t!("rules.max_label"), max);
            }
        });
        ui.add_space(12.0);

        ui.label(style::strong(t!("rules.protected_branches")));
        let branches = &mut self.draft.shared.protected_branches;
        let mut now = branches.clone().unwrap_or_default();
        for (on, text) in [
            (&mut now.main, t!("rules.main_of_each")),
            (&mut now.workspace, t!("rules.main_of_workspace")),
        ] {
            if style::checkbox(ui, *on, plain(&text)).clicked() {
                *on = !*on;
            }
        }
        inset(ui, |ui| {
            branches_editor(ui, &mut now, &mut self.new_branch);
        });
        // Sin ninguna, la regla queda apagada.
        *branches = (now != ProtectedBranches::default()).then_some(now);
    }

    /// Lo escrito y sin agregar también es algo que la persona quiere guardar.
    pub(super) fn add_new(&mut self) {
        let kind = self.new_type.trim().to_owned();
        let branch = self.new_branch.trim().to_owned();
        // En un repo, solo lo que tiene un valor propio: nunca lo compartido.
        let (types, branches) = match &self.repo {
            Some(repo) => match self.draft.repos.get_mut(repo) {
                Some(own) => (
                    own.types.as_mut().filter(|own| own.is_some()),
                    own.protected_branches.as_mut().filter(|own| own.is_some()),
                ),
                None => (None, None),
            },
            None => (
                Some(&mut self.draft.shared.types),
                Some(&mut self.draft.shared.protected_branches),
            ),
        };
        if let Some(types) = types
            && is_type_name(&kind)
        {
            add_type(types, kind);
        }
        if let Some(branches) = branches
            && is_branch_name(&branch)
        {
            branches.get_or_insert_default().others.insert(branch);
        }
        self.clear_new();
    }

    pub(super) fn clear_new(&mut self) {
        self.new_type.clear();
        self.new_branch.clear();
    }
}

/// Dos columnas, la segunda de ancho fijo. Si a la primera le quedan menos de `min`, van una bajo
/// la otra.
fn columns(
    ui: &mut Ui,
    section: &mut RulesSection,
    (side, gap, min): (f32, f32, f32),
    main: impl FnOnce(&mut Ui, &mut RulesSection),
    aside: impl FnOnce(&mut Ui, &mut RulesSection),
) {
    let width = ui.available_width() - side - gap;
    if width < min {
        main(ui, section);
        ui.add_space(16.0);
        aside(ui, section);
        return;
    }
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.vertical(|ui| {
            style::apply(ui);
            ui.set_width(width);
            main(ui, section);
        });
        ui.vertical(|ui| {
            style::apply(ui);
            ui.set_width(side);
            aside(ui, section);
        });
    });
}

pub(super) fn intro(ui: &mut Ui, title: impl Into<String>, detail: impl Into<String>) {
    style::heading(ui, title);
    ui.label(detail.into());
}

/// La propuesta completa, sin la firma si no se va a activar. Devuelve si la persona la activa.
fn proposal(ui: &mut Ui, signature: bool) -> bool {
    let rules = RuleSet::proposed();
    let max = rules.max_files.map_or(0, NonZeroU32::get);
    let form = words::with_form(
        |form| t!("rules.message_form", form = form).into_owned(),
        colors().strong,
    );
    style::card(ui, |ui| {
        ui.label(style::strong(t!("rules.proposal")));
        let signature = signature.then(|| plain(&t!("rules.proposal_signature")));
        let others = [
            form,
            plain(&t!("rules.proposal_max", max = max)),
            plain(&t!("rules.proposal_branches")),
        ];
        for item in signature.into_iter().chain(others) {
            ui.add_space(2.0);
            style::rule(ui);
            ui.add_space(2.0);
            ui.label(item);
        }
        ui.add_space(8.0);
        style::primary(ui, true, t!("rules.activate")).clicked()
    })
}

/// Un texto de una casilla o de una lista.
pub(super) fn plain(text: &str) -> LayoutJob {
    let font = egui::FontId::proportional(14.0);
    LayoutJob::simple_singleline(text.to_owned(), font, colors().strong)
}

pub(super) fn inset(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.add_space(INSET);
        ui.vertical(content);
    });
}

fn add_type(types: &mut Option<Types>, new: String) {
    let old = types.iter().flat_map(|types| types.iter().cloned());
    *types = Some(old.chain([new]).collect());
}

/// Los tipos, con cómo quitar y agregar. Sin ninguno, la regla queda apagada.
pub(super) fn types_editor(ui: &mut Ui, types: &mut Option<Types>, new: &mut String) {
    let mut removed = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for kind in types.iter().flat_map(|types| types.iter()) {
            if style::chip(ui, kind, &t!("rules.remove", name = kind)) {
                removed = Some(kind.clone());
            }
        }
    });
    if let Some(removed) = removed {
        focus_field(ui, NEW_TYPE);
        let left: Types = types
            .iter()
            .flat_map(|types| types.iter().filter(|kind| **kind != removed).cloned())
            .collect();
        *types = (!left.is_empty()).then_some(left);
    }
    ui.horizontal_wrapped(|ui| {
        let hint = t!("rules.new_type");
        if let Some(new) = add_field(ui, NEW_TYPE, &hint, new, is_type_name) {
            add_type(types, new);
        }
    });
}

/// Las otras ramas protegidas, con cómo quitar y agregar.
pub(super) fn branches_editor(ui: &mut Ui, branches: &mut ProtectedBranches, new: &mut String) {
    ui.horizontal_wrapped(|ui| {
        let mut removed = None;
        for branch in &branches.others {
            if style::chip(ui, branch, &t!("rules.remove", name = branch)) {
                removed = Some(branch.clone());
            }
        }
        if let Some(removed) = removed {
            focus_field(ui, NEW_BRANCH);
            branches.others.remove(&removed);
        }
        let hint = t!("rules.other_branch");
        if let Some(new) = add_field(ui, NEW_BRANCH, &hint, new, is_branch_name) {
            branches.others.insert(new);
        }
    });
}

/// Al quitar de una lista, el teclado queda en su campo para agregar.
fn focus_field(ui: &Ui, id: &'static str) {
    ui.data_mut(|data| data.insert_temp(focus_mark(id), true));
}

fn focus_mark(id: &'static str) -> egui::Id {
    egui::Id::unique((id, "foco"))
}

/// El campo para agregar a una lista, con Enter o con su botón. Devuelve lo agregado.
fn add_field(
    ui: &mut Ui,
    id: &'static str,
    hint: &str,
    text: &mut String,
    is_valid: fn(&str) -> bool,
) -> Option<String> {
    let field = ui
        .allocate_ui(egui::vec2(140.0, 34.0), |ui| {
            style::field(ui, id, text, hint)
        })
        .inner;
    style::field_name(ui, &field, hint);
    // Se pide después del campo: el mismo clic que quitó algo le habría quitado el foco.
    let is_asked = ui.data_mut(|data| data.remove_temp::<bool>(focus_mark(id)));
    if is_asked.is_some() {
        field.request_focus();
    }
    let by_key = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    let new = text.trim();
    let can_add = new.is_empty() || is_valid(new);
    let button = ui.add_enabled_ui(can_add, |ui| {
        style::secondary(ui, t!("panel.add")).clicked()
    });
    if by_key {
        // Para escribir el siguiente.
        field.request_focus();
    }
    if !(by_key || button.inner) || !is_valid(new) {
        return None;
    }
    let new = new.to_owned();
    text.clear();
    Some(new)
}

/// Un número mayor que cero. Lo que no lo es no se toma, y al salir vuelve el anterior.
pub(super) fn number_field(ui: &mut Ui, id: &'static str, label: &str, value: &mut NonZeroU32) {
    let written = egui::Id::unique((id, "escrito"));
    let is_focused = ui.memory(|memory| memory.has_focus(egui::Id::unique(id)));
    let kept = is_focused.then(|| ui.data(|data| data.get_temp::<String>(written)));
    let mut text = kept.flatten().unwrap_or_else(|| value.to_string());
    let field = ui
        .allocate_ui(egui::vec2(64.0, 34.0), |ui| {
            style::field(ui, id, &mut text, "")
        })
        .inner;
    style::field_name(ui, &field, label);
    if field.changed() {
        text.retain(|c| c.is_ascii_digit());
        if let Ok(number) = text.parse() {
            *value = number;
        }
    }
    ui.data_mut(|data| data.insert_temp(written, text));
}
