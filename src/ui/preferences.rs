//! Los controles para elegir las preferencias.

use eframe::egui::{self, Align, Context, Layout, Ui};
use rust_i18n::t;

use crate::core::preferences::Preferences;
use crate::core::{i18n, place};
use crate::ui::{style, theme};

impl Preferences {
    /// Deja la app con este idioma y este tema.
    pub fn apply(&self, ctx: &Context) {
        i18n::start(self.language.as_deref());
        theme::select(ctx, self.theme.unwrap_or_default());
    }

    /// El idioma en una lista, para el inicio y la barra lateral.
    pub fn language_list(&mut self, ui: &mut Ui) {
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
                        self.set_language(ui.ctx(), code);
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

    /// Los idiomas a la vista, cada uno con su propio nombre, para la bienvenida y Ajustes.
    pub fn language_choices(&mut self, ui: &mut Ui) {
        let current = i18n::current();
        let mut codes = i18n::available();
        // El español primero, como en el diseño.
        codes.sort_by_key(|code| code != "es");
        let names: Vec<_> = codes.iter().map(|code| i18n::name(code)).collect();
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        let on = codes.iter().position(|code| *code == current);
        if let Some(index) = style::choices(ui, &names, on) {
            self.set_language(ui.ctx(), codes[index].clone());
        }
    }

    fn set_language(&mut self, ctx: &Context, code: String) {
        i18n::set(&code);
        self.language = Some(code);
        ctx.request_repaint();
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
        let problem = self.folder_problem();
        let label = ui.label(style::strong(t!("folder.label")));
        let field = ui.scope(|ui| {
            if problem.is_some() {
                let line = egui::Stroke::new(1.0, theme::colors().error);
                let widgets = &mut ui.visuals_mut().widgets;
                widgets.inactive.bg_stroke = line;
                widgets.hovered.bg_stroke = line;
            }
            style::field(ui, "carpeta de workspaces", &mut text, place::DEFAULT)
        });
        if field.inner.labelled_by(label.id).changed() {
            self.folder = Some(text);
        }
        let mut pick = false;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                pick = style::secondary(ui, t!("folder.change")).clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let text = match &problem {
                        Some(problem) => egui::RichText::new(problem).color(theme::colors().error),
                        None => {
                            egui::RichText::new(t!("folder.detail")).color(theme::colors().muted)
                        }
                    };
                    ui.add(egui::Label::new(text).wrap());
                });
            });
        });
        pick
    }
}
