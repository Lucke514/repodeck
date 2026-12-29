//! Los archivos sin commit a la izquierda y el código del elegido al lado.

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Color32, CornerRadius, EventFilter, FontId, Id, Key, Painter, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use rust_i18n::t;

use super::{RepoView, shown_path, text};
use crate::core::git::Failure;
use crate::core::i18n;
use crate::core::review::{Content, Kind, Operation, Review, Row};
use crate::features::action::{Action, ViewAction};
use crate::ui::style;
use crate::ui::theme::colors;

/// Lo menos que ocupan los cambios, aunque haya que desplazar la página.
const MIN_HEIGHT: f32 = 320.0;
const LIST_WIDTH: f32 = 236.0;
const FILE_HEIGHT: f32 = 54.0;
pub(crate) const LINE_HEIGHT: f32 = 20.0;
const NUMBER_WIDTH: f32 = 44.0;
const SIGN_WIDTH: f32 = 18.0;

pub fn show(ui: &mut Ui, view: &mut RepoView, height: f32, actions: &mut Vec<Action>) {
    let height = height.max(MIN_HEIGHT);
    let review = match &view.review {
        None => return,
        Some(Err(err)) => {
            let why = match err {
                Failure::Silent => t!("repo.silent").into_owned(),
                Failure::Git(err) => err.clone(),
            };
            ui.colored_label(colors().error, why);
            return;
        }
        Some(Ok(review)) => review,
    };
    let conflicts = !review.unmerged.is_empty();
    let mut selected = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let top = ui.cursor().top();
        summary(ui, review);
        let left = height - (ui.cursor().top() - top);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), left), Sense::hover());
        ui.painter().rect(
            rect,
            10.0,
            colors().card,
            Stroke::new(1.0, colors().line),
            StrokeKind::Inside,
        );
        if review.files.is_empty() && !conflicts {
            clean(ui, rect);
            return;
        }
        let inside = rect.shrink(1.0);
        let list_width = LIST_WIDTH.min(inside.width() * 0.45);
        let (list, code) = inside.split_left_right_at_x(inside.left() + list_width);
        let list_ui = UiBuilder::new().id_salt("archivos").max_rect(list);
        ui.scope_builder(list_ui, |ui| {
            ui.set_clip_rect(list);
            files(ui, review, &mut selected);
        });
        let line = Stroke::new(1.0, colors().line);
        ui.painter().vline(list.right(), rect.y_range(), line);
        let code = code.with_min_x(code.left() + 1.0);
        let code_ui = UiBuilder::new().id_salt("codigo").max_rect(code);
        ui.scope_builder(code_ui, |ui| {
            ui.set_clip_rect(code);
            shown(ui, view, review, actions);
        });
    });
    if let Some(path) = selected {
        view.select(ui.ctx(), path);
    }
}

fn summary(ui: &mut Ui, review: &Review) {
    let conflicts = !review.unmerged.is_empty();
    style::trailing(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if conflicts {
            ui.label(i18n::count("repo.files", review.unmerged.len()));
        } else if !review.files.is_empty() {
            let count = review.files.len();
            let (added, removed) = (review.added(), review.removed());
            if added + removed == 0 {
                ui.label(i18n::count("repo.files", count));
            } else {
                // De derecha a izquierda.
                ui.label(i18n::count("repo.in_files", count));
                totals(ui, added, removed);
            }
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let title = if conflicts {
                t!("repo.to_resolve")
            } else {
                t!("repo.uncommitted")
            };
            style::heading(ui, title);
        });
    });
}

/// Las líneas agregadas y quitadas, en una fila que se llena desde la derecha.
pub(crate) fn totals(ui: &mut Ui, added: u64, removed: u64) {
    let mono = |text: String, color| RichText::new(text).monospace().size(13.0).color(color);
    let mut both = [
        mono(format!("+{}", text::number(added)), colors().ok),
        mono(format!("−{}", text::number(removed)), colors().error),
    ];
    // Se leen en el mismo orden en las filas que parten por la derecha.
    if ui.layout().prefer_right_to_left() {
        both.reverse();
    }
    for text in both {
        ui.label(text);
    }
}

/// Sin nada sin commit.
pub(crate) fn clean(ui: &mut Ui, rect: Rect) {
    let middle = Rect::from_center_size(rect.center(), vec2(rect.width() - 40.0, 48.0));
    ui.scope_builder(UiBuilder::new().max_rect(middle), |ui| {
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let title = RichText::new(t!("repo.all_committed")).size(16.0);
            ui.label(title.color(colors().strong));
            ui.label(t!("repo.all_committed_detail"));
        });
    });
}

struct Entry<'a> {
    path: &'a PathBuf,
    note: String,
}

fn files(ui: &mut Ui, review: &Review, selected: &mut Option<PathBuf>) {
    let entries: Vec<Entry<'_>> = if review.unmerged.is_empty() {
        let files = review.files.iter().map(|file| Entry {
            path: &file.path,
            note: match file.kind {
                Kind::Image => t!("repo.image").into_owned(),
                Kind::Binary => t!("repo.binary").into_owned(),
                Kind::Text => counts(file.added, file.removed),
            },
        });
        files.collect()
    } else {
        let files = review.unmerged.iter().map(|file| Entry {
            path: &file.path,
            note: if file.resolved {
                t!("repo.file_resolved").into_owned()
            } else if file.mine + file.theirs == 0 {
                String::new()
            } else {
                counts(file.mine, file.theirs)
            },
        });
        files.collect()
    };
    let shown = review.shown.as_ref().map(|(path, _)| path);
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical()
        .id_salt("lista")
        .auto_shrink([false, false])
        .show_rows(ui, FILE_HEIGHT, entries.len(), |ui, range| {
            for entry in &entries[range] {
                let size = vec2(ui.available_width(), FILE_HEIGHT);
                let (_, rect) = ui.allocate_space(size);
                let look = FileRow {
                    path: entry.path,
                    note: &entry.note,
                    on: shown == Some(entry.path),
                    comments: 0,
                };
                if look
                    .show(ui, rect, Id::unique(("archivo", entry.path)))
                    .clicked()
                {
                    *selected = Some(entry.path.clone());
                }
            }
        });
}

pub(crate) fn counts(added: u64, removed: u64) -> String {
    format!("+{} −{}", text::number(added), text::number(removed))
}

/// La fila de un archivo en una lista.
pub(crate) struct FileRow<'a> {
    pub path: &'a Path,
    pub note: &'a str,
    pub on: bool,
    /// Cuántos comentarios tiene.
    pub comments: usize,
}

impl FileRow<'_> {
    pub(crate) fn show(&self, ui: &mut Ui, rect: Rect, id: Id) -> Response {
        let response = ui.interact(rect, id, Sense::click());
        let path = shown_path(self.path);
        let mut label = format!("{path}. {}", self.note);
        if self.comments > 0 {
            let comments = i18n::count("review.file_comments", self.comments);
            label = format!("{label}. {comments}");
        }
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, self.on, &*label));
        // La primera fila sigue la esquina redondeada de la caja.
        let corners = CornerRadius {
            nw: if rect.top() <= ui.clip_rect().top() + 1.0 {
                9
            } else {
                0
            },
            ..CornerRadius::ZERO
        };
        if self.on {
            ui.painter().rect_filled(rect, corners, colors().selected);
        } else if response.hovered() {
            ui.painter().rect_filled(rect, corners, colors().button);
        }
        let line = Stroke::new(1.0, colors().line);
        ui.painter()
            .hline(rect.x_range(), rect.bottom() - 0.5, line);
        style::focus_ring(ui, rect, &response);

        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        let folder = self.path.parent().map(shown_path).unwrap_or_default();
        let body = FontId::proportional(14.0);
        let mono = FontId::monospace(13.0);
        let (left, right) = (rect.left() + 12.0, rect.right() - 12.0);
        // Lo escrito queda al medio de la fila, sea cual sea su alto.
        let top = rect.top() + (rect.height() - FILE_HEIGHT) / 2.0;
        let mut name_width = right - left;
        if self.comments > 0 {
            name_width -= 26.0;
            style::counter(ui.painter(), pos2(right - 9.0, top + 17.0), self.comments);
        }
        let name = style::line(ui, &name, body.clone(), colors().strong, name_width);
        ui.painter()
            .galley(pos2(left, top + 9.0), name, colors().strong);
        let note = style::line(ui, self.note, mono, colors().text, right - left);
        let note_left = right - note.size().x;
        ui.painter()
            .galley(pos2(note_left, top + 30.0), note, colors().text);
        let room = note_left - 8.0 - left;
        if room > 12.0 {
            let folder = style::line(ui, &folder, body, colors().text, room);
            ui.painter()
                .galley(pos2(left, top + 29.0), folder, colors().text);
        }
        response.on_hover_text(path)
    }
}

fn shown(ui: &mut Ui, view: &RepoView, review: &Review, actions: &mut Vec<Action>) {
    let Some((path, content)) = &review.shown else {
        return;
    };
    let body = code_bar(ui, ui.max_rect(), &shown_path(path));
    match content {
        Content::Rows(rows) => {
            let inside = UiBuilder::new().max_rect(body);
            ui.scope_builder(inside, |ui| code(ui, rows, review, view));
        }
        other => no_code(ui, body, other, &view.path.join(path), actions),
    }
}

/// La barra con el nombre del archivo que se ve. Responde lo que queda para su contenido.
pub(crate) fn code_bar(ui: &mut Ui, rect: Rect, name: &str) -> Rect {
    let (bar, body) = rect.split_top_bottom_at_y(rect.top() + 36.0);
    let text = style::line(
        ui,
        name,
        FontId::monospace(13.0),
        colors().strong,
        bar.width() - 28.0,
    );
    let at = pos2(bar.left() + 14.0, bar.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, colors().strong);
    let line = Stroke::new(1.0, colors().line);
    ui.painter().hline(bar.x_range(), bar.bottom(), line);
    body.with_min_y(body.top() + 1.0)
}

/// Por qué no se ve el código de `file`, y cómo abrirlo.
pub(crate) fn no_code(
    ui: &mut Ui,
    body: Rect,
    content: &Content,
    file: &Path,
    actions: &mut Vec<Action>,
) {
    let (title, detail) = match content {
        Content::Rows(_) => return,
        Content::Binary {
            image,
            before,
            after,
        } => binary(*image, *before, *after),
        Content::TooLong { lines } => (
            t!("repo.too_long"),
            t!("repo.too_long_lines", count = text::number(*lines)),
        ),
        Content::TooBig { bytes } => (
            t!("repo.too_long"),
            t!("repo.weighs", size = text::size(*bytes)),
        ),
        Content::Nothing => (t!("repo.no_lines"), t!("repo.no_lines_detail")),
    };
    let middle = Rect::from_center_size(body.center(), vec2(body.width() - 48.0, 90.0));
    ui.scope_builder(UiBuilder::new().max_rect(middle), |ui| {
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(RichText::new(title).size(16.0).color(colors().strong));
            ui.label(detail);
            if file.exists() {
                ui.spacing_mut().interact_size.y = 34.0;
                if style::secondary(ui, t!("repo.open_in_editor")).clicked() {
                    actions.push(Action::View(ViewAction::EditFile(file.to_owned())));
                }
            }
        });
    });
}

type Words = std::borrow::Cow<'static, str>;

fn binary(image: bool, before: Option<u64>, after: Option<u64>) -> (Words, Words) {
    let size = text::size;
    let detail = match (before, after) {
        (Some(before), Some(after)) => {
            t!("repo.from_to", before = size(before), after = size(after))
        }
        (None, Some(after)) => t!("repo.weighs", size = size(after)),
        (Some(before), None) => t!("repo.weighed", size = size(before)),
        (None, None) => Words::default(),
    };
    let title = match (image, before.is_some(), after.is_some()) {
        (true, _, false) => t!("repo.image_removed"),
        (true, false, true) => t!("repo.image_new"),
        (true, true, true) => t!("repo.image_changed"),
        (false, _, false) => t!("repo.binary_removed"),
        (false, false, true) => t!("repo.binary_new"),
        (false, true, true) => t!("repo.binary_changed"),
    };
    (title, detail)
}

/// Cómo se ve una línea: el número, el signo, el texto, el fondo y el color.
pub(crate) struct Look<'a> {
    number: Option<usize>,
    pub(crate) sign: &'static str,
    pub(crate) text: std::borrow::Cow<'a, str>,
    background: Color32,
    color: Color32,
}

pub(crate) fn look<'a>(row: &'a Row, mine: &str, theirs: &str) -> Look<'a> {
    let colors = colors();
    let plain = |number, text: &'a str| Look {
        number,
        sign: "",
        text: text.into(),
        background: Color32::TRANSPARENT,
        color: colors.text,
    };
    let tinted = |number, sign, text: &'a str, color: Color32, amount| Look {
        number: Some(number),
        sign,
        text: text.replace('\t', "    ").into(),
        background: colors.card.lerp_to_gamma(color, amount),
        color,
    };
    let mark = |text: std::borrow::Cow<'static, str>, color| Look {
        number: None,
        sign: "",
        text,
        background: colors.card,
        color,
    };
    match row {
        Row::From(line) => mark(t!("repo.from_line", line = line), colors.text),
        Row::Same(number, text) => Look {
            text: text.replace('\t', "    ").into(),
            ..plain(Some(*number), "")
        },
        Row::Added(number, text) => tinted(*number, "+", text, colors.ok, 0.18),
        Row::Removed(number, text) => tinted(*number, "−", text, colors.error, 0.18),
        Row::Mine => mark(mine.to_owned().into(), colors.warn),
        Row::Theirs => mark(theirs.to_owned().into(), colors.warn),
        Row::End => mark(t!("repo.conflict_end"), colors.warn),
    }
}

/// Cómo se presentan las dos versiones de un choque.
fn sides(review: &Review, view: &RepoView) -> (String, String) {
    let branch = review
        .branch
        .clone()
        .unwrap_or_else(|| review.commit.clone());
    match &review.operation {
        Some(Operation::Merge { from }) => {
            let from = view.pending.as_ref().map_or(from, |pending| &pending.from);
            (
                t!("repo.mine", branch = branch).into_owned(),
                t!("repo.theirs", branch = from).into_owned(),
            )
        }
        Some(Operation::Rebase { branch }) => (
            t!("repo.mine", branch = branch).into_owned(),
            t!("repo.arrived").into_owned(),
        ),
        None => (
            t!("repo.mine_uncommitted").into_owned(),
            t!("repo.arrived").into_owned(),
        ),
    }
}

/// Lo que ocupa de ancho la línea más larga.
pub(crate) fn rows_width(ui: &Ui, rows: &[Row]) -> f32 {
    let font = FontId::monospace(13.0);
    let char_width = ui.fonts_mut(|fonts| fonts.glyph_width(&font, 'm'));
    let longest = rows
        .iter()
        .map(|row| match row {
            Row::Same(_, text) | Row::Added(_, text) | Row::Removed(_, text) => {
                text.chars().count()
            }
            _ => 0,
        })
        .max()
        .unwrap_or(0);
    NUMBER_WIDTH + SIGN_WIDTH + longest as f32 * char_width + 16.0
}

/// El código en `area`, que toma el foco para que las flechas lo desplacen. Responde cuánto mover
/// en este cuadro con `scroll_with_delta`.
pub(crate) fn arrow_scroll(ui: &mut Ui, id: Id, area: Rect) -> (Response, Vec2) {
    let region = ui.interact(area, id, Sense::focusable_noninteractive());
    region.widget_info(|| WidgetInfo::labeled(Role::ScrollView, true, t!("repo.code")));
    let mut scroll = Vec2::ZERO;
    if region.has_focus() {
        lock_arrows(ui, id);
        ui.input(|input| {
            for (key, step) in [
                (Key::ArrowUp, vec2(0.0, 3.0)),
                (Key::ArrowDown, vec2(0.0, -3.0)),
                (Key::ArrowLeft, vec2(3.0, 0.0)),
                (Key::ArrowRight, vec2(-3.0, 0.0)),
            ] {
                if input.key_pressed(key) {
                    scroll += step * LINE_HEIGHT;
                }
            }
        });
    }
    (region, scroll)
}

/// Las flechas no mueven el foco mientras lo tenga `id`.
pub(crate) fn lock_arrows(ui: &Ui, id: Id) {
    ui.memory_mut(|memory| {
        let arrows = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..EventFilter::default()
        };
        memory.set_focus_lock_filter(id, arrows);
    });
}

/// Una línea del código, en `rect`.
pub(crate) fn paint_line(painter: &Painter, rect: Rect, look: &Look<'_>) {
    let font = FontId::monospace(13.0);
    painter.rect_filled(rect, 0.0, look.background);
    let put = |x: f32, align, text: &str, color| {
        let at = pos2(rect.left() + x, rect.center().y);
        painter.text(at, align, text, font.clone(), color);
    };
    if let Some(number) = look.number {
        let text = number.to_string();
        let right = egui::Align2::RIGHT_CENTER;
        put(NUMBER_WIDTH - 10.0, right, &text, colors().text);
    }
    let left = egui::Align2::LEFT_CENTER;
    put(NUMBER_WIDTH, left, look.sign, look.color);
    put(NUMBER_WIDTH + SIGN_WIDTH, left, &look.text, look.color);
}

fn code(ui: &mut Ui, rows: &[Row], review: &Review, view: &RepoView) {
    let (mine, theirs) = sides(review, view);
    let width = rows_width(ui, rows);

    // Con el foco, las flechas desplazan el código.
    let id = Id::unique("codigo-que-cambio");
    let area = ui.max_rect();
    let (region, scroll) = arrow_scroll(ui, id, area);
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::both()
        .id_salt("lineas")
        .auto_shrink([false, false])
        .content_margin(style::CHANNELS)
        .show_rows(ui, LINE_HEIGHT, rows.len(), |ui, range| {
            if scroll != Vec2::ZERO {
                ui.scroll_with_delta(scroll);
            }
            let width = width.max(ui.available_width());
            for row in &rows[range] {
                let look = look(row, &mine, &theirs);
                let (rect, response) =
                    ui.allocate_exact_size(vec2(width, LINE_HEIGHT), Sense::hover());
                response.widget_info(|| {
                    let label = format!("{} {}", look.sign, look.text);
                    WidgetInfo::labeled(Role::Label, true, label.trim())
                });
                paint_line(ui.painter(), rect, &look);
            }
        });
    style::focus_ring(ui, area, &region);
}
