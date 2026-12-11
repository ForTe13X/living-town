//! Farm work courts and the loose items supported by their signed worktops.
use super::*;
use worldgen::regional::{FarmWorkCourt, FarmWorkCourtKind as Kind, FarmWorkCourtZone as Zone};

fn turn(facing: u8) -> Quat {
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing))
}

pub(super) fn draw(
    geom: &mut ChunkGeometry,
    world: &Sandbox,
    court: &FarmWorkCourt,
    point: Point,
    at: Vec3,
    lod: Lod,
) {
    let zone = court.zone_at(point).expect("signed court tile");
    let tint = match (court.kind, zone) {
        (Kind::Packing, Zone::Branch) => [0.70, 0.68, 0.63],
        (Kind::Packing, _) => [0.75, 0.73, 0.68],
        (Kind::Utility, Zone::Branch) => [0.62, 0.62, 0.58],
        (Kind::Utility, _) => [0.60, 0.59, 0.54],
    };
    geom.ground_surfaces
        .with(Surface::FarmConcrete)
        .horizontal(at, Vec2::ONE, color(tint, 1.));
    for (side, (dx, dz)) in SIDES.into_iter().enumerate() {
        if world.tile(Point::new(point.x + dx, point.y + dz)).terrain != Terrain::Pavement {
            pavement_fascia(&mut geom.decor, at, turn(side as u8), color(tint, 0.86));
        }
    }
    if lod == Lod::Far {
        return;
    }

    // Saw-cut expansion joints stay on the signed slab and drain into its bench edge.
    for (dx, dz, x, z, width, length) in [
        (1, 0, 0.493, 0., 0.012, 1.),
        (0, 1, 0., 0.493, 1., 0.012),
        (-1, 0, -0.487, 0., 0.018, 1.),
        (0, -1, 0., -0.487, 1., 0.018),
    ] {
        let beside = court.zone_at(Point::new(point.x + dx, point.y + dz));
        if beside.is_none() || dx >= 0 && dz >= 0 {
            geom.decor.horizontal(
                at + Vec3::new(x, 0.003, z),
                Vec2::new(width, length),
                color(tint, 0.76),
            );
        }
    }

    let yaw = turn(court.facing);
    if point == court.stand {
        let line = match court.kind {
            Kind::Packing => color([0.80, 0.76, 0.63], 0.93),
            Kind::Utility => color([0.85, 0.69, 0.37], 0.91),
        };
        for x in [-0.395, 0.395] {
            geom.decor.oriented_box(
                at + yaw * Vec3::new(x, 0.004, 0.),
                Vec3::new(0.034, 0.002, 0.78),
                yaw,
                line,
            );
        }
    }
    if zone == Zone::Bench {
        let path = match court.kind {
            Kind::Packing => {
                let grate = at + yaw * Vec3::new(0.0, 0.004, 0.334);
                geom.decor.oriented_box(
                    grate,
                    Vec3::new(0.86, 0.003, 0.141),
                    yaw,
                    color([0.18, 0.21, 0.21], 0.9),
                );
                for i in -7..=7 {
                    geom.decor.oriented_box(
                        grate + yaw * Vec3::new(i as f32 * 0.053, 0.003, 0.),
                        Vec3::new(0.013, 0.003, 0.121),
                        yaw,
                        color([0.43, 0.44, 0.41], 0.87),
                    );
                }
                "kits/models/farm130-wash-bench.glb"
            }
            Kind::Utility => "kits/models/farm130-utility-table.glb",
        };
        geom.outdoor_stock.push(outdoor_worktop::Worktop {
            point,
            path,
            pose: Transform::from_translation(at).with_rotation(yaw),
            support: outdoor_worktop::FARM_SUPPORT,
        });
    }
}
