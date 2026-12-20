//! A swept tube mesh, perspective projection and a software depth buffer.
use std::{
    f32::consts::TAU,
    ops::{Add, Mul, Sub},
};
const SEGMENTS: usize = 240;
const SIDES: usize = 48;
pub const TRIANGLES: usize = SEGMENTS * SIDES * 2;

#[derive(Default, Copy, Clone)]
struct V(f32, f32, f32);
impl Add for V {
    type Output = V;
    fn add(self, b: V) -> V {
        V(self.0 + b.0, self.1 + b.1, self.2 + b.2)
    }
}
impl Sub for V {
    type Output = V;
    fn sub(self, b: V) -> V {
        V(self.0 - b.0, self.1 - b.1, self.2 - b.2)
    }
}
impl Mul<f32> for V {
    type Output = V;
    fn mul(self, b: f32) -> V {
        V(self.0 * b, self.1 * b, self.2 * b)
    }
}
impl V {
    fn dot(self, b: V) -> f32 {
        self.0 * b.0 + self.1 * b.1 + self.2 * b.2
    }
    fn cross(self, b: V) -> V {
        V(
            self.1 * b.2 - self.2 * b.1,
            self.2 * b.0 - self.0 * b.2,
            self.0 * b.1 - self.1 * b.0,
        )
    }
    fn unit(self) -> V {
        self * (1. / self.dot(self).sqrt().max(1e-7))
    }
    fn pixel(self) -> [u8; 4] {
        [self.2 as u8, self.1 as u8, self.0 as u8, 255]
    }
}
#[derive(Clone, Copy, Default)]
struct Vertex {
    p: V,
    color: V,
}
#[derive(Clone, Copy)]
struct Model {
    p: V,
    n: V,
    phase: f32,
    rib: f32,
}
fn path(form: usize, t: f32) -> V {
    let (u, v, r, z) = match form {
        0 => (2., 3., 0.47, 0.55),
        1 => (1., 5., 0.26, 0.48),
        _ => (3., 4., 0.5, 0.58),
    };
    let radius = 0.99 + r * (t * v).cos();
    V(
        radius * (u * t).cos(),
        radius * (u * t).sin(),
        z * (v * t).sin(),
    )
}
fn mesh(form: usize) -> Vec<Model> {
    let mut out = Vec::with_capacity(SEGMENTS * SIDES);
    for i in 0..SEGMENTS {
        let t = TAU * i as f32 / SEGMENTS as f32;
        let center = path(form, t);
        let tangent = (path(form, t + 0.001) - path(form, t - 0.001)).unit();
        let a = tangent.cross(V(0., 0., 1.)).unit();
        let b = tangent.cross(a);
        for j in 0..SIDES {
            let angle = j as f32 * TAU / SIDES as f32;
            let n = a * angle.cos() + b * angle.sin();
            let rib = (angle * 12. + t * 6.).cos();
            let radius = [0.31, 0.33, 0.205][form] * (1. + 0.01 * rib);
            out.push(Model {
                p: center + n * radius,
                n,
                phase: t * 3. + angle,
                rib,
            });
        }
    }
    out
}
pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    background: Vec<u8>,
    depth: Vec<f32>,
    model: Vec<Model>,
    projected: Vec<Vertex>,
}
impl Scene {
    pub fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            pixels: vec![],
            background: vec![],
            depth: vec![],
            model: mesh(0),
            projected: vec![Vertex::default(); SEGMENTS * SIDES],
        }
    }
    pub fn change(&mut self, form: usize) {
        self.model = mesh(form);
    }
    fn resize(&mut self, w: u32, h: u32) {
        if (w, h) == (self.width, self.height) {
            return;
        }
        self.width = w;
        self.height = h;
        let len = (w * h) as usize;
        self.pixels.resize(len * 4, 0);
        self.background.resize(len * 4, 0);
        self.depth.resize(len, 0.);
        let span = w.min(h) as f32;
        for (i, p) in self
            .background
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let x = (i as u32 % w) as i32 - (w / 2) as i32;
            let y = (i as u32 / w) as i32 - (h / 2) as i32;
            let r = ((x * x + y * y) as f32).sqrt() / span;
            let halo = (1. - r * 1.55).max(0.);
            let grid = if x % 24 == 0 && y % 24 == 0 { 22. } else { 0. };
            let ring = if (r - 0.43).abs() * span < 0.65 || (r - 0.49).abs() * span < 0.45 {
                8.
            } else {
                0.
            };
            let color =
                V(12., 18., 30.) + V(10., 37., 44.) * halo + V(0.7, 1., 1.1) * (grid + ring);
            p.copy_from_slice(&color.pixel());
        }
    }
    pub fn render(&mut self, w: u32, h: u32, time: f32, yaw: f32, palette: usize, wire: bool) {
        self.resize(w, h);
        self.pixels.copy_from_slice(&self.background);
        self.depth.fill(0.);
        let (s, c) = (yaw + time * 0.57).sin_cos();
        let (u, v) = (0.28 + 0.56 * (time * 0.73).sin()).sin_cos();
        let (roll, rc) = (time * 0.27 - 0.34).sin_cos();
        let rotate = |V(x, y, z): V| {
            let (x, z) = (c * x + s * z, c * z - s * x);
            let (y, z) = (v * y - u * z, v * z + u * y);
            V(rc * x - roll * y, roll * x + rc * y, z)
        };
        let (a, b) = [
            (V(20., 100., 224.), V(60., 255., 189.)),
            (V(216., 35., 117.), V(255., 188., 61.)),
            (V(89., 62., 244.), V(254., 145., 246.)),
        ][palette];
        let focal = w.min(h) as f32 * 1.48;
        let (ox, oy) = (w as f32 * 0.5, h as f32 * 0.5);
        for (dst, m) in self.projected.iter_mut().zip(&self.model) {
            let p = rotate(m.p);
            let n = rotate(m.n);
            let inv = 1. / (6. - p.2);
            let eye = (V(0., 0., 6.) - p).unit();
            let fresnel = (1. - n.dot(eye).abs()).powi(3);
            let light = n.dot(V(-0.46, -0.71, 0.53)).max(0.);
            let spec = n.dot((eye + V(-0.46, -0.71, 0.53)).unit()).max(0.).powi(36);
            let bottom = n.dot(V(0.62, 0.64, 0.45)).max(0.).powi(8);
            let tint = 0.5 + 0.5 * (m.phase + time * 0.64).cos();
            let base = a + (b - a) * tint;
            let color = base
                * ((0.27 + light * 0.8 + bottom * 0.38 + fresnel * 0.8)
                    * (1. + 0.09 * p.2)
                    * (1. + 0.085 * m.rib))
                + V(235., 250., 255.) * (spec * 0.9 + fresnel * 0.18);
            *dst = Vertex {
                p: V(ox + p.0 * focal * inv, oy + p.1 * focal * inv, inv),
                color: color * inv,
            };
        }
        for i in 0..SEGMENTS {
            let row = i * SIDES;
            let next = (i + 1) % SEGMENTS * SIDES;
            for j in 0..SIDES {
                let k = (j + 1) % SIDES;
                let [a, b, c, d] =
                    [row + j, next + j, next + k, row + k].map(|id| self.projected[id]);
                self.triangle(a, b, c, wire);
                self.triangle(a, c, d, wire);
            }
        }
    }
    fn triangle(&mut self, a: Vertex, b: Vertex, c: Vertex, wire: bool) {
        let (u, v) = (b.p - a.p, c.p - a.p);
        let det = u.0 * v.1 - u.1 * v.0;
        if det.abs() < 1e-5 {
            return;
        }
        let minx = a.p.0.min(b.p.0).min(c.p.0).floor().max(0.) as usize;
        let maxx = a.p.0.max(b.p.0).max(c.p.0).ceil().min(self.width as f32) as usize;
        let miny = a.p.1.min(b.p.1).min(c.p.1).floor().max(0.) as usize;
        let maxy = a.p.1.max(b.p.1).max(c.p.1).ceil().min(self.height as f32) as usize;
        let inv = det.recip();
        for y in miny..maxy {
            let dy = y as f32 + 0.5 - a.p.1;
            for x in minx..maxx {
                let dx = x as f32 + 0.5 - a.p.0;
                let s = (dx * v.1 - dy * v.0) * inv;
                let t = (dy * u.0 - dx * u.1) * inv;
                let edge = s.min(t).min(1. - s - t);
                if edge < -0.00001 {
                    continue;
                }
                let z = a.p.2 + s * u.2 + t * v.2;
                let i = y * self.width as usize + x;
                if z <= self.depth[i] {
                    continue;
                }
                self.depth[i] = z;
                let mut color = (a.color * (1. - s - t) + b.color * s + c.color * t) * z.recip();
                if wire {
                    color = if edge < 0.065 {
                        color * 1.6
                    } else {
                        color * 0.11
                    };
                }
                self.pixels[i * 4..i * 4 + 4].copy_from_slice(&color.pixel());
            }
        }
    }
}
