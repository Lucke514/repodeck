//! Las notificaciones del sistema, una por agente. Cada sistema las atiende en otro hilo, que
//! despierta a la ventana cuando hay algo. Si fallan, la app sigue igual.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use eframe::egui::Context;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
mod macos;

/// Lo que dice el aviso de un agente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub agent: u64,
    pub title: String,
    pub body: String,
}

/// Si el sistema permite los avisos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Support {
    /// No se sabe: aún no hay respuesta, o no hay a quién preguntar.
    #[default]
    Unknown,
    Ready,
    /// Se muestran, pero no se sabe cuál se pulsa.
    NoClicks,
    /// La persona o el sistema no los permiten.
    Denied,
    /// No hay quién los muestre.
    Missing,
}

/// Un aviso que la persona pulsó.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Agent(u64),
    /// De una vez anterior que estuvo abierta la app: su agente ya no está.
    Gone,
}

/// Lo que la app pide a las notificaciones de un sistema. Nada de esto espera.
pub trait Notifications {
    /// A quién despertar cuando haya algo.
    fn wake(&mut self, ctx: &Context);
    /// Muestra el aviso de un agente, en lugar del anterior.
    fn show(&mut self, notice: Notice);
    fn withdraw(&mut self, agent: u64);
    /// Retira todos, al cerrar la app. Puede esperar un momento a que salga el pedido.
    fn withdraw_all(&mut self);
    /// Pide el permiso, donde el sistema lo pide.
    fn ask_permission(&mut self) {}
    /// Vuelve a preguntar si el sistema los permite. La respuesta llega después.
    fn recheck(&mut self);
    /// El siguiente aviso pulsado.
    fn clicked(&mut self) -> Option<Click>;
    fn support(&self) -> Support;
}

/// Las de este computador.
pub fn system() -> Box<dyn Notifications> {
    #[cfg(target_os = "linux")]
    return Box::new(linux::Desktop::session());
    #[cfg(target_os = "macos")]
    return Box::new(macos::Center::current());
}

/// Lo que el servicio deja para la ventana.
#[derive(Clone, Default)]
struct Inbox(Arc<Mutex<Letters>>);

#[derive(Default)]
struct Letters {
    clicks: VecDeque<Click>,
    support: Support,
    window: Option<Context>,
}

impl Inbox {
    fn letters(&self) -> MutexGuard<'_, Letters> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn watch(&self, ctx: &Context) {
        self.letters().window = Some(ctx.clone());
    }

    fn push(&self, click: Click) {
        let mut letters = self.letters();
        letters.clicks.push_back(click);
        if let Some(window) = &letters.window {
            window.request_repaint();
        }
    }

    fn take(&self) -> Option<Click> {
        self.letters().clicks.pop_front()
    }

    fn set(&self, support: Support) {
        let mut letters = self.letters();
        if std::mem::replace(&mut letters.support, support) != support
            && let Some(window) = &letters.window
        {
            window.request_repaint();
        }
    }

    fn support(&self) -> Support {
        self.letters().support
    }
}
