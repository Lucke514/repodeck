//! El interruptor de SDD y la skill que lo dirige.

use std::path::{Path, PathBuf};

use eframe::egui::{Context, Ui};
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

struct Choice {
    skill: String,
    folders: [String; 3],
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
        style::heading(ui, t!("sdd.title"));
        ui.label(t!("sdd.detail"));
        ui.add_space(8.0);
        if let Some(problem) = &self.now.problem {
            let title = t!("panel.bad_settings", file = ".claude/sdd.json");
            style::notice(ui, colors().error, title, problem.clone(), &[]);
            return;
        }
        self.switch(ui, cx);
        ui.add_space(12.0);
        self.notices(ui, cx);
        self.which_skill(ui, cx);
    }

    fn switch(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        ui.horizontal(|ui| {
            let mut on = self.now.on;
            let state = if on { t!("sdd.on") } else { t!("sdd.off") };
            if !style::switch(ui, &mut on, &t!("sdd.title")).clicked() {
                ui.label(style::strong(state));
                return;
            }
            ui.label(style::strong(state));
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
        });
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
        let others: Vec<_> = self
            .skills
            .iter()
            .filter(|skill| skill.name != DEFAULT)
            .map(|skill| skill.name.clone())
            .collect();
        style::heading(ui, t!("sdd.which_skill"));
        ui.add_space(4.0);
        let mut names = vec![DEFAULT];
        names.extend(others.iter().map(String::as_str));
        let shown = self
            .chosen
            .as_ref()
            .map_or(&self.now.skill, |choice| &choice.skill);
        let shown = shown.clone();
        let label = t!("sdd.which_skill");
        if let Some(index) = style::select(ui, "skill de sdd", &label, &shown, &names) {
            self.choose(cx.root, names[index]);
        }
        if others.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(t!("sdd.no_others"));
                if style::secondary(ui, t!("sdd.load_another")).clicked() {
                    *cx.go_to = Some(Section::Skills);
                }
            });
        }
        if shown == DEFAULT && self.chosen.is_none() {
            return;
        }
        if self.chosen.is_none() {
            self.choose(cx.root, &shown);
        }
        let Some(choice) = &mut self.chosen else {
            return;
        };
        if choice.skill != DEFAULT {
            ui.add_space(8.0);
            ui.label(t!("sdd.where_specs"));
            for ((state, id), folder) in State::ALL
                .into_iter()
                .zip(["carpeta backlog", "carpeta en proceso", "carpeta archivo"])
                .zip(&mut choice.folders)
            {
                let label = state_name(state);
                style::labeled_field(ui, id, label, folder, &t!("sdd.no_folder"));
                let path = Path::new(folder.trim());
                if !folder.trim().is_empty() && !sdd::is_inside(cx.root, path) {
                    ui.colored_label(colors().error, t!("sdd.outside"));
                }
            }
        }
        let folders: Vec<_> = State::ALL
            .into_iter()
            .zip(&choice.folders)
            .filter(|(_, folder)| !folder.trim().is_empty())
            .map(|(state, folder)| (state, PathBuf::from(folder.trim())))
            .collect();
        let is_ours = choice.skill == DEFAULT;
        let is_same = choice.skill == self.now.skill && (is_ours || folders == self.now.folders);
        let is_valid = is_ours
            || folders
                .iter()
                .all(|(_, path)| sdd::is_inside(cx.root, path));
        if is_same {
            if is_ours {
                self.chosen = None;
            }
            return;
        }
        ui.add_space(4.0);
        let skill = choice.skill.clone();
        let (use_it, cancel) = ui
            .horizontal(|ui| {
                let use_it = style::primary(ui, is_valid, t!("sdd.use_this")).clicked();
                (use_it, style::secondary(ui, t!("confirm.cancel")).clicked())
            })
            .inner;
        if use_it {
            let folders = (!is_ours).then_some(&folders[..]);
            let done = sdd::turn_on(cx.root, &skill, folders);
            if done.is_ok() {
                self.chosen = None;
            }
            cx.saved(done.map(|()| None));
            self.refresh(cx.root);
        } else if cancel {
            self.chosen = None;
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
                        ui.label(style::code(path.display().to_string()));
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        close = style::secondary(ui, t!("confirm.cancel")).clicked();
                        go = style::primary(ui, true, t!("sdd.turn_on")).clicked();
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
                    ui.horizontal(|ui| {
                        close = style::secondary(ui, t!("confirm.cancel")).clicked();
                        go = style::primary(ui, true, t!("sdd.update")).clicked();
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
