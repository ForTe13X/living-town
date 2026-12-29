//! One flight measured in the stair's own frame. The mesh and the moving
//! actor take their dimensions, tread stations and half-landing from here.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Profile {
    pub width: f32,
    pub depth: f32,
    pub rise: f32,
    pub spiral: bool,
}

impl Profile {
    pub const LANDING: f32 = 0.84;

    pub fn new(core: StairCore, rise: f32) -> Self {
        let mut size = core.bounds.size();
        if core.quarter_turns % 2 == 1 {
            size.swap(0, 1);
        }
        Self {
            width: size[0] as f32 * MM,
            depth: size[1] as f32 * MM,
            rise,
            spiral: core.spiral,
        }
    }

    pub fn count(self) -> usize {
        if self.spiral {
            (self.rise / 0.19).ceil() as usize
        } else {
            2 * (self.rise / 0.375).ceil() as usize
        }
    }

    pub fn radius(self) -> f32 {
        self.width.min(self.depth) * 0.5 - 0.03
    }

    pub fn walk_radius(self) -> f32 {
        self.radius() * 0.63
    }

    pub fn arc(t: f32, r: f32, y: f32) -> Vec3 {
        let a = 0.18 + t * (std::f32::consts::TAU - 0.36);
        let (s, c) = a.sin_cos();
        Vec3::new(s * r, y, c * r)
    }

    pub fn run(self, side: f32, t: f32) -> Vec3 {
        let section = self.depth - Self::LANDING;
        let x = side * self.width * 0.25;
        let front = self.depth * 0.5;
        if side < 0. {
            Vec3::new(x, self.rise * 0.5 * t, front - section * t)
        } else {
            Vec3::new(x, self.rise * 0.5 * (1. + t), front - section * (1. - t))
        }
    }

    /// Centre of tread i, from floor to floor. The contact sits on its top.
    fn tread(self, i: usize) -> Vec3 {
        let count = self.count();
        if self.spiral {
            return Self::arc(
                (i as f32 + 0.5) / count as f32,
                self.walk_radius(),
                self.rise * (i + 1) as f32 / count as f32,
            );
        }
        let half = count / 2;
        let side = if i < half { -1. } else { 1. };
        let t = ((i % half) as f32 + 0.5) / half as f32;
        self.run(side, t) + Vec3::Y * (self.rise * 0.5 / count as f32)
    }

    fn path(self) -> Vec<Vec3> {
        let mut points = Vec::with_capacity(self.count() + 4);
        for i in 0..self.count() {
            if !self.spiral && i == self.count() / 2 {
                let mid = self.run(-1., 1.) - Vec3::Z * Self::LANDING * 0.44;
                points.extend([mid, mid * Vec3::new(-1., 1., 1.)]);
            }
            points.push(self.tread(i));
        }
        points
    }
}

/// Presentation only. The action still commits once at the shared landing.
/// Keep offsets small until sampling to preserve centimetres after rebasing.
pub(crate) struct TownFlight {
    pub lower: i8,
    samples: Vec<(f32, Vec3)>,
    length: f32,
}

impl TownFlight {
    pub(crate) fn between(world: &Sandbox, from: i8, to: i8) -> Option<Self> {
        let b = world.active_non_grid_building()?;
        let fx = world.active_non_grid_fixtures()?;
        let core = fx.floor(from)?.core?;
        if fx.stair_tile != world.player() || fx.floor(to)?.core != Some(core) {
            return None;
        }
        let rise = non_grid_storey_height(&b);
        Some(Self::plan(&b, fx.stair_tile, core, rise, from.min(to)))
    }

    pub(in crate::assembly_view::non_grid) fn plan(
        b: &NonGridBuilding,
        landing: Point,
        core: StairCore,
        rise: f32,
        lower: i8,
    ) -> Self {
        let [x, z] = b.interior_point_mm(landing);
        let rot = Quat::from_rotation_y(-(b.obb.angle_rad as f32));
        let frame = Frame {
            origin: rot * -planar([x, z]),
            rot,
        }
        .aligned(core.bounds, core.quarter_turns);
        let mut samples = vec![(0., Vec3::ZERO)];
        let mut length = 0.;
        let mut prev = Vec3::ZERO;
        for p in Profile::new(core, rise)
            .path()
            .into_iter()
            .map(|p| frame.point(p))
            .chain([Vec3::Y * rise])
        {
            length += p.distance(prev);
            samples.push((length, p));
            prev = p;
        }
        Self {
            lower,
            samples,
            length,
        }
    }

    pub(crate) fn seconds(&self) -> f32 {
        (self.length / 1.44).clamp(3.4, 7.2)
    }

    pub(crate) fn foot_lifts(&self, along: f32, sign: f32, forward: [f32; 2]) -> [f32; 2] {
        let level = self.sample(along).y;
        forward.map(|d| (self.sample(along + sign * d / self.length).y - level).clamp(-0.22, 0.26))
    }

    pub(crate) fn sample(&self, t: f32) -> Vec3 {
        let station = t.clamp(0., 1.) * self.length;
        let i = self
            .samples
            .partition_point(|(s, _)| *s < station)
            .clamp(1, self.samples.len() - 1);
        let (a, p) = self.samples[i - 1];
        let (b, q) = self.samples[i];
        let t = (station - a) / (b - a).max(0.0001);
        let mut position = p.lerp(q, t);
        position.y = p.y + (q.y - p.y) * (t * t * (3. - 2. * t));
        position
    }
}
