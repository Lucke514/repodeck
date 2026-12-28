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
            if let Click::Agent(id) = click
                && self.bench.desk_of(id).is_some()
            {
                if matches!(self.overlay, Some(Overlay::Palette(_))) {
                    (self.overlay, self.opener) = (None, None);
                }
                self.apply(ctx, Action::Nav(NavAction::Select(id)));
            }
            ctx.request_repaint();
        }
        // El de `raw` está al día aunque no haya cuadro, como con la ventana minimizada.
        let focused = ctx.input(|input| input.raw.focused);
        let wanted = Wanted {
            waiting: self.preferences.notices_waiting(),
            ended: self.preferences.notices_ended(),
        };
        notices::update(
            &mut self.watcher,
            &self.bench,
            (focused, wanted),
            self.environment.notices.as_mut(),
        );
    }
}
