//! Las specs del workspace, agrupadas por estado. Solo se leen: las mueve y las cambia la skill
//! que dirige SDD.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{
    self, Align, CornerRadius, Frame, Key, Label, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, Ui, UiBuilder,
};
use rust_i18n::t;

use crate::core::dates;
use crate::core::sdd::{self, DEFAULT, Sdd, Spec, Specs};
use crate::features::panel::state_name;
use crate::ui::markdown;
use crate::ui::style;
use crate::ui::theme::colors;

/// Entre las partes de la pantalla.
const GAP: f32 = 14.0;
const REFRESH_EVERY: Duration = Duration::from_secs(2);
/// Lo que la skill incluida entiende para ordenar las specs sueltas.
const ORGANIZE: &str = "/spec-driven organize";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Close,
    /// Abrir Claude en la raíz con este pedido escrito, sin enviarlo.
    Claude(String),
    /// Abrir un archivo en el programa que la persona usa para editarlo.
    Edit(PathBuf),
    /// Ir a la sección de SDD del panel.
    Sdd,
}

pub struct SpecsView {
    root: PathBuf,
    sdd: Sdd,
    specs: Specs,
    read_at: Instant,
    open: Option<Open>,
    focus: bool,
}

/// La spec que se está leyendo.
struct Open {
    folder: PathBuf,
    title: String,
    status: Option<String>,
    /// Sus archivos, con lo que dicen.
    pages: Vec<(PathBuf, String)>,
    page: usize,
}

impl SpecsView {
    pub fn open(root: &Path) -> Self {
        let mut view = Self {
            root: root.to_owned(),
            sdd: Sdd::default(),
            specs: Specs::default(),
            read_at: Instant::now(),
            open: None,
            focus: true,
        };
        view.refresh();
        view
    }

    fn refresh(&mut self) {
        self.read_at = Instant::now();
        self.sdd = sdd::read(&self.root);
        self.specs = sdd::specs(&self.root, &self.sdd.folders);
        if let Some(open) = &mut self.open {
            let page = open.page;
            // Si la skill la movió a otro estado, se sigue leyendo desde ahí.
            let slug = open.folder.file_name().unwrap_or_default().to_owned();
            let all = self.specs.by_state.iter().flat_map(|(_, specs)| specs);
            let found = all
                .chain(&self.specs.unsorted)
                .find(|spec| spec.folder == open.folder || spec.slug.as_str() == slug);
            match found {
                Some(spec) => {
                    *open = Open::read(spec);
                    open.page = page.min(open.pages.len().saturating_sub(1));
                }
                None => self.open = None,
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui) -> Option<Request> {
        if self.read_at.elapsed() >= REFRESH_EVERY {
            self.refresh();
        }
        ui.ctx().request_repaint_after(REFRESH_EVERY);
        let mut request = None;
        Frame::new()
            .fill(colors().panel)
            .inner_margin(Margin::symmetric(24, 20))
            .show(ui, |ui| {
                style::apply(ui);
                ui.set_min_size(ui.available_size());
                let escape = !ui.ctx().egui_wants_keyboard_input()
                    && ui.input(|input| input.key_pressed(Key::Escape));
                if self.open.is_some() {
                    self.detail(ui, escape, &mut request);
                } else {
                    self.board(ui, &mut request);
                    if escape {
                        request = Some(Request::Close);
                    }
                }
            });
        request
    }

    fn board(&mut self, ui: &mut Ui, request: &mut Option<Request>) {
        let mut all = self.specs.by_state.iter().map(|(_, specs)| specs.len());
        let is_empty = self.specs.unsorted.is_empty() && all.all(|count| count == 0);
        let new = t!("specs.new");
        let room = style::width_of(ui, &[&new]);
        let title = |ui: &mut Ui| {
            ui.label(style::strong(t!("specs.title")).size(26.0));
            if is_empty {
                ui.label(t!("specs.none"));
            }
        };
        style::entry(ui, room, title, |ui| {
            let new = style::primary(ui, true, &*new);
            if std::mem::take(&mut self.focus) {
                new.request_focus();
            }
            if new.clicked() {
                *request = Some(match self.sdd.on {
                    true => Request::Claude(format!("/{} ", self.sdd.skill)),
                    false => Request::Sdd,
                });
            }
        });
        ui.add_space(GAP);
        if let Some(problem) = &self.sdd.problem {
            let title = t!("panel.bad_settings", file = ".claude/sdd.json");
            style::notice(ui, colors().error, title, problem.clone(), &[]);
            ui.add_space(GAP);
        } else if !self.sdd.on {
            let border = Frame::new()
                .stroke(Stroke::new(1.0, colors().control_line))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(16, 12));
            border.show(ui, |ui| {
                let turn_on = t!("specs.turn_on");
                let room = style::width_of(ui, &[&turn_on]);
                let title = |ui: &mut Ui| {
                    ui.label(style::strong(t!("specs.sdd_off")));
                };
                if style::entry(ui, room, title, |ui| style::secondary(ui, &*turn_on)).clicked() {
                    *request = Some(Request::Sdd);
                }
            });
            ui.add_space(GAP);
        }
        // Con SDD apagado, que falten es lo normal.
        let missing = self.specs.missing.iter().filter(|_| self.sdd.on);
        for folder in missing {
            let text = t!("specs.missing_folder", folder = folder.display());
            ui.colored_label(colors().warn, text);
        }
        let mut chosen = None;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.unsorted(ui, request, &mut chosen);
                let columns = if ui.available_width() > 720.0 { 3 } else { 1 };
                ui.spacing_mut().item_spacing.x = 20.0;
                ui.columns(columns, |uis| {
                    for (index, (state, specs)) in self.specs.by_state.iter().enumerate() {
                        let ui = &mut uis[index % columns];
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let folder = self.sdd.folders.iter().find(|(other, _)| other == state);
                        let folder = folder.map(|(_, path)| path.display().to_string());
                        ui.horizontal(|ui| {
                            style::heading(ui, state_name(*state));
                            ui.label(specs.len().to_string());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let folder = match folder {
                                    Some(folder) => RichText::new(folder).monospace().size(13.0),
                                    None => RichText::new(t!("sdd.no_folder")),
                                };
                                ui.add(Label::new(folder).truncate());
                            });
                        });
                        ui.add_space(6.0);
                        for spec in specs {
                            if tile(ui, spec, "").clicked() {
                                chosen = Some(spec.clone());
                            }
                            ui.add_space(6.0);
                        }
                        if specs.is_empty() {
                            style::blank(ui, |ui| {
                                ui.label(match state {
                                    sdd::State::Backlog => t!("specs.empty_backlog"),
                                    sdd::State::InProgress => t!("specs.empty_in_progress"),
                                    sdd::State::Archive => t!("specs.empty_archive"),
                                });
                            });
                        }
                        ui.add_space(20.0);
                    }
                });
            });
        if let Some(spec) = chosen {
            self.open = Some(Open::read(&spec));
            self.focus = true;
        }
    }

    /// Las que no están en la carpeta de ningún estado, con el motivo.
    fn unsorted(&self, ui: &mut Ui, request: &mut Option<Request>, chosen: &mut Option<Spec>) {
        if self.specs.unsorted.is_empty() {
            return;
        }
        let border = Frame::new()
            .stroke(Stroke::new(1.0, colors().warn))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(16));
        border.show(ui, |ui| {
            ui.set_width(ui.available_width());
            if self.sdd.skill == DEFAULT {
                style::trailing(ui, |ui| {
                    if style::primary(ui, true, t!("specs.open_claude")).clicked() {
                        *request = Some(Request::Claude(ORGANIZE.to_owned()));
                    }
                    if style::secondary(ui, t!("specs.copy")).clicked() {
                        ui.ctx().copy_text(ORGANIZE.to_owned());
                    }
                    let code = Frame::new()
                        .fill(colors().card)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(10, 7));
                    code.show(ui, |ui| {
                        ui.label(RichText::new(ORGANIZE).monospace().size(13.0));
                    });
                    ui.label(t!("specs.ask_to_organize"));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        style::heading(ui, t!("specs.unsorted"));
                    });
                });
            } else {
                style::heading(ui, t!("specs.unsorted"));
            }
            ui.add_space(6.0);
            let count = self.specs.unsorted.len();
            let columns = ((ui.available_width() + 10.0) / 250.0) as usize;
            let columns = columns.clamp(1, count.max(1));
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.columns(columns, |uis| {
                for (index, spec) in self.specs.unsorted.iter().enumerate() {
                    let ui = &mut uis[index % columns];
                    let reason = if self.sdd.problem.is_some() {
                        t!("specs.unknown_folders")
                    } else {
                        t!("specs.loose")
                    };
                    if tile(ui, spec, &reason).clicked() {
                        *chosen = Some(spec.clone());
                    }
                    ui.add_space(4.0);
                }
            });
        });
        ui.add_space(GAP);
    }

    fn detail(&mut self, ui: &mut Ui, escape: bool, request: &mut Option<Request>) {
        let Some(open) = &mut self.open else { return };
        let mut back = escape;
        let folder = open.folder.strip_prefix(&self.root).unwrap_or(&open.folder);
        let (edit, next) = (t!("specs.edit"), t!("specs.continue"));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let button = style::back(ui, &t!("specs.back"));
            if std::mem::take(&mut self.focus) {
                button.request_focus();
            }
            back |= button.clicked();
            let title = |ui: &mut Ui| {
                ui.label(style::strong(&open.title).size(26.0));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if let Some(status) = &open.status {
                        ui.colored_label(status_color(status), status);
                    }
                    let place = folder.parent().unwrap_or(folder).display();
                    ui.label(t!("specs.in_folder", folder = place));
                });
            };
            let room = style::width_of(ui, &[&edit, &next]);
            style::entry(ui, room, title, |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if let Some((path, _)) = open.pages.get(open.page)
                    && style::secondary(ui, &*edit).clicked()
                {
                    *request = Some(Request::Edit(path.clone()));
                }
                if style::primary(ui, true, &*next).clicked() {
                    let ask = t!("specs.continue_prompt", folder = folder.display());
                    *request = Some(Request::Claude(ask.into_owned()));
                }
            });
        });
        ui.add_space(8.0);
        if open.pages.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (index, (path, _)) in open.pages.iter().enumerate() {
                    if style::tab(ui, index == open.page, page_name(path)).clicked() {
                        open.page = index;
                    }
                }
            });
        }
        style::rule_across(ui);
        ui.add_space(12.0);
        match open.pages.get(open.page) {
            Some((path, text)) => {
                ScrollArea::vertical()
                    .id_salt(path)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(820.0);
                        markdown::show(ui, text);
                    });
            }
            None => {
                ui.label(t!("specs.no_files"));
            }
        }
        if back {
            self.open = None;
            self.focus = true;
        }
    }
}

impl Open {
    fn read(spec: &Spec) -> Self {
        let pages = ["spec.md", "scope.md", "plan.md", "tasks.md"]
            .iter()
            .map(|name| spec.folder.join(name))
            .filter_map(|path| Some((path.clone(), fs::read_to_string(path).ok()?)))
            .collect();
        Self {
            folder: spec.folder.clone(),
            title: spec.title.clone().unwrap_or_else(|| spec.slug.clone()),
            status: spec.status.clone(),
            pages,
            page: 0,
        }
    }
}

fn page_name(path: &Path) -> String {
    match path.file_stem().and_then(|name| name.to_str()) {
        Some("spec") => t!("specs.spec"),
        Some("plan") => t!("specs.plan"),
        Some("tasks") => t!("specs.tasks"),
        _ => t!("specs.scope"),
    }
    .into_owned()
}

/// Una spec en la lista. `reason` dice por qué no se pudo ubicar.
fn tile(ui: &mut Ui, spec: &Spec, reason: &str) -> egui::Response {
    let name = spec.title.clone().unwrap_or_else(|| spec.slug.clone());
    let id = ui.scope_id().with(&spec.folder);
    let sense = UiBuilder::new().id_salt(id).sense(Sense::click());
    let response = ui
        .scope_builder(sense, |ui| {
            let response = ui.response();
            let line = if response.hovered() || response.has_focus() {
                colors().accent
            } else {
                colors().line
            };
            Frame::new()
                .fill(colors().card)
                .stroke(Stroke::new(1.0, line))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.style_mut().interaction.selectable_labels = false;
                    ui.label(style::strong(name.clone()).size(16.0));
                    ui.label(RichText::new(&spec.slug).monospace().size(13.0));
                    ui.horizontal(|ui| {
                        if spec.is_scope {
                            ui.label(t!("specs.divided"));
                        } else if let Some(status) = &spec.status {
                            ui.colored_label(status_color(status), status);
                        } else {
                            ui.label(t!("specs.no_status"));
                        }
                        if let Some(changed) = spec.changed {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(day(changed));
                            });
                        }
                    });
                    if !spec.is_scope && !spec.has_spec {
                        ui.colored_label(colors().warn, t!("specs.no_spec_file"));
                    }
                    if spec.repeated {
                        ui.colored_label(colors().warn, t!("specs.repeated"));
                    }
                    if !reason.is_empty() {
                        ui.label(reason);
                    }
                });
        })
        .response;
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, name.clone())
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

/// El estado escrito en la spec. Si no es uno conocido, sin color.
fn status_color(status: &str) -> egui::Color32 {
    match status.split_whitespace().next().unwrap_or_default() {
        "approved" | "implemented" => colors().ok,
        "in-review" | "pending" => colors().warn,
        _ => colors().text,
    }
}

fn day(time: SystemTime) -> String {
    let since = time.duration_since(SystemTime::UNIX_EPOCH);
    dates::day(since.unwrap_or_default().as_secs(), dates::now())
}
