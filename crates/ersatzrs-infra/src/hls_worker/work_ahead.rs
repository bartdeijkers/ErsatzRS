//! Native HLS work-ahead admission, independent of the active transcode limit.

use std::sync::{LazyLock, Mutex, MutexGuard};

use tokio::time::Instant;

use super::HLS_ADMISSION_RETRY_INTERVAL;
use crate::transcode_capacity::ActiveTranscodeReservation;

pub(super) static SLOTS: LazyLock<Pool> = LazyLock::new(Pool::default);

#[derive(Default)]
pub(super) struct Pool(Mutex<Usage>);

#[derive(Default)]
struct Usage {
    active: i32,
    // At most one ticket per eligible worker while it prepares its first input.
    starts: Vec<Instant>,
}

impl Pool {
    fn usage(&self) -> MutexGuard<'_, Usage> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn available(&self, limit: i32) -> bool {
        self.usage().active < limit
    }

    /// Refills can use any spare slots beyond the ones needed by pending
    /// starts. Slow external lookups lose priority after one admission tick.
    pub(super) fn request(
        &self,
        limit: i32,
        first: bool,
    ) -> (Option<Reservation<'_>>, Option<Startup<'_>>) {
        if limit <= 0 {
            return (None, None);
        }
        let mut usage = self.usage();
        if first && usage.active >= limit {
            let until = Instant::now() + HLS_ADMISSION_RETRY_INTERVAL;
            usage.starts.push(until);
            return (
                None,
                Some(Startup {
                    pool: self,
                    limit,
                    until,
                }),
            );
        }
        let protected = if first || usage.starts.is_empty() {
            0
        } else {
            let now = Instant::now();
            let pending = usage.starts.iter().filter(|end| **end > now).count();
            i32::try_from(pending).unwrap_or(i32::MAX)
        };
        (self.reserve(&mut usage, limit - protected), None)
    }

    fn reserve<'a>(&'a self, usage: &mut Usage, limit: i32) -> Option<Reservation<'a>> {
        if usage.active >= limit {
            return None;
        }
        usage.active += 1;
        Some(Reservation(self))
    }
}

pub(super) struct Reservation<'a>(&'a Pool);

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        self.0.usage().active -= 1;
    }
}

pub(super) struct Startup<'a> {
    pool: &'a Pool,
    limit: i32,
    until: Instant,
}

impl<'a> Startup<'a> {
    /// Retry exactly once after the ordinary input and profile reads. No
    /// timer, waiting on another worker, or restarting a paced encoder.
    pub(super) fn claim(self, active: &ActiveTranscodeReservation) -> Option<Reservation<'a>> {
        // A slow input lookup may outlive the configuration snapshot that
        // granted priority. Do not retry an expired limit on a later launch.
        if Instant::now() >= self.until {
            return None;
        }
        let reservation = self.pool.reserve(&mut self.pool.usage(), self.limit)?;
        active.try_accelerate_hls_start().then_some(reservation)
    }
}

impl Drop for Startup<'_> {
    fn drop(&mut self) {
        let mut usage = self.pool.usage();
        if let Some(position) = usage.starts.iter().position(|end| *end == self.until) {
            usage.starts.swap_remove(position);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcode_capacity::{
        active_transcode_snapshot, active_transcode_test_guard_for_tests,
        promote_hls_transcode_to_realtime, request_active_transcode_reclaim,
        reset_active_transcode_state_for_tests, try_reserve_active_transcode, ActiveTranscodeKind,
        ActiveTranscodeReclaimHandle, ActiveTranscodeReclaimReason, ActiveTranscodeSlot,
    };
    use std::sync::atomic::{AtomicI64, AtomicU64};
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::sync::Notify;

    fn admitted_start() -> ActiveTranscodeReservation {
        let slot = ActiveTranscodeSlot::new_hls(
            "cold",
            ActiveTranscodeKind::HlsRealtime,
            Arc::new(AtomicI64::new(ersatzrs_time::Utc::now().timestamp_millis())),
            ActiveTranscodeReclaimHandle::new(
                Arc::new(Notify::new()),
                Arc::new(AtomicU64::new(0)),
                Arc::new(AtomicI64::new(0)),
                true,
            ),
        );
        try_reserve_active_transcode(1, slot).unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn release_during_input_setup_goes_to_start_before_refill() {
        let pool = Pool::default();
        let _first = pool.request(2, true).0.unwrap();
        let second = pool.request(2, true).0.unwrap();
        let (early, pending) = pool.request(2, true);
        // The original one-shot decision committed this launch to realtime.
        assert!(early.is_none());
        let start = Instant::now();
        tokio::time::advance(Duration::from_millis(20)).await;
        drop(second);
        assert!(matches!(pool.request(2, false), (None, None)));

        let _guard = active_transcode_test_guard_for_tests();
        reset_active_transcode_state_for_tests();
        let active = admitted_start();
        let accelerated = pending.unwrap().claim(&active).unwrap();
        assert_eq!(start.elapsed(), Duration::from_millis(20));
        assert_eq!(active_transcode_snapshot(1).active, 1);
        assert!(!pool.available(2));
        let reclaim = request_active_transcode_reclaim(
            "other",
            Duration::from_secs(30),
            Duration::from_secs(25),
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(reclaim.reason, ActiveTranscodeReclaimReason::WorkAhead);
        assert_eq!(reclaim.slot_id, active.slot_id());
        assert!(promote_hls_transcode_to_realtime(active.slot_id()));
        drop(accelerated);
        assert!(pool.available(2));
    }

    #[tokio::test(start_paused = true)]
    async fn setup_without_release_never_waits_or_overbooks() {
        let pool = Pool::default();
        let _busy = pool.request(1, true).0.unwrap();
        let _guard = active_transcode_test_guard_for_tests();
        reset_active_transcode_state_for_tests();
        let active = admitted_start();
        let start = Instant::now();
        assert!(pool.request(1, true).1.unwrap().claim(&active).is_none());
        assert_eq!(start.elapsed(), Duration::ZERO);
        assert!(!pool.available(1));
        assert!(!promote_hls_transcode_to_realtime(active.slot_id()));
    }

    #[tokio::test(start_paused = true)]
    async fn cancelled_or_slow_starts_do_not_block_refills() {
        let pool = Pool::default();
        let a = pool.request(2, true).0.unwrap();
        let b = pool.request(2, true).0.unwrap();
        let pending = pool.request(2, true).1.unwrap();
        let slow = pool.request(2, true).1.unwrap();
        drop((a, b));
        assert!(pool.request(2, false).0.is_none());
        drop(pending);
        let _refill = pool.request(2, false).0.unwrap();
        assert!(pool.request(2, false).0.is_none());
        tokio::time::advance(HLS_ADMISSION_RETRY_INTERVAL).await;
        let _next = pool.request(2, false).0.unwrap();
        drop(slow);
        assert!(!pool.available(2));
    }

    #[tokio::test(start_paused = true)]
    async fn expired_start_does_not_claim_a_stale_limit_after_slow_setup() {
        let pool = Pool::default();
        let _still_running = pool.request(2, true).0.unwrap();
        let second = pool.request(2, true).0.unwrap();
        let pending = pool.request(2, true).1.unwrap();
        tokio::time::advance(HLS_ADMISSION_RETRY_INTERVAL).await;
        drop(second);
        let _guard = active_transcode_test_guard_for_tests();
        reset_active_transcode_state_for_tests();
        let active = admitted_start();
        assert!(pending.claim(&active).is_none());
        assert!(!pool.available(1));
        assert!(pool.available(2));
        assert!(!promote_hls_transcode_to_realtime(active.slot_id()));
    }

    #[test]
    fn pending_reclaim_prevents_late_acceleration_and_releases_the_slot() {
        let pool = Pool::default();
        let busy = pool.request(1, true).0.unwrap();
        let pending = pool.request(1, true).1.unwrap();
        drop(busy);
        let _guard = active_transcode_test_guard_for_tests();
        reset_active_transcode_state_for_tests();
        let active = admitted_start();
        let reclaim = request_active_transcode_reclaim(
            "other",
            Duration::ZERO,
            Duration::ZERO,
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(reclaim.slot_id, active.slot_id());
        assert!(pending.claim(&active).is_none());
        assert!(pool.request(1, false).0.is_some());
        assert_eq!(active_transcode_snapshot(1).active, 1);
    }
}
