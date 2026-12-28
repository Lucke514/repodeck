//! Las notificaciones del escritorio, por `org.freedesktop.Notifications`.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use eframe::egui::Context;
use rust_i18n::t;
use zbus::blocking::connection::Builder;
use zbus::blocking::proxy::SignalIterator;
use zbus::blocking::{Connection, Proxy};
use zbus::names::MemberName;
use zbus::zvariant::Value;

use super::{Click, Inbox, Notice, Notifications, Support};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// La acción de pulsar la notificación misma.
const DEFAULT: &str = "default";
/// Cuánto se espera una respuesta del escritorio.
const LIMIT: Duration = Duration::from_secs(10);

enum Order {
    Show(Notice),
    Withdraw(u64),
}

/// Una notificación que el escritorio todavía no da por cerrada.
struct Shown {
    agent: u64,
    withdrawn: bool,
}

/// Por el número que le dio el escritorio.
type All = Arc<Mutex<HashMap<u32, Shown>>>;

fn lock(all: &All) -> MutexGuard<'_, HashMap<u32, Shown>> {
    all.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Desktop {
    orders: Sender<Order>,
    inbox: Inbox,
}

impl Desktop {
    /// En el bus de la sesión de la persona.
    pub fn session() -> Self {
        Self::start(None)
    }

    /// En el bus de esa dirección, para las pruebas.
    pub fn at(address: &str) -> Self {
        Self::start(Some(address.to_owned()))
    }

    fn start(address: Option<String>) -> Self {
        let (orders, received) = channel();
        let inbox = Inbox::default();
        let letters = inbox.clone();
        thread::spawn(move || run(address.as_deref(), &received, &letters));
        Self { orders, inbox }
    }
}

impl Notifications for Desktop {
    fn wake(&mut self, ctx: &Context) {
        self.inbox.watch(ctx);
    }

    // Sin el hilo, no hay escritorio al que pedirle nada.
    fn show(&mut self, notice: Notice) {
        let _ = self.orders.send(Order::Show(notice));
    }

    fn withdraw(&mut self, agent: u64) {
        let _ = self.orders.send(Order::Withdraw(agent));
    }

    fn clicked(&mut self) -> Option<Click> {
        self.inbox.take()
    }

    fn support(&self) -> Support {
        self.inbox.support()
    }
}

fn open(address: Option<&str>) -> zbus::Result<(Proxy<'static>, SignalIterator<'static>)> {
    let builder = match address {
        Some(address) => Builder::address(address)?,
        None => Builder::session()?,
    };
    let connection: Connection = builder.method_timeout(LIMIT).build()?;
    let proxy = Proxy::new(&connection, SERVICE, PATH, SERVICE)?;
    // Antes de mostrar nada, para no perder un clic.
    let signals = proxy.receive_all_signals()?;
    Ok((proxy, signals))
}

/// Lo que sabe hacer el escritorio. Nada, si no hay quién atienda.
fn capabilities(proxy: &Proxy<'_>, inbox: &Inbox) -> Option<Vec<String>> {
    let found: Option<Vec<String>> = proxy.call("GetCapabilities", &()).ok();
    inbox.set(match &found {
        None => Support::Missing,
        Some(list) if list.iter().any(|one| one == "actions") => Support::Ready,
        Some(_) => Support::NoClicks,
    });
    found
}

/// Atiende lo que pide la app, en su orden.
fn run(address: Option<&str>, orders: &Receiver<Order>, inbox: &Inbox) {
    let Ok((proxy, signals)) = open(address) else {
        inbox.set(Support::Missing);
        return;
    };
    let shown = All::default();
    let (heard, letters) = (shown.clone(), inbox.clone());
    thread::spawn(move || listen(signals, &heard, &letters));
    capabilities(&proxy, inbox);
    for order in orders {
        match order {
            // Se vuelve a preguntar: el servicio pudo partir o cambiar después que la app.
            Order::Show(notice) => show(&proxy, &shown, &notice, capabilities(&proxy, inbox)),
            Order::Withdraw(agent) => withdraw(&proxy, &shown, agent),
        }
    }
}

fn show(proxy: &Proxy<'_>, shown: &All, notice: &Notice, capabilities: Option<Vec<String>>) {
    let is_markup = capabilities.is_some_and(|list| list.iter().any(|one| one == "body-markup"));
    let body = if is_markup {
        escape(&notice.body)
    } else {
        notice.body.clone()
    };
    let replaced = lock(shown)
        .iter()
        .find(|(_, it)| it.agent == notice.agent && !it.withdrawn)
        .map_or(0, |(id, _)| *id);
    let open = t!("notices.open");
    let actions = [DEFAULT, open.as_ref()];
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    let what = (
        "RepoDeck",
        replaced,
        "",
        notice.title.as_str(),
        body.as_str(),
        &actions[..],
        hints,
        -1_i32,
    );
    if let Ok(id) = proxy.call::<_, _, u32>("Notify", &what) {
        let it = Shown {
            agent: notice.agent,
            withdrawn: false,
        };
        lock(shown).insert(id, it);
    }
}

/// Se recuerda hasta que el escritorio la cierre: un clic que ya venía en camino aún vale.
fn withdraw(proxy: &Proxy<'_>, shown: &All, agent: u64) {
    let found: Vec<u32> = lock(shown)
        .iter_mut()
        .filter(|(_, it)| it.agent == agent && !it.withdrawn)
        .map(|(id, it)| {
            it.withdrawn = true;
            *id
        })
        .collect();
    for id in found {
        // Si ya no está, no hay nada que retirar.
        let _ = proxy.call::<_, _, ()>("CloseNotification", &(id,));
    }
}

fn listen(signals: SignalIterator<'_>, shown: &All, inbox: &Inbox) {
    for signal in signals {
        let header = signal.header();
        let body = signal.body();
        match header.member().map(MemberName::as_str) {
            Some("ActionInvoked") => {
                let Ok((id, action)) = body.deserialize::<(u32, String)>() else {
                    continue;
                };
                let agent = lock(shown).get(&id).map(|it| it.agent);
                if let Some(agent) = agent.filter(|_| action == DEFAULT) {
                    inbox.push(Click::Agent(agent));
                }
            }
            Some("NotificationClosed") => {
                if let Ok((id, _)) = body.deserialize::<(u32, u32)>() {
                    lock(shown).remove(&id);
                }
            }
            _ => {}
        }
    }
}

/// Para un escritorio que lee el cuerpo como marcado.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
