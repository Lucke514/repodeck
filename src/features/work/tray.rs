//! La bandeja bajo «Todos los agentes»: quién espera, sin cambiar lo que está a la vista.

use eframe::egui::{
    self, Align, Frame, Id, Key, Layout, Margin, Modifiers, Popup, PopupCloseBehavior, RectAlign,
    Response, RichText, Ui, accesskit::Role, vec2,
};
use rust_i18n::t;

use super::{Desk, Session, overview};
use crate::core::dates;
use crate::features::action::{Action, NavAction};
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

const WIDTH: f32 = 430.0;
/// Lo que queda entre el botón y la bandeja.
const GAP: f32 = 8.0;
/// Lo que ocupan el título, «Ver todos los agentes» y el aire de abajo: a la lista le queda el
/// resto de la ventana.
const AROUND: f32 = 104.0;
/// Las tres líneas de una fila.
const ROW: f32 = 58.0;

/// La bandeja abierta.
#[derive(Default)]
pub struct Tray {
    /// Ya tomó el teclado.
    is_ready: bool,
}

/// El del botón, para devolverle el teclado.
pub fn button_id() -> Id {
    Id::unique("todos los agentes")
}

/// Atiende el clic del botón y dibuja la bandeja si está abierta. Sin nadie que espere, o ya en la
/// pantalla de todos, no hay bandeja y el botón lleva a ella.
pub fn show(
    button: &Response,
    open: &mut Option<Tray>,
    desks: &[Desk],
    (all, covered): (bool, bool),
    actions: &mut Vec<Action>,
) {
    let waiting = overview::waiting_sessions(desks);
    let has_tray = !all && !waiting.is_empty();
    let was_open = open.is_some();
    if button.clicked() {
        if !has_tray {
            actions.push(Action::Nav(NavAction::ShowAll));
        }
        *open = (has_tray && !was_open).then(Tray::default);
    }
    // Lo que está encima se queda también con el teclado.
    if covered {
        *open = None;
        return;
    }
    let ctx = &button.ctx;
    // Antes de que lo vea una conversación o una terminal: ahí Esc interrumpe al agente.
    let escaped =
        open.is_some() && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
    if escaped || !has_tray {
        *open = None;
    }
    let chosen = open.as_mut().and_then(|tray| {
        let mut is_open = true;
        let chosen = Popup::from_response(button)
            .align(RectAlign::BOTTOM_END)
            .align_alternatives(&[])
            .gap(GAP)
            .width(WIDTH)
            .frame(style::floating())
            .accessible_name(t!("overview.waiting"))
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .open_bool(&mut is_open)
            .show(|ui| content(ui, tray, &waiting, button))
            .and_then(|shown| shown.inner);
        chosen.or((!is_open).then_some(None))
    });
    match chosen {
        // Lo elegido decide a dónde va el teclado.
        Some(Some(nav)) => {
            actions.push(Action::Nav(nav));
            *open = None;
            return;
        }
        Some(None) => *open = None,
        None => {}
    }
    if was_open && open.is_none() {
        ctx.memory_mut(|memory| memory.request_focus(button.id));
    }
}

/// Responde a dónde pidió ir la persona.
fn content(
    ui: &mut Ui,
    tray: &mut Tray,
    waiting: &[(&Desk, &Session)],
    button: &Response,
) -> Option<Option<NavAction>> {
    style::apply(ui);
    // El borde va por dentro del ancho.
    ui.set_width(WIDTH - 2.0);
    ui.spacing_mut().item_spacing.y = 0.0;
    let title = Frame::new().inner_margin(Margin::symmetric(14, 12));
    title.show(ui, |ui| style::heading(ui, t!("overview.waiting")));
    style::rule(ui);
    let screen = ui.ctx().content_rect();
    let room = screen.bottom() - button.rect.bottom() - GAP - AROUND;
    let focus = !tray.is_ready && !ui.is_sizing_pass();
    tray.is_ready |= focus;
    let mut chosen = None;
    egui::ScrollArea::vertical()
        .max_height(room)
        .show(ui, |ui| {
            for (index, (desk, session)) in waiting.iter().enumerate() {
                if index > 0 {
                    style::rule(ui);
                }
                let go = ui.push_id(session.id, |ui| row(ui, desk, session)).inner;
                if focus && index == 0 {
                    go.request_focus();
                }
                if go.clicked() {
                    chosen = Some(Some(NavAction::Select(session.id)));
                }
            }
        });
    style::rule(ui);
    Frame::new().inner_margin(12).show(ui, |ui| {
        ui.vertical_centered(|ui| {
            if ui.link(t!("overview.see_all")).clicked() {
                chosen = Some(Some(NavAction::ShowAll));
            }
        });
    });
    chosen
}

/// Un agente que espera. Responde su botón «Ir».
fn row(ui: &mut Ui, desk: &Desk, session: &Session) -> Response {
    let margin = Margin::symmetric(14, 10);
    let frame = Frame::new().inner_margin(margin).show(ui, |ui| {
        let size = vec2(ui.available_width(), ROW);
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let go = style::primary(ui, true, t!("overview.go"));
            // La misma palabra se repite en cada fila: se lee también de cuál es.
            let name = format!("{}, {}", t!("overview.go"), session.title());
            style::name(&go, Role::Button, &name);
            if go.gained_focus() {
                go.scroll_to_me(None);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                Icon::Waiting.show(ui);
                let size = vec2(ui.available_width(), ROW);
                ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let title = RichText::new(session.title()).size(16.0);
                    overview::line(ui, title.color(colors().strong));
                    let since = dates::elapsed(session.seconds());
                    let state = format!("{}, {since}", session.state());
                    overview::line(ui, RichText::new(state));
                    let place = format!("{}, {}", desk.workspace.name(), session.place());
                    overview::line(ui, RichText::new(place));
                });
            });
            go
        })
        .inner
    });
    frame.inner
}
