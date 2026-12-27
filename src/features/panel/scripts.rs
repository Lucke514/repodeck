//! Los scripts del workspace: verlos, cargarlos, editarlos y correrlos.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use eframe::egui::{Context, Label, Ui};
use rust_i18n::t;

use super::review::{self, Editor};
use super::skills::confirm_removal;
use super::{Cx, Note, Request};
use crate::core::config_file;
use crate::core::scripts::{self, Language, Reviewed, Script};
use crate::services::draft::Goal;
use crate::services::storage::data_dir;
use crate::services::task::Task;
use crate::ui::style;
use crate::ui::theme::colors;

type Programs = BTreeMap<&'static str, bool>;

#[derive(Default)]
pub struct Scripts {
    list: Vec<Script>,
    dialog: Option<Dialog>,
    /// Qué lenguajes se pueden correr en este computador. Vacío mientras se revisa.
    programs: Programs,
    checking: Task<Programs>,
    /// El `CLAUDE.md` todavía no le cuenta a Claude que hay scripts.
    is_unknown: bool,
    /// Los que cambiaron fuera de la app desde que se revisaron.
    changed: Vec<PathBuf>,
    /// Hay que volver a mirar cuáles cambiaron.
    is_stale: bool,
}

enum Dialog {
    Run {
        script: Script,
        code: String,
        arguments: String,
        is_reviewed: bool,
        error: Option<String>,
    },
    Load {
        name: String,
        code: String,
        error: Option<String>,
    },
    Edit {
        name: String,
        editor: Editor,
    },
    Remove {
        script: Script,
        is_lost: bool,
    },
}

impl Scripts {
    pub fn refresh(&mut self, root: &Path) {
        self.list = scripts::list(root);
        self.is_stale = true;
        self.is_unknown = !self.list.is_empty() && !scripts::is_documented(root);
    }

    pub fn has_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn is_editing(&self) -> bool {
        match &self.dialog {
            Some(Dialog::Edit { editor, .. }) => editor.text != editor.file.text(),
            _ => false,
        }
    }

    /// Guarda el que se está editando. `false` si no se pudo, y la ventana queda abierta.
    pub fn save_open(&mut self, root: &Path, reviewed: &mut Reviewed) -> bool {
        let Some(Dialog::Edit { editor, .. }) = &mut self.dialog else {
            return true;
        };
        // Con dos versiones a la vista, la persona elige antes.
        if editor.theirs.is_some() || !editor.save() {
            return false;
        }
        scripts::mark_reviewed(reviewed, editor.file.path(), &editor.text);
        self.dialog = None;
        self.refresh(root);
        true
    }

    pub fn picked(&mut self, path: &Path) -> Result<(), String> {
        self.dialog = Some(Dialog::Load {
            name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            code: config_file::read(path)?.unwrap_or_default(),
            error: None,
        });
        Ok(())
    }

    /// Mira qué lenguajes están instalados, sin detener la app.
    fn check(&mut self, ctx: &Context, cx: &Cx<'_>) {
        let tools = cx.tools.clone();
        self.checking = Task::spawn(ctx, move || {
            Language::ALL
                .into_iter()
                .map(|language| {
                    let argv = ["/bin/sh", "-c", scripts::CHECK, "sh", language.program()];
                    let found = tools.run(&argv).is_ok_and(|output| output.ok());
                    (language.program(), found)
                })
                .collect()
        });
    }

    /// Si se sabe que falta el programa de ese lenguaje.
    fn is_missing(&self, language: Language) -> bool {
        self.programs.get(language.program()) == Some(&false)
    }

    pub fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        if self.programs.is_empty() && !self.checking.is_running() {
            self.check(ui.ctx(), cx);
        }
        if let Some(programs) = self.checking.poll() {
            self.programs = programs;
        }
        if std::mem::take(&mut self.is_stale) {
            self.find_changed(cx.reviewed);
        }
        let mut both = (self, cx);
        style::beside(
            ui,
            &mut both,
            |ui, (scripts, cx)| scripts.rows(ui, cx),
            |ui, (scripts, cx)| {
                style::heading(ui, t!("scripts.add"));
                if style::wide(ui, true, None, t!("studio.create")).clicked() {
                    cx.talk(scripts.goal(), None);
                }
                if style::way(ui, t!("panel.load_file")).clicked() {
                    let title = t!("scripts.pick").into_owned();
                    *cx.request = Some(Request::PickFile(title, &["py", "sh", "rs"]));
                }
            },
        );
    }

    /// Los que alguien cambió fuera de la app después de revisarlos.
    fn find_changed(&mut self, reviewed: &Reviewed) {
        let changed = self.list.iter().filter(|script| {
            reviewed.contains_key(&script.path)
                && config_file::read(&script.path).is_ok_and(|code| {
                    let code = code.unwrap_or_default();
                    !scripts::is_reviewed(reviewed, &script.path, &code)
                })
        });
        self.changed = changed.map(|script| script.path.clone()).collect();
    }

    fn rows(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        style::heading(ui, t!("scripts.here"));
        if self.list.is_empty() {
            ui.add_space(12.0);
            style::blank(ui, |ui| {
                style::heading(ui, t!("scripts.none"));
                ui.label(t!("scripts.none_detail"));
            });
        }
        for script in self.list.clone() {
            ui.add_space(6.0);
            ui.push_id(&script.name, |ui| self.row(ui, cx, &script));
            ui.add_space(6.0);
            style::rule(ui);
        }
        if self.is_unknown {
            ui.add_space(8.0);
            let tell = t!("scripts.tell_claude");
            let room = style::width_of(ui, &[&tell]);
            let content = |ui: &mut Ui| {
                ui.add(Label::new(t!("scripts.unknown_to_claude")).wrap());
            };
            style::entry(ui, room, content, |ui| {
                let tell = style::secondary(ui, &*tell);
                if tell.on_hover_text("CLAUDE.md").clicked() {
                    cx.saved(scripts::document(cx.root).map(|()| None));
                    self.refresh(cx.root);
                }
            });
        }
    }

    /// Claude no elige un lenguaje que no se puede correr aquí.
    fn goal(&self) -> Goal {
        let missing = Language::ALL
            .into_iter()
            .filter(|language| self.is_missing(*language))
            .map(Language::program)
            .collect();
        Goal::Script { missing }
    }

    fn row(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, script: &Script) {
        let runs = script.language.is_some();
        let (run, edit) = (t!("scripts.run"), t!("panel.edit"));
        let texts = if runs {
            &[&run[..], &edit][..]
        } else {
            &[&edit[..]]
        };
        let room = style::width_of(ui, texts) + style::MORE;
        let is_changed = self.changed.contains(&script.path);
        let content = |ui: &mut Ui| {
            ui.label(style::code(&script.name));
            if !script.description.is_empty() {
                style::brief(ui, &script.description, 2);
            }
            if !runs {
                ui.label(t!("scripts.other_kind"));
            } else if is_changed {
                ui.colored_label(colors().warn, t!("scripts.changed_outside"));
            }
        };
        style::entry(ui, room, content, |ui| {
            if runs && style::secondary(ui, &*run).clicked() {
                match config_file::read(&script.path) {
                    Ok(code) => {
                        let code = code.unwrap_or_default();
                        self.dialog = Some(Dialog::Run {
                            is_reviewed: scripts::is_reviewed(cx.reviewed, &script.path, &code),
                            script: script.clone(),
                            code,
                            arguments: String::new(),
                            error: None,
                        });
                    }
                    Err(err) => *cx.note = Some(Note::error(t!("panel.cannot_read_file"), err)),
                }
            }
            if style::secondary(ui, &*edit).clicked() {
                match Editor::open(script.path.clone()) {
                    Ok(editor) => {
                        self.dialog = Some(Dialog::Edit {
                            name: script.name.clone(),
                            editor,
                        });
                    }
                    Err(err) => *cx.note = Some(Note::error(t!("panel.cannot_read_file"), err)),
                }
            }
            let (change, remove) = (t!("studio.change_with_claude"), t!("panel.remove"));
            let options = if runs {
                &[&remove[..], &change][..]
            } else {
                &[&remove[..]]
            };
            match style::more(ui, &t!("panel.more", name = script.name), options) {
                Some(0) => {
                    self.dialog = Some(Dialog::Remove {
                        is_lost: scripts::is_unrecoverable(cx.root, &script.path),
                        script: script.clone(),
                    });
                }
                Some(_) => cx.talk(self.goal(), Some(&script.name)),
                None => {}
            }
        });
    }

    pub fn dialogs(&mut self, ctx: &Context, cx: &mut Cx<'_>) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        // Correrlo o editarlo también lo deja revisado.
        self.is_stale = true;
        let height = (ctx.content_rect().height() - 360.0).max(120.0);
        self.dialog = match dialog {
            Dialog::Run {
                script,
                code,
                arguments,
                is_reviewed,
                error,
            } => self.run(ctx, cx, script, code, arguments, is_reviewed, error, height),
            Dialog::Load { name, code, error } => self.load(ctx, cx, name, code, error, height),
            Dialog::Edit { name, editor } => self.edit(ctx, cx, name, editor, height),
            Dialog::Remove { script, is_lost } => {
                match confirm_removal(ctx, &script.name, is_lost) {
                    None => Some(Dialog::Remove { script, is_lost }),
                    answer => {
                        if answer == Some(true) {
                            cx.saved(scripts::remove(&script.path).map(|()| None));
                            self.refresh(cx.root);
                        }
                        None
                    }
                }
            }
        };
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "son las partes de una sola ventana"
    )]
    fn run(
        &mut self,
        ctx: &Context,
        cx: &mut Cx<'_>,
        script: Script,
        code: String,
        mut arguments: String,
        is_reviewed: bool,
        mut error: Option<String>,
        height: f32,
    ) -> Option<Dialog> {
        let language = script.language?;
        let is_missing = self.is_missing(language);
        let foreign = (language == Language::Rust)
            .then(|| scripts::needs_crate(&code))
            .flatten();
        let (mut close, mut go, mut again) = (false, false, false);
        let modal = style::modal(ctx, "correr script", 720.0, |ui| {
            if is_reviewed {
                style::title(ui, t!("scripts.run_title", name = script.name));
            } else {
                style::title(ui, t!("scripts.review_title", name = script.name));
                ui.label(t!("scripts.review_detail"));
                style::file_view(ui, "código", &code, height);
            }
            let label = t!("scripts.arguments");
            let field = style::labeled_field(ui, "argumentos", label, &mut arguments, "");
            if is_reviewed && !field.has_focus() && arguments.is_empty() {
                field.request_focus();
            }
            if let Some(name) = foreign {
                let title = t!("scripts.no_crates", name = name);
                style::notice(ui, colors().warn, title, "", &[]);
            }
            if is_missing {
                let title = t!("scripts.missing", name = language.program());
                let detail = t!("scripts.missing_detail");
                let check = t!("welcome.check_again");
                again = style::notice(ui, colors().error, title, detail, &[&check]).is_some();
            }
            if let Some(error) = &error {
                style::notice(ui, colors().error, error.clone(), "", &[]);
            }
            let enter =
                field.lost_focus() && ui.input(|input| input.key_pressed(eframe::egui::Key::Enter));
            if !is_reviewed {
                ui.add_space(4.0);
                ui.label(t!("scripts.review_once"));
            }
            ui.add_space(4.0);
            style::buttons(ui, |ui| {
                let ready = !is_missing && foreign.is_none();
                go = style::primary(ui, ready, t!("scripts.run")).clicked() || (enter && ready);
                close = style::secondary(ui, t!("confirm.cancel")).clicked();
            });
        });
        if again {
            self.programs.clear();
            self.check(ctx, cx);
        }
        if go {
            // Lo que se corre es lo que se vio, aunque el archivo haya cambiado entretanto.
            let now = config_file::read(&script.path).ok().flatten();
            if now.as_deref() != Some(&code) {
                return Some(Dialog::Run {
                    is_reviewed: false,
                    code: now.unwrap_or_default(),
                    script,
                    arguments,
                    error: Some(t!("scripts.just_changed").into_owned()),
                });
            }
            if let Some(cache) = data_dir().map(|data| data.join("scripts")) {
                scripts::mark_reviewed(cx.reviewed, &script.path, &code);
                let mut argv = scripts::command(&script.path, language, &code, &cache);
                argv.extend(scripts::arguments(&arguments));
                *cx.request = Some(Request::Run {
                    label: script.name,
                    argv,
                });
                return None;
            }
            error = Some(t!("scripts.no_cache").into_owned());
        } else if close || modal.should_close() {
            return None;
        }
        Some(Dialog::Run {
            script,
            code,
            arguments,
            is_reviewed,
            error,
        })
    }

    fn load(
        &mut self,
        ctx: &Context,
        cx: &mut Cx<'_>,
        mut name: String,
        code: String,
        mut error: Option<String>,
        height: f32,
    ) -> Option<Dialog> {
        let (mut close, mut go) = (false, false);
        let modal = style::modal(ctx, "cargar script", 720.0, |ui| {
            style::title(ui, t!("scripts.load_title", name = name));
            style::file_view(ui, "código", &code, height);
            let label = t!("panel.name");
            if style::labeled_field(ui, "nombre", label, &mut name, "").changed() {
                error = None;
            }
            ui.add_space(4.0);
            ui.label(t!("scripts.load_detail"));
            if let Some(error) = &error {
                style::notice(ui, colors().error, error.clone(), "", &[]);
            }
            style::buttons(ui, |ui| {
                go = style::primary(ui, true, t!("scripts.load")).clicked();
                close = style::secondary(ui, t!("confirm.cancel")).clicked();
            });
        });
        if go {
            match scripts::create(cx.root, name.trim(), &code) {
                Ok(path) => {
                    cx.wrote(&path, &code);
                    self.refresh(cx.root);
                    return None;
                }
                Err(err) => error = Some(err),
            }
        } else if close || modal.should_close() {
            return None;
        }
        Some(Dialog::Load { name, code, error })
    }

    fn edit(
        &mut self,
        ctx: &Context,
        cx: &mut Cx<'_>,
        name: String,
        mut editor: Editor,
        height: f32,
    ) -> Option<Dialog> {
        let (mut close, mut save) = (false, false);
        let modal = style::modal(ctx, "editar script", 760.0, |ui| {
            style::title(ui, name.clone());
            if editor.theirs.is_some() {
                save = editor.choose(ui, height) == Some(true);
                return;
            }
            review::code_editor(ui, "código del script", &name, &mut editor.text, height);
            if let Some(error) = &editor.error {
                style::notice(
                    ui,
                    colors().error,
                    t!("panel.not_saved"),
                    error.clone(),
                    &[],
                );
            }
            style::buttons(ui, |ui| {
                let ready = editor.text != editor.file.text();
                save = style::primary(ui, ready, t!("panel.save")).clicked();
                close = style::secondary(ui, t!("confirm.cancel")).clicked();
            });
        });
        if save && editor.save() {
            let path: PathBuf = editor.file.path().to_owned();
            cx.wrote(&path, &editor.text);
            self.refresh(cx.root);
            return None;
        }
        (!close && !modal.should_close()).then_some(Dialog::Edit { name, editor })
    }
}
