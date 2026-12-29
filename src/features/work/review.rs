//! «Cambios sin commit»: los archivos de todos los repos por repo, el código del elegido con sus
//! comentarios y, al pie, la lista de los agregados.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, CornerRadius, FontId, Frame, Id, Key, Layout, Margin, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, text::LayoutJob,
    vec2,
};
use rust_i18n::t;

mod send;

pub use send::Parcel;
use send::{Footer, Sending};

use super::{Desk, Seen};
use crate::core::comments::{self, Comment, Comments, Line, Side, Spot};
use crate::core::git::Failure;
use crate::core::i18n;
use crate::core::review::{Content, FileChange, Files, Kind, Row};
use crate::core::workspace::Repo;
use crate::features::action::{Action, ViewAction};
use crate::features::repo::detail::changes::{self, FileRow, LINE_HEIGHT};
use crate::features::repo::detail::shown_path;
use crate::services::changes_reader::{ChangesReader, EVERY, Read, Tally};
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

const LIST_WIDTH: f32 = 250.0;
const GROUP_HEIGHT: f32 = 32.0;
const FAILED_HEIGHT: f32 = 42.0;
const CONFLICTS_HEIGHT: f32 = 86.0;
const FILE_HEIGHT: f32 = 52.0;
/// El aire sobre la primera línea del código y bajo la última.
const PADDING: f32 = 6.0;
/// Dónde empiezan un comentario y su cuadro, y lo que dejan a la derecha.
const INDENT: f32 = 62.0;
const RIGHT: f32 = 12.0;
const BOX_HEIGHT: f32 = 56.0;
/// Lo que ocupa, a lo más, la explicación de por qué no hay código sobre un cuadro.
const WHY_HEIGHT: f32 = 120.0;
/// Entre cuántas líneas a la vista se busca una que sirva para no perder lo que se lee.
const ANCHORS: usize = 30;
/// La lista del pie: el alto de una fila, cuántas se ven sin desplazar y el ancho del lugar.
const SAID_HEIGHT: f32 = 32.0;
/// Con lugar y en la ventana chica.
const SAID_ROWS: [usize; 2] = [4, 2];
const PLACE_WIDTH: f32 = 270.0;
/// Con menos ancho que esto para la pantalla, se compacta.
const NARROW: f32 = 640.0;
/// El lado de «Cambiar» y «Quitar».
const ACTION: f32 = 26.0;

/// El archivo de un repo.
type File = (String, PathBuf);

/// Una línea a la vista y cuánto se pasó de ella, para no perder lo que se lee cuando el
/// archivo cambia.
struct Anchor {
    file: File,
    version: u64,
    /// La primera fila a la vista cuando se eligió, y la elegida.
    first: usize,
    row: usize,
    spot: Spot,
    past: f32,
}

/// La línea que tiene el teclado, para que la siga si el archivo cambia.
struct Held {
    file: File,
    version: u64,
    spot: Spot,
}

/// En qué fila va cada comentario de un archivo. Se calcula solo cuando cambian el archivo o los
/// comentarios.
struct Placed {
    file: File,
    version: u64,
    revision: u64,
    print: u64,
    /// Lo que mide la línea más larga.
    width: f32,
    /// El comentario, su fila y si todavía se está escribiendo.
    blocks: Vec<(u64, usize, bool)>,
    /// Las filas que tienen comentarios.
    commented: HashSet<usize>,
}

#[derive(Default)]
pub struct ChangesView {
    reader: ChangesReader,
    marks: Marks,
    send: Sending,
}

/// Lo que la persona puso y dejó en la pantalla.
#[derive(Default)]
struct Marks {
    comments: Comments,
    /// El archivo elegido. Sin uno, se ve el primero.
    selected: Option<File>,
    /// El archivo que se pidió ver desde el pie: se muestra aunque ya no tenga cambios.
    asked: Option<File>,
    /// El cuadro que toma el teclado la próxima vez que se dibuje.
    focus_box: Option<u64>,
    /// La línea que se trae a la vista y toma el teclado.
    reveal: Option<(File, Line)>,
    /// El teclado va al código o, sin él, a la fila del archivo.
    focus_code: bool,
    /// La fila del pie que toma el teclado.
    focus_said: Option<u64>,
    anchor: Option<Anchor>,
    held: Option<Held>,
    placed: Option<Placed>,
}

/// Los archivos que se listan de un repo. Con algunos por resolver se ven en su vista.
fn listed(files: &Files) -> &[FileChange] {
    if files.review.unmerged.is_empty() {
        &files.review.files
    } else {
        &[]
    }
}

/// Los archivos de lo leído, si se leyó bien.
fn files_of(read: Option<&Read>) -> Option<&Files> {
    match read {
        Some(Ok(Some(files))) => Some(files),
        _ => None,
    }
}

fn is_written(draft: &Comment) -> bool {
    !draft.text.trim().is_empty()
}

impl Marks {
    /// El que se pidió desde el pie, mientras sea el elegido y tenga comentarios.
    fn pinned(&self) -> Option<&File> {
        let file = self.asked.as_ref();
        let file = file.filter(|&file| self.selected.as_ref() == Some(file))?;
        let (repo, path) = file;
        let mut added = self.comments.added().iter();
        added.any(|it| it.is_on(repo, path)).then_some(file)
    }

    /// Lo que se muestra de un archivo sin código, en orden de línea: los comentarios y los cuadros
    /// que no se pueden perder de vista, cada uno con si es un cuadro.
    fn stranded(&self, ui: &Ui, file: &File) -> Vec<(u64, bool)> {
        let (repo, path) = file;
        let held = self.held_drafts(ui, file);
        let drafts = self.comments.drafts().iter();
        let drafts: Vec<_> = drafts.filter(|it| held.contains(&it.id)).collect();
        // Mientras se cambia uno, en su lugar va el cuadro.
        let added = self.comments.added().iter().filter(|it| {
            it.is_on(repo, path) && !drafts.iter().any(|draft| draft.replaces == Some(it.id))
        });
        let mut shown: Vec<_> = added.map(|it| (it, false)).collect();
        shown.extend(drafts.iter().map(|&it| (it, true)));
        shown.sort_by_key(|(it, is_draft)| (it.line().number, *is_draft, it.id));
        shown
            .into_iter()
            .map(|(it, is_draft)| (it.id, is_draft))
            .collect()
    }

    /// Los cuadros de un archivo que no se pueden perder de vista: con algo escrito o con el
    /// teclado.
    fn held_drafts(&self, ui: &Ui, (repo, path): &File) -> Vec<u64> {
        let here = self.comments.drafts().iter();
        let here = here.filter(|it| it.is_on(repo, path));
        let held =
            here.filter(|it| is_written(it) || ui.memory(|memory| memory.has_focus(box_id(it.id))));
        held.map(|it| it.id).collect()
    }
}

impl ChangesView {
    pub fn poll(&mut self, tally: &mut Tally) {
        for repo in self.reader.poll() {
            if let Some(files) = files_of(self.reader.read(&repo)) {
                self.marks.comments.follow(&repo, files);
            }
            if let Some((files, at)) = self.reader.count(&repo) {
                tally.keep(&repo, Some(files), at);
            }
        }
    }

    /// Dónde está cada comentario que se perdería al cerrar, como «api/src/a.ts:26».
    pub fn unsent(&self) -> Vec<String> {
        let unsent = self.marks.comments.unsent().into_iter();
        unsent.map(whole_place).collect()
    }

    fn files(&self, repo: &str) -> Option<&Files> {
        files_of(self.reader.read(repo))
    }

    /// El archivo que se ve: el elegido mientras tenga cambios, un cuadro a medias o se haya pedido
    /// desde el pie y, si no, el primero.
    fn selection(&mut self, ui: &Ui, repos: &[Repo]) -> Option<File> {
        if let Some(file) = &self.marks.selected {
            let (repo, path) = file;
            let is_there = match self.reader.read(repo) {
                Some(Ok(Some(files))) => listed(files).iter().any(|file| file.path == *path),
                // Un repo que falla puede volver: lo elegido se conserva.
                Some(Err(_)) => true,
                _ => false,
            };
            let is_member = repos.iter().any(|it| it.name == *repo);
            let is_held = !self.marks.held_drafts(ui, file).is_empty();
            if is_member && (is_there || is_held || self.marks.pinned() == Some(file)) {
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

pub fn show(ui: &mut Ui, desk: &mut Desk, seen: &[Seen], actions: &mut Vec<Action>) {
    let repos: Vec<_> = desk
        .workspace
        .repos
        .iter()
        .map(|repo| (repo.name.clone(), desk.workspace.path_of(repo)))
        .collect();
    let view = &mut desk.changes;
    view.reader
        .retain(|name| repos.iter().any(|(repo, _)| repo == name));
    let selected = view.selection(ui, &desk.workspace.repos);
    // Lo que se pidió mostrar de un archivo que ya no se ve no queda esperando.
    view.marks
        .reveal
        .take_if(|(file, _)| Some(&*file) != selected.as_ref());
    view.marks.focus_code &= selected.is_some();
    view.ask(ui, &repos, selected.as_ref());

    let is_narrow = ui.available_width() < NARROW;
    let (margin, gap) = if is_narrow {
        (Margin::symmetric(16, 12), 8.0)
    } else {
        (Margin::symmetric(20, 16), 12.0)
    };
    Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = gap;
        title(ui, &desk.changes, &repos, is_narrow);
        let said = desk.changes.marks.comments.added().len();
        let said = said.min(SAID_ROWS[usize::from(is_narrow)]);
        let footer = Footer::new(ui, &mut desk.changes, &desk.sessions, seen, is_narrow);
        let below = footer.as_ref().map_or(0.0, |footer| {
            said as f32 * SAID_HEIGHT + 2.0 + footer.height() + 2.0 * gap
        });
        let size = ui.available_size() - vec2(0.0, below);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        boxed(ui, rect);
        body(ui, rect, desk, &repos, selected.as_ref(), actions);
        if let Some(footer) = footer {
            let view = &mut desk.changes;
            comment_list(ui, view, said, is_narrow);
            footer.show(ui, view, &desk.sessions, actions);
        }
    });
}

fn boxed(ui: &Ui, rect: Rect) {
    let line = Stroke::new(1.0, colors().line);
    ui.painter()
        .rect(rect, 10.0, colors().card, line, StrokeKind::Inside);
}

fn title(ui: &mut Ui, view: &ChangesView, repos: &[(String, PathBuf)], is_narrow: bool) {
    let changed: Vec<_> = repos
        .iter()
        .filter_map(|(name, _)| view.files(name))
        .filter(|files| !files.review.files.is_empty())
        .collect();
    let totals = (!changed.is_empty()).then(|| {
        let files = changed.iter().map(|it| it.review.files.len()).sum();
        let summary = t!(
            "review.summary",
            files = i18n::count("repo.files", files),
            repos = i18n::count("home.repos", changed.len())
        );
        let added = changed.iter().map(|it| it.review.added()).sum();
        let removed = changed.iter().map(|it| it.review.removed()).sum();
        (added, removed, summary)
    });
    let heading = |ui: &mut Ui| {
        let title = RichText::new(t!("repo.uncommitted")).size(26.0);
        ui.label(title.color(colors().strong));
    };
    // En la ventana chica, los totales van bajo el título.
    if is_narrow {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            heading(ui);
            if let Some((added, removed, summary)) = totals {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    changes::totals(ui, added, removed);
                    ui.label(summary);
                });
            }
        });
        return;
    }
    style::trailing(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if let Some((added, removed, summary)) = totals {
            // De derecha a izquierda.
            ui.label(summary);
            changes::totals(ui, added, removed);
        }
        ui.with_layout(Layout::left_to_right(Align::Center), heading);
    });
}

/// La lista y el código, o por qué no hay nada que listar.
fn body(
    ui: &mut Ui,
    rect: Rect,
    desk: &mut Desk,
    repos: &[(String, PathBuf)],
    selected: Option<&File>,
    actions: &mut Vec<Action>,
) {
    // Un repo sin leer su código todavía tiene su rama en el estado del workspace.
    let branches: HashMap<_, _> = repos
        .iter()
        .filter_map(|(name, _)| Some((name.clone(), desk.branch(name)?.to_owned())))
        .collect();
    let view = &mut desk.changes;
    if entries(view, repos).is_empty() {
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
    let list_width = LIST_WIDTH.min(inside.width() * 0.4);
    let (list, code) = inside.split_left_right_at_x(inside.left() + list_width);
    let mut chosen = None;
    let list_ui = UiBuilder::new().id_salt("lista de cambios").max_rect(list);
    ui.scope_builder(list_ui, |ui| {
        ui.set_clip_rect(list);
        file_list(ui, view, (repos, &branches), selected, &mut chosen, actions);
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
    Conflicts(&'a str),
    File(&'a str, &'a Path, String),
}

impl Entry<'_> {
    fn height(&self) -> f32 {
        match self {
            Self::Group(..) => GROUP_HEIGHT,
            Self::Failed(..) => FAILED_HEIGHT,
            Self::Conflicts(_) => CONFLICTS_HEIGHT,
            _ => FILE_HEIGHT,
        }
    }
}

fn entries<'a>(view: &'a ChangesView, repos: &'a [(String, PathBuf)]) -> Vec<Entry<'a>> {
    let mut entries = Vec::new();
    for (name, _) in repos {
        let Some(read) = view.reader.read(name) else {
            continue;
        };
        let files = files_of(Some(read));
        let failure = view.reader.failure(name);
        let unmerged = files.map_or(0, |files| files.review.unmerged.len());
        let listed = files.map_or(&[][..], listed);
        // Los que ya no se listan y tienen un cuadro a medias, para poder volver, o se pidieron ver.
        let drafts = view.marks.comments.drafts().iter();
        let drafts = drafts.filter(|it| it.repo == *name && is_written(it));
        let mut away: Vec<&Path> = drafts.map(|it| it.path.as_path()).collect();
        let pinned = view.marks.pinned().filter(|(repo, _)| repo == name);
        away.extend(pinned.map(|(_, path)| path.as_path()));
        away.retain(|path| !listed.iter().any(|file| file.path == *path));
        away.sort_unstable();
        away.dedup();
        if failure.is_none() && unmerged == 0 && listed.is_empty() && away.is_empty() {
            continue;
        }
        entries.push(Entry::Group(name, files));
        if let Some(failure) = failure {
            let why = match failure {
                Failure::Silent => t!("repo.silent").into_owned(),
                Failure::Git(err) => err.clone(),
            };
            entries.push(Entry::Failed(name, why));
        }
        if unmerged > 0 {
            entries.push(Entry::Conflicts(name));
        }
        entries.extend(listed.iter().map(|file| {
            let note = match file.kind {
                Kind::Image => t!("repo.image").into_owned(),
                Kind::Binary => t!("repo.binary").into_owned(),
                Kind::Text => changes::counts(file.added, file.removed),
            };
            Entry::File(name, &file.path, note)
        }));
        entries.extend(away.into_iter().map(|path| {
            let note = match read {
                Ok(None) => t!("repo.missing"),
                _ if unmerged > 0 => t!("repo.to_resolve"),
                _ => t!("repo.clean"),
            };
            Entry::File(name, path, note.into_owned())
        }));
    }
    entries
}

fn file_row_id(repo: &str, path: &Path) -> Id {
    Id::unique(("cambio", repo, path))
}

fn file_list(
    ui: &mut Ui,
    view: &ChangesView,
    (repos, branches): (&[(String, PathBuf)], &HashMap<String, String>),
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
                    Entry::Group(name, files) => {
                        let branch = branches.get(*name).map(String::as_str);
                        group_row(ui, rect, name, *files, branch);
                    }
                    Entry::Failed(name, why) => failed_row(ui, rect, name, why),
                    Entry::Conflicts(name) => {
                        if conflicts_row(ui, rect, name) {
                            let name = (*name).to_owned();
                            actions.push(Action::View(ViewAction::ShowRepo(name)));
                        }
                    }
                    Entry::File(name, path, note) => {
                        let added = view.marks.comments.added().iter();
                        let comments = added.filter(|it| it.is_on(name, path)).count();
                        let row = FileRow {
                            path,
                            note,
                            on: selected.is_some_and(|(repo, it)| repo == name && it == path),
                            comments,
                        };
                        if row.show(ui, rect, file_row_id(name, path)).clicked() {
                            *chosen = Some(((*name).to_owned(), path.to_path_buf()));
                        }
                    }
                }
            }
        });
}

/// El nombre de un repo, su rama y sus líneas.
fn group_row(ui: &mut Ui, rect: Rect, name: &str, files: Option<&Files>, known: Option<&str>) {
    let response = ui.interact(rect, Id::unique(("grupo", name)), Sense::hover());
    let branch = files.map(|files| {
        let branch = files.review.branch.clone();
        branch.unwrap_or_else(|| t!("repo.detached").into_owned())
    });
    let branch = branch.or_else(|| known.map(str::to_owned));
    let branch = branch.unwrap_or_default();
    // Sin archivos en la lista no hay líneas que sumar.
    let summed = files.filter(|files| !listed(files).is_empty());
    let lines = summed.map(|files| (files.review.added(), files.review.removed()));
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

/// La línea bajo lo que se dice de un repo en lugar de sus archivos.
fn under(ui: &Ui, rect: Rect) {
    let line = Stroke::new(1.0, colors().line);
    ui.painter()
        .hline(rect.x_range(), rect.bottom() - 0.5, line);
}

/// Por qué no se pudo leer un repo.
fn failed_row(ui: &mut Ui, rect: Rect, name: &str, why: &str) {
    let response = ui.interact(rect, Id::unique(("falla", name)), Sense::hover());
    let label = format!("{}. {why}", t!("repo.error"));
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &*label));
    under(ui, rect);
    let width = rect.width() - 46.0;
    let color = colors().error;
    let font = FontId::proportional(14.0);
    let mut job = LayoutJob::simple(why.to_owned(), font, color, width);
    job.wrap.max_rows = 2;
    let text = ui.painter().layout_job(job);
    let mark = Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(16.0));
    Icon::Alert.paint_state(ui.painter(), mark);
    let at = pos2(rect.left() + 36.0, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, color);
    response.on_hover_text(why);
}

/// Un repo con archivos por resolver, que se ven en su vista. Responde si se pidió ir.
fn conflicts_row(ui: &mut Ui, rect: Rect, name: &str) -> bool {
    under(ui, rect);
    let builder = UiBuilder::new()
        .id_salt(("choques", name))
        .max_rect(rect.shrink(12.0));
    let mut pressed = false;
    ui.scope_builder(builder, |ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        ui.spacing_mut().interact_size.y = 20.0;
        ui.horizontal(|ui| {
            style::warning_icon(ui);
            let text = style::strong(t!("repo.unmerged"));
            ui.add(egui::Label::new(text).truncate());
        });
        ui.spacing_mut().interact_size.y = 34.0;
        let text = t!("review.show_repo", repo = name);
        pressed = style::secondary(ui, text).clicked();
    });
    pressed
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
    let ChangesView { reader, marks, .. } = view;
    let read = reader.read(repo);
    let files = files_of(read);
    let content = files.and_then(|files| files.contents.get(path));
    if let Some(Content::Rows(rows)) = content {
        let inside = UiBuilder::new().max_rect(body);
        let version = reader.version(repo);
        ui.scope_builder(inside, |ui| code(ui, marks, file, rows, version));
        return;
    }
    // Sin código, se dice por qué.
    let mut is_reading = false;
    let why = match (read, files) {
        _ if content.is_some() => None,
        _ if reader.failure(repo).is_some() => Some(t!("repo.error")),
        (Some(Ok(None)), _) => Some(t!("repo.missing")),
        (_, Some(files)) if !files.review.unmerged.is_empty() => Some(t!("repo.to_resolve")),
        (_, Some(files)) if files.review.files.is_empty() => Some(t!("repo.all_committed")),
        (_, Some(files)) if !files.review.files.iter().any(|it| it.path == *path) => {
            Some(t!("repo.no_lines"))
        }
        _ => {
            is_reading = true;
            Some(t!("repo.reading"))
        }
    };
    if !is_reading {
        marks.reveal = None;
    }
    let kept = marks.stranded(ui, file);
    let (top, rest) = if kept.is_empty() {
        (body, None)
    } else {
        let height = WHY_HEIGHT.min(body.height() * 0.5);
        let (top, rest) = body.split_top_bottom_at_y(body.top() + height);
        (top, Some(rest))
    };
    let root = repos.iter().find(|(it, _)| it == repo);
    match (why, content, root) {
        (Some(why), ..) => {
            ui.put(top, egui::Label::new(why));
        }
        (None, Some(content), Some((_, root))) => {
            changes::no_code(ui, top, content, &root.join(path), actions);
        }
        _ => {}
    }
    if let Some(rest) = rest {
        stranded(ui, marks, file, &kept, rest);
    }
    let has_boxes = kept.iter().any(|(_, is_draft)| *is_draft);
    if !has_boxes && !is_reading && std::mem::take(&mut marks.focus_code) {
        ui.memory_mut(|memory| memory.request_focus(file_row_id(repo, path)));
    }
}

/// Los comentarios y cuadros de un archivo sin código a la vista, cada uno bajo la línea que se
/// comentó.
fn stranded(ui: &mut Ui, marks: &mut Marks, file: &File, kept: &[(u64, bool)], area: Rect) {
    let builder = UiBuilder::new().id_salt("sueltos").max_rect(area);
    ui.scope_builder(builder, |ui| {
        ui.set_clip_rect(area);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        egui::ScrollArea::vertical()
            .id_salt(("sueltos", file))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let width = ui.available_width();
                for &(id, is_draft) in kept {
                    let Some(comment) = marks.comments.all().find(|it| it.id == id) else {
                        continue;
                    };
                    let row = comment.line().row();
                    let height = block_height(ui, &comment.text, is_draft, said_width(width));
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(width, LINE_HEIGHT), Sense::hover());
                    let look = changes::look(&row, "", "");
                    response.widget_info(|| {
                        let line = format!("{} {}", look.sign, look.text);
                        WidgetInfo::labeled(Role::Label, true, line.trim())
                    });
                    changes::paint_line(ui.painter(), rect, &look);
                    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                    let left = rect.left() + INDENT;
                    let rect = Rect::from_min_size(
                        pos2(left, rect.top()),
                        vec2(said_width(width), height),
                    );
                    if !is_draft {
                        said(ui, marks, id, rect);
                    } else if draft_box(ui, marks, id, rect).is_some() {
                        let mut left = kept.iter().filter(|&&(it, is_draft)| is_draft && it != id);
                        marks.focus_box = left.next().map(|&(it, _)| it);
                        marks.focus_code = marks.focus_box.is_none();
                        ui.ctx().request_repaint();
                    }
                }
            });
    });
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
    rows.iter().position(|row| line.is(row))
}

/// La fila más parecida a una línea que ya no está donde estaba.
fn nearest(rows: &[Row], line: &Line) -> Option<usize> {
    let lines = rows.iter().enumerate();
    let lines = lines.filter_map(|(at, row)| Some((at, Line::parts(row)?)));
    let key =
        |(_, number, text): (Side, usize, &str)| (text != line.text, number.abs_diff(line.number));
    lines.min_by_key(|(_, it)| key(*it)).map(|(at, _)| at)
}

fn text_height(ui: &Ui, text: &str, width: f32) -> f32 {
    let font = FontId::proportional(14.0);
    // Un salto al final también ocupa su línea.
    let text = format!("{text} ");
    let galley = ui.painter().layout(text, font, colors().strong, width);
    galley.size().y.ceil()
}

/// El ancho para los comentarios bajo el código: lo que deja el canal de la barra.
fn comments_room(view: Rect) -> f32 {
    view.width() - f32::from(style::CHANNEL)
}

fn said_width(room: f32) -> f32 {
    (room - INDENT - RIGHT).max(120.0)
}

fn draft_height(ui: &Ui, text: &str, width: f32) -> f32 {
    let text = text_height(ui, text, width - 24.0);
    6.0 + (text + 16.0).max(BOX_HEIGHT) + 8.0 + style::INLINE + 8.0
}

/// Lo que mide un comentario bajo su línea, o su cuadro.
fn block_height(ui: &Ui, text: &str, is_draft: bool, width: f32) -> f32 {
    if is_draft {
        draft_height(ui, text, width)
    } else {
        // Sus márgenes: 4 arriba, 6 abajo y 6 dentro, a cada lado.
        text_height(ui, text, width - 27.0) + 22.0
    }
}

/// Pone al día en qué fila va cada comentario, si el archivo o los comentarios cambiaron.
fn place_comments(ui: &Ui, marks: &mut Marks, file: &File, rows: &[Row], version: u64) {
    let revision = marks.comments.revision();
    let known = marks.placed.take().filter(|it| it.file == *file);
    let same_rows = known.as_ref().filter(|it| it.version == version);
    if same_rows.is_some_and(|it| it.revision == revision) {
        marks.placed = known;
        return;
    }
    let (print, width) = match same_rows {
        Some(it) => (it.print, it.width),
        None => (comments::print(rows), changes::rows_width(ui, rows)),
    };
    let (repo, path) = file;
    let mut blocks = Vec::new();
    let mut commented = HashSet::new();
    let added = marks.comments.added().iter().map(|it| (it, false));
    let drafts = marks.comments.drafts().iter().map(|it| (it, true));
    for (it, is_draft) in added.chain(drafts).filter(|(it, _)| it.is_on(repo, path)) {
        let own = row_of(rows, it.line()).filter(|_| !it.is_changed);
        commented.extend(own);
        // Mientras se cambia, en su lugar va el cuadro.
        let mut drafts = marks.comments.drafts().iter();
        if !is_draft && drafts.any(|draft| draft.replaces == Some(it.id)) {
            continue;
        }
        // Un cuadro a medias no desaparece porque su línea cambie.
        let row = own.or_else(|| nearest(rows, it.line()).filter(|_| is_draft));
        blocks.extend(row.map(|row| (it.id, row, is_draft)));
    }
    marks.placed = Some(Placed {
        file: file.clone(),
        version,
        revision,
        print,
        width,
        blocks,
        commented,
    });
}

fn blocks(ui: &Ui, marks: &Marks, room: f32) -> Places {
    let width = said_width(room);
    let placed = marks.placed.iter().flat_map(|it| &it.blocks);
    let blocks = placed.filter_map(|&(id, row, is_draft)| {
        let mut all = marks.comments.all();
        let text = &all.find(|it| it.id == id)?.text;
        let height = block_height(ui, text, is_draft, width);
        Some(Block {
            row,
            id,
            is_draft,
            height,
        })
    });
    Places::new(blocks.collect())
}

fn box_id(id: u64) -> Id {
    Id::unique(("comentario", id))
}

fn line_id(file: &File, line: &Line) -> Id {
    Id::unique(("linea", file, line.side, line.number))
}

/// Si el archivo cambió, el teclado sigue a su línea; sin certeza de cuál es, pasa al código.
/// Responde la fila a la que fue.
fn keep_focus(ui: &Ui, marks: &mut Marks, file: &File, rows: &[Row], region: Id) -> Option<usize> {
    let placed = marks.placed.as_ref()?;
    let (version, print) = (placed.version, placed.print);
    let mut held = marks
        .held
        .take_if(|held| held.file == *file && held.version != version)?;
    let old = line_id(file, &held.spot.line);
    if !ui.memory(|memory| memory.has_focus(old)) {
        return None;
    }
    let Some(at) = held.spot.follow(rows, print) else {
        ui.memory_mut(|memory| memory.request_focus(region));
        return None;
    };
    let new = line_id(file, &held.spot.line);
    if new != old {
        ui.memory_mut(|memory| memory.request_focus(new));
    }
    held.version = version;
    marks.held = Some(held);
    Some(at)
}

fn code(ui: &mut Ui, marks: &mut Marks, file: &File, rows: &[Row], version: u64) {
    let area = ui.max_rect();
    place_comments(ui, marks, file, rows, version);
    let Some((print, width)) = marks.placed.as_ref().map(|it| (it.print, it.width)) else {
        return;
    };
    let places = blocks(ui, marks, comments_room(area));
    let height = places.top(rows.len()) + PADDING;
    let region_id = Id::unique("codigo-de-cambios");
    // Se intenta una sola vez: sin su línea ni una parecida, el teclado va al código.
    let asked = marks.reveal.take_if(|(it, _)| it == file);
    let revealed = asked
        .as_ref()
        .and_then(|(_, line)| row_of(rows, line).or_else(|| nearest(rows, line)));
    let focus_code = std::mem::take(&mut marks.focus_code);
    if focus_code || (asked.is_some() && revealed.is_none()) {
        ui.memory_mut(|memory| memory.request_focus(region_id));
    }
    let kept = keep_focus(ui, marks, file, rows, region_id);
    let (region, scroll) = changes::arrow_scroll(ui, region_id, area);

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
        .auto_shrink([false, false])
        .content_margin(style::CHANNELS);
    // Si el archivo cambió, lo que se estaba leyendo sigue en su lugar.
    let moved = marks
        .anchor
        .as_mut()
        .filter(|anchor| anchor.file == *file && anchor.version != version);
    if let Some(anchor) = moved {
        anchor.version = version;
        // Se vuelve a elegir después de dibujar.
        anchor.first = usize::MAX;
        if let Some(row) = anchor.spot.follow(rows, print) {
            area_of_lines = area_of_lines.vertical_scroll_offset(places.top(row) + anchor.past);
        }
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
        drawn.extend(revealed.into_iter().chain(typing).chain(kept));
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
                let size = vec2(said_width(comments_room(ui.clip_rect())), block.height);
                let rect = Rect::from_min_size(pos2(left, top), size);
                top += block.height;
                if !block.is_draft {
                    said(ui, marks, block.id, rect);
                } else if let Some(line) = draft_box(ui, marks, block.id, rect) {
                    marks.reveal = Some((file.clone(), line));
                    ui.ctx().request_repaint();
                }
            }
        }
    });
    style::focus_ring(ui, area, &region);
    let offset = output.state.clamped_offset().y;
    keep_place(marks, file, rows, &places, offset);
}

/// Anota qué línea se está leyendo: la primera a la vista que se pueda volver a encontrar.
fn keep_place(marks: &mut Marks, file: &File, rows: &[Row], places: &Places, offset: f32) {
    let Some(placed) = marks.placed.as_ref() else {
        return;
    };
    // Arriba del todo se queda arriba, y se ve lo nuevo.
    if offset <= 0.0 {
        marks.anchor = None;
        return;
    }
    let first = places.first_at(offset, rows.len());
    if let Some(anchor) = &mut marks.anchor
        && anchor.file == *file
        && anchor.first == first
    {
        anchor.past = offset - places.top(anchor.row);
        return;
    }
    let found = (first..rows.len().min(first + ANCHORS)).find_map(|at| {
        Line::parts(&rows[at]).filter(|(_, _, text)| !text.trim().is_empty())?;
        let spot = Spot::at(rows, at, placed.print)?;
        spot.is_findable().then_some((at, spot))
    });
    marks.anchor = found.map(|(row, spot)| Anchor {
        file: file.clone(),
        version: placed.version,
        first,
        row,
        spot,
        past: offset - places.top(row),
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
    let id = line_id(file, &line);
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
    let placed = marks.placed.as_ref();
    if placed.is_some_and(|it| it.commented.contains(&at)) {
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
    }
    if response.gained_focus() {
        ui.scroll_to_rect(seen, None);
    }
    if response.has_focus() {
        let ring = Stroke::new(1.5, colors().accent);
        ui.painter()
            .rect_stroke(seen.shrink(1.0), 4.0, ring, StrokeKind::Inside);
        changes::lock_arrows(ui, id);
        hold(marks, file, rows, at);
        move_with_arrows(ui, marks, file, rows, at);
    }
    if response.clicked() {
        marks.selected = Some(file.clone());
        marks.focus_box = marks.comments.open(repo, path, rows, at);
        ui.ctx().request_repaint();
    }
}

/// Anota la línea que tiene el teclado.
fn hold(marks: &mut Marks, file: &File, rows: &[Row], at: usize) {
    let Some(placed) = marks.placed.as_ref() else {
        return;
    };
    let is_known = marks.held.as_ref().is_some_and(|held| {
        held.file == *file && held.version == placed.version && held.spot.line.is(&rows[at])
    });
    if !is_known {
        marks.held = Spot::at(rows, at, placed.print).map(|spot| Held {
            file: file.clone(),
            version: placed.version,
            spot,
        });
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

/// El cuadro donde se escribe un comentario. Si se agrega o se cancela, responde su línea.
fn draft_box(ui: &mut Ui, marks: &mut Marks, id: u64, rect: Rect) -> Option<Line> {
    let draft = marks.comments.drafts().iter().find(|it| it.id == id)?;
    let line = draft.line().clone();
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
        return None;
    }
    Some(line)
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
    let (repo, line) = (&comment.repo, comment.line().number);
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

/// El lugar completo de un comentario, como «api/src/pedidos/pedidos.service.ts:26».
fn whole_place(comment: &Comment) -> String {
    let path = shown_path(&comment.path);
    format!("{}/{path}:{}", comment.repo, comment.line().number)
}

/// El lugar en la ventana chica: el final del nombre del archivo y la línea.
fn short_place(ui: &Ui, comment: &Comment, width: f32) -> String {
    let name = comment
        .path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let mut name: &str = &name;
    let line = comment.line().number;
    let mut place = format!("{name}:{line}");
    let font = FontId::monospace(13.0);
    let fits = |place: &str| {
        let text = style::line(ui, place, font.clone(), colors().text, f32::INFINITY);
        text.size().x <= width
    };
    let mut chars = name.chars();
    while !fits(&place) && chars.next().is_some() {
        name = chars.as_str();
        place = format!("…{name}:{line}");
    }
    place
}

/// Lo que se pide desde una fila del pie.
enum Asked {
    Show,
    Edit,
    Remove,
}

/// Los comentarios agregados, `rows` a la vista. Al pulsar uno se muestran su archivo y su línea.
fn comment_list(ui: &mut Ui, view: &mut ChangesView, rows: usize, is_narrow: bool) {
    let size = vec2(ui.available_width(), rows as f32 * SAID_HEIGHT + 2.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    boxed(ui, rect);
    let inside = rect.shrink(1.0);
    let sorted = view.marks.comments.sorted();
    let focus = view.marks.focus_said.take();
    let mut asked = None;
    let builder = UiBuilder::new().id_salt("comentarios").max_rect(inside);
    ui.scope_builder(builder, |ui| {
        ui.set_clip_rect(inside);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        egui::ScrollArea::vertical()
            .id_salt("pie")
            // Con un solo comentario mide menos que el mínimo de egui y empujaría el botón afuera.
            .min_scrolled_height(0.0)
            .auto_shrink([false, false])
            .show_viewport(ui, |ui, viewport| {
                let origin = ui.min_rect().min;
                let width = ui.available_width();
                ui.set_height(sorted.len() as f32 * SAID_HEIGHT);
                for (at, comment) in sorted.iter().enumerate() {
                    let top = at as f32 * SAID_HEIGHT;
                    let has_focus = focus == Some(comment.id);
                    // Con una más a cada lado, Tab llega a las que no se ven.
                    if !has_focus
                        && (top + 2.0 * SAID_HEIGHT < viewport.min.y
                            || top - SAID_HEIGHT > viewport.max.y)
                    {
                        continue;
                    }
                    let corner = origin + vec2(0.0, top);
                    let rect = Rect::from_min_size(corner, vec2(width, SAID_HEIGHT));
                    if let Some(it) = said_row(ui, rect, comment, is_narrow, has_focus) {
                        asked = Some((it, at, (*comment).clone()));
                    }
                }
            });
    });
    let Some((asked, at, comment)) = asked else {
        return;
    };
    ui.ctx().request_repaint();
    let marks = &mut view.marks;
    if let Asked::Remove = asked {
        marks.comments.remove(comment.id);
        // El teclado pasa al que queda en su lugar o, sin ninguno, al código.
        let left = marks.comments.sorted();
        marks.focus_said = left.get(at).or(left.last()).map(|it| it.id);
        marks.focus_code = marks.focus_said.is_none();
        return;
    }
    if let Asked::Edit = asked {
        marks.focus_box = marks.comments.revise(comment.id);
    }
    let line = comment.line().clone();
    let file = (comment.repo, comment.path);
    marks.selected = Some(file.clone());
    marks.asked = Some(file.clone());
    marks.reveal = Some((file, line));
}

fn said_row(
    ui: &mut Ui,
    rect: Rect,
    comment: &Comment,
    is_narrow: bool,
    has_focus: bool,
) -> Option<Asked> {
    let response = ui.interact(rect, Id::unique(("pie", comment.id)), Sense::click());
    if has_focus {
        response.request_focus();
    }
    let widest = PLACE_WIDTH.min(rect.width() * 0.45);
    let place = if is_narrow {
        short_place(ui, comment, rect.width() * 0.3)
    } else {
        place(ui, comment, widest)
    };
    let changed = comment.is_changed.then(|| t!("review.changed"));
    response.widget_info(|| {
        let mut label = format!("{place}. {}", comment.text);
        if let Some(changed) = &changed {
            label = format!("{label}. {changed}");
        }
        WidgetInfo::labeled(Role::Button, true, label)
    });
    let hovered = ui.rect_contains_pointer(rect);
    if hovered {
        ui.painter().rect_filled(rect, 0.0, colors().button);
    }
    let line = Stroke::new(1.0, colors().line);
    ui.painter()
        .hline(rect.x_range(), rect.bottom() - 0.5, line);
    style::focus_ring(ui, rect, &response);

    let mut asked = response.clicked().then_some(Asked::Show);
    // En el orden en que los recorre Tab, con su distancia al borde derecho.
    let mut right = rect.right() - 6.0 - 2.0 * ACTION - 2.0;
    for (from, icon, key, name, it) in [
        (
            0.0,
            Icon::Edit,
            "review.edit",
            "review.edit_at",
            Asked::Edit,
        ),
        (
            ACTION + 2.0,
            Icon::Trash,
            "review.remove",
            "review.remove_at",
            Asked::Remove,
        ),
    ] {
        let at = pos2(right + from, rect.center().y - ACTION / 2.0);
        let place_of = Rect::from_min_size(at, Vec2::splat(ACTION));
        let builder = UiBuilder::new()
            .id_salt((key, comment.id))
            .max_rect(place_of);
        ui.scope_builder(builder, |ui| {
            let button = icon.sized_button(ui, &t!(key), ACTION);
            button.widget_info(|| {
                let label = t!(name, place = place);
                WidgetInfo::labeled(Role::Button, true, label)
            });
            if button.clicked() {
                asked = Some(it);
            }
        });
    }
    if let Some(changed) = &changed {
        let font = FontId::proportional(14.0);
        // Sobre el fondo de la fila marcada, el color de aviso no se lee bien en todos los temas.
        let color = colors().warning_on(colors().warn, hovered);
        let text = style::line(ui, changed, font, color, rect.width() * 0.3);
        right -= 6.0 + text.size().x;
        let at = pos2(right, rect.center().y - text.size().y / 2.0);
        ui.painter().galley(at, text, color);
        right -= 22.0;
        let mark = pos2(right + 8.0, rect.center().y);
        let mark = Rect::from_center_size(mark, Vec2::splat(16.0));
        style::warning(ui.painter(), mark);
    }

    let left = rect.left() + 14.0;
    let first = comment.text.lines().next().unwrap_or_default();
    let mono = FontId::monospace(13.0);
    let limit = if is_narrow {
        rect.width() * 0.4
    } else {
        widest
    };
    let place = style::line(ui, &place, mono, colors().text, limit);
    // Con lugar, los comentarios quedan en columna.
    let column = if is_narrow { place.size().x } else { widest };
    let y = |height: f32| rect.center().y - height / 2.0;
    ui.painter()
        .galley(pos2(left, y(place.size().y)), place, colors().text);
    let from = left + column + 12.0;
    let font = FontId::proportional(14.0);
    let width = right - 12.0 - from;
    let text = style::line(ui, first, font, colors().strong, width);
    ui.painter()
        .galley(pos2(from, y(text.size().y)), text, colors().strong);
    let full = whole_place(comment);
    response.on_hover_text(format!("{full}\n{}", comment.text));
    asked
}
