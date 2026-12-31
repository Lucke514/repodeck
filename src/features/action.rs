//! Lo que piden las pantallas. Cada una lo devuelve y no hace nada más: `app` lo reparte.

use std::path::PathBuf;

use eframe::egui::{Id, Ui};

use crate::core::provider::Provider;
use crate::core::rules::history::Cut;
use crate::features::panel::Section;
use crate::features::publish::state::StateRequest;
use crate::features::work::{Continuation, Parcel};
use crate::services::agent::{Options, Place, Start};
use crate::services::update::Updater;
use crate::ui::update_view::{self, Press};

pub enum Action {
    /// Moverse entre workspaces y agentes, o cerrarlos.
    Nav(NavAction),
    /// Lo que se hace con un agente, una terminal o una conversación.
    Agent(AgentAction),
    /// Lo que se ve a la derecha de la barra lateral.
    View(ViewAction),
    /// Los commits de un agente que no cumplen.
    Commits(CommitsAction),
    /// Las verificaciones de un agente.
    Checks(ChecksAction),
    /// Enviarle a un agente lo que falló en sus verificaciones. Aparte: puede abrir sesiones.
    SendFailures(u64),
    /// Enviar los comentarios de los cambios a ese agente o, sin uno, a uno nuevo.
    SendComments(Option<u64>),
    /// Un agente nuevo parte con los comentarios en su pedido.
    CommentsLeaving(Parcel),
    PickRepos,
    /// Abrir Ajustes. Con el botón que lo pidió, al cerrar vuelve a él el teclado.
    OpenSettings(Option<Id>),
    /// Devolver el teclado a ese botón, al cancelar la ventana que abrió.
    FocusBack(Id),
    /// Abrir Ajustes en la actualización de ese agente, pedida con ese botón.
    UpdateAgent(Provider, Id),
    /// Iniciar Git o publicar el workspace.
    Publish(StateRequest),
    Update(Press),
}

pub enum NavAction {
    /// Al inicio, para abrir otro workspace.
    Home,
    /// Al workspace número tanto.
    Show(usize),
    /// Los agentes de todos los workspaces.
    ShowAll,
    Select(u64),
    /// Ver este agente junto al que está a la vista.
    Pair(u64),
    /// Sacar este de la vista doble. Sigue trabajando.
    Unpair(u64),
    /// Llevar el teclado a la barra lateral.
    EnterSidebar,
    Close(Closing),
}

pub enum AgentAction {
    /// La pantalla para empezar un agente, con el repo ya elegido.
    AskNew(Option<String>),
    StartAgent {
        provider: Provider,
        place: Place,
        options: Options,
        start: Start,
    },
    StartShell(PathBuf),
    /// La terminal del aviso de un Git anterior, que se abre sin volver a avisar.
    UpdateShell(PathBuf),
    /// Saber si el Git que hay alcanza, al pasar a tener reglas. No abre nada.
    CheckGit,
    /// El asistente que redacta borradores, en el panel a la vista.
    Assistant,
    /// Un comando del script del workspace.
    Script(&'static str),
    /// Otro programa del workspace, con su nombre y sus argumentos.
    Run {
        label: String,
        argv: Vec<String>,
    },
    AskSettings(u64),
    Change(u64, Options),
    CancelChange(u64),
    /// Con el botón que lo pidió.
    AskRestart(u64, Option<Id>),
    /// La ventana para seguir el trabajo de ese agente con otro. Con el botón que la pidió, al
    /// cancelar vuelve a él el teclado.
    AskContinue(u64, Option<Id>),
    /// Detener ese agente y abrir otro en su lugar, con lo que dice la ventana.
    ContinueWith {
        id: u64,
        form: Box<Continuation>,
    },
    Resume(u64),
    /// Seguir una sesión que terminó, con este pedido.
    ResumeWith(u64, String),
    StartOver(u64),
    Stop(u64),
    ForgetConversation(String),
}

pub enum CommitsAction {
    /// Verlos. `from_row` si se abrió la fila de la barra lateral: al volver se ve el agente.
    Show {
        id: u64,
        from_row: bool,
    },
    AskUndo(u64),
    /// Con lo que se mostró al preguntar.
    Undo(u64, Vec<Cut>),
}

pub enum ChecksAction {
    /// Ver los resultados. `from_row` si se llegó desde el agente: al volver se ve él.
    Show {
        id: u64,
        from_row: bool,
    },
    VerifyNow(u64),
    /// Ir a «Verificaciones» de su workspace.
    Review(u64),
}

pub enum ViewAction {
    ShowRepo(String),
    /// Ver un repo y traer sus cambios, como con su botón.
    PullRepo(String),
    Configure(Section),
    ShowSpecs,
    ShowChanges,
    EditFile(PathBuf),
    /// Releer los repos del workspace.
    Refresh,
}

/// Cierres que pueden interrumpir a alguien.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    Session(u64),
    /// El workspace número tanto.
    Workspace(usize),
    App,
    /// Cerrar y abrir la versión que se acaba de instalar.
    Update,
    /// Cerrar todo para borrar los datos de la persona.
    Erase,
}

/// El aviso de una versión nueva, con lo que se pulsó convertido en acción.
pub fn update_notice(ui: &mut Ui, updater: &Updater, actions: &mut Vec<Action>) {
    let press = update_view::notice(ui, updater);
    actions.extend(press.map(Action::Update));
}
