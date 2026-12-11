//! Finishes fitted to the signed private cells between a home and its sidewalk.

use super::*;
use worldgen::regional::{ResidentialWalkCell, ResidentialWalkFinish};

const EDGE: f32 = 0.105;
const JOINT: f32 = 0.006;

pub(super) fn draw(
    geom: &mut ChunkGeometry,
    cell: ResidentialWalkCell,
    point: Point,
    origin: Point,
    lod: Lod,
    seed: u64,
) {
    let open = SIDES.map(|(dx, dz)| {
        let neighbor = Point::new(point.x + dx, point.y + dz);
        neighbor == cell.previous || neighbor == cell.next
    });
    let key = visual_sample(seed, point);
    let center = ground(point) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    let joints = color([0.50, 0.47, 0.41], 1.0);
    geom.decor
        .horizontal(center - Vec3::Y * 0.013, Vec2::ONE, joints);
    for (side, connection) in open.into_iter().enumerate() {
        if !connection {
            let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
            pavement_fascia(&mut geom.decor, center - Vec3::Y * 0.003, rotation, joints);
        }
    }
    let surface = match cell.finish {
        ResidentialWalkFinish::BroomConcrete => Surface::FrontageBroomConcrete,
        ResidentialWalkFinish::Limestone => Surface::ResidentialLimestone,
    };
    let body = if geom.habitat_trees {
        geom.ground_surfaces.with(surface)
    } else {
        &mut geom.ground
    };
    let sill_tint = match cell.finish {
        ResidentialWalkFinish::BroomConcrete => {
            let inset = open.map(|connection| if connection { JOINT } else { 0. });
            panel(
                body,
                center,
                bounds(inset),
                color([0.71, 0.69, 0.645], 0.965 + 0.07 * unit(key)),
            );
            [0.59, 0.56, 0.49]
        }
        ResidentialWalkFinish::Limestone => {
            let inset = open.map(|connection| if connection { JOINT } else { EDGE + JOINT });
            flags(
                body,
                center,
                bounds(inset),
                cell.next.x == point.x,
                key,
                lod,
            );
            edging(&mut geom.decor, center, open, key, lod);
            [0.65, 0.61, 0.51]
        }
    };
    if cell.previous == cell.door && lod != Lod::Far {
        let toward_door = ground(cell.door) - ground(point);
        let size = if cell.door.x == point.x {
            Vec2::new(0.77, 0.232)
        } else {
            Vec2::new(0.232, 0.77)
        };
        geom.decor.horizontal(
            center + toward_door * 0.38 + Vec3::Y * 0.002,
            size,
            color(sill_tint, 1.),
        );
    }
}

fn bounds([north, east, south, west]: [f32; 4]) -> [Vec2; 2] {
    [
        Vec2::new(-0.5 + west, -0.5 + north),
        Vec2::new(0.5 - east, 0.5 - south),
    ]
}

fn panel(mesh: &mut Batch, center: Vec3, [lo, hi]: [Vec2; 2], tint: Tint) {
    let p = (lo + hi) * 0.5;
    mesh.horizontal(center + Vec3::new(p.x, 0., p.y), hi - lo, tint);
}

fn flags(mesh: &mut Batch, center: Vec3, clear: [Vec2; 2], along_z: bool, key: u64, lod: Lod) {
    let stone = |value| color([0.70, 0.674, 0.622], value);
    if lod == Lod::Far {
        panel(mesh, center, clear, stone(1.));
        return;
    }
    let orient = |p: Vec2| if along_z { p } else { Vec2::new(p.y, p.x) };
    let [lo, hi] = clear.map(orient);
    let seam = lo.y + (hi.y - lo.y) * (0.44 + 0.12 * unit(key >> 8));
    let rows = [(lo.y, seam - JOINT), (seam + JOINT, hi.y)];
    for (row, (start, end)) in rows.into_iter().enumerate() {
        let fraction = if (row == 0) == (key & 1 == 0) {
            0.35
        } else {
            0.64
        };
        let across = lo.x + (hi.x - lo.x) * fraction;
        let slabs = [(lo.x, across - JOINT), (across + JOINT, hi.x)];
        for (col, (left, right)) in slabs.into_iter().enumerate() {
            let tone = 0.925 + 0.15 * unit(key.rotate_right((row * 17 + col * 11) as u32));
            panel(
                mesh,
                center,
                [
                    orient(Vec2::new(left, start)),
                    orient(Vec2::new(right, end)),
                ],
                stone(tone),
            );
        }
    }
}

fn edging(mesh: &mut Batch, center: Vec3, open: [bool; 4], key: u64, lod: Lod) {
    for (side, connection) in open.into_iter().enumerate() {
        if connection {
            continue;
        }
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
        // The east and west courses own the corners of a turning tile.
        let trim = |neighbor: usize| {
            if side % 2 == 0 && !open[neighbor] {
                EDGE
            } else {
                0.
            }
        };
        let lo = -0.5 + trim((side + 3) % 4);
        let hi = 0.5 - trim((side + 1) % 4);
        let count = if lod == Lod::Far { 1 } else { 4 };
        let length = (hi - lo) / count as f32;
        for i in 0..count {
            let tone = 0.89 + 0.22 * unit(key.rotate_right((side * 13 + i * 9) as u32));
            mesh.oriented_box(
                center
                    + rotation
                        * Vec3::new(lo + length * (i as f32 + 0.5), -0.008, EDGE * 0.5 - 0.5),
                Vec3::new(length - JOINT, 0.016, EDGE - 0.004),
                rotation,
                color([0.55, 0.355, 0.278], tone),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slabs_and_edging_stay_within_the_owned_cell_at_straight_and_turning_contacts() {
        let origin = Point::new(-32, -64);
        let point = Point::new(-32, -63);
        let local = ground(point) - ground(origin);
        for (index, (from_x, from_z)) in SIDES.into_iter().enumerate() {
            for (to_x, to_z) in SIDES.into_iter().skip(index + 1) {
                let previous = Point::new(point.x + from_x, point.y + from_z);
                let next = Point::new(point.x + to_x, point.y + to_z);
                for lod in [Lod::Near, Lod::Far] {
                    for finish in [
                        ResidentialWalkFinish::BroomConcrete,
                        ResidentialWalkFinish::Limestone,
                    ] {
                        let mut geom = ChunkGeometry::default();
                        let cell = ResidentialWalkCell {
                            door: previous,
                            previous,
                            next,
                            finish,
                        };
                        draw(&mut geom, cell, point, origin, lod, 42);
                        assert!(!geom.ground.indices.is_empty());
                        assert!(
                            geom.ground
                                .positions
                                .iter()
                                .chain(&geom.decor.positions)
                                .all(|&p| {
                                    let p = Vec3::from_array(p) - local;
                                    p.x.abs().max(p.z.abs()) <= 0.5001
                                        && p.y <= PAVEMENT_HEIGHT + 0.0021
                                })
                        );
                        for (dx, dz) in [(from_x, from_z), (to_x, to_z)] {
                            let toward_contact = Vec3::new(dx as f32, 0., dz as f32);
                            assert!(geom.ground.positions.iter().any(|&p| {
                                let p = Vec3::from_array(p) - local;
                                p.dot(toward_contact) >= 0.5 - JOINT - 0.0001
                            }));
                        }
                    }
                }
            }
        }
    }
}
