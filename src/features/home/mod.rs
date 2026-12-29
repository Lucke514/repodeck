//! El inicio en tarjetas: los workspaces de la persona y por dónde seguir. Devuelve lo que pidió;
//! quien lo usa lo hace.

mod card;

use std::path::{Path, PathBuf};

use eframe::egui::{
    Align, Frame, Id, Label, Layout, Margin, Rect, RichText, ScrollArea, Sense, Shape, Stroke,
    TextureHandle, Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use rust_i18n::t;

use self::card::{Card, muted, revealed};
use crate::core::dates;
use crate::core::place;
use crate::core::recents::Recents;
use crate::services::workspace_reader as reader;
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

const MAX_WIDTH: f32 = 1160.0;
const MARGIN: f32 = 60.0;
/// Lo mismo, en una ventana angosta.
const NARROW_MARGIN: f32 = 24.0;
const GAP: f32 = 20.0;
/// El ancho mínimo de una tarjeta.
const NARROWEST: f32 = 300.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Open(PathBuf),
    /// Abrirlo y empezar un agente.
    Agent(PathBuf),
    Forget(PathBuf),
    /// Decir dónde quedó una carpeta que no está.
    Find(PathBuf),
    /// Crear en esta carpeta lo que le falta para ser un workspace.
    Convert(PathBuf),
    Retry(PathBuf),
    PickRepos,
    /// Crear un workspace en una carpeta.
    UseFolder,
    /// Abrir un workspace que ya existe.
    OpenFolder,
    /// Con el botón que los pidió, para devolverle el teclado.
    Settings(Id),
    /// Lo que ofrece el aviso: elegir otra carpeta, o crear la que falta.
    ChooseOther,
    CreateInside,
}

/// Algo de la carpeta elegida que la persona tiene que resolver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Banner {
    /// Todavía no es un workspace. Con `moved_from`, se eligió al buscar uno que se movió.
    NotWorkspace {
        path: PathBuf,
        moved_from: Option<PathBuf>,
    },
    /// Es la carpeta que junta a todos: falta una para este.
    Container { name: String },
}

/// Lo que el inicio muestra.
pub struct Contents<'a> {
    pub recents: &'a Recents,
    pub name: &'a str,
    pub photo: Option<&'a TextureHandle>,
    /// Los workspaces con pestaña.
    pub open: &'a [&'a Path],
    pub banner: Option<&'a mut Banner>,
    /// Donde la persona junta sus workspaces.
    pub folder: &'a Path,
    pub error: Option<&'a str>,
}

#[derive(Default)]
pub struct Home {
    reader: reader::Reader,
    /// La casilla que recibe el teclado porque se quitó la que estaba ahí.
    focus: Option<usize>,
}

impl Home {
    /// Al entrar al inicio y al volver a la ventana.
    pub fn reread(&mut self) {
        self.reader.reread();
    }

    pub fn retry(&mut self, root: &Path) {
        self.reader.retry(root);
    }

    /// Se quitó la tarjeta número `index`: el teclado pasa a la que quede en su lugar.
    pub fn removed(&mut self, index: usize) {
        self.focus = Some(index);
    }

    /// `language` dibuja el selector de idioma y `notice`, el aviso de una versión nueva.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        contents: Contents<'_>,
        language: impl FnOnce(&mut Ui),
        notice: impl FnOnce(&mut Ui),
    ) -> Option<Request> {
        self.reader.poll();
        let mut request = None;
        ScrollArea::vertical()
            .id_salt("inicio")
            .auto_shrink([false, false])
            // El canal va en el margen de la página: la columna no se corre.
            .content_margin(0.0)
            .show(ui, |ui| {
                let full = ui.available_width();
                let margin = if full < 900.0 { NARROW_MARGIN } else { MARGIN };
                let width = (full - 2.0 * margin).clamp(0.0, MAX_WIDTH);
                let left = ui.cursor().left() + ((full - width) / 2.0).max(0.0);
                let top = ui.cursor().top() + 32.0;
                let column = Rect::from_min_size(pos2(left, top), vec2(width, f32::INFINITY));
                let mut inside = ui.new_child(
                    UiBuilder::new()
                        .max_rect(column)
                        .layout(Layout::top_down(Align::Min)),
                );
                let ui_column = &mut inside;
                ui_column.spacing_mut().item_spacing = vec2(8.0, 6.0);
                self.page(ui_column, contents, language, notice, &mut request);
                let used = inside.min_rect();
                ui.allocate_rect(used.expand2(vec2(0.0, 24.0)), Sense::hover());
            });
        request
    }

    fn page(
        &mut self,
        ui: &mut Ui,
        contents: Contents<'_>,
        language: impl FnOnce(&mut Ui),
        notice: impl FnOnce(&mut Ui),
        request: &mut Option<Request>,
    ) {
        let empty = contents.recents.is_empty();
        let has_tabs = !contents.open.is_empty();
        ui.horizontal(|ui| {
            ui.set_min_height(34.0);
            // Con pestañas, el nombre ya está en la franja de arriba.
            if !has_tabs {
                ui.label(RichText::new("RepoDeck").size(22.0).color(colors().brand));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().interact_size.y = 34.0;
                if let Some(id) = profile_button(ui, contents.photo, contents.name) {
                    *request = Some(Request::Settings(id));
                }
                language(ui);
                if !empty && revealed(style::secondary(ui, t!("home.open_other"))).clicked() {
                    *request = Some(Request::OpenFolder);
                }
                notice(ui);
            });
        });
        ui.add_space(if empty && contents.banner.is_none() {
            94.0
        } else {
            22.0
        });
        if let Some(error) = contents.error {
            ui.add(Label::new(RichText::new(error).color(colors().error)).wrap());
            ui.add_space(8.0);
        }
        let name = contents.name.trim();
        let mut greet = true;
        match contents.banner {
            Some(Banner::NotWorkspace { path, .. }) => {
                not_workspace(ui, path, request);
                ui.add_space(14.0);
                ui.label(
                    RichText::new(t!("home.or_continue"))
                        .size(18.0)
                        .color(colors().strong),
                );
                greet = false;
            }
            Some(Banner::Container { name }) => {
                container(ui, name, contents.folder, request);
                ui.add_space(8.0);
                greet = false;
            }
            None => {}
        }
        if empty {
            if greet {
                let title = if name.is_empty() {
                    t!("home.empty_title_anonymous")
                } else {
                    t!("home.empty_title", name = name)
                };
                heading(ui, &title, &t!("home.empty_detail"));
            }
            ui.add_space(18.0);
            ways_to_start(ui, self.focus.take().is_some(), request);
            return;
        }
        if greet {
            let title = if name.is_empty() {
                t!("home.greeting_anonymous")
            } else {
                t!("home.greeting", name = name)
            };
            let detail = if has_tabs {
                std::borrow::Cow::from("")
            } else {
                t!("home.tagline")
            };
            heading(ui, &title, &detail);
        }
        ui.add_space(18.0);
        self.cards(ui, contents.recents, contents.open, request);
    }

    fn cards(
        &mut self,
        ui: &mut Ui,
        recents: &Recents,
        open: &[&Path],
        request: &mut Option<Request>,
    ) {
        let now = dates::now();
        let paths = recents.paths();
        // Si se quitó la última, el teclado queda en la anterior.
        let focus = self
            .focus
            .take()
            .map(|index| index.min(paths.len().saturating_sub(1)));
        grid(ui, paths.len() + 1, card::HEIGHT, |ui, index, rect| {
            let Some(root) = paths.get(index) else {
                new_workspace(ui, rect, request);
                return;
            };
            // Solo se leen las tarjetas a la vista.
            if ui.is_rect_visible(rect) {
                self.reader.ask(ui.ctx(), root);
            }
            let card = Card {
                root,
                opened: recents.opened(root).map(|date| dates::opened(date, now)),
                state: self.reader.state(root),
                is_first: index == 0,
                is_open: open.contains(&root.as_path()),
                takes_focus: focus == Some(index),
            };
            ui.push_id(root, |ui| card::show(ui, rect, &card, request));
        });
    }
}

/// Reparte `count` casillas del mismo tamaño en las columnas que quepan.
fn grid(ui: &mut Ui, count: usize, height: f32, mut cell: impl FnMut(&mut Ui, usize, Rect)) {
    let width = ui.available_width();
    let columns = (((width + GAP) / (NARROWEST + GAP)) as usize).max(1);
    let each = (width - GAP * (columns - 1) as f32) / columns as f32;
    let rows = count.div_ceil(columns);
    let size = vec2(width, rows as f32 * (height + GAP) - GAP);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    for index in 0..count {
        let at = vec2(
            (index % columns) as f32 * (each + GAP),
            (index / columns) as f32 * (height + GAP),
        );
        cell(
            ui,
            index,
            Rect::from_min_size(area.min + at, vec2(each, height)),
        );
    }
}

fn heading(ui: &mut Ui, title: &str, detail: &str) {
    let title = RichText::new(title).size(28.0).color(colors().strong);
    ui.add(Label::new(title).wrap());
    if !detail.is_empty() {
        ui.add(Label::new(muted(detail)).wrap());
    }
}

/// La foto de la persona, que lleva a Ajustes.
fn profile_button(ui: &mut Ui, photo: Option<&TextureHandle>, name: &str) -> Option<Id> {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    let label = if name.trim().is_empty() {
        t!("home.settings")
    } else {
        t!("home.settings_for", name = name.trim())
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label.as_ref()));
    let mut inside = ui.new_child(UiBuilder::new().max_rect(rect));
    style::avatar(&mut inside, photo, name, 34.0);
    let line = if response.hovered() {
        colors().accent
    } else {
        colors().control_line
    };
    ui.painter()
        .circle_stroke(rect.center(), 16.5, Stroke::new(1.0, line));
    style::focus_ring(ui, rect, &response);
    let response = response.on_hover_text(t!("home.settings"));
    response.clicked().then_some(response.id)
}

/// La tarjeta del final, para crear otro workspace.
fn new_workspace(ui: &mut Ui, rect: Rect, request: &mut Option<Request>) {
    let inner = rect.shrink(0.5);
    let corners = [
        inner.left_top(),
        inner.right_top(),
        inner.right_bottom(),
        inner.left_bottom(),
        inner.left_top(),
    ];
    let line = Stroke::new(1.0, colors().control_line);
    ui.painter()
        .extend(Shape::dashed_line(&corners, line, 4.0, 3.0));
    let mut inside = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink(16.0))
            .layout(Layout::top_down(Align::Min)),
    );
    let ui = &mut inside;
    ui.horizontal(|ui| {
        let (place, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        Icon::Add.paint(ui.painter(), place, colors().accent);
        let title = RichText::new(t!("home.create_card")).size(18.0);
        ui.label(title.color(colors().strong));
    });
    ui.add(Label::new(muted(t!("home.create_card_detail"))).wrap());
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if revealed(style::wide(ui, false, None, t!("home.use_folder"))).clicked() {
            *request = Some(Request::UseFolder);
        }
        if revealed(style::github(ui, t!("home.pick_repos"))).clicked() {
            *request = Some(Request::PickRepos);
        }
    });
}

/// Sin workspaces, las tres maneras de tener el primero.
fn ways_to_start(ui: &mut Ui, takes_focus: bool, request: &mut Option<Request>) {
    let ways = [
        (
            Icon::Branch,
            t!("home.from_github"),
            t!("home.from_github_detail"),
            t!("home.pick_repos"),
            Request::PickRepos,
        ),
        (
            Icon::NewFolder,
            t!("home.in_folder"),
            t!("home.in_folder_detail"),
            t!("home.use_folder"),
            Request::UseFolder,
        ),
        (
            Icon::Folder,
            t!("home.have_one"),
            t!("home.have_one_detail"),
            t!("home.open_folder"),
            Request::OpenFolder,
        ),
    ];
    grid(ui, ways.len(), 230.0, |ui, index, rect| {
        let (icon, title, detail, button, action) = &ways[index];
        let mut inside = card::frame(ui, rect, colors().line);
        let ui = &mut inside;
        ui.add_space(4.0);
        let (place, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
        icon.paint(ui.painter(), place, colors().accent);
        ui.add_space(6.0);
        ui.label(
            RichText::new(title.as_ref())
                .size(18.0)
                .color(colors().strong),
        );
        ui.add_space(4.0);
        ui.add(Label::new(muted(detail.as_ref())).wrap());
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let button = style::wide(ui, index == 0, None, button.as_ref());
            if takes_focus && index == 0 {
                button.request_focus();
            }
            if revealed(button).clicked() {
                *request = Some(action.clone());
            }
        });
    });
}

fn banner(ui: &mut Ui, color: eframe::egui::Color32, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(colors().panel.lerp_to_gamma(color, 0.06))
        .stroke(Stroke::new(1.0, color))
        .corner_radius(10)
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

fn not_workspace(ui: &mut Ui, path: &Path, request: &mut Option<Request>) {
    let name = path.file_name().map_or_else(
        || place::shorten(path),
        |name| name.to_string_lossy().into_owned(),
    );
    banner(ui, colors().error, |ui| {
        let (convert, other) = (t!("home.convert"), t!("home.choose_other"));
        let room = style::width_of(ui, &[&convert, &other]);
        let content = |ui: &mut Ui| {
            let title = RichText::new(t!("home.not_workspace_title", name = name));
            ui.add(Label::new(title.size(22.0).color(colors().strong)).wrap());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(format!("{} ", t!("home.not_workspace_before")));
                ui.label(style::code(crate::core::workspace::MANIFEST));
                ui.label(t!("home.not_workspace_after"));
            });
        };
        style::entry(ui, room, content, |ui| {
            if style::primary(ui, true, &*convert).clicked() {
                *request = Some(Request::Convert(path.to_owned()));
            }
            if style::secondary(ui, &*other).clicked() {
                *request = Some(Request::ChooseOther);
            }
        });
    });
}

/// Si sirve como nombre de una carpeta nueva.
pub fn is_folder_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\'])
}

fn container(ui: &mut Ui, name: &mut String, folder: &Path, request: &mut Option<Request>) {
    banner(ui, colors().warn, |ui| {
        let title = RichText::new(t!("home.container_title"));
        ui.add(Label::new(title.size(22.0).color(colors().strong)).wrap());
        let label = t!("home.container_name", path = place::shorten(folder));
        let label = ui.label(style::strong(label));
        let (create, other) = (t!("home.create_folder"), t!("home.choose_other"));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 34.0;
            let room = style::width_of(ui, &[&create, &other]);
            let width = (ui.available_width() - room - 16.0).max(200.0);
            let field = ui.allocate_ui(vec2(width, 34.0), |ui| {
                style::field(ui, "carpeta nueva", name, "")
            });
            let field = field.inner.labelled_by(label.id);
            let ready = is_folder_name(name);
            let entered =
                field.lost_focus() && ui.input(|input| input.key_pressed(eframe::egui::Key::Enter));
            let create = style::primary(ui, ready, &*create).clicked();
            if ready && (create || entered) {
                *request = Some(Request::CreateInside);
            }
            if style::secondary(ui, &*other).clicked() {
                *request = Some(Request::ChooseOther);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_folder_stays_inside() {
        for good in ["mi-tienda", " tienda 2 "] {
            assert!(is_folder_name(good), "{good}");
        }
        for bad in ["", "  ", ".", "..", "a/b", ".oculta"] {
            assert!(!is_folder_name(bad), "{bad}");
        }
    }
}
