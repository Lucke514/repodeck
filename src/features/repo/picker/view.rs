//! Cómo se ve la ventana para agregar repos.

use eframe::egui::{
    self, Align, Button, Color32, Context, Frame, Key, Layout, RichText, ScrollArea, Spinner,
    Stroke, Ui,
};
use rust_i18n::t;

use super::{AROUND_LIST, List, Picker, ROW, Request, SEARCH, Step, UrlForm, WIDTH};
use crate::core::i18n;
use crate::core::workspace::{Repo, contains};
use crate::services::github::{self, Connection, Failure, Listed};
use crate::services::task::Task;
use crate::services::tools::Tools;
use crate::ui::signin::{Outcome, SignIn};
use crate::ui::style::{self, Row};
use crate::ui::theme::colors;

impl Picker {
    pub fn show(
        &mut self,
        ctx: &Context,
        tools: &Tools,
        connection: &mut Connection,
        form: &mut UrlForm,
        workspace: Option<(&str, &[Repo])>,
    ) -> Option<Request> {
        self.receive(connection);
        let mut request = self.advance();
        let modal = style::modal(ctx, "agregar repos", WIDTH, |ui| {
            if let Some(signin) = &mut self.signin {
                let outcome = signin.show(ui, tools);
                if outcome != Outcome::Pending {
                    self.signin = None;
                }
                if outcome == Outcome::Done {
                    connection.check(ui.ctx(), tools);
                    self.reload(ui.ctx(), tools);
                }
                return;
            }
            match workspace {
                Some((name, _)) => style::title(ui, t!("picker.title", name = name)),
                None => style::title(ui, t!("picker.title_new")),
            }
            if workspace.is_some() {
                self.pages(ui);
            } else {
                ui.label(t!("picker.new_detail"));
            }
            let present = workspace.map_or(&[][..], |(_, repos)| repos);
            let asked = if self.by_url {
                self.url_page(ui, form)
            } else if matches!(self.step, Step::Asking) {
                self.ask_about_git(ui, tools);
                None
            } else {
                self.list_page(ui, tools, connection, present)
            };
            request = request.take().or(asked);
        });
        // Mientras corre el inicio de sesión, Escape es de la terminal.
        if request.is_none() && self.signin.is_none() && modal.should_close() {
            request = Some(Request::Close);
        }
        request
    }

    fn pages(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (by_url, text) in [
                (false, t!("picker.from_github")),
                (true, t!("picker.by_url")),
            ] {
                let tab = Button::selectable(self.by_url == by_url, style::strong(text));
                if ui.add(tab).clicked() && self.by_url != by_url {
                    self.by_url = by_url;
                    self.focus = true;
                }
            }
        });
    }

    fn url_page(&mut self, ui: &mut Ui, form: &mut UrlForm) -> Option<Request> {
        ui.label(t!("picker.url_detail"));
        let label = t!("picker.url");
        let hint = "https://github.com/org/repo.git";
        let url = style::labeled_field(ui, "url del repo", label, &mut form.url, hint);
        if std::mem::take(&mut self.focus) {
            url.request_focus();
        }
        let hint = t!("add_repo.folder_hint");
        let label = t!("picker.folder");
        let folder = style::labeled_field(ui, "carpeta", label, &mut form.folder, &hint);
        self.show_error(ui);
        let enter = (url.lost_focus() || folder.lost_focus())
            && ui.input(|input| input.key_pressed(Key::Enter));
        let ready = !form.url.trim().is_empty();
        let mut request = None;
        footer(ui, "", false, |ui| {
            if style::primary(ui, ready, t!("add_repo.submit")).clicked() || (enter && ready) {
                request = Some(Request::AddUrl);
            }
            if style::secondary(ui, t!("confirm.cancel")).clicked() {
                request = Some(Request::Close);
            }
        });
        request
    }

    fn list_page(
        &mut self,
        ui: &mut Ui,
        tools: &Tools,
        connection: &Connection,
        present: &[Repo],
    ) -> Option<Request> {
        ui.horizontal(|ui| {
            ui.set_min_height(18.0);
            if let Some(account) = connection.account() {
                style::check_icon(ui);
                ui.label(t!("picker.connected_as", login = account.login));
            }
        });
        let mut cancel = false;
        let mut submit = false;
        // Todos los estados ocupan lo mismo: la ventana no salta al llegar la respuesta.
        ui.vertical(|ui| {
            ui.set_min_height(self.list_height(ui) + SEARCH);
            self.list_state(ui, tools, present);
        });
        self.missing_help(ui);
        self.show_error(ui);

        let busy = matches!(self.step, Step::Checking(_));
        let status = match self.marked.len() {
            _ if busy => t!("picker.checking_git").into_owned(),
            0 => t!("picker.none_marked").into_owned(),
            count => i18n::count("picker.marked", count),
        };
        footer(ui, &status, busy, |ui| {
            let text = match (&self.workspace, &self.place, self.marked.len()) {
                (None, None, _) => t!("picker.choose_folder").into_owned(),
                (_, _, 0) => t!("add_repo.submit").into_owned(),
                (_, _, count) => i18n::count("picker.add", count),
            };
            let ready = !self.marked.is_empty() && !busy;
            submit = style::primary(ui, ready, text).clicked();
            cancel = style::secondary(ui, t!("confirm.cancel")).clicked();
        });
        if submit {
            self.submit(ui.ctx(), tools, present);
        }
        cancel.then_some(Request::Close)
    }

    fn list_height(&self, ui: &Ui) -> f32 {
        let renaming = if self.clashes.is_empty() { 0.0 } else { 110.0 };
        let room = ui.ctx().content_rect().height() - AROUND_LIST - renaming;
        room.clamp(ROW * 2.0, 296.0)
    }

    /// La lista o, si todavía no hay, qué pasa con ella.
    fn list_state(&mut self, ui: &mut Ui, tools: &Tools, present: &[Repo]) {
        match &self.list {
            List::Loading(_) => {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add(Spinner::new().size(16.0).color(colors().accent));
                    ui.label(style::strong(match self.repos.len() {
                        0 => t!("picker.loading"),
                        count => t!("picker.loading_count", count = count),
                    }));
                });
                ui.add_space(8.0);
            }
            List::Failed(Failure::SignedOut) => {
                let detail = t!("picker.signed_out_detail");
                style::message(ui, t!("picker.signed_out"), detail);
                if style::primary(ui, true, t!("github.connect")).clicked() {
                    self.signin = Some(SignIn::start(ui.ctx(), tools));
                }
            }
            List::Failed(failure) => {
                let detail = format!("{} {}", failure.message(), t!("picker.unchanged"));
                style::message(ui, t!("picker.failed"), detail);
                if style::primary(ui, true, t!("github.retry")).clicked() {
                    self.reload(ui.ctx(), tools);
                }
            }
            List::Ready if self.repos.is_empty() => {
                style::message(ui, t!("picker.empty"), t!("picker.empty_detail"));
                ui.horizontal(|ui| {
                    if style::secondary(ui, t!("picker.reload")).clicked() {
                        self.reload(ui.ctx(), tools);
                    }
                    if self.workspace.is_some()
                        && style::secondary(ui, t!("picker.add_by_url")).clicked()
                    {
                        self.by_url = true;
                        self.focus = true;
                    }
                });
            }
            List::Ready => {
                self.choose(ui, present);
                self.rename(ui);
            }
        }
    }

    /// El buscador y la lista. Dibuja solo las filas que se ven.
    fn choose(&mut self, ui: &mut Ui, present: &[Repo]) {
        let hint = t!("picker.search_hint");
        let search = style::field(ui, "buscar repos", &mut self.query, &hint);
        if std::mem::take(&mut self.focus) {
            search.request_focus();
        }
        let words: Vec<_> = self
            .query
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let found: Vec<&Listed> = self
            .repos
            .iter()
            .filter(|repo| {
                let name = repo.full_name.to_lowercase();
                words.iter().all(|word| name.contains(word))
            })
            .collect();
        let height = self.list_height(ui);
        let mut toggled = None;
        Frame::new()
            .stroke(Stroke::new(1.0, colors().line))
            .corner_radius(6)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_height(height);
                if found.is_empty() {
                    ui.centered_and_justified(|ui| ui.label(t!("picker.no_match")));
                    return;
                }
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(height)
                    .show_rows(ui, ROW, found.len(), |ui, range| {
                        for repo in &found[range] {
                            let there = contains(present, &repo.clone_url);
                            let marked = self.marked.contains(&repo.full_name);
                            let (owner, name) = repo
                                .full_name
                                .split_once('/')
                                .unwrap_or(("", &repo.full_name));
                            let row = Row {
                                height: ROW,
                                on: marked || there,
                                enabled: !there,
                                highlight: !there,
                                prefix: &format!("{owner}/"),
                                text: name,
                                note: &note(repo, there),
                                note_color: colors().text,
                                monospace: false,
                            };
                            let clicked = ui.push_id(&repo.full_name, |ui| row.show(ui).clicked());
                            if clicked.inner {
                                toggled = Some(repo.full_name.clone());
                            }
                        }
                    });
            });
        if let Some(name) = toggled {
            self.clashes.remove(&name);
            if !self.marked.remove(&name) {
                self.marked.insert(name);
            }
            self.step = Step::Choosing;
        }
    }

    /// Otra carpeta para los repos que la necesitan.
    fn rename(&mut self, ui: &mut Ui) {
        if self.clashes.is_empty() {
            return;
        }
        ui.label(style::strong(t!("picker.rename")));
        let area = ScrollArea::vertical().max_height(100.0);
        style::scroll_in_modal(ui, area, |ui| {
            for (full_name, (reason, folder)) in &mut self.clashes {
                ui.push_id(full_name, |ui| {
                    ui.horizontal(|ui| {
                        let label = ui.label(style::strong(full_name.as_str()));
                        ui.add(
                            egui::TextEdit::singleline(folder)
                                .text_color(colors().strong)
                                .desired_width(180.0),
                        )
                        .labelled_by(label.id);
                    });
                    if !reason.is_empty() {
                        ui.colored_label(colors().warn, reason.as_str());
                    }
                });
            }
        });
    }

    fn missing_help(&mut self, ui: &mut Ui) {
        let text = RichText::new(t!("picker.missing")).color(colors().accent);
        let link = Button::new(text)
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE);
        if ui.add(link).clicked() {
            self.help = !self.help;
        }
        if self.help {
            ui.label(t!("picker.missing_detail"));
        }
    }

    fn ask_about_git(&mut self, ui: &mut Ui, tools: &Tools) {
        ui.add_space(8.0);
        let detail = t!("picker.git_detail");
        style::message(ui, t!("picker.git_title"), detail);
        self.show_error(ui);
        ui.horizontal(|ui| {
            if style::primary(ui, true, t!("picker.git_yes")).clicked() {
                self.error = None;
                let tools = tools.clone();
                self.step = Step::Lending(Task::spawn(ui.ctx(), move || {
                    github::lend_session_to_git(&tools)
                }));
            }
            if style::secondary(ui, t!("picker.git_no")).clicked() {
                self.error = None;
                self.step = Step::Settled(false);
                ui.ctx().request_repaint();
            }
        });
    }

    fn show_error(&self, ui: &mut Ui) {
        if let Some(error) = &self.error {
            ui.colored_label(colors().error, error);
        }
    }
}

fn note(repo: &Listed, there: bool) -> String {
    match (there, repo.private, repo.archived) {
        (true, _, _) => t!("picker.already_there"),
        (_, true, true) => t!("picker.private_archived"),
        (_, true, false) => t!("picker.private"),
        (_, false, true) => t!("picker.archived"),
        (_, false, false) => return String::new(),
    }
    .into_owned()
}

/// El pie de la ventana: el estado a la izquierda y los botones a la derecha.
fn footer(ui: &mut Ui, status: &str, busy: bool, buttons: impl FnOnce(&mut Ui)) {
    ui.separator();
    ui.horizontal(|ui| {
        if busy {
            style::waiting(ui, status);
        } else if !status.is_empty() {
            ui.label(status);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), buttons);
    });
}
