//! La marca de la app: su icono junto al nombre.

use std::sync::Arc;

use eframe::egui::{
    Color32, ColorImage, Context, CornerRadius, FontId, Id, Painter, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, WidgetInfo, accesskit::Role, emath::GuiRounding,
    pos2, vec2,
};
use image::imageops::{self, FilterType};
use image::{GenericImageView, RgbaImage};

use crate::ui::theme::colors;

/// El icono de la app, con su margen transparente.
pub const ICON: &[u8] = include_bytes!("../../packaging/repodeck.png");
/// Dónde empieza el cuadro del icono dentro del margen y cuánto mide, en ambos ejes.
const INSET: u32 = 41;
const BOX: u32 = 430;
/// El radio de las esquinas del cuadro, como parte de su lado.
const CORNER: f32 = 0.225;

/// El icono sin el margen.
pub fn cropped_icon() -> RgbaImage {
    image::load_from_memory(ICON)
        .map(|icon| icon.view(INSET, INSET, BOX, BOX).to_image())
        .unwrap_or_default()
}

/// La textura de `side` píxeles físicos. Se reduce con un buen filtro porque el backend no hace
/// mipmaps, y queda guardada en el contexto.
fn texture(ctx: &Context, side: u32) -> TextureHandle {
    let id = Id::unique("icono de la app");
    if let Some(texture) = ctx.data(|data| data.get_temp(id.with(side))) {
        return texture;
    }
    let source = ctx
        .data(|data| data.get_temp::<Arc<RgbaImage>>(id))
        .unwrap_or_else(|| Arc::new(cropped_icon()));
    let small = imageops::resize(&*source, side, side, FilterType::Lanczos3);
    let size = [side as usize, side as usize];
    let pixels = ColorImage::from_rgba_unmultiplied(size, &small);
    let texture = ctx.load_texture("icono", pixels, TextureOptions::LINEAR);
    ctx.data_mut(|data| {
        data.insert_temp(id, source);
        data.insert_temp(id.with(side), texture.clone());
    });
    texture
}

/// El icono en `rect`, que es un cuadrado, con un borde de 1 px por fuera.
pub(crate) fn icon(painter: &Painter, rect: Rect) {
    let scale = painter.pixels_per_point();
    // Cada píxel de la textura cae en uno de la pantalla.
    let rect = rect.round_to_pixels(scale);
    let texture = texture(painter.ctx(), (rect.width() * scale).round() as u32);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(texture.id(), rect, uv, Color32::WHITE);
    // La línea va centrada medio píxel afuera, y su radio crece lo mismo.
    let corner = CornerRadius::from(rect.width() * CORNER + 0.5);
    let line = Stroke::new(1.0, colors().line);
    painter.rect_stroke(rect.expand(0.5), corner, line, StrokeKind::Middle);
}

/// El icono y el nombre, como encabezado de una pantalla.
pub(crate) fn title(ui: &mut Ui) {
    const SIDE: f32 = 28.0;
    const GAP: f32 = 10.0;
    let font = FontId::proportional(22.0);
    let name = ui
        .painter()
        .layout_no_wrap("RepoDeck".into(), font, colors().brand);
    let size = vec2(SIDE + GAP + name.size().x, name.size().y.max(SIDE));
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, "RepoDeck"));
    let middle = rect.center().y;
    let square = Rect::from_min_size(pos2(rect.left(), middle - SIDE / 2.0), vec2(SIDE, SIDE));
    icon(ui.painter(), square);
    let at = pos2(square.right() + GAP, middle - name.size().y / 2.0);
    ui.painter().galley(at, name, colors().brand);
}
