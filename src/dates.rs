//! Cuándo se abrió algo, en palabras y en la hora del computador.

use std::time::{SystemTime, UNIX_EPOCH};

use rust_i18n::t;

/// Segundos desde 1970, para guardarlos.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// «hoy, 14:20», «ayer», «lunes», «12 dic» o «12 dic 2025».
pub fn ago(then: u64) -> String {
    match (local(then), local(now())) {
        (Some(then), Some(now)) => say(&then, &now),
        _ => String::new(),
    }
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

fn local(seconds: u64) -> Option<Moment> {
    let time = libc::time_t::try_from(seconds).ok()?;
    let mut parts = std::mem::MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: las dos direcciones son válidas, y `localtime_r` solo escribe en la segunda.
    let parts = unsafe {
        if libc::localtime_r(&raw const time, parts.as_mut_ptr()).is_null() {
            return None;
        }
        parts.assume_init()
    };
    Some(Moment {
        year: parts.tm_year + 1900,
        month: parts.tm_mon,
        day: parts.tm_mday,
        hour: parts.tm_hour,
        minute: parts.tm_min,
        weekday: parts.tm_wday,
    })
}

fn say(then: &Moment, now: &Moment) -> String {
    let days = now.days() - then.days();
    if days == 0 {
        let time = format!("{:02}:{:02}", then.hour, then.minute);
        return t!("dates.today", time = time).into_owned();
    }
    if days == 1 {
        return t!("dates.yesterday").into_owned();
    }
    if (2..7).contains(&days) {
        return t!(format!("dates.weekday.{}", then.weekday)).into_owned();
    }
    let month = t!(format!("dates.month.{}", then.month + 1));
    if then.year == now.year {
        t!("dates.day", day = then.day, month = month)
    } else {
        t!("dates.old", day = then.day, month = month, year = then.year)
    }
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(year: i32, month: i32, day: i32, weekday: i32) -> Moment {
        Moment {
            year,
            month: month - 1,
            day,
            hour: 9,
            minute: 5,
            weekday,
        }
    }

    #[test]
    fn days_are_counted_across_months_and_years() {
        for (a, b, days) in [
            (at(2026, 12, 31, 4), at(2027, 1, 1, 5), 1),
            (at(2028, 2, 28, 1), at(2028, 3, 1, 3), 2),
            (at(2026, 2, 28, 6), at(2026, 3, 1, 0), 1),
            (at(2026, 1, 1, 4), at(2027, 1, 1, 5), 365),
        ] {
            assert_eq!(b.days() - a.days(), days, "{a:?} {b:?}");
        }
    }

    #[test]
    fn the_moment_comes_from_the_clock_of_this_computer() {
        let now = local(now()).unwrap();
        assert!(now.year >= 2026);
        assert!((0..12).contains(&now.month) && (1..=31).contains(&now.day));
        assert_eq!(say(&now, &now), ago(super::now()));
    }
}
