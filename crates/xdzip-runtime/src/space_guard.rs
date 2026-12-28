//! Probe the filesystem holding both private staging and final output.
//! A successful estimate is never a reservation. Actual write errors remain authoritative.
use crate::extraction::{Control, Snapshot, Status};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct SpaceGuard {
    credit: u64,
    checked: Option<Instant>,
}
impl SpaceGuard {
    pub(crate) fn before(
        &mut self,
        bytes: u64,
        mut available: impl FnMut() -> Option<u64>,
        control: &Control,
        stats: &mut Snapshot,
        publish: &mut dyn FnMut(Snapshot),
    ) -> Result<(), &'static str> {
        if bytes <= self.credit
            && self
                .checked
                .is_some_and(|last| last.elapsed() < Duration::from_secs(1))
        {
            self.credit -= bytes;
            return Ok(());
        }
        loop {
            control.cancel.check().map_err(|_| "cancelled")?;
            let free = available();
            #[cfg(test)]
            let free = TEST_FREE.with(|v| v.borrow_mut().pop_front().unwrap_or(free));
            if free.is_some_and(|n| n < bytes) {
                if !control.interactive_space || !stats.can_pause() {
                    return Err("disk_full");
                }
                let mut notice = stats.clone();
                notice.error = "space_low".into();
                notice.status = Status::Paused;
                // The service parks the worker here. Resume always performs a fresh probe.
                publish(notice);
                continue;
            }
            if free.is_none() != (stats.error == "space_unavailable") {
                stats.error = if free.is_none() {
                    "space_unavailable"
                } else {
                    ""
                }
                .into();
                publish(stats.clone());
            }
            self.credit = free.map_or(4 << 20, |n| (n - bytes).min(4 << 20));
            self.checked = Some(Instant::now());
            return Ok(());
        }
    }
}

#[cfg(test)]
thread_local! {
    pub(crate) static TEST_FREE: std::cell::RefCell<std::collections::VecDeque<Option<u64>>> = const {std::cell::RefCell::new(std::collections::VecDeque::new())};
}
