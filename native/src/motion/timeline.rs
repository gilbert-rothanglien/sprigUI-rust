//! A timeline is a setup-time description. Playback only touches numeric tracks.
use crate::{
    graphics::Box2,
    transform::{ID, Pose},
};
use std::time::Duration;
use windows_numerics::Matrix4x4 as M;

#[derive(Clone, Copy, Default)]
pub enum Ease {
    #[default]
    Linear,
    Smooth,
    BackOut,
    BounceOut,
    ElasticOut,
    ExpoOut,
    /// Receives normalized progress. Endpoints are fixed at zero and one.
    Custom(fn(f32) -> f32),
    /// Natural cycles per tween and damping ratio. One is critical damping.
    #[cfg(feature = "motion-physics")]
    Spring {
        cycles: f32,
        damping: f32,
    },
    #[cfg(feature = "motion-physics")]
    #[doc(hidden)]
    Cubic(f32, f32),
}
impl Ease {
    pub fn sample(self, t: f32) -> f32 {
        if t <= 0. {
            return 0.;
        }
        if t >= 1. {
            return 1.;
        }
        let v = match self {
            Self::Linear => t,
            Self::Smooth => t * t * (3. - 2. * t),
            Self::BackOut => {
                let u = t - 1.;
                1. + u * u * (2.70158 * u + 1.70158)
            }
            Self::ExpoOut => 1. - (-10. * t).exp2(),
            Self::ElasticOut => 1. - (-10. * t).exp2() * (t * std::f32::consts::TAU / 0.3).cos(),
            Self::BounceOut => {
                let (shift, base) = if t < 1. / 2.75 {
                    (0., 0.)
                } else if t < 2. / 2.75 {
                    (1.5 / 2.75, 0.75)
                } else if t < 2.5 / 2.75 {
                    (2.25 / 2.75, 0.9375)
                } else {
                    (2.625 / 2.75, 0.984375)
                };
                base + 7.5625 * (t - shift) * (t - shift)
            }
            Self::Custom(f) => f(t),
            #[cfg(feature = "motion-physics")]
            Self::Spring { cycles, damping } => spring(t, cycles, damping),
            #[cfg(feature = "motion-physics")]
            Self::Cubic(a, b) => cubic(0., a, b, 1., t),
        };
        if v.is_finite() { v } else { t }
    }
}

// Closed-form unit step response at rest. Seeking never integrates prior frames.
#[cfg(feature = "motion-physics")]
fn spring(t: f32, cycles: f32, d: f32) -> f32 {
    let w = t * cycles * std::f32::consts::TAU;
    if d == 1. {
        return 1. - (1. + w) * (-w).exp();
    }
    if d < 1. {
        let r = (1. - d * d).sqrt();
        let (s, c) = (w * r).sin_cos();
        1. - (-d * w).exp() * (c + d * s / r)
    } else {
        let r = (d * d - 1.).sqrt();
        let fast = d + r;
        let slow = 1. / fast;
        1. - (fast * (-slow * w).exp() - slow * (-fast * w).exp()) / (2. * r)
    }
}
#[cfg(feature = "motion-physics")]
fn cubic(from: f32, a: f32, b: f32, to: f32, t: f32) -> f32 {
    let u = 1. - t;
    u * u * u * from + 3. * u * t * (u * a + t * b) + t * t * t * to
}

const X: usize = 0;
const Y: usize = 1;
const Z: usize = 2;
const R: usize = 3;
const RX: usize = 4;
const RY: usize = 5;
const SCALE: usize = 6;
const ALPHA: usize = 7;
const REST: [f32; 8] = [0., 0., 0., 0., 0., 0., 1., 1.];

/// Translation is in logical pixels, rotations in degrees, times in seconds.
/// Scale and opacity multiply the element's underlying CSS result.
#[derive(Clone, Copy)]
#[must_use]
pub struct Tween {
    target: [f32; 8],
    #[cfg(feature = "motion-physics")]
    path: Option<[[f32; 2]; 2]>,
    mask: u8,
    ease: Ease,
    duration: f64,
    delay: f64,
}
impl Default for Tween {
    fn default() -> Self {
        Self {
            target: REST,
            #[cfg(feature = "motion-physics")]
            path: None,
            mask: 0,
            ease: Ease::Linear,
            duration: 0.5,
            delay: 0.,
        }
    }
}
impl Tween {
    pub fn new() -> Self {
        Self::default()
    }
    fn set(mut self, k: usize, v: f32) -> Self {
        self.target[k] = v;
        self.mask |= 1 << k;
        self
    }
    /// Cubic segment from the current translation. Coordinates are absolute
    /// offsets in logical pixels. X/Y follow the path, other properties use ease.
    #[cfg(feature = "motion-physics")]
    pub fn path(mut self, a: [f32; 2], b: [f32; 2], end: [f32; 2]) -> Self {
        self.path = Some([a, b]);
        self.x(end[0]).y(end[1])
    }
    pub fn x(self, v: f32) -> Self {
        self.set(X, v)
    }
    pub fn y(self, v: f32) -> Self {
        self.set(Y, v)
    }
    pub fn z(self, v: f32) -> Self {
        self.set(Z, v)
    }
    pub fn rotation(self, v: f32) -> Self {
        self.set(R, v)
    }
    pub fn rotate_x(self, v: f32) -> Self {
        self.set(RX, v)
    }
    pub fn rotate_y(self, v: f32) -> Self {
        self.set(RY, v)
    }
    pub fn scale(self, v: f32) -> Self {
        self.set(SCALE, v)
    }
    pub fn opacity(self, v: f32) -> Self {
        self.set(ALPHA, v)
    }
    pub fn ease(mut self, ease: Ease) -> Self {
        self.ease = ease;
        self
    }
    pub fn duration(mut self, seconds: f64) -> Self {
        self.duration = seconds;
        self
    }
    pub fn delay(mut self, seconds: f64) -> Self {
        self.delay = seconds;
        self
    }
}
struct Entry {
    selector: String,
    at: Option<f64>,
    gap: f64,
    tween: Tween,
}

#[cfg(feature = "motion-sequence")]
mod sequence;
/// Specify a sequence with `to`, or overlap tracks using absolute `at` times.
#[derive(Default)]
#[must_use]
pub struct Timeline {
    entries: Vec<Entry>,
    #[cfg(feature = "motion-sequence")]
    steps: Vec<(usize, sequence::Step)>,
    repeat: u32,
    yoyo: bool,
    forever: bool,
}
impl Timeline {
    pub fn new() -> Self {
        Self::default()
    }
    fn push(
        mut self,
        selector: impl Into<String>,
        at: Option<f64>,
        gap: f64,
        tween: Tween,
    ) -> Self {
        self.entries.push(Entry {
            selector: selector.into(),
            at,
            gap,
            tween,
        });
        self
    }
    pub fn to(self, selector: impl Into<String>, tween: Tween) -> Self {
        self.push(selector, None, 0., tween)
    }
    pub fn at(self, seconds: f64, selector: impl Into<String>, tween: Tween) -> Self {
        self.push(selector, Some(seconds), 0., tween)
    }
    pub fn stagger(self, selector: impl Into<String>, gap: f64, tween: Tween) -> Self {
        self.push(selector, None, gap, tween)
    }
    pub fn stagger_at(
        self,
        seconds: f64,
        selector: impl Into<String>,
        gap: f64,
        tween: Tween,
    ) -> Self {
        self.push(selector, Some(seconds), gap, tween)
    }
    /// Number of additional passes after the first.
    pub fn repeat(mut self, n: u32) -> Self {
        self.repeat = n;
        self.forever = false;
        self
    }
    pub fn forever(mut self) -> Self {
        self.forever = true;
        self
    }
    pub fn yoyo(mut self, enabled: bool) -> Self {
        self.yoyo = enabled;
        self
    }

    pub(crate) fn bind(
        self,
        nodes: usize,
        mut matches: impl FnMut(usize, &str) -> bool,
    ) -> Result<Playback, String> {
        let mut tracks = Vec::new();
        let mut slots = vec![u16::MAX; nodes];
        let mut values = Vec::new();
        let mut span = 0f64;
        #[cfg(feature = "motion-sequence")]
        let mut plan = sequence::Plan::new(self.steps);
        #[cfg(feature = "motion-sequence")]
        let mut index = 0;
        for Entry {
            selector,
            at,
            gap,
            tween: t,
        } in self.entries
        {
            #[cfg(not(feature = "motion-sequence"))]
            let start = at.unwrap_or(span);
            #[cfg(feature = "motion-sequence")]
            let start = {
                plan.process(index, &mut span)?;
                index += 1;
                plan.time(span, at)?
            };
            #[cfg(feature = "motion-physics")]
            if t.path
                .is_some_and(|p| p.iter().flatten().any(|v| !v.is_finite()))
                || match t.ease {
                    Ease::Spring { cycles, damping } => {
                        !cycles.is_finite() || cycles <= 0. || !damping.is_finite() || damping < 0.
                    }
                    Ease::Cubic(a, b) => !a.is_finite() || !b.is_finite(),
                    _ => false,
                }
            {
                return Err("invalid spring or motion path".into());
            }
            if t.mask == 0
                || !t.target.iter().all(|v| v.is_finite())
                || !(0.0..=1.).contains(&t.target[ALPHA])
                || ![start, gap, t.delay, t.duration]
                    .iter()
                    .all(|v| v.is_finite() && *v >= 0.)
                || t.duration == 0.
            {
                return Err(format!("invalid tween for {selector}"));
            }
            let mut count = 0;
            for (node, slot) in slots.iter_mut().enumerate() {
                if !matches(node, &selector) {
                    continue;
                }
                if *slot == u16::MAX {
                    if values.len() >= u16::MAX as usize {
                        return Err("too many targets".into());
                    }
                    *slot = values.len() as u16;
                    values.push(REST);
                }
                let begin = start + t.delay + gap * count as f64;
                let end = begin + t.duration;
                if !end.is_finite() || end <= begin {
                    return Err("timeline duration out of range".into());
                }
                span = span.max(end);
                for (key, &to) in t.target.iter().enumerate() {
                    if t.mask & (1 << key) != 0 {
                        let ease = t.ease;
                        #[cfg(feature = "motion-physics")]
                        let ease = match (key, t.path) {
                            (X | Y, Some([a, b])) => Ease::Cubic(a[key], b[key]),
                            _ => ease,
                        };
                        tracks.push(Track {
                            order: tracks.len() as u32,
                            begin,
                            end,
                            from: REST[key],
                            to,
                            ease,
                            slot: *slot,
                            key: key as u8,
                        });
                    }
                }
                count += 1;
            }
            if count == 0 {
                return Err(format!("no targets for {selector}"));
            }
        }
        if tracks.is_empty() {
            return Err("empty timeline".into());
        }
        // Resolve ties in author order without a temporary merge buffer.
        // Capture values at overlaps so seeking is independent of history.
        tracks.sort_unstable_by(|a, b| a.begin.total_cmp(&b.begin).then(a.order.cmp(&b.order)));
        let mut last = vec![[None::<usize>; 8]; values.len()];
        for i in 0..tracks.len() {
            let t = &tracks[i];
            let prior = &mut last[t.slot as usize][t.key as usize];
            if let Some(j) = prior.replace(i) {
                tracks[i].from = tracks[j].sample(t.begin);
            }
        }
        #[cfg(feature = "motion-sequence")]
        plan.process(index, &mut span)?;
        let passes = u64::from(self.repeat) + 1;
        let total = if self.forever {
            f64::INFINITY
        } else {
            span * passes as f64
        };
        if !self.forever && !total.is_finite() {
            return Err("timeline length out of range".into());
        }
        Ok(Playback {
            #[cfg(feature = "motion-sequence")]
            cues: plan.finish(span)?,
            tracks,
            slots,
            values,
            span,
            total,
            passes,
            yoyo: self.yoyo,
            position: 0.,
            playing: false,
            backwards: false,
        })
    }
}
struct Track {
    order: u32,
    begin: f64,
    end: f64,
    from: f32,
    to: f32,
    ease: Ease,
    slot: u16,
    key: u8,
}
impl Track {
    fn sample(&self, t: f64) -> f32 {
        if t >= self.end {
            return self.to;
        }
        let unit = ((t - self.begin) / (self.end - self.begin)) as f32;
        #[cfg(feature = "motion-physics")]
        if let Ease::Cubic(a, b) = self.ease {
            return cubic(self.from, a, b, self.to, unit);
        }
        let u = self.ease.sample(unit);
        self.from + (self.to - self.from) * u
    }
}

/// The host advances this clock through Viewer::advance_motion.
pub struct Playback {
    #[cfg(feature = "motion-sequence")]
    cues: sequence::Cues,
    tracks: Vec<Track>,
    slots: Vec<u16>,
    values: Vec<[f32; 8]>,
    span: f64,
    total: f64,
    passes: u64,
    yoyo: bool,
    position: f64,
    playing: bool,
    backwards: bool,
}
impl Playback {
    pub fn duration(&self) -> f64 {
        self.total
    }
    #[cfg(feature = "motion-scroll")]
    pub(super) fn yoyo_enabled(&self) -> bool {
        self.yoyo
    }
    pub fn cycle_duration(&self) -> f64 {
        self.span
    }
    pub fn position(&self) -> f64 {
        self.position
    }
    pub fn is_playing(&self) -> bool {
        self.playing
    }
    pub fn is_reversed(&self) -> bool {
        self.backwards
    }
    pub fn play(&mut self) {
        self.backwards = false;
        if self.position >= self.total {
            self.seek(0.);
        }
        self.playing = true;
    }
    pub fn pause(&mut self) {
        self.playing = false;
    }
    pub fn resume(&mut self) {
        self.playing = if self.backwards {
            self.total.is_infinite() || self.position > 0.
        } else {
            self.position < self.total
        };
    }
    pub fn reverse(&mut self) {
        self.backwards = !self.backwards;
        if self.backwards && self.position == 0. {
            self.seek(if self.total.is_finite() {
                self.total
            } else if self.yoyo {
                2. * self.span
            } else {
                self.span
            });
        }
        self.resume();
    }
    pub fn restart(&mut self) {
        self.seek(0.);
        self.play();
    }
    /// Absolute time across repeats. Seeking while paused stays paused.
    pub fn seek(&mut self, seconds: f64) {
        if !seconds.is_finite() {
            return;
        }
        self.position = seconds.clamp(0., self.total);
        let time = self.local_time();
        self.values.fill(REST);
        for t in &self.tracks {
            if t.begin > time {
                break;
            }
            self.values[t.slot as usize][t.key as usize] = t.sample(time);
        }
        if self.total.is_finite()
            && ((self.backwards && self.position == 0.)
                || (!self.backwards && self.position == self.total))
        {
            self.pause();
        }
    }
    /// Progress within the current pass, reflected on alternating passes.
    pub fn progress(&self) -> f64 {
        self.local_time() / self.span
    }
    fn local_time(&self) -> f64 {
        let (pass, local) = if self.position == self.total {
            (self.passes - 1, self.span)
        } else {
            (
                (self.position / self.span).floor() as u64,
                self.position % self.span,
            )
        };
        if self.yoyo && pass % 2 == 1 {
            self.span - local
        } else {
            local
        }
    }
    pub fn advance(&mut self, delta: Duration) {
        if self.playing {
            let dt = delta.as_secs_f64();
            let next = if self.backwards {
                self.position - dt
            } else {
                self.position + dt
            };
            #[cfg(feature = "motion-sequence")]
            if !self.cues.calls.is_empty() {
                self.dispatch(if self.total.is_finite() {
                    next.clamp(0., self.total)
                } else {
                    next
                });
            }
            if self.total.is_infinite() && next <= 0. {
                let period = self.span * if self.yoyo { 2. } else { 1. };
                self.seek(next.rem_euclid(period) + period);
            } else {
                self.seek(next);
            }
        }
    }

    pub(crate) fn apply(&self, node: usize, b: Box2, pose: &mut Pose) {
        let Some(&slot) = self.slots.get(node) else {
            return;
        };
        if slot == u16::MAX {
            return;
        }
        let v = self.values[slot as usize];
        if v == REST {
            return;
        }
        pose.opacity *= v[ALPHA].clamp(0., 1.);
        let (x, y) = (b.x + b.w * 0.5, b.y + b.h * 0.5);
        let mut m = ID;
        if v[R] != 0. {
            let (s, c) = v[R].to_radians().sin_cos();
            m.M11 = c;
            m.M12 = s;
            m.M21 = -s;
            m.M22 = c;
        }
        m.M11 *= v[SCALE];
        m.M12 *= v[SCALE];
        m.M21 *= v[SCALE];
        m.M22 *= v[SCALE];
        if v[RX] != 0. {
            let (s, c) = v[RX].to_radians().sin_cos();
            m = m * M {
                M22: c,
                M23: s,
                M32: -s,
                M33: c,
                ..ID
            };
        }
        if v[RY] != 0. {
            m = m * M::rotation_y(v[RY]);
        }
        // m is still affine, with no translation. Pivoting around (x,y,0)
        // only changes the last row. Keep perspective in the parent matrix.
        let mut local = m;
        local.M41 = (-x * m.M11 - y * m.M21) + (x + v[X]);
        local.M42 = (-x * m.M12 - y * m.M22) + (y + v[Y]);
        local.M43 = (-x * m.M13 - y * m.M23) + v[Z];
        #[cfg(test)]
        assert_eq!(
            local,
            M::translation(-x, -y, 0.) * m * M::translation(x + v[X], y + v[Y], v[Z])
        );
        let world = local * pose.world;
        pose.children = if pose.world == pose.children {
            world
        } else {
            local * pose.children
        };
        pose.world = world;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bind(t: Timeline) -> Playback {
        t.bind(1, |_, _| true).unwrap()
    }
    #[test]
    fn pivot_matches_full_3d_translation() {
        let mut p = bind(
            Timeline::new().to(
                "#a",
                Tween::new()
                    .x(-20.)
                    .y(30.)
                    .z(10.)
                    .scale(0.83)
                    .rotation(23.)
                    .rotate_x(12.)
                    .rotate_y(-37.)
                    .duration(1.),
            ),
        );
        for i in 0..=20 {
            p.seek(i as f64 / 20.);
            let mut pose = Pose::default();
            // apply compares its affine result with the full product in tests.
            p.apply(0, Box2::new(-2.4, 50., 101.5, 87.), &mut pose);
            assert_eq!(pose.world, pose.children);
        }
    }
    #[test]
    fn overlapping_seek_reverse_and_endpoints() {
        let mut t = bind(
            Timeline::new()
                .to("#a", Tween::new().x(10.).duration(1.))
                .at(0.5, "#a", Tween::new().x(25.).duration(1.))
                .at(0., "#a", Tween::new().y(10.).duration(1.)),
        );
        t.seek(1.);
        assert_eq!(t.values[0][X], 15.);
        assert_eq!(t.values[0][Y], 10.);
        assert!(!t.is_playing());
        t.reverse();
        t.advance(Duration::from_millis(750));
        assert_eq!(t.values[0][X], 2.5);
        t.pause();
        t.advance(Duration::from_secs(1));
        assert_eq!(t.position(), 0.25);
        t.resume();
        t.advance(Duration::from_secs(1));
        assert_eq!(t.position(), 0.);
        assert!(!t.is_playing());
        t.restart();
        t.advance(Duration::from_secs(8));
        assert_eq!(t.values[0][X], 25.);
        assert!(!t.is_playing());
    }
    #[test]
    fn stagger_yoyo_and_delay() {
        let mut t = Timeline::new()
            .stagger(
                ".item",
                0.25,
                Tween::new().opacity(0.).delay(0.25).duration(0.5),
            )
            .repeat(1)
            .yoyo(true)
            .bind(3, |_, _| true)
            .unwrap();
        assert_eq!(t.duration(), 2.5);
        t.seek(0.5);
        assert_eq!(t.values[0][ALPHA], 0.5);
        assert_eq!(t.values[1][ALPHA], 1.);
        t.seek(1.25);
        assert_eq!(t.values[2][ALPHA], 0.);
        t.seek(2.5);
        assert_eq!(t.values[0], REST);
        t.reverse();
        t.advance(Duration::from_millis(500));
        assert_eq!(t.values[0][ALPHA], 0.5);
    }
    #[test]
    fn easing_and_invalid_input() {
        for ease in [
            Ease::Linear,
            Ease::Smooth,
            Ease::ExpoOut,
            Ease::BackOut,
            Ease::BounceOut,
            Ease::ElasticOut,
            Ease::Custom(|t| t * t),
        ] {
            assert_eq!(ease.sample(0.), 0.);
            assert_eq!(ease.sample(1.), 1.);
            assert!(ease.sample(0.35).is_finite());
        }
        assert!(
            Timeline::new()
                .to("#a", Tween::new().x(f32::NAN))
                .bind(1, |_, _| true)
                .is_err()
        );
        assert!(
            Timeline::new()
                .to("#a", Tween::new().x(1.))
                .bind(1, |_, _| false)
                .is_err()
        );
    }
    #[test]
    fn infinite_reverse_loops_through_zero() {
        let mut p = bind(
            Timeline::new()
                .to(".tile", Tween::new().y(20.).duration(1.))
                .forever()
                .yoyo(true),
        );
        p.reverse();
        p.seek(0.);
        p.advance(Duration::from_millis(250));
        assert!(p.is_playing());
        assert_eq!(p.progress(), 0.25);
        assert_eq!(p.values[0][Y], 5.);
    }
    #[test]
    fn thousand_tweens() {
        let mut t = Timeline::new()
            .stagger(
                ".tile",
                0.0001,
                Tween::new().x(10.).duration(1.).ease(Ease::ElasticOut),
            )
            .forever()
            .yoyo(true)
            .bind(1000, |_, _| true)
            .unwrap();
        let mut times = [0; 501];
        t.play();
        for sample in &mut times {
            let start = std::time::Instant::now();
            t.advance(Duration::from_nanos(16_666_667));
            std::hint::black_box(&t.values);
            *sample = start.elapsed().as_nanos();
        }
        times.sort_unstable();
        println!(
            "1000 tween updates median={}ns p95={}ns",
            times[250], times[475]
        );
    }
}

#[cfg(test)]
mod advanced_tests;
