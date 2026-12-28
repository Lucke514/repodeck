//! Borrar los datos de la persona, y comprobar que se hizo.

use std::path::Path;
use std::time::{Duration, Instant};

use eframe::egui::Context;
use rust_i18n::t;

use super::App;
use crate::core::conversations::Conversations;
use crate::core::preferences::Preferences;
use crate::core::profile::Profile;
use crate::core::recents::Recents;
use crate::core::scripts::Reviewed;
use crate::features::home::Home;
use crate::features::publish::creation::Creation;
use crate::features::repo::picker::UrlForm;
use crate::features::welcome::Welcome;
use crate::services::accepted_rules::AcceptedRules;
use crate::services::github::Connection;
use crate::services::storage::keys_left;
use crate::services::task::Task;

/// Lo que se le da al disco para terminar de escribir, antes de mirar qué quedó.
const WRITE_TIME: Duration = Duration::from_millis(500);
/// Una clave que solo sirve para que `eframe` vuelva a escribir.
const REWRITE_KEY: &str = "rewrite";

impl App {
    /// Deja la app como recién instalada. Los workspaces, sus repos, las conversaciones de los
    /// agentes y la sesión de `gh` no se tocan.
    pub(super) fn erase(&mut self, ctx: &Context) {
        self.bench.clear();
        self.overlay = None;
        self.creation = Creation::default();
        self.url_form = UrlForm::default();
        self.banner = None;
        self.moving = None;
        self.recents = Recents::default();
        self.conversations = Conversations::default();
        self.reviewed = Reviewed::default();
        self.profile = Profile::default();
        self.photo = None;
        self.loading_photo = Task::default();
        self.connection = Connection::default();
        self.preferences = Preferences::default();
        self.preferences.apply(ctx);
        self.home = Home::default();
        self.welcome = Some(Welcome::start(ctx, &self.environment.tools));
        // Si no se puede, se avisa al mirar qué quedó.
        if let Some(accepted) = self.accepted_rules() {
            let _ = accepted.erase();
        }
        self.erasing = true;
        ctx.request_repaint();
    }

    /// Escribe el borrado en el momento y, al rato, mira si quedó algo.
    pub(super) fn finish_erasing(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        if std::mem::take(&mut self.erasing) {
            if let Some(storage) = frame.storage_mut() {
                eframe::App::save(self, storage);
                storage.remove_string(REWRITE_KEY);
                storage.flush();
            }
            self.checking_erase = Some(Instant::now() + WRITE_TIME);
        }
        let Some(at) = self.checking_erase else {
            return;
        };
        let now = Instant::now();
        if now < at {
            ctx.request_repaint_after(at - now);
            return;
        }
        self.checking_erase = None;
        let Some(file) = &self.environment.data_file else {
            return;
        };
        let mut left: Vec<_> = keys_left(file).into_iter().map(str::to_owned).collect();
        let accepted = self.accepted_rules().map(|accepted| accepted.path());
        if let Some(path) = accepted.filter(|path| path.exists()) {
            left.push(path.display().to_string());
        }
        if let Some(welcome) = &mut self.welcome
            && !left.is_empty()
        {
            welcome.warn(t!("erase.failed", keys = left.join(", ")).into_owned());
        }
    }

    /// Las que están junto a los datos de la app.
    fn accepted_rules(&self) -> Option<AcceptedRules> {
        let data = self.environment.data_file.as_deref();
        data.and_then(Path::parent).map(AcceptedRules::new)
    }
}
