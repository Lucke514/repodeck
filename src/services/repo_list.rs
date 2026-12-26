//! La lista de repos de la cuenta, que llega por partes desde otro hilo.

use std::sync::mpsc::{Receiver, channel};
use std::thread;

use eframe::egui::Context;

use crate::services::github::{self, Failure, Listed};
use crate::services::tools::Tools;

/// Cada cuántos repos se avisa cómo va la carga.
const BATCH: usize = 100;

pub enum Feed {
    Repos(Vec<Listed>),
    End(Result<(), Failure>),
}

pub fn load(ctx: &Context, tools: &Tools) -> Receiver<Feed> {
    let (sender, receiver) = channel();
    let (ctx, tools) = (ctx.clone(), tools.clone());
    thread::spawn(move || {
        let mut batch = Vec::new();
        let result = github::repos(&tools, |repo| {
            batch.push(repo);
            if batch.len() < BATCH {
                return true;
            }
            let sent = sender.send(Feed::Repos(std::mem::take(&mut batch)));
            ctx.request_repaint();
            // Si cerraron la ventana, no tiene sentido seguir trayendo.
            sent.is_ok()
        });
        let _ = sender.send(Feed::Repos(batch));
        let _ = sender.send(Feed::End(result));
        ctx.request_repaint();
    });
    receiver
}
