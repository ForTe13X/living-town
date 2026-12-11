//! A woven fence occupies only the world generator's blocked squares. Crossing
//! the gap between the two terminal posts is an ordinary walking action.
use super::*;

pub(in crate::assembly_view) fn draw(
    mesh: &mut Batch,
    world: &Sandbox,
    coord: ChunkCoord,
    lod: Lod,
) {
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    let origin = ground(coord.origin());
    for (p, [dx, dz]) in region.works_fences_in_chunk(coord) {
        let at = ground(p) - origin + Vec3::Y * PAVEMENT_HEIGHT;
        let tangent = Vec3::new(dx as f32, 0., dz as f32);
        let z = Vec3::new(-tangent.z, 0., tangent.x);
        let rot = Quat::from_rotation_y(tangent.x.atan2(tangent.z));
        let neighbor = |side| {
            region
                .works_fence_at(Point::new(p.x + side * dx, p.y + side * dz))
                .is_some()
        };
        let before = neighbor(-1);
        let after = neighbor(1);
        let phase = p.x * dx + p.y * dz;
        let post = |b: &mut Batch, a, thick| {
            b.box_at(
                at + tangent * a + Vec3::Y * 0.985,
                Vec3::new(thick, 1.97, thick),
                color([0.48, 0.49, 0.46], 1.),
            )
        };
        if !before {
            post(mesh, -0.466, 0.094);
        }
        if !after {
            post(mesh, 0.466, 0.094);
        }
        if phase.rem_euclid(3) == 0 && before && after {
            post(mesh, 0., 0.055);
        }
        let metal = color([0.43, 0.45, 0.43], 1.);
        mesh.oriented_box(at + Vec3::Y * 1.89, Vec3::new(0.044, 0.041, 1.), rot, metal);
        mesh.oriented_box(at + Vec3::Y * 0.12, Vec3::new(0.019, 0.019, 1.), rot, metal);
        if lod == Lod::Far {
            continue;
        }
        let pitch = if lod == Lod::Near { 0.16 } else { 0.24 };
        let strand = if lod == Lod::Near { 0.013 } else { 0.016 };
        for slope in [-1.45f32, 1.45] {
            for n in -8..21 {
                let intercept = n as f32 * pitch;
                let u = (0.13 - intercept) / slope;
                let v = (1.875 - intercept) / slope;
                let start = u.min(v).max(-0.5);
                let end = u.max(v).min(0.5);
                if end <= start {
                    continue;
                }
                let center =
                    |x| at + tangent * x + Vec3::Y * (intercept + x * slope) + z * (slope * 0.0024);
                let cross = (-tangent * slope + Vec3::Y).normalize() * strand * 0.5;
                let q = [
                    center(start) - cross,
                    center(end) - cross,
                    center(end) + cross,
                    center(start) + cross,
                ];
                mesh.face(q, metal);
                mesh.face([q[3], q[2], q[1], q[0]], metal);
            }
        }
    }
}
