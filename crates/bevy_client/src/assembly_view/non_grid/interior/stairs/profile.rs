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
    pub const STRINGER: f32 = 0.112;

    pub fn stringer(self, side: f32, edge: f32) -> [Vec3; 2] {
        // Members end a half-section plus a fitting tolerance inside
        // the landing. Follow the same inset on the handrail above.
        let shift = Vec3::X * (edge * (self.width * 0.25 - 0.078));
        let inset = Vec3::Z * side * (Self::STRINGER * 0.5 + 0.004);
        [
            self.run(side, 0.) + shift + inset,
            self.run(side, 1.) + shift - inset,
        ]
    }

    pub fn turn_rail(self) -> std::ops::Range<usize> {
        let count = self.count();
        let opening = (0.065 * count as f32).ceil() as usize;
        opening..count - opening
    }

    pub fn knob(self, i: usize) -> Vec3 {
        let t = i as f32 / self.count() as f32;
        Self::arc(t, self.radius() - 0.038, self.rise * t + 0.89)
    }

    fn rails(self, frame: Frame) -> Vec<stairwell::Rail> {
        if self.spiral {
            let span = self.turn_rail();
            return vec![stairwell::Rail {
                right: true,
                start: span.start,
                count: span.len(),
                points: (span.start..=span.end)
                    .map(|i| frame.point(self.knob(i)))
                    .collect(),
            }];
        }
        let count = self.count() / 2;
        let mut rails = Vec::with_capacity(4);
        for side in [-1., 1.] {
            for edge in [-1., 1.] {
                let points = self
                    .stringer(side, edge)
                    .map(|p| frame.point(p + Vec3::Y * stairwell::TOP));
                rails.push(stairwell::Rail {
                    right: side * edge < 0.,
                    // The two stations across the half landing have
                    // no sloping rail. Release before changing runs.
                    start: if side < 0. { 0 } else { count + 2 },
                    count,
                    points: points.into(),
                });
            }
        }
        rails
    }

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

use crate::assembly_view::stairwell;

pub(crate) fn town_flight(world: &Sandbox, from: i8, to: i8) -> Option<stairwell::Flight> {
    let b = world.active_non_grid_building()?;
    let fx = world.active_non_grid_fixtures()?;
    let core = fx.floor(from)?.core?;
    if fx.stair_tile != world.player() || fx.floor(to)?.core != Some(core) {
        return None;
    }
    let rise = non_grid_storey_height(&b);
    Some(plan(&b, fx.stair_tile, core, rise, from.min(to)))
}
pub(in crate::assembly_view::non_grid) fn plan(
    b: &NonGridBuilding,
    landing: Point,
    core: StairCore,
    rise: f32,
    lower: i8,
) -> stairwell::Flight {
    let [x, z] = b.interior_point_mm(landing);
    let rot = Quat::from_rotation_y(-(b.obb.angle_rad as f32));
    let frame = Frame {
        origin: rot * -planar([x, z]),
        rot,
    }
    .aligned(core.bounds, core.quarter_turns);
    let profile = Profile::new(core, rise);
    let boards = profile.path().into_iter().map(|p| frame.point(p));
    let mut flight = stairwell::Flight::new(stairwell::Layout::Core(lower), boards, Vec3::Y * rise);
    flight.rails = profile.rails(frame);
    flight
}
