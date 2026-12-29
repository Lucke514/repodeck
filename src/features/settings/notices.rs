//! «Avisos del sistema», en Ajustes.

use eframe::egui::{Align, FontId, Frame, Layout, Margin, Stroke, Ui, text::LayoutJob};
use rust_i18n::t;

use crate::core::preferences::Preferences;
use crate::services::notices::Support;
use crate::ui::style;
use crate::ui::theme::colors;

pub(super) fn show(ui: &mut Ui, preferences: &mut Preferences, support: Support) {
    let mut waiting = preferences.notices_waiting();
    let mut ended = preferences.notices_ended();
    let before = (waiting, ended);
    Frame::new()
        .stroke(Stroke::new(1.0, colors().line))
        .corner_radius(8)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            // Las filas miden lo que sus controles, no lo que los botones de la ventana.
            ui.spacing_mut().interact_size.y = 24.0;
            // Apaga los dos o los enciende.
            let mut on = waiting || ended;
            ui.horizontal(|ui| {
                ui.label(style::strong(t!("notices.title")));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let state = if on {
                        t!("notices.on")
                    } else {
                        t!("notices.off")
                    };
                    ui.label(style::strong(state));
                    if style::switch(ui, &mut on, &t!("notices.title")).changed() {
                        (waiting, ended) = (on, on);
                    }
                });
            });
            ui.label(t!("notices.when"));
            // Cada sistema informa lo suyo: macOS que no los permite, Linux que no hay servicio.
            let problem = match support {
                Support::Denied => Some((t!("notices.denied"), t!("notices.denied_how"))),
                Support::Missing => Some((t!("notices.missing"), t!("notices.missing_how"))),
                Support::Unknown | Support::Ready | Support::NoClicks => None,
            };
            if let Some((title, how)) = problem.filter(|_| waiting || ended) {
                style::warning_box(ui, title, how);
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                for (on, text) in [
                    (&mut waiting, t!("notices.waiting")),
                    (&mut ended, t!("notices.ended")),
                ] {
                    let font = FontId::proportional(14.0);
                    let label = LayoutJob::simple_singleline(text.into(), font, colors().strong);
                    if style::checkbox(ui, *on, label).clicked() {
                        *on = !*on;
                    }
                }
            });
        });
    if (waiting, ended) != before {
        preferences.set_notices(waiting, ended);
    }
}
