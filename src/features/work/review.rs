//! «Cambios sin commit»: los archivos de todos los repos por repo, el código del elegido con sus
//! comentarios y, al pie, la lista de los agregados.

use std::path::PathBuf;

use eframe::egui::{
    self, Align, CornerRadius, FontId, Frame, Id, Key, Layout, Margin, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use rust_i18n::t;

use super::Desk;
use crate::core::comments::{Comment, Comments, Line, Side};
use crate::core::git::Failure;
use crate::core::i18n;
use crate::core::review::{Content, FileChange, Files, Kind, Row};
use crate::core::workspace::Repo;
use crate::features::action::{Action, ViewAction};
use crate::features::repo::detail::changes::{self, FileRow, LINE_HEIGHT};
use crate::features::repo::detail::shown_path;
use crate::services::changes_reader::{ChangesReader, EVERY};
use crate::ui::style;
use crate::ui::theme::colors;

const LIST_WIDTH: f32 = 250.0;
const GROUP_HEIGHT: f32 = 32.0;
const FILE_HEIGHT: f32 = 52.0;
/// El aire sobre la primera línea del código y bajo la última.
const PADDING: f32 = 6.0;
/// Dónde empiezan un comentario y su cuadro, y lo que dejan a la derecha.
const INDENT: f32 = 62.0;
const RIGHT: f32 = 12.0;
const BOX_HEIGHT: f32 = 56.0;
/// La lista del pie: el alto de una fila, cuántas se ven sin desplazar y el ancho del lugar.
const SAID_HEIGHT: f32 = 30.0;
const SAID_ROWS: usize = 4;
const PLACE_WIDTH: f32 = 270.0;

/// El archivo de un repo.
type File = (String, PathBuf);

/// La primera línea a la vista y cuánto se pasó de ella, para no perder lo que se lee cuando el
/// archivo cambia.
struct Anchor {
    file: File,
    version: u64,
    line: Line,
    past: f32,
}

#[derive(Default)]
pub struct ChangesView {
    reader: ChangesReader,
    marks: Marks,
}

/// Lo que la persona puso y dejó en la pantalla.
#[derive(Default)]
struct Marks {
    comments: Comments,
    /// El archivo elegido. Sin uno, se ve el primero.
    selected: Option<File>,
    /// El cuadro que toma el teclado la próxima vez que se dibuje.
    focus_box: Option<u64>,
    /// La línea que se trae a la vista y toma el teclado.
    reveal: Option<(File, Line)>,
    anchor: Option<Anchor>,
}

/// Los archivos que se listan de un repo. Con algunos por resolver se ven en su vista.
fn listed(files: &Files) -> &[FileChange] {
    if files.review.unmerged.is_empty() {
        &files.review.files
    } else {
        &[]
    }
}

impl ChangesView {
    pub fn poll(&mut self) {
        for repo in self.reader.poll() {
            if let Some(Ok(Some(files))) = self.reader.read(&repo) {
                self.marks.comments.follow(&repo, files);
            }
        }
    }

    fn files(&self, repo: &str) -> Option<&Files> {
        match self.reader.read(repo) {
            Some(Ok(Some(files))) => Some(files),
            _ => None,
        }
    }

    /// Cuántos archivos tienen cambios. Nada, hasta saberlo de todos los repos.
    pub fn total(&self, repos: &[Repo]) -> Option<usize> {
        let mut total = 0;
        for repo in repos {
            self.reader.read(&repo.name)?;
            total += self
                .files(&repo.name)
                .map_or(0, |files| files.review.files.len());
        }
        Some(total)
    }

    /// El archivo que se ve: el elegido mientras tenga cambios y, si no, el primero.
    fn selection(&mut self, repos: &[Repo]) -> Option<File> {
        if let Some((repo, path)) = &self.marks.selected {
            let is_there = match self.reader.read(repo) {
                Some(Ok(Some(files))) => listed(files).iter().any(|file| file.path == *path),
                // Un repo que falla puede volver: lo elegido se conserva.
                Some(Err(_)) => true,
                _ => false,
            };
            if is_there {
                return self.marks.selected.clone();
            }
        }
        let first = repos.iter().find_map(|repo| {
            let file = listed(self.files(&repo.name)?).first()?;
            Some((repo.name.clone(), file.path.clone()))
        });
        // Se fija cuando ya respondieron todos: uno anterior que llegue tarde no lo mueve.
        let all = repos
            .iter()
            .all(|repo| self.reader.read(&repo.name).is_some());
        self.marks.selected = first.clone().filter(|_| all);
        first
    }

    fn ask(&mut self, ui: &Ui, desk_repos: &[(String, PathBuf)], selected: Option<&File>) {
        for (name, path) in desk_repos {
            let commented = self.marks.comments.all().filter(|it| it.repo == *name);
            let mut wanted: Vec<_> = commented.map(|it| it.path.clone()).collect();
            wanted.extend(
                selected
                    .filter(|(repo, _)| repo == name)
                    .map(|(_, path)| path.clone()),
            );
            wanted.sort();
            wanted.dedup();
            self.reader.ask(ui.ctx(), name, path.clone(), wanted);
        }
        ui.ctx().request_repaint_after(EVERY);
    }
}

pub fn show(ui: &mut Ui, desk: &mut Desk, actions: &mut Vec<Action>) {
    let repos: Vec<_> = desk
        .workspace
        .repos
        .iter()
        .map(|repo| (repo.name.clone(), desk.workspace.path_of(repo)))
        .collect();
    let view = &mut desk.changes;
    view.reader
        .retain(|name| repos.iter().any(|(repo, _)| repo == name));
    let selected = view.selection(&desk.workspace.repos);
    view.ask(ui, &repos, selected.as_ref());

    let frame = Frame::new().inner_margin(Margin::symmetric(20, 16));
    frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        title(ui, view, &repos);
        let said = view.marks.comments.added().len().min(SAID_ROWS);
        let footer = if said == 0 {
            0.0
        } else {
            said as f32 * SAID_HEIGHT + 2.0 + 10.0
        };
        let size = ui.available_size() - vec2(0.0, footer);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        boxed(ui, rect);
        body(ui, rect, view, &repos, selected.as_ref(), actions);
        if said > 0 {
            ui.add_space(-2.0);
            comment_list(ui, view);
        }
    });
}

fn boxed(ui: &Ui, rect: Rect) {
    let line = Stroke::new(1.0, colors().line);
    ui.painter()
        .rect(rect, 10.0, colors().card, line, StrokeKind::Inside);
}

fn title(ui: &mut Ui, view: &ChangesView, repos: &[(String, PathBuf)]) {
    let changed: Vec<_> = repos
        .iter()
        .filter_map(|(name, _)| view.files(name))
        .filter(|files| !files.review.files.is_empty())
        .collect();
    style::trailing(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if !changed.is_empty() {
            let files = changed.iter().map(|it| it.review.files.len()).sum();
            let summary = t!(
                "review.summary",
                files = i18n::count("repo.files", files),
                repos = i18n::count("home.repos", changed.len())
            );
            // De derecha a izquierda.
            ui.label(summary);
            let added = changed.iter().map(|it| it.review.added()).sum();
            let removed = changed.iter().map(|it| it.review.removed()).sum();
            changes::totals(ui, added, removed);
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let title = RichText::new(t!("repo.uncommitted")).size(26.0);
            ui.label(title.color(colors().strong));
        });
    });
}

/// La lista y el código, o por qué no hay nada que listar.
fn body(
    ui: &mut Ui,
    rect: Rect,
    view: &mut ChangesView,
    repos: &[(String, PathBuf)],
    selected: Option<&File>,
    actions: &mut Vec<Action>,
) {
    let has_group = |name: &str| match view.reader.read(name) {
        Some(Ok(Some(files))) => {
            !files.review.files.is_empty() || !files.review.unmerged.is_empty()
        }
        Some(Err(_)) => true,
        _ => false,
    };
    if !repos.iter().any(|(name, _)| has_group(name)) {
        if repos
            .iter()
            .all(|(name, _)| view.reader.read(name).is_some())
        {
            changes::clean(ui, rect);
        } else {
            ui.put(rect, egui::Label::new(t!("repo.reading")));
        }
        return;
    }
    let inside = rect.shrink(1.0);
    let list_width = LIST_WIDTH.min(inside.width() * 0.45);
    let (list, code) = inside.split_left_right_at_x(inside.left() + list_width);
    let mut chosen = None;
    let list_ui = UiBuilder::new().id_salt("lista de cambios").max_rect(list);
    ui.scope_builder(list_ui, |ui| {
        ui.set_clip_rect(list);
        file_list(ui, view, repos, selected, &mut chosen, actions);
    });
    let line = Stroke::new(1.0, colors().line);
    ui.painter().vline(list.right(), rect.y_range(), line);
    let code = code.with_min_x(code.left() + 1.0);
    let code_ui = UiBuilder::new().id_salt("codigo de cambios").max_rect(code);
    ui.scope_builder(code_ui, |ui| {
        ui.set_clip_rect(code);
        if let Some(file) = selected {
            shown(ui, view, repos, file, actions);
        }
    });
    if chosen.is_some() {
        view.marks.selected = chosen;
        ui.ctx().request_repaint();
    }
}

enum Entry<'a> {
    Group(&'a str, Option<&'a Files>),
    Failed(&'a str, String),
    Conflicts(&'a str, usize),
    File(&'a str, &'a FileChange),
}

impl Entry<'_> {
    fn height(&self) -> f32 {
        match self {
            Self::Group(..) => GROUP_HEIGHT,
            _ => FILE_HEIGHT,
        }
    }
}

fn entries<'a>(view: &'a ChangesView, repos: &'a [(String, PathBuf)]) -> Vec<Entry<'a>> {
    let mut entries = Vec::new();
    for (name, _) in repos {
        match view.reader.read(name) {
            Some(Ok(Some(files))) => {
                let unmerged = files.review.unmerged.len();
                if unmerged == 0 && files.review.files.is_empty() {
                    continue;
                }
                entries.push(Entry::Group(name, Some(files)));
                if unmerged > 0 {
                    entries.push(Entry::Conflicts(name, unmerged));
                }
                let listed = listed(files).iter();
                entries.extend(listed.map(|file| Entry::File(name, file)));
            }
            Some(Err(err)) => {
                let why = match err {
                    Failure::Silent => t!("repo.silent").into_owned(),
                    Failure::Git(err) => err.clone(),
                };
                entries.push(Entry::Group(name, None));
                entries.push(Entry::Failed(name, why));
            }
            _ => {}
        }
    }
    entries
}

fn file_list(
    ui: &mut Ui,
    view: &ChangesView,
    repos: &[(String, PathBuf)],
    selected: Option<&File>,
    chosen: &mut Option<File>,
    actions: &mut Vec<Action>,
) {
    let entries = entries(view, repos);
    let height: f32 = entries.iter().map(Entry::height).sum();
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    egui::ScrollArea::vertical()
        .id_salt("lista")
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| {
            let origin = ui.min_rect().min;
            let width = ui.available_width();
            ui.set_height(height);
            let mut top = 0.0;
            for entry in &entries {
                let rect =
                    Rect::from_min_size(origin + vec2(0.0, top), vec2(width, entry.height()));
                top += entry.height();
                // Con una más a cada lado, Tab llega a las que no se ven.
                if top < viewport.min.y - FILE_HEIGHT
                    || top - entry.height() > viewport.max.y + FILE_HEIGHT
                {
                    continue;
                }
                match entry {
                    Entry::Group(name, files) => group_row(ui, rect, name, *files),
                    Entry::Failed(name, why) => {
                        let title = t!("repo.error");
                        let id = Id::unique(("falla", name));
                        notice_row(ui, rect, id, &title, why, Sense::hover());
                    }
                    Entry::Conflicts(name, count) => {
                        let title = t!("repo.to_resolve");
                        let detail = i18n::count("repo.files", *count);
                        let id = Id::unique(("choques", name));
                        if notice_row(ui, rect, id, &title, &detail, Sense::click()).clicked() {
                            let name = (*name).to_owned();
                            actions.push(Action::View(ViewAction::ShowRepo(name)));
                        }
                    }
                    Entry::File(name, file) => {
                        let added = view.marks.comments.added().iter();
                        let comments = added.filter(|it| it.is_on(name, &file.path)).count();
                        let row = FileRow {
                            path: &file.path,
                            note: &match file.kind {
                                Kind::Image => t!("repo.image").into_owned(),
                                Kind::Binary => t!("repo.binary").into_owned(),
                                Kind::Text => changes::counts(file.added, file.removed),
                            },
                            on: selected
                                .is_some_and(|(repo, path)| repo == name && *path == file.path),
                            comments,
                        };
                        let id = Id::unique(("cambio", name, &file.path));
                        if row.show(ui, rect, id).clicked() {
                            *chosen = Some(((*name).to_owned(), file.path.clone()));
                        }
                    }
                }
            }
        });
}

/// El nombre de un repo, su rama y sus líneas.
fn group_row(ui: &mut Ui, rect: Rect, name: &str, files: Option<&Files>) {
    let response = ui.interact(rect, Id::unique(("grupo", name)), Sense::hover());
    let branch = files.map(|files| {
        let branch = files.review.branch.clone();
        branch.unwrap_or_else(|| t!("repo.detached").into_owned())
    });
    let branch = branch.unwrap_or_default();
    let lines = files.map(|files| (files.review.added(), files.review.removed()));
    response.widget_info(|| {
        let counts = lines.map_or_else(String::new, |(a, r)| changes::counts(a, r));
        let label = if lines.is_some() {
            format!("{name}, {branch}. {counts}")
        } else {
            name.to_owned()
        };
        WidgetInfo::labeled(Role::Label, true, label)
    });
    let corners = CornerRadius {
        nw: if rect.top() <= ui.clip_rect().top() + 1.0 {
            9
        } else {
            0
        },
        ..CornerRadius::ZERO
    };
    ui.painter().rect_filled(rect, corners, colors().panel);
    let line = Stroke::new(1.0, colors().line);
    ui.painter()
        .hline(rect.x_range(), rect.bottom() - 0.5, line);
    let mut right = rect.right() - 12.0;
    let middle = rect.center().y;
    if let Some((added, removed)) = lines {
        for (text, color) in [
            (format!("−{removed}"), colors().error),
            (format!("+{added}"), colors().ok),
        ] {
            let text = style::line(ui, &text, FontId::monospace(13.0), color, rect.width());
            right -= text.size().x;
            let at = pos2(right, middle - text.size().y / 2.0);
            ui.painter().galley(at, text, color);
            right -= 8.0;
        }
    }
    let mut left = rect.left() + 12.0;
    for (text, color) in [(name, colors().strong), (&branch, colors().text)] {
        let font = FontId::proportional(14.0);
        let text = style::line(ui, text, font, color, right - left);
        let at = pos2(left, middle - text.size().y / 2.0);
        left += text.size().x + 8.0;
        ui.painter().galley(at, text, color);
    }
}

/// Lo que se dice de un repo en lugar de sus archivos.
fn notice_row(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    title: &str,
    detail: &str,
    sense: Sense,
) -> Response {
    let response = ui.interact(rect, id, sense);
    let is_button = sense.senses_click();
    response.widget_info(|| {
        let role = if is_button { Role::Button } else { Role::Label };
        WidgetInfo::labeled(role, true, format!("{title}. {detail}"))
    });
    if is_button && response.hovered() {
        ui.painter().rect_filled(rect, 0.0, colors().button);
    }
    let line = Stroke::new(1.0, colors().line);
    ui.painter()
        .hline(rect.x_range(), rect.bottom() - 0.5, line);
    style::focus_ring(ui, rect, &response);
    let width = rect.width() - 24.0;
    // Sobre el fondo de un botón, el color de aviso no se lee bien en todos los temas.
    let color = match (is_button, response.hovered()) {
        (true, true) => colors().strong,
        (true, false) => colors().warn,
        (false, _) => colors().error,
    };
    for (top, text, color) in [(9.0, title, color), (28.0, detail, colors().text)] {
        let text = style::line(ui, text, FontId::proportional(14.0), color, width);
        ui.painter().galley(rect.min + vec2(12.0, top), text, color);
    }
    response.on_hover_text(detail)
}

fn shown(
    ui: &mut Ui,
    view: &mut ChangesView,
    repos: &[(String, PathBuf)],
    file: &File,
    actions: &mut Vec<Action>,
) {
    let (repo, path) = file;
    let name = format!("{repo}/{}", shown_path(path));
    let body = changes::code_bar(ui, ui.max_rect(), &name);
    let ChangesView { reader, marks } = view;
    let read = reader.read(repo);
    let content = match read {
        Some(Ok(Some(files))) => files.contents.get(path),
        _ => None,
    };
    match content {
        Some(Content::Rows(rows)) => {
            let inside = UiBuilder::new().max_rect(body);
            let version = reader.version(repo);
            ui.scope_builder(inside, |ui| code(ui, marks, file, rows, version));
        }
        Some(other) => {
            let root = repos.iter().find(|(it, _)| it == repo);
            if let Some((_, root)) = root {
                changes::no_code(ui, body, other, &root.join(path), actions);
            }
        }
        None => {
            let why = if matches!(read, Some(Err(_))) {
                t!("repo.error")
            } else {
                t!("repo.reading")
            };
            ui.put(body, egui::Label::new(why));
        }
    }
}

/// Lo que va intercalado bajo una línea.
struct Block {
    /// La fila bajo la que va.
    row: usize,
    id: u64,
    is_draft: bool,
    height: f32,
}

/// Dónde queda cada cosa del código: las líneas miden lo mismo y los bloques, lo que pidan.
struct Places {
    blocks: Vec<Block>,
    /// El alto de los bloques que hay antes de cada uno, y de todos.
    above: Vec<f32>,
}

impl Places {
    fn new(mut blocks: Vec<Block>) -> Self {
        // Los agregados van antes que el cuadro.
        blocks.sort_by_key(|block| (block.row, block.is_draft, block.id));
        let mut above = vec![0.0];
        for block in &blocks {
            above.push(above[above.len() - 1] + block.height);
        }
        Self { blocks, above }
    }

    /// A qué altura empieza una fila.
    fn top(&self, row: usize) -> f32 {
        let before = self.blocks.partition_point(|block| block.row < row);
        PADDING + row as f32 * LINE_HEIGHT + self.above[before]
    }

    fn under(&self, row: usize) -> &[Block] {
        let from = self.blocks.partition_point(|block| block.row < row);
        let to = self.blocks.partition_point(|block| block.row <= row);
        &self.blocks[from..to]
    }

    /// La primera fila que llega más abajo de `y`.
    fn first_at(&self, y: f32, rows: usize) -> usize {
        let (mut low, mut high) = (0, rows);
        while low < high {
            let middle = (low + high) / 2;
            if self.top(middle + 1) <= y {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        low
    }
}

/// La fila de una línea. Las que ya no están igual no tienen una.
fn row_of(rows: &[Row], line: &Line) -> Option<usize> {
    rows.iter()
        .position(|row| Line::of(row).as_ref() == Some(line))
}

/// La fila más parecida a una línea que ya no está donde estaba.
fn nearest(rows: &[Row], line: &Line) -> Option<usize> {
    let lines = rows.iter().enumerate();
    let lines = lines.filter_map(|(at, row)| Some((at, Line::of(row)?)));
    let key = |it: &Line| (it.text != line.text, it.number.abs_diff(line.number));
    lines.min_by_key(|(_, it)| key(it)).map(|(at, _)| at)
}

fn text_height(ui: &Ui, text: &str, width: f32) -> f32 {
    let font = FontId::proportional(14.0);
    // Un salto al final también ocupa su línea.
    let text = format!("{text} ");
    let galley = ui.painter().layout(text, font, colors().strong, width);
    galley.size().y.ceil()
}

fn said_width(room: f32) -> f32 {
    (room - INDENT - RIGHT).max(120.0)
}

fn blocks(ui: &Ui, marks: &Marks, (repo, path): &File, rows: &[Row], room: f32) -> Places {
    let width = said_width(room);
    let here = |it: &&Comment| it.is_on(repo, path);
    let added = marks.comments.added().iter().filter(here);
    let added = added.filter(|it| !it.is_changed).filter_map(|it| {
        Some(Block {
            row: row_of(rows, &it.line)?,
            id: it.id,
            is_draft: false,
            // Sus márgenes: 4 arriba, 6 abajo y 6 dentro, a cada lado.
            height: text_height(ui, &it.text, width - 27.0) + 22.0,
        })
    });
    // Un cuadro a medias no desaparece porque su línea cambie.
    let drafts = marks.comments.drafts().iter().filter(here);
    let drafts = drafts.filter_map(|it| {
        let text = text_height(ui, &it.text, width - 24.0);
        Some(Block {
            row: row_of(rows, &it.line).or_else(|| nearest(rows, &it.line))?,
            id: it.id,
            is_draft: true,
            height: 6.0 + (text + 16.0).max(BOX_HEIGHT) + 8.0 + style::INLINE + 8.0,
        })
    });
    Places::new(added.chain(drafts).collect())
}

fn box_id(id: u64) -> Id {
    Id::unique(("comentario", id))
}

fn code(ui: &mut Ui, marks: &mut Marks, file: &File, rows: &[Row], version: u64) {
    let area = ui.max_rect();
    let places = blocks(ui, marks, file, rows, area.width());
    let height = places.top(rows.len()) + PADDING;
    let width = changes::rows_width(ui, rows);
    let region_id = Id::unique("codigo-de-cambios");
    let (region, scroll) = changes::arrow_scroll(ui, region_id, area);

    let revealed = marks
        .reveal
        .as_ref()
        .filter(|(it, _)| it == file)
        .and_then(|(_, line)| row_of(rows, line));
    // El cuadro con el teclado se dibuja aunque no se vea, para no perderlo.
    let typing = places.blocks.iter().find(|block| {
        block.is_draft
            && (marks.focus_box == Some(block.id)
                || ui.memory(|memory| memory.has_focus(box_id(block.id))))
    });
    let typing = typing.map(|block| block.row);

    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let mut area_of_lines = egui::ScrollArea::both()
        .id_salt(("lineas", file))
        .auto_shrink([false, false]);
    // Si el archivo cambió, lo que se estaba leyendo sigue en su lugar.
    let moved = marks
        .anchor
        .as_ref()
        .filter(|anchor| anchor.file == *file && anchor.version != version);
    if let Some(anchor) = moved
        && let Some(row) = nearest(rows, &anchor.line)
    {
        area_of_lines = area_of_lines.vertical_scroll_offset(places.top(row) + anchor.past);
    }
    let output = area_of_lines.show_viewport(ui, |ui, viewport| {
        if scroll != Vec2::ZERO {
            ui.scroll_with_delta(scroll);
        }
        let origin = ui.min_rect().min;
        let width = width.max(ui.available_width());
        ui.set_width(width);
        ui.set_height(height);
        let first = places
            .first_at(viewport.min.y, rows.len())
            .saturating_sub(1);
        let last = places.first_at(viewport.max.y, rows.len()) + 2;
        let mut drawn: Vec<_> = (first..last.min(rows.len())).collect();
        drawn.extend(revealed.into_iter().chain(typing));
        drawn.sort_unstable();
        drawn.dedup();
        for at in drawn {
            let rect =
                Rect::from_min_size(origin + vec2(0.0, places.top(at)), vec2(width, LINE_HEIGHT));
            code_row(ui, marks, file, rows, at, rect, revealed == Some(at));
            let mut top = rect.bottom();
            for block in places.under(at) {
                // Lo comentado no se corre con el desplazamiento horizontal.
                let left = ui.clip_rect().left() + INDENT;
                let size = vec2(said_width(ui.clip_rect().width()), block.height);
                let rect = Rect::from_min_size(pos2(left, top), size);
                top += block.height;
                if block.is_draft {
                    draft_box(ui, marks, file, block.id, rect);
                } else {
                    said(ui, marks, block.id, rect);
                }
            }
        }
    });
    style::focus_ring(ui, area, &region);

    let offset = output.state.clamped_offset().y;
    let first = places.first_at(offset, rows.len());
    let line = rows.iter().enumerate().skip(first).find_map(|(at, row)| {
        let line = Line::of(row).filter(|line| !line.text.trim().is_empty())?;
        Some((at, line))
    });
    // Arriba del todo se queda arriba, y se ve lo nuevo.
    marks.anchor = line.filter(|_| offset > 0.0).map(|(at, line)| Anchor {
        file: file.clone(),
        version,
        line,
        past: offset - places.top(at),
    });
}

/// Una línea, que se puede elegir para comentarla.
fn code_row(
    ui: &mut Ui,
    marks: &mut Marks,
    file: &File,
    rows: &[Row],
    at: usize,
    rect: Rect,
    is_revealed: bool,
) {
    // Sin choques que mostrar, no hay versiones que nombrar.
    let look = changes::look(&rows[at], "", "");
    let visible = ui.clip_rect();
    let (repo, path) = file;
    let Some(line) = Line::of(&rows[at]) else {
        changes::paint_line(ui.painter(), rect, &look);
        let response = ui.interact(rect, Id::unique(("trozo", file, at)), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &*look.text));
        return;
    };
    let id = Id::unique(("linea", file, line.side, line.number));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| {
        let name = if line.side == Side::Removed {
            t!("review.comment_removed", line = line.number)
        } else {
            t!("review.comment_line", line = line.number)
        };
        let line = format!("{} {}", look.sign, look.text);
        WidgetInfo::labeled(Role::Button, true, format!("{name}: {}", line.trim()))
    });
    changes::paint_line(ui.painter(), rect, &look);
    // Lo que se ve de la fila: con líneas largas es más ancha que la vista.
    let seen = rect.with_min_x(visible.left()).with_max_x(visible.right());
    let is_commented = marks
        .comments
        .all()
        .any(|it| it.is_on(repo, path) && it.line == line);
    if is_commented {
        let bar = Rect::from_min_size(pos2(seen.left(), rect.top()), vec2(3.0, rect.height()));
        ui.painter().rect_filled(bar, 0.0, colors().accent);
    }
    if response.hovered() || response.has_focus() {
        let at = pos2(seen.left() + 1.0, rect.top() + 2.0);
        let plus = Rect::from_min_size(at, Vec2::splat(16.0));
        ui.painter().rect_filled(plus, 4.0, colors().accent);
        let font = FontId::proportional(14.0);
        let center = egui::Align2::CENTER_CENTER;
        ui.painter()
            .text(plus.center(), center, "+", font, colors().on_accent);
    }
    if is_revealed {
        response.request_focus();
        ui.scroll_to_rect(seen.with_max_y(seen.bottom() + 3.0 * LINE_HEIGHT), None);
        marks.reveal = None;
    }
    if response.gained_focus() {
        ui.scroll_to_rect(seen, None);
    }
    if response.has_focus() {
        let ring = Stroke::new(1.5, colors().accent);
        ui.painter()
            .rect_stroke(seen.shrink(1.0), 4.0, ring, StrokeKind::Inside);
        changes::lock_arrows(ui, id);
        move_with_arrows(ui, marks, file, rows, at);
    }
    if response.clicked() {
        marks.selected = Some(file.clone());
        marks.focus_box = Some(marks.comments.open(repo, path, line));
        ui.ctx().request_repaint();
    }
}

/// Desde una línea, arriba y abajo llevan a la vecina y a los lados se desplaza el código.
fn move_with_arrows(ui: &mut Ui, marks: &mut Marks, file: &File, rows: &[Row], at: usize) {
    let pressed = |key| ui.input(|input| input.key_pressed(key));
    let next = if pressed(Key::ArrowUp) {
        rows[..at].iter().rev().find_map(Line::of)
    } else if pressed(Key::ArrowDown) {
        rows[at + 1..].iter().find_map(Line::of)
    } else {
        None
    };
    if let Some(line) = next {
        marks.reveal = Some((file.clone(), line));
        ui.ctx().request_repaint();
    }
    let step = if pressed(Key::ArrowLeft) {
        3.0
    } else if pressed(Key::ArrowRight) {
        -3.0
    } else {
        return;
    };
    ui.scroll_with_delta(vec2(step * LINE_HEIGHT, 0.0));
}

/// El cuadro donde se escribe un comentario.
fn draft_box(ui: &mut Ui, marks: &mut Marks, file: &File, id: u64, rect: Rect) {
    let line = marks.comments.drafts().iter().find(|it| it.id == id);
    let Some(line) = line.map(|it| it.line.clone()) else {
        return;
    };
    let inside = rect.shrink2(vec2(0.0, 6.0));
    let builder = UiBuilder::new().id_salt(("cuadro", id)).max_rect(inside);
    let mut pressed = (false, false);
    ui.scope_builder(builder, |ui| {
        style::apply(ui);
        let mut blank = true;
        if let Some(text) = marks.comments.draft_mut(id) {
            let height = inside.height() - 8.0 - style::INLINE;
            let field = style::text_area(ui, box_id(id), text, height);
            style::field_name(ui, &field, &t!("review.box"));
            if marks.focus_box == Some(id) {
                marks.focus_box = None;
                field.request_focus();
                ui.scroll_to_rect(rect, None);
            }
            blank = text.trim().is_empty();
        }
        style::trailing(ui, |ui| {
            let add = t!("review.add").into_owned();
            let cancel = t!("review.cancel").into_owned();
            pressed = style::inline_pair(ui, !blank, add, cancel);
        });
    });
    let (add, cancel) = pressed;
    if add {
        marks.comments.add(id);
    } else if cancel {
        marks.comments.cancel(id);
    } else {
        return;
    }
    marks.reveal = Some((file.clone(), line));
    ui.ctx().request_repaint();
}

/// Un comentario agregado, bajo su línea.
fn said(ui: &mut Ui, marks: &Marks, id: u64, rect: Rect) {
    let Some(comment) = marks.comments.added().iter().find(|it| it.id == id) else {
        return;
    };
    let boxed = rect
        .with_min_y(rect.top() + 4.0)
        .with_max_y(rect.bottom() - 6.0);
    let response = ui.interact(boxed, Id::unique(("dicho", id)), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &*comment.text));
    ui.painter().rect_filled(boxed, 4.0, colors().panel);
    let bar = boxed.with_max_x(boxed.left() + 3.0);
    ui.painter().rect_filled(bar, 0.0, colors().accent);
    let font = FontId::proportional(14.0);
    let text = ui.painter().layout(
        comment.text.clone(),
        font,
        colors().strong,
        boxed.width() - 27.0,
    );
    ui.painter()
        .galley(boxed.min + vec2(15.0, 6.0), text, colors().strong);
}

/// El lugar de un comentario, como «api/…/pedidos.service.ts:26»: con la carpeta del archivo si
/// cabe en `width`.
fn place(ui: &Ui, comment: &Comment, width: f32) -> String {
    let parts: Vec<_> = comment.path.iter().map(|it| it.to_string_lossy()).collect();
    let (repo, line) = (&comment.repo, comment.line.number);
    let whole = format!("{repo}/{}:{line}", shown_path(&comment.path));
    if parts.len() < 2 {
        return whole;
    }
    let name = &parts[parts.len() - 1];
    let near = format!("{repo}/…/{}/{name}:{line}", parts[parts.len() - 2]);
    let font = FontId::monospace(13.0);
    let fits = style::line(ui, &near, font, colors().text, f32::INFINITY)
        .size()
        .x
        <= width;
    if fits {
        near
    } else {
        format!("{repo}/…/{name}:{line}")
    }
}

/// Los comentarios agregados. Al pulsar uno se muestran su archivo y su línea.
fn comment_list(ui: &mut Ui, view: &mut ChangesView) {
    let size = ui.available_size();
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    boxed(ui, rect);
    let inside = rect.shrink(1.0);
    let sorted = view.marks.comments.sorted();
    let mut chosen = None;
    let builder = UiBuilder::new().id_salt("comentarios").max_rect(inside);
    ui.scope_builder(builder, |ui| {
        ui.set_clip_rect(inside);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        egui::ScrollArea::vertical()
            .id_salt("pie")
            .auto_shrink([false, false])
            .show_rows(ui, SAID_HEIGHT, sorted.len(), |ui, range| {
                for comment in &sorted[range] {
                    if said_row(ui, comment).clicked() {
                        chosen = Some((*comment).clone());
                    }
                }
            });
    });
    if let Some(comment) = chosen {
        let file = (comment.repo, comment.path);
        view.marks.selected = Some(file.clone());
        view.marks.reveal = Some((file, comment.line));
        ui.ctx().request_repaint();
    }
}

fn said_row(ui: &mut Ui, comment: &Comment) -> Response {
    let size = vec2(ui.available_width(), SAID_HEIGHT);
    let (_, rect) = ui.allocate_space(size);
    let response = ui.interact(rect, Id::unique(("pie", comment.id)), Sense::click());
    let place_width = PLACE_WIDTH.min(rect.width() * 0.45);
    let place = place(ui, comment, place_width);
    response.widget_info(|| {
        let label = format!("{place}. {}", comment.text);
        WidgetInfo::labeled(Role::Button, true, label)
    });
    if response.hovered() {
        ui.painter().rect_filled(rect, 0.0, colors().button);
    }
    let line = Stroke::new(1.0, colors().line);
    ui.painter()
        .hline(rect.x_range(), rect.bottom() - 0.5, line);
    style::focus_ring(ui, rect, &response);
    let left = rect.left() + 14.0;
    let first = comment.text.lines().next().unwrap_or_default();
    let width = rect.right() - 14.0 - left - place_width - 12.0;
    for (x, text, font, color, width) in [
        (
            left,
            &*place,
            FontId::monospace(13.0),
            colors().text,
            place_width,
        ),
        (
            left + place_width + 12.0,
            first,
            FontId::proportional(14.0),
            colors().strong,
            width,
        ),
    ] {
        let text = style::line(ui, text, font, color, width);
        let at = pos2(x, rect.center().y - text.size().y / 2.0);
        ui.painter().galley(at, text, color);
    }
    let full = format!("{}:{}", shown_path(&comment.path), comment.line.number);
    response.on_hover_text(format!("{}/{full}\n{}", comment.repo, comment.text))
}
