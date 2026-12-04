use super::lock;
use crate::ports::Clock;
use std::sync::Mutex;
use time::{Duration, OffsetDateTime};

/// A clock that only moves when the test advances it.
pub struct FakeClock {
    now: Mutex<OffsetDateTime>,
}

impl FakeClock {
    pub fn new(start: OffsetDateTime) -> Self {
        Self {
            now: Mutex::new(start),
        }
    }

    pub fn advance(&self, by: Duration) {
        let mut g = lock(&self.now);
        *g += by;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> OffsetDateTime {
        *lock(&self.now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_advances() {
        let c = FakeClock::new(OffsetDateTime::UNIX_EPOCH);
        c.advance(Duration::minutes(5));
        assert_eq!(c.now().unix_timestamp(), 300);
    }
}
