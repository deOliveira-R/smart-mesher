//! Per-phase wall timers for `mesh.auto`, `mesh.run` and friends, printed to stderr when the
//! environment variable `SM_MESHER_TIMERS` is set (to anything but `0`). They only read the
//! clock and print: no output of any op depends on them.

use std::sync::OnceLock;
use std::time::Instant;

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("SM_MESHER_TIMERS").is_ok_and(|v| v != "0"))
}

/// A running timer; prints `MESHER-TIMER <op> <phase> <seconds>` when dropped.
pub(crate) struct Timer {
    op: &'static str,
    phase: &'static str,
    t0: Instant,
}

/// Start a timer for `phase` of `op`; `None` (and free) unless `SM_MESHER_TIMERS` is set.
pub(crate) fn timer(op: &'static str, phase: &'static str) -> Option<Timer> {
    enabled().then(|| Timer { op, phase, t0: Instant::now() })
}

impl Drop for Timer {
    fn drop(&mut self) {
        eprintln!("MESHER-TIMER {} {} {:.3}", self.op, self.phase, self.t0.elapsed().as_secs_f64());
    }
}

/// Print a note line (`MESHER-TIMER <op> <note>`) when timers are enabled.
pub(crate) fn note(op: &'static str, text: &str) {
    if enabled() {
        eprintln!("MESHER-TIMER {op} {text}");
    }
}
