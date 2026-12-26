//! La tarjeta de un workspace, como en las láminas «Inicio» y «TarjetasEstados».

use std::path::Path;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align, Button, Color32, FontId, Id, Label, Layout, Popup, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, TextStyle, TextWrapMode, Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role,
    pos2, vec2,
};
use rust_i18n::t;

use super::Request;
use crate::core::git::{Changes, Failure, Status};
use crate::core::i18n;
use crate::core::place;
use crate::core::workspace;
use crate::core::workspace::Problem;
use crate::services::workspace_reader::{Read, State};
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

pub const HEIGHT: f32 = 234.0;
const PADDING: f32 = 16.0;
const BUTTON: f32 = 34.0;
const ROW: f32 = 24.0;
/// Repos que muestra una tarjeta.
const ROWS: usize = 3;

pub struct Card<'a> {
    pub root: &'a Path,
    /// Cuándo se abrió, en palabras.
    pub opened: Option<String>,
    pub state: Option<&'a State>,
    /// El último abierto va destacado.
    pub is_first: bool,
    /// Ya tiene su pestaña.
    pub is_open: bool,
    /// Recibe el teclado, porque se quitó la que estaba en su lugar.
    pub takes_focus: bool,
}

/// El marco de una tarjeta, y dónde va su contenido.
pub fn frame(ui: &mut Ui, rect: Rect, line: Color32) -> Ui {
    let painter = ui.painter();
    painter.rect(
        rect,
        10.0,
        colors().card,
        Stroke::new(1.0, line),
        StrokeKind::Inside,
    );
    let mut inside = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink(PADDING))
            .layout(Layout::top_down(Align::Min)),
    );
    inside.spacing_mut().item_spacing = vec2(8.0, 4.0);
    inside
}

pub fn show(ui: &mut Ui, rect: Rect, card: &Card<'_>, request: &mut Option<Request>) {
    let line = if card.is_first {
        colors().accent
    } else {
        colors().line
    };
    let mut inside = frame(ui, rect, line);
    let ui = &mut inside;
    let problem = card
        .state
        .and_then(|state| state.folder.as_ref())
        .and_then(|folder| folder.as_ref().err());
    let names = card
        .state
        .and_then(|state| state.folder.as_ref())
        .and_then(|folder| folder.as_ref().ok());
    header(ui, card, problem, names.map(Vec::len));
    ui.add_space(6.0);
    let bottom = Rect::from_min_max(
        pos2(rect.left() + PADDING, rect.bottom() - PADDING - BUTTON),
        rect.max - Vec2::splat(PADDING),
    );
    if let Some(problem) = problem {
        explain(ui, problem, card.root);
        problem_buttons(ui, bottom, problem, card, request);
        return;
    }
    match (card.state, names) {
        (Some(state), Some(names)) if names.iter().all(|name| state.repos.contains_key(name)) => {
            repos(ui, names, state);
        }
        _ => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(muted(t!("home.reading")));
            });
        }
    }
    buttons(ui, bottom, card, request);
}

fn header(ui: &mut Ui, card: &Card<'_>, problem: Option<&Problem>, repos: Option<usize>) {
    let name = card.root.file_name().map_or_else(
        || card.root.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // De una carpeta que no está no importa cuándo se abrió.
            if let Some(opened) = &card.opened
                && !matches!(problem, Some(Problem::Gone))
            {
                ui.label(muted(opened.clone()));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let name = RichText::new(name).size(18.0).color(colors().strong);
                ui.add(Label::new(name).wrap_mode(TextWrapMode::Truncate));
            });
        });
    });
    let path = place::shorten(card.root);
    let text = match repos {
        Some(count) if count > 0 => t!(
            "home.path_and_repos",
            path = path,
            repos = i18n::count("home.repos", count)
        )
        .into_owned(),
        _ => path,
    };
    ui.add(Label::new(muted(text)).wrap_mode(TextWrapMode::Truncate));
}

/// Por qué no se puede leer la carpeta.
fn explain(ui: &mut Ui, problem: &Problem, root: &Path) {
    let error = |ui: &mut Ui, text: &str| {
        ui.add(Label::new(RichText::new(text).color(colors().error)).wrap());
    };
    match problem {
        Problem::Gone => {
            error(ui, &t!("home.gone"));
            ui.add(Label::new(muted(t!("home.gone_detail"))).wrap());
        }
        Problem::NoPermission => error(ui, &t!("home.no_permission")),
        Problem::NotAWorkspace => error(ui, &t!("home.no_manifest")),
        Problem::Broken(message) => {
            let what = match workspace::broken_line(root) {
                Some(line) => t!("home.broken_line", line = line),
                None => t!("home.broken"),
            };
            let mut job = LayoutJob::default();
            let mono = TextFormat::simple(FontId::monospace(13.0), colors().strong);
            job.append(workspace::MANIFEST, 0.0, mono);
            let body = TextStyle::Body.resolve(ui.style());
            job.append(&what, 6.0, TextFormat::simple(body, colors().error));
            ui.add(Label::new(job).wrap()).on_hover_text(message);
        }
    }
}

fn problem_buttons(
    ui: &mut Ui,
    place: Rect,
    problem: &Problem,
    card: &Card<'_>,
    request: &mut Option<Request>,
) {
    let root = || card.root.to_owned();
    let (text, action) = match problem {
        Problem::Gone => (t!("home.find"), Request::Find(root())),
        Problem::NoPermission => (t!("home.retry"), Request::Retry(root())),
        Problem::NotAWorkspace => (t!("home.convert"), Request::Convert(root())),
        Problem::Broken(_) => (t!("home.card_open"), Request::Open(root())),
    };
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(place)
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.spacing_mut().button_padding.x = 14.0;
    row.spacing_mut().interact_size.y = BUTTON;
    let main = style::secondary(&mut row, text);
    // Nunca en «Quitar»: con otro Enter se iría también esta.
    if card.takes_focus {
        take_focus(&main);
    }
    if revealed(main).clicked() {
        *request = Some(action);
    }
    if revealed(style::secondary(&mut row, t!("home.remove"))).clicked() {
        *request = Some(Request::Forget(root()));
    }
}

fn buttons(ui: &mut Ui, place: Rect, card: &Card<'_>, request: &mut Option<Request>) {
    let each = (place.width() - BUTTON - 16.0) / 2.0;
    let size = vec2(each, BUTTON);
    let first = Rect::from_min_size(place.min, size);
    let second = first.translate(vec2(each + 8.0, 0.0));
    let third = Rect::from_min_size(
        pos2(place.right() - BUTTON, place.top()),
        Vec2::splat(BUTTON),
    );
    let (fill, color) = if card.is_first {
        (colors().accent, colors().on_accent)
    } else {
        (colors().button, colors().strong)
    };
    let claude = Button::new(RichText::new(t!("home.open_claude")).color(color))
        .fill(fill)
        .stroke(Stroke::NONE);
    let claude = ui.put(first, claude.truncate());
    if revealed(claude).clicked() {
        *request = Some(Request::Claude(card.root.to_owned()));
    }
    let text = if card.is_open {
        t!("home.go")
    } else {
        t!("home.card_open")
    };
    let open = Button::new(style::strong(text))
        .fill(colors().button)
        .stroke(Stroke::NONE);
    let open = ui.put(second, open);
    if card.takes_focus {
        take_focus(&open);
    }
    if revealed(open).clicked() {
        *request = Some(Request::Open(card.root.to_owned()));
    }
    more(ui, third, card.root, request);
}

/// El botón «…» y su menú.
fn more(ui: &mut Ui, place: Rect, root: &Path, request: &mut Option<Request>) {
    let id = Id::unique(("más opciones", root));
    let response = ui.interact(place, id, Sense::click());
    let name = t!("home.more");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name.as_ref()));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(place, 6.0, colors().button);
    }
    style::focus_ring(ui, place, &response);
    Icon::More.paint(ui.painter(), place, colors().muted);
    let was_open = id.with("abierto");
    let before = ui.data(|data| data.get_temp::<bool>(was_open).unwrap_or(false));
    let menu = Popup::menu(&response).show(|ui| {
        let title = t!("home.forget");
        let (rect, item) = ui.allocate_exact_size(vec2(220.0, 44.0), Sense::click());
        item.widget_info(|| WidgetInfo::labeled(Role::Button, true, title.as_ref()));
        if !before {
            item.request_focus();
        }
        if item.hovered() || item.has_focus() {
            ui.painter().rect_filled(rect, 6.0, colors().selected);
        }
        let body = TextStyle::Body.resolve(ui.style());
        for (at, text, color) in [
            (5.0, title.into_owned(), colors().strong),
            (23.0, t!("home.forget_detail").into_owned(), colors().muted),
        ] {
            let text = style::line(ui, &text, body.clone(), color, rect.width() - 20.0);
            ui.painter().galley(rect.min + vec2(10.0, at), text, color);
        }
        if item.clicked() {
            *request = Some(Request::Forget(root.to_owned()));
            ui.close();
        }
    });
    // Si se quitó la tarjeta, no queda un botón al que volver.
    let chosen = matches!(request, Some(Request::Forget(path)) if path == root);
    let open = menu.is_some() && !chosen;
    // Al cerrarlo sin elegir, el teclado vuelve al botón.
    if before && !open {
        response.request_focus();
    }
    ui.data_mut(|data| data.insert_temp(was_open, open));
}

/// Le da el teclado y lo trae a la vista.
fn take_focus(response: &Response) {
    response.request_focus();
    response.scroll_to_me(None);
}

/// Trae a la vista lo que recibe el teclado.
pub fn revealed(response: Response) -> Response {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

/// Un repo en la tarjeta: lo que se dice de él, por orden de prioridad.
#[derive(Debug, PartialEq, Eq)]
enum Say<'a> {
    Failed(&'a Failure),
    NotCloned,
    Changed(Changes),
    Pull(u32),
    Push(u32),
    Clean,
}

fn say(read: &Read) -> Say<'_> {
    match read {
        Err(failure) => Say::Failed(failure),
        Ok(None) => Say::NotCloned,
        Ok(Some((_, changes))) if changes.files > 0 => Say::Changed(*changes),
        Ok(Some((status, _))) if status.behind > 0 => Say::Pull(status.behind),
        Ok(Some((status, _))) if status.ahead > 0 => Say::Push(status.ahead),
        Ok(Some(_)) => Say::Clean,
    }
}

fn rank(say: &Say<'_>) -> u8 {
    match say {
        Say::Failed(_) => 0,
        Say::NotCloned => 1,
        Say::Changed(_) => 2,
        Say::Pull(_) => 3,
        Say::Push(_) => 4,
        Say::Clean => 5,
    }
}

/// Los que muestra la tarjeta: los que tienen algo que contar, antes que los limpios.
fn shown<'a>(names: &'a [String], state: &'a State) -> Vec<(&'a str, &'a Read)> {
    let mut rows: Vec<_> = names
        .iter()
        .filter_map(|name| Some((name.as_str(), state.repos.get(name)?)))
        .collect();
    rows.sort_by_key(|(_, read)| rank(&say(read)));
    rows.truncate(ROWS);
    rows
}

/// El total de líneas y archivos, y cuántos repos quedaron fuera.
fn total(state: &State) -> (Changes, usize) {
    let mut total = Changes::default();
    let mut missing = 0;
    for read in state.repos.values() {
        match read {
            Ok(Some((_, changes))) => {
                total.added += changes.added;
                total.removed += changes.removed;
                total.files += changes.files;
            }
            Ok(None) => {}
            Err(_) => missing += 1,
        }
    }
    (total, missing)
}

fn repos(ui: &mut Ui, names: &[String], state: &State) {
    if names.is_empty() {
        ui.label(muted(t!("home.no_repos")));
        return;
    }
    let (total, missing) = total(state);
    let body = TextStyle::Body.resolve(ui.style());
    let plain = TextFormat::simple(body, colors().muted);
    let mut job = LayoutJob::default();
    if total.files == 0 {
        job.append(&t!("home.no_changes"), 0.0, plain.clone());
    } else if total.added + total.removed == 0 {
        let text = i18n::count("home.files_changed", total.files);
        job.append(&text, 0.0, plain.clone());
    } else {
        lines(&mut job, total);
        let mut text = format!(" {}", i18n::count("home.lines_in", total.files));
        if missing > 0 {
            text = format!("{text}, {}", i18n::count("home.missing_repos", missing));
        }
        job.append(&text, 0.0, plain);
    }
    ui.add(Label::new(job).wrap_mode(TextWrapMode::Truncate));
    ui.add_space(6.0);
    ui.spacing_mut().item_spacing.y = 0.0;
    for (name, read) in shown(names, state) {
        row(ui, name, read);
    }
}

/// «+128 −34», en letra de ancho fijo.
fn lines(job: &mut LayoutJob, changes: Changes) {
    let mono = |color| TextFormat::simple(FontId::monospace(13.0), color);
    job.append(&format!("+{}", changes.added), 0.0, mono(colors().ok));
    job.append(" ", 0.0, mono(colors().ok));
    job.append(&format!("−{}", changes.removed), 0.0, mono(colors().error));
}

fn row(ui: &mut Ui, name: &str, read: &Read) {
    let say = say(read);
    let failed = matches!(say, Say::Failed(_));
    // El motivo de una falla también se lee con el teclado.
    let sense = if failed {
        Sense::focusable_noninteractive()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), sense);
    let body = TextStyle::Body.resolve(ui.style());
    let mut status = LayoutJob::default();
    let mut word = |text: &str, color| {
        status.append(text, 0.0, TextFormat::simple(body.clone(), color));
    };
    match &say {
        Say::Failed(Failure::Silent) => word(&t!("home.silent"), colors().error),
        Say::Failed(Failure::Git(_)) => word(&t!("home.git_error"), colors().error),
        Say::NotCloned => word(&t!("home.not_cloned"), colors().muted),
        Say::Changed(changes) if changes.added + changes.removed == 0 => {
            word(&i18n::count("home.files", changes.files), colors().warn);
        }
        Say::Changed(changes) => lines(&mut status, *changes),
        Say::Pull(count) => word(&t!("home.to_pull", count = count), colors().ok),
        Say::Push(count) => word(&t!("home.to_push", count = count), colors().ok),
        Say::Clean => word(&t!("home.clean"), colors().ok),
    }
    let branch = match read {
        Ok(Some((Status { branch, .. }, _))) => {
            let detached = || t!("repo.detached").into_owned();
            branch.clone().unwrap_or_else(detached)
        }
        _ => String::new(),
    };
    let label = [name, &branch, &status.text]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &label));

    let painter = ui.painter();
    let middle = rect.center().y;
    let icon = Rect::from_center_size(pos2(rect.left() + 8.0, middle), Vec2::splat(16.0));
    match say {
        Say::Failed(_) => Icon::Error.paint(painter, icon, colors().error),
        Say::NotCloned => Icon::NotCloned.paint(painter, icon, colors().muted),
        Say::Changed(_) => {
            painter.circle_filled(icon.center(), 4.5, colors().warn);
        }
        _ => Icon::Ready.paint(painter, icon, colors().ok),
    }
    let status = painter.layout_job(status);
    let status_left = rect.right() - status.size().x;
    let top = |height: f32| middle - height / 2.0;
    let left = icon.right() + 8.0;
    let room = status_left - 8.0 - left;
    let name = style::line(ui, name, body.clone(), colors().strong, room);
    let branch_left = left + name.size().x + 8.0;
    painter.galley(pos2(left, top(name.size().y)), name, colors().strong);
    let room = status_left - 8.0 - branch_left;
    if !branch.is_empty() && room > 16.0 {
        let branch = style::line(ui, &branch, body, colors().muted, room);
        painter.galley(
            pos2(branch_left, top(branch.size().y)),
            branch,
            colors().muted,
        );
    }
    painter.galley(
        pos2(status_left, top(status.size().y)),
        status,
        colors().strong,
    );
    if let Say::Failed(failure) = say {
        style::focus_ring(ui, rect, &response);
        let reason = match failure {
            Failure::Silent => t!("home.silent").into_owned(),
            Failure::Git(reason) => reason.clone(),
        };
        if response.has_focus() {
            response.show_tooltip_text(reason);
        } else {
            response.on_hover_text(reason);
        }
    }
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).color(colors().muted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(files: usize, ahead: u32, behind: u32) -> Read {
        let status = Status {
            ahead,
            behind,
            ..Status::default()
        };
        let changes = Changes {
            added: files as u64 * 10,
            removed: files as u64,
            files,
        };
        Ok(Some((status, changes)))
    }

    #[test]
    fn the_ones_with_something_to_say_go_first_and_the_total_counts_them_all() {
        let repos = [
            ("limpio", read(0, 0, 0)),
            ("subir", read(0, 2, 0)),
            ("traer", read(0, 0, 4)),
            ("cambios", read(2, 1, 1)),
            ("otros", read(1, 0, 0)),
            ("roto", Err(Failure::Silent)),
        ];
        let names: Vec<String> = repos.iter().map(|(name, _)| (*name).to_owned()).collect();
        let state = State {
            folder: Some(Ok(names.clone())),
            repos: repos
                .into_iter()
                .map(|(name, read)| (name.to_owned(), read))
                .collect(),
        };
        let first: Vec<_> = shown(&names, &state).iter().map(|row| row.0).collect();
        assert_eq!(first, ["roto", "cambios", "otros"]);
        let (total, missing) = total(&state);
        assert_eq!((total.added, total.removed, total.files), (30, 3, 3));
        assert_eq!(missing, 1);
    }
}
