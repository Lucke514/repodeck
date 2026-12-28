//! «Pull desde otra rama»: elegir una, saber qué va a pasar y traerla.

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, Area, Context, Frame, Id, Key, Layout, Margin, Modifiers, Order, Pos2, Rect,
    Response, RichText, Sense, Stroke, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use rust_i18n::t;

use super::{Host, LIMIT, Operation, RepoView, shown_path};
use crate::core::git::Failure;
use crate::core::i18n;
use crate::core::review::{self, Branch, Preview};
use crate::services::pull;
use crate::services::task::Task;
use crate::services::tools::Tools;
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

const WIDTH: f32 = 440.0;

struct Listing {
    /// Por qué no se pudo consultar GitHub.
    offline: Option<String>,
    branches: Result<Vec<Branch>, Failure>,
}

type Looked = (String, Result<Preview, Failure>);

pub struct Popup {
    path: PathBuf,
    search: String,
    listing: Task<Listing>,
    found: Option<Listing>,
    /// La rama elegida, como se le pide a git.
    chosen: Option<String>,
    looking: Task<Looked>,
    preview: Option<Looked>,
    /// Se abrió porque la rama y la de GitHub se separaron.
    diverged: bool,
    is_ready: bool,
}

impl Popup {
    /// Consulta GitHub y muestra las ramas.
    pub fn open(ctx: &Context, tools: &Tools, path: &Path) -> Self {
        let (tools, folder) = (tools.clone(), path.to_owned());
        let listing = Task::spawn(ctx, move || {
            let remote = review::read(&folder, None, LIMIT).ok();
            let remote = remote.and_then(|found| found.remote);
            let offline = remote.and_then(|remote| pull::fetch(&tools, &folder, &remote).err());
            Listing {
                offline,
                branches: review::branches(&folder, LIMIT),
            }
        });
        Self {
            path: path.to_owned(),
            search: String::new(),
            listing,
            found: None,
            chosen: None,
            looking: Task::default(),
            preview: None,
            diverged: false,
            is_ready: false,
        }
    }

    /// Con la rama actual ya elegida, para unir lo de GitHub.
    pub fn diverged(ctx: &Context, tools: &Tools, path: &Path) -> Self {
        Self {
            diverged: true,
            ..Self::open(ctx, tools, path)
        }
    }

    pub fn poll(&mut self) {
        if let Some(listing) = self.listing.poll() {
            self.found = Some(listing);
        }
        if let Some(looked) = self.looking.poll()
            && self.chosen.as_ref() == Some(&looked.0)
        {
            self.preview = Some(looked);
        }
    }

    fn choose(&mut self, ctx: &Context, full: String) {
        let (path, asked) = (self.path.clone(), full.clone());
        self.looking = Task::spawn(ctx, move || {
            let preview = review::preview(&path, &asked, LIMIT);
            (asked, preview)
        });
        self.chosen = Some(full);
        self.preview = None;
    }

    fn branch(&self, full: &str) -> Option<&Branch> {
        let branches = self.found.as_ref()?.branches.as_ref().ok()?;
        branches.iter().find(|branch| branch.full == full)
    }
}

pub fn show(ctx: &Context, view: &mut RepoView, host: &Host<'_>, anchor: Pos2, opener: Rect) {
    let Some(popup) = &mut view.branches else {
        return;
    };
    // Al saber las ramas, la que se separó queda elegida.
    if popup.diverged && popup.chosen.is_none() {
        let current = popup.found.as_ref().and_then(|found| {
            let branches = found.branches.as_ref().ok()?;
            branches.iter().find(|branch| branch.current)
        });
        if let Some(full) = current.map(|branch| branch.full.clone()) {
            popup.choose(ctx, full);
        }
    }
    let frame = Frame::new()
        .fill(colors().card)
        .stroke(Stroke::new(1.0, colors().control_line))
        .corner_radius(10)
        .inner_margin(Margin::same(16));
    let width = WIDTH.min(ctx.content_rect().width() - 24.0);
    let area = Area::new(Id::unique("ramas"))
        .order(Order::Foreground)
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(anchor)
        .constrain(true)
        .show(ctx, |ui| {
            frame
                .show(ui, |ui| {
                    style::apply(ui);
                    ui.set_width(width - 32.0);
                    ui.spacing_mut().item_spacing.y = 12.0;
                    content(ui, popup)
                })
                .inner
        });
    let (pulled, cancelled) = area.inner;
    let escaped = ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
    let outside = ctx.input(|input| {
        input.pointer.any_click()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|at| !area.response.rect.contains(at) && !opener.contains(at))
    });
    if let Some(operation) = pulled {
        view.branches = None;
        view.refocus_branches = true;
        view.ask(ctx, host, operation);
    } else if cancelled || escaped {
        view.branches = None;
        view.refocus_branches = true;
    } else if outside {
        view.branches = None;
    }
}

/// Responde qué traer, si se aceptó, y si se canceló.
fn content(ui: &mut Ui, popup: &mut Popup) -> (Option<Operation>, bool) {
    ui.label(
        RichText::new(t!("repo.which_branch"))
            .size(18.0)
            .color(colors().strong),
    );
    let search = style::field(
        ui,
        "rama-buscar",
        &mut popup.search,
        &t!("repo.search_branch"),
    );
    style::name(&search, Role::TextInput, &t!("repo.search_branch"));
    if !popup.is_ready {
        search.request_focus();
        popup.is_ready = true;
    }
    let mut chosen = None;
    egui::ScrollArea::vertical()
        .id_salt("ramas-lista")
        .max_height(206.0)
        .min_scrolled_height(206.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            list(ui, popup, &mut chosen);
        });
    if let Some(full) = chosen {
        popup.diverged = false;
        popup.choose(ui.ctx(), full);
    }
    if let Some(why) = popup
        .found
        .as_ref()
        .and_then(|found| found.offline.as_ref())
    {
        ui.colored_label(colors().error, why);
    }

    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, colors().line);
    let state = state(popup);
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 58.0),
        Layout::top_down(Align::Min),
        |ui| {
            ui.set_min_size(vec2(ui.available_width(), 58.0));
            ui.spacing_mut().item_spacing.y = 4.0;
            if let Some((what, detail, warns)) = &state.text {
                ui.label(style::strong(what));
                let color = if *warns { colors().warn } else { colors().text };
                ui.colored_label(color, detail);
            }
        },
    );

    let (mut pulled, mut cancelled) = (None, false);
    let size = vec2(ui.available_width(), 34.0);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().interact_size.y = 34.0;
        match state.offer {
            Offer::Pull(operation, name) => {
                let text = t!("repo.pull_from", branch = name);
                if style::primary(ui, true, text).clicked() {
                    pulled = Some(operation);
                }
            }
            Offer::Nothing => {
                style::primary(ui, false, t!("repo.nothing_to_pull"));
            }
            Offer::Wait => {}
        }
        cancelled = style::secondary(ui, t!("confirm.cancel")).clicked();
    });
    (pulled, cancelled)
}

fn list(ui: &mut Ui, popup: &Popup, chosen: &mut Option<String>) {
    let Some(found) = &popup.found else {
        style::waiting(ui, t!("repo.asking_github"));
        return;
    };
    let branches = match &found.branches {
        Ok(branches) => branches,
        Err(err) => {
            let why = match err {
                Failure::Silent => t!("repo.silent").into_owned(),
                Failure::Git(err) => err.clone(),
            };
            ui.colored_label(colors().error, why);
            return;
        }
    };
    let wanted = popup.search.trim().to_lowercase();
    let mut shown = branches
        .iter()
        .filter(|branch| branch.name.to_lowercase().contains(&wanted))
        .peekable();
    if shown.peek().is_none() {
        ui.label(t!("repo.no_branch_found"));
    }
    for branch in shown {
        let on = popup.chosen.as_ref() == Some(&branch.full);
        if row(ui, branch, on).clicked() {
            *chosen = Some(branch.full.clone());
        }
    }
}

fn row(ui: &mut Ui, branch: &Branch, on: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    let kind = if branch.current {
        t!("repo.this_branch").into_owned()
    } else if branch.principal {
        t!("repo.principal").into_owned()
    } else {
        String::new()
    };
    let note = if branch.behind == 0 {
        t!("repo.up_to_date")
    } else {
        t!("repo.behind_note", count = branch.behind)
    };
    let label = format!("{}. {kind} {note}", branch.name);
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, &*label));
    if on {
        ui.painter().rect_filled(rect, 6.0, colors().selected);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, colors().button);
    }
    style::focus_ring(ui, rect, &response);
    let middle = rect.center().y;
    let icon = Rect::from_center_size(pos2(rect.left() + 18.0, middle), Vec2::splat(16.0));
    Icon::Branch.paint(ui.painter(), icon, colors().accent);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let put = |x: f32, text: &str, color, width: f32| {
        let line = style::line(ui, text, font.clone(), color, width);
        let at = pos2(x, middle - line.size().y / 2.0);
        ui.painter().galley(at, line, color);
    };
    let note_line = style::line(ui, &note, font.clone(), colors().text, 120.0);
    let note_left = rect.right() - 10.0 - note_line.size().x;
    put(note_left, &note, colors().text, 120.0);
    let mut right = rect.right() - 102.0;
    if !kind.is_empty() {
        let width = style::line(ui, &kind, font.clone(), colors().text, 120.0)
            .size()
            .x;
        right -= width;
        put(right, &kind, colors().text, 120.0);
        right -= 10.0;
    }
    let left = rect.left() + 36.0;
    put(left, &branch.name, colors().strong, right - left);
    response
}

enum Offer {
    /// Aún no se sabe.
    Wait,
    Pull(Operation, String),
    Nothing,
}

struct State {
    /// Qué va a pasar, el detalle y si es una advertencia.
    text: Option<(String, String, bool)>,
    offer: Offer,
}

/// Lo que se dice de la rama elegida.
fn state(popup: &Popup) -> State {
    let waiting = State {
        text: None,
        offer: Offer::Wait,
    };
    let Some(branch) = popup.chosen.as_deref().and_then(|full| popup.branch(full)) else {
        return waiting;
    };
    let Some((full, preview)) = &popup.preview else {
        return waiting;
    };
    let preview = match preview {
        Ok(preview) => preview,
        Err(err) => {
            let why = match err {
                Failure::Silent => t!("repo.silent").into_owned(),
                Failure::Git(err) => err.clone(),
            };
            return State {
                text: Some((t!("repo.failed").into_owned(), why, true)),
                offer: Offer::Wait,
            };
        }
    };
    if preview.commits == 0 {
        return State {
            text: Some((t!("repo.already").into_owned(), String::new(), false)),
            offer: Offer::Nothing,
        };
    }
    let count = preview.commits as usize;
    let mut what = t!(
        format!("repo.merging.{}", if count == 1 { "one" } else { "other" }),
        count = count,
        branch = branch.name
    )
    .into_owned();
    if popup.diverged {
        what = format!("{} {what}", t!("repo.diverged"));
    }
    let conflicts = preview.conflicts.filter(|&count| count > 0);
    let detail = if let Some(count) = conflicts {
        i18n::count("repo.will_conflict", count)
    } else if preview.touched.is_empty() {
        t!("repo.untouched").into_owned()
    } else if let [file] = &preview.touched[..] {
        let key = if preview.commits == 1 {
            "repo.touches_it"
        } else {
            "repo.touches_one"
        };
        let name = file.file_name().map(Path::new).unwrap_or(file);
        t!(key, file = shown_path(name)).into_owned()
    } else {
        t!("repo.touches_many", count = preview.touched.len()).into_owned()
    };
    let operation = Operation::Merge {
        full: full.clone(),
        name: branch.name.clone(),
    };
    State {
        text: Some((what, detail, conflicts.is_some())),
        offer: Offer::Pull(operation, branch.name.clone()),
    }
}
