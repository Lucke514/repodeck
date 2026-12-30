//! La paleta de comandos: con unas letras se llega a un agente, un repo o un workspace de los
//! abiertos, o se hace una acción común.

use std::path::PathBuf;

use eframe::egui::{
    self, Align2, Context, FontId, Frame, Id, Key, Margin, Modifiers, Rect, Response, RichText,
    Sense, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use rust_i18n::t;

use crate::core::git::RepoState;
use crate::core::i18n;
use crate::core::palette::{self, Entry, Found};
use crate::features::action::{Action, AgentAction, NavAction, ViewAction};
use crate::features::panel::Section;
use crate::features::work::{Desk, Seen, Session, overview, sidebar};
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

const WIDTH: f32 = 640.0;
/// A cuánto del borde de arriba cuelga.
const TOP: f32 = 90.0;
/// Lo que ocupan el buscador, el pie y el aire de abajo: a la lista le queda el resto.
const AROUND: f32 = 56.0 + 46.0 + 16.0;
const ROW: f32 = 44.0;
/// Cuántos agentes y repos van en «Lo último».
const RECENT: usize = 5;

/// Qué es una fila. Así se la reconoce aunque cambie de lugar.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Target {
    Agent(u64),
    /// Lo de un repo lleva la carpeta de su workspace y su nombre.
    Repo(PathBuf, String),
    Workspace(PathBuf),
    NewAgentIn(PathBuf, String),
    TerminalIn(PathBuf, String),
    PullIn(PathBuf, String),
    General(General),
}

/// Las acciones que no son de un repo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum General {
    NewAgent,
    Terminal,
    AllAgents,
    Configure,
    Specs,
    Changes,
    AddRepo,
    Settings,
}

impl General {
    const ALL: [Self; 8] = [
        Self::NewAgent,
        Self::Terminal,
        Self::AllAgents,
        Self::Configure,
        Self::Specs,
        Self::Changes,
        Self::AddRepo,
        Self::Settings,
    ];

    /// Si es del workspace a la vista.
    fn needs_workspace(self) -> bool {
        !matches!(self, Self::AllAgents | Self::Settings)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    Waiting,
    Recent,
    Agents,
    Repos,
    Workspaces,
    Actions,
}

impl Group {
    fn title(self) -> String {
        match self {
            Self::Waiting => t!("overview.waiting"),
            Self::Recent => t!("palette.recent"),
            Self::Agents => t!("work.agents"),
            Self::Repos => t!("sidebar.repos"),
            Self::Workspaces => t!("palette.workspaces"),
            Self::Actions => t!("palette.actions"),
        }
        .into_owned()
    }
}

struct Row {
    target: Target,
    group: Group,
    icon: Icon,
    name: String,
    detail: String,
    shortcut: Option<String>,
    /// El repo y el workspace por los que también se la encuentra.
    repo: String,
    workspace: String,
    /// Lo que coincide con lo escrito.
    marks: Option<Found>,
}

/// Lo que la paleta muestra.
pub struct Shown<'a> {
    pub desks: &'a [Desk],
    /// El workspace a la vista.
    pub front: Option<usize>,
    pub seen: &'a [Seen],
}

pub enum Request {
    /// Se cerró sin elegir.
    Close,
    Settings,
    /// Lo que hace la fila elegida.
    Do(Vec<Action>),
}

/// Las teclas de la paleta que llegaron en este cuadro.
#[derive(Default)]
struct Keys {
    moves: isize,
    enter: bool,
    escape: bool,
}

#[derive(Default)]
pub struct Palette {
    query: String,
    chosen: Option<Target>,
    /// Las filas del cuadro anterior: si desaparece la elegida, se elige la que le seguía.
    order: Vec<Target>,
    keys: Keys,
    /// El buscador ya tomó el teclado.
    is_ready: bool,
}

impl Palette {
    /// Se queda con las teclas que la manejan antes de que las vea otra pantalla.
    pub fn take_keys(&mut self, ctx: &Context) {
        ctx.input_mut(|input| {
            let mut count = |key| input.count_and_consume_key(Modifiers::NONE, key);
            let (down, up) = (count(Key::ArrowDown), count(Key::ArrowUp));
            self.keys = Keys {
                moves: down as isize - up as isize,
                enter: count(Key::Enter) > 0,
                escape: count(Key::Escape) > 0,
            };
        });
    }

    pub fn show(&mut self, ctx: &Context, shown: &Shown<'_>) -> Option<Request> {
        let modal = style::top_modal(ctx, "paleta", WIDTH, TOP, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            self.search_field(ui);
            let rows = self.rows(shown);
            let keys = std::mem::take(&mut self.keys);
            let (index, moved) = self.choose(&rows, keys.moves);
            let clicked = if rows.is_empty() {
                nothing(ui, &self.query);
                None
            } else {
                self.list(ui, &rows, index, moved)
            };
            footer(ui, rows.is_empty());
            let entered = rows.get(index).filter(|_| keys.enter);
            let picked = clicked.or_else(|| entered.map(|row| row.target.clone()));
            if keys.escape {
                return Some(Request::Close);
            }
            picked.and_then(|target| request(target, shown))
        });
        // Un clic fuera también la cierra.
        let outside = modal.should_close().then_some(Request::Close);
        modal.inner.or(outside)
    }

    fn search_field(&mut self, ui: &mut Ui) {
        let margin = Margin {
            left: 12,
            right: 12,
            top: 12,
            bottom: 4,
        };
        Frame::new().inner_margin(margin).show(ui, |ui| {
            let hint = t!("palette.search");
            let field = style::field(ui, "buscar en la paleta", &mut self.query, &hint);
            style::field_name(ui, &field, &hint);
            if field.changed() {
                self.chosen = None;
            }
            let nobody = ui.memory(|memory| memory.focused().is_none());
            if !std::mem::replace(&mut self.is_ready, true) || nobody {
                field.request_focus();
            }
        });
    }

    /// Qué fila queda elegida después de moverse `moves` lugares. Responde también si cambió por
    /// algo que la persona hizo, y hay que traerla a la vista.
    fn choose(&mut self, rows: &[Row], moves: isize) -> (usize, bool) {
        let targets: Vec<_> = rows.iter().map(|row| row.target.clone()).collect();
        let place = |target: &Target| targets.iter().position(|it| it == target);
        let kept = self.chosen.as_ref().and_then(place);
        let index = kept.unwrap_or_else(|| {
            let Some(gone) = &self.chosen else { return 0 };
            let was = self.order.iter().position(|it| it == gone).unwrap_or(0);
            let next = self.order.iter().skip(was).find_map(place);
            next.unwrap_or(targets.len().saturating_sub(1))
        });
        let moved = moves != 0 || self.chosen.is_none();
        let index = match targets.len() {
            0 => 0,
            count => (index as isize + moves).rem_euclid(count as isize) as usize,
        };
        self.chosen = targets.get(index).cloned();
        self.order = targets;
        (index, moved)
    }

    /// Las filas con sus títulos. Responde la que se pulsó.
    fn list(&mut self, ui: &mut Ui, rows: &[Row], index: usize, moved: bool) -> Option<Target> {
        let room = ui.ctx().content_rect().height() - TOP - AROUND;
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .max_height(room.max(2.0 * ROW))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let mut group = None;
                for (at, row) in rows.iter().enumerate() {
                    let title = if group == Some(row.group) {
                        Rect::NOTHING
                    } else {
                        group = Some(row.group);
                        group_title(ui, row.group)
                    };
                    let response = show_row(ui, row, at == index);
                    if moved && at == index {
                        ui.scroll_to_rect(response.rect.union(title), None);
                    }
                    // Con Tab, la elegida es la que tiene el teclado.
                    if response.gained_focus() {
                        self.chosen = Some(row.target.clone());
                    }
                    if response.clicked() {
                        clicked = Some(row.target.clone());
                    }
                }
            });
        clicked
    }

    fn rows(&self, shown: &Shown<'_>) -> Vec<Row> {
        if self.query.trim().is_empty() {
            at_rest(shown)
        } else {
            matching(&self.query, shown)
        }
    }
}

/// Lo que se ve sin nada escrito.
fn at_rest(shown: &Shown<'_>) -> Vec<Row> {
    let waiting = overview::waiting_sessions(shown.desks).into_iter();
    let mut rows: Vec<_> = waiting
        .map(|(desk, session)| agent_row(shown, desk, session, Group::Waiting))
        .collect();
    let recent = shown.seen.iter().filter_map(|seen| recent_row(shown, seen));
    rows.extend(recent.take(RECENT));
    if shown.front.is_some() {
        rows.push(general_row(shown, General::NewAgent, Group::Recent));
    }
    // Sin nada que esperar ni visto, quedan las acciones que se pueden hacer.
    if rows.is_empty() {
        rows = general_rows(shown);
    }
    rows
}

/// Un agente o un repo ya visto, si no está ya en «Te esperan».
fn recent_row(shown: &Shown<'_>, seen: &Seen) -> Option<Row> {
    match seen {
        Seen::Agent(id) => {
            let mut desks = shown.desks.iter();
            let (desk, session) = desks.find_map(|desk| Some((desk, desk.session(*id)?)))?;
            (!session.waits()).then(|| agent_row(shown, desk, session, Group::Recent))
        }
        Seen::Repo(root, name) => {
            let mut desks = shown.desks.iter().enumerate();
            let (index, desk) = desks.find(|(_, desk)| desk.workspace.root == *root)?;
            // El workspace a la vista no hace falta decirlo.
            let elsewhere = shown.front != Some(index);
            desk.repo(name)?;
            Some(repo_row(desk, name, Group::Recent, elsewhere))
        }
    }
}

/// Lo que coincide con lo escrito.
fn matching(query: &str, shown: &Shown<'_>) -> Vec<Row> {
    let mut rows = Vec::new();
    for desk in shown.desks {
        let agents = desk.sessions.iter().filter(|it| it.agent().is_some());
        rows.extend(agents.map(|session| agent_row(shown, desk, session, Group::Agents)));
        let repos = desk.workspace.repos.iter();
        rows.extend(repos.map(|repo| repo_row(desk, &repo.name, Group::Repos, true)));
        rows.push(workspace_row(desk));
    }
    rows.extend(general_rows(shown));
    for desk in shown.desks {
        for repo in &desk.workspace.repos {
            // Sin clonar no tiene carpeta donde trabajar.
            if !matches!(desk.states.get(&repo.name), Some(RepoState::Missing)) {
                rows.extend(repo_actions(desk, &repo.name));
            }
        }
    }
    let entries: Vec<_> = rows
        .iter()
        .map(|row| Entry {
            group: row.group,
            name: &row.name,
            repo: &row.repo,
            workspace: &row.workspace,
        })
        .collect();
    let found = palette::search(query, &entries);
    let mut rows: Vec<_> = rows.into_iter().map(Some).collect();
    found
        .into_iter()
        .filter_map(|found| {
            let mut row = rows[found.at].take()?;
            row.marks = Some(found);
            Some(row)
        })
        .collect()
}

/// El atajo con esa tecla, como se escribe en este sistema.
fn shortcut(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘{key}")
    } else {
        format!("Ctrl+Shift+{key}")
    }
}

fn agent_row(shown: &Shown<'_>, desk: &Desk, session: &Session, group: Group) -> Row {
    let workspace = desk.workspace.name();
    let front = shown.front.and_then(|front| shown.desks.get(front));
    // Los atajos con número son los del workspace a la vista.
    let number = front
        .and_then(|front| front.sessions.iter().position(|it| it.id == session.id))
        .filter(|at| *at < 9);
    let detail = t!(
        "palette.agent",
        state = session.named_state(),
        place = session.place(),
        workspace = workspace
    );
    Row {
        target: Target::Agent(session.id),
        group,
        icon: session.icon(),
        name: session.title(),
        detail: detail.into_owned(),
        shortcut: number.map(|at| shortcut(&(at + 1).to_string())),
        repo: session.repo.clone().unwrap_or_default(),
        workspace,
        marks: None,
    }
}

fn repo_row(desk: &Desk, name: &str, group: Group, says_workspace: bool) -> Row {
    let state = desk.states.get(name);
    let mut parts = Vec::new();
    if let Some(RepoState::Ready(status)) = state {
        let detached = || t!("repo.detached").into_owned();
        parts.push(status.branch.clone().unwrap_or_else(detached));
    }
    parts.push(sidebar::state_of(state).0);
    let workspace = desk.workspace.name();
    if says_workspace {
        parts.push(t!("palette.in", workspace = workspace).into_owned());
    }
    Row {
        target: Target::Repo(desk.workspace.root.clone(), name.to_owned()),
        group,
        icon: Icon::Branch,
        name: name.to_owned(),
        detail: parts.join(", "),
        shortcut: None,
        repo: name.to_owned(),
        workspace,
        marks: None,
    }
}

fn workspace_row(desk: &Desk) -> Row {
    let detail = match desk.waiting() {
        0 => i18n::count("home.repos", desk.workspace.repos.len()),
        waiting => i18n::count("tabs.waiting", waiting),
    };
    Row {
        target: Target::Workspace(desk.workspace.root.clone()),
        group: Group::Workspaces,
        icon: Icon::Folder,
        name: desk.workspace.name(),
        detail,
        shortcut: None,
        repo: String::new(),
        // Ya es su nombre: el detalle no lo repite.
        workspace: String::new(),
        marks: None,
    }
}

fn repo_actions(desk: &Desk, repo: &str) -> [Row; 3] {
    let row = |target: fn(PathBuf, String) -> Target, icon, name: std::borrow::Cow<'_, str>| {
        let workspace = desk.workspace.name();
        Row {
            target: target(desk.workspace.root.clone(), repo.to_owned()),
            group: Group::Actions,
            icon,
            name: name.into_owned(),
            detail: workspace.clone(),
            shortcut: None,
            repo: repo.to_owned(),
            workspace,
            marks: None,
        }
    };
    [
        row(
            Target::NewAgentIn,
            Icon::Add,
            t!("palette.new_agent_in", repo = repo),
        ),
        row(
            Target::TerminalIn,
            Icon::Terminal,
            t!("palette.terminal_in", repo = repo),
        ),
        row(
            Target::PullIn,
            Icon::Down,
            t!("palette.pull_in", repo = repo),
        ),
    ]
}

/// Las acciones generales que tienen sentido con lo que hay abierto.
fn general_rows(shown: &Shown<'_>) -> Vec<Row> {
    let applies = |general: &General| match general {
        General::AllAgents => !shown.desks.is_empty(),
        _ => !general.needs_workspace() || shown.front.is_some(),
    };
    General::ALL
        .into_iter()
        .filter(applies)
        .map(|general| general_row(shown, general, Group::Actions))
        .collect()
}

fn general_row(shown: &Shown<'_>, general: General, group: Group) -> Row {
    let (icon, name) = match general {
        General::NewAgent => (Icon::Add, t!("work.new_agent")),
        General::Terminal => (Icon::Terminal, t!("palette.terminal")),
        General::AllAgents => (Icon::More, t!("overview.title")),
        General::Configure => (Icon::More, t!("sidebar.configure")),
        General::Specs => (Icon::Document, t!("specs.title")),
        General::Changes => (Icon::Changes, t!("review.nav")),
        General::AddRepo => (Icon::NewFolder, t!("add_repo.title")),
        General::Settings => (Icon::More, t!("home.settings")),
    };
    let front = shown.front.filter(|_| general.needs_workspace());
    let workspace = front
        .and_then(|front| shown.desks.get(front))
        .map(|desk| desk.workspace.name());
    let detail = workspace
        .as_ref()
        .map(|name| t!("palette.in", workspace = name).into_owned());
    Row {
        target: Target::General(general),
        group,
        icon,
        name: name.into_owned(),
        detail: detail.unwrap_or_default(),
        shortcut: (general == General::NewAgent).then(|| shortcut("T")),
        repo: String::new(),
        workspace: workspace.unwrap_or_default(),
        marks: None,
    }
}

/// Lo que hace una fila: lo mismo que su botón. Primero se muestra su workspace.
fn request(target: Target, shown: &Shown<'_>) -> Option<Request> {
    let at = |root: &PathBuf| {
        let mut desks = shown.desks.iter().enumerate();
        desks.find(|(_, desk)| desk.workspace.root == *root)
    };
    let show = |index| Action::Nav(NavAction::Show(index));
    let agent = Action::Agent;
    let view = Action::View;
    let actions = match target {
        Target::Agent(id) => vec![Action::Nav(NavAction::Select(id))],
        Target::Repo(root, name) => {
            vec![show(at(&root)?.0), view(ViewAction::ShowRepo(name))]
        }
        Target::Workspace(root) => vec![show(at(&root)?.0)],
        Target::NewAgentIn(root, name) => {
            vec![show(at(&root)?.0), agent(AgentAction::AskNew(Some(name)))]
        }
        Target::TerminalIn(root, name) => {
            let (index, desk) = at(&root)?;
            let folder = desk.place(Some(&name)).cwd;
            vec![show(index), agent(AgentAction::StartShell(folder))]
        }
        Target::PullIn(root, name) => {
            vec![show(at(&root)?.0), view(ViewAction::PullRepo(name))]
        }
        Target::General(General::Settings) => return Some(Request::Settings),
        Target::General(General::AllAgents) => vec![Action::Nav(NavAction::ShowAll)],
        Target::General(general) => {
            let index = shown.front?;
            let desk = shown.desks.get(index)?;
            let action = match general {
                General::NewAgent => agent(AgentAction::AskNew(None)),
                General::Terminal => agent(AgentAction::StartShell(desk.workspace.root.clone())),
                General::Configure => view(ViewAction::Configure(Section::default())),
                General::Specs => view(ViewAction::ShowSpecs),
                General::Changes => view(ViewAction::ShowChanges),
                General::AddRepo => Action::PickRepos,
                General::AllAgents | General::Settings => return None,
            };
            vec![show(index), action]
        }
    };
    Some(Request::Do(actions))
}

fn group_title(ui: &mut Ui, group: Group) -> Rect {
    let margin = Margin {
        left: 18,
        right: 18,
        top: 10,
        bottom: 4,
    };
    let frame = Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.label(RichText::new(group.title()).size(13.0));
    });
    frame.response.rect
}

fn show_row(ui: &mut Ui, row: &Row, on: bool) -> Response {
    let (_, outer) = ui.allocate_space(vec2(ui.available_width(), ROW));
    let rect = outer.shrink2(vec2(8.0, 0.0));
    let id: Id = ui.scope_id().with(&row.target);
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| {
        let mut label = row.name.clone();
        for part in [Some(&row.detail), row.shortcut.as_ref()] {
            if let Some(part) = part.filter(|part| !part.is_empty()) {
                label.push_str(". ");
                label.push_str(part);
            }
        }
        WidgetInfo::selected(Role::ListBoxOption, true, on, label)
    });
    if !ui.is_rect_visible(rect) {
        return response;
    }
    if on {
        ui.painter().rect_filled(rect, 6.0, colors().selected);
    }
    style::focus_ring(ui, rect, &response);
    let middle = rect.center().y;
    let icon = Rect::from_center_size(pos2(rect.left() + 18.0, middle), Vec2::splat(16.0));
    match row.icon {
        Icon::Branch => row.icon.paint(ui.painter(), icon, colors().accent),
        Icon::Down => row.icon.paint(ui.painter(), icon, colors().strong),
        _ => row.icon.paint_state(ui.painter(), icon),
    }
    // En la elegida, el texto corriente no se lee sobre su fondo.
    let plain = if on { colors().strong } else { colors().text };
    let mut right = rect.right() - 10.0;
    if let Some(keys) = &row.shortcut {
        let font = FontId::monospace(13.0);
        let at = pos2(right, middle);
        let align = Align2::RIGHT_CENTER;
        let drawn = ui.painter().text(at, align, keys, font, plain);
        right = drawn.left() - 12.0;
    }
    let font = FontId::proportional(14.0);
    let put = |ui: &Ui, left: f32, text: &str, marks: &[_], color| {
        let galley = style::marked(ui, text, marks, font.clone(), color, right - left, on);
        let end = left + galley.size().x;
        let at = pos2(left, middle - galley.size().y / 2.0);
        ui.painter().galley(at, galley, color);
        end
    };
    let marks = row.marks.as_ref();
    let name = marks.map_or(&[][..], |marks| &marks.name);
    let left = rect.left() + 38.0;
    let end = put(ui, left, &row.name, name, colors().strong) + 12.0;
    if right - end > 20.0 {
        put(ui, end, &row.detail, &detail_marks(row), plain);
    }
    response
}

/// Dónde cae en el detalle lo que coincide con el workspace y, en un agente, con su repo.
fn detail_marks(row: &Row) -> Vec<std::ops::Range<usize>> {
    let Some(found) = &row.marks else {
        return Vec::new();
    };
    // El workspace va al final, y el repo antes.
    let mut end = row.detail.len();
    let mut marks = Vec::new();
    let repo = matches!(row.target, Target::Agent(_)).then_some((&row.repo, &found.repo));
    for (part, ranges) in [Some((&row.workspace, &found.workspace)), repo]
        .into_iter()
        .flatten()
    {
        if part.is_empty() {
            continue;
        }
        if let Some(at) = row.detail[..end].rfind(part.as_str()) {
            marks.splice(0..0, ranges.iter().map(|it| it.start + at..it.end + at));
            end = at;
        }
    }
    marks
}

/// Nada coincide con lo escrito.
fn nothing(ui: &mut Ui, query: &str) {
    ui.add_space(36.0);
    ui.vertical_centered(|ui| {
        let title = t!("palette.nothing", query = query.trim());
        ui.label(RichText::new(title).size(16.0).color(colors().strong));
        ui.add_space(6.0);
        ui.label(t!("palette.suggestion"));
    });
    ui.add_space(30.0);
}

/// Las teclas que sirven.
fn footer(ui: &mut Ui, is_empty: bool) {
    ui.add_space(8.0);
    style::rule(ui);
    let margin = Margin::symmetric(18, 10);
    Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            if !is_empty {
                ui.label(t!("palette.move"));
                ui.label(t!("palette.open"));
            }
            ui.label(t!("palette.close"));
        });
    });
}
