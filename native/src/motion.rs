//! Paint-only CSS tracks emitted by sprig-compiler for embedded documents.
use std::time::Duration;

#[cfg(feature = "motion-core")]
mod timeline;
#[cfg(feature = "motion-core")]
pub use timeline::{Ease, Playback, Timeline, Tween};

#[cfg(feature = "motion-scroll")]
mod scroll;
#[cfg(feature = "motion-scroll")]
pub use scroll::ScrollTrigger;

#[derive(Debug)]
pub struct Track {
    pub id: &'static str,
    pub min: u32,
    pub max: u32,
    /// 0 = background, 1 = border, 2 = radius in pixels.
    pub property: u8,
    pub duration: f32,
    pub delay: f32,
    pub curve: u8,
    pub repeat: u32,
    pub alternate: bool,
    pub keep: bool,
    pub hover: Option<u32>,
    pub stops: &'static [(f32, u32)],
}

pub(crate) fn ease(curve: u8, x: f32) -> f32 {
    if x <= 0. || x >= 1. || curve == 0 {
        return x;
    }
    let (x1, y1, x2, y2) = match curve {
        2 => (0.42, 0., 1., 1.),
        3 => (0., 0., 0.58, 1.),
        4 => (0.42, 0., 0.58, 1.),
        _ => (0.25, 0.1, 0.25, 1.),
    };
    let bezier = |a: f32, b: f32, t: f32| 3. * t * (1. - t) * ((1. - t) * a + t * b) + t * t * t;
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..14 {
        let mid = (lo + hi) * 0.5;
        if bezier(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bezier(y1, y2, (lo + hi) * 0.5)
}
impl Track {
    fn blend(&self, a: u32, b: u32, t: f32) -> u32 {
        let t = ease(self.curve, t.clamp(0., 1.));
        let mix = |a: u32, b: u32| (a as f32 + (b as f32 - a as f32) * t).round() as u32;
        if self.property == 2 {
            return mix(a, b);
        }
        let channel = |i: u32| mix(a >> i & 255, b >> i & 255) << i;
        channel(0) | channel(8) | channel(16)
    }
    fn sample(&self, elapsed: f64) -> Option<u32> {
        let t = (elapsed - self.delay as f64) / self.duration as f64;
        if t < 0. {
            return None;
        }
        let (cycle, mut phase) = if self.repeat != 0 && t >= self.repeat as f64 {
            if !self.keep {
                return None;
            }
            (self.repeat - 1, 1.)
        } else {
            ((t % 2.) as u32, t.fract() as f32)
        };
        if self.alternate && cycle % 2 == 1 {
            phase = 1. - phase;
        }
        let i = self.stops.partition_point(|&(at, _)| at <= phase);
        if i == 0 {
            return None;
        }
        let (a, from) = self.stops[i - 1];
        let Some(&(b, to)) = self.stops.get(i) else {
            return Some(from);
        };
        Some(self.blend(from, to, (phase - a) / (b - a)))
    }
}
pub(crate) struct Player {
    pub track: &'static Track,
    hovered: bool,
    from: u32,
    target: Option<u32>,
    age: f32,
    pub output: Option<u32>,
    pub changed: bool,
    active: bool,
}
impl Player {
    pub fn update(&mut self, width: u32, base: Option<u32>, time: f64) {
        let t = self.track;
        let previous = self.output;
        if !(t.min..=t.max).contains(&width) {
            self.output = None;
            self.target = None;
            self.active = false;
        } else if !t.stops.is_empty() {
            self.output = t.sample(time);
            self.active =
                t.repeat == 0 || time < t.delay as f64 + t.repeat as f64 * t.duration as f64;
        } else if let Some(to) = t.hover.filter(|_| self.hovered).or(base) {
            if self.target != Some(to) {
                self.from = self.output.unwrap_or(to);
                self.target = Some(to);
                self.age = 0.;
            }
            self.active = self.from != to && self.age < t.duration + t.delay;
            self.output = Some(if self.active {
                t.blend(self.from, to, (self.age - t.delay) / t.duration)
            } else {
                to
            });
        }
        self.changed = self.output != previous;
    }
}
#[derive(Default)]
pub(crate) struct Motion {
    pub players: Vec<Player>,
    pub time: f64,
}
impl Motion {
    pub fn load(&mut self, tracks: &'static [Track]) {
        self.players = tracks
            .iter()
            .map(|track| Player {
                track,
                hovered: false,
                from: 0,
                target: None,
                age: 0.,
                output: None,
                changed: false,
                active: !track.stops.is_empty(),
            })
            .collect();
    }
    pub fn hover(&mut self, id: Option<&str>) -> bool {
        let mut changed = false;
        for p in &mut self.players {
            let hovered = Some(p.track.id) == id && p.track.hover.is_some();
            changed |= p.hovered != hovered;
            p.hovered = hovered;
        }
        changed
    }
    pub fn advance(&mut self, dt: Duration, play: bool) {
        if play {
            self.time += dt.as_secs_f64();
        }
        for p in &mut self.players {
            if p.active {
                p.age += dt.as_secs_f32();
            }
        }
    }
    pub fn running(&self, play: bool) -> bool {
        self.players
            .iter()
            .any(|p| p.active && (play || p.track.stops.is_empty()))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    static TRACKS: [Track; 2] = [
        Track {
            id: "box",
            min: 0,
            max: 1000,
            property: 0,
            curve: 0,
            duration: 1.,
            delay: 0.,
            hover: Some(0xffffff),
            repeat: 1,
            alternate: false,
            keep: false,
            stops: &[],
        },
        Track {
            id: "box",
            min: 0,
            max: 1000,
            property: 2,
            curve: 0,
            duration: 1.,
            delay: 0.25,
            hover: None,
            repeat: 2,
            alternate: true,
            keep: true,
            stops: &[(0., 1), (0.5, 9), (1., 5)],
        },
    ];
    #[test]
    fn interrupted_transition() {
        let mut m = Motion::default();
        m.load(&TRACKS);
        m.players[0].update(500, Some(0), 0.);
        m.hover(Some("box"));
        m.players[0].update(500, Some(0), 0.);
        m.advance(Duration::from_millis(500), false);
        m.players[0].update(500, Some(0), 0.);
        assert_eq!(m.players[0].output, Some(0x808080));
        m.hover(None);
        m.players[0].update(500, Some(0), 0.);
        assert_eq!(m.players[0].output, Some(0x808080));
        m.advance(Duration::from_secs(1), false);
        m.players[0].update(500, Some(0), 0.);
        assert_eq!(m.players[0].output, Some(0));
        assert!(!m.running(false));
    }
    #[test]
    fn iteration_and_delay() {
        let t = &TRACKS[1];
        assert_eq!(
            [0., 0.25, 0.5, 1.25, 1.75, 2.25].map(|s| t.sample(s)),
            [None, Some(1), Some(5), Some(5), Some(9), Some(1)]
        );
        assert!((ease(4, 0.5) - 0.5).abs() < 0.001);
    }
}
