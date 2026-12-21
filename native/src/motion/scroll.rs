use super::Playback;

/// Map logical vertical offsets onto one timeline pass. Descending ranges
/// reverse the mapping. Out-of-range offsets hold the nearest endpoint.
#[derive(Clone, Copy, Debug)]
pub struct ScrollTrigger {
    start: f64,
    range: f64,
}
impl ScrollTrigger {
    pub fn new(start: f32, end: f32) -> Option<Self> {
        (start.is_finite() && end.is_finite() && start != end).then_some(Self {
            start: start as f64,
            range: end as f64 - start as f64,
        })
    }
    pub fn progress(self, offset: f32) -> f64 {
        ((offset as f64 - self.start) / self.range).clamp(0., 1.)
    }
    /// Pause the time clock and seek silently. Returns true when the pose changes.
    pub fn scrub(self, playback: &mut Playback, offset: f32) -> bool {
        if !offset.is_finite() {
            return false;
        }
        let unit = self.progress(offset);
        playback.pause();
        let span = playback.cycle_duration();
        let mut time = unit * span;
        if time == span && playback.duration() > span && !playback.yoyo_enabled() {
            time = span.next_down();
        }
        if time == playback.position() {
            return false;
        }
        playback.seek(time);
        true
    }
}
