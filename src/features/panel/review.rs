//! Lo que comparten las ventanas que muestran un archivo ajeno antes de guardarlo o correrlo.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use eframe::egui::{self, Color32, Ui};
use rust_i18n::t;

use crate::core::config_file::{ConfigFile, SaveError};
use crate::core::skills::{File, Marks, Review};
use crate::ui::style;
use crate::ui::theme::colors;

/// Los archivos de una skill, uno a la vez.
pub fn files(ui: &mut Ui, files: &[File], selected: &mut usize, height: f32) {
    files_with(ui, files, selected, height, &|_| None);
}

/// Lo mismo, con las líneas que se marcan en cada archivo.
pub fn files_with(
    ui: &mut Ui,
    files: &[File],
    selected: &mut usize,
    height: f32,
    marked: &dyn Fn(&File) -> Option<BTreeSet<usize>>,
) {
    let names: Vec<_> = files
        .iter()
        .map(|file| file.path.display().to_string())
        .collect();
    if names.len() > 1 {
        egui::ScrollArea::vertical()
            .id_salt("archivos")
            .max_height(80.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (index, name) in names.iter().enumerate() {
                        if style::tab(ui, index == *selected, name.clone()).clicked() {
                            *selected = index;
                        }
                    }
                });
            });
    }
    let Some(file) = files.get(*selected) else {
        return;
    };
    let name = &names[*selected];
    match &file.text {
        Some(text) => {
            let marked = marked(file).unwrap_or_default();
            style::marked_file(ui, name, text, &marked, height);
        }
        None => {
            ui.label(t!("panel.not_text", file = name));
        }
    }
}

/// Una skill: qué puede ejecutar y, al lado, sus archivos. Si no caben, uno bajo el otro.
pub fn beside(ui: &mut Ui, review: &Review, selected: &mut usize, height: f32) {
    const MARKS: f32 = 0.43;
    const GAP: f32 = 24.0;
    let width = ui.available_width();
    if width < 640.0 || review.marks.is_harmless() {
        marks(ui, &review.marks);
        files(ui, &review.files, selected, height);
        return;
    }
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for (width, is_first) in [(width * MARKS, true), (width * (1.0 - MARKS) - GAP, false)] {
            ui.allocate_ui(egui::vec2(width, height + 80.0), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if is_first {
                        marks(ui, &review.marks);
                    } else {
                        files(ui, &review.files, selected, height);
                    }
                });
            });
        }
    });
}

/// Qué puede ejecutar una skill.
pub fn marks(ui: &mut Ui, marks: &Marks) {
    if marks.is_harmless() {
        mark(ui, colors().ok, t!("panel.runs_nothing"), "");
        return;
    }
    ui.label(style::strong(t!("panel.can_run")));
    for (found, text) in [
        (&marks.tools, t!("panel.uses_without_asking")),
        (&marks.commands, t!("panel.runs_when_used")),
        (&marks.scripts, t!("panel.brings_scripts")),
    ] {
        if !found.is_empty() {
            row(ui, colors().warn, text, &found.join(", "));
        }
    }
    if marks.hooks {
        row(ui, colors().warn, t!("panel.brings_hooks"), "");
    }
    if marks.plugin {
        row(ui, colors().warn, t!("panel.brings_plugin"), "");
    }
    if !marks.hooks && !marks.plugin {
        row(ui, colors().ok, t!("panel.no_hooks_or_plugin"), "");
    }
}

/// Una marca con su detalle debajo, separada de la siguiente.
fn row(ui: &mut Ui, color: Color32, text: impl Into<String>, detail: &str) {
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        if color == colors().ok {
            style::check_icon(ui);
        } else {
            let size = egui::vec2(16.0, 18.0);
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 4.0, color);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(style::strong(text.into()));
            if !detail.is_empty() {
                let detail = egui::RichText::new(detail).monospace().size(13.0);
                ui.add(egui::Label::new(detail).wrap());
            }
        });
    });
    ui.add_space(4.0);
    style::rule(ui);
}

/// Una línea con su marca. El signo dice lo mismo que el color.
pub fn mark(ui: &mut Ui, color: Color32, text: impl Into<String>, detail: &str) {
    ui.horizontal_wrapped(|ui| {
        if color == colors().ok {
            style::check_icon(ui);
        } else {
            style::warning_icon(ui);
        }
        ui.label(text.into());
        if !detail.is_empty() {
            ui.label(style::code(detail));
        }
    });
}

/// Una carpeta de paso, que desaparece cuando ya no se usa.
#[derive(Debug)]
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("repodeck-{}-{number}", std::process::id());
        Self(std::env::temp_dir().join(name))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Un archivo que se está editando completo.
#[derive(Debug)]
pub struct Editor {
    pub file: ConfigFile,
    pub text: String,
    /// Lo que quedó en disco, cuando cambió mientras se editaba.
    pub theirs: Option<String>,
    pub error: Option<String>,
}

impl Editor {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let file = ConfigFile::read(path)?;
        Ok(Self {
            text: file.text().to_owned(),
            file,
            theirs: None,
            error: None,
        })
    }

    /// Devuelve si quedó guardado.
    pub fn save(&mut self) -> bool {
        self.error = None;
        match self.file.save(&self.text) {
            Ok(()) => true,
            Err(SaveError::Failed(err)) => {
                self.error = Some(err);
                false
            }
            Err(SaveError::Changed) => {
                self.error = self.file.reload().err();
                self.theirs = Some(self.file.text().to_owned());
                false
            }
        }
    }

    /// Las dos versiones, para elegir una. Devuelve si la persona dejó la suya.
    pub fn choose(&mut self, ui: &mut Ui, height: f32) -> Option<bool> {
        let theirs = self.theirs.as_ref()?;
        ui.label(t!("panel.choose_whole_version"));
        let mut mine_wins = None;
        for (id, title, keep, text, is_mine) in [
            (
                "mía",
                t!("panel.my_version"),
                t!("panel.keep_mine"),
                &self.text,
                true,
            ),
            (
                "archivo",
                t!("panel.file_version"),
                t!("panel.keep_file"),
                theirs,
                false,
            ),
        ] {
            ui.label(style::strong(title));
            style::file_view(ui, id, text, height / 2.0);
            if style::secondary(ui, keep).clicked() {
                mine_wins = Some(is_mine);
            }
        }
        if mine_wins == Some(false) {
            self.text.clone_from(theirs);
        }
        if mine_wins.is_some() {
            self.theirs = None;
        }
        mine_wins
    }
}

/// Un editor de texto de ancho fijo para un archivo corto.
pub fn code_editor(ui: &mut Ui, id: &'static str, label: &str, text: &mut String, height: f32) {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(height)
        .show(ui, |ui| {
            let editor = egui::TextEdit::multiline(text)
                .id(egui::Id::unique(id))
                .code_editor()
                .lock_focus(false)
                .text_color(colors().strong)
                .margin(egui::Margin::same(10))
                .desired_width(f32::INFINITY)
                .min_size(egui::vec2(0.0, height));
            let current = editor_info(ui, editor, label);
            drop(current);
        });
}

fn editor_info(ui: &mut Ui, editor: egui::TextEdit<'_>, label: &str) -> egui::Response {
    let response = ui.add(editor);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(label);
    });
    response
}
