//! Los pasos para publicar, en otro hilo: commit, repo y subida.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use eframe::egui::Context;

use crate::core::workspace::Repo;
use crate::services::publish::{self, Contents, Identity, Order, Refusal, Trouble};
use crate::services::tools::Tools;

pub enum Progress {
    Created,
    End(Result<(), Problem>),
}

/// En qué paso se cortó.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Commit(Trouble),
    Create(Refusal),
    /// El repo ya existe y está conectado: falta subir.
    Push(String),
}

/// Lo que se va a publicar.
pub struct Publication {
    pub root: PathBuf,
    pub repos: Vec<Repo>,
    pub contents: Contents,
    /// Los archivos marcados.
    pub chosen: BTreeSet<String>,
    /// La firma que se escribió, cuando Git no tenía una.
    pub identity: Option<Identity>,
    pub order: Order,
}

/// Commit, repo y subida, en ese orden. Cada paso que ya se hizo no se repite.
pub fn publish(ctx: &Context, tools: &Tools, publication: Publication) -> Receiver<Progress> {
    run(ctx, tools, move |tools, sender| {
        let Publication {
            root,
            repos,
            contents,
            chosen,
            identity,
            order,
        } = publication;
        let commit = || {
            if let Some(identity) = identity {
                publish::set_identity(&root, &identity)?;
            }
            publish::commit(tools, &root, &repos, &contents, &chosen)
        };
        commit().map_err(Problem::Commit)?;
        let url = publish::create(tools, &order).map_err(Problem::Create)?;
        publish::connect(&root, &url).map_err(Problem::Push)?;
        let _ = sender.send(Progress::Created);
        publish::push(tools, &root).map_err(Problem::Push)
    })
}

/// Solo la subida de un repo que ya se creó.
pub fn push(ctx: &Context, tools: &Tools, root: PathBuf) -> Receiver<Progress> {
    run(ctx, tools, move |tools, _| {
        publish::push(tools, &root).map_err(Problem::Push)
    })
}

fn run(
    ctx: &Context,
    tools: &Tools,
    work: impl FnOnce(&Tools, &Sender<Progress>) -> Result<(), Problem> + Send + 'static,
) -> Receiver<Progress> {
    let (sender, receiver) = channel();
    let (ctx, tools) = (ctx.clone(), tools.clone());
    thread::spawn(move || {
        let result = work(&tools, &sender);
        let _ = sender.send(Progress::End(result));
        ctx.request_repaint();
    });
    receiver
}
