//! El interruptor de SDD y la skill que lo dirige.

use std::path::{Path, PathBuf};

use eframe::egui::{Context, Label, Ui};
use rust_i18n::t;

use super::{Cx, Section};
use crate::core::claude_settings;
use crate::core::sdd::{self, DEFAULT, Sdd, State};
use crate::core::skills::{self, File, Skill};
use crate::ui::style;
use crate::ui::theme::colors;

#[derive(Default)]
pub struct SddSection {
    now: Sdd,
    /// Las skills que pueden dirigirlo.
    skills: Vec<Skill>,
    /// Qué archivos trae la versión nueva de `spec-driven`.
    update: Vec<PathBuf>,
    /// La elección que todavía no se aplica.
    chosen: Option<Choice>,
    dialog: Option<Dialog>,
}

/// La skill elegida, vacía si todavía falta decir cuál, y sus carpetas.
#[derive(Default)]
struct Choice {
    skill: String,
    folders: [String; 3],
}

impl Choice {
    fn is_ours(&self) -> bool {
        self.skill == DEFAULT
    }

    /// Las carpetas escritas, con su estado.
    fn filled(&self) -> Vec<(State, PathBuf)> {
        let folders = State::ALL.into_iter().zip(&self.folders);
        folders
            .filter(|(_, folder)| !folder.trim().is_empty())
            .map(|(state, folder)| (state, PathBuf::from(folder.trim())))
            .collect()
    }
}

enum Dialog {
    /// Lo que se va a crear al activarlo.
    TurnOn(Vec<PathBuf>),
    Update {
        files: Vec<File>,
        selected: usize,
    },
}

impl SddSection {
    pub fn refresh(&mut self, root: &Path) {
        self.now = sdd::read(root);
        self.skills = skills::list(root, claude_settings::personal_dir().as_deref());
        self.update = sdd::update(root);
    }

    pub fn has_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        if let Some(problem) = &self.now.problem {
            let title = t!("panel.bad_settings", file = ".claude/sdd.json");
            style::notice(ui, colors().error, title, problem.clone(), &[]);
            return;
        }
        self.switch(ui, cx);
        ui.add_space(12.0);
        self.notices(ui, cx);
        if self.now.on {
            self.which_skill(ui, cx);
        } else {
            ui.label(t!("sdd.stay"));
        }
        ui.add_space(12.0);
        self.footer(ui, cx);
    }

    fn switch(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        let was_on = self.now.on;
        let state = if was_on { t!("sdd.on") } else { t!("sdd.off") };
        let mut on = was_on;
        style::card(ui, |ui| {
            // El estado ocupa siempre lo mismo, para que el interruptor no se mueva.
            let room = 44.0 + 8.0 + 72.0;
            let title = |ui: &mut Ui| {
                style::heading(ui, t!("sdd.title"));
            };
            style::entry(ui, room, title, |ui| {
                style::switch(ui, &mut on, &t!("sdd.use"));
                ui.label(style::strong(state));
            });
        });
        if on == was_on {
            return;
        }
        self.chosen = None;
        if !on {
            cx.saved(sdd::turn_off(cx.root).map(|()| None));
            self.refresh(cx.root);
            return;
        }
        let missing = sdd::to_create(cx.root, &self.now.skill);
        if missing.is_empty() {
            self.turn_on(cx);
        } else {
            self.dialog = Some(Dialog::TurnOn(missing));
        }
    }

    fn turn_on(&mut self, cx: &mut Cx<'_>) {
        // Con otra skill, conserva las carpetas que ya se eligieron.
        let folders = (self.now.skill != DEFAULT).then_some(&self.now.folders[..]);
        cx.saved(sdd::turn_on(cx.root, &self.now.skill, folders).map(|()| None));
        self.refresh(cx.root);
    }

    fn notices(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        if self.now.missing {
            let again = t!("sdd.put_back");
            let is_ours = self.now.skill == DEFAULT;
            let buttons = [&again[..]];
            let buttons = if is_ours { &buttons[..] } else { &[] };
            let title = t!("sdd.missing", name = self.now.skill);
            let detail = t!("sdd.missing_detail");
            if style::notice(ui, colors().error, title, detail, buttons).is_some() {
                cx.saved(sdd::install_bundled(cx.root).map(|()| None));
                self.refresh(cx.root);
            }
            ui.add_space(8.0);
        }
        let current = self
            .skills
            .iter()
            .find(|skill| skill.name == self.now.skill);
        if let Some(skill) = current.filter(|skill| skill.shadowed && self.now.on) {
            let version = |dir: &Path| {
                skills::metadata(dir, "version").unwrap_or_else(|| t!("sdd.no_version").into())
            };
            let mine = claude_settings::personal_dir()
                .map(|dir| version(&dir.join("skills").join(&skill.name)))
                .unwrap_or_default();
            let detail = t!("sdd.versions", mine = mine, theirs = version(&skill.path));
            let title = t!("sdd.mine_wins", name = skill.name);
            style::notice(ui, colors().warn, title, detail, &[]);
            ui.add_space(8.0);
        }
        if !self.update.is_empty() {
            let look = t!("panel.see_changes");
            let title = t!("sdd.newer", version = sdd::bundled_version());
            let detail = t!("sdd.newer_detail");
            if style::notice(ui, colors().warn, title, detail, &[&look]).is_some() {
                let files = sdd::bundled()
                    .into_iter()
                    .filter(|file| self.update.contains(&file.path))
                    .collect();
                self.dialog = Some(Dialog::Update { files, selected: 0 });
            }
            ui.add_space(8.0);
        }
    }

    fn which_skill(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        style::heading(ui, t!("sdd.which_skill"));
        ui.add_space(4.0);
        if self.now.skill != DEFAULT && self.chosen.is_none() {
            let skill = self.now.skill.clone();
            self.choose(cx.root, &skill);
        }
        let is_ours = self.chosen.as_ref().is_none_or(Choice::is_ours);
        ui.columns(if ui.available_width() > 500.0 { 2 } else { 1 }, |uis| {
            let last = uis.len() - 1;
            let detail = t!("sdd.ours_detail");
            if style::option(&mut uis[0], is_ours, DEFAULT, &detail).clicked() {
                self.choose(cx.root, DEFAULT);
            }
            let (other, detail) = (t!("sdd.other"), t!("sdd.other_detail"));
            if style::option(&mut uis[last], !is_ours, &other, &detail).clicked() && is_ours {
                self.chosen = Some(Choice::default());
            }
        });
        if self.chosen.as_ref().is_some_and(|choice| !choice.is_ours()) {
            ui.add_space(4.0);
            style::card(ui, |ui| self.another(ui, cx));
        }
    }

    /// Cuál es la otra skill, y dónde deja sus specs.
    fn another(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        let others = self.skills.iter().map(|skill| skill.name.clone());
        let others: Vec<_> = others.filter(|name| name != DEFAULT).collect();
        let names: Vec<_> = others.iter().map(String::as_str).collect();
        let shown = match &self.chosen {
            Some(choice) if !choice.skill.is_empty() => choice.skill.clone(),
            _ => t!("sdd.choose_one").into_owned(),
        };
        ui.label(style::strong(t!("sdd.which_skill")));
        let load = t!("sdd.load_another");
        let room = style::width_of(ui, &[&load]);
        let mut picked = None;
        let list = |ui: &mut Ui| {
            picked = style::select(ui, "skill de sdd", &t!("sdd.which_skill"), &shown, &names);
        };
        style::entry(ui, room, list, |ui| {
            if style::secondary(ui, &*load).clicked() {
                *cx.go_to = Some(Section::Skills);
            }
        });
        if let Some(index) = picked {
            self.choose(cx.root, names[index]);
        }
        let Some(choice) = &mut self.chosen else {
            return;
        };
        // Al elegirla se proponen las carpetas que ella declara.
        if choice.skill.is_empty() {
            return;
        }
        ui.add_space(4.0);
        ui.label(style::strong(t!("sdd.where_specs")));
        let columns = if ui.available_width() > 620.0 { 3 } else { 1 };
        ui.columns(columns, |uis| {
            for (index, ((state, id), folder)) in State::ALL
                .into_iter()
                .zip(["carpeta backlog", "carpeta en proceso", "carpeta archivo"])
                .zip(&mut choice.folders)
                .enumerate()
            {
                let ui = &mut uis[index % columns];
                let label = state_name(state);
                style::labeled_field(ui, id, label, folder, &t!("sdd.no_folder"));
                let path = Path::new(folder.trim());
                if !folder.trim().is_empty() && !sdd::is_inside(cx.root, path) {
                    ui.colored_label(colors().error, t!("sdd.outside"));
                }
            }
        });
    }

    /// Para quién vale, y guardar o descartar la skill elegida.
    fn footer(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        let folders = self.chosen.as_ref().map(Choice::filled).unwrap_or_default();
        let is_dirty = self.chosen.as_ref().is_some_and(|choice| {
            choice.skill != self.now.skill || (!choice.is_ours() && folders != self.now.folders)
        });
        let (discard, save) = (t!("panel.discard"), t!("panel.save"));
        let room = style::width_of(ui, &[&discard, &save]);
        let content = |ui: &mut Ui| {
            ui.add(Label::new(t!("sdd.for_all")).wrap());
        };
        let is_valid = self.chosen.as_ref().is_some_and(|choice| {
            let mut paths = folders.iter().map(|(_, path)| path);
            choice.is_ours()
                || (!choice.skill.is_empty() && paths.all(|path| sdd::is_inside(cx.root, path)))
        });
        let (cancel, save) = style::entry(ui, room, content, |ui| {
            let cancel = ui.add_enabled_ui(is_dirty, |ui| style::secondary(ui, &*discard));
            let save = style::primary(ui, is_dirty && is_valid, &*save).clicked();
            (cancel.inner.clicked(), save)
        });
        if cancel {
            self.chosen = None;
        } else if save && let Some(choice) = &self.chosen {
            let folders = (!choice.is_ours()).then_some(&folders[..]);
            let done = sdd::turn_on(cx.root, &choice.skill, folders);
            if done.is_ok() {
                self.chosen = None;
            }
            cx.saved(done.map(|()| None));
            self.refresh(cx.root);
        }
    }

    /// Propone las carpetas que la skill declara, o las que ya se habían elegido.
    fn choose(&mut self, root: &Path, skill: &str) {
        let known = if skill == self.now.skill {
            self.now.folders.clone()
        } else {
            sdd::declared_folders(&root.join(skills::FOLDER).join(skill))
        };
        let folders = State::ALL.map(|state| {
            let folder = known.iter().find(|(other, _)| *other == state);
            folder.map_or(String::new(), |(_, path)| path.display().to_string())
        });
        self.chosen = Some(Choice {
            skill: skill.to_owned(),
            folders,
        });
    }

    pub fn dialogs(&mut self, ctx: &Context, cx: &mut Cx<'_>) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        let (mut close, mut go) = (false, false);
        self.dialog = match dialog {
            Dialog::TurnOn(paths) => {
                let modal = style::modal(ctx, "activar sdd", 520.0, |ui| {
                    style::title(ui, t!("sdd.turn_on_title"));
                    ui.label(t!("sdd.turn_on_detail"));
                    for path in &paths {
                        ui.add_space(4.0);
                        ui.label(style::code(path.display().to_string()));
                        style::rule(ui);
                    }
                    ui.add_space(8.0);
                    style::buttons(ui, |ui| {
                        go = style::primary(ui, true, t!("sdd.turn_on")).clicked();
                        close = style::secondary(ui, t!("confirm.cancel")).clicked();
                    });
                });
                if go {
                    self.turn_on(cx);
                }
                (!go && !close && !modal.should_close()).then_some(Dialog::TurnOn(paths))
            }
            Dialog::Update {
                files,
                mut selected,
            } => {
                let height = (ctx.content_rect().height() - 320.0).max(120.0);
                let modal = style::modal(ctx, "actualizar sdd", 860.0, |ui| {
                    style::title(ui, t!("sdd.update_title"));
                    ui.label(t!("sdd.update_detail"));
                    let names: Vec<_> = self.update.iter().map(|p| p.display()).collect();
                    let names: Vec<_> = names.iter().map(ToString::to_string).collect();
                    let names: Vec<_> = names.iter().map(String::as_str).collect();
                    if let Some(index) = style::choices(ui, &names, Some(selected)) {
                        selected = index;
                    }
                    if let Some(path) = self.update.get(selected) {
                        let folder = cx.root.join(skills::FOLDER).join(DEFAULT);
                        let old = std::fs::read_to_string(folder.join(path)).unwrap_or_default();
                        let new = files.iter().find(|file| file.path == *path);
                        let new = new
                            .and_then(|file| file.text.as_deref())
                            .unwrap_or_default();
                        let lines = crate::core::diff::changes(&old, new, 2);
                        style::diff_view(ui, "versión nueva", &lines, height);
                    }
                    style::buttons(ui, |ui| {
                        go = style::primary(ui, true, t!("sdd.update")).clicked();
                        close = style::secondary(ui, t!("confirm.cancel")).clicked();
                    });
                });
                if go {
                    cx.saved(sdd::install_bundled(cx.root).map(|()| None));
                    self.refresh(cx.root);
                }
                (!go && !close && !modal.should_close())
                    .then_some(Dialog::Update { files, selected })
            }
        };
    }
}

pub fn state_name(state: State) -> String {
    match state {
        State::Backlog => t!("sdd.backlog"),
        State::InProgress => t!("sdd.in_progress"),
        State::Archive => t!("sdd.archive"),
    }
    .into_owned()
}
