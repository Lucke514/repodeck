//! La barra de desplazamiento. Sus colores los pone `theme::select`.
//!
//! No pisa el contenido: toda `ScrollArea` le deja un canal a la derecha. Donde ya hay un margen,
//! el canal va dentro de él, con `scroll_in_margin` o con `content_margin(0.0)`.

use eframe::egui::scroll_area::ScrollArea;
use eframe::egui::style::{ScrollStyle, Spacing};
use eframe::egui::{Margin, Rect, Ui, UiBuilder, Vec2};

/// Ancho del canal que se reserva para la barra.
pub const CHANNEL: i8 = 12;
/// El canal de una zona que se desplaza hacia los dos lados.
pub const CHANNELS: Margin = Margin {
    left: 0,
    right: CHANNEL,
    top: 0,
    bottom: CHANNEL,
};
const RESTING: f32 = 4.0;
const POINTED: f32 = 8.0;

/// Lo que separa la barra del borde para que quede al medio de un canal de `room`. En reposo y
/// apuntada crece desde el borde: el medio es el de las dos.
fn from_edge(room: f32) -> f32 {
    (room - (RESTING + POINTED) / 2.0) / 2.0
}

pub(super) fn measure(spacing: &mut Spacing) {
    spacing.scroll = ScrollStyle {
        content_margin: Margin {
            right: CHANNEL,
            ..Margin::ZERO
        },
        bar_width: POINTED,
        floating_width: RESTING,
        handle_min_length: 32.0,
        bar_outer_margin: from_edge(f32::from(CHANNEL)),
        foreground_color: false,
        // Sin el puntero encima no se ve. La pista, solo al apuntar la barra.
        dormant_handle_opacity: 0.0,
        active_handle_opacity: 1.0,
        interact_handle_opacity: 1.0,
        dormant_background_opacity: 0.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 1.0,
        ..ScrollStyle::floating()
    };
}

/// Una zona que se desplaza dentro de algo con margen. El canal ocupa `margin` (a la derecha en
/// `x`, abajo en `y`), así que el contenido no se angosta ni se corre.
pub fn scroll_in_margin<T>(
    ui: &mut Ui,
    margin: Vec2,
    area: ScrollArea,
    content: impl FnOnce(&mut Ui) -> T,
) -> T {
    let own = ui.spacing().scroll;
    let mut room = ui.available_rect_before_wrap();
    room.max += margin;
    let mut child = ui.new_child(UiBuilder::new().max_rect(room));
    child.spacing_mut().scroll.bar_outer_margin = from_edge(margin.x);
    let channel = Margin {
        right: margin.x as i8,
        bottom: margin.y as i8,
        ..Margin::ZERO
    };
    let inner = area
        .content_margin(channel)
        .show(&mut child, |ui| {
            // Lo de adentro que se desplace vuelve a las medidas de siempre.
            ui.spacing_mut().scroll = own;
            // Con poco contenido, la barra sigue en el margen.
            ui.set_min_width(ui.available_width());
            content(ui)
        })
        .inner;
    let used = child.min_rect();
    ui.advance_cursor_after_rect(Rect::from_min_max(used.min, used.max - margin));
    inner
}

/// Para los controles de egui que se rellenan con los colores que usa la barra, como su casilla y
/// su barra de avance: aquí vuelven a los suyos.
pub fn own_fills<T>(ui: &mut Ui, control: impl FnOnce(&mut Ui) -> T) -> T {
    let before = ui.style().clone();
    let visuals = ui.visuals_mut();
    visuals.extreme_bg_color = visuals.text_edit_bg_color();
    let widgets = &mut visuals.widgets;
    for state in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
    ] {
        state.bg_fill = state.weak_bg_fill;
    }
    let inner = control(ui);
    ui.set_style(before);
    inner
}
