//! A cold native worker can be abandoned only until its first consumer.
//! Each worker owns a separate instance, even on a quick return to a channel.
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::Notify;

#[derive(Debug)]
enum State {
    Starting(usize),
    InUse,
    Draining,
}

/// Tracks only masters waiting for a newly published, stop-on-disconnect worker.
/// A successful master, segment or shared consumer irrevocably hands ownership
/// to the normal session idle policy.
pub struct StartupDemand {
    state: Mutex<State>,
    cancel: Arc<Notify>,
}

/// Dropping the last pending request asks the worker to reap its own process.
/// Capacity and directory ownership stay with it through cleanup.
#[must_use]
pub struct StartupWaiter(Arc<StartupDemand>);

impl StartupDemand {
    /// Use the same cancellation signal as a normal channel stop.
    #[must_use]
    pub fn new(cancel: Arc<Notify>) -> Self {
        Self {
            state: Mutex::new(State::Starting(0)),
            cancel,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Join this generation, or return None if its last viewer already left.
    pub fn join(self: &Arc<Self>) -> Option<StartupWaiter> {
        match &mut *self.state() {
            State::Starting(count) => *count += 1,
            State::InUse => {}
            State::Draining => return None,
        }
        Some(StartupWaiter(self.clone()))
    }

    /// Claim the session for normal use unless its shutdown has already begun.
    pub fn retain(&self) -> bool {
        let mut state = self.state();
        if matches!(*state, State::Draining) {
            return false;
        }
        *state = State::InUse;
        true
    }

    /// A generation being reaped must not be used by a new master request.
    #[must_use]
    pub fn draining(&self) -> bool {
        matches!(*self.state(), State::Draining)
    }
}

impl Drop for StartupWaiter {
    fn drop(&mut self) {
        let mut state = self.0.state();
        if let State::Starting(count) = &mut *state {
            *count -= 1;
            if *count == 0 {
                *state = State::Draining;
                self.0.cancel.notify_one();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn last_startup_waiter_drains_only_its_unclaimed_generation() {
        let cancel = Arc::new(Notify::new());
        let demand = Arc::new(StartupDemand::new(cancel.clone()));
        let first = demand.join().unwrap();
        let other = demand.join().unwrap();
        drop(first);
        assert!(!demand.draining());
        drop(other);
        assert!(demand.draining());
        assert!(demand.join().is_none());
        assert!(!demand.retain());
        cancel.notified().await;
    }

    #[test]
    fn published_startup_survives_all_waiters_leaving() {
        let demand = Arc::new(StartupDemand::new(Arc::new(Notify::new())));
        let waiter = demand.join().unwrap();
        assert!(demand.retain());
        drop(waiter);
        drop(demand.join().unwrap());
        assert!(!demand.draining());
    }
}
