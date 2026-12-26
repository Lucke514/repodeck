//! Cómo se ve la conversación con su borrador.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, Context, Frame, Key, KeyboardShortcut, Layout, Margin, Modifiers, Ui,
};
use rust_i18n::t;

use super::super::review::{self, Editor};
use super::super::{Cx, Note, Request, agents as agents_section};
use super::READ_EVERY;
use super::talk::{Talk, What, new_lines};
use crate::core::agents;
use crate::core::diff;
use crate::core::skills::{self, File, Review};
use crate::services::draft::{Content, Goal, Grant, Suggestion};
use crate::ui::style;
use crate::ui::theme::colors;

impl Talk {
    /// Los botones de arriba.
    pub(super) fn actions(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        let keys = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        let by_key = self.saving.is_none() && ui.input_mut(|input| input.consume_shortcut(&keys));
        if self.draft.goal == Goal::Suggest {
            let count = self.chosen().len();
            let text = match count {
                0 => t!("studio.nothing_to_apply"),
                1 => t!("studio.apply_one"),
                _ => t!("studio.apply_many", count = count),
            };
            if style::primary(ui, count > 0, text).clicked() || (by_key && count > 0) {
                self.apply(cx);
            }
            if style::secondary(ui, t!("studio.in_session")).clicked() {
                *cx.request = Some(Request::Claude(self.prompt.clone()));
            }
            return;
        }
        let text = match self.draft.goal {
            Goal::Skill => t!("studio.save_skill"),
            Goal::Agent => t!("studio.save_agent"),
            _ => t!("studio.save_script"),
        };
        let ready = matches!(self.content, Content::Skill(_) | Content::File { .. })
            && self.editor.is_none();
        if style::primary(ui, ready, text).clicked() || (by_key && ready) {
            self.read();
            self.review();
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, is_covered: bool) {
        self.terminal.poll();
        if self.read_at.elapsed() >= READ_EVERY {
            self.read();
        }
        ui.ctx().request_repaint_after(READ_EVERY);
        let width = ui.available_width();
        egui::Panel::left("conversación con Claude")
            .resizable(true)
            .default_size(width * 0.55)
            .size_range(320.0..=(width - 300.0).max(320.0))
            .frame(Frame::new().inner_margin(Margin {
                right: 12,
                ..Margin::ZERO
            }))
            .show(ui, |ui| {
                if !self.terminal.is_running() {
                    let retry = t!("studio.retry");
                    let detail = t!("studio.closed_detail");
                    if style::notice(ui, colors().warn, t!("studio.closed"), detail, &[&retry])
                        .is_some()
                    {
                        self.retry(ui.ctx(), cx);
                    }
                    ui.add_space(8.0);
                }
                let is_free = !is_covered && self.saving.is_none();
                self.terminal
                    .show(ui, egui::Id::unique("terminal del borrador"), is_free);
            });
        let beside = Margin {
            left: 14,
            ..Margin::ZERO
        };
        Frame::new().inner_margin(beside).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("borrador")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(2.0);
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
        ui.horizontal(|ui| {
            style::heading(ui, t!("studio.draft"));
            if self.is_working {
                ui.spinner();
                ui.label(t!("studio.working"));
            }
            let path = self.shown_file();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if path.is_some() && style::secondary(ui, t!("panel.edit")).clicked() {
                    edit = path;
                }
            });
        });
        ui.add_space(4.0);
        match &self.content {
            Content::Empty => {
                ui.label(match self.draft.goal {
                    Goal::Suggest => t!("studio.no_suggestions"),
                    _ => t!("studio.no_draft"),
                });
            }
            Content::Problem(err) => {
                style::notice(ui, colors().error, t!("studio.not_ready"), err.clone(), &[]);
            }
            Content::Skill(skill) => {
                ui.label(style::code(&skill.name));
                let changed = |file: &File| {
                    let path = Path::new(&skill.name).join(&file.path);
                    let text = file.text.as_deref()?;
                    Some(new_lines(&self.before, &path, text))
                };
                let mut file = self.file.min(skill.files.len() - 1);
                review::files_with(ui, &skill.files, &mut file, height, &changed);
                self.file = file;
                about_skill(ui, skill);
            }
            Content::File { name, text } => {
                ui.label(style::code(name));
                if self.draft.goal == Goal::Agent {
                    let agent = agents::parse(name.into(), text);
                    if let Some(problem) = &agent.problem {
                        style::notice(ui, colors().warn, problem.clone(), "", &[]);
                    }
                    agents_section::details(ui, &agent);
                } else {
                    let new = new_lines(&self.before, Path::new(name), text);
                    style::marked_file(ui, name, text, &new, height);
                    ui.label(t!("studio.does_not_run"));
                }
            }
            Content::Suggestions(found) => {
                ui.label(t!("studio.nothing_yet"));
                ui.add_space(8.0);
                for suggestion in found {
                    let card = Card {
                        left_out: &mut self.left_out,
                        granted: &mut self.granted,
                    };
                    card.show(ui, suggestion);
                    ui.add_space(12.0);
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

    /// La última revisión. Devuelve si quedó guardado.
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
                        agents_section::marks(ui, &agents::marks(text));
                    } else {
                        ui.label(t!("studio.does_not_run"));
                    }
                }
            }
            if let Some(err) = &saving.error {
                style::notice(ui, colors().error, t!("panel.not_saved"), err.clone(), &[]);
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                save = style::primary(ui, true, t!("panel.save")).clicked();
                close = style::secondary(ui, t!("studio.keep_talking")).clicked();
            });
        });
        if save {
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
                    return true;
                }
                Err(err) => saving.error = Some(err),
            }
        } else if close || modal.should_close() {
            self.saving = None;
        }
        false
    }
}

/// Una sugerencia para un archivo, con sus cambios y si se incluye.
struct Card<'a> {
    left_out: &'a mut BTreeSet<PathBuf>,
    granted: &'a mut BTreeSet<PathBuf>,
}

impl Card<'_> {
    fn show(self, ui: &mut Ui, suggestion: &Suggestion) {
        let path = suggestion.path.display().to_string();
        let set = |set: &mut BTreeSet<PathBuf>, on: bool| {
            if on {
                set.insert(suggestion.path.clone());
            } else {
                set.remove(&suggestion.path);
            }
        };
        ui.push_id(&path, |ui| {
            ui.label(style::code(&path));
            let lines = diff::changes(&suggestion.before, &suggestion.after, 2);
            style::diff_view(ui, &path, &lines, 320.0);
            if let Some(problem) = &suggestion.problem {
                let title = t!("studio.cannot_apply");
                style::notice(ui, colors().error, title, problem.clone(), &[]);
            } else if suggestion.grants.is_empty() {
                let mut on = !self.left_out.contains(&suggestion.path);
                if ui
                    .checkbox(&mut on, t!("studio.include", file = path))
                    .changed()
                {
                    set(self.left_out, !on);
                }
            } else {
                for grant in &suggestion.grants {
                    let text = match grant {
                        Grant::Allow => t!("studio.grants_allow"),
                        Grant::Hooks => t!("studio.grants_hooks"),
                        Grant::Mcp => t!("studio.grants_mcp"),
                        Grant::Environment => t!("studio.grants_env"),
                    };
                    review::mark(ui, colors().warn, text, "");
                }
                let mut on = self.granted.contains(&suggestion.path);
                let text = t!("studio.include_anyway", file = path);
                if ui.checkbox(&mut on, text).changed() {
                    set(self.granted, on);
                }
            }
        });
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
