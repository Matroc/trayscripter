//! How many runs are in flight, and what waits for a slot.
//!
//! Every plugin with an interval comes due at once after a start-up or a
//! laptop wake. Letting them all spawn together would put a hundred shells on
//! a machine at the same moment, so runs are admitted up to [`MAX_RUNS`] and
//! the rest wait in order. A queued run keeps the sequence it was admitted
//! with, so its result is still recognised when it finally runs.

use std::collections::VecDeque;

use crate::plugin::PluginId;

/// Runs allowed at the same time.
pub const MAX_RUNS: usize = 4;

/// The runs in flight and the ones waiting for a slot, in submission order.
#[derive(Debug, Default)]
pub struct Supervisor {
    running: usize,
    queue: VecDeque<(PluginId, u64)>,
}

impl Supervisor {
    /// Admit a run: `true` when it may start now, `false` when it was queued.
    pub fn submit(&mut self, id: PluginId, seq: u64) -> bool {
        if self.running < MAX_RUNS {
            self.running += 1;
            return true;
        }
        self.queue.push_back((id, seq));
        false
    }

    /// A run finished: the next queued one, if any, may start.
    ///
    /// Returns the plugin and the sequence it was queued under; the caller
    /// starts it. The slot is handed over rather than freed and re-taken, so
    /// the limit holds even when two results land in the same tick.
    pub fn finished(&mut self) -> Option<(PluginId, u64)> {
        self.running = self.running.saturating_sub(1);
        if self.running >= MAX_RUNS {
            return None;
        }
        let next = self.queue.pop_front()?;
        self.running += 1;
        Some(next)
    }

    /// Drop a plugin's queued run — it was cancelled, disabled or removed — and
    /// answer the sequence it had been given.
    pub fn forget(&mut self, id: &PluginId) -> Option<u64> {
        let position = self.queue.iter().position(|(queued, _)| queued == id)?;
        self.queue.remove(position).map(|(_, seq)| seq)
    }

    /// The sequence a plugin's run is queued under, when it is waiting.
    pub fn queued(&self, id: &PluginId) -> Option<u64> {
        self.queue
            .iter()
            .find(|(queued, _)| queued == id)
            .map(|(_, seq)| *seq)
    }

    /// Runs in flight, for a log line or a test.
    pub fn running(&self) -> usize {
        self.running
    }

    /// Runs waiting for a slot.
    pub fn waiting(&self) -> usize {
        self.queue.len()
    }
}

#[cfg(test)]
mod tests {
    use super::{Supervisor, MAX_RUNS};
    use crate::plugin::PluginId;

    fn id(name: &str) -> PluginId {
        PluginId::ephemeral(name)
    }

    #[test]
    fn runs_are_admitted_up_to_the_limit_and_queued_beyond_it() {
        let mut supervisor = Supervisor::default();
        for index in 0..MAX_RUNS {
            assert!(supervisor.submit(id(&format!("p{index}")), index as u64));
        }
        assert_eq!(supervisor.running(), MAX_RUNS);
        assert!(!supervisor.submit(id("later"), 99));
        assert_eq!(supervisor.waiting(), 1);
        assert_eq!(supervisor.queued(&id("later")), Some(99));
    }

    #[test]
    fn a_finished_run_hands_its_slot_to_the_next_queued_one() {
        let mut supervisor = Supervisor::default();
        for index in 0..MAX_RUNS {
            supervisor.submit(id(&format!("p{index}")), index as u64);
        }
        supervisor.submit(id("first"), 10);
        supervisor.submit(id("second"), 11);
        assert_eq!(supervisor.finished(), Some((id("first"), 10)));
        assert_eq!(supervisor.running(), MAX_RUNS);
        assert_eq!(supervisor.finished(), Some((id("second"), 11)));
        assert_eq!(supervisor.finished(), None);
        // Six runs were admitted in all and three have finished: three slots
        // are still held.
        assert_eq!(supervisor.running(), 3);
    }

    #[test]
    fn a_cancelled_plugin_leaves_the_queue() {
        let mut supervisor = Supervisor::default();
        for index in 0..MAX_RUNS {
            supervisor.submit(id(&format!("p{index}")), index as u64);
        }
        supervisor.submit(id("doomed"), 7);
        assert_eq!(supervisor.forget(&id("doomed")), Some(7));
        assert_eq!(supervisor.forget(&id("doomed")), None);
        assert_eq!(supervisor.waiting(), 0);
    }
}
