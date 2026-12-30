//! Los programas que llegaron a su límite, aunque la sesión que lo dijo ya no esté. Solo en memoria.

use std::time::{Duration, Instant};

use crate::core::provider::Provider;

/// Después de esto el cupo ya pudo volver.
const LASTS: Duration = Duration::from_secs(5 * 60 * 60);

#[derive(Default)]
pub struct Limits(Vec<(Provider, Instant)>);

impl Limits {
    /// Con `reached`, llegó a su límite; si no, volvió a trabajar.
    pub fn note(&mut self, provider: Provider, reached: bool, now: Instant) {
        self.0.retain(|(it, _)| *it != provider);
        if reached {
            self.0.push((provider, now));
        }
    }

    pub fn current(&self, now: Instant) -> Vec<Provider> {
        let fresh = self.0.iter();
        let fresh = fresh.filter(|(_, since)| now.duration_since(*since) < LASTS);
        fresh.map(|(provider, _)| *provider).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_lasts_five_hours_or_until_it_works_again() {
        let mut limits = Limits::default();
        let start = Instant::now();
        limits.note(Provider::Claude, true, start);
        limits.note(Provider::Codex, true, start);
        let hours = |hours: u64| start + Duration::from_secs(hours * 60 * 60);
        assert_eq!(
            limits.current(hours(4)),
            [Provider::Claude, Provider::Codex]
        );
        assert!(limits.current(hours(5)).is_empty());
        limits.note(Provider::Claude, false, start);
        assert_eq!(limits.current(start), [Provider::Codex]);
    }
}
