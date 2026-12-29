//! Los avisos del sistema: atiende el que se pulsó y pide los que tocan. Corre en `logic`, que
//! sigue aunque la ventana no se dibuje.

use eframe::egui::{Context, ViewportCommand};

use super::{App, Overlay};
use crate::features::action::{Action, NavAction};
use crate::features::work::notices::{self, Wanted};
use crate::services::notices::Click;

impl App {
    pub(super) fn attend_notices(&mut self, ctx: &Context) {
        while let Some(click) = self.environment.notices.clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            // Vale el último pulsado: el de un agente que ya se cerró deja lo que se ve.
            self.bench.awaited = match click {
                Click::Agent(id) if self.bench.desk_of(id).is_some() => Some(id),
                _ => None,
            };
            if self.bench.awaited.is_some() && matches!(self.overlay, Some(Overlay::Palette(_))) {
                (self.overlay, self.opener) = (None, None);
            }
            ctx.request_repaint();
        }
        self.go_to_awaited(ctx);
        // El de `raw` está al día aunque no haya cuadro, como con la ventana minimizada.
        let focused = ctx.input(|input| input.raw.focused);
        let wanted = Wanted {
            waiting: self.preferences.notices_waiting(),
            ended: self.preferences.notices_ended(),
        };
        let is_covered = self.is_covered();
        notices::update(
            &mut self.watcher,
            &self.bench,
            (focused, is_covered, wanted),
            self.environment.notices.as_mut(),
        );
    }

    /// Va al agente del aviso pulsado. Con una ventana encima espera a que se cierre: lo que se
    /// confirme en ella es para lo que está debajo.
    pub(super) fn go_to_awaited(&mut self, ctx: &Context) {
        if self.is_covered() {
            return;
        }
        let Some(id) = self.bench.awaited.take() else {
            return;
        };
        if self.bench.desk_of(id).is_some() {
            // El teclado va al agente, no al botón de la ventana que se cerró.
            self.opener = None;
            self.apply(ctx, Action::Nav(NavAction::Select(id)));
            ctx.request_repaint();
        }
    }
}
