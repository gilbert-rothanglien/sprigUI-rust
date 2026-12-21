//! Small, dependency-free, depth-tested CPU scenes for Sprig image surfaces.
//! Distances use world units and rotations use degrees. The camera looks along +Z.
#[derive(Clone, Copy)]
pub struct Cube {
    center: [f32; 3],
    angle: [f32; 2],
    size: f32,
    color: u32,
}
impl Default for Cube {
    fn default() -> Self {
        Self {
            center: [0.; 3],
            angle: [0.; 2],
            size: 1.,
            color: 0x94cbff,
        }
    }
}
impl Cube {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn at(mut self, x: f32, y: f32, z: f32) -> Self {
        self.center = [x, y, z];
        self
    }
    pub fn rotate(mut self, pitch: f32, yaw: f32) -> Self {
        self.angle = [pitch, yaw];
        self
    }
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
    pub fn color(mut self, rgb: u32) -> Self {
        self.color = rgb;
        self
    }
}

#[derive(Default)]
pub struct Scene {
    cubes: Vec<Cube>,
    bg: u32,
    pixels: Vec<u8>,
    depth: Vec<f32>,
    w: u32,
    h: u32,
}
impl Scene {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn clear(&mut self, rgb: u32) {
        self.cubes.clear();
        self.bg = rgb;
    }
    pub fn add(&mut self, cube: Cube) -> &mut Self {
        self.cubes.push(cube);
        self
    }
    pub fn width(&self) -> u32 {
        self.w
    }
    pub fn height(&self) -> u32 {
        self.h
    }
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Produce opaque BGRA pixels. Reuses color and depth buffers across frames.
    pub fn render(&mut self, w: u32, h: u32) -> Result<(), &'static str> {
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 4096 * 4096 {
            return Err("invalid scene dimensions");
        }
        for c in &self.cubes {
            if !c.size.is_finite()
                || c.size <= 0.
                || !c.angle.iter().chain(&c.center).all(|v| v.is_finite())
                || c.center[2] + 3. <= c.size * 0.867 + 0.01
            {
                return Err("invalid cube or near-plane intersection");
            }
        }
        self.w = w;
        self.h = h;
        let len = (w * h) as usize;
        self.depth.resize(len, 0.);
        self.depth.fill(0.);
        self.pixels.resize(len * 4, 0);
        self.pixels
            .as_chunks_mut::<4>()
            .0
            .fill((self.bg | 0xff000000).to_le_bytes());
        for i in 0..self.cubes.len() {
            let c = self.cubes[i];
            let (sx, cx) = c.angle[0].to_radians().sin_cos();
            let (sy, cy) = c.angle[1].to_radians().sin_cos();
            let rotate = |[x, y, z]: [f32; 3]| {
                let (x, z) = (cy * x + sy * z, cy * z - sy * x);
                [x, cx * y - sx * z, sx * y + cx * z]
            };
            let vertices: [[f32; 3]; 8] = std::array::from_fn(|i| {
                let v = rotate(std::array::from_fn(|axis| {
                    if i & (1 << axis) == 0 { -0.5 } else { 0.5 }
                }));
                let inv = 1. / (3. + c.center[2] + v[2] * c.size);
                let f = 1.55 * w.min(h) as f32 * inv;
                [
                    w as f32 * 0.5 + (c.center[0] + v[0] * c.size) * f,
                    h as f32 * 0.5 - (c.center[1] + v[1] * c.size) * f,
                    inv,
                ]
            });
            for ([a, b, d, e], normal) in [
                ([0, 1, 3, 2], [0., 0., -1.]),
                ([4, 5, 7, 6], [0., 0., 1.]),
                ([0, 2, 6, 4], [-1., 0., 0.]),
                ([1, 3, 7, 5], [1., 0., 0.]),
                ([0, 1, 5, 4], [0., -1., 0.]),
                ([2, 3, 7, 6], [0., 1., 0.]),
            ] {
                let [x, y, z] = rotate(normal);
                let intensity = 0.33 + 0.67 * (-0.36 * x + 0.8 * y - 0.48 * z).max(0.);
                let mut shade = c.color.to_le_bytes();
                for ch in &mut shade[..3] {
                    *ch = (*ch as f32 * intensity) as u8;
                }
                shade[3] = 255;
                self.triangle([vertices[a], vertices[b], vertices[d]], shade);
                self.triangle([vertices[a], vertices[d], vertices[e]], shade);
            }
        }
        Ok(())
    }
    fn triangle(&mut self, [a, b, c]: [[f32; 3]; 3], color: [u8; 4]) {
        let edge = |u: [f32; 3], v: [f32; 3], x: f32, y: f32| {
            (v[0] - u[0]) * (y - u[1]) - (v[1] - u[1]) * (x - u[0])
        };
        let area = edge(a, b, c[0], c[1]);
        if !area.is_finite() || area.abs() < 1e-6 {
            return;
        }
        let bounds = |axis: usize, limit: u32| {
            let lo = a[axis].min(b[axis]).min(c[axis]).floor() as u32;
            let hi = a[axis].max(b[axis]).max(c[axis]).ceil() as u32;
            lo..hi.min(limit)
        };
        for j in bounds(1, self.h) {
            for i in bounds(0, self.w) {
                let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
                let u = edge(b, c, x, y) / area;
                let v = edge(c, a, x, y) / area;
                let t = 1. - u - v;
                if u < 0. || v < 0. || t < -1e-6 {
                    continue;
                }
                let z = u * a[2] + v * b[2] + t * c[2];
                let index = (j * self.w + i) as usize;
                if z > self.depth[index] {
                    self.depth[index] = z;
                    self.pixels[index * 4..index * 4 + 4].copy_from_slice(&color);
                }
            }
        }
    }
}
#[test]
fn depth_rotation_and_reuse() {
    let mut scene = Scene::new();
    let a = Cube::new().color(0xff0000);
    let b = Cube::new().color(0x00ff00).at(0., 0., 1.);
    scene.add(a).add(b).render(80, 80).unwrap();
    let first = scene.pixels().to_vec();
    assert!(first[(40 * 80 + 40) * 4 + 2] > 0);
    let ptr = scene.pixels().as_ptr();
    scene.clear(0);
    scene.add(b).add(a).render(80, 80).unwrap();
    assert_eq!(scene.pixels(), first);
    assert_eq!(scene.pixels().as_ptr(), ptr);
    scene.clear(0);
    scene.add(a.rotate(20., 40.)).render(80, 80).unwrap();
    assert_ne!(scene.pixels(), first);
    assert!(scene.render(0, 10).is_err());
    assert!(scene.render(u32::MAX, u32::MAX).is_err());
    assert!(scene.add(a.size(f32::NAN)).render(16, 16).is_err());
}
