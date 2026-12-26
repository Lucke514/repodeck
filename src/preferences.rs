//! Lo que la persona deja a su gusto: idioma, tema y carpeta para sus workspaces.

use std::path::PathBuf;

use eframe::Storage;
use eframe::egui::{self, Context, Ui};
use rust_i18n::t;

use crate::theme::{self, Theme};
use crate::{i18n, place, style};

const LANGUAGE_KEY: &str = "language";
const THEME_KEY: &str = "theme";
const FOLDER_KEY: &str = "workspaces_folder";
pub const KEYS: [&str; 3] = [LANGUAGE_KEY, THEME_KEY, FOLDER_KEY];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    /// Sin elección, la app sigue al sistema.
    language: Option<String>,
    /// Sin elección, Darcula.
    theme: Option<Theme>,
    /// Como la escribió la persona. Sin elección, `~/workspaces`.
    folder: Option<String>,
}

impl Preferences {
    /// Lo guardado. Lo que no se entienda cuenta como no elegido.
    pub fn load(storage: Option<&dyn Storage>) -> Self {
        let get = |key| storage.and_then(|storage| eframe::get_value::<String>(storage, key));
        Self {
            language: get(LANGUAGE_KEY),
            theme: get(THEME_KEY).and_then(|name| Theme::named(&name)),
            folder: get(FOLDER_KEY),
        }
    }

    pub fn save(&self, storage: &mut dyn Storage) {
        let theme = self.theme.map(|theme| theme.name().to_owned());
        for (key, value) in [
            (LANGUAGE_KEY, &self.language),
            (THEME_KEY, &theme),
            (FOLDER_KEY, &self.folder),
        ] {
            match value {
                Some(value) => eframe::set_value(storage, key, value),
                None => storage.remove_string(key),
            }
        }
    }

    /// Deja la app con este idioma y este tema.
    pub fn apply(&self, ctx: &Context) {
        i18n::start(self.language.as_deref());
        theme::select(ctx, self.theme.unwrap_or_default());
    }

    pub fn folder(&self) -> PathBuf {
        place::expand(self.folder_text())
    }

    pub fn folder_text(&self) -> &str {
        self.folder.as_deref().unwrap_or(place::DEFAULT)
    }

    /// Por qué no sirve la carpeta elegida.
    pub fn folder_problem(&self) -> Option<String> {
        place::problem(self.folder_text())
    }

    /// Muestra el idioma en uso y, al abrirlo, los que trae la app, cada uno con su propio nombre.
    pub fn language_picker(&mut self, ui: &mut Ui) {
        let current = i18n::current();
        let mut chosen_by_keyboard = false;
        let picker = egui::ComboBox::from_id_salt("idioma")
            .selected_text(i18n::name(&current))
            .show_ui(ui, |ui| {
                for code in i18n::available() {
                    if ui
                        .selectable_label(code == current, i18n::name(&code))
                        .clicked()
                    {
                        chosen_by_keyboard = !ui.input(|i| i.pointer.any_click());
                        i18n::set(&code);
                        self.language = Some(code);
                        ui.ctx().request_repaint();
                    }
                }
            })
            .response
            .on_hover_text(t!("language.label"));
        if chosen_by_keyboard {
            // La opción desaparece con la lista; sin esto, el foco se iría a la terminal.
            picker.request_focus();
        }
    }

    pub fn theme_picker(&mut self, ui: &mut Ui) {
        if let Some(theme) = theme::picker::show(ui) {
            theme::select(ui.ctx(), theme);
            self.theme = Some(theme);
            ui.ctx().request_repaint();
        }
    }

    /// El campo de la carpeta, con el problema si lo hay. Se escribe o se elige en una ventana,
    /// que abre quien llama cuando esto responde `true`.
    pub fn folder_field(&mut self, ui: &mut Ui) -> bool {
        let mut text = self.folder_text().to_owned();
        let label = t!("folder.label");
        let field = style::labeled_field(
            ui,
            "carpeta de workspaces",
            label,
            &mut text,
            place::DEFAULT,
        );
        if field.changed() {
            self.folder = Some(text);
        }
        if let Some(problem) = self.folder_problem() {
            ui.colored_label(theme::colors().error, problem);
        }
        let mut pick = false;
        ui.horizontal_wrapped(|ui| {
            pick = style::secondary(ui, t!("folder.change")).clicked();
            ui.label(t!("folder.detail"));
        });
        pick
    }

    pub fn set_folder(&mut self, path: &std::path::Path) {
        self.folder = Some(place::shorten(path));
    }
}
