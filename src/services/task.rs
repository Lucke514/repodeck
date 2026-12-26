//! Un trabajo que corre en otro hilo y avisa a la ventana cuando termina.

use std::sync::mpsc::{Receiver, channel};

use eframe::egui::Context;

/// Lo que se está haciendo en segundo plano, o nada.
#[derive(Debug)]
pub struct Task<T>(Option<Receiver<T>>);

impl<T> Default for Task<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Send + 'static> Task<T> {
    /// Corre `work` en otro hilo.
    pub fn spawn(ctx: &Context, work: impl FnOnce() -> T + Send + 'static) -> Self {
        let (sender, receiver) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(work());
            ctx.request_repaint();
        });
        Self(Some(receiver))
    }

    /// Todavía no se recibe el resultado.
    pub fn is_running(&self) -> bool {
        self.0.is_some()
    }

    /// El resultado, una sola vez, cuando ya está.
    pub fn poll(&mut self) -> Option<T> {
        let result = self.0.as_ref()?.try_recv().ok()?;
        self.0 = None;
        Some(result)
    }
}
