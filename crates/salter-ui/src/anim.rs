//! Short transitions between values, honouring the Windows "Animation effects" setting.

use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

/// Eases out: fast at first, slowing towards the end.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// How far a transition that started at `start` has come, from 0 to 1.
pub fn progress(start: Instant, duration: Duration, now: Instant) -> f32 {
    (now.saturating_duration_since(start).as_secs_f32() / duration.as_secs_f32()).min(1.0)
}

struct Track {
    from: f32,
    to: f32,
    start: Instant,
    used: bool,
}

/// Values that move to their targets over time. A value seen for the first time starts at its target, and one not
/// asked for during a frame is forgotten, so nothing animates out of a state the user never saw.
pub struct Transitions<K> {
    tracks: HashMap<K, Track>,
    now: Instant,
    active: bool,
    /// Whether transitions run at all; otherwise values jump.
    pub enabled: bool,
}

impl<K: Hash + Eq> Transitions<K> {
    pub fn new(now: Instant) -> Self {
        Self { tracks: HashMap::new(), now, active: false, enabled: true }
    }

    /// Starts a frame.
    pub fn begin(&mut self, now: Instant) {
        self.now = now;
        self.active = false;
    }

    /// Ends a frame. Returns whether anything is still moving.
    pub fn end(&mut self) -> bool {
        self.tracks.retain(|_, track| std::mem::take(&mut track.used));
        self.active
    }

    /// Returns the current value of `key` on its way to `target`.
    pub fn value(&mut self, key: K, target: f32, duration: Duration) -> f32 {
        let now = self.now;
        let track = self.tracks.entry(key).or_insert(Track { from: target, to: target, start: now, used: true });
        track.used = true;
        let at = |track: &Track| track.from + (track.to - track.from) * ease_out(progress(track.start, duration, now));
        if track.to != target {
            (track.from, track.to, track.start) = (at(track), target, now);
        }
        if !self.enabled || track.from == track.to || now.saturating_duration_since(track.start) >= duration {
            track.from = target;
            return target;
        }
        self.active = true;
        at(track)
    }

    /// Asks for another frame.
    pub fn keep_going(&mut self) {
        self.active = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS100: Duration = Duration::from_millis(100);

    #[test]
    fn values_move_to_their_target_and_stop() {
        let start = Instant::now();
        let mut t = Transitions::new(start);
        let mut frame = |ms: u64, target: f32| {
            t.begin(start + Duration::from_millis(ms));
            let value = t.value("a", target, MS100);
            (value, t.end())
        };
        assert_eq!(frame(0, 0.0), (0.0, false), "no transition on first sight");
        assert_eq!(frame(10, 1.0), (0.0, true));
        let (value, active) = frame(60, 1.0);
        assert!((0.5..1.0).contains(&value) && active);
        let (back, _) = frame(61, 0.0);
        assert!((back - value).abs() < 0.05, "turns around where it is");
        assert_eq!(frame(200, 0.0), (0.0, false));
    }

    #[test]
    fn unused_values_are_forgotten() {
        let start = Instant::now();
        let mut t = Transitions::new(start);
        t.value("a", 1.0, MS100);
        t.end();
        t.begin(start);
        t.end();
        t.begin(start);
        assert_eq!(t.value("a", 0.0, MS100), 0.0);
    }

    #[test]
    fn values_jump_when_animations_are_off() {
        let start = Instant::now();
        let mut t = Transitions::new(start);
        t.enabled = false;
        t.value("a", 0.0, MS100);
        assert_eq!(t.value("a", 1.0, MS100), 1.0);
        assert!(!t.end());
    }
}
