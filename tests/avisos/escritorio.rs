//! El servicio de Linux contra un escritorio de mentira, en un bus propio.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use eframe::egui::Context;
use repodeck::services::notices::linux::Desktop;
use repodeck::services::notices::{Click, Notice, Notifications, Support};

use crate::comun::escritorio::{Bus, Desktop as Fake};
use crate::comun::wait;

const ALL: &[&str] = &["actions", "body"];

#[expect(clippy::print_stderr, reason = "se dice por qué se omite")]
fn bus() -> Option<Bus> {
    let bus = Bus::start();
    if bus.is_none() {
        // En GitHub Actions, omitirlas sería dar por comprobado lo que no se corrió.
        assert!(
            std::env::var_os("CI").is_none(),
            "falta `dbus-daemon`: en CI estas pruebas no se omiten"
        );
        eprintln!("omitida: este computador no tiene `dbus-daemon`");
    }
    bus
}

fn notice(agent: u64, body: &str) -> Notice {
    Notice {
        agent,
        title: "Moneda".into(),
        body: body.into(),
    }
}

fn clicked(service: &mut Desktop) -> Click {
    let mut found = None;
    assert!(wait(|| {
        found = service.clicked();
        found.is_some()
    }));
    found.unwrap()
}

#[test]
fn it_shows_replaces_withdraws_and_knows_which_was_pressed() {
    let Some(bus) = bus() else { return };
    let desktop = Fake::new(&bus, ALL, Duration::ZERO);
    let mut service = Desktop::at(&bus.address);
    let ctx = Context::default();
    let woken = Arc::new(AtomicUsize::new(0));
    let count = woken.clone();
    ctx.set_request_repaint_callback(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
    });
    service.wake(&ctx);
    let notified = |total: usize| {
        assert!(wait(|| desktop.notified().len() >= total));
        desktop.notified()[total - 1].clone()
    };

    service.show(notice(7, "Pide <permiso> & más"));
    let first = notified(1);
    assert_eq!((first.app.as_str(), first.replaces), ("RepoDeck", 0));
    assert_eq!(first.title, "Moneda");
    // Este escritorio no lee marcado: el texto va tal cual.
    assert_eq!(first.body, "Pide <permiso> & más");
    assert_eq!(first.actions[0], "default");
    assert_eq!(service.support(), Support::Ready);

    service.show(notice(8, "otro"));
    let other = notified(2);
    assert_eq!(other.replaces, 0);
    service.show(notice(7, "Terminó"));
    assert_eq!(notified(3).replaces, first.id);

    // Ni la de otro programa ni otra acción cuentan.
    desktop.invoke(999, "default");
    desktop.invoke(first.id, "otra");
    desktop.invoke(other.id, "default");
    assert_eq!(clicked(&mut service), Click::Agent(8));
    assert_eq!(service.clicked(), None);
    assert!(woken.load(Ordering::SeqCst) > 0);

    service.withdraw(7);
    assert!(wait(|| desktop.closed() == [first.id]));
    // Un clic que ya venía en camino todavía dice de quién era.
    desktop.invoke(first.id, "default");
    assert_eq!(clicked(&mut service), Click::Agent(7));
    // Lo retirado no se reemplaza, ni lo que el escritorio cerró.
    service.show(notice(7, "de nuevo"));
    assert_eq!(notified(4).replaces, 0);
    desktop.close(other.id);
    desktop.invoke(notified(4).id, "default");
    assert_eq!(clicked(&mut service), Click::Agent(7));
    service.show(notice(8, "de nuevo"));
    assert_eq!(notified(5).replaces, 0);
}

#[test]
fn a_desktop_that_reads_markup_gets_the_text_escaped() {
    let Some(bus) = bus() else { return };
    let desktop = Fake::new(&bus, &["body-markup"], Duration::ZERO);
    let mut service = Desktop::at(&bus.address);
    service.show(notice(1, "a <b> & c"));
    assert!(wait(|| !desktop.notified().is_empty()));
    assert_eq!(desktop.notified()[0].body, "a &lt;b&gt; &amp; c");
    // Y sin clics, se dice.
    assert_eq!(service.support(), Support::NoClicks);
}

#[test]
fn a_slow_desktop_does_not_stop_the_app() {
    let Some(bus) = bus() else { return };
    let desktop = Fake::new(&bus, ALL, Duration::from_millis(300));
    let mut service = Desktop::at(&bus.address);
    let start = Instant::now();
    for agent in 0..10 {
        service.show(notice(agent, "Terminó"));
    }
    assert!(start.elapsed() < Duration::from_millis(100));
    assert!(wait(|| desktop.notified().len() == 10));
}

#[test]
fn without_a_notification_service_or_a_bus_nothing_breaks() {
    let Some(bus) = bus() else { return };
    let nowhere = "unix:path=/no/existe";
    for address in [bus.address.as_str(), nowhere] {
        let mut service = Desktop::at(address);
        assert!(wait(|| service.support() == Support::Missing), "{address}");
        service.show(notice(1, "Terminó"));
        service.withdraw(1);
        assert_eq!(service.clicked(), None);
    }
}

#[test]
fn a_service_that_starts_later_is_found_on_asking_again() {
    let Some(bus) = bus() else { return };
    let mut service = Desktop::at(&bus.address);
    assert!(wait(|| service.support() == Support::Missing));
    let _desktop = Fake::new(&bus, ALL, Duration::ZERO);
    service.recheck();
    assert!(wait(|| service.support() == Support::Ready));
}

#[test]
fn closing_withdraws_them_all_without_waiting_for_a_stuck_desktop() {
    let Some(bus) = bus() else { return };
    let desktop = Fake::new(&bus, ALL, Duration::ZERO);
    let mut service = Desktop::at(&bus.address);
    service.show(notice(1, "Terminó"));
    service.show(notice(2, "Terminó"));
    assert!(wait(|| desktop.notified().len() == 2));
    service.withdraw_all();
    assert!(
        wait(|| desktop.closed().len() == 2),
        "{:?}",
        desktop.closed()
    );

    // Uno que no contesta no frena el cierre.
    let bus = Bus::start().unwrap();
    let stuck = Fake::new(&bus, ALL, Duration::from_secs(5));
    let mut service = Desktop::at(&bus.address);
    service.show(notice(1, "Terminó"));
    assert!(wait(|| service.support() == Support::Ready));
    let start = Instant::now();
    service.withdraw_all();
    let took = start.elapsed();
    assert!(took >= Duration::from_millis(400), "{took:?}");
    assert!(took < Duration::from_secs(2), "{took:?}");
    drop(stuck);
}
