//! Cuándo pasó algo, como se dice en una conversación: «hoy», «ayer», «lunes», «12 dic».

use rust_i18n::t;

/// El día en el calendario de este equipo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Day {
    year: i32,
    /// Desde 0.
    month: i32,
    number: i32,
    /// Desde el domingo, en 0.
    weekday: i32,
}

/// El día de `date` visto desde `now`, ambos en segundos desde 1970.
pub fn day(date: u64, now: u64) -> String {
    const DAY: u64 = 24 * 60 * 60;
    let then = local(date);
    if then == local(now) {
        return t!("dates.today").into_owned();
    }
    if then == local(now.saturating_sub(DAY)) {
        return t!("dates.yesterday").into_owned();
    }
    if now.saturating_sub(date) < 6 * DAY {
        return t!(format!("dates.weekday_{}", then.weekday)).into_owned();
    }
    let month = t!(format!("dates.month_{}", then.month + 1));
    let year = (then.year != local(now).year).then_some(then.year);
    match year {
        Some(year) => t!(
            "dates.with_year",
            day = then.number,
            month = month,
            year = year
        ),
        None => t!("dates.day", day = then.number, month = month),
    }
    .into_owned()
}

/// La hora local de `date`.
#[expect(dead_code, reason = "la usará la conversación en bloques")]
pub fn hour(date: u64) -> String {
    let time = broken_down(date);
    format!("{:02}:{:02}", time.tm_hour, time.tm_min)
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

fn local(date: u64) -> Day {
    let time = broken_down(date);
    Day {
        year: time.tm_year + 1900,
        month: time.tm_mon,
        number: time.tm_mday,
        weekday: time.tm_wday,
    }
}

fn broken_down(date: u64) -> libc::tm {
    let date = libc::time_t::try_from(date).unwrap_or_default();
    // SAFETY: `tm` es un registro de números, y localtime_r solo escribe en él.
    unsafe {
        let mut time: libc::tm = std::mem::zeroed();
        libc::localtime_r(&raw const date, &raw mut time);
        time
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_the_day_as_people_do() {
        let _language = crate::i18n::testing("es");
        // Sábado 26 de diciembre de 2026, 12:00 en Greenwich: el mismo día en casi todo el mundo.
        let now = 1_798_286_400;
        let days = |count: u64| day(now - count * 86_400, now);
        assert_eq!(days(0), "hoy");
        assert_eq!(days(1), "ayer");
        assert_eq!(days(5), "lunes");
        assert_eq!(days(14), "12 dic");
        assert_eq!(days(365), "26 dic 2025");
    }

    #[test]
    fn says_how_long_ago() {
        let _language = crate::i18n::testing("es");
        assert_eq!(elapsed(59), "recién");
        assert_eq!(elapsed(125), "hace 2 min");
        assert_eq!(elapsed(7300), "hace 2 h");
        assert_eq!(span(59), "recién");
        assert_eq!(span(360), "6 min");
        assert_eq!(span(7300), "2 h");
    }
}
