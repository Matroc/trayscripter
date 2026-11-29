//! How many runs are in flight, and what waits for a slot.
//!
//! Every plugin with an interval comes due at once after a start-up or a
//! laptop wake. Letting them all spawn together would put a hundred shells on
//! a machine at the same moment, so runs are admitted up to [`MAX_RUNS`] and
//! the rest wait in order.
//!
//! A run holds its slot by identity — `(plugin, sequence)` — not by a counter:
//! a run that is superseded or cancelled still delivers a completion, and that
//! completion has to free *its own* slot even though it is no longer the run in
//! flight. A counter cannot tell which slot that was, and a missed release
//! leaves the queue waiting forever.

use std::collections::VecDeque;

use crate::plugin::PluginId;
use crate::scheduler::RefreshReason;

/// Runs allowed at the same time.
pub const MAX_RUNS: usize = 4;

/// The runs in flight and the ones waiting for a slot, in submission order.
#[derive(Debug, Default)]
pub struct Supervisor {
    /// Every admitted run that has not finished. Each entry holds one slot.
    running: Vec<(PluginId, u64)>,
    /// Queued runs, with the reason they were admitted under: a run that waits
    /// for a slot must launch with the reason it was asked for, not with the
    /// previous run's.
    queue: VecDeque<(PluginId, u64, RefreshReason)>,
}

impl Supervisor {
    /// Admit a run: `true` when it may start now, `false` when it was queued.
    pub fn submit(&mut self, id: PluginId, seq: u64, reason: RefreshReason) -> bool {
        if self.running.len() < MAX_RUNS {
            self.running.push((id, seq));
            return true;
        }
        self.queue.push_back((id, seq, reason));
        false
    }

    /// A run finished: free *its* slot. A sequence that is not in flight — one
    /// already released, or one cancelled before it ever started — changes
    /// nothing, so a double completion cannot free a slot it does not hold.
    pub fn release(&mut self, id: &PluginId, seq: u64) -> bool {
        let before = self.running.len();
        self.running
            .retain(|(running, running_seq)| !(running == id && *running_seq == seq));
        self.running.len() != before
    }

    /// Free every slot: every run was cancelled and none will report again.
    /// The queue is kept — a cancelled run does not cancel what is scheduled.
    pub fn release_all(&mut self) -> usize {
        let freed = self.running.len();
        self.running.clear();
        freed
    }

    /// Free every slot a plugin holds: its run was cancelled, disabled or
    /// removed, so no completion is coming for it.
    pub fn release_plugin(&mut self, id: &PluginId) -> usize {
        let before = self.running.len();
        self.running.retain(|(running, _)| running != id);
        self.forget(id);
        before - self.running.len()
    }

    /// The next queued run, admitted now, or `None` when no slot is free.
    ///
    /// The slot is handed over rather than freed and re-taken, so the limit
    /// holds even when two completions land in the same tick.
    pub fn take_queued(&mut self) -> Option<(PluginId, u64, RefreshReason)> {
        if self.running.len() >= MAX_RUNS {
            return None;
        }
        let (id, seq, reason) = self.queue.pop_front()?;
        self.running.push((id.clone(), seq));
        Some((id, seq, reason))
    }

    /// Drop a plugin's queued run — it was cancelled, disabled or removed — and
    /// answer the sequence it had been given.
    pub fn forget(&mut self, id: &PluginId) -> Option<u64> {
        let position = self.queue.iter().position(|(queued, _, _)| queued == id)?;
        self.queue.remove(position).map(|(_, seq, _)| seq)
    }

    /// The sequence a plugin's run is queued under, when it is waiting.
    pub fn queued(&self, id: &PluginId) -> Option<u64> {
        self.queue
            .iter()
            .find(|(queued, _, _)| queued == id)
            .map(|(_, seq, _)| *seq)
    }

    /// Runs in flight, for a log line or a test.
    pub fn running(&self) -> usize {
        self.running.len()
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
    use crate::scheduler::RefreshReason;

    fn id(name: &str) -> PluginId {
        PluginId::ephemeral(name)
    }

    fn submit(supervisor: &mut Supervisor, name: &str, seq: u64) -> bool {
        supervisor.submit(id(name), seq, RefreshReason::Manual)
    }

    #[test]
    fn runs_are_admitted_up_to_the_limit_and_queued_beyond_it() {
        let mut supervisor = Supervisor::default();
        for index in 0..MAX_RUNS {
            assert!(submit(&mut supervisor, &format!("p{index}"), index as u64));
        }
        assert_eq!(supervisor.running(), MAX_RUNS);
        assert!(!submit(&mut supervisor, "later", 99));
        assert_eq!(supervisor.waiting(), 1);
        assert_eq!(supervisor.queued(&id("later")), Some(99));
    }

    #[test]
    fn a_finished_run_hands_its_slot_to_the_next_queued_one() {
        let mut supervisor = Supervisor::default();
        for index in 0..MAX_RUNS {
            submit(&mut supervisor, &format!("p{index}"), index as u64);
        }
        submit(&mut supervisor, "first", 10);
        submit(&mut supervisor, "second", 11);
        assert!(supervisor.release(&id("p0"), 0));
        let (next, seq, reason) = supervisor.take_queued().expect("a slot is free");
        assert_eq!(
            (next, seq, reason),
            (id("first"), 10, RefreshReason::Manual)
        );
        assert_eq!(supervisor.running(), MAX_RUNS);
        assert!(supervisor.release(&id("p1"), 1));
        let (next, seq, _) = supervisor.take_queued().expect("a slot is free");
        assert_eq!((next, seq), (id("second"), 11));
        assert_eq!(supervisor.take_queued(), None);
        assert_eq!(supervisor.waiting(), 0);
        // Each release handed its slot straight to the next queued run, so the
        // cap is exactly full again.
        assert_eq!(supervisor.running(), MAX_RUNS);
    }

    /// The bug this module exists for: a run superseded by a newer one still
    /// delivers a completion, and that completion must free its own slot. With
    /// a bare counter it freed nothing, and four superseded runs left every
    /// later submission queued forever.
    #[test]
    fn a_superseded_run_frees_its_own_slot() {
        let mut supervisor = Supervisor::default();
        for index in 0..MAX_RUNS {
            submit(&mut supervisor, "same", index as u64);
        }
        // The same plugin is refreshed again: the first sequence is superseded,
        // and both completions arrive.
        assert!(supervisor.release(&id("same"), 0));
        assert!(supervisor.release(&id("same"), 1));
        assert_eq!(supervisor.running(), 2);
        // The slots are usable again.
        assert!(submit(&mut supervisor, "next", 7));
        assert!(submit(&mut supervisor, "after", 8));
    }

    #[test]
    fn a_completion_that_holds_no_slot_frees_none() {
        let mut supervisor = Supervisor::default();
        assert!(submit(&mut supervisor, "once", 1));
        assert!(supervisor.release(&id("once"), 1));
        assert!(!supervisor.release(&id("once"), 1));
        // A late sequence for a run that never started does not free a slot.
        assert!(!supervisor.release(&id("once"), 2));
        assert_eq!(supervisor.running(), 0);
    }

    #[test]
    fn cancelling_a_plugin_frees_its_slots_and_queued_run() {
        let mut supervisor = Supervisor::default();
        for index in 0..MAX_RUNS {
            submit(&mut supervisor, &format!("p{index}"), index as u64);
        }
        submit(&mut supervisor, "doomed", 7);
        assert_eq!(supervisor.forget(&id("doomed")), Some(7));
        assert_eq!(supervisor.forget(&id("doomed")), None);
        assert_eq!(supervisor.waiting(), 0);
        assert_eq!(supervisor.release_plugin(&id("p0")), 1);
        assert_eq!(supervisor.release_plugin(&id("p0")), 0);
        assert_eq!(supervisor.running(), MAX_RUNS - 1);
    }

    #[test]
    fn a_queued_run_keeps_the_reason_it_was_asked_for() {
        let mut supervisor = Supervisor::default();
        for index in 0..MAX_RUNS {
            submit(&mut supervisor, &format!("p{index}"), index as u64);
        }
        supervisor.submit(id("later"), 99, RefreshReason::FirstLaunch);
        supervisor.release(&id("p0"), 0);
        let (_, _, reason) = supervisor.take_queued().expect("a slot is free");
        assert_eq!(reason, RefreshReason::FirstLaunch);
    }
}
