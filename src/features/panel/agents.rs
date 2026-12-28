//! Los subagentes del workspace: qué hace cada uno, cargarlos, editarlos y quitarlos.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align, Context, Layout, Ui};
use rust_i18n::t;

use super::review::{self, Editor};
use super::skills::confirm_removal;
use super::{Cx, Note, Request};
use crate::core::claude_settings;
use crate::core::subagents::{self, Agent, Card};
use crate::services::draft::Goal;
use crate::ui::markdown;
use crate::ui::style;
use crate::ui::theme::colors;

/// El color con que Claude Code muestra al subagente, llevado a los del tema.
fn dot_color(agent: &Agent) -> egui::Color32 {
    match agent.color.as_deref() {
        Some("red" | "pink") => colors().error,
        Some("green") => colors().ok,
        Some("yellow" | "orange") => colors().warn,
        Some("blue") => colors().accent,
        Some("cyan") => colors().busy,
        Some("purple") => colors().brand,
        _ => colors().text,
    }
}

/// Los juegos de herramientas que se ofrecen. Lo demás se escribe.
const READ: [&str; 3] = ["Read", "Grep", "Glob"];
const RUN: [&str; 4] = ["Read", "Grep", "Glob", "Bash"];

#[derive(Default)]
pub struct Agents {
    list: Vec<Agent>,
    /// El que se está mirando, por su archivo.
    open: Option<PathBuf>,
    /// En qué otros lugares hay uno con el mismo nombre: entre los de la persona y en qué repos.
    twins: (bool, Vec<String>),
    dialog: Option<Dialog>,
}

enum Dialog {
    Edit(Box<Form>),
    /// Un archivo que se va a cargar.
    Load {
        agent: Agent,
        text: String,
        error: Option<String>,
    },
    Remove {
        file: PathBuf,
        name: String,
        is_lost: bool,
    },
}

struct Form {
    agent: Agent,
    /// Lo escrito en «herramientas» cuando se eligen una por una.
    tools: String,
    /// Sin él, es uno nuevo.
    editor: Option<Editor>,
    error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Preset {
    Read,
    Run,
    All,
    Chosen,
}

impl Preset {
    const ALL: [Self; 4] = [Self::Read, Self::Run, Self::All, Self::Chosen];

    fn of(agent: &Agent) -> Self {
        let is = |set: &[&str], tools: &[String]| {
            tools.len() == set.len() && set.iter().all(|tool| tools.iter().any(|t| t == tool))
        };
        match &agent.tools {
            None => Self::All,
            Some(tools) if is(&READ, tools) => Self::Read,
            Some(tools) if is(&RUN, tools) => Self::Run,
            Some(_) => Self::Chosen,
        }
    }

    fn name(self) -> String {
        match self {
            Self::Read => t!("agents.only_reads"),
            Self::Run => t!("agents.reads_and_runs"),
            Self::All => t!("agents.all_tools"),
            Self::Chosen => t!("agents.chosen_tools"),
        }
        .into_owned()
    }
}

impl Agents {
    pub fn refresh(&mut self, root: &Path) {
        self.list = subagents::list(root);
        let exists = |file: &PathBuf| self.list.iter().any(|agent| agent.file == *file);
        if !self.open.as_ref().is_none_or(exists) {
            self.open = None;
        }
    }

    pub fn has_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn is_editing(&self) -> bool {
        matches!(self.dialog, Some(Dialog::Edit(_)))
    }

    /// Guarda el que se está editando. `false` si no se pudo, y la ventana queda abierta.
    pub fn save_open(&mut self, root: &Path) -> bool {
        let Some(Dialog::Edit(form)) = &mut self.dialog else {
            return true;
        };
        // Con dos versiones a la vista, la persona elige antes.
        let is_choosing = form.editor.as_ref().is_some_and(|it| it.theirs.is_some());
        if is_choosing || !form.is_ready() || !form.save(root) {
            return false;
        }
        self.dialog = None;
        self.refresh(root);
        true
    }

    pub fn picked(&mut self, path: &Path) -> Result<(), String> {
        let text = crate::core::config_file::read(path)?.unwrap_or_default();
        let file = path.file_name().map(PathBuf::from).unwrap_or_default();
        self.dialog = Some(Dialog::Load {
            agent: subagents::parse(file, &text),
            text,
            error: None,
        });
        Ok(())
    }

    pub fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        let open = self.open.as_ref().and_then(|file| {
            let agent = self.list.iter().find(|agent| agent.file == *file);
            agent.cloned()
        });
        if let Some(agent) = open {
            self.card(ui, cx, &agent);
            return;
        }
        let mut both = (self, cx);
        style::beside(
            ui,
            &mut both,
            |ui, (agents, cx)| {
                style::heading(ui, t!("agents.here"));
                if agents.list.is_empty() {
                    ui.add_space(12.0);
                    style::blank(ui, |ui| {
                        style::heading(ui, t!("agents.none"));
                        ui.label(t!("agents.none_detail"));
                    });
                }
                for agent in agents.list.clone() {
                    ui.add_space(6.0);
                    ui.push_id(&agent.file, |ui| agents.row(ui, cx, &agent));
                    ui.add_space(6.0);
                    style::rule(ui);
                }
            },
            |ui, (agents, cx)| agents.ways(ui, cx),
        );
    }

    /// Las maneras de agregar uno.
    fn ways(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        style::heading(ui, t!("agents.add"));
        if style::wide(ui, true, None, t!("studio.create")).clicked() {
            cx.talk(Goal::Agent, None);
        }
        if style::way(ui, t!("agents.write")).clicked() {
            let agent = Agent {
                tools: Some(READ.map(str::to_owned).into()),
                body: subagents::body(&Card::default()),
                ..Agent::default()
            };
            self.edit(agent, None);
        }
        if style::way(ui, t!("panel.load_file")).clicked() {
            let title = t!("agents.pick").into_owned();
            *cx.request = Some(Request::PickFile(title, &["md"]));
        }
    }

    /// Editarlo y cambiarlo con Claude están en su ficha.
    fn row(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, agent: &Agent) {
        let (view, remove) = (t!("panel.view"), t!("panel.remove"));
        let room = style::width_of(ui, &[&view, &remove]);
        let content = |ui: &mut Ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                style::dot(ui, dot_color(agent));
                ui.vertical(|ui| {
                    ui.label(style::code(&agent.name));
                    if let Some(problem) = &agent.problem {
                        ui.colored_label(colors().error, problem);
                    } else {
                        style::brief(ui, &agent.description, 2);
                        let model = model_name(agent);
                        ui.label(format!("{model}, {}", tools_summary(agent)));
                    }
                });
            });
        };
        style::entry(ui, room, content, |ui| {
            if style::secondary(ui, &*view).clicked() {
                self.open = Some(agent.file.clone());
                self.twins = twins(cx, &agent.name);
            }
            if style::secondary(ui, &*remove).clicked() {
                self.dialog = Some(Dialog::Remove {
                    file: agent.file.clone(),
                    name: agent.name.clone(),
                    is_lost: subagents::is_unrecoverable(cx.root, &agent.file),
                });
            }
        });
    }

    fn edit_file(&mut self, cx: &mut Cx<'_>, agent: &Agent) {
        match Editor::open(cx.root.join(subagents::FOLDER).join(&agent.file)) {
            Ok(editor) => self.edit(agent.clone(), Some(editor)),
            Err(err) => *cx.note = Some(Note::error(t!("panel.cannot_read_file"), err)),
        }
    }

    fn edit(&mut self, agent: Agent, editor: Option<Editor>) {
        self.dialog = Some(Dialog::Edit(Box::new(Form {
            tools: agent.tools.clone().unwrap_or_default().join(", "),
            agent,
            editor,
            error: None,
        })));
    }

    fn card(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, agent: &Agent) {
        ui.set_max_width(720.0);
        ui.horizontal(|ui| {
            if style::back(ui, &t!("agents.back")).clicked() {
                self.open = None;
            }
            ui.add_space(4.0);
            heading(ui, agent);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if style::secondary(ui, t!("panel.edit")).clicked() {
                    self.edit_file(cx, agent);
                }
                if style::primary(ui, true, t!("agents.change")).clicked() {
                    cx.talk(Goal::Agent, Some(&agent.file.to_string_lossy()));
                }
            });
        });
        if let Some(problem) = &agent.problem {
            ui.add_space(8.0);
            style::notice(ui, colors().error, problem.clone(), "", &[]);
        }
        let (mine, repos) = &self.twins;
        if *mine {
            review::mark(ui, colors().warn, t!("agents.mine_wins"), "");
        }
        if !repos.is_empty() {
            review::mark(ui, colors().warn, t!("agents.repo_wins"), &repos.join(", "));
        }
        details(ui, agent, true);
    }

    pub fn dialogs(&mut self, ctx: &Context, cx: &mut Cx<'_>) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        self.dialog = match dialog {
            Dialog::Edit(form) => self.form(ctx, cx, form),
            Dialog::Load { agent, text, error } => self.load(ctx, cx, agent, text, error),
            Dialog::Remove {
                file,
                name,
                is_lost,
            } => match confirm_removal(ctx, &name, is_lost) {
                None => Some(Dialog::Remove {
                    file,
                    name,
                    is_lost,
                }),
                answer => {
                    if answer == Some(true) {
                        cx.saved(subagents::remove(cx.root, &file).map(|()| None));
                        self.refresh(cx.root);
                    }
                    None
                }
            },
        };
    }

    fn form(&mut self, ctx: &Context, cx: &mut Cx<'_>, mut form: Box<Form>) -> Option<Dialog> {
        let mut close = false;
        let mut save = false;
        let height = (ctx.content_rect().height() - 480.0).max(100.0);
        let modal = style::modal(ctx, "editar subagente", 680.0, |ui| {
            let title = if form.editor.is_some() {
                t!("agents.edit", name = form.agent.name)
            } else {
                t!("agents.new")
            };
            style::title(ui, title);
            ui.add_space(4.0);
            if let Some(editor) = &mut form.editor
                && editor.theirs.is_some()
            {
                match editor.choose(ui, height + 160.0) {
                    Some(true) => save = true,
                    Some(false) => {
                        let file = form.agent.file.clone();
                        form.agent = subagents::parse(file, &editor.text);
                        form.tools = form.agent.tools.clone().unwrap_or_default().join(", ");
                        form.error = None;
                    }
                    None => {}
                }
                return;
            }
            form.fields(ui, height);
            ui.add_space(4.0);
            ui.label(t!("agents.shared"));
            ui.add_space(4.0);
            let error = form.error.clone();
            let error = error.or_else(|| form.editor.as_ref()?.error.clone());
            if let Some(error) = error {
                style::notice(ui, colors().error, t!("panel.not_saved"), error, &[]);
            }
            style::buttons(ui, |ui| {
                save = style::primary(ui, form.is_ready(), t!("panel.save")).clicked();
                close = style::secondary(ui, t!("confirm.cancel")).clicked();
            });
        });
        if save {
            if form.save(cx.root) {
                self.refresh(cx.root);
                *cx.note = Some(Note::saved(t!("agents.applies_later")));
                return None;
            }
        } else if close || modal.should_close() {
            return None;
        }
        Some(Dialog::Edit(form))
    }

    fn load(
        &mut self,
        ctx: &Context,
        cx: &mut Cx<'_>,
        mut agent: Agent,
        text: String,
        mut error: Option<String>,
    ) -> Option<Dialog> {
        let (mut close, mut go) = (false, false);
        let modal = style::modal(ctx, "cargar subagente", 760.0, |ui| {
            style::title(ui, t!("agents.review", name = agent.name));
            if let Some(problem) = &agent.problem {
                style::notice(ui, colors().warn, problem.clone(), "", &[]);
            }
            let label = t!("panel.name");
            style::labeled_field(ui, "nombre", label, &mut agent.name, "");
            marks(ui, &subagents::marks(&text));
            let height = (ui.ctx().content_rect().height() - 420.0).max(120.0);
            style::file_view(ui, "subagente", &text, height);
            if let Some(error) = &error {
                style::notice(
                    ui,
                    colors().error,
                    t!("panel.not_saved"),
                    error.clone(),
                    &[],
                );
            }
            style::buttons(ui, |ui| {
                go = style::primary(ui, true, t!("agents.load")).clicked();
                close = style::secondary(ui, t!("confirm.cancel")).clicked();
            });
        });
        if go {
            match subagents::add(cx.root, &agent.name, &text) {
                Ok(()) => {
                    self.refresh(cx.root);
                    *cx.note = Some(Note::saved(t!("agents.applies_later")));
                    return None;
                }
                Err(err) => error = Some(err),
            }
        } else if close || modal.should_close() {
            return None;
        }
        Some(Dialog::Load { agent, text, error })
    }
}

impl Form {
    fn is_ready(&self) -> bool {
        !self.agent.name.trim().is_empty() && !self.agent.description.trim().is_empty()
    }

    /// Devuelve si quedó guardado.
    fn save(&mut self, root: &Path) -> bool {
        self.agent.name = self.agent.name.trim().to_owned();
        self.agent.problem = None;
        let saved = subagents::check_name(&self.agent.name).and_then(|()| match &mut self.editor {
            None => subagents::create(root, &self.agent).map(|()| true),
            Some(editor) => {
                // Parte de lo que hay en disco: los campos que no conoce se conservan.
                editor.text = subagents::text(&self.agent, editor.file.text());
                Ok(editor.save())
            }
        });
        saved.unwrap_or_else(|err| {
            self.error = Some(err);
            false
        })
    }

    fn fields(&mut self, ui: &mut Ui, height: f32) {
        let agent = &mut self.agent;
        ui.columns(2, |columns| {
            let label = t!("panel.name");
            style::labeled_field(&mut columns[0], "nombre", label, &mut agent.name, "revisor");
            let label = t!("panel.model");
            columns[1].label(style::strong(label.clone()));
            let same = t!("agents.same_model");
            let known = ["sonnet", "opus", "haiku", "fable"];
            let names = [&same[..], "Sonnet", "Opus", "Haiku", "Fable"];
            let current = match &agent.model {
                None => &same[..],
                Some(model) => known
                    .iter()
                    .position(|known| known == model)
                    .map_or(&model[..], |index| names[index + 1]),
            };
            let chosen = style::select(&mut columns[1], "modelo", &label, current, &names);
            if let Some(index) = chosen {
                agent.model = index.checked_sub(1).map(|index| known[index].to_owned());
            }
        });
        let label = t!("agents.when");
        let hint = t!("agents.when_hint");
        style::labeled_field(ui, "cuándo", label, &mut agent.description, &hint);
        ui.label(style::strong(t!("agents.can_use")));
        let names = Preset::ALL.map(Preset::name);
        let names: Vec<_> = names.iter().map(|name| &name[..]).collect();
        let id = egui::Id::unique("herramientas una por una");
        let mut by_hand = ui.data(|data| data.get_temp(id)).unwrap_or(false);
        let current = if by_hand {
            Preset::Chosen
        } else {
            Preset::of(agent)
        };
        if let Some(index) = style::choices(ui, &names, Some(current as usize)) {
            let chosen = Preset::ALL[index];
            by_hand = chosen == Preset::Chosen;
            agent.tools = match chosen {
                Preset::Read => Some(READ.map(str::to_owned).into()),
                Preset::Run => Some(RUN.map(str::to_owned).into()),
                Preset::All => None,
                Preset::Chosen => Some(agent.tools.take().unwrap_or_default()),
            };
            self.tools = agent.tools.clone().unwrap_or_default().join(", ");
        }
        ui.data_mut(|data| data.insert_temp(id, by_hand));
        if (by_hand || current == Preset::Chosen)
            && style::field(ui, "herramientas", &mut self.tools, "Read, Edit").changed()
        {
            agent.tools = Some(crate::core::skills::words(Some(&self.tools.clone().into())));
        }
        let label = t!("agents.instructions");
        ui.label(style::strong(label.clone()));
        review::code_editor(ui, "texto del subagente", &label, &mut agent.body, height);
    }
}

/// En qué otros lugares hay uno con el mismo nombre.
fn twins(cx: &Cx<'_>, name: &str) -> (bool, Vec<String>) {
    let mine = claude_settings::personal_dir().is_some_and(|dir| subagents::also_in(name, &dir));
    let repos = cx
        .repos
        .iter()
        .filter(|repo| subagents::also_in(name, &cx.root.join(repo).join(".claude")))
        .cloned()
        .collect();
    (mine, repos)
}

fn model_name(agent: &Agent) -> String {
    match agent.model.as_deref() {
        None | Some("inherit") => t!("agents.same_model").into_owned(),
        Some(model) => {
            let mut letters = model.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            first.chain(letters).collect()
        }
    }
}

fn tools_summary(agent: &Agent) -> String {
    match (Preset::of(agent), &agent.tools) {
        (Preset::Chosen, Some(tools)) => tools.join(", "),
        (preset, _) => preset.name().to_lowercase(),
    }
}

/// El nombre de un subagente, con su color.
pub fn heading(ui: &mut Ui, agent: &Agent) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        style::dot(ui, dot_color(agent));
        ui.label(style::strong(&agent.name).size(22.0));
    });
}

/// La ficha: qué hace un subagente, con las mismas instrucciones que recibe Claude. Mientras no
/// está listo, lo que Claude no ha escrito queda por definir.
pub fn details(ui: &mut Ui, agent: &Agent, is_settled: bool) {
    let part = |ui: &mut Ui, title: String, content: &dyn Fn(&mut Ui)| {
        let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 12));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 5.0;
            ui.label(egui::RichText::new(title).color(colors().muted));
            content(ui);
        });
        style::rule(ui);
    };
    let to_define = |ui: &mut Ui| {
        let text = egui::RichText::new(t!("agents.to_define"));
        ui.label(text.color(colors().muted));
    };
    let written = |text: &str| {
        let text = text.trim().to_owned();
        move |ui: &mut Ui| {
            if text.is_empty() {
                to_define(ui);
            } else {
                markdown::show_in(ui, &text, colors().strong);
            }
        }
    };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let card = subagents::card(&agent.body);
        if let Some(card) = &card {
            part(ui, t!("agents.role").into_owned(), &written(&card.role));
        }
        let when = written(&agent.description);
        part(ui, t!("agents.when").into_owned(), &when);
        if let Some(card) = &card {
            part(ui, t!("agents.steps").into_owned(), &written(&card.steps));
            part(ui, t!("agents.result").into_owned(), &written(&card.result));
        }
        part(ui, t!("agents.tools").into_owned(), &|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                tool_names(agent).iter().for_each(|name| chip(ui, name));
            });
        });
        part(ui, t!("panel.model").into_owned(), &|ui| {
            if agent.model.is_none() && !is_settled {
                to_define(ui);
            } else {
                ui.label(style::strong(model_name(agent)));
            }
        });
    });
    ui.add_space(12.0);
    marks(ui, &subagents::marks(&subagents::text(agent, "")));
    ui.add_space(8.0);
    if subagents::card(&agent.body).is_none() && !agent.body.is_empty() {
        ui.label(style::strong(t!("agents.instructions")));
        style::file_view(ui, "instrucciones", &agent.body, 320.0);
    } else if !agent.body.is_empty() {
        egui::CollapsingHeader::new(t!("agents.full_instructions")).show(ui, |ui| {
            style::file_view(ui, "instrucciones", &agent.body, 320.0);
        });
    }
}

/// Lo que puede usar, dicho por lo que hace y sin repetir.
fn tool_names(agent: &Agent) -> Vec<String> {
    let Some(tools) = &agent.tools else {
        return vec![t!("agents.all_tools").into_owned()];
    };
    let mut names: Vec<String> = Vec::new();
    for tool in tools {
        let name = match &tool[..] {
            "Read" => t!("agents.tool_read").into_owned(),
            "Grep" | "Glob" => t!("agents.tool_search").into_owned(),
            "Edit" | "Write" => t!("agents.tool_edit").into_owned(),
            "Bash" => t!("agents.tool_run").into_owned(),
            _ => tool.clone(),
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

fn chip(ui: &mut Ui, text: &str) {
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, colors().control_line))
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(9, 3))
        .show(ui, |ui| ui.label(style::strong(text)));
}

/// Qué podrá hacer, más allá de leer.
pub fn marks(ui: &mut Ui, marks: &subagents::Marks) {
    if *marks == subagents::Marks::default() {
        review::mark(ui, colors().ok, t!("agents.only_looks"), "");
        return;
    }
    for (is_on, text) in [
        (marks.writes, t!("agents.writes")),
        (marks.commands, t!("agents.runs_commands")),
        (marks.mcp, t!("agents.uses_mcp")),
        (marks.hooks, t!("panel.brings_hooks")),
    ] {
        if is_on {
            review::mark(ui, colors().warn, text, "");
        }
    }
    if let Some(mode) = &marks.permission_mode {
        review::mark(ui, colors().warn, t!("agents.asks_mode"), mode);
        ui.label(if mode == "bypassPermissions" {
            t!("agents.bypass_note")
        } else {
            t!("agents.mode_note")
        });
    }
}
