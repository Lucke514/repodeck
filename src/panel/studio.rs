//! La pantalla para definir algo conversando con Claude: a un lado la conversación y al otro lo
//! que va escribiendo. Sirve igual para una skill, un subagente, un script o una sugerencia.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Context, Frame, Key, KeyboardShortcut, Layout, Margin, Modifiers, Ui,
};
use rust_i18n::t;
use serde_json::Value;

use super::review::{self, Editor};
use super::{Cx, Note, Request, agents as agents_section};
use crate::diff::{self, Change, Line};
use crate::draft::{Content, Draft, Goal, Grant, Suggestion};
use crate::github::in_background;
use crate::skills::{self, File, Review};
use crate::terminal::Terminal;
use crate::theme::colors;
use crate::{agents, launch, style};

/// Cada cuánto se mira el borrador.
const READ_EVERY: Duration = Duration::from_millis(500);

/// El pedido, antes de enviarlo.
#[derive(Default)]
pub struct Ask {
    text: String,
    /// Si la terminal de la persona trae una clave de API, que se cobra aparte de su plan.
    has_key: Option<bool>,
    checking: Option<Receiver<bool>>,
}

impl Ask {
    /// El campo con sus ejemplos. Devuelve si la persona lo envió.
    pub fn show(&mut self, ui: &mut Ui, cx: &Cx<'_>, words: &Words, focus: bool) -> bool {
        if self.has_key.is_none() && self.checking.is_none() {
            let tools = cx.tools.clone();
            self.checking = Some(in_background(ui.ctx(), move || {
                let script = "test -n \"$ANTHROPIC_API_KEY\"";
                let answer = tools.run(&["/bin/sh", "-c", script]);
                answer.is_ok_and(|output| output.ok())
            }));
        }
        if let Some(found) = self.checking.as_ref().and_then(|r| r.try_recv().ok()) {
            self.has_key = Some(found);
            self.checking = None;
        }
        ui.label(style::strong(&words.question).size(18.0));
        ui.add_space(4.0);
        let field = ui.add(
            egui::TextEdit::multiline(&mut self.text)
                .id(egui::Id::unique("pedido"))
                .hint_text(&words.hint)
                .lock_focus(false)
                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                .margin(Margin::same(10))
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        );
        ui.ctx().accesskit_node_builder(field.id, |node| {
            node.set_label(words.question.clone());
        });
        if focus {
            field.request_focus();
        }
        let by_key = field.has_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        if !words.examples.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for example in &words.examples {
                    if style::secondary(ui, example).clicked() {
                        self.text.clone_from(example);
                        field.request_focus();
                    }
                }
            });
        }
        ui.add_space(8.0);
        if self.has_key == Some(true) {
            let detail = t!("studio.api_key_detail");
            style::notice(ui, colors().warn, t!("studio.api_key"), detail, &[]);
            ui.add_space(8.0);
        }
        let ready = !self.text.trim().is_empty();
        let by_button = ui
            .horizontal_wrapped(|ui| {
                let sent = style::primary(ui, ready, &words.send).clicked();
                ui.label(t!("studio.cost"));
                sent
            })
            .inner;
        ready && (by_button || by_key)
    }

    pub fn text(&self) -> &str {
        self.text.trim()
    }
}

/// Lo que dice la pantalla según lo que se va a definir.
pub struct Words {
    title: String,
    question: String,
    hint: String,
    examples: Vec<String>,
    send: String,
}

impl Words {
    pub fn of(goal: &Goal, existing: Option<&str>) -> Self {
        let (title, question, examples) = match goal {
            Goal::Suggest => (t!("panel.suggestions"), t!("studio.ask_suggest"), None),
            Goal::Skill => (
                t!("studio.new_skill"),
                t!("studio.ask_skill"),
                Some(t!("studio.examples_skill")),
            ),
            Goal::Agent => (
                t!("agents.new"),
                t!("studio.ask_agent"),
                Some(t!("studio.examples_agent")),
            ),
            Goal::Script { .. } => (
                t!("studio.new_script"),
                t!("studio.ask_script"),
                Some(t!("studio.examples_script")),
            ),
        };
        let hint = match goal {
            Goal::Suggest => t!("studio.hint_suggest"),
            Goal::Skill => t!("studio.hint_skill"),
            Goal::Agent => t!("studio.hint_agent"),
            Goal::Script { .. } => t!("studio.hint_script"),
        };
        let send = match goal {
            Goal::Suggest => t!("studio.ask"),
            _ => t!("studio.talk"),
        };
        match existing {
            Some(name) => Self {
                title: t!("studio.change", name = name).into_owned(),
                question: t!("studio.ask_change").into_owned(),
                hint: String::new(),
                examples: Vec::new(),
                send: send.into_owned(),
            },
            None => Self {
                title: title.into_owned(),
                question: question.into_owned(),
                hint: hint.into_owned(),
                examples: examples
                    .iter()
                    .flat_map(|text| text.split('|'))
                    .map(str::to_owned)
                    .collect(),
                send: send.into_owned(),
            },
        }
    }
}

pub struct Studio {
    goal: Goal,
    existing: Option<String>,
    words: Words,
    ask: Ask,
    talk: Option<Box<Talk>>,
    /// Pidió salir con un borrador sin guardar.
    leaving: bool,
    focus: bool,
}

/// Cómo terminó.
pub enum Outcome {
    /// Sigue abierta.
    Open,
    Closed,
    Saved,
}

impl Studio {
    pub fn open(goal: Goal, existing: Option<String>) -> Self {
        Self {
            words: Words::of(&goal, existing.as_deref()),
            goal,
            existing,
            ask: Ask::default(),
            talk: None,
            leaving: false,
            focus: true,
        }
    }

    /// Con el pedido ya escrito.
    pub fn start(goal: Goal, prompt: &str, ctx: &Context, cx: &mut Cx<'_>) -> Option<Self> {
        let mut studio = Self::open(goal, None);
        studio.talk(prompt, ctx, cx);
        studio.talk.is_some().then_some(studio)
    }

    /// Hay algo que se perdería al cerrarla.
    pub fn is_dirty(&self) -> bool {
        let Some(talk) = &self.talk else { return false };
        talk.is_working || !matches!(talk.content, Content::Empty)
    }

    fn talk(&mut self, prompt: &str, ctx: &Context, cx: &mut Cx<'_>) {
        match Talk::start(self.goal.clone(), self.existing.as_deref(), prompt, ctx, cx) {
            Ok(talk) => self.talk = Some(Box::new(talk)),
            Err(err) => *cx.note = Some(Note::error(t!("studio.cannot_start"), err)),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) -> Outcome {
        let mut outcome = Outcome::Open;
        let mut leave = false;
        ui.horizontal(|ui| {
            ui.label(style::strong(&self.words.title).size(22.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(talk) = &mut self.talk {
                    talk.actions(ui, cx);
                }
                leave = style::secondary(ui, t!("studio.cancel")).clicked();
            });
        });
        ui.separator();
        ui.add_space(8.0);
        if let Some(note) = cx.note.as_ref() {
            style::notice(ui, note.color, &note.title, &note.detail, &[]);
            ui.add_space(8.0);
        }
        if let Some(talk) = &mut self.talk {
            talk.show(ui, cx, self.leaving);
            if talk.confirm(ui.ctx(), cx) || std::mem::take(&mut talk.applied) {
                outcome = Outcome::Saved;
            }
        } else {
            let mut sent = false;
            ui.vertical_centered(|ui| {
                ui.set_max_width(680.0);
                ui.add_space(40.0);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    let focus = std::mem::take(&mut self.focus);
                    sent = self.ask.show(ui, cx, &self.words, focus);
                });
            });
            if sent {
                let prompt = self.ask.text().to_owned();
                self.talk(&prompt, ui.ctx(), cx);
            }
        }
        if leave {
            if self.is_dirty() {
                self.leaving = true;
            } else {
                outcome = Outcome::Closed;
            }
        }
        if self.leaving {
            match confirm_leaving(ui.ctx()) {
                Some(true) => outcome = Outcome::Closed,
                Some(false) => self.leaving = false,
                None => {}
            }
        }
        outcome
    }
}

/// Pregunta antes de perder el borrador. `Some(true)` si la persona sale igual.
pub fn confirm_leaving(ctx: &Context) -> Option<bool> {
    let mut answer = None;
    let modal = style::modal(ctx, "salir del borrador", 440.0, |ui| {
        style::title(ui, t!("studio.leave"));
        ui.label(t!("studio.leave_detail"));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if style::danger(ui, t!("studio.leave_anyway")).clicked() {
                answer = Some(true);
            }
            if style::primary(ui, true, t!("studio.keep_talking")).clicked() {
                answer = Some(false);
            }
        });
    });
    if modal.should_close() {
        answer = Some(false);
    }
    answer
}

/// La conversación en curso, con su borrador.
struct Talk {
    // Se cierra antes que el borrador, para que Claude no escriba en una carpeta que ya no está.
    terminal: Terminal,
    draft: Draft,
    prompt: String,
    /// El identificador de la conversación en Claude Code, para retomarla si se corta.
    id: String,
    content: Content,
    read_at: Instant,
    turns: usize,
    is_working: bool,
    /// Cómo estaba el borrador cuando empezó el turno, y cómo está ahora.
    before: BTreeMap<PathBuf, String>,
    texts: BTreeMap<PathBuf, String>,
    file: usize,
    editor: Option<Editor>,
    saving: Option<Saving>,
    /// Las sugerencias que se dejan fuera, y las que dan permisos y la persona acepta igual.
    left_out: BTreeSet<PathBuf>,
    granted: BTreeSet<PathBuf>,
    error: Option<String>,
    /// Ya se guardó lo elegido de una sugerencia.
    applied: bool,
}

/// Lo que se guarda si la persona confirma: justo lo que está viendo.
struct Saving {
    what: What,
    file: usize,
    error: Option<String>,
}

enum What {
    Skill(Review),
    File { name: String, text: String },
}

impl Talk {
    fn start(
        goal: Goal,
        existing: Option<&str>,
        prompt: &str,
        ctx: &Context,
        cx: &Cx<'_>,
    ) -> Result<Self, String> {
        let data = launch::data_dir().unwrap_or_else(std::env::temp_dir);
        let draft = Draft::new(cx.root, &data, goal, existing)?;
        let id = new_id();
        let terminal = open_claude(&draft, &["--session-id", &id], Some(prompt), ctx, cx)?;
        let texts = draft.texts();
        Ok(Self {
            terminal,
            content: draft.read(),
            draft,
            prompt: prompt.to_owned(),
            id,
            read_at: Instant::now(),
            turns: 0,
            is_working: false,
            before: texts.clone(),
            texts,
            file: 0,
            editor: None,
            saving: None,
            left_out: BTreeSet::new(),
            granted: BTreeSet::new(),
            error: None,
            applied: false,
        })
    }

    /// Mira qué escribió Claude.
    fn read(&mut self) {
        self.read_at = Instant::now();
        let (turns, is_working) = self.draft.turns();
        if turns != self.turns {
            self.turns = turns;
            self.before.clone_from(&self.texts);
        }
        self.is_working = is_working && self.terminal.is_running();
        let texts = self.draft.texts();
        if texts != self.texts {
            self.texts = texts;
            // Lo aceptado valía para lo que se veía.
            self.granted.clear();
        }
        self.content = self.draft.read();
    }

    /// Vuelve a abrir Claude donde quedó, o desde el principio si no alcanzó a recibir el pedido.
    fn retry(&mut self, ctx: &Context, cx: &Cx<'_>) {
        self.read();
        let opened = if self.turns > 0 {
            open_claude(&self.draft, &["--resume", &self.id], None, ctx, cx)
        } else {
            self.id = new_id();
            let options = ["--session-id", &self.id];
            open_claude(&self.draft, &options, Some(&self.prompt), ctx, cx)
        };
        match opened {
            Ok(terminal) => self.terminal = terminal,
            Err(err) => self.error = Some(err),
        }
    }

    /// Los botones de arriba.
    fn actions(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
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

    /// Deja quieto lo que hay para que la persona lo revise y confirme.
    fn review(&mut self) {
        let what = match &self.content {
            Content::Skill(review) => self.draft.freeze(review).map(What::Skill),
            Content::File { name, text } => Ok(What::File {
                name: name.clone(),
                text: text.clone(),
            }),
            _ => return,
        };
        match what {
            Ok(what) => {
                self.saving = Some(Saving {
                    what,
                    file: 0,
                    error: None,
                });
            }
            Err(err) => self.error = Some(err),
        }
    }

    fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, is_covered: bool) {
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

    /// El archivo que se puede editar a mano, dentro del borrador.
    fn shown_file(&self) -> Option<PathBuf> {
        match &self.content {
            Content::Skill(skill) => {
                let file = skill.files.get(self.file)?;
                file.text.as_ref()?;
                Some(Path::new(&skill.name).join(&file.path))
            }
            Content::File { name, .. } => Some(name.into()),
            _ => None,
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

    /// Las sugerencias que se van a aplicar.
    fn chosen(&self) -> Vec<Suggestion> {
        let Content::Suggestions(found) = &self.content else {
            return Vec::new();
        };
        let is_chosen = |suggestion: &&Suggestion| {
            suggestion.problem.is_none()
                && if suggestion.grants.is_empty() {
                    !self.left_out.contains(&suggestion.path)
                } else {
                    self.granted.contains(&suggestion.path)
                }
        };
        found.iter().filter(is_chosen).cloned().collect()
    }

    fn apply(&mut self, cx: &mut Cx<'_>) {
        let mut problems = Vec::new();
        for suggestion in self.chosen() {
            let path = suggestion.path.display();
            match self.draft.accept(&suggestion) {
                Ok(true) => {}
                Ok(false) => problems.push(t!("studio.same_lines", file = path).into_owned()),
                Err(err) => problems.push(err),
            }
        }
        self.error = None;
        if problems.is_empty() {
            *cx.note = Some(Note::saved(t!("panel.applies_later")));
            self.applied = true;
        } else {
            self.error = Some(problems.join(" "));
            self.read();
        }
    }

    /// La última revisión. Devuelve si quedó guardado.
    fn confirm(&mut self, ctx: &Context, cx: &mut Cx<'_>) -> bool {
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

/// Qué líneas de `text` no estaban al empezar el turno. Ninguna si el archivo es nuevo.
fn new_lines(before: &BTreeMap<PathBuf, String>, path: &Path, text: &str) -> BTreeSet<usize> {
    let Some(before) = before.get(path) else {
        return BTreeSet::new();
    };
    diff::lines(before, text)
        .iter()
        .filter(|line: &&Line| line.change == Change::Added)
        .map(|line| line.number)
        .collect()
}

fn open_claude(
    draft: &Draft,
    session: &[&str],
    prompt: Option<&str>,
    ctx: &Context,
    cx: &Cx<'_>,
) -> Result<Terminal, String> {
    let settings = Value::from(draft.settings()).to_string();
    let options = draft.options();
    let mut argv = vec!["claude"];
    argv.extend(session);
    argv.extend(options.iter().map(String::as_str));
    argv.extend(["--settings", &settings]);
    if let Some(prompt) = prompt {
        argv.extend(["--", prompt]);
    }
    Terminal::spawn(ctx, cx.tools.command(&argv), cx.root)
        .map_err(|err| t!("error.terminal", err = err).into_owned())
}

/// Un identificador al azar, con la forma de un UUID versión 4.
fn new_id() -> String {
    let random = || RandomState::new().hash_one(Instant::now());
    let (a, b) = (random(), random());
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xfff,
        0x8000 | ((b >> 48) & 0x3fff),
        b & 0xffff_ffff_ffff
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_ids_have_the_shape_claude_code_accepts() {
        let id = new_id();
        let lengths: Vec<_> = id.split('-').map(str::len).collect();
        assert_eq!(lengths, [8, 4, 4, 4, 12]);
        assert_eq!(&id[14..15], "4");
        assert!("89ab".contains(&id[19..20]), "{id}");
        assert_ne!(id, new_id());
    }

    #[test]
    fn only_what_changed_in_the_turn_is_marked() {
        let before = BTreeMap::from([(PathBuf::from("a"), "uno\ndos\n".to_owned())]);
        let marked = |path: &str, text: &str| new_lines(&before, Path::new(path), text);
        assert_eq!(marked("a", "uno\nnuevo\ndos\n"), BTreeSet::from([2]));
        assert!(marked("a", "uno\n").is_empty());
        assert!(marked("b", "todo es nuevo\n").is_empty());
    }
}
