//! Cuándo pasó algo, como se dice en una conversación: «hoy», «ayer», «lunes», «12 dic».

use std::time::{SystemTime, UNIX_EPOCH};

use rust_i18n::t;

/// Segundos desde 1970, para guardarlos.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// Cuándo se abrió algo: como [`day`], y con la hora si fue hoy.
pub fn opened(date: u64, now: u64) -> String {
    let then = local(date);
    if then.days() == local(now).days() {
        let time = format!("{:02}:{:02}", then.hour, then.minute);
        return t!("dates.today_at", time = time).into_owned();
    }
    day(date, now)
}

/// El día de `date` visto desde `now`, ambos en segundos desde 1970.
pub fn day(date: u64, now: u64) -> String {
    say(&local(date), &local(now))
}

fn say(then: &Moment, now: &Moment) -> String {
    let days = now.days() - then.days();
    if days == 0 {
        return t!("dates.today").into_owned();
    }
    if days == 1 {
        return t!("dates.yesterday").into_owned();
    }
    if (2..7).contains(&days) {
        return t!(format!("dates.weekday_{}", then.weekday)).into_owned();
    }
    let month = t!(format!("dates.month_{}", then.month + 1));
    if then.year == now.year {
        t!("dates.day", day = then.day, month = month)
    } else {
        t!(
            "dates.with_year",
            day = then.day,
            month = month,
            year = then.year
        )
    }
    .into_owned()
}

/// La hora local de `date`.
pub fn hour(date: u64) -> String {
    let time = local(date);
    format!("{:02}:{:02}", time.hour, time.minute)
}

/// Cuánto hace, en la unidad más grande que calce.
pub fn elapsed(seconds: u64) -> String {
    let (key, count) = match seconds {
        0..60 => return t!("dates.now").into_owned(),
        60..3600 => ("dates.minutes", seconds / 60),
        _ => ("dates.hours", seconds / 3600),
    };
    t!(key, count = count).into_owned()
}

/// Cuánto lleva, sin decir «hace».
pub fn span(seconds: u64) -> String {
    let (key, count) = match seconds {
        0..60 => return t!("dates.now").into_owned(),
        60..3600 => ("dates.span_minutes", seconds / 60),
        _ => ("dates.span_hours", seconds / 3600),
    };
    t!(key, count = count).into_owned()
}

/// Cuánto tardó algo: «42 s», «1 min 4 s».
pub fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => t!("dates.seconds", count = seconds),
        _ => t!(
            "dates.minutes_seconds",
            minutes = seconds / 60,
            seconds = seconds % 60
        ),
    }
    .into_owned()
}

#[derive(Clone, Copy, Debug)]
struct Moment {
    year: i32,
    /// De 0 a 11.
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    /// De 0 a 6, desde el domingo.
    weekday: i32,
}

impl Moment {
    /// Días desde una fecha fija, sin contar la hora ni sus cambios.
    fn days(&self) -> i32 {
        // Con marzo como primer mes, el día extra de los bisiestos queda al final del año.
        let (year, month) = if self.month < 2 {
            (self.year - 1, self.month + 10)
        } else {
            (self.year, self.month - 2)
        };
        365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + self.day
    }
}

fn local(date: u64) -> Moment {
    let date = libc::time_t::try_from(date).unwrap_or_default();
    // SAFETY: `tm` es un registro de números, y localtime_r solo escribe en él.
    let time = unsafe {
        let mut time: libc::tm = std::mem::zeroed();
        libc::localtime_r(&raw const date, &raw mut time);
        time
    };
    Moment {
        year: time.tm_year + 1900,
        month: time.tm_mon,
        day: time.tm_mday,
        hour: time.tm_hour,
        minute: time.tm_min,
        weekday: time.tm_wday,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_the_day_as_people_do() {
        let _language = crate::core::i18n::testing("es");
        // Sábado 26 de diciembre de 2026, 12:00 en Greenwich: el mismo día en casi todo el mundo.
        let now = 1_798_286_400;
        let ago = |count: u64| day(now - count * 86_400, now);
        assert_eq!(ago(0), "hoy");
        assert_eq!(ago(1), "ayer");
        assert_eq!(ago(5), "lunes");
        assert_eq!(ago(14), "12 dic");
        assert_eq!(ago(365), "26 dic 2025");
    }

    #[test]
    fn what_was_opened_today_also_says_the_time() {
        let _language = crate::core::i18n::testing("es");
        let now = 1_798_286_400;
        let time = local(now);
        let today = format!("hoy, {:02}:{:02}", time.hour, time.minute);
        assert_eq!(opened(now, now), today);
        assert_eq!(opened(now - 86_400, now), "ayer");
    }

    #[test]
    fn days_are_counted_across_months_and_years() {
        let at = |year, month: i32, day| Moment {
            year,
            month: month - 1,
            day,
            hour: 9,
            minute: 5,
            weekday: 0,
        };
        for (a, b, days) in [
            (at(2026, 12, 31), at(2027, 1, 1), 1),
            (at(2028, 2, 28), at(2028, 3, 1), 2),
            (at(2026, 2, 28), at(2026, 3, 1), 1),
            (at(2026, 1, 1), at(2027, 1, 1), 365),
        ] {
            assert_eq!(b.days() - a.days(), days, "{a:?} {b:?}");
        }
    }

    #[test]
    fn says_how_long_ago() {
        let _language = crate::core::i18n::testing("es");
        assert_eq!(elapsed(59), "recién");
        assert_eq!(elapsed(125), "hace 2 min");
        assert_eq!(elapsed(7300), "hace 2 h");
        assert_eq!(span(59), "recién");
        assert_eq!(span(360), "6 min");
        assert_eq!(span(7300), "2 h");
    }
}
