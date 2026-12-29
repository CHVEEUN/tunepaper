//! The record behind the cover works as a volume knob. A port of VolumeControl in ../../Volume.swift, without the sound itself:
//! `todo` lists what to read or set, and `message` is what the centre view shows.
use serde_json::{json, Value};

/// Dragging by 200 points covers the whole range.
const POINTS_PER_STEP: f64 = 2.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Target {
    Spotify,
    #[default]
    Pc,
}
#[derive(Debug, PartialEq)]
pub enum Do {
    /// The number comes back with the answer, so that late answers are ignored.
    Read(Target, u32),
    Write(Target, i32),
}
#[derive(Default)]
pub struct Volume {
    pub target: Target,
    pub todo: Vec<Do>,
    level: Option<f64>,
    held: bool,
    failed: bool,
    reading: bool,
    turn_of: u32,
    moved: f64,
    start: f64,
    past: f64,
    next: Option<(Target, i32)>,
    busy: Option<(Target, i32)>,
}
impl Volume {
    /// Reads the current volume first, so it never jumps. Movement until the answer arrives is added afterwards.
    pub fn begin(&mut self, t: Target) {
        self.turn_of += 1;
        (self.target, self.held, self.failed, self.reading, self.level, self.moved, self.past) = (t, true, false, true, None, 0., 0.);
        // A value still on its way is newer than what a read would return.
        match self.next.or(self.busy).filter(|n| n.0 == t) {
            Some((_, v)) => self.answer(self.turn_of, Some(v)),
            None => self.todo.push(Do::Read(t, self.turn_of)),
        }
    }
    pub fn answer(&mut self, turn_of: u32, v: Option<i32>) {
        if turn_of != self.turn_of { return }
        self.reading = false;
        let Some(v) = v else { return self.failed = true };
        self.start = v.clamp(0, 100) as f64;
        self.level = Some(self.start);
        self.change(self.moved);
    }
    /// Up is positive.
    pub fn drag(&mut self, points: f64) {
        self.change(points / POINTS_PER_STEP);
    }
    pub fn end(&mut self) {
        self.held = false;
    }
    /// The last value has been set. One is sent at a time, and only the latest waits.
    pub fn written(&mut self) {
        self.busy = None;
        self.flush();
    }
    fn change(&mut self, by: f64) {
        let Some(old) = self.level else { return self.moved += by };
        let new = (old + by).clamp(0., 100.);
        self.level = Some(new);
        if old + by != new { self.past += old + by - new } else { self.past *= 0.8 }
        if new.round() != old.round() {
            self.next = Some((self.target, new.round() as i32));
            self.flush();
        }
    }
    fn flush(&mut self) {
        if self.busy.is_none() {
            self.busy = self.next.take();
            self.todo.extend(self.busy.map(|(t, v)| Do::Write(t, v)));
        }
    }
    /// None while the volume is being read. The record stops at 0 and 100 and only gives a little when pulled further.
    pub fn message(&self, note: impl Fn(&str) -> &'static str) -> Option<Value> {
        if self.reading { return None }
        let pc = self.target == Target::Pc;
        let text = match (self.failed, pc) {
            (true, true) => note("volumeNone"),
            (true, false) => note("volumeFailed"),
            (false, true) => note("pcVolume"),
            _ => "",
        };
        let turn = self.level.map_or(0., |l| (l - self.start + 5. * (self.past / 25.).tanh()) * POINTS_PER_STEP);
        Some(json!({"type": "volume", "held": self.held, "turn": turn, "note": text, "level": self.level.map(|l| l.round())}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starts_from_the_current_volume_and_sends_one_value_at_a_time() {
        let mut v = Volume::default();
        v.begin(Target::Spotify);
        assert_eq!(v.todo, [Do::Read(Target::Spotify, 1)]);
        v.drag(10.);
        assert!(v.message(|_| "").is_none());
        v.answer(1, Some(40));
        for _ in 0..5 { v.drag(4.) }
        assert_eq!(v.todo[1..], [Do::Write(Target::Spotify, 45)]);
        v.written();
        assert_eq!(v.todo[2..], [Do::Write(Target::Spotify, 55)]);
        v.written();
        v.end();
        assert_eq!(v.todo.len(), 3);
        let m = v.message(|_| "").unwrap();
        assert!(m["level"] == 55. && m["turn"] == 30. && m["held"] == false);
    }
    #[test]
    fn stays_between_silent_and_full() {
        let mut v = Volume::default();
        v.begin(Target::Pc);
        v.answer(1, Some(95));
        v.drag(500.);
        let m = v.message(|_| "pc").unwrap();
        assert!(m["level"] == 100. && m["turn"].as_f64().unwrap() <= 20. && m["note"] == "pc");
        v.drag(-900.);
        assert_eq!(v.message(|_| "").unwrap()["level"], 0.);
    }
    #[test]
    fn ignores_late_answers_and_reports_failure() {
        let mut v = Volume::default();
        v.begin(Target::Pc);
        v.begin(Target::Spotify);
        v.answer(1, Some(10));
        assert!(v.message(|_| "").is_none());
        v.answer(2, None);
        v.drag(50.);
        let m = v.message(|k| if k == "volumeFailed" { "no" } else { "" }).unwrap();
        assert!(m["level"].is_null() && m["note"] == "no" && v.todo.len() == 2);
    }
}
