use std::collections::VecDeque;

const DEFAULT_WINDOW_CAPACITY: usize = 60;
const FPS_HISTORY_CAPACITY: usize = 48;
const MIN_DT_SEC: f32 = 0.0005;
const MAX_DT_SEC: f32 = 0.5;

/// Snapshot of rolling frame timing metrics modeled after `updatePerfHud`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TelemetrySnapshot {
    pub fps: u32,
    pub frame_ms: f32,
    pub low_1_fps: u32,
    pub sample_count: usize,
}

/// Fixed-capacity ring buffer of frame deltas for FPS, avg frameMs, 1% low FPS, and sparkline history.
#[derive(Clone, Debug)]
pub struct FrameTelemetry {
    capacity: usize,
    deltas: VecDeque<f32>,
    fps_history: VecDeque<u32>,
}

impl Default for FrameTelemetry {
    fn default() -> Self {
        Self::new(DEFAULT_WINDOW_CAPACITY)
    }
}

impl FrameTelemetry {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            capacity: cap,
            deltas: VecDeque::with_capacity(cap),
            fps_history: VecDeque::with_capacity(FPS_HISTORY_CAPACITY),
        }
    }

    /// Appends a sampled FPS point for the HUD sparkline (capped at 48 entries).
    pub fn push_fps_sample(&mut self, fps: u32) {
        if self.fps_history.len() == FPS_HISTORY_CAPACITY {
            self.fps_history.pop_front();
        }
        self.fps_history.push_back(fps);
    }

    /// Returns the rolling FPS sparkline history oldest-to-newest.
    #[must_use]
    pub fn fps_history(&self) -> Vec<u32> {
        self.fps_history.iter().copied().collect()
    }

    /// Records a frame delta in seconds, ignoring invalid/paused intervals (`<= 0` or `>= 0.5s`).
    pub fn push_dt(&mut self, dt_sec: f32) {
        if dt_sec.is_finite() && dt_sec > 0.0 && dt_sec < MAX_DT_SEC {
            if self.deltas.len() == self.capacity {
                self.deltas.pop_front();
            }
            self.deltas.push_back(dt_sec);
        }
    }

    #[must_use]
    pub fn snapshot(&self) -> TelemetrySnapshot {
        let count = self.deltas.len();
        if count == 0 {
            return TelemetrySnapshot::default();
        }
        let sum: f32 = self.deltas.iter().copied().sum();
        let avg_dt = sum / count as f32;
        let fps = (1.0 / avg_dt.max(MIN_DT_SEC)).round().max(0.0) as u32;
        let frame_ms = (avg_dt * 10000.0).round() / 10.0;

        let mut sorted: Vec<f32> = self.deltas.iter().copied().collect();
        sorted.sort_by(|a, b| b.total_cmp(a));
        let low_idx = ((count as f32 * 0.01).floor() as usize).min(count - 1);
        let low_1_dt = sorted[low_idx];
        let low_1_fps = (1.0 / low_1_dt.max(MIN_DT_SEC)).round().max(0.0) as u32;

        TelemetrySnapshot {
            fps,
            frame_ms,
            low_1_fps,
            sample_count: count,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_tracks_steady_60_fps() {
        let mut t = FrameTelemetry::default();
        for _ in 0..60 {
            t.push_dt(1.0 / 60.0);
        }
        let snap = t.snapshot();
        assert_eq!(snap.sample_count, 60);
        assert_eq!(snap.fps, 60);
        assert_eq!(snap.low_1_fps, 60);
        assert!((snap.frame_ms - 16.7).abs() < 0.2);
    }

    #[test]
    fn telemetry_captures_1_percent_low_spike_and_ignores_outliers() {
        let mut t = FrameTelemetry::new(60);
        t.push_dt(0.0);
        t.push_dt(-0.1);
        t.push_dt(2.0);
        t.push_dt(f32::NAN);
        assert_eq!(t.snapshot().sample_count, 0);

        for _ in 0..59 {
            t.push_dt(1.0 / 60.0);
        }
        t.push_dt(1.0 / 20.0);
        let snap = t.snapshot();
        assert_eq!(snap.sample_count, 60);
        assert_eq!(snap.low_1_fps, 20);
        assert!(snap.fps > snap.low_1_fps);
    }

    #[test]
    fn telemetry_rolls_over_at_capacity() {
        let mut t = FrameTelemetry::new(4);
        t.push_dt(0.1);
        for _ in 0..4 {
            t.push_dt(0.01);
        }
        let snap = t.snapshot();
        assert_eq!(snap.sample_count, 4);
        assert_eq!(snap.fps, 100);
        assert_eq!(snap.low_1_fps, 100);
    }

    #[test]
    fn fps_history_rolls_over_at_48_samples() {
        let mut t = FrameTelemetry::default();
        for i in 1..=60 {
            t.push_fps_sample(i);
        }
        let hist = t.fps_history();
        assert_eq!(hist.len(), 48);
        assert_eq!(hist.first().copied(), Some(13));
        assert_eq!(hist.last().copied(), Some(60));
    }
}
