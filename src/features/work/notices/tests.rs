//! Qué avisar y cuándo, sin pantalla: la hora la pone cada prueba.

use std::time::{Duration, Instant};

use super::{Checks, News, Observed, Order, Wanted, Watcher};
use crate::services::agent::Activity;
use crate::services::terminal::Need;

const ALL: Wanted = Wanted {
    waiting: true,
    ended: true,
};
const PERMISSION: Activity = Activity::Waiting(Need::Permission);

fn agent(id: u64, activity: Activity) -> Observed {
    Observed {
        id,
        activity,
        informs: true,
        reopening: None,
        checks: Checks::Nothing,
        is_limited: false,
    }
}

struct Clock {
    watcher: Watcher,
    start: Instant,
    focused: bool,
    wanted: Wanted,
    seen: Vec<u64>,
}

impl Clock {
    /// Con la app en segundo plano.
    fn new() -> Self {
        Self {
            watcher: Watcher::default(),
            start: Instant::now(),
            focused: false,
            wanted: ALL,
            seen: Vec::new(),
        }
    }

    /// Lo que se pide a los `millis` de partir, sin contar el permiso.
    fn at(&mut self, millis: u64, agents: &[Observed]) -> Vec<Order> {
        let now = self.start + Duration::from_millis(millis);
        let mut orders = self
            .watcher
            .step(now, self.focused, self.wanted, &self.seen, agents);
        orders.retain(|order| *order != Order::AskPermission);
        orders
    }

    fn one(&mut self, millis: u64, activity: Activity) -> Vec<Order> {
        self.at(millis, &[agent(1, activity)])
    }
}

fn show(news: News) -> Vec<Order> {
    vec![Order::Show(1, news)]
}

fn waiting(need: Need) -> Vec<Order> {
    show(News::Waiting(need))
}

const WITHDRAW: [Order; 1] = [Order::Withdraw(1)];

#[test]
fn an_agent_is_announced_after_two_seconds_of_waiting_and_only_once() {
    for need in [Need::Permission, Need::Question, Need::SignIn, Need::Other] {
        let mut clock = Clock::new();
        assert!(clock.one(0, Activity::Working).is_empty());
        let asks = Activity::Waiting(need);
        assert!(clock.one(100, asks).is_empty());
        assert!(clock.one(2099, asks).is_empty());
        assert_eq!(clock.one(2100, asks), waiting(need));
        assert!(clock.one(9000, asks).is_empty());
    }
}

#[test]
fn one_that_stops_waiting_before_two_seconds_is_not_announced() {
    for next in [Activity::Working, Activity::Idle, Activity::Closed] {
        let mut clock = Clock::new();
        clock.one(0, PERMISSION);
        assert!(clock.one(1900, next).is_empty(), "{next:?}");
        assert!(clock.one(5000, next).is_empty(), "{next:?}");
    }
    // Si vuelve a esperar, cuenta desde cero.
    let mut clock = Clock::new();
    clock.one(0, PERMISSION);
    clock.one(1000, Activity::Working);
    clock.one(1500, PERMISSION);
    assert!(clock.one(3000, PERMISSION).is_empty());
    assert_eq!(clock.one(3500, PERMISSION), waiting(Need::Permission));
}

#[test]
fn nothing_is_announced_while_the_app_has_the_keyboard() {
    let mut clock = Clock::new();
    clock.focused = true;
    clock.one(0, PERMISSION);
    assert!(clock.one(2000, PERMISSION).is_empty());
    // Salir después no trae lo que pasó mientras estaba a la vista.
    clock.focused = false;
    assert!(clock.one(9000, PERMISSION).is_empty());
    clock.focused = true;
    assert!(clock.one(9100, Activity::Done).is_empty());
    clock.focused = false;
    assert!(clock.one(9200, Activity::Done).is_empty());
    assert!(clock.one(9300, Activity::Working).is_empty());
    clock.focused = true;
    assert!(clock.one(9400, Activity::Cut).is_empty());
    assert!(clock.one(10_400, Activity::Cut).is_empty());
}

#[test]
fn finishing_is_announced_at_once_and_a_cut_after_a_second() {
    let mut clock = Clock::new();
    clock.one(0, Activity::Working);
    assert_eq!(clock.one(10, Activity::Done), show(News::Done));
    assert!(clock.one(20, Activity::Done).is_empty());
    // Sin actividad sigue terminado: su aviso queda.
    assert!(clock.one(30, Activity::Idle).is_empty());
    assert_eq!(clock.one(40, Activity::Working), WITHDRAW);
    assert!(clock.one(50, Activity::Cut).is_empty());
    assert_eq!(clock.one(1050, Activity::Cut), show(News::Cut));
}

#[test]
fn a_cut_waits_a_moment_to_know_if_it_was_the_limit_and_says_it_once() {
    let limited = || {
        let mut limited = agent(1, Activity::Cut);
        limited.is_limited = true;
        limited
    };
    // Ya se sabe: se dice al momento.
    let mut clock = Clock::new();
    clock.one(0, Activity::Working);
    assert_eq!(clock.at(10, &[limited()]), show(News::Limit));
    assert!(clock.at(5000, &[limited()]).is_empty());
    // Se sabe un poco después.
    let mut clock = Clock::new();
    clock.one(0, Activity::Working);
    assert!(clock.one(10, Activity::Cut).is_empty());
    assert_eq!(clock.at(500, &[limited()]), show(News::Limit));
    assert!(clock.at(5000, &[limited()]).is_empty());
    // Si vuelve a trabajar antes, no se dice que se cortó.
    let mut clock = Clock::new();
    clock.one(0, Activity::Cut);
    assert!(clock.one(500, Activity::Working).is_empty());
    assert!(clock.one(5000, Activity::Working).is_empty());
    // Si se reabre antes por un cambio de ajustes, el corte se dice igual.
    let mut clock = Clock::new();
    clock.one(0, Activity::Working);
    assert!(clock.one(10, Activity::Cut).is_empty());
    assert!(clock.one(500, Activity::Idle).is_empty());
    assert_eq!(clock.one(1100, Activity::Idle), show(News::Cut));
}

#[test]
fn with_checks_one_notice_arrives_when_they_end() {
    for (result, news) in [
        (Checks::Passed, News::Verified),
        (
            Checks::Failed("Pruebas".into()),
            News::Failed("Pruebas".into()),
        ),
        (Checks::Nothing, News::Done),
    ] {
        let mut clock = Clock::new();
        clock.one(0, Activity::Working);
        let mut done = agent(1, Activity::Done);
        done.checks = Checks::Running;
        assert!(clock.at(10, &[done.clone()]).is_empty());
        done.activity = Activity::Idle;
        assert!(clock.at(60_000, &[done.clone()]).is_empty());
        done.checks = result;
        assert_eq!(clock.at(61_000, &[done.clone()]), show(news));
        assert!(clock.at(62_000, &[done]).is_empty());
    }
}

#[test]
fn what_the_person_stopped_or_closed_is_not_announced() {
    // Detenido, también mientras se verificaba.
    let mut clock = Clock::new();
    clock.one(0, Activity::Working);
    assert!(clock.one(10, Activity::Closed).is_empty());
    let mut done = agent(1, Activity::Done);
    done.checks = Checks::Running;
    clock.at(20, &[done]);
    assert!(clock.one(30, Activity::Closed).is_empty());
    // Cerrado.
    clock.one(40, Activity::Working);
    assert!(clock.at(50, &[]).is_empty());
}

#[test]
fn an_agent_that_does_not_inform_is_never_announced() {
    let mut clock = Clock::new();
    for (millis, activity) in [(0, Activity::Open), (10, Activity::Cut)] {
        let mut mute = agent(1, activity);
        mute.informs = false;
        assert!(clock.at(millis, &[mute]).is_empty());
    }
}

#[test]
fn a_notice_is_replaced_or_withdrawn_when_it_no_longer_helps() {
    let mut clock = Clock::new();
    clock.one(0, PERMISSION);
    clock.one(2000, PERMISSION);
    // Cambia lo que pide: el nuevo reemplaza, sin volver a esperar.
    let question = Activity::Waiting(Need::Question);
    assert_eq!(clock.one(2100, question), waiting(Need::Question));
    assert_eq!(clock.one(2200, Activity::Working), WITHDRAW);
    clock.one(3000, PERMISSION);
    clock.one(5000, PERMISSION);
    assert_eq!(clock.one(5100, Activity::Done), show(News::Done));
    assert_eq!(clock.one(5200, PERMISSION), WITHDRAW);
    clock.one(7200, PERMISSION);
    assert_eq!(clock.one(7300, Activity::Idle), WITHDRAW);
    clock.one(8000, PERMISSION);
    clock.one(10_000, PERMISSION);
    assert_eq!(clock.at(10_100, &[]), WITHDRAW);
}

#[test]
fn seeing_the_agent_withdraws_its_notice() {
    let mut clock = Clock::new();
    clock.one(0, Activity::Done);
    // Volver a la app sin verlo lo deja.
    clock.focused = true;
    assert!(clock.one(10, Activity::Done).is_empty());
    // Ni basta que esté a la vista en una app sin teclado.
    clock.focused = false;
    clock.seen = vec![1];
    assert!(clock.one(20, Activity::Done).is_empty());
    clock.focused = true;
    assert_eq!(clock.one(30, Activity::Done), WITHDRAW);
    assert!(clock.one(40, Activity::Done).is_empty());
}

#[test]
fn each_kind_can_be_turned_off() {
    for (wanted, told) in [
        ((true, false), vec![News::Waiting(Need::Permission)]),
        ((false, true), vec![News::Done, News::Cut]),
        ((false, false), Vec::new()),
    ] {
        let mut clock = Clock::new();
        (clock.wanted.waiting, clock.wanted.ended) = wanted;
        let mut shown = Vec::new();
        for (millis, activity) in [
            (0, PERMISSION),
            (2000, PERMISSION),
            (3000, Activity::Done),
            (4000, Activity::Working),
            (5000, Activity::Cut),
            (6000, Activity::Cut),
        ] {
            for order in clock.one(millis, activity) {
                if let Order::Show(_, news) = order {
                    shown.push(news);
                }
            }
        }
        assert_eq!(shown, told, "{wanted:?}");
    }
}

#[test]
fn ten_agents_ending_at_once_send_one_notice_each() {
    let mut clock = Clock::new();
    let all = |activity| (0..10).map(|id| agent(id, activity)).collect::<Vec<_>>();
    clock.at(0, &all(Activity::Working));
    let shown = clock.at(10, &all(Activity::Done));
    let expected: Vec<_> = (0..10).map(|id| Order::Show(id, News::Done)).collect();
    assert_eq!(shown, expected);
    assert!(clock.at(20, &all(Activity::Done)).is_empty());
}

#[test]
fn a_change_of_settings_that_reopens_the_agent_still_says_it_finished() {
    let mut clock = Clock::new();
    clock.one(0, Activity::Working);
    let mut reopening = agent(1, Activity::Closed);
    reopening.reopening = Some(Activity::Done);
    assert_eq!(clock.at(10, &[reopening.clone()]), show(News::Done));
    assert!(clock.at(20, &[reopening]).is_empty());
    assert!(clock.one(30, Activity::Idle).is_empty());
}

#[test]
fn the_permission_is_asked_once_when_there_is_a_first_agent() {
    let mut watcher = Watcher::default();
    let off = Wanted {
        waiting: false,
        ended: false,
    };
    let mut ask = |wanted, agents: &[Observed]| {
        let orders = watcher.step(Instant::now(), true, wanted, &[], agents);
        orders.contains(&Order::AskPermission)
    };
    assert!(!ask(ALL, &[]));
    assert!(!ask(off, &[agent(1, Activity::Open)]));
    assert!(ask(ALL, &[agent(1, Activity::Open)]));
    assert!(!ask(ALL, &[agent(1, Activity::Open)]));
}
