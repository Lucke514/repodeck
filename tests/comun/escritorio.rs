//! Un servicio de notificaciones de mentira, en un `dbus-daemon` propio.

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::zvariant::Value;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// Sin carpetas de servicios: nada del computador puede partir en este bus.
const CONFIG: &str = r#"<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=DIR</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>"#;

/// Un bus solo para una prueba. Al soltarlo se detiene.
pub struct Bus {
    daemon: Child,
    pub address: String,
    _dir: tempfile::TempDir,
}

impl Bus {
    /// Nada, si este computador no tiene `dbus-daemon`.
    pub fn start() -> Option<Self> {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("bus.conf");
        let text = CONFIG.replace("DIR", &dir.path().display().to_string());
        fs::write(&config, text).unwrap();
        let spawned = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn();
        let mut daemon = match spawned {
            Ok(daemon) => daemon,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return None,
            Err(err) => panic!("dbus-daemon: {err}"),
        };
        let mut address = String::new();
        let out = daemon.stdout.take().unwrap();
        BufReader::new(out).read_line(&mut address).unwrap();
        assert!(
            !address.trim().is_empty(),
            "dbus-daemon no dio su dirección"
        );
        Some(Self {
            daemon,
            address: address.trim().to_owned(),
            _dir: dir,
        })
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

/// Lo que llegó en un `Notify`.
#[derive(Clone, Debug)]
pub struct Notified {
    pub id: u32,
    pub replaces: u32,
    pub app: String,
    pub title: String,
    pub body: String,
    pub actions: Vec<String>,
}

#[derive(Default)]
pub struct Log {
    pub notified: Vec<Notified>,
    pub closed: Vec<u32>,
    last: u32,
}

struct Fake {
    log: Arc<Mutex<Log>>,
    capabilities: Vec<String>,
    /// Cuánto tarda en contestar un `Notify`.
    delay: Duration,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Fake {
    fn get_capabilities(&self) -> Vec<String> {
        self.capabilities.clone()
    }

    #[expect(clippy::too_many_arguments, reason = "los pide el protocolo")]
    fn notify(
        &self,
        app: String,
        replaces: u32,
        _icon: String,
        title: String,
        body: String,
        actions: Vec<String>,
        _hints: HashMap<String, Value<'_>>,
        _timeout: i32,
    ) -> u32 {
        std::thread::sleep(self.delay);
        let mut log = self.log.lock().unwrap();
        let id = if replaces == 0 {
            log.last += 1;
            log.last
        } else {
            replaces
        };
        log.notified.push(Notified {
            id,
            replaces,
            app,
            title,
            body,
            actions,
        });
        id
    }

    fn close_notification(&self, id: u32) {
        self.log.lock().unwrap().closed.push(id);
    }
}

/// El escritorio de mentira.
pub struct Desktop {
    connection: Connection,
    pub log: Arc<Mutex<Log>>,
}

impl Desktop {
    pub fn new(bus: &Bus, capabilities: &[&str], delay: Duration) -> Self {
        let log = Arc::<Mutex<Log>>::default();
        let fake = Fake {
            log: log.clone(),
            capabilities: capabilities.iter().map(|one| (*one).to_owned()).collect(),
            delay,
        };
        let builder = Builder::address(bus.address.as_str()).unwrap();
        let builder = builder.serve_at(PATH, fake).unwrap();
        let connection = builder.name(SERVICE).unwrap().build().unwrap();
        Self { connection, log }
    }

    pub fn notified(&self) -> Vec<Notified> {
        self.log.lock().unwrap().notified.clone()
    }

    pub fn closed(&self) -> Vec<u32> {
        self.log.lock().unwrap().closed.clone()
    }

    fn emit<B>(&self, signal: &str, body: &B)
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        let to = None::<&str>;
        self.connection
            .emit_signal(to, PATH, SERVICE, signal, body)
            .unwrap();
    }

    pub fn invoke(&self, id: u32, action: &str) {
        self.emit("ActionInvoked", &(id, action));
    }

    /// Lo que avisa el escritorio cuando una deja de estar.
    pub fn close(&self, id: u32) {
        self.emit("NotificationClosed", &(id, 2_u32));
    }
}
