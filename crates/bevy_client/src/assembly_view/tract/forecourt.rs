//! Flush stone paving on the signed path between a civic door and sidewalk.

use super::*;

struct Finish {
    slab: [f32; 3],
    flank: [f32; 3],
    edging: [f32; 3],
    flank_surface: Surface,
}

impl Finish {
    fn for_school(school: DesignSchool) -> Self {
        match school {
            DesignSchool::ArtsAndCrafts => Self {
                slab: [0.83, 0.77, 0.65],
                flank: [0.69, 0.48, 0.39],
                edging: [0.84, 0.76, 0.59],
                flank_surface: Surface::Brick,
            },
            DesignSchool::ArtDeco => Self {
                slab: [0.85, 0.82, 0.77],
                flank: [0.49, 0.46, 0.53],
                edging: [0.89, 0.82, 0.66],
                flank_surface: Surface::Terrazzo,
            },
            DesignSchool::Bauhaus => Self {
                slab: [0.80, 0.81, 0.78],
                flank: [0.49, 0.58, 0.62],
                edging: [0.80, 0.76, 0.62],
                flank_surface: Surface::FrontageBroomConcrete,
            },
        }
    }
}

pub(super) fn paving(
    mesh: &mut Batch,
    court: &NeighborhoodForecourt,
    point: Point,
    at: Vec3,
    school: DesignSchool,
    sample: u64,
    lod: Lod,
) {
    let (across, depth) = local(point, court.hall, court.forward);
    let [dx, dz] = court.forward;
    let finish = Finish::for_school(school);
    let center = across.abs() <= 1;
    let (surface, tint) = if center {
        (Surface::FrontageBroomConcrete, finish.slab)
    } else {
        (finish.flank_surface, finish.flank)
    };
    if lod == Lod::Far {
        mesh.surface_top(at, Vec2::ONE, color(tint, 1.), surface);
        return;
    }

    let forward = Vec3::new(dx as f32, 0., dz as f32);
    let right = Vec3::new(dz as f32, 0., -dx as f32);
    let span = |width, length| {
        if dx == 0 {
            Vec2::new(width, length)
        } else {
            Vec2::new(length, width)
        }
    };
    let stone = color(tint, 0.96 + 0.10 * unit(sample));
    mesh.horizontal(at, Vec2::ONE, color([0.34, 0.32, 0.28], 1.));
    let level = at + Vec3::Y * 0.002;
    if center {
        mesh.surface_top(level, span(0.979, 0.972), stone, surface);
        if depth == -1 {
            mesh.horizontal(
                level + forward * 0.403 + Vec3::Y * 0.001,
                span(0.97, 0.105),
                color(finish.edging, 1.02),
            );
        }
    } else {
        for along in [-0.25, 0.25] {
            mesh.surface_top(level + forward * along, span(0.975, 0.474), stone, surface);
        }
        let edge = across.signum() as f32;
        let side = across.signum();
        let next = Point::new(point.x + dz * side, point.y - dx * side);
        if !(court.min.x..court.max.x).contains(&next.x)
            || !(court.min.y..court.max.y).contains(&next.y)
        {
            mesh.horizontal(
                level + right * (edge * 0.424) + Vec3::Y * 0.002,
                span(0.12, 0.974),
                color(finish.edging, 0.97),
            );
        }
        // The threshold gutters sit on the flanks away from the main route.
        if depth == -1 && across.abs() == 2 {
            let drain = level - forward * 0.18 + Vec3::Y * 0.002;
            mesh.horizontal(drain, span(0.51, 0.17), color([0.22, 0.23, 0.22], 1.));
            for slot in [-0.182, -0.109, -0.036, 0.037, 0.11, 0.183] {
                mesh.horizontal(
                    drain + right * slot + Vec3::Y * 0.001,
                    span(0.024, 0.139),
                    color([0.57, 0.56, 0.48], 1.),
                );
            }
        }
    }
}
