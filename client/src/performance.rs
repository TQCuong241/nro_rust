use std::fmt;

pub struct FrameProfiler {
    warmup_left: usize,
    target_frames: usize,
    frame_ms: Vec<f64>,
    update_draw_ms: Vec<f64>,
}

impl FrameProfiler {
    pub fn new(warmup_frames: usize, sample_frames: usize) -> Self {
        Self {
            warmup_left: warmup_frames,
            target_frames: sample_frames.max(1),
            frame_ms: Vec::with_capacity(sample_frames.max(1)),
            update_draw_ms: Vec::with_capacity(sample_frames.max(1)),
        }
    }

    pub fn record(&mut self, frame_seconds: f64, update_draw_seconds: f64) -> bool {
        if self.warmup_left > 0 {
            self.warmup_left -= 1;
            return false;
        }
        if !frame_seconds.is_finite()
            || frame_seconds <= 0.0
            || !update_draw_seconds.is_finite()
            || update_draw_seconds < 0.0
        {
            return false;
        }
        if self.frame_ms.len() < self.target_frames {
            self.frame_ms.push(frame_seconds * 1000.0);
            self.update_draw_ms.push(update_draw_seconds * 1000.0);
        }
        self.frame_ms.len() == self.target_frames
    }

    pub fn report(&self) -> Option<FrameReport> {
        if self.frame_ms.is_empty() {
            return None;
        }
        let mut sorted = self.frame_ms.clone();
        sorted.sort_by(f64::total_cmp);
        let elapsed_ms: f64 = sorted.iter().sum();
        let percentile = |fraction: f64| {
            let rank = (sorted.len() as f64 * fraction).ceil() as usize;
            sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
        };
        Some(FrameReport {
            frames: sorted.len(),
            elapsed_seconds: elapsed_ms / 1000.0,
            average_fps: sorted.len() as f64 * 1000.0 / elapsed_ms,
            p50_ms: percentile(0.50),
            p95_ms: percentile(0.95),
            p99_ms: percentile(0.99),
            max_ms: sorted[sorted.len() - 1],
            update_draw_mean_ms: self.update_draw_ms.iter().sum::<f64>() / sorted.len() as f64,
            over_33_ms: sorted
                .iter()
                .filter(|duration| **duration > 1000.0 / 30.0)
                .count(),
        })
    }
}

#[derive(Debug)]
pub struct FrameReport {
    pub frames: usize,
    pub elapsed_seconds: f64,
    pub average_fps: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    pub update_draw_mean_ms: f64,
    pub over_33_ms: usize,
}

impl fmt::Display for FrameReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(formatter, "measured_frames={}", self.frames)?;
        writeln!(formatter, "elapsed_seconds={:.3}", self.elapsed_seconds)?;
        writeln!(formatter, "average_fps={:.2}", self.average_fps)?;
        writeln!(formatter, "frame_p50_ms={:.3}", self.p50_ms)?;
        writeln!(formatter, "frame_p95_ms={:.3}", self.p95_ms)?;
        writeln!(formatter, "frame_p99_ms={:.3}", self.p99_ms)?;
        writeln!(formatter, "frame_max_ms={:.3}", self.max_ms)?;
        writeln!(
            formatter,
            "update_draw_mean_ms={:.3}",
            self.update_draw_mean_ms
        )?;
        writeln!(formatter, "frames_over_33ms={}", self.over_33_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_warmup_and_invalid_samples() {
        let mut profiler = FrameProfiler::new(2, 2);
        assert!(!profiler.record(0.5, 0.1));
        assert!(!profiler.record(0.5, 0.1));
        assert!(!profiler.record(f64::NAN, 0.001));
        assert!(!profiler.record(0.0, 0.001));
        assert!(profiler.report().is_none());
        assert!(!profiler.record(0.01, 0.002));
        assert!(profiler.record(0.03, 0.004));
        let report = profiler.report().unwrap();
        assert_eq!(report.frames, 2);
        assert!((report.average_fps - 50.0).abs() < 0.001);
        assert!((report.update_draw_mean_ms - 3.0).abs() < 0.001);
    }

    #[test]
    fn reports_nearest_rank_percentiles_and_slow_frames() {
        let mut profiler = FrameProfiler::new(0, 100);
        for milliseconds in 1..=100 {
            profiler.record(f64::from(milliseconds) / 1000.0, 0.001);
        }
        let report = profiler.report().unwrap();
        assert_eq!(report.p50_ms, 50.0);
        assert_eq!(report.p95_ms, 95.0);
        assert_eq!(report.p99_ms, 99.0);
        assert_eq!(report.over_33_ms, 67);
    }
}
