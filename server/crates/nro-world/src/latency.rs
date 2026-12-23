use std::time::Duration;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DurationHistogram {
    pub samples: u64,
    pub maximum: Duration,
    buckets: [u64; 32],
}

impl DurationHistogram {
    pub(crate) fn observe(&mut self, duration: Duration) {
        let micros = u64::try_from(duration.as_nanos().div_ceil(1_000))
            .unwrap_or(u64::MAX)
            .max(1);
        let bucket = (u64::BITS - micros.saturating_sub(1).leading_zeros()).min(31) as usize;
        self.buckets[bucket] = self.buckets[bucket].saturating_add(1);
        self.samples = self.samples.saturating_add(1);
        self.maximum = self.maximum.max(duration);
    }

    #[must_use]
    pub fn percentile_upper_bound(&self, percentile: u8) -> Duration {
        if self.samples == 0 {
            return Duration::ZERO;
        }
        let rank = u128::from(self.samples)
            .saturating_mul(u128::from(percentile.clamp(1, 100)))
            .div_ceil(100);
        let mut cumulative = 0_u128;
        for (bucket, count) in self.buckets.iter().enumerate() {
            cumulative = cumulative.saturating_add(u128::from(*count));
            if cumulative >= rank {
                return if bucket == self.buckets.len() - 1 {
                    self.maximum
                } else {
                    Duration::from_micros(1_u64 << bucket).min(self.maximum)
                };
            }
        }
        self.maximum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_reports_bounded_percentiles_without_retaining_samples() {
        let mut histogram = DurationHistogram::default();
        assert_eq!(histogram.percentile_upper_bound(99), Duration::ZERO);
        for micros in 1..=100 {
            histogram.observe(Duration::from_micros(micros));
        }
        assert_eq!(histogram.samples, 100);
        assert_eq!(
            histogram.percentile_upper_bound(50),
            Duration::from_micros(64)
        );
        assert_eq!(
            histogram.percentile_upper_bound(99),
            Duration::from_micros(100)
        );
        histogram.observe(Duration::MAX);
        assert_eq!(histogram.percentile_upper_bound(100), Duration::MAX);
    }
}
