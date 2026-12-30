pub const MAX_SIDE: f64 = 48.;
pub const DEFAULT_SIDE: f64 = 24.;
pub const DEFAULT_FOCUS: f64 = 80.;
pub const MAX_FOCUS: f64 = 200.;
pub const MIN_SIDE: f64 = 8.;
#[derive(Clone, Copy)]
pub struct Focus {
    pub radius: f64,
    tangent: f64,
}
impl Focus {
    pub fn new(side: Option<f64>, percent: Option<f64>) -> Self {
        let valid = |v: Option<f64>, fallback: f64, min: f64, max: f64| {
            v.filter(|n| n.is_finite())
                .unwrap_or(fallback)
                .clamp(min, max)
        };
        Self {
            radius: valid(side, DEFAULT_SIDE, MIN_SIDE, MAX_SIDE) * 0.5,
            tangent: 0.24 * (valid(percent, DEFAULT_FOCUS, 0., MAX_FOCUS) / 100.),
        }
    }
    pub fn limit(self, distance: f64) -> f64 {
        let near = 4_f64.min(self.radius * 0.5);
        self.tangent
            * ((self.radius - distance) / (self.radius - near))
                .clamp(0., 1.)
                .powi(2)
    }
}

pub type Rect = [f32; 4];
pub fn ratio(hp: f32, max: f32) -> Option<f32> {
    if !hp.is_finite() || !max.is_finite() || max <= 0. || hp <= 0. {
        return None;
    }
    Some((hp / max).min(1.))
}
pub fn number(n: f32) -> String {
    if n >= 1_000_000. {
        format!("{:.1}M", n / 1_000_000.)
    } else if n >= 10_000. {
        format!("{:.1}k", n / 1000.)
    } else if n > 0. && n < 0.1 {
        "<0.1".into()
    } else {
        format!("{n:.1}").trim_end_matches(".0").to_string()
    }
}
// Widths in GUI pixels. Without armor, the divider disappears too.
pub fn widths(width: f32, scale: f32, armor_text: f32) -> (f32, f32, f32) {
    let edge = (2. * scale).round().max(1.);
    let inner = width - 2. * edge;
    if armor_text <= 0. {
        return (edge, inner, 0.);
    }
    let armor = ((armor_text + 6.).max(20.) * scale)
        .ceil()
        .min((inner * 0.42).floor());
    (edge, inner - armor - edge, armor)
}

#[derive(Default, Clone, Copy)]
pub struct Trail {
    start: f32,
    age: u8,
}
impl Trail {
    pub fn update(&mut self, old: f32, new: f32) {
        self.start = if new < old { self.value(old, 0.) } else { new };
        self.age = 0;
    }
    pub fn tick(&mut self) {
        self.age = self.age.saturating_add(1)
    }
    pub fn value(&self, hp: f32, partial: f32) -> f32 {
        let t = ((self.age as f32 + partial - 4.) / 9.).clamp(0., 1.);
        hp + (self.start - hp).max(0.) * (1. - t).powi(2)
    }
}
pub type Pos = [f64; 3];
type Matrix = [f32; 16];
fn cross(a: Pos, b: Pos) -> Pos {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: Pos, b: Pos) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
pub fn in_cube(player: Pos, feet: Pos, radius: f64) -> bool {
    (0..3).all(|i| (player[i] - feet[i]).abs() <= radius)
}
pub struct Frame {
    camera: Pos,
    rows: [Pos; 3],
    offset: Pos,
    pub origin: Pos,
    pub dir: Pos,
}
impl Frame {
    // Use the same clip-space X, Y and W for aiming and placement, including view bob.
    pub fn new(camera: Pos, view: Matrix, projection: Matrix) -> Option<Self> {
        let clip = [0, 1, 3].map(|r| {
            std::array::from_fn::<_, 4, _>(|col| {
                (0..4)
                    .map(|k| projection[k * 4 + r] as f64 * view[col * 4 + k] as f64)
                    .sum::<f64>()
            })
        });
        let rows = clip.map(|v| [v[0], v[1], v[2]]);
        let offset = clip.map(|v| v[3]);
        let [x, y, w] = rows;
        // Intersect the planes X=Y=0. W increases toward the visible half-space.
        let u = cross(y, w);
        let v = cross(w, x);
        let z = cross(x, y);
        let det = dot(w, z);
        if !det.is_finite() || det.abs() < 1e-10 {
            return None;
        }
        let origin = std::array::from_fn(|i| camera[i] - dot(offset, [u[i], v[i], z[i]]) / det);
        let dir = z.map(|k| k * det.signum() / dot(z, z).sqrt());
        Some(Self {
            camera,
            rows,
            offset,
            origin,
            dir,
        })
    }
    pub fn screen(&self, at: Pos, [width, height]: [f32; 2]) -> Option<[f32; 2]> {
        let p = std::array::from_fn(|i| at[i] - self.camera[i]);
        let [x, y, w] = std::array::from_fn(|i| dot(self.rows[i], p) + self.offset[i]);
        if w <= 0. || x.abs() > w || y.abs() > w {
            return None;
        }
        Some([
            (1. + (x / w) as f32) * width * 0.5,
            (1. - (y / w) as f32) * height * 0.5,
        ])
    }
    // Return angular error (squared tangent), depth and a point on the real box for occlusion.
    pub fn aim(
        &self,
        bounds: [Pos; 2],
        player: Pos,
        feet: Pos,
        focus: Focus,
    ) -> Option<(f64, f64, Pos)> {
        let ray = |t: f64| std::array::from_fn::<_, 3, _>(|i| self.origin[i] + self.dir[i] * t);
        if let Some(t) = self.hit(bounds) {
            return Some((0., t, ray(t)));
        }
        let delta = std::array::from_fn(|i| feet[i] - player[i]);
        let distance_sq = dot(delta, delta);
        if focus.tangent == 0. || distance_sq >= focus.radius * focus.radius {
            return None;
        }
        let [lo, hi] = bounds;
        let center = std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5 - self.origin[i]);
        let depth = dot(center, self.dir);
        if depth <= 0. {
            return None;
        }
        // Measure the miss from the body at model depth, not from its center or name tag.
        let p = ray(depth);
        let contact: Pos = std::array::from_fn(|i| p[i].clamp(lo[i], hi[i]));
        let offset = std::array::from_fn(|i| contact[i] - self.origin[i]);
        let along = dot(offset, self.dir);
        if along <= 0. {
            return None;
        }
        let lateral = cross(offset, self.dir);
        let error = dot(lateral, lateral) / (along * along);
        let limit = focus.limit(distance_sq.sqrt());
        (error <= limit * limit).then_some((error, along, contact))
    }
    pub fn hit(&self, [lo, hi]: [Pos; 2]) -> Option<f64> {
        let mut near = 0.0_f64;
        let mut far = f64::INFINITY;
        for i in 0..3 {
            let d = self.dir[i];
            let eye = self.origin[i];
            if d.abs() < 1e-9 {
                if eye < lo[i] || eye > hi[i] {
                    return None;
                }
            } else {
                let a = (lo[i] - eye) / d;
                let b = (hi[i] - eye) / d;
                near = near.max(a.min(b));
                far = far.min(a.max(b));
                if near > far {
                    return None;
                }
            }
        }
        Some(near)
    }
}
pub fn anchored([x, y]: [f32; 2]) -> Rect {
    [x - 45., y - 16., 90., 16.]
}
pub fn tint(color: u32, covered: bool) -> u32 {
    if covered {
        // Keep 60% opacity under cover.
        (color & 0x00ffffff) | 0x99000000
    } else {
        color
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ceiling_opacity() {
        assert_eq!(tint(0xffe33931, true), 0x99e33931);
        assert_eq!(tint(0xffe33931, false), 0xffe33931);
    }
    #[test]
    fn invalid() {
        for (h, m) in [(0., 20.), (1., 0.), (f32::NAN, 5.), (5., f32::INFINITY)] {
            assert!(ratio(h, m).is_none())
        }
    }
    #[test]
    fn health() {
        assert_eq!(ratio(16., 20.), Some(0.8));
        assert_eq!(ratio(100., 20.), Some(1.));
    }
    #[test]
    fn bands() {
        assert_eq!(widths(90., 1., 12.), (2., 64., 20.));
        assert_eq!(widths(90., 1., 0.), (2., 86., 0.));
        for n in 58..109 {
            let scale = n as f32 / 100.;
            let w = (90. * scale).round();
            let (e, h, a) = widths(w, scale, 18.);
            assert_eq!(3. * e + h + a, w);
            assert!(a >= 18. * scale && h > 0.);
        }
    }
    #[test]
    fn numerals() {
        assert_eq!(number(20.), "20");
        assert_eq!(number(19.6), "19.6");
        assert_eq!(number(0.01), "<0.1");
        assert_eq!(number(12500.), "12.5k");
    }
    #[test]
    fn cube_edges() {
        assert!(in_cube([0.; 3], [12., -12., 12.], 12.));
        assert!(!in_cube([0.; 3], [0., 12.01, 0.], 12.));
    }
    fn frame(dx: f32) -> Frame {
        let m = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., dx, 0., 0., 1.,
        ];
        let p = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 0., -1., 0., 0., 1., 0.,
        ];
        Frame::new([0.; 3], m, p).unwrap()
    }
    #[test]
    fn center_ray() {
        let f = frame(0.);
        assert_eq!(f.hit([[-1., -1., -8.], [1., 1., -6.]]), Some(6.));
        assert_eq!(f.hit([[0.01, -1., -8.], [1., 1., -6.]]), None);
        assert_eq!(f.hit([[-1., -1., 6.], [1., 1., 8.]]), None);
    }
    #[test]
    fn focus_falloff() {
        let f = frame(0.);
        let pick = |x: f64, z: f64| {
            f.aim(
                [[x - 0.3, -1.6, -z - 0.3], [x + 0.3, 0.35, -z + 0.3]],
                [0.; 3],
                [x, 0., -z],
                Focus::new(None, None),
            )
        };
        assert!(pick(0.9, 4.).is_some());
        assert!(pick(1.6, 4.).is_none());
        assert!(pick(0.65, 8.).is_some());
        assert!(pick(0.9, 8.).is_none());
        assert!(pick(0.31, 11.9).is_none());
        assert!(pick(0., 12.).unwrap().0 < pick(0.9, 4.).unwrap().0);
        assert!(pick(0., -2.).is_none());
        assert!(pick(0.9, 4.).unwrap().2[0] >= 0.60);
    }
    #[test]
    fn settings() {
        let f = Focus::new(Some(f64::NAN), Some(f64::INFINITY));
        assert_eq!(f.radius, 12.);
        assert_eq!(f.limit(4.), 0.192);
        assert_eq!(f.limit(8.), 0.048);
        let small = Focus::new(Some(0.), Some(500.));
        assert_eq!(small.radius, 4.);
        assert_eq!(small.limit(2.), 0.48);
        assert_eq!(small.limit(4.), 0.);
        let large = Focus::new(Some(80.), Some(0.));
        assert_eq!(large.radius, 24.);
        assert!(in_cube([0.; 3], [0., 0., 23.], large.radius));
        assert!(!in_cube([0.; 3], [0., 0., 23.], f.radius));
        let b = [[0.1, -1., -4.], [0.6, 1., -3.]];
        assert!(frame(0.).aim(b, [0.; 3], [0.35, 0., -3.5], large).is_none());
        assert!(frame(0.).aim(b, [0.; 3], [0.35, 0., -3.5], f).is_some());
        assert!(
            frame(0.)
                .aim([[-0.1, -1., -4.], [0.6, 1., -3.]], [0.; 3], [0.; 3], large)
                .is_some()
        );
    }
    #[test]
    fn near_focus_default_and_saved_values() {
        let default = Focus::new(None, None);
        let old = Focus::new(None, Some(100.));
        let b = [[0.84, -1., -4.3], [1.44, 1., -3.7]];
        let aim = |focus| frame(0.).aim(b, [0.; 3], [1.14, 0., -4.], focus);
        assert!(aim(default).is_none());
        assert!(aim(old).is_some());
        for d in 0..=12 {
            assert_eq!(
                default.limit(d as f64),
                Focus::new(None, Some(80.)).limit(d as f64)
            );
            assert!(default.limit(d as f64) >= default.limit(d as f64 + 1.));
        }
        assert_eq!(default.limit(12.), 0.);
    }
    #[test]
    fn camera_motion() {
        let f = frame(0.25);
        assert_eq!(f.origin, [-0.25, 0., 0.]);
        assert_eq!(
            f.screen([-0.25, 0., -10.], [500., 300.]),
            Some([250., 150.])
        );
        assert_eq!(f.screen([0., 0., 2.], [500., 300.]), None);
    }
    #[test]
    fn no_snapping_or_scaling() {
        for depth in [2., 8., 23.] {
            let f = frame(0.);
            let pt = f.screen([0.003, 0.001, -depth], [500., 300.]).unwrap();
            let [x, y, w, h] = anchored(pt);
            assert_eq!([w, h], [90., 16.]);
            assert!(x.fract() != 0. && y.fract() != 0.);
        }
    }
    #[test]
    fn animation() {
        let mut trail = Trail::default();
        trail.update(20., 13.);
        for _ in 0..4 {
            trail.tick();
            assert_eq!(trail.value(13., 0.), 20.)
        }
        let mut prev = 20.;
        for _ in 0..9 {
            trail.tick();
            let curr = trail.value(13., 0.);
            assert!(curr < prev && curr >= 13.);
            prev = curr
        }
        assert_eq!(prev, 13.);
    }
    #[test]
    fn successive_damage_and_heal() {
        let mut t = Trail::default();
        t.update(20., 16.);
        t.update(16., 6.);
        assert_eq!(t.value(6., 0.), 20.);
        t.update(6., 12.);
        assert_eq!(t.value(12., 0.), 12.);
    }
}
