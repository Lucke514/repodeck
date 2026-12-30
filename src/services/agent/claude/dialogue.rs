//! Lo conversado con un Claude Code que corre en una terminal: lo que dijo, lo que espera de la
//! persona y lo que ella le escribe.

use std::path::Path;
use std::time::{Duration, Instant};

use eframe::egui::Context;
use serde_json::Value;

use super::ask::Permission;
use super::hooks::{self, Event, Hooks};
use super::log::Log;
use super::screen;
use crate::core::transcript::Block;
use crate::services::agent::{Ask, Demand, Response};
use crate::services::terminal::Terminal;

/// Cuánto tiene que durar algo en la terminal para decir que espera a la persona: mientras se
/// dibuja, la pantalla pasa por estados que no son.
const SETTLED: Duration = Duration::from_millis(900);
/// Entre lo pegado y el Enter, para que Claude Code no los tome como un solo pegado.
const BEFORE_ENTER: Duration = Duration::from_millis(150);
/// Cuánto se muestra algo enviado que Claude Code no anota, como algunos comandos.
const UNNOTED: Duration = Duration::from_secs(10);

pub struct Dialogue {
    hooks: Option<Hooks>,
    log: Log,
    /// Lo que espera a la persona, en orden.
    asks: Vec<Permission>,
    asked: u64,
    /// Lo que pide en la terminal, y desde cuándo.
    demand: Option<(Demand, Instant)>,
    /// Lo último que se envió fue un comando, que puede abrir algo en la terminal.
    is_command: bool,
    /// Cuándo hay que enviar lo que se escribió.
    enter_at: Option<Instant>,
    /// Lo enviado que todavía no está en la conversación: cuántos bloques había, y cuándo fue.
    sent: Vec<(String, usize, Instant)>,
}

impl Dialogue {
    /// Sin los avisos de Claude Code la conversación se ve igual, y los permisos se responden en
    /// la terminal.
    pub fn new(ctx: &Context) -> Self {
        let waker = ctx.clone();
        Self {
            hooks: Hooks::start(move || waker.request_repaint()).ok(),
            log: Log::default(),
            asks: Vec::new(),
            asked: 0,
            demand: None,
            is_command: false,
            enter_at: None,
            sent: Vec::new(),
        }
    }

    /// El ajuste `hooks` que avisa de estos pasos.
    pub fn setting(&self, events: &[&str]) -> Option<Value> {
        Some(self.hooks.as_ref()?.setting(events))
    }

    /// La variable que Claude Code necesita para avisar.
    pub fn variable(&self) -> Option<(&'static str, &str)> {
        Some((hooks::KEY, &self.hooks.as_ref()?.key))
    }

    /// Lo que Claude Code ya tiene de una conversación.
    pub fn recall(&mut self, id: &str) {
        if !self.log.is_of(id) {
            self.log = Log::find(id);
            self.log.read();
        }
    }

    /// Lo que se le pidió al abrirlo.
    pub fn opened_with(&mut self, prompt: &str) {
        if !prompt.is_empty() {
            let known = self.log.blocks().len();
            self.sent.push((prompt.to_owned(), known, Instant::now()));
        }
    }

    /// Recibe los avisos nuevos, y envía lo que se escribió.
    pub fn hear(&mut self, terminal: &Terminal) -> Vec<Event> {
        let mut events = Vec::new();
        let heard = self.hooks.iter().flat_map(|hooks| hooks.events.try_iter());
        for event in heard {
            if let Some(path) = event.data["transcript_path"].as_str() {
                self.log.follow(Path::new(path));
            }
            if event.reply.is_some() {
                self.asked += 1;
                // Lo demás que dice el aviso todavía le sirve a la sesión.
                events.push(Event {
                    name: event.name.clone(),
                    data: event.data.clone(),
                    reply: None,
                });
                self.asks.extend(Permission::new(event, self.asked));
            } else {
                events.push(event);
            }
        }
        self.asks.retain(|permission| !permission.is_gone());
        if self.enter_at.is_some_and(|at| at <= Instant::now()) {
            self.enter_at = None;
            terminal.send(b"\r".to_vec());
        }
        events
    }

    /// Lee lo nuevo y mira si la terminal pide algo que solo se responde ahí.
    pub fn look(&mut self, terminal: &Terminal, is_working: bool, is_blocked: bool) {
        self.log.read();
        let blocks = self.log.blocks();
        self.sent.retain(|(text, known, at)| {
            let mut new = blocks.iter().skip(*known);
            let is_noted = new.any(|block| {
                matches!(block, Block::Prompt(it) | Block::LocalCommand(it) if it.trim() == text.trim())
            });
            !is_noted && (is_working || at.elapsed() < UNNOTED)
        });
        let can_ask = terminal.is_running() && self.asks.is_empty() && !is_working;
        let demand = can_ask.then(|| terminal.text()).and_then(|text| {
            let is_open = self.is_command && !text.trim().is_empty() && !screen::has_input(&text);
            screen::demand(&text).or((is_blocked || is_open).then_some(Demand::Other))
        });
        self.demand = match (demand, self.demand) {
            (Some(demand), Some((_, since))) => Some((demand, since)),
            (Some(demand), None) => Some((demand, Instant::now())),
            (None, _) => None,
        };
    }

    pub fn blocks(&self) -> &[Block] {
        self.log.blocks()
    }

    /// Lo que se envió y Claude Code todavía no recibe.
    pub fn sent(&self) -> impl Iterator<Item = &str> {
        self.sent.iter().map(|(text, ..)| &**text)
    }

    /// Lo que espera a la persona.
    pub fn ask(&self) -> Option<&Ask> {
        self.asks.first().map(|permission| &permission.ask)
    }

    pub fn respond(&mut self, response: Response) {
        if self.asks.is_empty() {
            return;
        }
        let permission = self.asks.remove(0);
        if let Some(rest) = permission.respond(response) {
            self.asks.insert(0, rest);
        }
    }

    /// Lo que solo se puede responder en la terminal.
    pub fn demand(&self) -> Option<Demand> {
        let (demand, since) = self.demand?;
        (since.elapsed() >= SETTLED).then_some(demand)
    }

    /// Le envía un pedido, como si la persona lo escribiera en la terminal. `written` es lo que
    /// ya está escrito ahí, sin enviar.
    pub fn say(&mut self, ctx: &Context, terminal: &Terminal, text: &str, written: &str) {
        let text = text.trim();
        if text.is_empty() || !terminal.is_running() {
            return;
        }
        // Ctrl+U quita una línea por vez, y en una vacía no hace nada.
        let lines = 2 + written.lines().count() * 2 + written.chars().count() / 20;
        terminal.send(vec![0x15; lines]);
        terminal.paste(text);
        self.enter_at = Some(Instant::now() + BEFORE_ENTER);
        ctx.request_repaint_after(BEFORE_ENTER);
        self.is_command = text.starts_with('/');
        self.opened_with(text);
    }
}
