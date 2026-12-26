//! «Configurar»: los ajustes, las instrucciones y las herramientas de un workspace.
//!
//! El panel no guarda nada por su cuenta: muestra lo que hay en los archivos del workspace, que
//! también cambian Claude o un editor, y escribe solo lo que la persona guarda.

mod attribution;
mod files;
mod instructions;
mod permissions;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, Context, Frame, Key, KeyboardShortcut, Layout, Margin, Modifiers, Ui,
};
use rust_i18n::t;
use serde_json::Value;

use crate::claude_settings::EditError;
use crate::style;
use crate::theme::colors;
use attribution::Attribution;
use files::Files;
use instructions::Instructions;
use permissions::Permissions;

/// Cada cuánto se miran los archivos, por si cambiaron fuera del panel.
const REFRESH_EVERY: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Attribution,
    Permissions,
    Instructions,
}

impl Section {
    const ALL: [Self; 3] = [Self::Attribution, Self::Permissions, Self::Instructions];

    fn name(self) -> String {
        match self {
            Self::Attribution => t!("panel.attribution"),
            Self::Permissions => t!("panel.permissions"),
            Self::Instructions => t!("panel.instructions"),
        }
        .into_owned()
    }
}

/// Lo que el panel le pide a la app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Close,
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
}

pub struct Panel {
    root: PathBuf,
    name: String,
    section: Section,
    files: Files,
    read_at: Instant,
    attribution: Attribution,
    permissions: Permissions,
    instructions: Instructions,
    note: Option<Note>,
    /// Lo que un ajuste tiene ahora en disco, cuando cambió lo mismo que se editó.
    conflict: Option<Option<Value>>,
    /// Pidió cerrar con cambios sin guardar.
    leaving: bool,
    /// Deja el foco en la sección abierta.
    focus: bool,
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
            attribution: Attribution::default(),
            permissions: Permissions::default(),
            instructions: Instructions::default(),
            note: None,
            conflict: None,
            leaving: false,
            focus: true,
        };
        panel.reload_settings();
        panel.instructions.refresh(root);
        panel
    }

    /// Descarta lo editado en los ajustes y muestra lo que hay en disco.
    fn reload_settings(&mut self) {
        self.files = Files::read(&self.root);
        self.attribution.load(&self.files);
        self.permissions.load(&self.files);
        self.conflict = None;
    }

    /// Mira si algo cambió en disco. Lo que la persona está editando no se toca.
    fn refresh(&mut self) {
        self.read_at = Instant::now();
        let files = Files::read(&self.root);
        if files != self.files {
            self.files = files;
            if !self.attribution.is_dirty() {
                self.attribution.load(&self.files);
            }
            if !self.permissions.is_dirty() {
                self.permissions.load(&self.files);
            }
        }
        self.instructions.refresh(&self.root);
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
            Section::Attribution => self.attribution.is_dirty(),
            Section::Permissions => self.permissions.is_dirty(),
            Section::Instructions => self.instructions.is_dirty(),
        }
    }

    /// Pregunta antes de cerrar si hay cambios. Devuelve si ya se puede.
    pub fn ask_to_close(&mut self) -> bool {
        self.leaving = !self.unsaved().is_empty();
        !self.leaving
    }

    fn discard(&mut self) {
        match self.section {
            Section::Attribution => self.attribution.load(&self.files),
            Section::Permissions => self.permissions.load(&self.files),
            Section::Instructions => self.instructions.discard(),
        }
        self.note = None;
        self.conflict = None;
    }

    /// Guarda una sección. `false` si no se pudo, y la nota o el conflicto dice por qué.
    fn save(&mut self, section: Section, force: bool) -> bool {
        self.note = None;
        self.conflict = None;
        let result = match section {
            Section::Attribution => self.attribution.save(&self.root, force).map(|()| None),
            Section::Permissions => self.permissions.save(&self.root, force),
            Section::Instructions => match self.instructions.save() {
                Ok(true) => Ok(None),
                Ok(false) => return false,
                Err(err) => Err(EditError::Failed(err)),
            },
        };
        match result {
            Ok(warning) => {
                self.files = Files::read(&self.root);
                match section {
                    Section::Attribution => self.attribution.load(&self.files),
                    Section::Permissions => self.permissions.load(&self.files),
                    Section::Instructions => {}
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
                self.conflict = Some(value);
                false
            }
            Err(EditError::Failed(err)) => {
                self.section = section;
                self.note = Some(Note::error(t!("panel.not_saved"), err));
                false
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
                if self.header(ui) && self.ask_to_close() {
                    request = Some(Request::Close);
                }
                ui.separator();
                ui.add_space(8.0);
                self.body(ui);
            });
        if self.leaving_dialog(ui.ctx()) {
            request = Some(Request::Close);
        }
        request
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
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for section in Section::ALL {
                let mut name = section.name();
                if self.is_dirty(section) {
                    name.push_str(" •");
                }
                let tab = ui.selectable_label(section == self.section, style::strong(name));
                if section == self.section && std::mem::take(&mut self.focus) {
                    tab.request_focus();
                }
                if tab.clicked() && section != self.section {
                    self.section = section;
                    self.note = None;
                    self.conflict = None;
                }
            }
        });
        let typing = ui.ctx().egui_wants_keyboard_input();
        let escape = !typing && !self.leaving && ui.input(|input| input.key_pressed(Key::Escape));
        back || escape
    }

    fn body(&mut self, ui: &mut Ui) {
        self.notes(ui);
        let has_footer = true;
        if has_footer {
            egui::Panel::bottom("guardar")
                .show_separator_line(false)
                .frame(Frame::new().inner_margin(Margin {
                    top: 12,
                    ..Margin::ZERO
                }))
                .show(ui, |ui| self.footer(ui));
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
            section => {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match section {
                        Section::Attribution => {
                            ui.set_max_width(640.0);
                            self.attribution(ui);
                        }
                        Section::Permissions => self.permissions.show(ui),
                        Section::Instructions => {}
                    });
            }
        }
    }

    fn attribution(&mut self, ui: &mut Ui) {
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
        self.attribution.show(ui);
    }

    fn notes(&mut self, ui: &mut Ui) {
        if let Some((path, err)) = &self.files.problem
            && self.section != Section::Instructions
        {
            let title = t!("panel.bad_settings", file = path.display());
            style::notice(ui, colors().error, title, err.clone(), &[]);
            ui.add_space(12.0);
        }
        if let Some(value) = self.conflict.clone() {
            let now = value.map_or_else(
                || t!("panel.no_value").into_owned(),
                |value| value.to_string(),
            );
            let detail = t!("panel.setting_now", value = now);
            let (mine, file) = (t!("panel.keep_mine"), t!("panel.keep_file"));
            let title = t!("panel.setting_changed");
            match style::notice(ui, colors().warn, title, detail, &[&mine, &file]) {
                Some(0) => {
                    self.save(self.section, true);
                }
                Some(_) => {
                    self.conflict = None;
                    self.files = Files::read(&self.root);
                    self.discard();
                }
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
        let is_broken = self.files.problem.is_some() && self.section != Section::Instructions;
        let ready = self.is_dirty(self.section) && !is_broken && self.conflict.is_none();
        let keys = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        let by_key = ready && ui.input_mut(|input| input.consume_shortcut(&keys));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
    fn leaving_dialog(&mut self, ctx: &Context) -> bool {
        if !self.leaving {
            return false;
        }
        let unsaved = self.unsaved();
        let names: Vec<_> = unsaved.iter().map(|section| section.name()).collect();
        let mut leave = false;
        let modal = style::modal(ctx, "sin guardar", 440.0, |ui| {
            style::title(ui, t!("panel.unsaved"));
            ui.label(t!("panel.unsaved_detail", places = names.join(", ")));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if style::danger(ui, t!("panel.close_without_saving")).clicked() {
                    leave = true;
                }
                if style::secondary(ui, t!("panel.keep_editing")).clicked() {
                    self.leaving = false;
                }
                if style::primary(ui, true, t!("panel.save_and_close")).clicked() {
                    self.leaving = false;
                    leave = unsaved.iter().all(|section| self.save(*section, false));
                }
            });
        });
        if modal.should_close() {
            self.leaving = false;
        }
        leave
    }
}
