//! Signed public-facing admissions furniture and floor wayfinding.
use super::*;
use worldgen::{
    PropSlot,
    regional::{HospitalAdmission, HospitalAdmissionDirectory, HospitalAdmissionTier},
};

const LOW: &str = "kits/models/admissions195-counter-low.glb";
const HIGH: &str = "kits/models/admissions195-counter-high.glb";
const SEAT: &str = "kits/models/admissions195-chair.glb";
const INK: [f32; 3] = [0.15, 0.30, 0.29];
const LETTERS: [f32; 3] = [0.94, 0.92, 0.82];

pub(super) fn at<'a>(world: &'a Sandbox, plan: &BuildingPlan) -> &'a [HospitalAdmission] {
    if plan.kind != BuildingKind::Hospital {
        return &[];
    }
    match world.worldgen() {
        WorldSource::Region(region) => region.hospital_admissions(plan.id),
        _ => &[],
    }
}

fn forward(slot: PropSlot) -> Vec3 {
    let (x, z) = SIDES[slot.facing as usize];
    Vec3::new(x as f32, 0., z as f32)
}

fn supported(slot: PropSlot, origin: Vec3, path: &'static str) -> ImportedFixture {
    let normal = forward(slot);
    ImportedFixture {
        path,
        pose: Transform::from_translation(ground(slot.point) - origin + Vec3::Y * FLOOR)
            .with_rotation(Quat::from_rotation_y(normal.x.atan2(normal.z))),
    }
}

pub(super) fn fixture(
    fittings: &[HospitalAdmission],
    slot: &PropSlot,
    origin: Vec3,
) -> Option<ImportedFixture> {
    for fitting in fittings {
        for (desk, path) in fitting.desk.into_iter().zip([LOW, HIGH]) {
            if desk.point == slot.point {
                return Some(supported(desk, origin, path));
            }
        }
        if let Some(seat) = fitting
            .seats
            .iter()
            .chain(std::iter::once(&fitting.clerk_seat))
            .find(|seat| seat.point == slot.point)
        {
            return Some(supported(*seat, origin, SEAT));
        }
    }
    None
}

pub(super) fn floor(
    batch: &mut Batch,
    floor: &FloorPlan,
    fitting: &HospitalAdmission,
    p: Point,
    at: Vec3,
) {
    let scheme = match fitting.tier {
        HospitalAdmissionTier::Compact => [0.75, 0.79, 0.73],
        HospitalAdmissionTier::Standard => [0.81, 0.79, 0.71],
    };
    let waiting = p == fitting.companion || fitting.seats.iter().any(|seat| p == seat.point);
    let tint = if waiting {
        mix_color(scheme, [0.41, 0.57, 0.52], 0.40)
    } else {
        color(scheme, 1.)
    };
    batch.horizontal(at, Vec2::ONE, tint);
    let edging = mix_color(scheme, INK, 0.52);
    for (dx, dz) in SIDES {
        if floor.cell(Point::new(p.x + dx, p.y + dz)) == Some(FloorCellKind::Wall) {
            let border = at + Vec3::new(dx as f32 * 0.455, 0.002, dz as f32 * 0.455);
            let size = if dx == 0 {
                Vec2::new(1., 0.090)
            } else {
                Vec2::new(0.090, 1.)
            };
            batch.horizontal(border, size, edging);
        }
    }

    let marker = mix_color(scheme, INK, 0.76);
    let queue = &fitting.queue;
    if let Some(i) = queue.iter().position(|&q| q == p) {
        let mark = at + Vec3::Y * 0.003;
        batch.horizontal(mark, Vec2::splat(0.098), marker);
        for q in [
            i.checked_sub(1).map(|index| queue[index]),
            queue.get(i + 1).copied(),
        ]
        .into_iter()
        .flatten()
        {
            let delta = ground(q) - ground(p);
            if delta.length_squared() == 1. {
                let size = if delta.x == 0. {
                    Vec2::new(0.098, 0.5)
                } else {
                    Vec2::new(0.5, 0.098)
                };
                batch.horizontal(mark + delta * 0.25, size, marker);
            }
        }
    }
    if let Some(i) = fitting.visitor.iter().position(|&point| point == p) {
        let point = at + Vec3::Y * 0.003;
        let axis = forward(fitting.desk[i]);
        let along = Vec3::Y.cross(axis);
        let size = if axis.x == 0. {
            Vec2::new(0.51, 0.072)
        } else {
            Vec2::new(0.072, 0.51)
        };
        batch.horizontal(point - axis * 0.22, size, marker);
        let end_size = Vec2::new(size.y, size.x) * 0.36;
        for sign in [-1., 1.] {
            batch.horizontal(
                point - axis * 0.155 + along * (0.219 * sign),
                end_size,
                marker,
            );
        }
    }
}

pub(super) fn signs(
    batch: &mut Batch,
    fittings: &[HospitalAdmission],
    coord: ChunkCoord,
    origin: Vec3,
    lod: Lod,
) {
    if lod == Lod::Far {
        return;
    }
    for fitting in fittings {
        if let Some(directory) = fitting
            .directory
            .as_ref()
            .filter(|d| d.wall.chunk() == coord)
        {
            draw_directory(batch, origin, directory, fitting.exam.is_some(), lod);
        }
    }
}

fn reader_face(base: Vec3, normal: Vec3) -> FacadeFace {
    FacadeFace {
        base,
        rotation: Quat::from_rotation_y((-normal.x).atan2(-normal.z)),
    }
}

fn body(batch: &mut Batch, face: &FacadeFace, at: Vec3, size: Vec3, material: [f32; 3]) {
    batch.oriented_box(
        face.base + face.rotation * at,
        size,
        face.rotation,
        color(material, 1.),
    );
}

fn draw_directory(
    batch: &mut Batch,
    origin: Vec3,
    directory: &HospitalAdmissionDirectory,
    has_exam: bool,
    lod: Lod,
) {
    let [x, z] = directory.facing;
    let normal = Vec3::new(x as f32, 0., z as f32);
    let base = ground(directory.wall) - origin + normal * 0.548 + Vec3::Y * FLOOR;
    let face = reader_face(base, normal);
    let metal = [0.40, 0.49, 0.43];
    for x in [-0.33, 0.33] {
        body(
            batch,
            &face,
            Vec3::new(x, 0.69, -0.026),
            Vec3::new(0.033, 1.38, 0.052),
            metal,
        );
        body(
            batch,
            &face,
            Vec3::new(x, 0.014, -0.044),
            Vec3::new(0.092, 0.028, 0.086),
            metal,
        );
    }
    body(
        batch,
        &face,
        Vec3::new(0., 1.26, -0.058),
        Vec3::new(0.89, 0.55, 0.048),
        [0.77, 0.79, 0.70],
    );
    body(
        batch,
        &face,
        Vec3::new(0., 1.431, -0.085),
        Vec3::new(0.85, 0.174, 0.012),
        INK,
    );
    work_block::lettering::letters(
        batch,
        &face,
        "ADMISSIONS",
        Vec3::new(0., 1.432, -0.093),
        0.090,
        LETTERS,
    );
    if lod == Lod::Near {
        let other = if has_exam { "EXAM VIA HALL" } else { "SEATING" };
        for (text, y, size) in [("CHECK IN", 1.236, 0.078), (other, 1.096, 0.063)] {
            face.panel(
                batch,
                Vec3::new(0.329, y, -0.084),
                Vec2::new(0.067, 0.067),
                color(INK, 1.),
            );
            work_block::lettering::letters(
                batch,
                &face,
                text,
                Vec3::new(-0.035, y, -0.085),
                size,
                INK,
            );
        }
    }
}
