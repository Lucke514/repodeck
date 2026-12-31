//! Una sesión de un agente de programación: su programa sin modificar, en su propia terminal, con
//! la cuenta de la persona. RepoDeck elige con qué opciones se abre y escucha lo que informa. Lo
//! propio de cada programa está en su carpeta.
//!
//! No sabe nada de la interfaz. Quien la use la dibuja con `terminal` y la mantiene al día con
//! `poll`.

pub(super) mod antigravity;
mod ask;
// Las pantallas no lo ven: usan la sesión común.
pub(super) mod claude;
pub(super) mod codex;
mod options;
pub mod readiness;
mod status_line;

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
pub use options::{
    Catalog, Catalogs, Effort, Mode, ModelChoice, Options, catalog, defaults, is_model, modes,
    reports_settings,
};

/// Cuánto se espera a que cierre la sesión anterior antes de abrir la siguiente.
pub const CLOSING: Duration = Duration::from_secs(5);
/// Si termina antes de esto al abrirla con algo, no lo aceptó.
pub const TOO_SOON: Duration = Duration::from_secs(5);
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
    Claude(Box<claude::Link>),
    Codex(codex::Link),
    Antigravity(antigravity::Link),
}

/// Lo que el programa avisa de la sesión.
enum Notice {
    /// La persona envió un pedido.
    Asked(Option<String>),
    /// Rige este modo. Nada, si no es uno de los que se ofrecen.
    Mode(Option<Mode>),
    /// Cuál es la conversación. Nada, si cambió y todavía no se sabe cuál es.
    Conversation(Option<String>),
    /// El nombre que el programa le da a la conversación.
    Named(String),
    /// Falló porque la cuenta llegó a su límite, con el mensaje del programa si lo trae.
    Limit(Option<String>),
    /// Falló por otra causa.
    NoLimit,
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
    /// El de la conversación. Falta mientras el programa no lo informe.
    id: Option<String>,
    /// Lo que se eligió al abrirla.
    options: Options,
    /// Un cambio que espera a que el agente termine.
    pending: Option<Options>,
    reopening: Option<Reopening>,
    facts: Facts,
    mode: Option<Mode>,
    /// El último fallo fue por el límite de la cuenta, con su mensaje si vino con él.
    limit: Option<Option<String>>,
    /// Quedó rigiendo algo distinto de lo pedido.
    unmet: bool,
    /// Ya tiene algo que retomar.
    talked: bool,
    title: String,
    /// El pedido con que se abrió, sin enviar.
    draft: Option<String>,
    /// El pedido que recibió al abrirse, si su conversación no se lee.
    opening: Option<String>,
    /// Alguna vez trabajó o terminó algo.
    has_begun: bool,
    /// El mensaje con que siguió el trabajo de otro, para no tomar su comienzo como nombre.
    echo: Option<String>,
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
        let opening = match &start {
            Start::New(prompt) | Start::Resume { prompt, .. }
                if provider != Provider::Claude && !prompt.trim().is_empty() =>
            {
                Some(prompt.clone())
            }
            _ => None,
        };
        let opened = match provider {
            Provider::Claude => {
                claude::Link::open(ctx, tools, guard, &place, &options, start).map(|opened| {
                    let link = Link::Claude(Box::new(opened.link));
                    (link, opened.terminal, opened.id, opened.warning)
                })
            }
            Provider::Codex => codex::Link::open(ctx, tools, guard, &place, &options, start)
                .map(|(link, terminal, id)| (Link::Codex(link), terminal, id, None)),
            Provider::Antigravity => {
                antigravity::Link::open(ctx, tools, guard, &place, &options, start)
                    .map(|(link, terminal, id)| (Link::Antigravity(link), terminal, id, None))
            }
        };
        let (link, terminal, id, warning) =
            opened.map_err(|err| t!("error.terminal", err = err).into_owned())?;
        Ok(Self {
            terminal,
            warning,
            tools: tools.clone(),
            guard: guard.clone(),
            provider,
            link,
            place,
            id,
            options,
            pending: None,
            reopening: None,
            facts: Facts::default(),
            mode: None,
            limit: None,
            unmet: false,
            talked,
            title,
            draft,
            opening,
            has_begun: false,
            echo: None,
            opened: Instant::now(),
        })
    }

    /// Pone al día lo que informó el agente, y hace los cambios que esperaban. Si la reabre para
    /// aplicar uno, entrega lo que hacía justo antes: después ya no se puede saber.
    pub fn poll(&mut self, ctx: &Context) -> Option<Activity> {
        let before = self.activity();
        let titles = self.terminal.poll();
        // Solo al empezar: el aviso del límite puede llegar cuando todavía informa que trabaja.
        if before != Activity::Working && self.activity() == Activity::Working {
            self.limit = None;
        }
        // El de Codex se lee de la pantalla: vale mientras siga cortado, aunque salga de ella.
        let state = self.terminal.report().map(|report| report.state);
        if self.provider == Provider::Codex && state != Some(State::Error) {
            self.limit = None;
        }
        self.talked |= self.activity() == Activity::Working;
        self.has_begun |= matches!(self.activity(), Activity::Working | Activity::Done);
        let mut said = None;
        let notices = match &mut self.link {
            Link::Claude(link) => link.hear(&self.terminal),
            Link::Codex(link) => {
                let mut notices = link.hear(&titles);
                notices.extend(codex::limit_notice(&self.terminal));
                notices
            }
            Link::Antigravity(link) => {
                let (notices, facts) = link.hear(ctx, &self.terminal);
                said = facts;
                notices
            }
        };
        if let Some(facts) = said {
            self.learn(facts);
        }
        for notice in notices {
            self.hear(notice);
        }
        // Sigue abierto con una conversación nueva, que no es la que se pidió.
        if self.is_lost() && self.terminal.is_running() {
            self.stop();
        }
        if let Link::Claude(link) = &mut self.link
            && link.is_due()
        {
            if let Some(facts) = link.facts() {
                self.learn(facts);
            }
            let activity = self.activity();
            // Mientras se cierra, lo que muestre la terminal ya no espera a nadie.
            let is_busy = activity == Activity::Working || self.reopening.is_some();
            let is_blocked = matches!(activity, Activity::Waiting(_));
            if let Link::Claude(link) = &mut self.link {
                link.dialogue.look(&self.terminal, is_busy, is_blocked);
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
        matches!(self.link, Link::Claude(_))
            && self.draft.is_some()
            && self.opened.elapsed() < TOO_SOON
            && self.activity() == Activity::Cut
            && !self.terminal.is_running()
    }

    /// El pedido que el agente no aceptó, para entregárselo a la persona de otra forma.
    pub fn take_refused_draft(&mut self) -> Option<String> {
        // Codex y Antigravity no tienen cómo dejar un pedido escrito: se abrieron sin él.
        if matches!(self.link, Link::Codex(_) | Link::Antigravity(_)) || self.is_draft_refused() {
            return self.draft.take();
        }
        None
    }

    /// Lo que se entiende de la conversación. De Codex y Antigravity no se lee: se ve en su
    /// terminal.
    fn dialogue(&self) -> Option<&claude::Dialogue> {
        match &self.link {
            Link::Claude(link) => Some(&link.dialogue),
            Link::Codex(_) | Link::Antigravity(_) => None,
        }
    }

    fn dialogue_mut(&mut self) -> Option<&mut claude::Dialogue> {
        match &mut self.link {
            Link::Claude(link) => Some(&mut link.dialogue),
            Link::Codex(_) | Link::Antigravity(_) => None,
        }
    }

    /// Si su conversación se puede ver aparte de la terminal.
    pub fn has_conversation(&self) -> bool {
        self.dialogue().is_some()
    }

    /// Lo conversado.
    pub fn blocks(&self) -> &[Block] {
        self.dialogue().map_or(&[], claude::Dialogue::blocks)
    }

    /// Lo que se envió y el agente todavía no recibe.
    pub fn sent(&self) -> impl Iterator<Item = &str> {
        self.dialogue().into_iter().flat_map(claude::Dialogue::sent)
    }

    /// El pedido que recibió al abrirse, solo de los que no dejan leer su conversación.
    pub fn opening(&self) -> Option<&str> {
        self.opening.as_deref()
    }

    /// Como `opening`, cuando ya se puso a trabajar en él: es lo único que confirma que lo tiene.
    pub fn begun(&self) -> Option<&str> {
        self.opening().filter(|_| self.has_begun)
    }

    /// Ya se puso a trabajar desde que se abrió.
    pub fn has_started(&self) -> bool {
        self.has_begun
    }

    /// El pedido con que se abrió, todavía sin enviar.
    pub fn draft(&self) -> Option<&str> {
        self.draft.as_deref()
    }

    /// Lo que espera a la persona.
    pub fn ask(&self) -> Option<&Ask> {
        self.dialogue()?.ask()
    }

    pub fn respond(&mut self, response: Response) {
        if let Some(dialogue) = self.dialogue_mut() {
            dialogue.respond(response);
        }
    }

    /// Lo que solo se puede responder en la terminal.
    pub fn demand(&self) -> Option<Demand> {
        self.dialogue()?.demand()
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
            // No se sabe qué hay escrito en la de Codex ni en la de Antigravity.
            Link::Codex(_) | Link::Antigravity(_) => None,
        }
    }

    /// Le envía un pedido, como si la persona lo escribiera en la terminal.
    pub fn say(&mut self, ctx: &Context, text: &str) {
        self.limit = None;
        // Borra el pedido con que se abrió, si todavía está escrito.
        let written = self.draft.take().unwrap_or_default();
        // A Codex y Antigravity no se les escribe: `is_input_empty` nunca lo permite.
        if let Link::Claude(link) = &mut self.link {
            link.dialogue.say(ctx, &self.terminal, text, &written);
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
                self.limit = None;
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
            Notice::Conversation(id) => {
                // Lo que se sabía de la anterior no vale para esta.
                if id.is_none() {
                    self.title.clear();
                    self.talked = false;
                }
                self.id = id;
            }
            Notice::Named(name) => self.name(name),
            Notice::Limit(message) => self.limit = Some(message),
            Notice::NoLimit => self.limit = None,
        }
    }

    /// El nombre que informa el programa. El comienzo del mensaje que recibió no es un nombre.
    fn name(&mut self, name: String) {
        if !self.is_echo(&name) {
            self.title = name;
        }
    }

    fn is_echo(&self, name: &str) -> bool {
        let Some(message) = &self.echo else {
            return false;
        };
        let name = spaced(name);
        let start = name
            .trim_end_matches('…')
            .trim_end_matches("...")
            .trim_end();
        !start.is_empty() && message.starts_with(start)
    }

    fn learn(&mut self, facts: Facts) {
        if let Some(id) = &facts.session
            && self.id.as_ref() != Some(id)
        {
            // Otra conversación en la misma sesión, si ya se sabía cuál era.
            if self.id.replace(id.clone()).is_some() {
                self.title.clear();
                self.talked = false;
            }
            if let Some(dialogue) = self.dialogue_mut() {
                dialogue.recall(id);
            }
        }
        if let Some(name) = &facts.name {
            self.name(name.clone());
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

    fn is_lost(&self) -> bool {
        matches!(&self.link, Link::Antigravity(link) if link.is_lost())
    }

    pub fn activity(&self) -> Activity {
        if self.is_lost() {
            return Activity::Cut;
        }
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
            Some(State::Blocked(Need::SignIn)) if matches!(&self.link, Link::Antigravity(link) if link.hides_sign_in()) => {
                Activity::Open
            }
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
        let status = self.terminal.status();
        let is_outdated = match self.link {
            Link::Claude(_) => false,
            Link::Codex(_) => codex::is_outdated(status, &text),
            Link::Antigravity(_) => antigravity::is_outdated(status, &text),
        };
        if is_outdated && let Some(needed) = readiness::minimum(self.provider) {
            let version = readiness::dotted(needed);
            let agent = self.provider.name();
            return Some(t!("agent.outdated", agent = agent, version = version).into_owned());
        }
        let last = text.lines().map(str::trim).rfind(|line| !line.is_empty());
        last.map(str::to_owned)
    }

    /// Lo que dijo el programa al llegar al límite de la cuenta, si es por eso que está cortado.
    /// Vacío, si no dijo nada.
    pub fn limit(&self) -> Option<String> {
        if self.activity() != Activity::Cut {
            return None;
        }
        let message = self.limit.as_ref()?.clone();
        // El de Claude Code puede llegar sin texto: también lo informa a la terminal.
        let reported = || self.terminal.report()?.message.clone();
        Some(message.or_else(reported).unwrap_or_default())
    }

    /// El agente ya no tiene esta conversación.
    pub fn is_forgotten(&self) -> bool {
        self.activity() == Activity::Cut
            && match self.link {
                Link::Claude(_) => claude::is_forgotten(&self.terminal.text()),
                Link::Codex(_) => codex::is_forgotten(&self.terminal.text()),
                Link::Antigravity(_) => self.is_lost(),
            }
    }

    pub fn provider(&self) -> Provider {
        self.provider
    }

    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    pub fn place(&self) -> &Place {
        &self.place
    }

    pub fn facts(&self) -> &Facts {
        &self.facts
    }

    /// Hay una conversación que se puede retomar: ya tiene algo y se sabe cuál es.
    pub fn can_resume(&self) -> bool {
        self.talked && self.id.is_some()
    }

    /// El que le da el agente o la persona; si no hay, el comienzo del pedido. Vacío, si todavía
    /// no hay ninguno.
    pub fn title(&self) -> &str {
        let own_title = match self.link {
            Link::Claude(_) => self.terminal.title().and_then(claude::own_title),
            // El de su terminal trae un identificador recortado: el nombre llega como aviso.
            Link::Codex(_) | Link::Antigravity(_) => None,
        };
        if self.facts.name.is_none()
            && let Some(title) = own_title
            && !self.is_echo(title)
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
        // En Antigravity el esfuerzo es parte del modelo.
        let is_in_model = self.provider == Provider::Antigravity && model.is_some();
        let effort = self.facts.effort.or(self.options.effort);
        Options {
            model,
            effort: effort.filter(|_| !is_in_model),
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

    pub fn stop(&mut self) -> Stopping {
        self.pending = None;
        self.reopening = None;
        self.terminal.stop()
    }

    /// Abre otro agente en la misma carpeta, para que siga este trabajo con `message`. La
    /// conversación conserva su nombre mientras el programa no le ponga otro.
    pub fn hand_over(
        &self,
        ctx: &Context,
        provider: Provider,
        options: Options,
        message: String,
    ) -> Result<Self, String> {
        let (tools, guard, place) = (&self.tools, &self.guard, self.place.clone());
        let echo = spaced(&message);
        let start = Start::New(message);
        let mut next = Self::open(ctx, tools, guard, provider, place, options, start)?;
        if !self.title().is_empty() {
            next.title = self.title().to_owned();
            next.echo = Some(echo);
        }
        Ok(next)
    }

    fn same(&self) -> Start {
        match &self.id {
            Some(id) if self.talked => Start::Resume {
                id: id.clone(),
                title: self.title().to_owned(),
                prompt: String::new(),
            },
            _ => Start::New(String::new()),
        }
    }

    /// El programa anterior sigue vivo después de `CLOSING`.
    pub fn warn_still_closing(&mut self) {
        self.warning = Some(t!("agent.still_closing").into_owned());
    }

    fn reopen(&mut self, options: Options, start: Start) {
        self.limit = None;
        self.warning = None;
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
        if !reopening.stopping.is_done() {
            // Nunca se abre con el anterior vivo. Queda cerrada, y reintentar vuelve a esperarlo.
            if reopening.since.elapsed() < CLOSING {
                ctx.request_repaint_after(Duration::from_millis(30));
            } else {
                self.reopening = None;
                self.warn_still_closing();
            }
            return;
        }
        let Some(Reopening { start, .. }) = self.reopening.take() else {
            return;
        };
        let (place, options) = (self.place.clone(), self.options.clone());
        let (tools, guard) = (&self.tools, &self.guard);
        let is_same = matches!(start, Start::Resume { .. });
        match Self::open(ctx, tools, guard, self.provider, place, options, start) {
            Ok(mut session) => {
                if is_same {
                    session.echo = self.echo.take();
                }
                *self = session;
            }
            Err(err) => self.warning = Some(err),
        }
    }
}

/// Con un solo espacio entre palabras.
fn spaced(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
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
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// Una sesión sobre un shell de mentira, que no corre ningún agente y se queda esperando.
    fn session(dir: &std::path::Path) -> Session {
        running(dir, Provider::Claude, "exec sleep 60")
    }

    /// Lo mismo, con un shell que hace lo que diga `script`.
    fn running(dir: &std::path::Path, provider: Provider, script: &str) -> Session {
        let shell = dir.join("bash");
        fs::write(&shell, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&shell, fs::Permissions::from_mode(0o755)).unwrap();
        let tools = Tools::new(shell.display().to_string(), CLOSING);
        let guard = Guard::new("/bin/true", dir, None);
        let place = Place {
            root: dir.to_owned(),
            cwd: dir.to_owned(),
        };
        let start = Start::New("Moneda".into());
        let ctx = Context::default();
        let options = Options::default();
        Session::open(&ctx, &tools, &guard, provider, place, options, start).unwrap()
    }

    /// Un programa que informa un estado, y pasa al siguiente cada vez que se le escribe una línea.
    fn informing(steps: &[(&str, &str)]) -> String {
        let steps = steps.iter().map(|(screen, state)| {
            format!(
                "printf '\\033[2J\\033[H%s\\r\\n\\033]7501;{state}\\007' \"{screen}\"; read line"
            )
        });
        let steps: Vec<_> = steps.collect();
        format!("{}; exec sleep 60", steps.join("; "))
    }

    fn wait(session: &mut Session, until: impl Fn(&Session) -> bool) {
        let ctx = Context::default();
        let since = Instant::now();
        while !until(session) {
            assert!(since.elapsed() < Duration::from_secs(10), "no llegó");
            std::thread::sleep(Duration::from_millis(10));
            session.poll(&ctx);
        }
    }

    fn next(session: &mut Session, activity: Activity) {
        session.terminal.send(b"\r".to_vec());
        wait(session, |session| session.activity() == activity);
    }

    #[test]
    fn a_claude_limit_lasts_until_it_works_again() {
        let dir = tempfile::tempdir().unwrap();
        // «sin cupo»
        let failed = "state=error:msg=c2luIGN1cG8=";
        let script = informing(&[
            ("", "state=working"),
            ("", failed),
            ("", "state=working"),
            ("", failed),
        ]);
        let mut session = running(dir.path(), Provider::Claude, &script);
        wait(&mut session, |it| it.activity() == Activity::Working);
        // El aviso llega antes que el estado, y trae el mensaje o no.
        session.hear(Notice::Limit(None));
        assert_eq!(session.limit(), None);
        next(&mut session, Activity::Cut);
        assert_eq!(session.limit().as_deref(), Some("sin cupo"));
        session.hear(Notice::Limit(Some("vuelve a las 9".into())));
        assert_eq!(session.limit().as_deref(), Some("vuelve a las 9"));

        // Volvió a trabajar y se cortó por otra causa, sin más avisos.
        next(&mut session, Activity::Working);
        next(&mut session, Activity::Cut);
        assert_eq!(session.limit(), None);
    }

    #[test]
    fn sending_a_request_or_failing_otherwise_forgets_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let script = informing(&[("", "state=error")]);
        let mut session = running(dir.path(), Provider::Claude, &script);
        wait(&mut session, |it| it.activity() == Activity::Cut);
        let reached = || Notice::Limit(Some("sin cupo".into()));
        let ctx = Context::default();
        for forget in [
            |it: &mut Session, _: &Context| it.hear(Notice::Asked(None)),
            |it: &mut Session, _: &Context| it.hear(Notice::NoLimit),
            |it: &mut Session, ctx: &Context| it.say(ctx, "sigue"),
            |it: &mut Session, _: &Context| it.resume(),
        ] {
            session.hear(reached());
            forget(&mut session, &ctx);
            assert_eq!(session.limit, None);
        }
    }

    #[test]
    fn a_codex_limit_needs_the_error_and_the_text() {
        let dir = tempfile::tempdir().unwrap();
        let said = "■ You’ve hit your usage limit. Try again at 9:18 PM.";
        let script = informing(&[
            (said, "state=working"),
            (said, "state=error"),
            ("", "state=error:x=1"),
            (said, "state=working"),
            ("stream disconnected", "state=error"),
        ]);
        let mut session = running(dir.path(), Provider::Codex, &script);
        wait(&mut session, |it| it.activity() == Activity::Working);
        assert_eq!(session.limit(), None);
        next(&mut session, Activity::Cut);
        wait(&mut session, |it| it.limit().is_some());
        // La marca no es parte del aviso.
        let said = said.trim_start_matches("■ ");
        assert_eq!(session.limit().as_deref(), Some(said));
        // El texto sale de la pantalla y sigue cortado: el límite no se olvida.
        session.terminal.send(b"\r".to_vec());
        wait(&mut session, |it| {
            !it.terminal.text().contains("usage limit")
        });
        assert_eq!(session.limit().as_deref(), Some(said));
        next(&mut session, Activity::Working);
        assert_eq!(session.limit(), None);
        next(&mut session, Activity::Cut);
        assert_eq!(session.limit(), None);
    }

    fn informed(id: &str) -> Facts {
        Facts {
            session: Some(id.into()),
            ..Facts::default()
        }
    }

    #[test]
    fn without_an_id_there_is_nothing_to_resume() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = session(dir.path());
        session.id = None;
        assert!(!session.can_resume());
        assert_eq!(session.same(), Start::New(String::new()));

        // El primero que informa es el de esta conversación: no borra nada.
        session.learn(informed("uno"));
        assert_eq!(session.id(), Some("uno"));
        assert!(session.can_resume());
        assert_eq!(session.title(), "Moneda");

        session.learn(informed("dos"));
        assert_eq!(session.id(), Some("dos"));
        assert!(!session.can_resume());
        assert_eq!(session.title(), "");
    }

    #[test]
    fn antigravity_keeps_the_informed_model_without_a_separate_effort() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = session(dir.path());
        session.provider = Provider::Antigravity;
        session.options.effort = Some(Effort::High);
        assert_eq!(session.current().effort, Some(Effort::High));
        session.learn(Facts {
            model: Some(Model {
                id: "informado-low".into(),
                name: "Informado (Low)".into(),
            }),
            effort: Some(Effort::Low),
            ..Facts::default()
        });
        let current = session.current();
        assert_eq!(current.model.as_deref(), Some("informado-low"));
        assert_eq!(current.effort, None);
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
}
