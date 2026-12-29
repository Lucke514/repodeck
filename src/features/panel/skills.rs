//! Las skills del workspace: verlas, cargarlas, apagarlas y quitarlas.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align, Context, Key, Layout, Ui};
use rust_i18n::t;

use super::review::{self, Scratch};
use super::{Cx, Note, Request};
use crate::core::claude_settings;
use crate::core::sdd;
use crate::core::settings_files as files;
use crate::core::skills::{self, File, Power, Review, Skill};
use crate::core::workspace::validate_url;
use crate::services::draft::Goal;
use crate::services::task::Task;
use crate::ui::style;
use crate::ui::theme::colors;

type Download = Task<(Scratch, Result<Vec<PathBuf>, String>)>;

#[derive(Default)]
pub struct Skills {
    list: Vec<Skill>,
    dialog: Option<Dialog>,
    downloading: Download,
}

enum Dialog {
    View {
        review: Review,
        selected: usize,
    },
    Url {
        text: String,
        error: Option<String>,
    },
    /// Varias skills, para elegir cuáles.
    Pick {
        found: Vec<(String, PathBuf, bool)>,
        origin: String,
        scratch: Option<Scratch>,
    },
    Load(Box<Load>),
    Remove {
        name: String,
        is_lost: bool,
    },
}

/// La revisión de una skill antes de copiarla. `rest` son las que siguen.
struct Load {
    review: Review,
    name: String,
    origin: String,
    selected: usize,
    changes: Vec<PathBuf>,
    replaces: bool,
    rest: Vec<PathBuf>,
    /// Lo descargado, hasta terminar con todas.
    scratch: Option<Scratch>,
    error: Option<String>,
}

impl Load {
    fn new(
        root: &Path,
        source: &Path,
        origin: String,
        rest: Vec<PathBuf>,
        scratch: Option<Scratch>,
    ) -> Result<Self, String> {
        let review = skills::review(source)?;
        let mut load = Self {
            name: review.name.clone(),
            review,
            origin,
            selected: 0,
            changes: Vec::new(),
            replaces: false,
            rest,
            scratch,
            error: None,
        };
        load.compare(root);
        Ok(load)
    }

    fn compare(&mut self, root: &Path) {
        let is_valid = skills::check_name(&self.name).is_ok();
        self.replaces = is_valid && skills::exists(root, &self.name);
        self.changes = if self.replaces {
            skills::differences(root, &self.name, &self.review.files)
        } else {
            Vec::new()
        };
    }
}

impl Skills {
    pub fn refresh(&mut self, root: &Path) {
        self.list = skills::list(root, claude_settings::personal_dir().as_deref());
    }

    pub fn has_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    /// Llegó la carpeta que la persona eligió.
    pub fn picked(&mut self, root: &Path, path: &Path) -> Result<(), String> {
        let origin = path.display().to_string();
        let load = Load::new(root, path, origin, Vec::new(), None)?;
        self.dialog = Some(Dialog::Load(Box::new(load)));
        Ok(())
    }

    /// Recibe la descarga en curso.
    fn receive(&mut self, root: &Path) {
        let Some(answer) = self.downloading.poll() else {
            return;
        };
        let Some(Dialog::Url { text, error }) = &mut self.dialog else {
            return;
        };
        let origin = text.trim().to_owned();
        let (scratch, found) = answer;
        let next = found.and_then(|found| Self::offer(root, found, origin, Some(scratch)));
        match next {
            Ok(dialog) => self.dialog = Some(dialog),
            Err(err) => *error = Some(err),
        }
    }

    /// Una sola va directo a la revisión. Varias, primero a elegir.
    fn offer(
        root: &Path,
        found: Vec<PathBuf>,
        origin: String,
        scratch: Option<Scratch>,
    ) -> Result<Dialog, String> {
        if let [only] = &found[..] {
            let load = Load::new(root, only, origin, Vec::new(), scratch)?;
            return Ok(Dialog::Load(Box::new(load)));
        }
        let found = found
            .into_iter()
            .map(|path| {
                let name = path.file_name().unwrap_or_default();
                (name.to_string_lossy().into_owned(), path, false)
            })
            .collect();
        Ok(Dialog::Pick {
            found,
            origin,
            scratch,
        })
    }

    pub fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        if self.list.is_empty() {
            ui.vertical_centered(|ui| {
                ui.set_max_width(560.0);
                ui.add_space(24.0);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    style::heading(ui, t!("panel.no_skills"));
                    ui.label(t!("panel.no_skills_detail"));
                    self.ways(ui, cx);
                });
            });
            return;
        }
        let mut both = (self, cx);
        style::beside(
            ui,
            &mut both,
            |ui, (skills, cx)| {
                style::heading(ui, t!("panel.skills_here"));
                let mut changed = false;
                for skill in skills.list.clone() {
                    ui.add_space(6.0);
                    ui.push_id(&skill.name, |ui| {
                        changed |= skills.row(ui, cx, &skill);
                    });
                    ui.add_space(6.0);
                    style::rule(ui);
                }
                if changed {
                    skills.refresh(cx.root);
                }
            },
            |ui, (skills, cx)| {
                style::heading(ui, t!("panel.add_skill"));
                skills.ways(ui, cx);
            },
        );
    }

    /// Las maneras de agregar una.
    fn ways(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        if style::wide(ui, true, None, t!("studio.create")).clicked() {
            cx.talk(Goal::Skill, None);
        }
        if style::way(ui, t!("panel.from_folder")).clicked() {
            *cx.request = Some(Request::PickFolder(t!("panel.pick_skill").into_owned()));
        }
        if style::way(ui, t!("panel.from_git")).clicked() {
            self.dialog = Some(Dialog::Url {
                text: String::new(),
                error: None,
            });
        }
        if style::way(ui, t!("panel.from_mine")).clicked() {
            let personal = claude_settings::personal_dir();
            let found = personal.map(|dir| skills::personal(&dir));
            let found: Vec<_> = found.into_iter().flatten().collect();
            if found.is_empty() {
                let title = t!("panel.no_personal_skills");
                *cx.note = Some(Note::warning(title, "~/.claude/skills"));
            } else {
                self.dialog = Some(Dialog::Pick {
                    found: found
                        .into_iter()
                        .map(|(name, path)| (name, path, false))
                        .collect(),
                    origin: "~/.claude/skills".into(),
                    scratch: None,
                });
            }
        }
    }

    /// Devuelve si cambió algo en el workspace.
    fn row(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, skill: &Skill) -> bool {
        let is_off = skill.power == Power::OffForMe;
        let (view, remove) = (t!("panel.view"), t!("panel.remove"));
        let power = if is_off {
            t!("panel.turn_on")
        } else {
            t!("panel.turn_off_for_me")
        };
        let has_power = skill.power != Power::OffForAll;
        let mut texts = vec![&view[..], &remove];
        if has_power {
            texts.push(&power);
        }
        let room = style::width_of(ui, &texts) + style::MORE;
        let content = |ui: &mut Ui| {
            ui.label(style::code(format!("/{}", skill.name)));
            if !skill.description.is_empty() {
                style::brief(ui, &skill.description, 2);
            }
            match skill.power {
                Power::On => {}
                Power::OffForMe => {
                    ui.colored_label(colors().warn, t!("panel.off_for_me"));
                }
                Power::OffForAll => {
                    ui.colored_label(colors().warn, t!("panel.off_for_all"));
                }
            }
            if skill.shadowed && skill.power == Power::On {
                ui.colored_label(colors().warn, t!("panel.personal_wins"));
            }
        };
        style::entry(ui, room, content, |ui| {
            let mut changed = false;
            if style::secondary(ui, &*view).clicked() {
                match skills::review(&skill.path) {
                    Ok(review) => {
                        self.dialog = Some(Dialog::View {
                            review,
                            selected: 0,
                        });
                    }
                    Err(err) => *cx.note = Some(Note::error(t!("panel.cannot_read_file"), err)),
                }
            }
            if has_power && style::secondary(ui, &*power).clicked() {
                changed = true;
                let private = files::keep_private(cx.root);
                let file = files::Scope::Mine.file();
                let done = private.and_then(|warning| {
                    skills::set_off(cx.root, file, &skill.name, !is_off)?;
                    Ok(warning)
                });
                cx.saved(done);
            }
            if style::secondary(ui, &*remove).clicked() {
                self.dialog = Some(Dialog::Remove {
                    name: skill.name.clone(),
                    is_lost: skills::is_unrecoverable(cx.root, &skill.name),
                });
            }
            let label = t!("panel.more", name = skill.name);
            if style::more(ui, &label, &[&t!("studio.change_with_claude")]).is_some() {
                cx.talk(Goal::Skill, Some(&skill.name));
            }
            changed
        })
    }

    /// Las ventanas de esta sección.
    pub fn dialogs(&mut self, ctx: &Context, cx: &mut Cx<'_>) {
        self.receive(cx.root);
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        let height = (ctx.content_rect().height() - 420.0).max(120.0);
        self.dialog = match dialog {
            Dialog::View { review, selected } => view(ctx, review, selected, height),
            Dialog::Url { text, error } => self.url(ctx, text, error),
            Dialog::Pick {
                found,
                origin,
                scratch,
            } => pick(ctx, cx, found, origin, scratch),
            Dialog::Load(load) => self.load(ctx, cx, load, height),
            Dialog::Remove { name, is_lost } => self.remove(ctx, cx, name, is_lost),
        };
    }

    fn url(&mut self, ctx: &Context, mut text: String, error: Option<String>) -> Option<Dialog> {
        let mut error = error;
        let is_busy = self.downloading.is_running();
        let mut close = false;
        let modal = style::modal(ctx, "skill desde git", 560.0, |ui| {
            style::title(ui, t!("panel.from_git_title"));
            let label = t!("panel.repo_url");
            let hint = "https://github.com/org/skills.git";
            let field = ui
                .add_enabled_ui(!is_busy, |ui| {
                    style::labeled_field(ui, "url de la skill", label, &mut text, hint)
                })
                .inner;
            if !is_busy && !field.has_focus() && text.is_empty() {
                field.request_focus();
            }
            if let Some(error) = &error {
                let title = t!("panel.download_failed");
                style::notice(ui, colors().error, title, error.clone(), &[]);
            }
            let enter = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            style::buttons(ui, |ui| {
                let ready = !is_busy && !text.trim().is_empty();
                let go = style::primary(ui, ready, t!("panel.look_inside")).clicked();
                if ready && (go || enter) {
                    error = validate_url(text.trim()).err();
                    if error.is_none() {
                        let url = text.trim().to_owned();
                        self.downloading = Task::spawn(ui.ctx(), move || {
                            let scratch = Scratch::new();
                            let found = skills::download(&url, scratch.path());
                            (scratch, found)
                        });
                    }
                }
                if style::secondary(ui, t!("confirm.cancel")).clicked() {
                    close = true;
                }
                if is_busy {
                    ui.spinner();
                    ui.label(t!("panel.downloading"));
                }
            });
        });
        if close || modal.should_close() {
            self.downloading = Task::default();
            return None;
        }
        Some(Dialog::Url { text, error })
    }

    fn load(
        &mut self,
        ctx: &Context,
        cx: &mut Cx<'_>,
        mut load: Box<Load>,
        height: f32,
    ) -> Option<Dialog> {
        let mut confirm = false;
        let mut close = false;
        let modal = style::modal(ctx, "revisar skill", 900.0, |ui| {
            style::title(ui, t!("panel.review_skill", name = load.review.name));
            ui.label(t!("panel.comes_from", origin = load.origin));
            ui.add_space(4.0);
            if !load.review.skipped.is_empty() {
                let names: Vec<_> = load.review.skipped.iter().map(|p| p.display()).collect();
                let names: Vec<_> = names.iter().map(ToString::to_string).collect();
                let text = t!("panel.skipped_links");
                review::mark(ui, colors().warn, text, &names.join(", "));
            }
            if let Some(warning) = &load.review.warning {
                style::notice(ui, colors().warn, warning.clone(), "", &[]);
            }
            if skills::check_name(&load.review.name).is_err() || load.name != load.review.name {
                let label = t!("panel.name");
                let field = style::labeled_field(ui, "nombre", label, &mut load.name, "");
                if field.changed() {
                    load.error = None;
                    load.compare(cx.root);
                }
                if let Err(err) = skills::check_name(&load.name) {
                    ui.colored_label(colors().error, err);
                }
            }
            if load.replaces {
                let title = t!("panel.skill_exists", name = load.name);
                let detail = changes(&load.changes);
                style::notice(ui, colors().warn, title, detail, &[]);
            }
            review::beside(ui, &load.review, &mut load.selected, height);
            if load.replaces {
                differences(ui, cx.root, &load.name, &load.review.files, load.selected);
            }
            if let Some(error) = &load.error {
                let title = t!("panel.not_saved");
                style::notice(ui, colors().error, title, error.clone(), &[]);
            }
            let place = Path::new(skills::FOLDER).join(&load.name);
            ui.add_space(8.0);
            ui.label(t!("panel.copied_to", folder = place.display()));
            ui.add_space(4.0);
            style::buttons(ui, |ui| {
                let text = if load.replaces {
                    t!("panel.replace_skill")
                } else {
                    t!("panel.load_skill")
                };
                let ready = skills::check_name(&load.name).is_ok();
                confirm = style::primary(ui, ready, text).clicked();
                if style::secondary(ui, t!("confirm.cancel")).clicked() {
                    close = true;
                }
            });
        });
        if confirm {
            match skills::install(cx.root, &load.name, &load.review) {
                Ok(()) => {
                    self.refresh(cx.root);
                    cx.saved(Ok(None));
                    return next(cx, *load);
                }
                Err(err) => load.error = Some(err),
            }
        } else if close || modal.should_close() {
            return next(cx, *load);
        }
        Some(Dialog::Load(load))
    }

    fn remove(
        &mut self,
        ctx: &Context,
        cx: &mut Cx<'_>,
        name: String,
        is_lost: bool,
    ) -> Option<Dialog> {
        match confirm_removal(ctx, &name, is_lost) {
            None => return Some(Dialog::Remove { name, is_lost }),
            Some(false) => {}
            Some(true) => {
                let sdd = sdd::read(cx.root);
                let mut done = skills::remove(cx.root, &name);
                if done.is_ok() && sdd.on && sdd.skill == name {
                    done = sdd::turn_off(cx.root);
                }
                cx.saved(done.map(|()| None));
                self.refresh(cx.root);
            }
        }
        None
    }
}

/// La que sigue en la lista de elegidas, si queda alguna.
fn next(cx: &mut Cx<'_>, load: Load) -> Option<Dialog> {
    let mut rest = load.rest.into_iter();
    let source = rest.next()?;
    let origin = load.origin;
    match Load::new(cx.root, &source, origin, rest.collect(), load.scratch) {
        Ok(load) => Some(Dialog::Load(Box::new(load))),
        Err(err) => {
            *cx.note = Some(Note::error(t!("panel.cannot_read_file"), err));
            None
        }
    }
}

fn view(ctx: &Context, review: Review, mut selected: usize, height: f32) -> Option<Dialog> {
    let mut close = false;
    let modal = style::modal(ctx, "ver skill", 900.0, |ui| {
        style::title(ui, format!("/{}", review.name));
        review::beside(ui, &review, &mut selected, height);
        close = style::secondary(ui, t!("panel.close")).clicked();
    });
    (!close && !modal.should_close()).then_some(Dialog::View { review, selected })
}

fn pick(
    ctx: &Context,
    cx: &mut Cx<'_>,
    mut found: Vec<(String, PathBuf, bool)>,
    origin: String,
    scratch: Option<Scratch>,
) -> Option<Dialog> {
    let mut close = false;
    let mut go = false;
    let modal = style::modal(ctx, "elegir skills", 560.0, |ui| {
        style::title(ui, t!("panel.which_skills"));
        ui.label(t!("panel.comes_from", origin = origin));
        let area = egui::ScrollArea::vertical().max_height(320.0);
        style::scroll_in_modal(ui, area, |ui| {
            for (name, _, on) in &mut found {
                style::own_fills(ui, |ui| ui.checkbox(on, style::strong(&*name)));
            }
        });
        ui.horizontal(|ui| {
            close = style::secondary(ui, t!("confirm.cancel")).clicked();
            let ready = found.iter().any(|(_, _, on)| *on);
            go = style::primary(ui, ready, t!("panel.review")).clicked();
        });
    });
    if go {
        let mut chosen = found
            .into_iter()
            .filter(|(_, _, on)| *on)
            .map(|(_, path, _)| path);
        let first = chosen.next()?;
        return match Load::new(cx.root, &first, origin, chosen.collect(), scratch) {
            Ok(load) => Some(Dialog::Load(Box::new(load))),
            Err(err) => {
                *cx.note = Some(Note::error(t!("panel.cannot_read_file"), err));
                None
            }
        };
    }
    (!close && !modal.should_close()).then_some(Dialog::Pick {
        found,
        origin,
        scratch,
    })
}

/// Qué archivos cambian, en una línea.
fn changes(paths: &[PathBuf]) -> String {
    if paths.is_empty() {
        return t!("panel.same_skill").into_owned();
    }
    let names: Vec<_> = paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    t!("panel.files_change", files = names.join(", ")).into_owned()
}

/// Las líneas que cambian en el archivo que se está mirando.
fn differences(ui: &mut Ui, root: &Path, name: &str, files: &[File], selected: usize) {
    let Some(File {
        path,
        text: Some(new),
    }) = files.get(selected)
    else {
        return;
    };
    let old = root.join(skills::FOLDER).join(name).join(path);
    let old = std::fs::read_to_string(old).unwrap_or_default();
    if old != *new {
        ui.label(style::strong(t!("panel.what_changes")));
        style::diff_view(
            ui,
            "cambios",
            &crate::core::diff::changes(&old, new, 2),
            140.0,
        );
    }
}

/// Pregunta antes de quitar algo del workspace. `None` mientras no responde.
pub fn confirm_removal(ctx: &Context, name: &str, is_lost: bool) -> Option<bool> {
    let mut answer = None;
    let modal = style::modal(ctx, "quitar", 440.0, |ui| {
        style::title(ui, t!("panel.remove_title", name = name));
        let detail = if is_lost {
            t!("panel.lost_forever")
        } else {
            t!("panel.in_history")
        };
        ui.label(detail);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if style::secondary(ui, t!("confirm.cancel")).clicked() {
                answer = Some(false);
            }
            if style::danger(ui, t!("panel.remove")).clicked() {
                answer = Some(true);
            }
        });
    });
    answer.or(modal.should_close().then_some(false))
}
