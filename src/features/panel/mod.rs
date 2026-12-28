//! «Configurar»: los ajustes, las instrucciones y las herramientas de un workspace.
//!
//! El panel no guarda nada por su cuenta: muestra lo que hay en los archivos del workspace, que
//! también cambian Claude o un editor, y escribe solo lo que la persona guarda.

mod agents;
mod attribution;
mod broken;
mod checks;
mod instructions;
mod permissions;
mod review;
mod rules;
mod scripts;
mod sdd;
mod skills;
mod studio;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, Context, Frame, Key, KeyboardShortcut, Layout, Margin, Memory, Modifiers,
    Ui,
};
use rust_i18n::t;
use serde_json::Value;

use crate::core::checks::Checks;
use crate::core::claude_settings::EditError;
use crate::core::rules::Rules;
use crate::core::scripts::{Reviewed, mark_reviewed};
use crate::core::settings_files::Files;
use crate::services::draft::Goal;
use crate::services::guard::Guard;
use crate::services::tools::Tools;
use crate::ui::style;
use crate::ui::theme::colors;
use agents::Agents;
use checks::ChecksSection;
use instructions::Instructions;
use permissions::Permissions;
use rules::{Failure, RulesSection};
use scripts::Scripts;
use sdd::SddSection;
use skills::Skills;
use studio::{Outcome, Studio, Suggestions};

pub use sdd::state_name;

/// Cada cuánto se miran los archivos, por si cambiaron fuera del panel.
const REFRESH_EVERY: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Rules,
    Checks,
    Permissions,
    Instructions,
    Skills,
    Agents,
    Scripts,
    Sdd,
    Suggestions,
}

impl Section {
    const ALL: [Self; 9] = [
        Self::Rules,
        Self::Checks,
        Self::Permissions,
        Self::Instructions,
        Self::Skills,
        Self::Agents,
        Self::Scripts,
        Self::Sdd,
        Self::Suggestions,
    ];

    /// Se edita y después se guarda. Las demás aplican cada acción al momento.
    fn name(self) -> String {
        match self {
            Self::Rules => t!("rules.title"),
            Self::Checks => t!("checks.title"),
            Self::Permissions => t!("panel.permissions"),
            Self::Instructions => t!("panel.instructions"),
            Self::Skills => t!("panel.skills"),
            Self::Agents => t!("panel.agents"),
            Self::Scripts => t!("panel.scripts"),
            Self::Sdd => t!("panel.sdd"),
            Self::Suggestions => t!("panel.suggestions"),
        }
        .into_owned()
    }
}

/// Lo que el panel le pide a la app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Close,
    /// Elegir una carpeta, con este título. La respuesta llega por `Panel::picked`.
    PickFolder(String),
    /// Elegir un archivo de alguno de estos tipos.
    PickFile(String, &'static [&'static str]),
    /// Abrir un archivo en el editor de la persona.
    Edit(PathBuf),
    /// Correr algo en una pestaña, en la raíz del workspace.
    Run {
        label: String,
        argv: Vec<String>,
    },
    /// Una sesión de Claude en la raíz, con este pedido escrito y sin enviar.
    Claude(String),
    /// El asistente quiere abrirse en un workspace con reglas: avisa con `allow_assistant`.
    Assistant,
}

/// Lo que el panel toma de la app.
pub struct Host<'a> {
    pub tools: &'a Tools,
    pub guard: &'a Guard,
    /// Los repos del workspace, por su carpeta.
    pub repos: &'a [String],
    /// Qué scripts revisó la persona en este computador.
    pub reviewed: &'a mut Reviewed,
}

/// Lo que usa cada sección mientras se dibuja.
struct Cx<'a> {
    root: &'a Path,
    tools: &'a Tools,
    guard: &'a Guard,
    assistant: &'a mut Assistant,
    repos: &'a [String],
    reviewed: &'a mut Reviewed,
    request: &'a mut Option<Request>,
    note: &'a mut Option<Note>,
    go_to: &'a mut Option<Section>,
    /// Definir algo conversando con Claude.
    studio: &'a mut Option<Studio>,
}

impl Cx<'_> {
    /// Abre la conversación para crear algo, o para cambiar algo que ya existe.
    fn talk(&mut self, goal: Goal, existing: Option<&str>) {
        *self.note = None;
        *self.studio = Some(Studio::open(goal, existing.map(str::to_owned)));
    }

    /// Cuenta cómo terminó algo que se guardó al momento.
    fn saved(&mut self, result: Result<Option<String>, String>) {
        *self.note = Some(match result {
            Ok(warning) => Note::saved(warning.map_or(t!("panel.applies_later"), Into::into)),
            Err(err) => Note::error(t!("panel.not_saved"), err),
        });
    }

    /// Lo que se escribió aquí ya está revisado.
    fn wrote(&mut self, script: &Path, code: &str) {
        mark_reviewed(self.reviewed, script, code);
        *self.note = Some(Note::saved(""));
    }
}

/// Lo que el asistente iba a abrir.
enum Held {
    /// Una conversación nueva, con este pedido.
    Start(String),
    /// La que se cerró, con algo más que pedirle si lo hay.
    Retry(Option<String>),
    /// Las sugerencias: cómo se muestra el pedido, y el pedido.
    Suggest { asked: String, prompt: String },
}

/// Con reglas, el asistente espera a que la app revise Git.
#[derive(Default)]
struct Assistant {
    held: Option<Held>,
    allowed: bool,
}

impl Cx<'_> {
    /// Recibe lo que la persona acaba de pedir, si pidió algo, y responde lo que ya se puede abrir.
    fn assist(&mut self, asked: Option<Held>) -> Option<Held> {
        if let Some(asked) = asked {
            if !self.guard.has_rules(self.root) {
                return Some(asked);
            }
            self.assistant.held = Some(asked);
            self.assistant.allowed = false;
            *self.request = Some(Request::Assistant);
        } else if std::mem::take(&mut self.assistant.allowed) {
            return self.assistant.held.take();
        }
        None
    }
}

/// Algo que decir después de una acción.
struct Note {
    color: Color32,
    title: String,
    detail: String,
}

impl Note {
    fn error(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            color: colors().error,
            title: title.into(),
            detail: detail.into(),
        }
    }

    fn warning(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            color: colors().warn,
            ..Self::error(title, detail)
        }
    }

    fn saved(detail: impl Into<String>) -> Self {
        Self {
            color: colors().ok,
            ..Self::error(t!("panel.saved"), detail)
        }
    }
}

enum Conflict {
    /// Lo que ese ajuste dice ahora.
    Setting(Option<Value>),
    /// Cómo cambiaron las reglas, en palabras, y lo que dicen ahora.
    Rules {
        changes: Vec<String>,
        disk: Box<Rules>,
    },
    /// Cómo quedaron las verificaciones de lo que cambió, y el archivo que lo dice.
    Checks {
        changes: Vec<String>,
        disk: Box<Checks>,
    },
}

pub struct Panel {
    root: PathBuf,
    name: String,
    section: Section,
    files: Files,
    read_at: Instant,
    rules: RulesSection,
    checks: ChecksSection,
    permissions: Permissions,
    instructions: Instructions,
    skills: Skills,
    agents: Agents,
    scripts: Scripts,
    sdd: SddSection,
    suggestions: Suggestions,
    studio: Option<Studio>,
    assistant: Assistant,
    note: Option<Note>,
    /// Lo que cambió en disco, cuando es lo mismo que se editó.
    conflict: Option<Conflict>,
    /// Pidió cerrar con cambios sin guardar.
    leaving: bool,
    /// Lo que además cierra el panel y espera que se resuelva lo no guardado.
    then: Option<Request>,
    /// Deja el foco en la sección abierta.
    focus: bool,
    /// Lo último que tuvo el foco fuera de una ventana.
    focused: Option<egui::Id>,
    had_dialog: bool,
}

impl Panel {
    pub fn open(root: &Path, section: Section) -> Self {
        let mut panel = Self {
            root: root.to_owned(),
            name: root
                .file_name()
                .unwrap_or(root.as_os_str())
                .to_string_lossy()
                .into_owned(),
            section,
            files: Files::default(),
            read_at: Instant::now(),
            rules: RulesSection::default(),
            checks: ChecksSection::default(),
            permissions: Permissions::default(),
            instructions: Instructions::default(),
            skills: Skills::default(),
            agents: Agents::default(),
            scripts: Scripts::default(),
            sdd: SddSection::default(),
            suggestions: Suggestions::default(),
            studio: None,
            assistant: Assistant::default(),
            note: None,
            conflict: None,
            leaving: false,
            then: None,
            focus: true,
            focused: None,
            had_dialog: false,
        };
        panel.reload_settings();
        panel.refresh();
        panel
    }

    /// Si hay un cambio de las reglas por aceptar. `None` mientras no se han leído.
    pub fn rules_pending(&self) -> Option<bool> {
        self.rules.is_pending()
    }

    /// Si el workspace pasó a tener reglas desde la última vez que se preguntó.
    pub fn take_rules_turned_on(&mut self) -> bool {
        self.rules.take_turned_on()
    }

    /// Si desde la última vez que se preguntó se guardaron o se aceptaron verificaciones.
    pub fn take_checks_written(&mut self) -> bool {
        self.checks.take_written()
    }

    /// El asistente ya se puede abrir.
    pub fn allow_assistant(&mut self) {
        self.assistant.allowed = true;
    }

    /// Lo que la persona eligió después de pedir una carpeta o un archivo.
    pub fn picked(&mut self, path: Option<PathBuf>) {
        let Some(path) = path else { return };
        let done = match self.section {
            Section::Agents => self.agents.picked(&path),
            Section::Scripts => self.scripts.picked(&path),
            _ => self.skills.picked(&self.root, &path),
        };
        self.note = done
            .err()
            .map(|err| Note::error(t!("panel.cannot_load"), err));
    }

    /// Descarta lo editado en los ajustes y muestra lo que hay en disco.
    fn reload_settings(&mut self) {
        self.files = Files::read(&self.root);
        self.rules.attribution.load(&self.files);
        self.permissions.load(&self.files);
        self.conflict = None;
    }

    /// Mira si algo cambió en disco. Lo que la persona está editando no se toca.
    fn refresh(&mut self) {
        self.read_at = Instant::now();
        let files = Files::read(&self.root);
        if files != self.files {
            self.files = files;
            if !self.rules.attribution.is_dirty() {
                self.rules.attribution.load(&self.files);
            }
            if !self.permissions.is_dirty() {
                self.permissions.load(&self.files);
            }
        }
        self.instructions.refresh(&self.root);
        self.skills.refresh(&self.root);
        self.agents.refresh(&self.root);
        self.scripts.refresh(&self.root);
        self.sdd.refresh(&self.root);
    }

    /// Los archivos con cambios sin guardar.
    fn unsaved(&self) -> Vec<Section> {
        Section::ALL
            .into_iter()
            .filter(|section| self.is_dirty(*section))
            .collect()
    }

    fn is_dirty(&self, section: Section) -> bool {
        match section {
            Section::Rules => self.rules.is_dirty(),
            Section::Checks => self.checks.is_dirty(),
            Section::Permissions => self.permissions.is_dirty(),
            Section::Instructions => self.instructions.is_dirty(),
            Section::Agents => self.agents.is_editing(),
            Section::Scripts => self.scripts.is_editing(),
            Section::Skills | Section::Sdd | Section::Suggestions => false,
        }
    }

    fn has_dialog(&self) -> bool {
        self.leaving
            || self.skills.has_dialog()
            || self.agents.has_dialog()
            || self.scripts.has_dialog()
            || self.sdd.has_dialog()
    }

    /// Pregunta antes de cerrar si hay cambios. Devuelve si ya se puede.
    pub fn ask_to_close(&mut self) -> bool {
        self.then = None;
        self.leaving = self.is_unsaved();
        !self.leaving
    }

    pub fn is_unsaved(&self) -> bool {
        self.has_draft() || !self.unsaved().is_empty()
    }

    /// Hay un borrador que se perdería al cerrar.
    fn has_draft(&self) -> bool {
        self.studio.as_ref().is_some_and(Studio::is_dirty) || self.suggestions.is_dirty()
    }

    /// Está preguntando qué hacer con los cambios sin guardar.
    pub fn is_leaving(&self) -> bool {
        self.leaving
    }

    fn discard(&mut self) {
        match self.section {
            Section::Rules => self.rules.discard(&self.files),
            Section::Checks => self.checks.reload(),
            Section::Permissions => self.permissions.load(&self.files),
            Section::Instructions => self.instructions.discard(),
            _ => {}
        }
        self.note = None;
        self.conflict = None;
    }

    /// Guarda una sección. `false` si no se pudo, y la nota o el conflicto dice por qué.
    fn save(&mut self, section: Section, force: bool) -> bool {
        self.note = None;
        self.conflict = None;
        let result = match section {
            // Las reglas rigen desde el siguiente commit: no hay que abrir otra sesión.
            Section::Rules => match self.rules.save(&self.root) {
                Ok(applies_now) => Ok(applies_now.then(String::new)),
                Err(Failure::Settings(err)) => Err(err),
                Err(Failure::Rules { changes, disk }) => {
                    self.section = section;
                    self.conflict = Some(Conflict::Rules { changes, disk });
                    return false;
                }
            },
            Section::Checks => match self.checks.save() {
                // Lo aceptado rige al momento.
                Ok(()) => Ok(Some(String::new())),
                Err(checks::Failure::Changed { changes, disk }) => {
                    self.section = section;
                    self.conflict = Some(Conflict::Checks { changes, disk });
                    return false;
                }
                Err(checks::Failure::Failed(err)) => Err(EditError::Failed(err)),
            },
            Section::Permissions => self.permissions.save(&self.root, force),
            Section::Instructions => match self.instructions.save() {
                Ok(true) => Ok(None),
                Ok(false) => {
                    self.section = section;
                    return false;
                }
                Err(err) => Err(EditError::Failed(err)),
            },
            // Las demás no tienen nada que guardar aquí.
            _ => Ok(None),
        };
        match result {
            Ok(warning) => {
                self.files = Files::read(&self.root);
                match section {
                    Section::Rules => self.rules.saved(&self.files),
                    Section::Permissions => self.permissions.load(&self.files),
                    _ => {}
                }
                self.note = Some(Note {
                    color: colors().ok,
                    title: t!("panel.saved").into_owned(),
                    detail: warning.unwrap_or_else(|| t!("panel.applies_later").into_owned()),
                });
                true
            }
            Err(EditError::Conflict(value)) => {
                self.section = section;
                self.conflict = Some(Conflict::Setting(value));
                false
            }
            Err(EditError::Failed(err)) => {
                self.section = section;
                self.note = Some(Note::error(t!("panel.not_saved"), err));
                false
            }
        }
    }

    /// La persona deja lo suyo sobre lo que se le mostró, y solo sobre eso.
    fn keep_mine(&mut self) {
        let force = match self.conflict.take() {
            Some(Conflict::Rules { disk, .. }) => {
                self.rules.keep_mine(*disk);
                false
            }
            Some(Conflict::Checks { disk, .. }) => {
                self.checks.keep_mine(*disk);
                false
            }
            Some(Conflict::Setting(shown)) if self.section == Section::Rules => {
                let attribution = &mut self.rules.attribution;
                attribution.keep_mine(&self.root, shown.as_ref());
                false
            }
            _ => true,
        };
        self.save(self.section, force);
    }

    /// Vuelve a leer lo que estaba en conflicto; lo demás que se editó se conserva.
    fn keep_file(&mut self) {
        self.files = Files::read(&self.root);
        self.note = None;
        match self.conflict.take() {
            Some(Conflict::Rules { .. }) => self.rules.reload(),
            Some(Conflict::Checks { disk, .. }) => self.checks.keep_file(&disk),
            Some(Conflict::Setting(_)) if self.section == Section::Rules => {
                self.rules.attribution.load(&self.files);
            }
            _ => self.discard(),
        }
    }

    /// Guarda una sección antes de cerrar, también lo que está abierto en su ventana.
    fn save_before_closing(&mut self, section: Section, reviewed: &mut Reviewed) -> bool {
        match section {
            Section::Agents => self.agents.save_open(&self.root),
            Section::Scripts => self.scripts.save_open(&self.root, reviewed),
            _ => self.save(section, false),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, host: &mut Host<'_>) -> Option<Request> {
        let is_due = self.read_at.elapsed() >= REFRESH_EVERY;
        if is_due {
            self.refresh();
        }
        self.rules.connect(&self.root, host.guard);
        self.checks
            .connect(&self.root, host.guard.accepted_checks());
        ui.ctx().request_repaint_after(REFRESH_EVERY);
        let mut request = None;
        // La conversación llega hasta los bordes.
        let margin = match self.studio {
            Some(_) => Margin::ZERO,
            None => Margin::symmetric(24, 20),
        };
        Frame::new()
            .fill(colors().panel)
            .inner_margin(margin)
            .show(ui, |ui| {
                style::apply(ui);
                ui.set_min_size(ui.available_size());
                if self.studio.is_some() {
                    self.studio(ui, host, &mut request);
                    return;
                }
                if self.section == Section::Checks && self.checks.asks(host.repos) {
                    self.checks_question(ui, host.repos, &mut request);
                    return;
                }
                self.top(ui, &mut request);
                self.body(ui, host, &mut request);
            });
        // Seguir en una sesión también cierra el panel: antes se pregunta por lo no guardado.
        if matches!(request, Some(Request::Claude(_))) && !self.unsaved().is_empty() {
            self.then = request.take();
            self.leaving = true;
        }
        if self.leaving_dialog(ui.ctx(), host.reviewed) {
            request = Some(self.then.take().unwrap_or(Request::Close));
        }
        self.keep_focus(ui.ctx());
        // Al final: lo que se pulsó en este cuadro vale para lo que estaba a la vista.
        if is_due {
            self.rules.refresh();
            self.checks.refresh();
        }
        request
    }

    /// La conversación ocupa el lugar de las secciones hasta que se guarda o se cancela.
    fn studio(&mut self, ui: &mut Ui, host: &mut Host<'_>, request: &mut Option<Request>) {
        let Some(mut studio) = self.studio.take() else {
            return;
        };
        let mut cx = Cx {
            root: &self.root,
            tools: host.tools,
            guard: host.guard,
            assistant: &mut self.assistant,
            repos: host.repos,
            reviewed: host.reviewed,
            request,
            note: &mut self.note,
            go_to: &mut None,
            studio: &mut None,
        };
        match studio.show(ui, &mut cx) {
            Outcome::Open => self.studio = Some(studio),
            Outcome::Closed => {
                self.note = None;
                self.focus = true;
            }
            Outcome::Saved => {
                self.focus = true;
                self.refresh();
            }
        }
    }

    /// Al cerrar una ventana, el foco vuelve adonde estaba al abrirla.
    fn keep_focus(&mut self, ctx: &Context) {
        let is_open = self.has_dialog();
        let focused = ctx.memory(Memory::focused);
        if !is_open && self.had_dialog {
            if let Some(id) = self.focused.take() {
                ctx.memory_mut(|memory| memory.request_focus(id));
            }
        } else if !is_open {
            self.focused = focused;
        }
        self.had_dialog = is_open;
    }

    /// El título, las pestañas y la raya que las separa de la sección.
    fn top(&mut self, ui: &mut Ui, request: &mut Option<Request>) {
        if self.header(ui) && self.ask_to_close() {
            *request = Some(Request::Close);
        }
        style::rule_across(ui);
        ui.add_space(16.0);
    }

    /// Devuelve si pidió volver.
    fn header(&mut self, ui: &mut Ui) -> bool {
        let back = ui
            .horizontal(|ui| {
                let title = t!("panel.title", name = self.name);
                ui.label(style::strong(title).size(22.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    style::secondary(ui, t!("panel.back")).clicked()
                })
                .inner
            })
            .inner;
        ui.add_space(4.0);
        // El nombre de la primera queda bajo el título, no su fondo.
        let mut place = ui.available_rect_before_wrap();
        place.min.x -= 14.0;
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(place));
        row.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for section in Section::ALL {
                let mut name = section.name();
                if self.is_dirty(section) {
                    name.push_str(" •");
                }
                let tab = style::tab(ui, section == self.section, name);
                if section == self.section && std::mem::take(&mut self.focus) {
                    tab.request_focus();
                }
                if tab.clicked() && section != self.section {
                    self.section = section;
                    self.note = None;
                    self.conflict = None;
                    match section {
                        Section::Rules => self.rules.refresh(),
                        Section::Checks => self.checks.refresh(),
                        _ => {}
                    }
                }
            }
        });
        ui.allocate_space(egui::vec2(place.width() - 14.0, row.min_rect().height()));
        let typing = ui.ctx().egui_wants_keyboard_input();
        let escape =
            !typing && !self.has_dialog() && ui.input(|input| input.key_pressed(Key::Escape));
        if escape && self.section == Section::Rules && self.rules.in_exceptions() {
            self.rules.leave_exceptions();
            return back;
        }
        back || escape
    }

    fn body(&mut self, ui: &mut Ui, host: &mut Host<'_>, request: &mut Option<Request>) {
        self.notes(ui, request);
        if self.section == Section::Instructions {
            egui::Panel::bottom("guardar")
                .show_separator_line(false)
                .frame(Frame::new().inner_margin(Margin {
                    top: 12,
                    ..Margin::ZERO
                }))
                .show(ui, |ui| self.footer(ui));
        }
        if self.section == Section::Permissions && self.files.problem.is_some() {
            // Mostrar los ajustes vacíos haría creer que se perdieron.
            return;
        }
        match self.section {
            Section::Instructions => {
                self.instructions.show(ui);
                match self.instructions.settle() {
                    Ok(true) => {
                        self.save(Section::Instructions, false);
                    }
                    Ok(false) => {}
                    Err(err) => self.note = Some(Note::error(t!("panel.not_saved"), err)),
                }
            }
            Section::Rules => self.rules_section(ui, host.repos, request),
            Section::Checks => self.checks_section(ui, host.repos, request),
            Section::Permissions => scroll(ui, |ui| {
                self.permissions.show(ui);
                ui.add_space(12.0);
                self.footer(ui);
            }),
            Section::Suggestions => {
                let is_free = !self.leaving;
                let mut cx = Cx {
                    root: &self.root,
                    tools: host.tools,
                    guard: host.guard,
                    assistant: &mut self.assistant,
                    repos: host.repos,
                    reviewed: host.reviewed,
                    request,
                    note: &mut self.note,
                    go_to: &mut None,
                    studio: &mut None,
                };
                self.suggestions.show(ui, &mut cx, is_free);
            }
            section => {
                let mut go_to = None;
                let mut studio = None;
                let mut cx = Cx {
                    root: &self.root,
                    tools: host.tools,
                    guard: host.guard,
                    assistant: &mut self.assistant,
                    repos: host.repos,
                    reviewed: host.reviewed,
                    request,
                    note: &mut self.note,
                    go_to: &mut go_to,
                    studio: &mut studio,
                };
                let ctx = ui.ctx().clone();
                scroll(ui, |ui| match section {
                    Section::Skills => self.skills.show(ui, &mut cx),
                    Section::Agents => self.agents.show(ui, &mut cx),
                    Section::Scripts => self.scripts.show(ui, &mut cx),
                    _ => self.sdd.show(ui, &mut cx),
                });
                match section {
                    Section::Skills => self.skills.dialogs(&ctx, &mut cx),
                    Section::Agents => self.agents.dialogs(&ctx, &mut cx),
                    Section::Scripts => self.scripts.dialogs(&ctx, &mut cx),
                    _ => self.sdd.dialogs(&ctx, &mut cx),
                }
                if let Some(section) = go_to {
                    self.section = section;
                }
                if studio.is_some() {
                    self.studio = studio;
                }
            }
        }
    }

    fn rules_section(&mut self, ui: &mut Ui, repos: &[String], request: &mut Option<Request>) {
        // Con los ajustes mal escritos, mostrarlos vacíos haría creer que se perdieron.
        let has_settings = self.files.problem.is_none();
        let asked = if self.rules.shows_form() {
            if !has_settings {
                return;
            }
            let mut asked = None;
            scroll(ui, |ui| {
                self.other_attribution(ui);
                asked = self.rules.form(ui, repos);
                ui.add_space(12.0);
                self.footer(ui);
            });
            asked
        } else {
            self.rules.notice(ui)
        };
        match asked {
            Some(rules::Asked::Activate) => {
                let before = self.rules.propose();
                if !self.save(Section::Rules, false) && self.conflict.is_none() {
                    // Sin poder guardarla, la propuesta no queda activada a medias.
                    self.rules.withdraw(before);
                }
            }
            Some(rules::Asked::Open(path)) => *request = Some(Request::Edit(path)),
            Some(rules::Asked::Failed(err)) => {
                self.note = Some(Note::error(t!("panel.not_saved"), err));
            }
            None => {}
        }
    }

    fn checks_section(&mut self, ui: &mut Ui, repos: &[String], request: &mut Option<Request>) {
        if self.checks.shows_form(repos) {
            scroll(ui, |ui| {
                self.checks.form(ui, repos);
                ui.add_space(12.0);
                self.footer(ui);
            });
            return;
        }
        let asked = self.checks.notice(ui);
        self.attend_checks(asked, request);
    }

    /// La pregunta por los comandos, con sus botones fijos. En una ventana baja, el título y las
    /// pestañas se desplazan con la lista: si no, casi no se vería lo que se acepta.
    fn checks_question(&mut self, ui: &mut Ui, repos: &[String], request: &mut Option<Request>) {
        const SHORT: f32 = 600.0;
        let is_short = ui.ctx().content_rect().height() < SHORT;
        if !is_short {
            self.top(ui, request);
            self.notes(ui, request);
        }
        let answer = self.checks.buttons(ui, repos, is_short);
        let area = ui.available_rect_before_wrap();
        let id = egui::Id::unique("lista por aceptar");
        let name = t!("checks.to_accept_list");
        let (focus, delta) = style::scroll_keys(ui, id, area, &name);
        scroll(ui, |ui| {
            if is_short {
                self.top(ui, request);
                self.notes(ui, request);
            }
            self.checks.list(ui, repos);
            if delta != 0.0 {
                ui.scroll_with_delta(egui::vec2(0.0, delta));
            }
        });
        style::focus_ring(ui, area, &focus);
        let asked = answer.and_then(|answer| self.checks.respond(answer));
        self.attend_checks(asked, request);
    }

    fn attend_checks(&mut self, asked: Option<checks::Asked>, request: &mut Option<Request>) {
        match asked {
            Some(checks::Asked::Open(path)) => *request = Some(Request::Edit(path)),
            // El teclado vuelve a la pestaña: la pregunta ya no está.
            Some(checks::Asked::Declined) => self.focus = true,
            Some(checks::Asked::Failed(err)) => {
                self.note = Some(Note::error(t!("panel.not_saved"), err));
            }
            None => {}
        }
    }

    fn other_attribution(&mut self, ui: &mut Ui) {
        if attribution::is_overridden(&self.files) {
            let detail = t!("panel.other_attribution_detail");
            let remove = t!("panel.remove_mine");
            let title = t!("panel.other_attribution");
            if style::notice(ui, colors().warn, title, detail, &[&remove]).is_some() {
                match attribution::remove_mine(&self.root) {
                    Ok(()) => self.refresh(),
                    Err(EditError::Failed(err)) => {
                        self.note = Some(Note::error(t!("panel.not_saved"), err));
                    }
                    Err(EditError::Conflict(_)) => {}
                }
            }
            ui.add_space(12.0);
        }
    }

    fn notes(&mut self, ui: &mut Ui, request: &mut Option<Request>) {
        if let Some((path, err)) = &self.files.problem
            && self.section != Section::Instructions
        {
            let file = path.strip_prefix(&self.root).unwrap_or(path);
            let again = match broken::show(ui, file, path, err) {
                Some(broken::Answer::Open) => {
                    *request = Some(Request::Edit(path.clone()));
                    false
                }
                Some(broken::Answer::ReadAgain) => true,
                None => false,
            };
            ui.add_space(12.0);
            if again {
                self.refresh();
            }
        }
        if let Some(conflict) = &self.conflict {
            let (title, detail) = match conflict {
                Conflict::Setting(value) => {
                    let now = value
                        .as_ref()
                        .map_or_else(|| t!("panel.no_value").into_owned(), Value::to_string);
                    let detail = t!("panel.setting_now", value = now).into_owned();
                    (t!("panel.setting_changed"), detail)
                }
                Conflict::Rules { changes, .. } => {
                    (t!("rules.changed_while_editing"), changes.join("\n"))
                }
                Conflict::Checks { changes, .. } => {
                    (t!("checks.changed_while_editing"), changes.join("\n"))
                }
            };
            let (mine, file) = (t!("panel.keep_mine"), t!("panel.keep_file"));
            match style::notice(ui, colors().warn, title, detail, &[&mine, &file]) {
                Some(0) => self.keep_mine(),
                Some(_) => self.keep_file(),
                None => {}
            }
            ui.add_space(12.0);
        }
        if let Some(note) = &self.note {
            style::notice(ui, note.color, &note.title, &note.detail, &[]);
            ui.add_space(12.0);
        }
    }

    fn footer(&mut self, ui: &mut Ui) {
        // Ni las instrucciones ni las verificaciones están en los ajustes.
        let is_apart = matches!(self.section, Section::Instructions | Section::Checks);
        let is_broken = self.files.problem.is_some() && !is_apart;
        let ready = self.is_dirty(self.section) && !is_broken && self.conflict.is_none();
        let keys = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        let by_key = ready && ui.input_mut(|input| input.consume_shortcut(&keys));
        style::trailing(ui, |ui| {
            if style::primary(ui, ready, t!("panel.save")).clicked() || by_key {
                self.save(self.section, false);
            }
            let discard = ui.add_enabled_ui(self.is_dirty(self.section), |ui| {
                style::secondary(ui, t!("panel.discard")).clicked()
            });
            if discard.inner {
                self.discard();
            }
        });
    }

    /// Devuelve si ya se puede cerrar.
    fn leaving_dialog(&mut self, ctx: &Context, reviewed: &mut Reviewed) -> bool {
        if !self.leaving {
            return false;
        }
        // Quien sigue en una sesión ya decidió dejar el borrador.
        if self.has_draft() && self.then.is_none() {
            match studio::confirm_leaving(ctx) {
                Some(true) => {
                    self.studio = None;
                    self.suggestions.discard();
                }
                Some(false) => self.leaving = false,
                None => {}
            }
            // Puede quedar algo más sin guardar en otra sección.
            return !self.has_draft() && self.unsaved().is_empty();
        }
        let unsaved = self.unsaved();
        let names: Vec<_> = unsaved.iter().map(|section| section.name()).collect();
        let mut leave = false;
        let modal = style::modal(ctx, "sin guardar", 440.0, |ui| {
            style::title(ui, t!("panel.unsaved"));
            ui.label(t!("panel.unsaved_detail", places = names.join(", ")));
            ui.add_space(8.0);
            style::buttons(ui, |ui| {
                if style::primary(ui, true, t!("panel.save_and_close")).clicked() {
                    self.leaving = false;
                    leave = unsaved
                        .iter()
                        .all(|section| self.save_before_closing(*section, reviewed));
                    // Lo que no se pudo guardar se ve en el panel, no detrás de la conversación.
                    if !leave && self.then.is_some() {
                        self.studio = None;
                    }
                }
                if style::secondary(ui, t!("panel.keep_editing")).clicked() {
                    self.leaving = false;
                }
                if style::danger(ui, t!("panel.close_without_saving")).clicked() {
                    leave = true;
                }
            });
        });
        if modal.should_close() {
            self.leaving = false;
        }
        if !self.leaving && !leave {
            self.then = None;
        }
        leave
    }
}

/// El pie de una pregunta por un cambio hecho fuera de aquí: una nota a la izquierda y las dos
/// respuestas. Responde `true` si se aceptó.
fn answers(
    ui: &mut Ui,
    id: &str,
    note: Option<String>,
    reject: Option<String>,
    (accept, is_ready): (String, bool),
    focus_reject: bool,
) -> Option<bool> {
    let mut answer = None;
    egui::Panel::bottom(egui::Id::unique(id))
        .show_separator_line(false)
        .frame(Frame::new())
        .show(ui, |ui| {
            style::rule_across(ui);
            ui.add_space(8.0);
            let buttons = [reject.as_deref(), Some(&*accept)];
            let buttons: Vec<_> = buttons.into_iter().flatten().collect();
            let room = style::width_of(ui, &buttons);
            style::entry(
                ui,
                room,
                |ui| {
                    if let Some(note) = note {
                        ui.label(note);
                    }
                },
                |ui| {
                    if let Some(reject) = reject {
                        let button = style::secondary(ui, reject);
                        if focus_reject {
                            button.request_focus();
                        }
                        if button.clicked() {
                            answer = Some(false);
                        }
                    }
                    if style::primary(ui, is_ready, accept).clicked() {
                        answer = Some(true);
                    }
                },
            );
        });
    answer
}

fn scroll(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, content);
}
