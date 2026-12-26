//! La foto de la persona, lista para dibujarse.

use eframe::egui::{self, Context, TextureHandle};

use crate::core::profile::Profile;

pub fn load_photo(ctx: &Context, profile: &Profile) -> Option<TextureHandle> {
    let photo = image::load_from_memory(profile.photo.as_deref()?).ok()?;
    let photo = photo.to_rgba8();
    let size = [photo.width() as usize, photo.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &photo);
    Some(ctx.load_texture("foto", pixels, egui::TextureOptions::LINEAR))
}
