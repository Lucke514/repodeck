//! Una sesión de un agente de programación: su programa sin modificar, en su propia terminal, con
//! la cuenta de la persona. RepoDeck elige con qué opciones se abre y escucha lo que informa. Lo
//! propio de cada programa está en su carpeta.
//!
//! No sabe nada de la interfaz. Quien la use la dibuja con `terminal` y la mantiene al día con
//! `poll`.

mod ask;
// Las pantallas no lo ven: usan la sesión común.
pub(super) mod claude;
mod options;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::Context;
use rust_i18n::t;

use crate::core::provider::Provider;
use crate::core::transcript::Block;
use crate::services::guard::Guard;
use crate::services::terminal::{Need, State, Status, Stopping, Terminal};
use crate::services::tools::Tools;

/// Para `tests/claude_real.rs`.
#[doc(hidden)]
pub use claude::launch::Launch as ClaudeLaunch;

pub use ask::{Ask, Demand, Facts, Model, Response};
pub use options::{Effort, Mode, Options, defaults, efforts, is_model, models, modes};

/// Cuánto se espera a que cierre la sesión anterior antes de abrir la siguiente.
const CLOSING: Duration = Duration::from_secs(5);
/// Si termina antes de esto al abrirla con un pedido escrito, no aceptó la opción.
const TOO_SOON: Duration = Duration::from_secs(5);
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
    /// Una conversación que el agente ya tiene, con su título y lo que se le pide al volver, si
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

/// La conexión con el programa de cada agente.
enum Link {
    Claude(claude::Link),
}

/// Lo que el programa avisa de la sesión.
enum Notice {
    /// La persona envió un pedido.
    Asked(Option<String>),
    /// Rige este modo. Nada, si no es uno de los que se ofrecen.
    Mode(Option<Mode>),
}

pub struct Session {
    pub terminal: Terminal,
    /// Algo no se pudo preparar al abrirla.
    pub warning: Option<String>,
    tools: Tools,
    guard: Guard,
    provider: Provider,
    link: Link,
    place: Place,
    id: String,
    /// Lo que se eligió al abrirla.
    options: Options,
    /// Un cambio que espera a que el agente termine.
    pending: Option<Options>,
    reopening: Option<Reopening>,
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
}

struct Reopening {
    before: Activity,
    stopping: Stopping,
    since: Instant,
    start: Start,
}

impl Session {
    pub fn open(
        ctx: &Context,
        tools: &Tools,
        guard: &Guard,
        provider: Provider,
        place: Place,
        options: Options,
        start: Start,
    ) -> Result<Self, String> {
        let (title, talked, draft) = match &start {
            Start::Draft(prompt) => (beginning(prompt), false, Some(prompt.clone())),
            Start::New(prompt) => (beginning(prompt), !prompt.trim().is_empty(), None),
            Start::Resume { title, .. } => (title.clone(), true, None),
        };
        let opened = match provider {
            Provider::Claude => claude::Link::open(ctx, tools, guard, &place, &options, start),
        };
        let opened = opened.map_err(|err| t!("error.terminal", err = err).into_owned())?;
        Ok(Self {
            terminal: opened.terminal,
            warning: opened.warning,
            tools: tools.clone(),
            guard: guard.clone(),
            provider,
            link: Link::Claude(opened.link),
            place,
            id: opened.id,
            options,
            pending: None,
            reopening: None,
            facts: Facts::default(),
            mode: None,
            unmet: false,
            talked,
            title,
            draft,
            opened: Instant::now(),
        })
    }

    /// Pone al día lo que informó el agente, y hace los cambios que esperaban. Si la reabre para
    /// aplicar uno, entrega lo que hacía justo antes: después ya no se puede saber.
    pub fn poll(&mut self, ctx: &Context) -> Option<Activity> {
        self.terminal.poll();
        self.talked |= self.activity() == Activity::Working;
        let notices = match &mut self.link {
            Link::Claude(link) => link.hear(&self.terminal),
        };
        for notice in notices {
            self.hear(notice);
        }
        let is_due = match &mut self.link {
            Link::Claude(link) => link.is_due(),
        };
        if is_due {
            let facts = match &mut self.link {
                Link::Claude(link) => link.facts(),
            };
            if let Some(facts) = facts {
                self.learn(facts);
            }
            let activity = self.activity();
            // Mientras se cierra, lo que muestre la terminal ya no espera a nadie.
            let is_busy = activity == Activity::Working || self.reopening.is_some();
            let is_blocked = matches!(activity, Activity::Waiting(_));
            match &mut self.link {
                Link::Claude(link) => link.dialogue.look(&self.terminal, is_busy, is_blocked),
            }
        }
        let busy = matches!(self.activity(), Activity::Working | Activity::Waiting(_));
        let mut before_change = None;
        if !busy
            && self.reopening.is_none()
            && let Some(options) = self.pending.take()
        {
            before_change = Some(self.activity());
            self.reopen(options, self.same());
        }
        if self.is_draft_refused() && self.reopening.is_none() {
            self.reopen(self.options.clone(), Start::New(String::new()));
        }
        self.finish_reopening(ctx);
        before_change
    }

    /// Una versión que no acepta un pedido ya escrito: termina apenas se abre.
    fn is_draft_refused(&self) -> bool {
        self.draft.is_some()
            && self.opened.elapsed() < TOO_SOON
            && self.activity() == Activity::Cut
            && !self.terminal.is_running()
    }

    /// El pedido que el agente no aceptó, para entregárselo a la persona de otra forma.
    pub fn take_refused_draft(&mut self) -> Option<String> {
        if self.is_draft_refused() {
            return self.draft.take();
        }
        None
    }

    /// Lo conversado.
    pub fn blocks(&self) -> &[Block] {
        match &self.link {
            Link::Claude(link) => link.dialogue.blocks(),
        }
    }

    /// Lo que se envió y el agente todavía no recibe.
    pub fn sent(&self) -> impl Iterator<Item = &str> {
        match &self.link {
            Link::Claude(link) => link.dialogue.sent(),
        }
    }

    /// El pedido con que se abrió, todavía sin enviar.
    pub fn draft(&self) -> Option<&str> {
        self.draft.as_deref()
    }

    /// Lo que espera a la persona.
    pub fn ask(&self) -> Option<&Ask> {
        match &self.link {
            Link::Claude(link) => link.dialogue.ask(),
        }
    }

    pub fn respond(&mut self, response: Response) {
        match &mut self.link {
            Link::Claude(link) => link.dialogue.respond(response),
        }
    }

    /// Lo que solo se puede responder en la terminal.
    pub fn demand(&self) -> Option<Demand> {
        match &self.link {
            Link::Claude(link) => link.dialogue.demand(),
        }
    }

    /// Si se sabe que enviarle algo no borra nada: la línea donde se escribe está a la vista y no
    /// tiene nada a medio escribir.
    pub fn is_input_empty(&self) -> bool {
        !self.has_typed() && self.input().is_some()
    }

    /// Hay algo a medio escribir en su terminal que un envío borraría. El pedido con que se abrió
    /// no cuenta mientras siga igual: también está en la conversación.
    pub fn has_typed(&self) -> bool {
        if !self.terminal.is_running() {
            return false;
        }
        let Some(typed) = self.input().filter(|typed| !typed.is_empty()) else {
            return false;
        };
        let Some(draft) = self.draft.as_deref().filter(|_| !self.talked) else {
            return true;
        };
        // La terminal parte las líneas donde no caben.
        let joined = |text: &str| text.split_whitespace().collect::<String>();
        let (seen, draft) = (joined(&typed.text), joined(draft));
        let is_part = typed.is_cut && !seen.is_empty() && draft.contains(&seen);
        let is_same = seen == draft || is_part;
        !is_same
    }

    /// La línea donde se escribe, si está a la vista.
    fn input(&self) -> Option<claude::Typed> {
        match self.link {
            Link::Claude(_) => claude::input(&self.terminal.solid_text()),
        }
    }

    /// Le envía un pedido, como si la persona lo escribiera en la terminal.
    pub fn say(&mut self, ctx: &Context, text: &str) {
        // Borra el pedido con que se abrió, si todavía está escrito.
        let written = self.draft.take().unwrap_or_default();
        match &mut self.link {
            Link::Claude(link) => link.dialogue.say(ctx, &self.terminal, text, &written),
        }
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

    fn hear(&mut self, notice: Notice) {
        match notice {
            Notice::Asked(prompt) => {
                self.talked = true;
                if self.title.is_empty()
                    && let Some(prompt) = prompt
                {
                    self.title = beginning(&prompt);
                }
            }
            Notice::Mode(mode) => {
                let is_first = self.mode.is_none();
                self.mode = mode;
                if is_first && self.options.mode.is_some() {
                    self.unmet |= self.options.mode != self.mode;
                }
            }
        }
    }

    fn learn(&mut self, facts: Facts) {
        if let Some(id) = &facts.session
            && *id != self.id
        {
            // Otra conversación en la misma sesión.
            self.id.clone_from(id);
            self.title.clear();
            self.talked = false;
            match &mut self.link {
                Link::Claude(link) => link.dialogue.recall(id),
            }
        }
        if let Some(name) = &facts.name {
            self.title.clone_from(name);
        }
        if self.facts == Facts::default() {
            let other_model = match (&self.options.model, &facts.model) {
                (Some(chosen), Some(model)) => !is_model(self.provider, &model.id, chosen),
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

    /// El agente ya no tiene esta conversación.
    pub fn is_forgotten(&self) -> bool {
        self.activity() == Activity::Cut
            && match self.link {
                Link::Claude(_) => claude::is_forgotten(&self.terminal.text()),
            }
    }

    pub fn provider(&self) -> Provider {
        self.provider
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

    /// El que le da el agente o la persona; si no hay, el comienzo del pedido. Vacío, si todavía
    /// no hay ninguno.
    pub fn title(&self) -> &str {
        let own_title = match self.link {
            Link::Claude(_) => claude::own_title,
        };
        if self.facts.name.is_none()
            && let Some(title) = self.terminal.title().and_then(own_title)
        {
            return title;
        }
        &self.title
    }

    /// Lo que rige: lo que informa el agente y, mientras no informe, lo que se eligió.
    pub fn current(&self) -> Options {
        let model = match (&self.facts.model, &self.options.model) {
            (Some(model), Some(chosen)) if is_model(self.provider, &model.id, chosen) => {
                Some(chosen.clone())
            }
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

    /// Si se está reabriendo, lo que hacía cuando se pidió.
    pub fn reopening(&self) -> Option<Activity> {
        self.reopening.as_ref().map(|reopening| reopening.before)
    }

    /// Cambia los ajustes solo de esta sesión, cuando el agente termine lo que está haciendo.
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
        // Antes de detenerlo: después ya no se puede saber.
        let before = self.activity();
        self.reopening = Some(Reopening {
            before,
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
        let (tools, guard) = (&self.tools, &self.guard);
        match Self::open(ctx, tools, guard, self.provider, place, options, start) {
            Ok(session) => *self = session,
            Err(err) => self.warning = Some(err),
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_request_is_cut_at_a_word() {
        assert_eq!(beginning("  hola\nchao"), "hola");
        let long = "agrega el campo moneda a los pedidos y muéstralo en la web cuanto antes";
        assert_eq!(
            beginning(long),
            "agrega el campo moneda a los pedidos y muéstralo en la web…"
        );
    }
}
