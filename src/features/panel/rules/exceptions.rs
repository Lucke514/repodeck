//! Las excepciones por repo: la tarjeta que las resume y la pantalla donde se cambian.

use std::collections::BTreeSet;

use eframe::egui::text::LayoutJob;
use eframe::egui::{FontId, Frame, Margin, Stroke, Ui};
use rust_i18n::t;

use super::form::{branches_editor, inset, intro, number_field, plain, types_editor};
use super::{Focus, RulesSection, words};
use crate::core::rules::{Overrides, ProtectedBranches, RuleSet, Signature};
use crate::features::work::sidebar;
use crate::ui::style;
use crate::ui::theme::colors;

#[derive(Clone, Copy)]
enum Press {
    Change,
    Off,
    Inherit,
}

impl RulesSection {
    /// Los del workspace y los que tienen excepciones aunque ya no estén.
    fn repos(&self, repos: &[String]) -> Vec<String> {
        let mut all = repos.to_vec();
        let others: BTreeSet<_> = self
            .saved
            .repos
            .keys()
            .chain(self.draft.repos.keys())
            .collect();
        all.extend(
            others
                .into_iter()
                .filter(|repo| !repos.contains(repo))
                .cloned(),
        );
        all
    }

    pub(super) fn exceptions_card(&mut self, ui: &mut Ui, repos: &[String]) {
        let repos = self.repos(repos);
        let Some(first) = repos.first() else { return };
        style::card(ui, |ui| {
            ui.label(style::strong(t!("rules.exceptions")));
            for repo in &repos {
                let said = self.draft.repos.get(repo).map(words::exceptions);
                let Some(said) = said.filter(|said| !said.is_empty()) else {
                    continue;
                };
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.label(style::strong(repo));
                    ui.vertical(|ui| {
                        for text in said {
                            ui.label(text);
                        }
                    });
                });
            }
            ui.add_space(4.0);
            let change = style::secondary(ui, t!("rules.change_exceptions"));
            if self.focus == Some(Focus::Change) {
                self.focus = None;
                change.request_focus();
            }
            if change.clicked() {
                self.add_new();
                self.repo = Some(first.clone());
                self.focus = Some(Focus::Back);
            }
        });
    }

    pub(super) fn exceptions(&mut self, ui: &mut Ui, repos: &[String]) {
        const LIST: f32 = 220.0;
        const GAP: f32 = 16.0;
        let repos = self.repos(repos);
        let back = t!("rules.back");
        let room = style::width_of(ui, &[&back]);
        let pressed = style::entry(
            ui,
            room,
            |ui| intro(ui, t!("rules.exceptions"), t!("rules.exceptions_intro")),
            |ui| {
                let button = style::secondary(ui, back);
                if self.focus == Some(Focus::Back) {
                    self.focus = None;
                    button.request_focus();
                }
                button.clicked()
            },
        );
        ui.add_space(12.0);
        let selected = self.repo.clone().filter(|repo| repos.contains(repo));
        let Some(selected) = selected.filter(|_| !pressed) else {
            self.leave_exceptions();
            return;
        };
        if ui.available_width() < LIST + GAP + 420.0 {
            self.repo_list(ui, &repos, &selected);
            ui.add_space(GAP);
            self.repo_rules(ui, &selected);
            return;
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            ui.vertical(|ui| {
                style::apply(ui);
                ui.set_width(LIST);
                self.repo_list(ui, &repos, &selected);
            });
            ui.vertical(|ui| {
                style::apply(ui);
                self.repo_rules(ui, &selected);
            });
        });
    }

    fn repo_list(&mut self, ui: &mut Ui, repos: &[String], selected: &str) {
        card(ui, |ui| {
            for (index, repo) in repos.iter().enumerate() {
                if index > 0 {
                    style::rule(ui);
                }
                let detail = words::count(self.draft.repos.get(repo));
                let row = sidebar::Row {
                    icon: None,
                    title: repo,
                    detail: &detail,
                    warning: None,
                    on: repo == selected,
                    height: 58.0,
                };
                if row.show(ui, ("excepciones", repo)).clicked() && repo != selected {
                    self.add_new();
                    self.repo = Some(repo.clone());
                }
            }
        });
    }

    /// Cada regla del repo: igual que la del workspace, con un valor propio o apagada.
    fn repo_rules(&mut self, ui: &mut Ui, repo: &str) {
        let shared = self.draft.shared.clone();
        let mut own = self.draft.repos.get(repo).cloned().unwrap_or_default();
        card(ui, |ui| {
            signature_row(ui, repo, &shared, &mut own);
            style::rule(ui);
            types_row(ui, repo, &shared, &mut own, &mut self.new_type);
            style::rule(ui);
            max_row(ui, repo, &shared, &mut own);
            style::rule(ui);
            branches_row(ui, repo, &shared, &mut own, &mut self.new_branch);
        });
        // Apagada o heredada, lo escrito y sin agregar no va a ninguna parte.
        if !matches!(own.types, Some(Some(_))) {
            self.new_type.clear();
        }
        if !matches!(own.protected_branches, Some(Some(_))) {
            self.new_branch.clear();
        }
        if own == Overrides::default() {
            self.draft.repos.remove(repo);
        } else {
            self.draft.repos.insert(repo.to_owned(), own);
        }
    }
}

fn card(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(colors().card)
        .stroke(Stroke::new(1.0, colors().line))
        .corner_radius(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            content(ui);
        });
}

/// Una regla: su nombre y cómo está a la izquierda, y lo que se puede hacer a la derecha.
/// `below` va bajo el texto y `before`, antes de los botones.
fn rule_row(
    ui: &mut Ui,
    title: String,
    detail: LayoutJob,
    presses: &[(Press, String)],
    room: f32,
    below: impl FnOnce(&mut Ui),
    before: impl FnOnce(&mut Ui),
) -> Option<Press> {
    let texts: Vec<_> = presses.iter().map(|(_, text)| &text[..]).collect();
    let room = room + style::width_of(ui, &texts);
    Frame::new()
        .inner_margin(Margin::symmetric(16, 13))
        .show(ui, |ui| {
            style::apply(ui);
            ui.set_width(ui.available_width());
            style::entry(
                ui,
                room,
                |ui| {
                    ui.label(style::strong(title));
                    ui.label(detail);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    below(ui);
                },
                |ui| {
                    before(ui);
                    let mut pressed = None;
                    for (press, text) in presses {
                        if style::secondary(ui, text).clicked() {
                            pressed = Some(*press);
                        }
                    }
                    pressed
                },
            )
        })
        .inner
}

fn text(text: impl Into<String>) -> LayoutJob {
    let font = FontId::proportional(14.0);
    LayoutJob::simple(text.into(), font, colors().text, f32::INFINITY)
}

/// Lo que se ofrece según si el repo cambia la regla, y si la tiene encendida.
fn presses(repo: &str, own: Option<bool>) -> Vec<(Press, String)> {
    let change = || {
        (
            Press::Change,
            t!("rules.change_in", repo = repo).into_owned(),
        )
    };
    let off = || (Press::Off, t!("rules.off_in", repo = repo).into_owned());
    let inherit = || (Press::Inherit, t!("rules.use_workspace").into_owned());
    match own {
        None => vec![change()],
        Some(true) => vec![off(), inherit()],
        Some(false) => vec![inherit()],
    }
}

fn off_in(repo: &str) -> LayoutJob {
    text(t!("rules.is_off_in", repo = repo))
}

fn inherited(value: &str) -> LayoutJob {
    text(t!("rules.inherits", value = value))
}

fn signature_row(ui: &mut Ui, repo: &str, shared: &RuleSet, own: &mut Overrides) {
    let title = t!("rules.signature").into_owned();
    let detail = match own.signature {
        None if shared.signature.is_some() => inherited(&t!("rules.removed")),
        None => inherited(&t!("rules.kept")),
        Some(Some(_)) => text(t!("rules.removed_in", repo = repo)),
        Some(None) => text(t!("rules.kept_in", repo = repo)),
    };
    // Solo tiene dos valores: cambiarla es dejar el contrario.
    let presses = presses(repo, own.signature.map(|_| false));
    match rule_row(ui, title, detail, &presses, 0.0, |_| {}, |_| {}) {
        Some(Press::Change) => {
            own.signature = Some(shared.signature.is_none().then_some(Signature::Remove));
        }
        Some(Press::Inherit) => own.signature = None,
        _ => {}
    }
}

fn types_row(ui: &mut Ui, repo: &str, shared: &RuleSet, own: &mut Overrides, new: &mut String) {
    let title = t!("rules.format").into_owned();
    let detail = match &own.types {
        None if shared.types.is_some() => words::with_form(
            |form| t!("rules.inherits", value = form).into_owned(),
            colors().text,
        ),
        None => inherited(&t!("rules.any_message")),
        Some(None) => off_in(repo),
        Some(Some(_)) => match &shared.types {
            Some(types) => text(t!("rules.workspace_accepts", types = words::types(types))),
            None => text(t!("rules.workspace_any_message")),
        },
    };
    let presses = presses(repo, own.types.as_ref().map(Option::is_some));
    let below = |ui: &mut Ui| {
        if let Some(types) = &mut own.types
            && types.is_some()
        {
            types_editor(ui, types, new);
        }
    };
    match rule_row(ui, title, detail, &presses, 0.0, below, |_| {}) {
        Some(Press::Change) => {
            own.types = Some(shared.types.clone().or_else(|| RuleSet::proposed().types));
        }
        Some(Press::Off) => own.types = Some(None),
        Some(Press::Inherit) => own.types = None,
        None => {}
    }
}

fn max_row(ui: &mut Ui, repo: &str, shared: &RuleSet, own: &mut Overrides) {
    let title = t!("rules.max").into_owned();
    let detail = match own.max_files {
        None => match shared.max_files {
            Some(max) => inherited(&max.to_string()),
            None => inherited(&t!("rules.no_max")),
        },
        Some(None) => off_in(repo),
        Some(Some(_)) => match shared.max_files {
            Some(max) => text(t!("rules.workspace_allows", max = max)),
            None => text(t!("rules.workspace_no_max")),
        },
    };
    let presses = presses(repo, own.max_files.map(|own| own.is_some()));
    let is_own = matches!(own.max_files, Some(Some(_)));
    let room = if is_own { 72.0 } else { 0.0 };
    let field = |ui: &mut Ui| {
        if let Some(Some(max)) = &mut own.max_files {
            let label = t!("rules.max_in", repo = repo);
            number_field(ui, "máximo del repo", &label, max);
        }
    };
    match rule_row(ui, title, detail, &presses, room, |_| {}, field) {
        Some(Press::Change) => {
            own.max_files = Some(shared.max_files.or(RuleSet::proposed().max_files));
        }
        Some(Press::Off) => own.max_files = Some(None),
        Some(Press::Inherit) => own.max_files = None,
        None => {}
    }
}

fn branches_row(ui: &mut Ui, repo: &str, shared: &RuleSet, own: &mut Overrides, new: &mut String) {
    let title = t!("rules.protected_branches").into_owned();
    // En un repo, la principal del workspace no significa nada.
    let of_repos = shared.protected_branches.clone().map(|mut branches| {
        branches.workspace = false;
        branches
    });
    let workspace = words::branches(of_repos.as_ref());
    let detail = match (&own.protected_branches, &workspace) {
        (None, Some(names)) => inherited(names),
        (None, None) => inherited(&t!("rules.none")),
        (Some(None), _) => off_in(repo),
        (Some(Some(_)), Some(names)) => text(t!("rules.workspace_protects", branches = names)),
        (Some(Some(_)), None) => text(t!("rules.workspace_protects_none")),
    };
    let on = own.protected_branches.as_ref().map(Option::is_some);
    let presses = presses(repo, on);
    let below = |ui: &mut Ui| {
        if let Some(Some(branches)) = &mut own.protected_branches {
            let label = plain(&t!("rules.main_here"));
            if style::checkbox(ui, branches.main, label).clicked() {
                branches.main = !branches.main;
            }
            inset(ui, |ui| branches_editor(ui, branches, new));
        }
    };
    match rule_row(ui, title, detail, &presses, 0.0, below, |_| {}) {
        Some(Press::Change) => {
            let proposed = || RuleSet::proposed().protected_branches.unwrap_or_default();
            let branches: ProtectedBranches = of_repos
                .filter(|branches| *branches != ProtectedBranches::default())
                .unwrap_or_else(proposed);
            own.protected_branches = Some(Some(branches));
        }
        Some(Press::Off) => own.protected_branches = Some(None),
        Some(Press::Inherit) => own.protected_branches = None,
        None => {}
    }
}
