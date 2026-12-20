use crate::models::StopCondition;

#[derive(Debug, Clone)]
pub struct LimitTracker {
    condition: StopCondition,
    start_ms: u64,
    ops: u64,
}

impl LimitTracker {
    pub fn new(condition: StopCondition, start_ms: u64) -> Self {
        Self {
            condition,
            start_ms,
            ops: 0,
        }
    }

    pub fn record_op(&mut self) {
        self.ops = self.ops.saturating_add(1);
    }

    pub fn ops(&self) -> u64 {
        self.ops
    }

    pub fn is_reached(&self, now_ms: u64) -> bool {
        match self.condition {
            StopCondition::Unlimited => false,
            StopCondition::ClickCount(max) => self.ops >= max.max(1),
            StopCondition::DurationSecs(secs) => {
                let elapsed = now_ms.saturating_sub(self.start_ms);
                elapsed >= secs.max(1).saturating_mul(1000)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlimited_never_reaches_limit() {
        let mut tracker = LimitTracker::new(StopCondition::Unlimited, 0);
        for _ in 0..1000 {
            tracker.record_op();
        }
        assert!(!tracker.is_reached(999_999_999));
    }

    #[test]
    fn click_count_stops_at_exact_limit() {
        let mut tracker = LimitTracker::new(StopCondition::ClickCount(3), 100);
        assert!(!tracker.is_reached(100));
        tracker.record_op();
        tracker.record_op();
        assert!(!tracker.is_reached(200));
        tracker.record_op();
        assert!(tracker.is_reached(200));
    }

    #[test]
    fn duration_stops_at_exact_elapsed_ms() {
        let tracker = LimitTracker::new(StopCondition::DurationSecs(5), 1000);
        assert!(!tracker.is_reached(5999));
        assert!(tracker.is_reached(6000));
    }
}
