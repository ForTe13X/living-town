//! Consume the same clipped street faces as the contact query. No road
//! endpoints, sidewalk cutbacks or intersection masks are inferred here.
use super::*;
use worldgen::regional::streets::paving::{PavingKind, PavingVertex, StreetSurface};

fn finish(kind: PavingKind, textured: bool) -> (Option<Surface>, Tint) {
    use PavingKind::*;
    let (material, rgb) = match kind {
        Asphalt => (Some(Surface::Asphalt), [0.29, 0.31, 0.33]),
        Alley if textured => (Some(Surface::CornerClaySetts), [0.66, 0.64, 0.60]),
        Alley => (None, [0.55, 0.50, 0.43]),
        Gutter => (Some(Surface::ParkSetts), [0.34, 0.34, 0.32]),
        Curb => (Some(Surface::Terrazzo), [0.85, 0.83, 0.78]),
        Sidewalk => (Some(Surface::FrontageBroomConcrete), [0.75, 0.73, 0.68]),
        Edge => (None, [0.48, 0.45, 0.41]),
        CenterLine => (None, [0.84, 0.71, 0.34]),
        Crossing => (None, [0.83, 0.82, 0.78]),
        BikeLane => (None, [0.52, 0.30, 0.26]),
        SlabJoint => (None, [0.38, 0.36, 0.33]),
    };
    (material, color(rgb, 1.0))
}

pub(super) fn draw(geom: &mut ChunkGeometry, surface: &StreetSurface, lod: Lod) {
    let mut verts = Vec::with_capacity(12);
    let mut emit = |kind: PavingKind, face: &[PavingVertex]| {
        let (material, tint) = finish(kind, geom.habitat_trees);
        let batch = match (geom.habitat_trees, material) {
            (true, Some(m)) => geom.ground_surfaces.with(m),
            _ => &mut geom.decor,
        };
        verts.clear();
        verts.extend(face.iter().map(|v| (Vec3::new(v.x, v.height_m, v.z), tint)));
        let normal = if matches!(
            kind,
            PavingKind::Curb | PavingKind::Edge | PavingKind::Sidewalk | PavingKind::SlabJoint
        ) {
            let start = verts[0].0;
            verts[1..]
                .windows(2)
                .map(|v| (v[0].0 - start).cross(v[1].0 - start))
                .sum::<Vec3>()
                .normalize_or(Vec3::Y)
        } else {
            Vec3::Y
        };
        batch.triangle_fan_colors(&verts, normal);
    };
    surface.visit_paving(&mut emit);
    if lod != Lod::Far {
        surface.visit_markings(lod == Lod::Near, &mut emit);
    }
}
