use super::{BuildingGeometry, FLOOR, ImportedFixture, Light, color, ground};
use crate::assembly_view::{Batch, SIDES};
use bevy::prelude::*;
use std::f32::consts::FRAC_PI_2;
use worldgen::{
    ChunkCoord, Point, RoomKind,
    design::DesignSchool,
    regional::{PostalAmenity, PostalAmenityKind, PostalBranch},
    storeys::{FloorCellKind, FloorPlan},
};

#[derive(Clone, Copy)]
struct Finishes {
    stone: [f32; 3],
    rim: [f32; 3],
    metal: [f32; 3],
    plaster: [f32; 3],
}

impl Finishes {
    fn for_school(school: DesignSchool) -> Self {
        let (stone, rim, metal, plaster) = match school {
            DesignSchool::ArtsAndCrafts => (
                [0.35, 0.46, 0.42],
                [0.26, 0.39, 0.33],
                [0.68, 0.53, 0.30],
                [0.78, 0.74, 0.62],
            ),
            DesignSchool::ArtDeco => (
                [0.45, 0.33, 0.27],
                [0.39, 0.25, 0.23],
                [0.79, 0.62, 0.33],
                [0.81, 0.75, 0.65],
            ),
            DesignSchool::Bauhaus => (
                [0.39, 0.46, 0.49],
                [0.28, 0.36, 0.41],
                [0.52, 0.58, 0.57],
                [0.75, 0.76, 0.74],
            ),
        };
        Self {
            stone,
            rim,
            metal,
            plaster,
        }
    }
}

pub(super) fn assemble(
    output: &mut BuildingGeometry,
    branch: &PostalBranch,
    plan: &FloorPlan,
    chunk: ChunkCoord,
    origin: Vec3,
    school: DesignSchool,
) {
    let finish = Finishes::for_school(school);
    for room in plan.cells.iter().filter(|cell| {
        cell.point.chunk() == chunk && cell.kind == FloorCellKind::Room(RoomKind::Reception)
    }) {
        lobby_inlay(&mut output.interior, plan, room.point, origin, finish);
    }
    for amenity in &branch.amenities {
        if amenity.at.chunk() == chunk {
            place(output, amenity, origin, school, finish);
        }
        if amenity.kind == PostalAmenityKind::Artwork && amenity.approach.chunk() == chunk {
            output.interior_lights.push(Light {
                position: ground(amenity.approach) - origin + Vec3::Y * (FLOOR + 2.35),
                lumens: 16_000.0,
                range: 3.8,
            });
        }
    }
}

fn lobby_inlay(batch: &mut Batch, plan: &FloorPlan, point: Point, origin: Vec3, finish: Finishes) {
    let base = ground(point) - origin + Vec3::Y * (FLOOR + 0.011);
    for (index, (dx, dz)) in SIDES.into_iter().enumerate() {
        if plan.cell(Point::new(point.x + dx, point.y + dz)) != Some(FloorCellKind::Wall) {
            continue;
        }
        let normal = Vec3::new(dx as f32, 0., dz as f32);
        let up = Vec3::Y * (index % 2) as f32 * 0.001;
        for (offset, width, tint) in [(0.441, 0.118, finish.rim), (0.369, 0.024, finish.metal)] {
            let size = if dx == 0 {
                Vec2::new(1.0, width)
            } else {
                Vec2::new(width, 1.0)
            };
            batch.horizontal(base + normal * offset + up, size, color(tint, 1.0));
        }
    }
}

fn place(
    output: &mut BuildingGeometry,
    amenity: &PostalAmenity,
    origin: Vec3,
    school: DesignSchool,
    finish: Finishes,
) {
    use PostalAmenityKind::*;
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(amenity.facing));
    let base = ground(amenity.at) - origin + Vec3::Y * FLOOR;
    let local = match amenity.kind {
        WaitingBench => Vec3::X * 0.50,
        WritingDesk | StaffCabinet | RestroomToilet => Vec3::ZERO,
        RestroomBasin | Noticeboard | Artwork => {
            let height = match amenity.kind {
                RestroomBasin => 0.77,
                Noticeboard => 1.03,
                Artwork => 1.10,
                _ => unreachable!(),
            };
            let face = base + rotation * (Vec3::NEG_Z * 0.50);
            wall_support(
                &mut output.interior,
                face,
                rotation,
                finish,
                amenity.kind == RestroomBasin,
            );
            Vec3::new(0.0, height, -0.506)
        }
    };
    output.interior_imports.push(ImportedFixture {
        path: model(amenity.kind, school),
        pose: Transform::from_translation(base + rotation * local).with_rotation(rotation),
    });
}

fn wall_support(batch: &mut Batch, face: Vec3, rotation: Quat, finish: Finishes, wet: bool) {
    let plaster = if wet {
        [0.69, 0.76, 0.74]
    } else {
        finish.plaster
    };
    let height = if wet { 1.18 } else { 1.98 };
    batch.oriented_box(
        face + Vec3::Y * (height * 0.5) + rotation * Vec3::Z * 0.10,
        Vec3::new(0.95, height, 0.20),
        rotation,
        color(plaster, 1.0),
    );
    for (y, thickness, tint) in [(0.27, 0.54, finish.stone), (0.557, 0.038, finish.metal)] {
        batch.oriented_box(
            face + Vec3::Y * y + rotation * Vec3::NEG_Z * 0.016,
            Vec3::new(0.95, thickness, 0.033),
            rotation,
            color(tint, 1.0),
        );
    }
}

fn model(kind: PostalAmenityKind, school: DesignSchool) -> &'static str {
    use PostalAmenityKind::*;
    let deco = school == DesignSchool::ArtDeco;
    match (kind, deco) {
        (WaitingBench, false) => "kits/models/postal186-waiting-bench.glb",
        (WaitingBench, true) => "kits/models/postal186-waiting-bench-deco.glb",
        (WritingDesk, false) => "kits/models/postal186-writing-desk.glb",
        (WritingDesk, true) => "kits/models/postal186-writing-desk-deco.glb",
        (StaffCabinet, false) => "kits/models/postal186-staff-cabinet.glb",
        (StaffCabinet, true) => "kits/models/postal186-staff-cabinet-deco.glb",
        (Noticeboard, false) => "kits/models/postal186-noticeboard.glb",
        (Noticeboard, true) => "kits/models/postal186-noticeboard-deco.glb",
        (Artwork, false) => "kits/models/postal186-artwork.glb",
        (Artwork, true) => "kits/models/postal186-artwork-deco.glb",
        (RestroomBasin, _) => "kits/models/postal186-restroom-basin.glb",
        (RestroomToilet, _) => "kits/models/postal186-restroom-toilet.glb",
    }
}
