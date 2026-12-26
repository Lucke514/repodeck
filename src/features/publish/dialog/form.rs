//! El formulario: dueño, nombre, visibilidad, firma y archivos.

use eframe::egui::{Align, ComboBox, Frame, Layout, Margin, ScrollArea, Stroke, Ui};
use rust_i18n::t;

use super::{Prepared, Publish, ROW, Request};
use crate::core::i18n;
use crate::services::publish::{self, Contents, Identity, Refusal, Trouble};
use crate::services::publish_flow::Problem;
use crate::services::tools::Tools;
use crate::ui::style::{self, Row, buttons};
use crate::ui::theme::colors;

impl Publish {
    pub(super) fn form(&mut self, ui: &mut Ui, tools: &Tools) -> Option<Request> {
        // El formulario se desplaza entero si la ventana es baja; el pie queda siempre a la vista.
        let room = (ui.ctx().content_rect().height() - 190.0).max(120.0);
        ScrollArea::vertical().max_height(room).show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);
            self.destination(ui);
            self.visibility(ui);
            self.signature(ui);
            self.files(ui);
        });
        let in_history = self.excluded_from_history();
        if !in_history.is_empty() {
            let names = in_history.join(", ");
            ui.colored_label(colors().warn, t!("publish.in_history", names = names));
        }
        self.show_problem(ui);

        let signed = self.has_identity() || self.identity.is_complete();
        let ready = publish::is_valid_name(self.name.trim())
            && (!self.public || self.understood)
            && signed
            && in_history.is_empty();
        let mut request = None;
        let mut start = false;
        ui.separator();
        buttons(ui, |ui| {
            let text = if self.public {
                t!("publish.submit_public")
            } else {
                t!("publish.submit_private")
            };
            start = style::primary(ui, ready, text).clicked();
            if style::secondary(ui, t!("confirm.cancel")).clicked() {
                request = Some(Request::Close);
            }
            if !in_history.is_empty() && style::secondary(ui, t!("publish.ask_claude")).clicked() {
                let names = in_history.join(", ");
                let prompt = t!("publish.claude_prompt", names = names).into_owned();
                request = Some(Request::AskClaude(prompt));
            }
        });
        if start {
            self.start(ui.ctx(), tools);
        }
        request
    }

    pub(super) fn has_identity(&self) -> bool {
        self.prepared
            .as_ref()
            .is_some_and(|prepared| prepared.identity.is_some())
    }

    /// Los desmarcados que igual se publicarían, porque están en un commit.
    fn excluded_from_history(&self) -> Vec<String> {
        self.contents()
            .files
            .iter()
            .filter(|file| file.in_history && !self.chosen.contains(&file.path))
            .map(|file| file.path.clone())
            .collect()
    }

    fn contents(&self) -> &Contents {
        static NOTHING: Contents = Contents {
            files: Vec::new(),
            commits: 0,
        };
        self.prepared
            .as_ref()
            .and_then(|prepared| prepared.contents.as_ref().ok())
            .unwrap_or(&NOTHING)
    }

    fn destination(&mut self, ui: &mut Ui) {
        let Some(Prepared {
            account: Ok((account, organizations)),
            ..
        }) = &self.prepared
        else {
            return;
        };
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            let label = left.label(style::strong(t!("publish.owner")));
            let mine = format!("{} ({})", account.login, t!("publish.profile"));
            let of = |name: &str| format!("{name} ({})", t!("publish.organization"));
            let current = self.organization.as_deref().map_or(mine.clone(), of);
            let width = left.available_width();
            let picker = ComboBox::from_id_salt("dueño")
                .width(width)
                .selected_text(style::strong(current))
                .show_ui(left, |ui| {
                    ui.selectable_value(&mut self.organization, None, mine);
                    for name in organizations {
                        ui.selectable_value(&mut self.organization, Some(name.clone()), of(name));
                    }
                });
            picker.response.labelled_by(label.id);
            let label = t!("publish.name");
            let name = style::labeled_field(right, "nombre del repo", label, &mut self.name, "");
            if std::mem::take(&mut self.focus) {
                name.request_focus();
            }
        });
        if !publish::is_valid_name(self.name.trim()) {
            ui.colored_label(colors().warn, t!("publish.name_invalid"));
        }
    }

    fn visibility(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            for (ui, public, text, detail) in [
                (
                    left,
                    false,
                    t!("publish.private"),
                    t!("publish.private_detail"),
                ),
                (
                    right,
                    true,
                    t!("publish.public"),
                    t!("publish.public_detail"),
                ),
            ] {
                if style::option(ui, self.public == public, &text, &detail).clicked() {
                    chosen = Some(public);
                }
            }
        });
        if let Some(public) = chosen {
            self.choose_visibility(public);
        }
        if !self.public {
            return;
        }
        Frame::new()
            .stroke(Stroke::new(1.0, colors().warn))
            .corner_radius(6)
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let warning = match self.repos.len() {
                    0 => t!("publish.warning.none").into_owned(),
                    count => i18n::count("publish.warning", count),
                };
                ui.label(style::strong(warning));
                let text = style::strong(t!("publish.understood"));
                ui.checkbox(&mut self.understood, text);
            });
    }

    /// Cambiar la visibilidad siempre vuelve a pedir la confirmación.
    fn choose_visibility(&mut self, public: bool) {
        self.public = public;
        self.understood = false;
    }

    fn signature(&mut self, ui: &mut Ui) {
        if self.has_identity() {
            return;
        }
        ask_identity(ui, &mut self.identity);
    }

    fn files(&mut self, ui: &mut Ui) {
        let contents = self.contents().clone();
        ui.horizontal(|ui| {
            ui.label(style::strong(t!("publish.files")));
            let (some, all) = (self.chosen.len(), contents.files.len());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(t!("publish.files_count", some = some, all = all));
            });
        });
        let height = (ROW * contents.files.len() as f32).clamp(ROW, ROW * 6.0);
        Frame::new()
            .stroke(Stroke::new(1.0, colors().line))
            .corner_radius(6)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ScrollArea::vertical()
                    .id_salt("archivos")
                    .auto_shrink([false, false])
                    .max_height(height)
                    .show_rows(ui, ROW, contents.files.len(), |ui, range| {
                        for file in &contents.files[range] {
                            let on = self.chosen.contains(&file.path);
                            let note = if file.secret {
                                t!("publish.may_be_secret")
                            } else {
                                "".into()
                            };
                            let row = Row {
                                height: ROW,
                                on,
                                enabled: true,
                                highlight: false,
                                prefix: "",
                                text: &file.path,
                                note: &note,
                                note_color: colors().warn,
                                monospace: true,
                            };
                            let row = ui.push_id(&file.path, |ui| row.show(ui).clicked());
                            if row.inner && !self.chosen.remove(&file.path) {
                                self.chosen.insert(file.path.clone());
                            }
                        }
                    });
            });
        ui.label(t!("publish.files_detail"));
        if contents.commits > 0 {
            let text = i18n::count("publish.history", contents.commits as usize);
            ui.colored_label(colors().warn, text);
        }
    }

    fn show_problem(&mut self, ui: &mut Ui) {
        let owner = match &self.prepared {
            Some(Prepared {
                account: Ok((account, _)),
                ..
            }) => self.order(account).owner,
            _ => String::new(),
        };
        let message = match &self.problem {
            None | Some(Problem::Push(_)) => return,
            Some(Problem::Commit(Trouble::NoIdentity)) => t!("publish.no_identity").into_owned(),
            Some(Problem::Commit(Trouble::Git(err))) => {
                t!("publish.commit_failed", err = err).into_owned()
            }
            Some(Problem::Create(Refusal::NameTaken)) => {
                t!("publish.name_taken", owner = owner).into_owned()
            }
            Some(Problem::Create(Refusal::WrongVisibility)) => {
                t!("publish.wrong_visibility").into_owned()
            }
            Some(Problem::Create(Refusal::Failed(failure))) => failure.message(),
            Some(Problem::Create(Refusal::NotAllowed(err))) => {
                let what = if self.public {
                    t!("publish.not_allowed_public", owner = owner)
                } else {
                    t!("publish.not_allowed_private", owner = owner)
                };
                format!("{what}\n{err}")
            }
        };
        ui.colored_label(colors().error, message);
        let refused = matches!(&self.problem, Some(Problem::Create(Refusal::NotAllowed(_))));
        if refused && self.public && style::secondary(ui, t!("publish.make_private")).clicked() {
            self.choose_visibility(false);
            self.problem = None;
        }
    }
}

/// Nombre y correo para firmar, cuando Git no los tiene.
pub fn ask_identity(ui: &mut Ui, identity: &mut Identity) {
    ui.label(style::strong(t!("publish.sign_as")));
    ui.columns(2, |columns| {
        let [left, right] = columns else { return };
        let label = t!("publish.sign_name");
        style::labeled_field(left, "firma", label, &mut identity.name, "");
        let label = t!("publish.sign_email");
        style::labeled_field(right, "correo", label, &mut identity.email, "");
    });
    ui.label(t!("publish.sign_detail"));
}
