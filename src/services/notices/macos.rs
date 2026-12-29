//! El centro de notificaciones de Apple. Todas sus llamadas responden después, así que aquí nada
//! espera y no hace falta otro hilo.
//!
//! Solo lo puede usar una app empaquetada: sin paquete, como con `cargo run` y en las pruebas, no
//! hay avisos.

use std::ptr::NonNull;
use std::time::{SystemTime, UNIX_EPOCH};

use block2::{DynBlock, RcBlock};
use eframe::egui::Context;
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::{NSArray, NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification,
    UNNotificationDefaultActionIdentifier, UNNotificationPresentationOptions,
    UNNotificationRequest, UNNotificationResponse, UNNotificationSettings,
    UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

use super::{Click, Inbox, Notice, Notifications, Support};

struct Ivars {
    inbox: Inbox,
    /// Distingue los avisos de esta vez de los que quedaron de antes.
    run: String,
}

define_class!(
    // SAFETY: `NSObject` no le pide nada a sus subclases, y esta no implementa `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = Ivars]
    struct Delegate;

    // SAFETY: `NSObjectProtocol` no pide nada más.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: las firmas son las del protocolo. Apple puede llamarlas desde cualquier hilo, y lo
    // que guarda el delegado se puede usar desde todos.
    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        /// Sin esto, macOS no muestra el aviso con la app al frente y sin ventana con el teclado.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            let options =
                UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List;
            done.call((options,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            // SAFETY: es una constante del framework, que no cambia.
            let default = unsafe { UNNotificationDefaultActionIdentifier };
            if *response.actionIdentifier() == *default {
                let identifier = response.notification().request().identifier().to_string();
                let ivars = self.ivars();
                let agent = identifier
                    .strip_prefix(&ivars.run)
                    .and_then(|agent| agent.parse().ok());
                ivars.inbox.push(agent.map_or(Click::Gone, Click::Agent));
            }
            done.call(());
        }
    }
);

impl Delegate {
    fn new(inbox: Inbox) -> Retained<Self> {
        let started = SystemTime::now().duration_since(UNIX_EPOCH);
        let started = started.unwrap_or_default().as_nanos();
        let run = format!("repodeck-{started}-");
        let this = Self::alloc().set_ivars(Ivars { inbox, run });
        // SAFETY: es el `init` de `NSObject`, que responde el mismo objeto ya listo.
        unsafe { msg_send![super(this), init] }
    }

    fn identifier(&self, agent: u64) -> Retained<NSString> {
        NSString::from_str(&format!("{}{agent}", self.ivars().run))
    }
}

struct Ready {
    center: Retained<UNUserNotificationCenter>,
    /// El centro no lo retiene: vive mientras viva esto.
    delegate: Retained<Delegate>,
}

pub struct Center {
    inbox: Inbox,
    ready: Option<Ready>,
}

impl Center {
    /// Se crea en el hilo principal, al armar la app, para que un clic no llegue sin delegado.
    pub fn current() -> Self {
        let inbox = Inbox::default();
        // Sin paquete, `currentNotificationCenter` aborta el proceso. Ahí `support` queda sin saberse:
        // no hay permiso que la persona pueda dar.
        if NSBundle::mainBundle().bundleIdentifier().is_none() {
            return Self { inbox, ready: None };
        }
        let center = UNUserNotificationCenter::currentNotificationCenter();
        let delegate = Delegate::new(inbox.clone());
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        let ready = Some(Ready { center, delegate });
        let mut this = Self { inbox, ready };
        this.recheck();
        this
    }
}

impl Notifications for Center {
    fn wake(&mut self, ctx: &Context) {
        self.inbox.watch(ctx);
    }

    fn show(&mut self, notice: Notice) {
        let Some(ready) = &self.ready else { return };
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&notice.title));
        content.setBody(&NSString::from_str(&notice.body));
        // Con el mismo identificador reemplaza al anterior.
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &ready.delegate.identifier(notice.agent),
            &content,
            None,
        );
        ready
            .center
            .addNotificationRequest_withCompletionHandler(&request, None);
    }

    fn withdraw(&mut self, agent: u64) {
        let Some(ready) = &self.ready else { return };
        let identifiers = NSArray::from_retained_slice(&[ready.delegate.identifier(agent)]);
        ready
            .center
            .removePendingNotificationRequestsWithIdentifiers(&identifiers);
        ready
            .center
            .removeDeliveredNotificationsWithIdentifiers(&identifiers);
    }

    fn withdraw_all(&mut self) {
        let Some(ready) = &self.ready else { return };
        ready.center.removeAllPendingNotificationRequests();
        ready.center.removeAllDeliveredNotifications();
    }

    /// El sistema pregunta una sola vez; después responde lo que la persona eligió.
    fn ask_permission(&mut self) {
        let Some(ready) = &self.ready else { return };
        let letters = self.inbox.clone();
        let answered = RcBlock::new(move |granted: Bool, _: *mut NSError| {
            letters.set(if granted.as_bool() {
                Support::Ready
            } else {
                Support::Denied
            });
        });
        ready
            .center
            .requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Alert,
                &answered,
            );
    }

    fn recheck(&mut self) {
        let Some(ready) = &self.ready else { return };
        let letters = self.inbox.clone();
        let read = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
            // SAFETY: el sistema entrega un objeto válido mientras dura el bloque.
            let status = unsafe { settings.as_ref() }.authorizationStatus();
            letters.set(match status {
                UNAuthorizationStatus::Denied => Support::Denied,
                UNAuthorizationStatus::NotDetermined => Support::Unknown,
                _ => Support::Ready,
            });
        });
        ready
            .center
            .getNotificationSettingsWithCompletionHandler(&read);
    }

    fn clicked(&mut self) -> Option<Click> {
        self.inbox.take()
    }

    fn support(&self) -> Support {
        self.inbox.support()
    }
}
