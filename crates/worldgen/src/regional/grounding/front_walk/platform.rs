//! Fitting the top landing to one or more real doorways.
use super::{NonGridBuilding, OrientedBox, WalkCourse, WalkFinish};

#[derive(Clone, Copy)]
pub(super) struct Opening {
    direction: [f64; 2],
    approach: [f64; 2],
    depth: f64,
    offset: f64,
    half: f64,
}

impl Opening {
    pub(super) fn at(b: &NonGridBuilding) -> Option<Self> {
        let entrance = b.entrance();
        let face = usize::from(entrance.side);
        let slot = entrance.openings[face]?;
        let (s, c) = b.obb.angle_rad.sin_cos();
        let direction @ [nx, nz] = [[c, s], [-c, -s], [-s, c], [s, -c]][face];
        let approach = [b.approach_world.x, b.approach_world.y].map(f64::from);
        let dx = approach[0] - b.obb.center[0];
        let dz = approach[1] - b.obb.center[1];
        let sign = if matches!(face, 0 | 3) { -1. } else { 1. };
        Some(Self {
            direction,
            approach,
            depth: dx * nx + dz * nz - f64::from(b.lot_half_mm()[face / 2]) * 0.001,
            offset: sign * f64::from(slot.lo + slot.hi) * 0.0005 - (dx * nz - dz * nx),
            half: f64::from(slot.hi - slot.lo) * 0.0005,
        })
    }

    fn platform(self, floor: f32, margin: f64, lo: f64, hi: f64) -> WalkCourse {
        let mid = (lo + hi) * 0.5;
        let [nx, nz] = self.direction;
        WalkCourse {
            start: [
                self.approach[0] - self.depth * nx + mid * nz,
                self.approach[1] - self.depth * nz - mid * nx,
            ],
            direction: self.direction,
            width_m: hi - lo,
            run_m: (self.depth + margin).max(margin * 1.9),
            top_y: [floor; 2],
            underside_y: floor,
            finish: WalkFinish::Landing,
        }
    }

    pub(super) fn options(self, floor: f32) -> impl Iterator<Item = WalkCourse> {
        // Trim the threshold and the sides first. At an oblique corner,
        // keep the sill and the shoe position even when the outer
        // trim of the whole doorway cannot project into the street.
        let full = [0.36, 0.27, 0.16, 0.06].map(move |m| {
            let wing = (self.half + 0.12).min(0.5 + m);
            let lo = (self.offset - wing).min(-m - 0.14).max(-2.6);
            let hi = (self.offset + wing).max(m + 0.14).min(2.6);
            self.platform(floor, m, lo, hi)
        });
        let compact = [0.32, 0.26, 0.18, 0.10, 0.04]
            .into_iter()
            .flat_map(move |m| {
                let center = self.offset.clamp(-0.36, 0.36);
                [center, -center, 0.0].map(move |bias| {
                    let lo = bias.min(0.) - m;
                    let hi = bias.max(0.) + m;
                    self.platform(floor, m, lo, hi)
                })
            })
            .filter(|c| c.width_m >= 0.43);
        full.into_iter()
            .take(2)
            .chain(compact)
            .chain(full.into_iter().skip(2))
            .chain([self.platform(floor, 0.008, -0.62, 0.62)])
    }
}

/// Common doorways on a row or a corner share the same local axes up
/// to quarter turns. Tile the union once, even for unequal setbacks.
/// With unrelated axes use a conservative cut around the neighbour.
pub(super) fn add_return(courses: &mut Vec<WalkCourse>, landing: WalkCourse) {
    let mut pieces = vec![landing];
    for occupied in courses.iter() {
        pieces = pieces
            .into_iter()
            .flat_map(|c| difference(c, *occupied))
            .collect();
    }
    courses.extend(pieces);
}
/// Facing or side by side, landings in one street frame share a dividing
/// line. The side furthest from this threshold behaves as a wall while
/// fitting the platform and the stairs. Both lots choose the same axis.
pub(super) fn divider(a: &NonGridBuilding, b: &NonGridBuilding) -> Option<OrientedBox> {
    let first = a.approach_world;
    let second = b.approach_world;
    let (dx, dz) = (f64::from(second.x - first.x), f64::from(second.y - first.y));
    if dx.hypot(dz) >= 8. || (a.obb.angle_rad - b.obb.angle_rad).sin().abs() > 1e-6 {
        return None;
    }
    let reference = if a.id < b.id { a } else { b };
    let (s, c) = reference.obb.angle_rad.sin_cos();
    let across = dx * c + dz * s;
    let along = -dx * s + dz * c;
    let use_x = across.abs() >= along.abs();
    let (nx, nz, depth) = if use_x {
        (c, s, across)
    } else {
        (-s, c, along)
    };
    let extent = f64::from(super::REACH) * 2.;
    let step = depth.signum() * extent;
    Some(OrientedBox {
        center: [
            f64::from(first.x) + dx * 0.5 + step * nx,
            f64::from(first.y) + dz * 0.5 + step * nz,
        ],
        half_extents: [extent, extent],
        angle_rad: reference.obb.angle_rad,
    })
}

pub(super) fn cut(a: WalkCourse, wall: OrientedBox) -> Vec<WalkCourse> {
    let (s, c) = wall.angle_rad.sin_cos();
    let [w, d] = wall.half_extents;
    let [x, z] = wall.center;
    let d = d + 0.004;
    difference(
        a,
        WalkCourse {
            start: [x + s * d, z - c * d],
            direction: [-s, c],
            width_m: 2. * (w + 0.004),
            run_m: 2. * d,
            ..a
        },
    )
}

fn difference(a: WalkCourse, b: WalkCourse) -> Vec<WalkCourse> {
    let [nx, nz] = a.direction;
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for x in [-0.5, 0.5] {
        for z in [0., b.run_m] {
            let p = b.point(x * b.width_m, z);
            let (dx, dz) = (p[0] - a.start[0], p[1] - a.start[1]);
            for (k, v) in [dx * nz - dz * nx, dx * nx + dz * nz]
                .into_iter()
                .enumerate()
            {
                lo[k] = lo[k].min(v);
                hi[k] = hi[k].max(v);
            }
        }
    }
    let w = a.width_m * 0.5;
    let x0 = lo[0].clamp(-w, w);
    let x1 = hi[0].clamp(-w, w);
    let z0 = lo[1].clamp(0., a.run_m);
    let z1 = hi[1].clamp(0., a.run_m);
    if x1 - x0 < 1e-7 || z1 - z0 < 1e-7 {
        return vec![a];
    }
    [
        (-w, x0, 0., a.run_m),
        (x1, w, 0., a.run_m),
        (x0, x1, 0., z0),
        (x0, x1, z1, a.run_m),
    ]
    .into_iter()
    .filter(|(left, right, start, end)| right - left > 0.003 && end - start > 0.003)
    .map(|(left, right, start, end)| WalkCourse {
        start: a.point((left + right) * 0.5, start),
        width_m: right - left,
        run_m: end - start,
        ..a
    })
    .collect()
}
