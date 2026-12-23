use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::Instant;

/// Wall-clock duration since 1970-01-01 UTC, independent of game timers.
#[cfg(not(target_arch = "wasm32"))]
pub fn unix_time() -> Duration {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
pub fn unix_time() -> Duration {
    Duration::try_from_secs_f64(macroquad::miniquad::date::now()).unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::{
        cell::Cell,
        ops::{Add, AddAssign, Sub, SubAssign},
        time::Duration,
    };

    thread_local! {
        static LAST_READING: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    }

    #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
    pub struct Instant(Duration);

    impl Instant {
        pub fn now() -> Self {
            // Miniquad uses Date.now() in the browser. Clamp backwards adjustments.
            let reading = super::unix_time();
            Self(LAST_READING.with(|last| {
                let current = reading.max(last.get());
                last.set(current);
                current
            }))
        }

        pub fn elapsed(&self) -> Duration {
            Self::now().duration_since(*self)
        }

        pub fn duration_since(&self, earlier: Self) -> Duration {
            self.saturating_duration_since(earlier)
        }

        pub fn saturating_duration_since(&self, earlier: Self) -> Duration {
            self.0.saturating_sub(earlier.0)
        }

        pub fn checked_add(&self, duration: Duration) -> Option<Self> {
            self.0.checked_add(duration).map(Self)
        }

        pub fn checked_sub(&self, duration: Duration) -> Option<Self> {
            self.0.checked_sub(duration).map(Self)
        }
    }

    impl Add<Duration> for Instant {
        type Output = Self;

        fn add(self, duration: Duration) -> Self {
            self.checked_add(duration)
                .expect("instant addition overflowed")
        }
    }

    impl AddAssign<Duration> for Instant {
        fn add_assign(&mut self, duration: Duration) {
            *self = *self + duration;
        }
    }

    impl Sub<Duration> for Instant {
        type Output = Self;

        fn sub(self, duration: Duration) -> Self {
            self.checked_sub(duration)
                .expect("instant subtraction overflowed")
        }
    }

    impl SubAssign<Duration> for Instant {
        fn sub_assign(&mut self, duration: Duration) {
            *self = *self - duration;
        }
    }

    impl Sub<Self> for Instant {
        type Output = Duration;

        fn sub(self, earlier: Self) -> Duration {
            self.duration_since(earlier)
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use browser::Instant;
