//! Agregar un repo por su url.

use eframe::egui::Context;

use super::picker::{Picker, UrlForm};
use crate::features::work::Desk;

/// Lo agrega al workspace. Responde `true` si la ventana ya se puede cerrar.
pub fn add_url(ctx: &Context, desk: &mut Desk, form: &mut UrlForm, picker: &mut Picker) -> bool {
    match desk.workspace.add_repo(&form.url, &form.folder) {
        Ok(()) => {
            *form = UrlForm::default();
            desk.error = None;
            desk.reread(ctx);
            true
        }
        Err(err) => {
            picker.error = Some(err);
            false
        }
    }
}
