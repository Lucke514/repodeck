//! Cuándo se verifica el trabajo de los agentes de un workspace, y con qué resultado. Se mira la
//! huella de cada repo que declara verificaciones al empezar y al terminar un turno: lo que cambió
//! queda pendiente hasta tener un resultado que valga para ese contenido y esos comandos.
//!
//! Todo lo que lee del disco o corre lo hace en otros hilos: aquí nada espera.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use eframe::egui::Context;

use crate::core::checks::Check;
use crate::core::workspace::Workspace;
use crate::services::accepted_checks::{AcceptedChecks, State, Unknown};
use crate::services::agent::Activity;
use crate::services::check_run::{self, CheckRun, End};
use crate::services::fingerprint;
use crate::services::task::Task;
use crate::services::tools::Tools;

/// Cuántos repos se verifican a la vez, entre todos los workspaces.
pub(super) const AT_ONCE: usize = 2;
/// De cuántos repos se toma la huella a la vez.
const LOOKS_AT_ONCE: usize = 4;
/// Cuánto se espera la huella de un repo. Sin ella, cuenta como cambiado.
const LOOK_LIMIT: Duration = Duration::from_secs(30);

/// Las verificaciones de cada repo que declara alguna, o por qué no se sabe.
pub type Declared = Result<BTreeMap<String, State>, Unknown>;

/// Lo que se lee de un workspace en otro hilo.
struct Look {
    /// En qué orden partió: una que llega tarde no pisa a otra que partió después.
    number: u64,
    declared: Declared,
    /// La huella de cada repo mirado que está clonado.
    prints: BTreeMap<String, Option<String>>,
}

/// Mira los repos de `repos` que declaran verificaciones; con el archivo sin poder leerse, todos,
/// para no perder lo que cambió. Sin verificaciones no corre ningún programa.
fn look(
    accepted: &AcceptedChecks,
    tools: &Tools,
    root: &Path,
    (number, repos): (u64, Vec<(String, PathBuf)>),
) -> Look {
    let declared = accepted.read(root);
    let known = declared.as_ref().ok();
    let repos: Vec<_> = repos
        .into_iter()
        .filter(|(name, path)| {
            known.is_none_or(|declared| declared.contains_key(name)) && path.join(".git").exists()
        })
        .collect();
    let share = repos.len().div_ceil(LOOKS_AT_ONCE).max(1);
    let prints = thread::scope(|scope| {
        let read = |(name, path): &(String, PathBuf)| {
            (name.clone(), fingerprint::read(path, LOOK_LIMIT, tools))
        };
        let lookers: Vec<_> = repos
            .chunks(share)
            .map(|part| scope.spawn(move || part.iter().map(read).collect::<Vec<_>>()))
            .collect();
        let found = lookers.into_iter().map(thread::ScopedJoinHandle::join);
        found.flat_map(Result::unwrap_or_default).collect()
    });
    Look {
        number,
        declared,
        prints,
    }
}

/// Una mirada que llega de otro hilo.
enum Seen {
    Waiting(Task<Look>),
    Here(Look),
}

impl Seen {
    fn spawn(
        ctx: &Context,
        accepted: &AcceptedChecks,
        tools: &Tools,
        workspace: &Workspace,
        number: u64,
    ) -> Self {
        let (accepted, tools) = (accepted.clone(), tools.clone());
        let root = workspace.root.clone();
        let repos = workspace
            .repos
            .iter()
            .map(|repo| (repo.name.clone(), workspace.path_of(repo)))
            .collect();
        let look = move || look(&accepted, &tools, &root, (number, repos));
        Self::Waiting(Task::spawn(ctx, look))
    }

    /// Responde con la mirada cuando recién llega.
    fn poll(&mut self) -> Option<&Look> {
        let Self::Waiting(task) = self else {
            return None;
        };
        let look = task.poll()?;
        *self = Self::Here(look);
        self.get()
    }

    fn get(&self) -> Option<&Look> {
        match self {
            Self::Waiting(_) => None,
            Self::Here(look) => Some(look),
        }
    }
}

/// Un turno de un agente: desde que se pone a trabajar hasta que deja de hacerlo.
struct Turn {
    /// El número de su mirada inicial: lo distingue de los demás turnos.
    number: u64,
    agent: u64,
    before: Seen,
    /// Si terminó bien, y lo que había al terminar.
    after: Option<(bool, Seen)>,
    /// Se le vio trabajar o esperar una respuesta, no solo abierto.
    worked: bool,
}

struct Agent {
    /// El repo donde trabaja. Sin uno, en todo el workspace.
    place: Option<String>,
    activity: Activity,
    /// Los repos que cambiaron mientras trabajaba.
    touched: BTreeSet<String>,
}

impl Agent {
    fn is_working(&self) -> bool {
        matches!(self.activity, Activity::Working | Activity::Waiting(_))
    }

    fn is_in(&self, repo: &str) -> bool {
        self.place.as_deref().is_none_or(|place| place == repo)
    }
}

/// Una verificación de un repo, en una corrida.
pub struct Item {
    pub check: Check,
    /// Sin ella, todavía no parte. Dice cómo terminó, cuánto tardó y lo que escribió.
    pub run: Option<CheckRun>,
}

/// Las verificaciones de un repo, corriendo o terminadas.
#[derive(Default)]
pub struct Report {
    /// En el orden en que corren.
    pub items: Vec<Item>,
    /// Cambiaron archivos del repo mientras corría, sin un agente trabajando ahí.
    pub changed_files: bool,
    /// El contenido con que partió.
    from: Option<String>,
    /// El contenido para el que vale. Sin saberlo, no se reutiliza.
    print: Option<String>,
    /// Los turnos, por su número, que seguían abiertos en algún momento mientras corría.
    crossed: BTreeSet<u64>,
}

impl Report {
    fn is_for(&self, checks: &[Check]) -> bool {
        let ran = self.items.iter().map(|item| &item.check.command);
        ran.eq(checks.iter().map(|check| &check.command))
    }

    /// Ya dice cómo está este contenido con estos comandos.
    fn covers(&self, print: Option<&str>, checks: &[Check]) -> bool {
        print.is_some() && self.print.as_deref() == print && self.is_for(checks)
    }

    fn is_running(&self) -> bool {
        let mut runs = self.items.iter().filter_map(|item| item.run.as_ref());
        runs.any(|run| run.finished().is_none())
    }

    /// Dónde está la primera que falló, entre las que terminaron.
    fn failed(&self) -> Option<usize> {
        self.items.iter().position(|item| {
            let finished = item.run.as_ref().and_then(CheckRun::finished);
            finished.is_some_and(|finished| finished.end != End::Exited(0))
        })
    }
}

enum Step {
    /// Releyendo lo aceptado y la huella.
    Preparing(Task<Look>),
    Running,
    /// Con todo corrido, mirando si el contenido sigue igual.
    /// Con el número de la mirada.
    Closing(u64, Task<Option<String>>),
}

/// La corrida de un repo. Ocupa uno de los lugares.
struct Job {
    path: PathBuf,
    step: Step,
    report: Report,
    /// Los agentes del repo, o de todo el workspace, que trabajaron durante la corrida.
    workers: BTreeSet<u64>,
    /// Partió aunque ya hubiera un resultado que valía.
    is_forced: bool,
    /// Se detuvo: queda hasta que no quede nada corriendo.
    cancelled: bool,
}

#[derive(Default)]
struct Tracked {
    /// Cambió y ningún resultado vale todavía.
    unverified: bool,
    /// Corre aunque haya un resultado que valga.
    forced: bool,
    /// El contenido cambió mientras corría y había agentes trabajando: espera a que terminen.
    waits_for: BTreeSet<u64>,
    job: Option<Job>,
    /// El último resultado completo.
    last: Option<Report>,
}

/// Lo que la fila de un agente dice de sus verificaciones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Summary {
    /// No hay nada que decir.
    None,
    /// Falta que alguien acepte los comandos.
    Unaccepted,
    Verifying,
    Passed,
    /// La primera que falló.
    Failed {
        check: String,
        repo: String,
    },
}

/// Las verificaciones de un workspace.
pub struct Verification {
    accepted: AcceptedChecks,
    declared: Declared,
    agents: HashMap<u64, Agent>,
    turns: Vec<Turn>,
    repos: BTreeMap<String, Tracked>,
    /// Los repos por verificar, en el orden en que se pidieron.
    queue: VecDeque<String>,
    /// La huella de cada repo en la mirada que partió después entre las que llegaron, con su número.
    known: BTreeMap<String, (u64, String)>,
    /// Cuántas miradas han partido.
    looks: u64,
    /// Los que cambiaron y ya no son del workspace.
    gone: BTreeSet<String>,
    /// Cuánto puede tardar cada comando.
    limit: Duration,
}

impl Verification {
    pub(super) fn new(accepted: AcceptedChecks) -> Self {
        Self {
            accepted,
            declared: Ok(BTreeMap::new()),
            agents: HashMap::new(),
            turns: Vec::new(),
            repos: BTreeMap::new(),
            queue: VecDeque::new(),
            known: BTreeMap::new(),
            looks: 0,
            gone: BTreeSet::new(),
            limit: check_run::LIMIT,
        }
    }

    /// Para probar, sin esperar tanto, lo que pasa al acabarse el tiempo.
    #[doc(hidden)]
    pub fn set_limit(&mut self, limit: Duration) {
        self.limit = limit;
    }

    pub(super) fn accepted(&self) -> &AcceptedChecks {
        &self.accepted
    }

    /// Lo último que se leyó del archivo y de lo aceptado. Un resultado de otros comandos deja de
    /// valer.
    pub(super) fn declare(&mut self, declared: Declared) {
        self.declared = declared;
        let Ok(declared) = &self.declared else {
            return;
        };
        for (name, state) in declared {
            let Some(tracked) = self.repos.get_mut(name) else {
                continue;
            };
            let old = |last: &Report| !last.is_for(state.checks());
            if tracked.last.as_ref().is_some_and(old) {
                tracked.last = None;
                tracked.unverified = true;
                if self.agents.values().any(|it| it.touched.contains(name)) {
                    enqueue(&mut self.queue, name);
                }
            }
        }
    }

    /// Deja de verificar lo que ya no es del workspace.
    pub(super) fn follow(&mut self, workspace: &Workspace) {
        let is_gone = |name: &&String| !workspace.repos.iter().any(|repo| repo.name == **name);
        self.gone = self.repos.keys().filter(is_gone).cloned().collect();
        // Lo pedido queda en la cola, para cuando vuelva.
        for name in self.gone.clone() {
            if self.hold(&name) {
                enqueue(&mut self.queue, &name);
            }
        }
    }

    /// Lo que está haciendo un agente ahora. Abierto sin informar más también abre un turno: puede
    /// estar trabajando.
    pub(super) fn observe(
        &mut self,
        ctx: &Context,
        tools: &Tools,
        workspace: &Workspace,
        id: u64,
        place: Option<&str>,
        activity: Activity,
    ) {
        let before = self.agents.get(&id).map(|agent| agent.activity);
        if before == Some(activity) {
            return;
        }
        let was_working = self.agents.get(&id).is_some_and(Agent::is_working);
        let agent = self.agents.entry(id).or_insert_with(|| Agent {
            place: place.map(str::to_owned),
            activity,
            touched: BTreeSet::new(),
        });
        agent.activity = activity;
        let is_working = agent.is_working();
        if is_working && !was_working {
            self.stop_for(id);
            let agent = self.agents.get(&id);
            for (name, tracked) in &mut self.repos {
                if let Some(job) = &mut tracked.job
                    && agent.is_some_and(|agent| agent.is_in(name))
                {
                    job.workers.insert(id);
                }
            }
        }

        let open = self
            .turns
            .iter()
            .position(|turn| turn.agent == id && turn.after.is_none());
        let is_busy = is_working || activity == Activity::Open;
        match open {
            None if is_busy => {
                let number = self.next_look();
                let jobs = self.repos.values_mut().filter_map(|it| it.job.as_mut());
                for job in jobs {
                    job.report.crossed.insert(number);
                }
                self.turns.push(Turn {
                    number,
                    agent: id,
                    before: Seen::spawn(ctx, &self.accepted, tools, workspace, number),
                    after: None,
                    worked: is_working,
                });
            }
            None => {}
            Some(at) if is_busy => self.turns[at].worked |= is_working,
            // Quien al abrirse informa que no hace nada no ha trabajado.
            Some(at)
                if activity == Activity::Idle
                    && before == Some(Activity::Open)
                    && !self.turns[at].worked =>
            {
                self.turns.remove(at);
            }
            Some(at) => {
                let finished = matches!(activity, Activity::Done | Activity::Idle);
                let number = self.next_look();
                let after = Seen::spawn(ctx, &self.accepted, tools, workspace, number);
                self.turns[at].after = Some((finished, after));
            }
        }
    }

    fn next_look(&mut self) -> u64 {
        self.looks += 1;
        self.looks
    }

    /// Recibe lo que llegó de otros hilos y hace avanzar las corridas.
    pub(super) fn poll(&mut self, ctx: &Context, tools: &Tools) {
        for turn in &mut self.turns {
            if let Some(look) = turn.before.poll() {
                remember(&mut self.known, look);
            }
            if let Some((_, after)) = &mut turn.after
                && let Some(look) = after.poll()
            {
                remember(&mut self.known, look);
            }
        }
        let is_complete = |turn: &mut Turn| {
            let after = turn.after.as_ref();
            turn.before.get().is_some() && after.is_some_and(|(_, after)| after.get().is_some())
        };
        let complete: Vec<_> = self.turns.extract_if(.., is_complete).collect();
        for turn in complete {
            self.compare(turn);
        }

        let running: Vec<_> = self
            .repos
            .iter()
            .filter(|(_, tracked)| tracked.job.is_some())
            .map(|(name, _)| name.clone())
            .collect();
        for name in running {
            let Some(tracked) = self.repos.get_mut(&name) else {
                continue;
            };
            let Some(job) = tracked.job.take() else {
                continue;
            };
            let job = self.advance(ctx, tools, &name, job);
            if let Some(tracked) = self.repos.get_mut(&name) {
                tracked.job = job;
            }
        }
    }

    /// Anota lo que cambió durante un turno y, si terminó bien, pide verificarlo.
    fn compare(&mut self, turn: Turn) {
        let (Some(before), Some((finished, Seen::Here(after)))) = (turn.before.get(), turn.after)
        else {
            return;
        };
        let changed: Vec<_> = after
            .prints
            .iter()
            .filter(|(name, print)| print.is_none() || before.prints.get(*name) != Some(*print))
            .collect();
        self.declare(after.declared.clone());
        let Some(agent) = self.agents.get_mut(&turn.agent) else {
            return;
        };
        for (name, print) in changed {
            agent.touched.insert(name.clone());
            let declared = self.declared.as_ref().ok();
            let checks = declared.and_then(|declared| declared.get(name));
            let tracked = self.repos.entry(name.clone()).or_default();
            // Si la mirada llegó tarde, vale lo que vio una que partió después.
            let newer = self.known.get(name).filter(|(at, _)| *at > after.number);
            let print = newer.map_or(print.as_deref(), |(_, print)| Some(print));
            // La corrida con que se cruzó este turno: la que corre o, si no, la del último resultado.
            let running = tracked
                .job
                .as_ref()
                .filter(|job| !job.cancelled && !matches!(job.step, Step::Preparing(_)));
            let crossed = running
                .map(|job| &job.report)
                .or(tracked.last.as_ref())
                .filter(|report| report.crossed.contains(&turn.number));
            let is_from = crossed.map(|report| print.is_some() && report.from.as_deref() == print);
            // No se sabe si el cambio es suyo: se verifica otra vez.
            if finished && is_from == Some(false) {
                (tracked.unverified, tracked.forced) = (true, true);
                continue;
            }
            if let Some(last) = &mut tracked.last
                && is_from == Some(true)
                && last.crossed.contains(&turn.number)
            {
                // Volvió a lo que había al partir: eso es lo que se probó.
                last.print.clone_from(&last.from);
            }
            // Puede haber vuelto a algo que ya se verificó, o haberlo visto otro agente.
            tracked.unverified = !tracked
                .last
                .as_ref()
                .is_some_and(|last| checks.is_some_and(|state| last.covers(print, state.checks())));
        }
        // Cortado o cerrado no se verifica solo. Si ya sigue en otra cosa, lo que él impide verificar
        // será al terminarla.
        if !finished {
            return;
        }
        let is_working = agent.is_working();
        for name in agent.touched.clone() {
            let is_pending = |it: &Tracked| it.unverified || it.forced;
            if self.repos.get(&name).is_some_and(is_pending)
                && !(is_working && self.blocks(turn.agent, &name))
            {
                enqueue(&mut self.queue, &name);
            }
        }
    }

    /// Lo que sigue de una corrida. Nada, si terminó.
    fn advance(&mut self, ctx: &Context, tools: &Tools, name: &str, mut job: Job) -> Option<Job> {
        if job.cancelled {
            return job.report.is_running().then_some(job);
        }
        if let Step::Preparing(task) = &mut job.step {
            let Some(mut look) = task.poll() else {
                return Some(job);
            };
            // Lo aceptado recién leído: es exactamente lo que se corre.
            remember(&mut self.known, &look);
            let declared = look.declared.as_ref().ok();
            let state = declared.and_then(|declared| declared.get(name)).cloned();
            self.declare(look.declared);
            let Some(State::Accepted(checks)) = state else {
                // Falta aceptarlo o no se pudo leer: sigue esperando.
                enqueue(&mut self.queue, name);
                return None;
            };
            // Sin huella en la mirada, no está clonado.
            let print = look.prints.remove(name)?;
            let tracked = self.repos.get_mut(name)?;
            let forced = std::mem::take(&mut tracked.forced);
            let last = tracked.last.as_ref();
            if !forced && last.is_some_and(|last| last.covers(print.as_deref(), &checks)) {
                tracked.unverified = false;
                return None;
            }
            job.is_forced = forced;
            job.report.from = print;
            let items = checks.into_iter();
            job.report.items = items.map(|check| Item { check, run: None }).collect();
            job.step = Step::Running;
        }
        if matches!(job.step, Step::Running) {
            // La que corre o la siguiente. Una que falla no detiene a las demás.
            let next = job.report.items.iter_mut().find(|item| {
                let run = item.run.as_ref();
                run.is_none_or(|run| run.finished().is_none())
            });
            if let Some(Item { check, run }) = next {
                run.get_or_insert_with(|| {
                    CheckRun::start(ctx, tools, &job.path, &check.command, self.limit)
                });
                return Some(job);
            }
            let (path, tools) = (job.path.clone(), tools.clone());
            let task = Task::spawn(ctx, move || fingerprint::read(&path, LOOK_LIMIT, &tools));
            job.step = Step::Closing(self.next_look(), task);
        }
        let Step::Closing(number, task) = &mut job.step else {
            return Some(job);
        };
        let Some(after) = task.poll() else {
            return Some(job);
        };
        let tracked = self.repos.get_mut(name)?;
        let known = job.report.from.is_some();
        let is_same = known && job.report.from == after;
        if let Some(after) = &after {
            note(&mut self.known, name, *number, after);
        }
        if !is_same && !job.workers.is_empty() {
            tracked.unverified = true;
            tracked.forced |= job.is_forced;
            tracked.waits_for = job.workers;
            enqueue(&mut self.queue, name);
            return None;
        }
        // Lo pedido mientras corría sigue pendiente.
        tracked.unverified = tracked.forced;
        tracked.waits_for.clear();
        job.report.changed_files = !is_same && known && after.is_some();
        job.report.print = after;
        tracked.last = Some(job.report);
        None
    }

    /// Lo que cambió mientras corría espera a quienes trabajaban, y a quien trabaje ahí.
    fn holds_back(&self, tracked: &Tracked, repo: &str) -> bool {
        let mut agents = self.agents.iter();
        !tracked.waits_for.is_empty()
            && agents.any(|(id, agent)| {
                agent.is_working() && (agent.is_in(repo) || tracked.waits_for.contains(id))
            })
    }

    /// Otro agente, que no está trabajando, también cambió `repo`: espera su resultado.
    fn is_awaited(&self, id: u64, repo: &str) -> bool {
        self.agents.iter().any(|(other, agent)| {
            *other != id && !agent.is_working() && agent.touched.contains(repo)
        })
    }

    /// Si el agente, al trabajar, impide verificar `repo`: lo cambió y, o trabaja ahí, o ningún
    /// otro que lo cambió está esperando el resultado.
    fn blocks(&self, id: u64, repo: &str) -> bool {
        self.agents.get(&id).is_some_and(|agent| {
            agent.touched.contains(repo) && (agent.is_in(repo) || !self.is_awaited(id, repo))
        })
    }

    /// El agente volvió a trabajar: se detiene lo que corre y lo que esperaba de lo que cambió.
    fn stop_for(&mut self, id: u64) {
        let Some(agent) = self.agents.get(&id) else {
            return;
        };
        let touched = agent.touched.iter();
        let blocked: Vec<_> = touched
            .filter(|repo| self.blocks(id, repo))
            .cloned()
            .collect();
        for repo in blocked {
            // Lo pedido sigue en la cola si otro lo espera: este puede cortarse.
            if self.hold(&repo) && self.is_awaited(id, &repo) {
                enqueue(&mut self.queue, &repo);
            }
        }
    }

    /// Detiene lo pedido de un repo y lo deja pendiente. Responde si había algo pedido.
    fn hold(&mut self, name: &str) -> bool {
        let is_queued = self.queue.iter().any(|queued| queued == name);
        let Some(tracked) = self.repos.get(name) else {
            return false;
        };
        let running = tracked.job.as_ref().filter(|job| !job.cancelled);
        let forced = tracked.forced || running.is_some_and(|job| job.is_forced);
        let was_asked = is_queued || running.is_some();
        self.cancel(name);
        if was_asked && let Some(tracked) = self.repos.get_mut(name) {
            (tracked.unverified, tracked.forced) = (true, forced);
        }
        was_asked
    }

    /// Detiene la corrida de un repo sin esperarla, y lo saca de la cola. No cuenta como fallo.
    fn cancel(&mut self, name: &str) {
        self.queue.retain(|queued| queued != name);
        let Some(tracked) = self.repos.get_mut(name) else {
            return;
        };
        tracked.forced = false;
        match &mut tracked.job {
            // Soltarla esperaría a sus procesos: se suelta cuando terminen.
            Some(job) if job.report.is_running() => {
                job.cancelled = true;
                let items = job.report.items.iter();
                items
                    .filter_map(|item| item.run.as_ref())
                    .for_each(CheckRun::stop);
            }
            _ => tracked.job = None,
        }
    }

    /// Cuántos repos ocupan un lugar.
    pub(super) fn running(&self) -> usize {
        let repos = self.repos.values();
        repos.filter(|tracked| tracked.job.is_some()).count()
    }

    /// Parte con el primero de la cola que pueda. Responde si había uno.
    pub(super) fn start_next(
        &mut self,
        ctx: &Context,
        tools: &Tools,
        workspace: &Workspace,
    ) -> bool {
        let Ok(declared) = &self.declared else {
            return false;
        };
        let may_start = |name: &String| {
            let tracked = self.repos.get(name);
            matches!(declared.get(name), Some(State::Accepted(_)))
                && tracked.is_some_and(|it| it.job.is_none() && !self.holds_back(it, name))
                && !self
                    .agents
                    .iter()
                    .any(|(id, agent)| agent.is_working() && self.blocks(*id, name))
        };
        let found = self.queue.iter().enumerate().find_map(|(at, name)| {
            let repo = workspace.repos.iter().find(|repo| repo.name == *name)?;
            may_start(name).then(|| (at, workspace.path_of(repo)))
        });
        let Some((at, path)) = found else {
            return false;
        };
        let Some(name) = self.queue.remove(at) else {
            return false;
        };
        let (accepted, tools) = (self.accepted.clone(), tools.clone());
        let root = workspace.root.clone();
        let repos = (self.next_look(), vec![(name.clone(), path.clone())]);
        let task = Task::spawn(ctx, move || look(&accepted, &tools, &root, repos));
        let agents = self.agents.iter();
        let working = agents.filter(|(_, agent)| agent.is_working() && agent.is_in(&name));
        let workers = working.map(|(id, _)| *id).collect();
        let open = self.turns.iter().filter(|turn| turn.after.is_none());
        let report = Report {
            crossed: open.map(|turn| turn.number).collect(),
            ..Report::default()
        };
        if let Some(tracked) = self.repos.get_mut(&name) {
            tracked.job = Some(Job {
                path,
                step: Step::Preparing(task),
                report,
                workers,
                is_forced: false,
                cancelled: false,
            });
        }
        true
    }

    /// Libera lo de un agente que se cerró: lo que solo él esperaba se detiene.
    pub(super) fn forget(&mut self, id: u64) {
        self.turns.retain(|turn| turn.agent != id);
        let Some(agent) = self.agents.remove(&id) else {
            return;
        };
        for repo in agent.touched {
            if !self.agents.values().any(|it| it.touched.contains(&repo)) {
                self.cancel(&repo);
            }
        }
    }

    /// Verifica los repos que cambió este agente, aunque nada haya cambiado desde la última vez.
    pub fn verify_now(&mut self, id: u64) {
        let Some(agent) = self.agents.get(&id) else {
            return;
        };
        for name in &agent.touched {
            if let Some(tracked) = self.repos.get_mut(name) {
                tracked.forced = true;
                enqueue(&mut self.queue, name);
            }
        }
    }

    /// Todavía se está mirando qué había al empezar o al terminar algún turno.
    pub fn is_looking(&self) -> bool {
        self.turns.iter().any(|turn| {
            let after = turn.after.as_ref();
            turn.before.get().is_none() || after.is_some_and(|(_, after)| after.get().is_none())
        })
    }

    /// Por qué no se sabe qué se puede correr, si es así.
    pub fn unknown(&self) -> Option<&Unknown> {
        self.declared.as_ref().err()
    }

    /// Los repos con verificaciones que cambió este agente, por nombre.
    pub fn repos_of(&self, id: u64) -> impl Iterator<Item = &str> {
        let touched = self.agents.get(&id).map(|agent| &agent.touched);
        let declared = self.declared.as_ref().ok();
        let touched = touched.into_iter().flatten();
        touched
            .filter(move |name| {
                let is_declared = declared.is_some_and(|declared| declared.contains_key(*name));
                is_declared && !self.gone.contains(*name)
            })
            .map(String::as_str)
    }

    /// Las verificaciones de un repo: las que corren o, sin ninguna, las últimas que terminaron.
    pub fn report(&self, repo: &str) -> Option<&Report> {
        let last = || self.repos.get(repo)?.last.as_ref();
        self.running_report(repo).or_else(last)
    }

    /// Las que están corriendo ahora, si ya se sabe cuáles son.
    pub fn running_report(&self, repo: &str) -> Option<&Report> {
        let job = self.repos.get(repo)?.job.as_ref();
        let job = job.filter(|job| !job.cancelled && !job.report.items.is_empty());
        job.map(|job| &job.report)
    }

    /// Lo que se sabe de las verificaciones que declara un repo.
    pub fn declared(&self, repo: &str) -> Option<&State> {
        self.declared.as_ref().ok()?.get(repo)
    }

    /// Las de este repo están corriendo o esperan su turno.
    pub fn is_coming(&self, repo: &str) -> bool {
        let job = self
            .repos
            .get(repo)
            .and_then(|tracked| tracked.job.as_ref());
        let is_running = job.is_some_and(|job| !job.cancelled);
        let is_queued = self.queue.iter().any(|queued| queued == repo);
        let is_accepted = matches!(self.declared(repo), Some(State::Accepted(_)));
        !self.gone.contains(repo) && (is_running || is_queued && is_accepted)
    }

    /// Si lo que entrega `report` es de lo que hay en el repo: lo que corre ahora, o un resultado
    /// después del cual no se vio cambiar nada.
    pub fn is_current(&self, repo: &str) -> bool {
        let tracked = self.repos.get(repo);
        self.running_report(repo).is_some()
            || tracked.is_some_and(|it| !it.unverified && !self.is_stale(repo, it))
    }

    /// Lo último que se vio del repo no es lo que se verificó.
    fn is_stale(&self, repo: &str, tracked: &Tracked) -> bool {
        let verified = tracked.last.as_ref().and_then(|last| last.print.as_ref());
        let known = self.known.get(repo);
        verified.zip(known).is_some_and(|(was, (_, is))| was != is)
    }

    /// Terminó un turno del agente y todavía se mira qué cambió.
    pub(super) fn is_comparing(&self, id: u64) -> bool {
        let mut turns = self.turns.iter();
        turns.any(|turn| turn.agent == id && turn.after.is_some())
    }

    /// Lo que se dice de un agente, por los repos que cambió.
    pub fn summary(&self, id: u64) -> Summary {
        let Ok(declared) = &self.declared else {
            return Summary::None;
        };
        // Lo anterior no dice nada del turno que se está comparando.
        if self.is_comparing(id) {
            return Summary::None;
        }
        let repos: Vec<_> = self
            .repos_of(id)
            .filter_map(|name| Some((name, self.repos.get(name)?, declared.get(name)?)))
            .collect();
        if repos.iter().any(|(name, ..)| self.is_coming(name)) {
            return Summary::Verifying;
        }
        // El resultado que vale para lo que hay, si lo hay.
        let current = |name: &str, tracked: &Tracked, state: &State| {
            let last = tracked.last.as_ref();
            self.is_current(name) && last.is_some_and(|last| last.is_for(state.checks()))
        };
        let failed = repos.iter().find_map(|&(name, tracked, state)| {
            let last = tracked.last.as_ref()?;
            let at = current(name, tracked, state)
                .then(|| last.failed())
                .flatten()?;
            Some(Summary::Failed {
                // Con el nombre que tiene hoy: no es parte de lo que se ejecuta.
                check: state.checks()[at].name.clone(),
                repo: name.to_owned(),
            })
        });
        if let Some(failed) = failed {
            return failed;
        }
        let missing: Vec<_> = repos
            .iter()
            .filter(|(name, tracked, state)| !current(name, tracked, state))
            .collect();
        if missing
            .iter()
            .any(|(_, _, state)| matches!(state, State::Pending { .. }))
        {
            Summary::Unaccepted
        } else if repos.is_empty() || !missing.is_empty() {
            Summary::None
        } else {
            Summary::Passed
        }
    }
}

fn remember(known: &mut BTreeMap<String, (u64, String)>, look: &Look) {
    for (name, print) in &look.prints {
        if let Some(print) = print {
            note(known, name, look.number, print);
        }
    }
}

/// Anota la huella de `repo` en la mirada `number`, si no hay ya una de una que partió después.
fn note(known: &mut BTreeMap<String, (u64, String)>, repo: &str, number: u64, print: &str) {
    if known.get(repo).is_none_or(|(had, _)| *had < number) {
        known.insert(repo.to_owned(), (number, print.to_owned()));
    }
}

fn enqueue(queue: &mut VecDeque<String>, name: &str) {
    if !queue.iter().any(|queued| queued == name) {
        queue.push_back(name.to_owned());
    }
}
