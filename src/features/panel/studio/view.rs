//! Cómo se ve la conversación con su borrador.

use std::path::Path;

use eframe::egui::{
    self, Align, Context, Frame, Key, KeyboardShortcut, Layout, Margin, Modifiers, Ui,
    accesskit::Role,
};
use rust_i18n::t;

use super::super::review::{self, Editor};
use super::super::{Cx, Note, agents as agents_section};
use super::talk::{Talk, What, new_lines};
use crate::core::diff;
use crate::core::skills::{self, Review};
use crate::core::subagents;
use crate::services::draft::{Content, Goal};
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

impl Talk {
    /// Los botones de arriba. Devuelve si la persona quiere salir.
    pub(super) fn actions(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) -> bool {
        let keys = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        let by_key = self.saving.is_none() && ui.input_mut(|input| input.consume_shortcut(&keys));
        if !self.is_ready() {
            return style::secondary(ui, t!("studio.cancel")).clicked();
        }
        let text = match self.draft.goal {
            Goal::Agent => t!("studio.save_agent"),
            Goal::Script { .. } => t!("studio.save_script"),
            _ => t!("studio.save_skill"),
        };
        ui.spacing_mut().item_spacing.x = 8.0;
        if style::primary(ui, true, text).clicked() || by_key {
            let seen = self.texts.clone();
            self.read();
            // Si Claude alcanzó a cambiarlo, la persona lo mira de nuevo.
            if self.texts == seen && self.is_ready() {
                self.error = None;
                self.review();
                // Lo nuevo ya se revisó al lado; de un cambio falta ver qué se pierde.
                if self.draft.existing.is_none() && self.saving.is_some() {
                    self.applied = self.keep(cx);
                    if let Some(saving) = self.saving.take() {
                        self.error = saving.error;
                    }
                }
            }
        }
        style::secondary(ui, t!("studio.discard")).clicked()
    }

    pub(super) fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, is_covered: bool) {
        let width = ui.available_width();
        let is_free = !is_covered && self.saving.is_none() && self.editor.is_none();
        egui::Panel::left("conversación con Claude")
            .resizable(true)
            .default_size(width * 0.5)
            .size_range(320.0..=(width - 300.0).max(320.0))
            .frame(Frame::NONE)
            .show(ui, |ui| {
                style::apply(ui);
                self.conversation(ui, cx, is_free, 20);
            });
        egui::ScrollArea::vertical()
            .id_salt("borrador")
            .auto_shrink([false, false])
            // El canal va en el margen de la página.
            .content_margin(0.0)
            .show(ui, |ui| {
                Frame::new().inner_margin(Margin::same(20)).show(ui, |ui| {
                    style::apply(ui);
                    if let Some(err) = &self.error {
                        style::notice(ui, colors().error, t!("panel.not_saved"), err.clone(), &[]);
                        ui.add_space(8.0);
                    }
                    self.draft(ui);
                });
            });
    }

    /// Lo que Claude lleva escrito.
    fn draft(&mut self, ui: &mut Ui) {
        let height = (ui.available_height() - 200.0).max(160.0);
        if self.editor.is_some() {
            self.edit(ui, height);
            return;
        }
        let mut edit = None;
        let title = match &self.content {
            Content::File { name, .. } if self.draft.goal != Goal::Agent => name.clone(),
            Content::Skill(_) if self.is_ready() => t!("studio.review_first").into_owned(),
            _ => t!("studio.draft").into_owned(),
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if self.is_working {
                let icon = Icon::Working.show(ui);
                style::name(&icon, Role::Status, &t!("studio.working"));
            }
            style::heading(ui, title);
            let path = self.shown_file();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if path.is_some() && style::compact(ui, t!("panel.edit")).clicked() {
                    edit = path;
                }
            });
        });
        ui.add_space(8.0);
        match &self.content {
            Content::Empty | Content::Suggestions(_) => {
                ui.label(t!("studio.no_draft"));
            }
            Content::Problem(err) => {
                style::notice(ui, colors().error, t!("studio.not_ready"), err.clone(), &[]);
            }
            Content::Skill(skill) => {
                let mut file = self.file.min(skill.files.len() - 1);
                if skill.files.len() > 1 {
                    let names = skill.files.iter().map(|file| file.path.display());
                    let names: Vec<_> = names.map(|name| name.to_string()).collect();
                    let names: Vec<_> = names.iter().map(|name| &name[..]).collect();
                    if let Some(chosen) = style::small_choices(ui, &names, Some(file)) {
                        file = chosen;
                    }
                    ui.add_space(8.0);
                }
                let shown = &skill.files[file];
                self.file = file;
                if let Some(text) = &shown.text {
                    let path = Path::new(&skill.name).join(&shown.path);
                    let new = new_lines(&self.before, &path, text);
                    let is_markdown = shown.path.extension().is_some_and(|ext| ext == "md");
                    style::draft_view(ui, text, &new, is_markdown);
                } else {
                    let name = shown.path.display();
                    ui.label(t!("panel.not_text", file = name));
                }
                ui.add_space(8.0);
                about_skill(ui, skill);
            }
            Content::File { name, text } => {
                if self.draft.goal == Goal::Agent {
                    let agent = subagents::parse(name.into(), text);
                    if let Some(problem) = &agent.problem {
                        style::notice(ui, colors().warn, problem.clone(), "", &[]);
                        ui.add_space(8.0);
                    }
                    agents_section::heading(ui, &agent);
                    agents_section::details(ui, &agent, !self.is_working);
                } else {
                    let new = new_lines(&self.before, Path::new(name), text);
                    style::draft_view(ui, text, &new, false);
                    ui.add_space(8.0);
                    ui.label(t!("studio.does_not_run"));
                }
            }
        }
        if let Some(path) = edit {
            match Editor::open(self.draft.dir().join(path)) {
                Ok(editor) => self.editor = Some(editor),
                Err(err) => self.error = Some(err),
            }
        }
    }

    fn edit(&mut self, ui: &mut Ui, height: f32) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let name = editor.file.path().file_name().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();
        ui.label(style::code(&name));
        if let Some(err) = &editor.error {
            style::notice(ui, colors().error, t!("panel.not_saved"), err.clone(), &[]);
        }
        if editor.theirs.is_some() {
            ui.label(t!("studio.claude_changed_it"));
            if editor.choose(ui, height).is_none() {
                return;
            }
        }
        review::code_editor(ui, "editar borrador", &name, &mut editor.text, height);
        ui.add_space(8.0);
        let mut done = false;
        ui.horizontal_wrapped(|ui| {
            if style::primary(ui, true, t!("studio.done_editing")).clicked() {
                done = editor.save();
            }
            if style::secondary(ui, t!("panel.discard")).clicked() {
                done = true;
            }
        });
        if done {
            self.editor = None;
            self.read();
        }
    }

    /// Guarda lo que quedó quieto para revisarlo. Devuelve si se pudo.
    fn keep(&mut self, cx: &mut Cx<'_>) -> bool {
        let Some(saving) = &mut self.saving else {
            return false;
        };
        let saved = match &saving.what {
            What::Skill(skill) => self.draft.save_skill(skill),
            What::File { name, text } => self.draft.save_file(name, text).map(|path| {
                if matches!(self.draft.goal, Goal::Script { .. }) {
                    cx.wrote(&path, text);
                }
            }),
        };
        match saved {
            Ok(()) => {
                *cx.note = Some(Note::saved(t!("panel.applies_later")));
                self.saving = None;
                true
            }
            Err(err) => {
                saving.error = Some(err);
                false
            }
        }
    }

    /// La última revisión de un cambio. Devuelve si quedó guardado.
    pub(super) fn confirm(&mut self, ctx: &Context, cx: &mut Cx<'_>) -> bool {
        let Some(saving) = &mut self.saving else {
            return false;
        };
        let height = (ctx.content_rect().height() - 380.0).max(140.0);
        let (mut save, mut close) = (false, false);
        let modal = style::modal(ctx, "guardar borrador", 760.0, |ui| {
            match &saving.what {
                What::Skill(skill) => {
                    style::title(ui, t!("studio.review", name = skill.name));
                    review::files(ui, &skill.files, &mut saving.file, height);
                    about_skill(ui, skill);
                }
                What::File { name, text } => {
                    style::title(ui, t!("studio.review", name = name));
                    if self.draft.existing.as_ref() == Some(name) {
                        let lines = diff::changes(self.draft.base_text(), text, 3);
                        style::diff_view(ui, "cambios", &lines, height);
                    } else {
                        style::file_view(ui, name, text, height);
                    }
                    if self.draft.goal == Goal::Agent {
                        agents_section::marks(ui, &subagents::marks(text));
                    } else {
                        ui.label(t!("studio.does_not_run"));
                    }
                }
            }
            if let Some(err) = &saving.error {
                style::notice(ui, colors().error, t!("panel.not_saved"), err.clone(), &[]);
            }
            ui.add_space(8.0);
            style::buttons(ui, |ui| {
                save = style::primary(ui, true, t!("panel.save")).clicked();
                close = style::secondary(ui, t!("studio.keep_talking")).clicked();
            });
        });
        if save {
            return self.keep(cx);
        } else if close || modal.should_close() {
            self.saving = None;
        }
        false
    }
}

fn about_skill(ui: &mut Ui, skill: &Review) {
    if let Some(warning) = &skill.warning {
        review::mark(ui, colors().warn, warning, "");
    }
    if skills::check_name(&skill.name).is_err() {
        review::mark(
            ui,
            colors().warn,
            t!("skills.bad_name", name = skill.name),
            "",
        );
    }
    review::marks(ui, &skill.marks);
}
