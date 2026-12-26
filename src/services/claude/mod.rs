//! Una sesión normal de Claude Code: el programa sin modificar, en su propia terminal, con la
//! cuenta de la persona. RepoDeck elige con qué opciones se abre y escucha lo que informa.
//!
//! No sabe nada de la interfaz. Quien la use la dibuja con `terminal` y la mantiene al día con
//! `poll`.

mod ask;
mod hooks;
mod log;
mod options;
mod screen;
mod status_line;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::Context;
use rust_i18n::t;

use crate::core::claude_settings;
use crate::core::theme;
use crate::core::transcript::Block;
use crate::services::launch;
use crate::services::terminal::{Need, State, Status, Stopping, Terminal};
use crate::services::tools::Tools;

use hooks::{Event, Hooks};
use log::Log;
use status_line::StatusLine;

pub use ask::{Ask, Response};
pub use options::{Effort, MODELS, Mode, Options, is_model};
pub use screen::Demand;
pub use status_line::{Facts, Model};

/// Los pasos de los que Claude Code avisa.
const EVENTS: [&str; 3] = ["UserPromptSubmit", "Stop", "PermissionRequest"];
/// Cuánto se espera a que cierre la sesión anterior antes de abrir la siguiente.
const CLOSING: Duration = Duration::from_secs(5);
/// Si termina antes de esto al abrirla con un pedido escrito, no aceptó la opción.
const TOO_SOON: Duration = Duration::from_secs(5);
/// Cada cuánto se mira si la línea de estado trajo algo nuevo.
const LOOK_EVERY: Duration = Duration::from_millis(300);
/// Cuánto tiene que durar una pregunta en la terminal para llevar a la persona ahí: mientras se
/// redibuja, la pantalla puede engañar.
const SETTLED: Duration = Duration::from_millis(900);
/// Cuánto se espera entre escribir un pedido y enviarlo, para que Claude Code termine de recibirlo.
const BEFORE_ENTER: Duration = Duration::from_millis(150);
/// Cuánto se muestra un pedido enviado que Claude Code todavía no anota.
const UNNOTED: Duration = Duration::from_secs(10);
const TITLE: usize = 60;

/// Dónde trabaja: un repo del workspace `root`, o el workspace completo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub root: PathBuf,
    pub cwd: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// Con lo primero que se le pide, o vacío.
    New(String),
    /// Con un pedido escrito y sin enviar.
    Draft(String),
    /// Una conversación que Claude Code ya tiene, con su título y lo que se le pide al volver, si
    /// hay algo.
    Resume {
        id: String,
        title: String,
        prompt: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    /// Está abierta y no informa más.
    Open,
    Idle,
    Working,
    Waiting(Need),
    Done,
    /// Falló o terminó con error.
    Cut,
    /// Terminó sin problemas.
    Closed,
}

pub struct Session {
    pub terminal: Terminal,
    /// Algo no se pudo preparar al abrirla.
    pub warning: Option<String>,
    tools: Tools,
    place: Place,
    id: String,
    /// Lo que se eligió al abrirla.
    options: Options,
    /// Un cambio que espera a que Claude termine.
    pending: Option<Options>,
    reopening: Option<Reopening>,
    hooks: Option<Hooks>,
    status_line: Option<StatusLine>,
    /// Cuándo se miró por última vez.
    looked_at: Instant,
    facts: Facts,
    mode: Option<Mode>,
    /// Quedó rigiendo algo distinto de lo pedido.
    unmet: bool,
    /// Ya tiene algo que retomar.
    talked: bool,
    title: String,
    /// El pedido con que se abrió, sin enviar.
    draft: Option<String>,
    opened: Instant,
    log: Log,
    /// Lo que espera a la persona, en orden.
    asks: Vec<Ask>,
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

struct Reopening {
    stopping: Stopping,
    since: Instant,
    start: Start,
}

impl Session {
    pub fn open(
        ctx: &Context,
        tools: &Tools,
        place: Place,
        options: Options,
        start: Start,
    ) -> Result<Self, String> {
        let id = match &start {
            Start::New(_) | Start::Draft(_) => new_id().map_err(|err| failed(&err))?,
            Start::Resume { id, .. } => id.clone(),
        };
        let mut launch = launch::claude(&place.root, &place.cwd);
        let settings = &mut launch.settings;
        // Sin alguno de estos dos la sesión funciona igual, y muestra menos.
        let waker = ctx.clone();
        let hooks = Hooks::start(move || waker.request_repaint()).ok();
        if let Some(hooks) = &hooks {
            settings.insert("hooks".into(), hooks.setting(&EVENTS));
        }
        let status_line = hooks::random().and_then(|name| StatusLine::new(&name)).ok();
        if let Some(line) = &status_line {
            let personal = claude_settings::personal_dir();
            let own = status_line::own(&place.cwd, personal.as_deref());
            settings.insert("statusLine".into(), line.setting(own));
        }

        let mut argv = vec!["claude".to_owned()];
        argv.extend(launch.arguments());
        argv.extend(options.arguments());
        let mut draft = None;
        let mut asked = String::new();
        let mut log = Log::default();
        let (title, talked) = match start {
            Start::Draft(prompt) => {
                argv.extend(["--session-id".into(), id.clone()]);
                argv.extend(["--prefill".into(), prompt.clone()]);
                let title = beginning(&prompt);
                draft = Some(prompt);
                (title, false)
            }
            Start::New(prompt) => {
                argv.extend(["--session-id".into(), id.clone()]);
                let prompt = prompt.trim();
                if !prompt.is_empty() {
                    argv.extend(["--".into(), prompt.to_owned()]);
                    asked = prompt.to_owned();
                }
                (beginning(prompt), !prompt.is_empty())
            }
            Start::Resume { id, title, prompt } => {
                log = Log::find(&id);
                log.read();
                argv.extend(["--resume".into(), id]);
                if !prompt.is_empty() {
                    argv.extend(["--".into(), prompt.clone()]);
                    asked = prompt;
                }
                (title, true)
            }
        };
        let argv: Vec<_> = argv.iter().map(String::as_str).collect();
        let mut command = tools.command(&argv).drawn_for(theme::current());
        if let Some(hooks) = &hooks {
            command = command.env(hooks::KEY, &hooks.key);
        }
        let terminal = Terminal::spawn(ctx, command, &place.cwd).map_err(|err| failed(&err))?;
        Ok(Self {
            terminal,
            warning: launch.warning,
            tools: tools.clone(),
            place,
            id,
            options,
            pending: None,
            reopening: None,
            hooks,
            status_line,
            looked_at: Instant::now(),
            facts: Facts::default(),
            mode: None,
            unmet: false,
            talked,
            title,
            draft,
            opened: Instant::now(),
            asks: Vec::new(),
            asked: 0,
            demand: None,
            is_command: false,
            enter_at: None,
            sent: match asked.is_empty() {
                true => Vec::new(),
                false => vec![(asked, log.blocks().len(), Instant::now())],
            },
            log,
        })
    }

    /// Pone al día lo que informó Claude Code, y hace los cambios que esperaban.
    pub fn poll(&mut self, ctx: &Context) {
        self.terminal.poll();
        self.talked |= self.activity() == Activity::Working;
        let events: Vec<_> = self
            .hooks
            .iter()
            .flat_map(|hooks| hooks.events.try_iter())
            .collect();
        for event in events {
            self.hear(&event);
            if event.reply.is_some() {
                self.asked += 1;
                self.asks.extend(Ask::new(event, self.asked));
            }
        }
        self.asks.retain(|ask| !ask.is_gone());
        if self.enter_at.is_some_and(|at| at <= Instant::now()) {
            self.enter_at = None;
            self.terminal.send(b"\r".to_vec());
        }
        if self.looked_at.elapsed() >= LOOK_EVERY {
            self.looked_at = Instant::now();
            if let Some(facts) = self.status_line.as_mut().and_then(StatusLine::changed) {
                self.learn(facts);
            }
            self.log.read();
            self.forget_sent();
            self.look_at_the_terminal();
        }
        let busy = matches!(self.activity(), Activity::Working | Activity::Waiting(_));
        if !busy
            && self.reopening.is_none()
            && let Some(options) = self.pending.take()
        {
            self.reopen(options, self.same());
        }
        if self.is_draft_refused() && self.reopening.is_none() {
            self.reopen(self.options.clone(), Start::New(String::new()));
        }
        self.finish_reopening(ctx);
    }

    /// Una versión que no acepta un pedido ya escrito: termina apenas se abre.
    fn is_draft_refused(&self) -> bool {
        self.draft.is_some()
            && self.opened.elapsed() < TOO_SOON
            && self.activity() == Activity::Cut
            && !self.terminal.is_running()
    }

    /// El pedido que Claude Code no aceptó, para entregárselo a la persona de otra forma.
    pub fn take_refused_draft(&mut self) -> Option<String> {
        if self.is_draft_refused() {
            return self.draft.take();
        }
        None
    }

    /// Lo conversado.
    pub fn blocks(&self) -> &[Block] {
        self.log.blocks()
    }

    /// Lo que se envió y Claude Code todavía no recibe.
    pub fn sent(&self) -> impl Iterator<Item = &str> {
        self.sent.iter().map(|(text, ..)| &**text)
    }

    /// El pedido con que se abrió, todavía sin enviar.
    pub fn draft(&self) -> Option<&str> {
        self.draft.as_deref()
    }

    /// Lo que espera a la persona.
    pub fn ask(&self) -> Option<&Ask> {
        self.asks.first()
    }

    pub fn respond(&mut self, response: Response) {
        if self.asks.is_empty() {
            return;
        }
        let ask = self.asks.remove(0);
        if let Some(rest) = ask.respond(response) {
            self.asks.insert(0, rest);
        }
    }

    /// Lo que solo se puede responder en la terminal.
    pub fn demand(&self) -> Option<Demand> {
        let (demand, since) = self.demand?;
        (since.elapsed() >= SETTLED).then_some(demand)
    }

    /// Le envía un pedido, como si la persona lo escribiera en la terminal.
    pub fn say(&mut self, ctx: &Context, text: &str) {
        let text = text.trim();
        if text.is_empty() || !self.terminal.is_running() {
            return;
        }
        // Borra lo que haya escrito, por ejemplo el pedido con que se abrió: Ctrl+U quita una
        // línea por vez, y en una vacía no hace nada.
        let written = self.draft.take().unwrap_or_default();
        let lines = 2 + written.lines().count() * 2 + written.chars().count() / 20;
        self.terminal.send(vec![0x15; lines]);
        self.terminal.paste(text);
        self.enter_at = Some(Instant::now() + BEFORE_ENTER);
        ctx.request_repaint_after(BEFORE_ENTER);
        self.is_command = text.starts_with('/');
        let known = self.blocks().len();
        self.sent.push((text.to_owned(), known, Instant::now()));
    }

    /// Sigue una sesión que terminó, con un pedido más.
    pub fn resume_with(&mut self, prompt: String) {
        self.pending = None;
        let start = match self.same() {
            Start::Resume { id, title, .. } => Start::Resume { id, title, prompt },
            _ => Start::New(prompt),
        };
        self.reopen(self.current(), start);
    }

    /// Detiene lo que está haciendo, sin cerrarlo.
    pub fn interrupt(&self) {
        self.terminal.send(vec![0x1b]);
    }

    fn forget_sent(&mut self) {
        let is_working = self.activity() == Activity::Working;
        let blocks = self.log.blocks();
        self.sent.retain(|(text, known, at)| {
            let new = blocks.iter().skip(*known);
            let is_noted = new
                .into_iter()
                .any(|block| matches!(block, Block::Prompt(noted) if noted.trim() == text.trim()));
            !is_noted && (is_working || at.elapsed() < UNNOTED)
        });
    }

    fn look_at_the_terminal(&mut self) {
        let activity = self.activity();
        let can_ask = self.terminal.is_running()
            && self.reopening.is_none()
            && self.asks.is_empty()
            && activity != Activity::Working;
        let demand = can_ask.then(|| self.terminal.text()).and_then(|text| {
            let is_blocked = matches!(activity, Activity::Waiting(_));
            let is_open = self.is_command && !text.trim().is_empty() && !screen::has_input(&text);
            screen::demand(&text).or((is_blocked || is_open).then_some(Demand::Other))
        });
        self.demand = match (demand, self.demand) {
            (Some(demand), Some((_, since))) => Some((demand, since)),
            (Some(demand), None) => Some((demand, Instant::now())),
            (None, _) => None,
        };
    }

    fn hear(&mut self, event: &Event) {
        if let Some(path) = event.data["transcript_path"].as_str() {
            self.log.follow(path.as_ref());
        }
        if event.name == "UserPromptSubmit" {
            self.talked = true;
            if self.title.is_empty()
                && let Some(prompt) = event.data["prompt"].as_str()
            {
                self.title = beginning(prompt);
            }
        }
        if let Some(mode) = event.data["permission_mode"].as_str() {
            let is_first = self.mode.is_none();
            self.mode = Mode::from_code(mode);
            if is_first && self.options.mode.is_some() {
                self.unmet |= self.options.mode != self.mode;
            }
        }
    }

    fn learn(&mut self, facts: Facts) {
        if let Some(id) = &facts.session
            && *id != self.id
        {
            // Otra conversación en la misma sesión, por ejemplo después de `/clear`.
            self.id.clone_from(id);
            self.title.clear();
            self.talked = false;
            if !self.log.is_of(id) {
                self.log = Log::find(id);
            }
        }
        if let Some(name) = &facts.name {
            self.title.clone_from(name);
        }
        if self.facts == Facts::default() {
            let other_model = match (&self.options.model, &facts.model) {
                (Some(chosen), Some(model)) => !is_model(&model.id, chosen),
                _ => false,
            };
            let other_effort = self.options.effort.is_some() && facts.effort != self.options.effort;
            self.unmet |= other_model || other_effort;
        }
        self.facts = facts;
    }

    pub fn activity(&self) -> Activity {
        match self.terminal.status() {
            Status::Exited(Some(0)) => return Activity::Closed,
            Status::Exited(_) => return Activity::Cut,
            Status::Running => {}
        }
        match self.terminal.report().map(|report| report.state) {
            None => Activity::Open,
            Some(State::Idle) => Activity::Idle,
            Some(State::Working) => Activity::Working,
            Some(State::Done) => Activity::Done,
            Some(State::Blocked(need)) => Activity::Waiting(need),
            Some(State::Error) => Activity::Cut,
        }
    }

    /// Por qué se cortó, si lo dijo.
    pub fn reason(&self) -> Option<String> {
        if self.terminal.is_running() {
            return self.terminal.report()?.message.clone();
        }
        let text = self.terminal.text();
        let last = text.lines().map(str::trim).rfind(|line| !line.is_empty());
        last.map(str::to_owned)
    }

    /// Claude Code ya no tiene esta conversación.
    pub fn is_forgotten(&self) -> bool {
        self.activity() == Activity::Cut && self.terminal.text().contains("No conversation found")
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn place(&self) -> &Place {
        &self.place
    }

    pub fn facts(&self) -> &Facts {
        &self.facts
    }

    /// Hay una conversación que se puede retomar.
    pub fn has_talked(&self) -> bool {
        self.talked
    }

    /// El que le da Claude Code o la persona; si no hay, el comienzo del pedido. Vacío, si todavía
    /// no hay ninguno.
    pub fn title(&self) -> &str {
        if self.facts.name.is_none()
            && let Some(title) = self.terminal.title().and_then(own_title)
        {
            return title;
        }
        &self.title
    }

    /// Lo que rige: lo que informa Claude Code y, mientras no informe, lo que se eligió.
    pub fn current(&self) -> Options {
        let model = match (&self.facts.model, &self.options.model) {
            (Some(model), Some(chosen)) if is_model(&model.id, chosen) => Some(chosen.clone()),
            (Some(model), _) => Some(model.id.clone()),
            (None, chosen) => chosen.clone(),
        };
        Options {
            model,
            effort: self.facts.effort.or(self.options.effort),
            mode: self.mode.or(self.options.mode),
        }
    }

    pub fn is_unmet(&self) -> bool {
        self.unmet
    }

    pub fn pending(&self) -> Option<&Options> {
        self.pending.as_ref()
    }

    pub fn is_reopening(&self) -> bool {
        self.reopening.is_some()
    }

    /// Cambia los ajustes solo de esta sesión, cuando Claude termine lo que está haciendo.
    pub fn change(&mut self, options: Options) {
        self.pending = Some(options);
    }

    pub fn cancel_change(&mut self) {
        self.pending = None;
    }

    /// Cierra y vuelve a abrir con la misma conversación.
    pub fn resume(&mut self) {
        self.pending = None;
        self.reopen(self.current(), self.same());
    }

    /// Cierra y abre una conversación nueva, con los mismos ajustes.
    pub fn start_over(&mut self) {
        self.pending = None;
        self.reopen(self.current(), Start::New(String::new()));
    }

    pub fn stop(&mut self) {
        self.pending = None;
        self.reopening = None;
        self.terminal.stop();
    }

    fn same(&self) -> Start {
        if self.talked {
            Start::Resume {
                id: self.id.clone(),
                title: self.title().to_owned(),
                prompt: String::new(),
            }
        } else {
            Start::New(String::new())
        }
    }

    fn reopen(&mut self, options: Options, start: Start) {
        self.options = options;
        self.reopening = Some(Reopening {
            stopping: self.terminal.stop(),
            since: Instant::now(),
            start,
        });
    }

    /// La anterior tiene que haber terminado: las dos escriben la misma conversación.
    fn finish_reopening(&mut self, ctx: &Context) {
        let Some(reopening) = &self.reopening else {
            return;
        };
        if !reopening.stopping.is_done() && reopening.since.elapsed() < CLOSING {
            ctx.request_repaint_after(Duration::from_millis(30));
            return;
        }
        let Some(Reopening { start, .. }) = self.reopening.take() else {
            return;
        };
        let (place, options) = (self.place.clone(), self.options.clone());
        match Self::open(ctx, &self.tools, place, options, start) {
            Ok(session) => *self = session,
            Err(err) => self.warning = Some(err),
        }
    }
}

fn failed(err: &std::io::Error) -> String {
    t!("error.terminal", err = err).into_owned()
}

/// El título que Claude Code le puso a la terminal, sin su adorno. Nada, si es el genérico.
fn own_title(title: &str) -> Option<&str> {
    if !title.chars().any(char::is_alphanumeric) {
        return None;
    }
    let title = title.trim();
    let title = match title.split_once(' ') {
        Some((mark, rest)) if !mark.chars().any(char::is_alphanumeric) => rest.trim(),
        _ => title,
    };
    let generic = ["claude", "claude code"].contains(&&*title.to_lowercase());
    (!generic).then_some(title)
}

/// La primera línea de un pedido, para usarla de título.
fn beginning(prompt: &str) -> String {
    let line = prompt.trim().lines().next().unwrap_or_default();
    if line.chars().count() <= TITLE {
        return line.to_owned();
    }
    let cut: String = line.chars().take(TITLE).collect();
    let whole = cut.rsplit_once(' ').map_or(&*cut, |(whole, _)| whole);
    format!("{whole}…")
}

/// Un identificador como los que pide Claude Code: un UUID versión 4.
fn new_id() -> std::io::Result<String> {
    let hex = hooks::random()?;
    Ok(format!(
        "{}-{}-4{}-8{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[13..16],
        &hex[17..20],
        &hex[20..]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_generic_title_is_no_title() {
        assert_eq!(own_title("✳ Claude Code"), None);
        assert_eq!(own_title("claude"), None);
        assert_eq!(
            own_title("⠂ Moneda en los pedidos"),
            Some("Moneda en los pedidos")
        );
        assert_eq!(
            own_title("Moneda en los pedidos"),
            Some("Moneda en los pedidos")
        );
        assert_eq!(own_title("✳ "), None);
    }

    #[test]
    fn a_long_request_is_cut_at_a_word() {
        assert_eq!(beginning("  hola\nchao"), "hola");
        let long = "agrega el campo moneda a los pedidos y muéstralo en la web cuanto antes";
        assert_eq!(
            beginning(long),
            "agrega el campo moneda a los pedidos y muéstralo en la web…"
        );
    }

    #[test]
    fn ids_look_like_uuids_and_never_repeat() {
        let id = new_id().unwrap();
        let parts: Vec<_> = id.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12]);
        assert_eq!(id.as_bytes()[14], b'4');
        assert_ne!(id, new_id().unwrap());
    }
}
