//! Las notificaciones de mentira: anotan lo que reciben y dejan simular un clic.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

use eframe::egui::Context;
use repodeck::services::notices::{Click, Notice, Notifications, Support};

#[derive(Default)]
struct Record {
    shown: Vec<Notice>,
    /// Los que siguen a la vista, por agente.
    up: BTreeMap<u64, Notice>,
    asked: usize,
    rechecked: usize,
    /// Sin elegir, los permite.
    support: Option<Support>,
    clicks: VecDeque<Click>,
    window: Option<Context>,
}

#[derive(Clone, Default)]
pub struct Recorder(Arc<Mutex<Record>>);

impl Recorder {
    fn record(&self) -> MutexGuard<'_, Record> {
        self.0.lock().unwrap()
    }

    /// Todo lo que se pidió mostrar, en orden.
    pub fn shown(&self) -> Vec<Notice> {
        self.record().shown.clone()
    }

    pub fn up(&self) -> Vec<Notice> {
        self.record().up.values().cloned().collect()
    }

    /// Cuántas veces se pidió el permiso.
    pub fn asked(&self) -> usize {
        self.record().asked
    }

    /// Cuántas veces se volvió a preguntar si el sistema los permite.
    pub fn rechecked(&self) -> usize {
        self.record().rechecked
    }

    /// Como si el sistema cambiara su respuesta.
    pub fn set_support(&self, support: Support) {
        let mut record = self.record();
        record.support = Some(support);
        if let Some(window) = &record.window {
            window.request_repaint();
        }
    }

    /// Como si la persona pulsara un aviso.
    pub fn click(&self, click: Click) {
        let mut record = self.record();
        record.clicks.push_back(click);
        if let Some(window) = &record.window {
            window.request_repaint();
        }
    }
}

impl Notifications for Recorder {
    fn wake(&mut self, ctx: &Context) {
        self.record().window = Some(ctx.clone());
    }

    fn show(&mut self, notice: Notice) {
        let mut record = self.record();
        record.up.insert(notice.agent, notice.clone());
        record.shown.push(notice);
    }

    fn withdraw(&mut self, agent: u64) {
        self.record().up.remove(&agent);
    }

    fn withdraw_all(&mut self) {
        self.record().up.clear();
    }

    fn ask_permission(&mut self) {
        self.record().asked += 1;
    }

    fn recheck(&mut self) {
        self.record().rechecked += 1;
    }

    fn clicked(&mut self) -> Option<Click> {
        self.record().clicks.pop_front()
    }

    fn support(&self) -> Support {
        self.record().support.unwrap_or(Support::Ready)
    }
}
