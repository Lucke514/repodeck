//! El `CLAUDE.md` del workspace, para editarlo.

use std::path::Path;
use std::sync::Arc;

use eframe::egui::{self, Margin, TextBuffer, TextEdit, Ui};
use rust_i18n::t;

use crate::core::config_file::{ConfigFile, SaveError};
use crate::core::diff::{self, Piece};
use crate::core::settings_files as files;
use crate::ui::style;
use crate::ui::theme::colors;

/// Donde Claude Code busca las instrucciones de una carpeta.
const PLACES: [&str; 2] = ["CLAUDE.md", ".claude/CLAUDE.md"];

#[derive(Debug)]
struct Doc {
    name: &'static str,
    file: ConfigFile,
    text: String,
    /// La unión con lo que cambió en disco, cuando hay que elegir.
    conflict: Option<Vec<Piece>>,
}

#[derive(Debug, Default)]
pub struct Instructions {
    docs: Vec<Doc>,
    current: usize,
    /// No se pudo leer.
    problem: Option<String>,
}

impl Instructions {
    /// Lee lo que hay. Lo que la persona está editando no cambia.
    pub fn refresh(&mut self, root: &Path) {
        self.problem = None;
        let found = PLACES.iter().filter(|name| files::exists(&root.join(name)));
        let mut names: Vec<_> = found.copied().collect();
        for doc in &self.docs {
            if doc.is_dirty() && !names.contains(&doc.name) {
                names.push(doc.name);
            }
        }
        if names.is_empty() {
            names.push(PLACES[0]);
        }
        names.sort_by_key(|name| PLACES.iter().position(|place| place == name));
        self.docs.retain(|doc| names.contains(&doc.name));
        for (index, name) in names.into_iter().enumerate() {
            let is_open = self.docs.get(index).is_some_and(|doc| doc.name == name);
            if is_open {
                let doc = &mut self.docs[index];
                if doc.is_dirty() {
                    continue;
                }
                match doc.file.reload() {
                    Ok(true) => doc.text = doc.file.text().to_owned(),
                    Ok(false) => {}
                    Err(err) => self.problem = Some(err),
                }
                continue;
            }
            match ConfigFile::read(root.join(name)) {
                Ok(file) => self.docs.insert(
                    index.min(self.docs.len()),
                    Doc {
                        name,
                        text: file.text().to_owned(),
                        file,
                        conflict: None,
                    },
                ),
                Err(err) => self.problem = Some(err),
            }
        }
        self.current = self.current.min(self.docs.len().saturating_sub(1));
    }

    pub fn is_dirty(&self) -> bool {
        self.docs.iter().any(Doc::is_dirty)
    }

    pub fn discard(&mut self) {
        for doc in &mut self.docs {
            doc.text = doc.file.text().to_owned();
            doc.conflict = None;
        }
    }

    /// `false` si quedó algo por elegir.
    pub fn save(&mut self) -> Result<bool, String> {
        let mut done = true;
        for index in 0..self.docs.len() {
            if self.docs[index].is_dirty() && !self.docs[index].save()? {
                self.current = index;
                done = false;
            }
        }
        Ok(done)
    }

    pub fn show(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            style::heading(ui, t!("panel.workspace_instructions"));
            if self.docs.len() > 1 {
                let names: Vec<_> = self.docs.iter().map(|doc| doc.name).collect();
                if let Some(index) = style::choices(ui, &names, Some(self.current)) {
                    self.current = index;
                }
            }
        });
        if let Some(problem) = &self.problem {
            let title = t!("panel.cannot_read_file");
            style::notice(ui, colors().error, title, problem.clone(), &[]);
        }
        let Some(doc) = self.docs.get_mut(self.current) else {
            return;
        };
        if doc.conflict.is_some() {
            doc.choose(ui);
            return;
        }
        let height = (ui.available_height() - 34.0).max(160.0);
        let frame = egui::Frame::new()
            .fill(colors().card)
            .stroke(egui::Stroke::new(1.0, colors().control_line))
            .corner_radius(6)
            .inner_margin(1);
        frame.show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("instrucciones")
                // La barra va en el margen del editor.
                .content_margin(0.0)
                .max_height(height)
                .show(ui, |ui| {
                    let mut layouter = |ui: &Ui, text: &dyn TextBuffer, width: f32| {
                        let mut job = style::markdown(text.as_str());
                        job.wrap.max_width = width;
                        ui.fonts_mut(|fonts| fonts.layout_job(job))
                    }
                        as Arc<egui::Galley>;
                    let editor = TextEdit::multiline(&mut doc.text)
                        .id(egui::Id::unique("instrucciones"))
                        .code_editor()
                        .lock_focus(false)
                        .background_color(colors().card)
                        .margin(Margin::same(13))
                        .desired_width(f32::INFINITY)
                        .min_size(egui::vec2(0.0, height))
                        .layouter(&mut layouter);
                    let response = ui.add(editor);
                    response.widget_info(|| {
                        let mut info = egui::WidgetInfo::labeled(
                            egui::accesskit::Role::MultilineTextInput,
                            true,
                            doc.name,
                        );
                        info.current_text_value = Some(doc.text.clone());
                        info
                    });
                })
        });
    }
}

impl Doc {
    fn is_dirty(&self) -> bool {
        self.text != self.file.text() || self.conflict.is_some()
    }

    fn save(&mut self) -> Result<bool, String> {
        if self.conflict.is_some() {
            return Ok(false);
        }
        match self.file.save(&self.text) {
            Ok(()) => return Ok(true),
            Err(SaveError::Failed(err)) => return Err(err),
            Err(SaveError::Changed) => {}
        }
        let base = self.file.text().to_owned();
        self.file.reload()?;
        self.conflict = Some(diff::merge(&base, &self.text, self.file.text()));
        self.finish()
    }

    /// Si ya no queda nada por elegir, guarda la unión.
    fn finish(&mut self) -> Result<bool, String> {
        let Some(pieces) = &self.conflict else {
            return Ok(true);
        };
        let mut text = String::new();
        for piece in pieces {
            match piece {
                Piece::Merged(part) => text.push_str(part),
                Piece::Conflict { .. } => return Ok(false),
            }
        }
        self.text = text;
        self.conflict = None;
        self.save()
    }

    fn choose(&mut self, ui: &mut Ui) {
        style::heading(ui, t!("panel.changed_while_editing", file = self.name));
        ui.label(t!("panel.choose_version"));
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .id_salt("versiones")
            .show(ui, |ui| {
                for (index, piece) in self.conflict.iter().flatten().enumerate() {
                    let Piece::Conflict { mine, theirs } = piece else {
                        continue;
                    };
                    ui.push_id(index, |ui| {
                        for (id, title, keep, text) in [
                            ("mía", t!("panel.my_version"), t!("panel.keep_mine"), mine),
                            (
                                "archivo",
                                t!("panel.file_version"),
                                t!("panel.keep_file"),
                                theirs,
                            ),
                        ] {
                            ui.label(style::strong(title));
                            style::file_view(ui, id, text, 160.0);
                            if style::secondary(ui, keep).clicked() {
                                chosen = Some((index, text.clone()));
                            }
                            ui.add_space(8.0);
                        }
                        ui.separator();
                    });
                }
            });
        if let (Some((index, text)), Some(pieces)) = (chosen, &mut self.conflict) {
            pieces[index] = Piece::Merged(text);
        }
    }

    /// Todo lo que había que elegir ya se eligió.
    fn is_settled(&self) -> bool {
        self.conflict
            .iter()
            .flatten()
            .all(|piece| matches!(piece, Piece::Merged(_)))
    }
}

impl Instructions {
    /// Guarda lo que quedó resuelto al elegir una versión.
    pub fn settle(&mut self) -> Result<bool, String> {
        let mut saved = false;
        for doc in &mut self.docs {
            if doc.conflict.is_some() && doc.is_settled() {
                saved |= doc.finish()?;
            }
        }
        Ok(saved)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn opened(text: &str) -> (tempfile::TempDir, Instructions) {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("CLAUDE.md"), text).unwrap();
        let mut instructions = Instructions::default();
        instructions.refresh(dir.path());
        (dir, instructions)
    }

    #[test]
    fn a_change_elsewhere_in_the_file_is_joined() {
        let (dir, mut instructions) = opened("1\n2\n3\n");
        let path = dir.path().join("CLAUDE.md");
        instructions.docs[0].text = "mía\n2\n3\n".into();
        fs::write(&path, "1\n2\n3\nsuya\n").unwrap();
        instructions.refresh(dir.path());
        assert_eq!(instructions.save(), Ok(true));
        assert_eq!(fs::read_to_string(&path).unwrap(), "mía\n2\n3\nsuya\n");
        assert!(!instructions.is_dirty());

        fs::write(&path, "otra cosa").unwrap();
        instructions.refresh(dir.path());
        assert_eq!(instructions.docs[0].text, "otra cosa");
    }

    #[test]
    fn the_same_line_waits_for_a_choice() {
        let (dir, mut instructions) = opened("1\n2\n");
        let path = dir.path().join("CLAUDE.md");
        instructions.docs[0].text = "1\nmía\n".into();
        fs::write(&path, "1\nsuya\n").unwrap();
        assert_eq!(instructions.save(), Ok(false));
        assert_eq!(fs::read_to_string(&path).unwrap(), "1\nsuya\n");
        assert!(instructions.is_dirty());
        assert_eq!(instructions.settle(), Ok(false));

        let pieces = instructions.docs[0].conflict.as_mut().unwrap();
        pieces[1] = Piece::Merged("mía\n".into());
        assert_eq!(instructions.settle(), Ok(true));
        assert_eq!(fs::read_to_string(&path).unwrap(), "1\nmía\n");
    }

    #[test]
    fn both_places_are_shown_and_a_missing_file_is_created() {
        let dir = tempfile::tempdir().unwrap();
        let mut instructions = Instructions::default();
        instructions.refresh(dir.path());
        instructions.docs[0].text = "hola".into();
        assert_eq!(instructions.save(), Ok(true));
        crate::core::config_file::write(&dir.path().join(PLACES[1]), "dentro").unwrap();
        instructions.refresh(dir.path());
        let texts: Vec<_> = instructions.docs.iter().map(|doc| &doc.text[..]).collect();
        assert_eq!(texts, ["hola", "dentro"]);
    }
}
