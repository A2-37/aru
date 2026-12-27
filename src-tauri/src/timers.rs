//! Timers and Pomodoro, owned by Rust so they keep running when the notch
//! is closed. Times are wall-clock epochs, so sleep or lag can't drift them.
//!
//! They also survive a restart (an update installing while you're away, a
//! crash, or quitting Aru): every change is checkpointed to the settings
//! table and restored before the timer loop starts. Quitting doesn't cancel
//! a timer; the Cancel button does. A timer that ran out while Aru was
//! closed gives one quiet summary on the next start, never a burst of
//! replayed alerts.

use serde::{Deserialize, Serialize};

/// Settings key holding the checkpoint.
pub const CHECKPOINT_KEY: &str = "timers.state";
const CHECKPOINT_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Timer {
    pub id: u64,
    pub label: String,
    /// "timer" | "focus" | "break"
    pub kind: String,
    pub duration_ms: i64,
    /// Epoch ms when it ends (while running).
    pub ends_at: Option<i64>,
    /// Remaining ms (while paused).
    pub paused_left: Option<i64>,
    /// Pomodoro cycles finished in this run.
    pub cycles: u32,
}

#[derive(Default)]
pub struct Timers {
    pub list: Vec<Timer>,
    next_id: u64,
}

#[derive(Serialize, Deserialize)]
struct Checkpoint {
    v: u32,
    timers: Vec<Timer>,
}

/// What came back after a restart.
#[derive(Debug, Default, PartialEq)]
pub struct Restored {
    pub timers: Timers,
    /// Timers that ran out while Aru wasn't running (labels).
    pub missed: Vec<String>,
}

impl std::fmt::Debug for Timers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Timers").field("list", &self.list).field("next_id", &self.next_id).finish()
    }
}

impl PartialEq for Timers {
    fn eq(&self, o: &Self) -> bool {
        self.list == o.list && self.next_id == o.next_id
    }
}

/// Settings keys for the Pomodoro's lengths, in minutes.
pub const FOCUS_KEY: &str = "pomodoro.focus";
pub const BREAK_KEY: &str = "pomodoro.break";

/// How long the Pomodoro's blocks last. Used when a block starts, so a
/// change never cuts short the one that's running.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pomodoro {
    pub focus_ms: i64,
    pub break_ms: i64,
}

impl Pomodoro {
    /// From the saved settings; anything missing or out of range is the
    /// usual 25 and 5. The Timers panel has the same limits.
    pub fn from_settings(focus: Option<&str>, brk: Option<&str>) -> Self {
        let ms = |v: Option<&str>, max: i64, usual: i64| v.and_then(|s| s.parse().ok()).filter(|m| (1..=max).contains(m)).unwrap_or(usual) * 60_000;
        Pomodoro { focus_ms: ms(focus, 180, 25), break_ms: ms(brk, 60, 5) }
    }
}

impl Timers {
    pub fn start(&mut self, label: &str, kind: &str, duration_ms: i64, now: i64) -> Timer {
        self.next_id += 1;
        let t = Timer {
            id: self.next_id,
            label: label.to_string(),
            kind: kind.to_string(),
            duration_ms,
            ends_at: Some(now + duration_ms),
            paused_left: None,
            cycles: 0,
        };
        self.list.push(t.clone());
        t
    }

    pub fn pause(&mut self, id: u64, now: i64) {
        if let Some(t) = self.list.iter_mut().find(|t| t.id == id) {
            if let Some(end) = t.ends_at.take() {
                t.paused_left = Some((end - now).max(0));
            }
        }
    }

    pub fn resume(&mut self, id: u64, now: i64) {
        if let Some(t) = self.list.iter_mut().find(|t| t.id == id) {
            if let Some(left) = t.paused_left.take() {
                t.ends_at = Some(now + left);
            }
        }
    }

    pub fn cancel(&mut self, id: u64) {
        self.list.retain(|t| t.id != id);
    }

    /// Any timer counting down (not paused).
    pub fn running(&self) -> bool {
        self.list.iter().any(|t| t.ends_at.is_some())
    }

    /// Something has run out, so `tick` has work to do.
    pub fn due(&self, now: i64) -> bool {
        self.list.iter().any(|t| t.ends_at.is_some_and(|end| end <= now))
    }

    /// The checkpoint to save after every change (not every tick: deadlines
    /// are absolute, so nothing changes between transitions).
    pub fn checkpoint(&self) -> String {
        serde_json::to_string(&Checkpoint { v: CHECKPOINT_VERSION, timers: self.list.clone() }).unwrap_or_default()
    }

    /// Bring timers back after a restart. Running timers keep their original
    /// deadline and paused ones their remaining time. One that ran out while
    /// Aru was closed is reported once in `missed`: a plain timer goes away;
    /// a Pomodoro waits, paused at the start of a fresh focus block, instead
    /// of replaying every phase it missed. Err on a checkpoint this version
    /// can't read, so the caller can start clean.
    pub fn restore(json: &str, now: i64, pomo: Pomodoro) -> Result<Restored, String> {
        let cp: Checkpoint = serde_json::from_str(json).map_err(|e| format!("unreadable timer checkpoint: {e}"))?;
        if cp.v != CHECKPOINT_VERSION {
            return Err(format!("timer checkpoint version {} not supported", cp.v));
        }
        let mut out = Restored::default();
        for mut t in cp.timers {
            if t.ends_at.is_none() && t.paused_left.is_none() {
                continue;
            }
            out.timers.next_id = out.timers.next_id.max(t.id);
            match t.ends_at {
                Some(end) if end <= now => {
                    out.missed.push(t.label.clone());
                    if t.kind == "focus" || t.kind == "break" {
                        t.kind = "focus".into();
                        t.duration_ms = pomo.focus_ms;
                        t.ends_at = None;
                        t.paused_left = Some(pomo.focus_ms);
                        out.timers.list.push(t);
                    }
                }
                _ => out.timers.list.push(t),
            }
        }
        Ok(out)
    }

    /// Advance time. Returns timers that just finished. Finished plain timers
    /// are removed; Pomodoro flips focus <-> break and keeps going.
    pub fn tick(&mut self, now: i64, pomo: Pomodoro) -> Vec<Timer> {
        let mut done = vec![];
        let mut keep = vec![];
        for mut t in self.list.drain(..) {
            match t.ends_at {
                Some(end) if end <= now => {
                    done.push(t.clone());
                    match t.kind.as_str() {
                        "focus" => {
                            t.cycles += 1;
                            t.kind = "break".into();
                            t.duration_ms = pomo.break_ms;
                            t.ends_at = Some(now + pomo.break_ms);
                            keep.push(t);
                        }
                        "break" => {
                            t.kind = "focus".into();
                            t.duration_ms = pomo.focus_ms;
                            t.ends_at = Some(now + pomo.focus_ms);
                            keep.push(t);
                        }
                        _ => {}
                    }
                }
                _ => keep.push(t),
            }
        }
        self.list = keep;
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOCUS_MS: i64 = 25 * 60_000;
    const BREAK_MS: i64 = 5 * 60_000;
    const USUAL: Pomodoro = Pomodoro { focus_ms: FOCUS_MS, break_ms: BREAK_MS };

    #[test]
    fn plain_timer_finishes_and_goes_away() {
        let mut ts = Timers::default();
        let t = ts.start("tea", "timer", 1_000, 0);
        assert!(ts.tick(999, USUAL).is_empty());
        let done = ts.tick(1_000, USUAL);
        assert_eq!(done[0].id, t.id);
        assert!(ts.list.is_empty());
    }

    #[test]
    fn pause_resume_keeps_remaining() {
        let mut ts = Timers::default();
        let t = ts.start("x", "timer", 10_000, 0);
        ts.pause(t.id, 4_000);
        assert!(ts.tick(50_000, USUAL).is_empty());
        ts.resume(t.id, 50_000);
        assert_eq!(ts.list[0].ends_at, Some(56_000));
    }

    #[test]
    fn five_minutes_left_resumes_the_original_deadline() {
        let mut ts = Timers::default();
        ts.start("Focus", "focus", FOCUS_MS, 0);
        let cp = ts.checkpoint();
        let r = Timers::restore(&cp, FOCUS_MS - 5 * 60_000, USUAL).unwrap();
        assert_eq!(r.timers.list[0].ends_at, Some(FOCUS_MS));
        assert!(r.missed.is_empty());
    }

    #[test]
    fn paused_stays_paused() {
        let mut ts = Timers::default();
        let t = ts.start("tea", "timer", 10 * 60_000, 0);
        ts.pause(t.id, 10 * 60_000 - 260_000);
        let r = Timers::restore(&ts.checkpoint(), 99 * 60_000, USUAL).unwrap();
        assert_eq!(r.timers.list[0].paused_left, Some(260_000));
        assert_eq!(r.timers.list[0].ends_at, None);
    }

    #[test]
    fn several_phases_elapsed_gives_one_summary() {
        let mut ts = Timers::default();
        ts.start("Focus", "focus", FOCUS_MS, 0);
        ts.start("Tea", "timer", 60_000, 0);
        let mut r = Timers::restore(&ts.checkpoint(), 3 * 3_600_000, USUAL).unwrap();
        assert_eq!(r.missed, vec!["Focus", "Tea"]);
        // The Pomodoro waits for you; the plain timer is gone.
        assert_eq!(r.timers.list.len(), 1);
        assert_eq!(r.timers.list[0].paused_left, Some(FOCUS_MS));
        // Nothing replays: the next tick finishes nothing.
        assert!(r.timers.tick(3 * 3_600_000 + 1, USUAL).is_empty());
        // A restore of the saved state after that reports nothing again.
        assert!(Timers::restore(&r.timers.checkpoint(), 4 * 3_600_000, USUAL).unwrap().missed.is_empty());
    }

    #[test]
    fn new_ids_go_above_restored_ones() {
        let mut ts = Timers::default();
        for _ in 0..3 {
            ts.start("x", "timer", 60_000, 0);
        }
        let mut r = Timers::restore(&ts.checkpoint(), 1, USUAL).unwrap().timers;
        assert_eq!(r.start("y", "timer", 1, 1).id, 4);
    }

    #[test]
    fn unreadable_checkpoint_is_an_error() {
        assert!(Timers::restore("{not json", 0, USUAL).is_err());
        assert!(Timers::restore(r#"{"v":99,"timers":[]}"#, 0, USUAL).is_err());
    }

    #[test]
    fn pomodoro_cycles() {
        let mut ts = Timers::default();
        ts.start("Focus", "focus", FOCUS_MS, 0);
        ts.tick(FOCUS_MS, USUAL);
        assert_eq!(ts.list[0].kind, "break");
        assert_eq!(ts.list[0].cycles, 1);
        ts.tick(FOCUS_MS + BREAK_MS, USUAL);
        assert_eq!(ts.list[0].kind, "focus");
    }

    #[test]
    fn your_own_lengths() {
        let min = 60_000;
        let own = Pomodoro::from_settings(Some("50"), Some("10"));
        assert_eq!(own, Pomodoro { focus_ms: 50 * min, break_ms: 10 * min });
        let mut ts = Timers::default();
        ts.start("Focus", "focus", own.focus_ms, 0);
        assert!(!ts.due(50 * min - 1) && ts.due(50 * min));
        ts.tick(50 * min, own);
        assert_eq!((ts.list[0].kind.as_str(), ts.list[0].duration_ms, ts.list[0].ends_at), ("break", 10 * min, Some(60 * min)));
        // Changed during the break: the break keeps its length, the next focus has the new one.
        let new = Pomodoro::from_settings(Some("15"), Some("3"));
        assert!(ts.tick(59 * min, new).is_empty());
        ts.tick(60 * min, new);
        assert_eq!((ts.list[0].kind.as_str(), ts.list[0].ends_at), ("focus", Some(75 * min)));
        // Ran out while Aru was closed: a fresh block of your length waits.
        let r = Timers::restore(&ts.checkpoint(), 500 * min, new).unwrap();
        assert_eq!(r.timers.list[0].paused_left, Some(15 * min));
        // Nothing saved, or nonsense: the usual.
        for bad in [None, Some(""), Some("0"), Some("-5"), Some("181"), Some("2.5"), Some("99999999999999999999")] {
            assert_eq!(Pomodoro::from_settings(bad, bad), USUAL, "{bad:?}");
        }
    }
}
