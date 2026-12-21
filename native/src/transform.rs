//! Embedded transform programs. Direct2D uses row vectors, so CSS operations
//! are prepended, then the local result is multiplied by its parent.
use crate::{graphics::Box2, motion::ease};
use windows_numerics::Matrix4x4 as M;
type Ops = &'static [(u8, [f32; 5])];
#[derive(Debug, PartialEq)]
pub struct Spec {
    pub base: Ops,
    pub hover: Ops,
    pub opacity: [f32; 2],
    pub pivot: [f32; 5],
    pub depth: f32,
    pub transition: [(f32, f32, u8); 2],
    pub animation: (f32, f32, u8, u32, bool, bool),
    pub transforms: &'static [(f32, Ops)],
    pub alpha: &'static [(f32, f32)],
}
pub(crate) const ID: M = M::translation(0., 0., 0.);
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn neutral(kind: u8) -> [f32; 5] {
    if kind == 1 {
        [1., 1., 1., 0., 0.]
    } else {
        [0.; 5]
    }
}
fn matrix(a: Ops, b: Ops, t: f32, rect: Box2) -> M {
    let mut result = ID;
    for i in 0..a.len().max(b.len()) {
        let kind = a.get(i).or_else(|| b.get(i)).unwrap().0;
        if b.get(i).is_some_and(|v| v.0 != kind) {
            return matrix(a, a, 0., rect) * (1. - t) + matrix(b, b, 0., rect) * t;
        }
        let start = a.get(i).map_or_else(|| neutral(kind), |v| v.1);
        let end = b.get(i).map_or_else(|| neutral(kind), |v| v.1);
        let [x, y, z, u, v] = std::array::from_fn(|j| mix(start[j], end[j], t));
        let mut op = ID;
        match kind {
            0 => op = M::translation(x + u * rect.w, y + v * rect.h, z),
            1 => {
                op.M11 = x;
                op.M22 = y;
                op.M33 = z;
            }
            2..=4 => {
                let (s, c) = x.sin_cos();
                match kind {
                    2 => {
                        op.M22 = c;
                        op.M23 = s;
                        op.M32 = -s;
                        op.M33 = c;
                    }
                    3 => {
                        op.M11 = c;
                        op.M13 = -s;
                        op.M31 = s;
                        op.M33 = c;
                    }
                    _ => {
                        op.M11 = c;
                        op.M12 = s;
                        op.M21 = -s;
                        op.M22 = c;
                    }
                }
            }
            5 => {
                op.M21 = x.tan();
                op.M12 = y.tan();
            }
            _ => op.M34 = x,
        }
        result = op * result;
    }
    result
}
fn segment<T: Copy>(stops: &[(f32, T)], time: f32, base: T) -> (T, T, f32) {
    let i = stops.partition_point(|v| v.0 <= time);
    let (start, a) = if i == 0 { (0., base) } else { stops[i - 1] };
    let (end, b) = stops.get(i).copied().unwrap_or((1., base));
    (
        a,
        b,
        if end <= start {
            0.
        } else {
            ((time - start) / (end - start)).clamp(0., 1.)
        },
    )
}
#[derive(Clone, Copy, Default)]
pub(crate) struct Tween {
    hovered: bool,
    from: [f32; 2],
    value: [f32; 2],
    start: f64,
}
#[derive(Clone, Copy)]
pub(crate) struct Pose {
    pub world: M,
    pub children: M,
    pub opacity: f32,
    pub tween: Tween,
}
impl Default for Pose {
    fn default() -> Self {
        Self {
            world: ID,
            children: ID,
            opacity: 1.,
            tween: Tween::default(),
        }
    }
}
impl Spec {
    pub(crate) fn sample(
        &self,
        p: &mut Pose,
        b: Box2,
        parent: M,
        hover: bool,
        wall: f64,
        clock: f64,
    ) -> (bool, bool) {
        let tw = &mut p.tween;
        if tw.hovered != hover {
            tw.start = wall;
            tw.from = tw.value;
            tw.hovered = hover;
        }
        let mut moving = false;
        for (i, &(d, delay, curve)) in self.transition.iter().enumerate() {
            let t = if d > 0. {
                (((wall - tw.start) as f32 - delay) / d).clamp(0., 1.)
            } else {
                1.
            };
            let goal = hover as u8 as f32;
            moving |= t < 1. && tw.from[i] != goal;
            tw.value[i] = mix(tw.from[i], goal, ease(curve, t));
        }
        let (duration, delay, curve, repeat, alternate, hold) = self.animation;
        let mut ops = (self.base, self.hover, tw.value[0]);
        let mut alpha = mix(self.opacity[0], self.opacity[1], tw.value[1]);
        let mut looping = false;
        if duration > 0. {
            let phase = (clock - delay as f64) / duration as f64;
            looping = repeat == 0 || phase < repeat as f64;
            if phase >= 0. && (hold || looping) {
                let (cycle, mut at) = if looping {
                    ((phase % 2.) as u32, phase.fract() as f32)
                } else {
                    (repeat - 1, 1.)
                };
                if alternate && cycle % 2 == 1 {
                    at = 1. - at;
                }
                // Shared keyframe offsets need only one cubic-bezier solve.
                let mut solved = None;
                if !self.transforms.is_empty() {
                    let (a, b, t) = segment(self.transforms, at, self.base);
                    let eased = ease(curve, t);
                    solved = Some((t, eased));
                    ops = (a, b, eased);
                }
                if !self.alpha.is_empty() {
                    let (a, b, t) = segment(self.alpha, at, self.opacity[0]);
                    let eased = match solved {
                        Some((previous, value)) if previous == t => value,
                        _ => ease(curve, t),
                    };
                    alpha = mix(a, b, eased);
                }
            }
        }
        let [x, y, z, u, v] = self.pivot;
        let (x, y) = (b.x + x + u * b.w, b.y + y + v * b.h);
        p.world = M::translation(-x, -y, -z)
            * matrix(ops.0, ops.1, ops.2, b)
            * M::translation(x, y, z)
            * parent;
        p.opacity = alpha;
        p.children = if self.depth > 0. {
            let (x, y) = (b.x + 0.5 * b.w, b.y + 0.5 * b.h);
            M::translation(-x, -y, 0.)
                * M::perspective_projection(self.depth)
                * M::translation(x, y, 0.)
                * p.world
        } else {
            p.world
        };
        (moving, looping)
    }
}
pub(crate) fn project(m: M, b: Box2) -> Option<Box2> {
    if m == ID {
        return Some(b);
    }
    let (mut left, mut top, mut right, mut bottom) = (
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    );
    for (x, y) in [
        (b.x, b.y),
        (b.x + b.w, b.y),
        (b.x, b.y + b.h),
        (b.x + b.w, b.y + b.h),
    ] {
        let w = x * m.M14 + y * m.M24 + m.M44;
        if w <= 0.0001 {
            return None;
        }
        let u = (x * m.M11 + y * m.M21 + m.M41) / w;
        let v = (x * m.M12 + y * m.M22 + m.M42) / w;
        if !u.is_finite() || !v.is_finite() {
            return None;
        }
        left = left.min(u);
        right = right.max(u);
        top = top.min(v);
        bottom = bottom.max(v);
    }
    Some(Box2::new(left, top, right - left, bottom - top))
}
/// Invert the homography on z=0. An edge-on element has no clickable area.
pub(crate) fn contains(m: M, b: Box2, x: f32, y: f32) -> bool {
    if m == ID {
        return b.contains((x, y));
    }
    let (a, c, e) = (m.M11 - x * m.M14, m.M21 - x * m.M24, x * m.M44 - m.M41);
    let (d, f, g) = (m.M12 - y * m.M14, m.M22 - y * m.M24, y * m.M44 - m.M42);
    let det = a * f - c * d;
    if det.abs() < 1e-6 {
        return false;
    }
    let (u, v) = ((e * f - c * g) / det, (a * g - d * e) / det);
    u * m.M14 + v * m.M24 + m.M44 > 0.0001 && b.contains((u, v))
}
#[test]
fn ordered_and_projected() {
    let b = Box2::new(0., 0., 20., 10.);
    let m = matrix(
        &[(0, [30., 0., 0., 0., 0.]), (1, [2., 2., 1., 0., 0.])],
        &[],
        0.,
        b,
    );
    assert_eq!(project(m, b).unwrap(), Box2::new(30., 0., 40., 20.));
    let m = M::rotation_y(40.) * M::perspective_projection(50.);
    assert!(contains(m, b, 6., 4.));
    assert!(!contains(m, b, 19., 4.));
    assert!(!contains(M::default(), b, 0., 0.));
}

#[test]
fn hover_reverses_at_visible_position_and_opacity() {
    let spec = Spec {
        base: &[],
        hover: &[(0, [0., 0., 0., 0.5, 0.]), (1, [2., 2., 1., 0., 0.])],
        opacity: [1., 0.],
        pivot: [0., 0., 0., 0.5, 0.5],
        depth: 0.,
        transition: [(1., 0., 0); 2],
        animation: (0., 0., 0, 1, false, false),
        transforms: &[],
        alpha: &[],
    };
    let b = Box2::new(10., 0., 40., 20.);
    let mut pose = Pose::default();
    let parent = M::translation(5., 0., 0.);
    assert_eq!(
        spec.sample(&mut pose, b, parent, true, 0., 0.),
        (true, false)
    );
    spec.sample(&mut pose, b, parent, true, 0.5, 0.);
    let middle = pose.world;
    assert_eq!(project(middle, b), Some(Box2::new(15., -5., 60., 30.)));
    assert_eq!(pose.opacity, 0.5);
    spec.sample(&mut pose, b, parent, false, 0.5, 0.);
    assert_eq!(pose.world, middle);
    assert_eq!(pose.opacity, 0.5);
    assert_eq!(
        spec.sample(&mut pose, b, parent, false, 1.5, 0.),
        (false, false)
    );
    assert_eq!(pose.world, parent);
    assert_eq!(pose.opacity, 1.);
}

#[test]
fn origin_rotation_and_alternating_keyframes() {
    let spec = Spec {
        base: &[],
        hover: &[],
        opacity: [1., 1.],
        pivot: [0.; 5],
        depth: 0.,
        transition: [(0., 0., 0); 2],
        animation: (2., 1., 0, 2, true, true),
        transforms: &[
            (0., &[]),
            (1., &[(4, [std::f32::consts::PI, 0., 0., 0., 0.])]),
        ],
        alpha: &[(0., 1.), (1., 0.)],
    };
    let b = Box2::new(10., 10., 20., 10.);
    let mut pose = Pose::default();
    for (t, a) in [(0., 1.), (2., 0.5), (3., 0.), (4., 0.5), (5., 1.)] {
        let (_, playing) = spec.sample(&mut pose, b, ID, false, t, t);
        assert_eq!(playing, t < 5.);
        assert_eq!(pose.opacity, a);
        if a == 0.5 {
            assert!(contains(pose.world, b, 5., 25.));
            assert!(!contains(pose.world, b, 25., 15.));
        }
    }
}
