//! Quién usa este RepoDeck, al pie de la barra lateral, y su tarjeta con lo que dice GitHub.

use eframe::egui::{
    self, Align, Context, FontId, Id, Layout, Popup, PopupCloseBehavior, RectAlign, Response,
    RichText, Sense, TextFormat, TextWrapMode, TextureHandle, Ui, WidgetInfo, accesskit::Role,
    pos2, text::LayoutJob, vec2,
};
use rust_i18n::t;

use crate::core::i18n;
use crate::core::profile::Profile;
use crate::services::github::{self, Details, Failure, HOST};
use crate::services::task::Task;
use crate::services::tools::Tools;
use crate::ui::style;
use crate::ui::theme::colors;

const PHOTO: f32 = 26.0;

/// La tarjeta abierta. Lo que GitHub respondió vive solo mientras está abierta.
pub struct Card {
    asking: Task<Result<Details, Failure>>,
    answer: Option<Result<Details, Failure>>,
}

impl Card {
    pub fn open(ctx: &Context, tools: &Tools) -> Self {
        let tools = tools.clone();
        Self {
            asking: Task::spawn(ctx, move || github::details(&tools)),
            answer: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Open,
    Close,
    /// Iniciar sesión en GitHub de nuevo.
    Connect,
    /// Abrir Ajustes. Lleva el botón de la persona, para devolverle el teclado.
    Settings(Id),
}

/// El botón con la foto y el usuario y, sobre él, la tarjeta si está abierta.
pub fn show(
    ui: &mut Ui,
    width: f32,
    profile: &Profile,
    photo: Option<&TextureHandle>,
    card: Option<&mut Card>,
) -> Option<Request> {
    let button = button(ui, width, profile, photo, card.is_some());
    let Some(card) = card else {
        return button.clicked().then_some(Request::Open);
    };
    let mut request = button.clicked().then_some(Request::Close);
    if let Some(answer) = card.asking.poll() {
        card.answer = Some(answer);
    }
    let frame = egui::Frame::new()
        .fill(colors().card)
        .stroke(egui::Stroke::new(1.0, colors().control_line))
        .corner_radius(10)
        .inner_margin(18);
    let mut open = true;
    Popup::from_response(&button)
        .align(RectAlign::TOP_START)
        .frame(frame)
        .width(284.0)
        .gap(6.0)
        .accessible_name(t!("profile.title"))
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .open_bool(&mut open)
        .show(|ui| {
            style::apply(ui);
            ui.set_width(284.0);
            ui.spacing_mut().item_spacing.y = 14.0;
            if let Some(asked) = content(ui, profile, photo, card.answer.as_ref(), button.id) {
                request = Some(asked);
            }
        });
    if !open && request.is_none() {
        request = Some(Request::Close);
    }
    request
}

/// Cómo se le dice a la persona al pie: su usuario o, si no lo conectó, su nombre.
fn handle(profile: &Profile) -> String {
    match &profile.login {
        Some(login) => format!("@{login}"),
        None if profile.name.trim().is_empty() => t!("profile.not_connected").into_owned(),
        None => profile.name.clone(),
    }
}

fn button(
    ui: &mut Ui,
    width: f32,
    profile: &Profile,
    photo: Option<&TextureHandle>,
    open: bool,
) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
    // Con nombre fijo, sigue siendo el mismo al volver de Ajustes.
    let response = ui.interact(rect, Id::unique("perfil"), Sense::click());
    let text = handle(profile);
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, open, &text));
    if response.hovered() || open {
        ui.painter().rect_filled(rect, 6.0, colors().button);
    }
    style::focus_ring(ui, rect, &response);
    let left = rect.left() + 6.0;
    let place = egui::Rect::from_min_size(
        pos2(left, rect.center().y - PHOTO / 2.0),
        egui::Vec2::splat(PHOTO),
    );
    let mut corner = ui.new_child(egui::UiBuilder::new().max_rect(place));
    style::avatar(&mut corner, photo, &profile.name, PHOTO);
    let left = place.right() + 8.0;
    let room = rect.right() - 6.0 - left;
    let font = FontId::proportional(14.0);
    let line = style::line(ui, &text, font, colors().strong, room);
    let at = pos2(left, rect.center().y - line.size().y / 2.0);
    ui.painter().galley(at, line, colors().strong);
    response.on_hover_text(t!("profile.see"))
}

/// Lo guardado y, cuando llega, lo que respondió GitHub. Responde lo que pidió la persona.
fn content(
    ui: &mut Ui,
    profile: &Profile,
    photo: Option<&TextureHandle>,
    answer: Option<&Result<Details, Failure>>,
    opener: Id,
) -> Option<Request> {
    ui.horizontal(|ui| {
        style::avatar(ui, photo, &profile.name, 56.0);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(8.0);
            let name = RichText::new(&profile.name).size(18.0);
            let line = |text| egui::Label::new(text).wrap_mode(TextWrapMode::Truncate);
            ui.add(line(name.color(colors().strong)));
            if profile.login.is_some() {
                ui.add(line(RichText::new(handle(profile))));
            }
        });
    });
    let mut asked = None;
    match answer {
        None => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t!("profile.asking"));
            });
        }
        Some(Ok(details)) => facts(ui, details),
        Some(Err(failure)) => {
            ui.label(failure.message());
            if style::primary(ui, true, t!("profile.connect_again")).clicked() {
                asked = Some(Request::Connect);
            }
        }
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 34.0;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if style::secondary(ui, t!("profile.settings")).clicked() {
                asked = Some(Request::Settings(opener));
            }
            if let Some(login) = &profile.login {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if style::wide(ui, false, None, t!("profile.see_on_github")).clicked() {
                        let url = format!("https://{HOST}/{login}");
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    }
                });
            }
        });
    });
    asked
}

fn facts(ui: &mut Ui, details: &Details) {
    let bio = details.bio.as_deref().unwrap_or_default().trim();
    if !bio.is_empty() {
        ui.label(bio);
    }
    // Una fila, y no `with_layout`: ese se queda con todo el alto y empuja la tarjeta sobre el botón.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        for (key, count) in [
            ("profile.repos", details.public_repos),
            ("profile.followers", details.followers),
        ] {
            ui.label(figure(ui, &i18n::count(key, count)));
        }
    });
    if details.organizations.is_empty() {
        return;
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.label(t!("profile.organizations"));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for name in &details.organizations {
                egui::Frame::new()
                    .stroke(egui::Stroke::new(1.0, colors().control_line))
                    .corner_radius(6)
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| ui.label(style::strong(name)));
            }
        });
    });
}

/// «24 repos públicos», con la cifra destacada.
fn figure(ui: &Ui, text: &str) -> LayoutJob {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let end = text.find(' ').unwrap_or(text.len());
    let mut job = LayoutJob::default();
    let plain = TextFormat::simple(font.clone(), colors().text);
    job.append(&text[..end], 0.0, TextFormat::simple(font, colors().strong));
    job.append(&text[end..], 0.0, plain);
    job
}
