//! Cuándo se verifica el trabajo de los agentes de un workspace, y con qué resultado. Se mira la
//! huella de cada repo que declara verificaciones al empezar y al terminar un turno: lo que cambió
//! queda pendiente hasta tener un resultado que valga para ese contenido y esos comandos.
//!
//! Todo lo que lee del disco o corre lo hace en otros hilos: aquí nada espera.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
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
/// Cuánto se espera la huella de un repo. Sin ella, cuenta como cambiado.
const LOOK_LIMIT: Duration = Duration::from_secs(30);

/// Las verificaciones de cada repo que declara alguna, o por qué no se sabe.
pub type Declared = Result<BTreeMap<String, State>, Unknown>;

/// Lo que se lee de un workspace en otro hilo.
struct Look {
    declared: Declared,
    /// La huella de cada repo mirado que está clonado.
    prints: BTreeMap<String, Option<String>>,
}

/// Mira los repos de `repos` que declaran verificaciones; con el archivo sin poder leerse, todos,
/// para no perder lo que cambió. Sin verificaciones no corre ningún programa.
fn look(accepted: &AcceptedChecks, root: &Path, repos: Vec<(String, PathBuf)>) -> Look {
    let declared = accepted.read(root);
    let prints = repos
        .into_iter()
        .filter(|(name, path)| {
            let known = declared.as_ref().ok();
            known.is_none_or(|declared| declared.contains_key(name)) && path.join(".git").exists()
        })
        .map(|(name, path)| (name, fingerprint::read(&path, LOOK_LIMIT)))
        .collect();
    Look { declared, prints }
}

/// Una mirada que llega de otro hilo.
enum Seen {
    Waiting(Task<Look>),
    Here(Look),
}

impl Seen {
    fn spawn(ctx: &Context, accepted: &AcceptedChecks, workspace: &Workspace) -> Self {
        let (accepted, root) = (accepted.clone(), workspace.root.clone());
        let repos = workspace
            .repos
            .iter()
            .map(|repo| (repo.name.clone(), workspace.path_of(repo)))
            .collect();
        Self::Waiting(Task::spawn(ctx, move || look(&accepted, &root, repos)))
    }

    fn poll(&mut self) {
        if let Self::Waiting(task) = self
            && let Some(look) = task.poll()
        {
            *self = Self::Here(look);
        }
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
    /// El comando cambió archivos del repo, sin un agente trabajando ahí.
    pub changed_files: bool,
    /// El contenido para el que vale. Sin saberlo, no se reutiliza.
    print: Option<String>,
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
    Closing(Task<Option<String>>),
}

/// La corrida de un repo. Ocupa uno de los lugares.
struct Job {
    path: PathBuf,
    step: Step,
    report: Report,
    /// Un agente trabajó ahí en algún momento de la corrida.
    worked_there: bool,
    /// Se detuvo: queda hasta que no quede nada corriendo.
    cancelled: bool,
}

#[derive(Default)]
struct Tracked {
    /// Cambió y ningún resultado vale todavía.
    unverified: bool,
    /// Corre aunque haya un resultado que valga.
    forced: bool,
    /// El contenido cambió mientras corría y había un agente ahí: espera a que no quede ninguno.
    waits_for_quiet: bool,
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
        }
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

    /// Lo que está haciendo un agente ahora. Abierto sin informar más también abre un turno: puede
    /// estar trabajando.
    pub(super) fn observe(
        &mut self,
        ctx: &Context,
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
        }

        let open = self
            .turns
            .iter()
            .position(|turn| turn.agent == id && turn.after.is_none());
        let is_busy = is_working || activity == Activity::Open;
        match open {
            None if is_busy => self.turns.push(Turn {
                agent: id,
                before: Seen::spawn(ctx, &self.accepted, workspace),
                after: None,
                worked: is_working,
            }),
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
                let after = Seen::spawn(ctx, &self.accepted, workspace);
                self.turns[at].after = Some((finished, after));
            }
        }
    }

    /// Recibe lo que llegó de otros hilos y hace avanzar las corridas.
    pub(super) fn poll(&mut self, ctx: &Context, tools: &Tools) {
        for turn in &mut self.turns {
            turn.before.poll();
            if let Some((_, after)) = &mut turn.after {
                after.poll();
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
            let there = self.works_in(&name);
            let Some(tracked) = self.repos.get_mut(&name) else {
                continue;
            };
            let Some(mut job) = tracked.job.take() else {
                continue;
            };
            job.worked_there |= there;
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
            // Puede haber vuelto a algo que ya se verificó, o haberlo visto otro agente.
            tracked.unverified = !tracked.last.as_ref().is_some_and(|last| {
                checks.is_some_and(|state| last.covers(print.as_deref(), state.checks()))
            });
        }
        // Cortado o cerrado no se verifica solo. Si ya sigue en otra cosa, será al terminarla.
        if finished && !agent.is_working() {
            for name in &agent.touched {
                if self.repos.get(name).is_some_and(|it| it.unverified) {
                    enqueue(&mut self.queue, name);
                }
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
            job.report.print = print;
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
                    CheckRun::start(ctx, tools, &job.path, &check.command, check_run::LIMIT)
                });
                return Some(job);
            }
            let path = job.path.clone();
            let task = Task::spawn(ctx, move || fingerprint::read(&path, LOOK_LIMIT));
            job.step = Step::Closing(task);
        }
        let Step::Closing(task) = &mut job.step else {
            return Some(job);
        };
        let Some(after) = task.poll() else {
            return Some(job);
        };
        let tracked = self.repos.get_mut(name)?;
        let known = job.report.print.is_some();
        let is_same = known && job.report.print == after;
        tracked.unverified = !is_same && job.worked_there;
        tracked.waits_for_quiet = tracked.unverified;
        if tracked.unverified {
            enqueue(&mut self.queue, name);
        } else {
            job.report.changed_files = !is_same && known && after.is_some();
            job.report.print = after;
            tracked.last = Some(job.report);
        }
        None
    }

    fn works_in(&self, repo: &str) -> bool {
        let mut agents = self.agents.values();
        agents.any(|agent| agent.is_working() && agent.is_in(repo))
    }

    /// Si el agente, al trabajar, impide verificar `repo`: lo cambió y, o trabaja ahí, o ningún
    /// otro que lo cambió está esperando el resultado.
    fn blocks(&self, id: u64, repo: &str) -> bool {
        let waits = |(other, agent): (&u64, &Agent)| {
            *other != id && !agent.is_working() && agent.touched.contains(repo)
        };
        self.agents.get(&id).is_some_and(|agent| {
            agent.touched.contains(repo) && (agent.is_in(repo) || !self.agents.iter().any(waits))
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
            self.cancel(&repo);
        }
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
    pub(super) fn start_next(&mut self, ctx: &Context, workspace: &Workspace) -> bool {
        let Ok(declared) = &self.declared else {
            return false;
        };
        let may_start = |name: &String| {
            let tracked = self.repos.get(name);
            matches!(declared.get(name), Some(State::Accepted(_)))
                && tracked.is_some_and(|it| {
                    it.job.is_none() && !(it.waits_for_quiet && self.works_in(name))
                })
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
        let (accepted, root) = (self.accepted.clone(), workspace.root.clone());
        let repos = vec![(name.clone(), path.clone())];
        let task = Task::spawn(ctx, move || look(&accepted, &root, repos));
        let worked_there = self.works_in(&name);
        if let Some(tracked) = self.repos.get_mut(&name) {
            tracked.job = Some(Job {
                path,
                step: Step::Preparing(task),
                report: Report::default(),
                worked_there,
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
            .filter(move |name| declared.is_some_and(|declared| declared.contains_key(*name)))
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
        is_running || is_queued && matches!(self.declared(repo), Some(State::Accepted(_)))
    }

    /// Si lo que entrega `report` es de lo que hay en el repo: lo que corre ahora, o un resultado
    /// después del cual no se vio cambiar nada.
    pub fn is_current(&self, repo: &str) -> bool {
        let tracked = self.repos.get(repo);
        self.running_report(repo).is_some() || tracked.is_some_and(|it| !it.unverified)
    }

    /// Lo que se dice de un agente, por los repos que cambió.
    pub fn summary(&self, id: u64) -> Summary {
        let Ok(declared) = &self.declared else {
            return Summary::None;
        };
        // Lo anterior no dice nada del turno que se está comparando.
        let is_comparing = |turn: &Turn| turn.agent == id && turn.after.is_some();
        if self.turns.iter().any(is_comparing) {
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
        let current = |tracked: &Tracked, state: &State| {
            let last = tracked.last.as_ref();
            !tracked.unverified && last.is_some_and(|last| last.is_for(state.checks()))
        };
        let failed = repos.iter().find_map(|&(name, tracked, state)| {
            let last = tracked.last.as_ref()?;
            let at = current(tracked, state).then(|| last.failed()).flatten()?;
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
            .filter(|(_, tracked, state)| !current(tracked, state))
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

fn enqueue(queue: &mut VecDeque<String>, name: &str) {
    if !queue.iter().any(|queued| queued == name) {
        queue.push_back(name.to_owned());
    }
}
