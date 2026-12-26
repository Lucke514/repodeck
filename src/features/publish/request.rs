//! Lo que se pide desde la barra lateral sobre el workspace: iniciar Git o publicarlo.

use eframe::egui::Context;

use super::dialog::Publish;
use super::state::StateRequest;
use crate::features::work::{Desk, View};
use crate::services::publish;
use crate::services::tools::Tools;

/// Atiende el pedido. Devuelve la ventana para publicar, si hay que abrirla.
pub fn attend(
    ctx: &Context,
    tools: &Tools,
    desk: &mut Desk,
    request: StateRequest,
) -> Option<Publish> {
    // Se publica lo guardado: antes hay que decidir qué pasa con lo que quedó a medias.
    if matches!(request, StateRequest::Publish) {
        if let View::Panel(panel) = &mut desk.view
            && !panel.ask_to_close()
        {
            return None;
        }
        if matches!(desk.view, View::Panel(_) | View::Specs(_)) {
            desk.show_last();
        }
    }
    let (root, name) = (&desk.workspace.root, desk.workspace.name());
    match request {
        StateRequest::StartGit => {
            if let Err(err) = publish::init(root) {
                desk.error = Some(err);
            }
            desk.reread(ctx);
            None
        }
        StateRequest::Publish => Some(Publish::open(
            ctx,
            tools,
            root,
            &name,
            &desk.workspace.repos,
        )),
        StateRequest::Retry => Some(Publish::retry(ctx, tools, root, &name)),
    }
}
