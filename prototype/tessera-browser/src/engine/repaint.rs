//! Repaint scheduling shared between egui's repaint callback and the winit
//! event loop.
//!
//! egui invokes the callback installed by [`RepaintScheduler::request`] with a
//! delay whenever it needs another frame. Calls are event-driven: if neither
//! egui nor the engine asks for a repaint, the winit event loop stays blocked in
//! `ControlFlow::Wait` and the process is idle.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepaintAction {
    /// Nothing is pending; wait for the next window or user event.
    Idle,
    /// A repaint is due now (zero delay).
    Immediate,
    /// A repaint should happen at this instant; wait until then.
    WaitUntil(Instant),
}

#[derive(Default)]
struct Schedule {
    immediate: bool,
    deadline: Option<Instant>,
}

/// Thread-safe scheduler because egui's repaint callback is `Send + Sync`.
#[derive(Default)]
pub struct RepaintScheduler {
    schedule: Mutex<Schedule>,
}

impl RepaintScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, Schedule> {
        self.schedule
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Clear pending requests when a frame starts. The frame itself will
    /// register whatever future repaint it still needs.
    pub fn begin_frame(&self) {
        let mut schedule = self.lock();
        schedule.immediate = false;
        schedule.deadline = None;
    }

    /// Called from egui's request-repaint callback or tests.
    pub fn request(&self, delay: Duration) {
        let mut schedule = self.lock();
        if delay.is_zero() {
            schedule.immediate = true;
        } else {
            let deadline = Instant::now() + delay;
            schedule.deadline = Some(match schedule.deadline {
                Some(current) if current <= deadline => current,
                _ => deadline,
            });
        }
    }

    /// Inspect the pending request once the event loop is about to block.
    pub fn next_action(&self) -> RepaintAction {
        let mut schedule = self.lock();
        if schedule.immediate {
            schedule.immediate = false;
            return RepaintAction::Immediate;
        }
        match schedule.deadline {
            Some(deadline) if deadline <= Instant::now() => {
                schedule.deadline = None;
                RepaintAction::Immediate
            }
            Some(deadline) => RepaintAction::WaitUntil(deadline),
            None => RepaintAction::Idle,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_without_requests() {
        let scheduler = RepaintScheduler::new();
        assert_eq!(scheduler.next_action(), RepaintAction::Idle);
    }

    #[test]
    fn zero_delay_is_immediate_once() {
        let scheduler = RepaintScheduler::new();
        scheduler.request(Duration::ZERO);
        assert_eq!(scheduler.next_action(), RepaintAction::Immediate);
        assert_eq!(scheduler.next_action(), RepaintAction::Idle);
    }

    #[test]
    fn delayed_request_waits_until_deadline_then_fires() {
        let scheduler = RepaintScheduler::new();
        scheduler.request(Duration::from_millis(20));
        let first = scheduler.next_action();
        let RepaintAction::WaitUntil(deadline) = first else {
            panic!("expected a delayed repaint, got {first:?}");
        };
        // Asking again before the deadline keeps waiting for the same instant.
        assert_eq!(scheduler.next_action(), RepaintAction::WaitUntil(deadline));
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(scheduler.next_action(), RepaintAction::Immediate);
        assert_eq!(scheduler.next_action(), RepaintAction::Idle);
    }

    #[test]
    fn earliest_deadline_wins() {
        let scheduler = RepaintScheduler::new();
        let start = Instant::now();
        scheduler.request(Duration::from_secs(60));
        scheduler.request(Duration::from_secs(30));
        let RepaintAction::WaitUntil(deadline) = scheduler.next_action() else {
            panic!("expected delayed repaint");
        };
        assert!(deadline <= start + Duration::from_secs(31));
        assert!(deadline >= start + Duration::from_secs(29));
    }

    #[test]
    fn begin_frame_discards_old_requests() {
        let scheduler = RepaintScheduler::new();
        scheduler.request(Duration::ZERO);
        scheduler.request(Duration::from_secs(10));
        scheduler.begin_frame();
        assert_eq!(scheduler.next_action(), RepaintAction::Idle);
    }
}
