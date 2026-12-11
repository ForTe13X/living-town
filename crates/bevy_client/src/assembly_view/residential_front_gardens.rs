//! Shallow edging and low plants occupy only surveyed private lawn cells.
use super::*;
use worldgen::regional::{
    FrontGardenCell, FrontGardenPlant, FrontGardenStyle, ParkPlant, ParkPlantKind,
    ResidentialFrontGarden,
};

struct Finish {
    soil: Surface,
    soil_color: [f32; 3],
    edge_color: [f32; 3],
    width: f32,
    height: f32,
    pieces: u8,
}

impl Finish {
    fn for_style(style: FrontGardenStyle) -> Self {
        match style {
            FrontGardenStyle::Formal => Self {
                soil: Surface::GroundedBark,
                soil_color: [0.92, 0.84, 0.74],
                edge_color: [0.35, 0.36, 0.31],
                width: 0.065,
                height: 0.062,
                pieces: 1,
            },
            FrontGardenStyle::Cottage => Self {
                soil: Surface::GroundedLoam,
                soil_color: [0.65, 0.53, 0.42],
                edge_color: [0.54, 0.32, 0.24],
                width: 0.125,
                height: 0.085,
                pieces: 4,
            },
            FrontGardenStyle::Dry => Self {
                soil: Surface::Gravel,
                soil_color: [0.79, 0.73, 0.64],
                edge_color: [0.62, 0.57, 0.47],
                width: 0.15,
                height: 0.071,
                pieces: 3,
            },
        }
    }
}

pub(super) fn draw(
    geom: &mut ChunkGeometry,
    garden: &ResidentialFrontGarden,
    cell: &FrontGardenCell,
    origin: Point,
    lod: Lod,
    seed: u64,
) {
    let point = cell.point;
    let base = ground(point) - ground(origin);
    let key = visual_sample(seed ^ 0x5125_410b_7fc6_eb49, point);
    let finish = Finish::for_style(garden.style);
    let soil_y = 0.016;
    let soil = if geom.habitat_trees {
        geom.ground_surfaces.with(finish.soil)
    } else {
        &mut geom.ground
    };
    soil.horizontal(
        base + Vec3::Y * soil_y,
        Vec2::ONE,
        color(finish.soil_color, 0.95 + 0.10 * unit(key)),
    );

    let exposed = |dx, dz| {
        let next = Point::new(point.x + dx, point.y + dz);
        !garden.cells.iter().any(|neighbor| neighbor.point == next)
    };
    for (dx, dz) in SIDES {
        if !exposed(dx, dz) {
            continue;
        }
        // The side running along X fits between any return pieces at its ends.
        let start = -0.5
            + if dx == 0 && exposed(-1, 0) {
                finish.width
            } else {
                0.
            };
        let end = 0.5
            - if dx == 0 && exposed(1, 0) {
                finish.width
            } else {
                0.
            };
        let along = if dx == 0 { Vec3::X } else { Vec3::Z };
        let across = Vec3::new(dx as f32, 0., dz as f32);
        let edge = base + across * (0.5 - finish.width * 0.5);
        let count = if lod == Lod::Far { 1 } else { finish.pieces };
        let length = (end - start) / f32::from(count);
        for piece in 0..count {
            let middle = start + length * (0.5 + f32::from(piece));
            let segment = length - if count == 1 { 0. } else { 0.008 };
            let y = finish.height * (0.94 + 0.11 * unit(key.rotate_right(u32::from(piece) * 5)));
            let size = if dx == 0 {
                Vec3::new(segment, y, finish.width)
            } else {
                Vec3::new(finish.width, y, segment)
            };
            geom.decor.box_at(
                edge + along * middle + Vec3::Y * (y * 0.5),
                size,
                color(
                    finish.edge_color,
                    0.92 + 0.19 * unit(key >> (8 + piece * 5)),
                ),
            );
        }
    }
    let Some(plant) = cell.plant else { return };
    let (name, kind, height) = match plant {
        FrontGardenPlant::Evergreen => (
            "kits/models/frontgarden151-evergreen.glb",
            ParkPlantKind::Shrub,
            5,
        ),
        FrontGardenPlant::Flowering => (
            "kits/models/frontgarden151-flowering.glb",
            ParkPlantKind::Flowers,
            6,
        ),
        FrontGardenPlant::Sedge => (
            "kits/models/frontgarden151-sedge.glb",
            ParkPlantKind::GroundCover,
            4,
        ),
    };
    let root = base + Vec3::Y * soil_y;
    let yaw = (key >> 10) as u8;
    if geom.habitat_trees && lod == Lod::Near {
        let turn = f32::from(yaw) * std::f32::consts::TAU / 256.;
        let scale = 0.87 + 0.13 * unit(key >> 20);
        geom.outdoor_imports.push(ImportedFixture {
            path: name,
            pose: Transform::from_translation(root)
                .with_rotation(Quat::from_rotation_y(turn))
                .with_scale(Vec3::splat(scale)),
        });
    } else {
        parking::low_plant(
            &mut geom.decor,
            root,
            &ParkPlant {
                at: point,
                kind,
                variant: 2,
                yaw,
                radius_dm: 3,
                height_dm: height,
            },
            lod,
            key,
        );
    }
}
