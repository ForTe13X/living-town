//! Grounded shrubs, edged beds and small containers for an occupied frontage.
use super::super::*;
use super::planting_fit::{PlantRole, Planting};
use worldgen::design::DesignSchool;
use worldgen::regional::{ParkPlant, ParkPlantKind};

const SOIL_TOP: f32 = 0.016;

pub(super) fn draw(
    geom: &mut ChunkGeometry,
    plants: &[Planting],
    origin: Point,
    school: DesignSchool,
    lod: Lod,
    seed: u64,
) {
    for plant in plants {
        let point = plant.point;
        let key = visual_sample(seed ^ 0xc90e_6b35_8b06_97ef, point);
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * plant.side as f32);
        let base = ground(point) - ground(origin);
        if plant.role == PlantRole::Planter {
            let soil = match school {
                DesignSchool::ArtsAndCrafts => clay_urn(&mut geom.decor, base, key),
                DesignSchool::ArtDeco | DesignSchool::Bauhaus => {
                    stone_planter(&mut geom.decor, base, rotation, school, key)
                }
            };
            if let Some(model) = foliage(
                PlantRole::RoundedShrub,
                lod,
                soil,
                rotation,
                Vec3::new(0.61, 0.49, 0.65),
            ) {
                geom.outdoor_imports.push(model);
            } else {
                proxy(
                    &mut geom.decor,
                    soil,
                    point,
                    PlantRole::RoundedShrub,
                    key,
                    lod,
                    true,
                );
            }
            continue;
        }

        let along = rotation * Vec3::X;
        let bed_edge = |sign: f32| {
            let offset = along * sign;
            let neighbor = Point::new(
                point.x + offset.x.round() as i32,
                point.y + offset.z.round() as i32,
            );
            if plants.iter().any(|p| {
                p.side == plant.side && p.point == neighbor && p.role != PlantRole::Planter
            }) {
                0.5
            } else {
                0.435
            }
        };
        let [left, right] = [-bed_edge(-1.), bed_edge(1.)];
        let root = base + rotation * Vec3::new(0., SOIL_TOP, 0.043);
        let mulch = geom.ground_surfaces.with(Surface::GroundedBark);
        soil_bed(mulch, root, rotation, [left, right], school, key);
        let yaw = (unit(key >> 16) - 0.5) * 0.22;
        let scale = Vec3::new(
            0.825 + 0.09 * unit(key >> 8),
            0.74 + 0.15 * unit(key >> 25),
            0.82 + 0.10 * unit(key >> 36),
        );
        if let Some(model) = foliage(
            plant.role,
            lod,
            root,
            rotation * Quat::from_rotation_y(yaw),
            scale,
        ) {
            geom.outdoor_imports.push(model);
        } else {
            proxy(&mut geom.decor, root, point, plant.role, key, lod, false);
        }
    }
}

fn foliage(
    role: PlantRole,
    lod: Lod,
    root: Vec3,
    rotation: Quat,
    scale: Vec3,
) -> Option<ImportedFixture> {
    let path = match (role, lod) {
        (_, Lod::Far) => return None,
        (PlantRole::ClippedShrub, Lod::Near) => "kits/models/frontage-plants-clipped-near.glb",
        (PlantRole::ClippedShrub, Lod::Mid) => "kits/models/frontage-plants-clipped-mid.glb",
        (PlantRole::RoundedShrub | PlantRole::Planter, Lod::Near) => {
            "kits/models/frontage-plants-round-near.glb"
        }
        (PlantRole::RoundedShrub | PlantRole::Planter, Lod::Mid) => {
            "kits/models/frontage-plants-round-mid.glb"
        }
        (PlantRole::LowPlant, Lod::Near) => "kits/models/frontage-plants-shade-near.glb",
        (PlantRole::LowPlant, Lod::Mid) => "kits/models/frontage-plants-shade-mid.glb",
    };
    Some(ImportedFixture {
        path,
        pose: Transform::from_translation(root)
            .with_rotation(rotation)
            .with_scale(scale),
    })
}

fn proxy(
    batch: &mut Batch,
    root: Vec3,
    point: Point,
    role: PlantRole,
    key: u64,
    lod: Lod,
    pot: bool,
) {
    let (kind, radius_dm, height_dm) = if role == PlantRole::LowPlant {
        (ParkPlantKind::GroundCover, 2, 2)
    } else if pot {
        (ParkPlantKind::Shrub, 3, 3)
    } else {
        (ParkPlantKind::Shrub, 4, 4)
    };
    parking::low_plant(
        batch,
        root,
        &ParkPlant {
            at: point,
            kind,
            variant: (key & 3) as u8,
            yaw: (key >> 9) as u8,
            radius_dm,
            height_dm,
        },
        lod,
        key,
    );
}

fn soil_bed(
    batch: &mut Batch,
    root: Vec3,
    rotation: Quat,
    [left, right]: [f32; 2],
    school: DesignSchool,
    key: u64,
) {
    let shape = match school {
        DesignSchool::ArtsAndCrafts => [0.08, 0.045, 0.35],
        _ => [0.025, 0.017, 0.345],
    };
    let [corner, margin, depth] = shape;
    let l = if left == -0.5 { 0. } else { corner };
    let r = if right == 0.5 { 0. } else { corner };
    let at = |(x, z)| root + rotation * Vec3::new(x, 0., z);
    let ring = [
        (left + l, -depth),
        (left, -depth + margin),
        (left, depth - margin),
        (left + l, depth),
        (right - r, depth),
        (right, depth - margin),
        (right, -depth + margin),
        (right - r, -depth),
    ]
    .map(at);
    let tint = color([0.69, 0.58, 0.47], 0.91 + 0.15 * unit(key));
    for i in 0..8 {
        let next = (i + 1) % 8;
        batch.face([root, ring[i], ring[next], ring[next]], tint);
    }
}

fn clay_urn(batch: &mut Batch, base: Vec3, key: u64) -> Vec3 {
    const SIDES: usize = 14;
    const RIM_HEIGHT: f32 = 318. / 1000.;
    let clay = [0.59, 0.343, 0.237];
    let shape = [
        (0.01, 0.212),
        (0.034, 0.222),
        (0.071, 0.225),
        (0.213, 0.289),
        (0.273, 0.282),
        (0.282, 0.304),
        (0.308, 0.304),
        (RIM_HEIGHT, 0.287),
        (RIM_HEIGHT, 0.254),
        (0.278, 0.251),
    ];
    for (i, band) in shape.windows(2).enumerate() {
        for side in 0..SIDES {
            let ring = |(y, radius), j: usize| {
                let angle = -std::f32::consts::TAU * j as f32 / SIDES as f32;
                let (sin, cos) = angle.sin_cos();
                base + Vec3::new(radius * cos, y, radius * sin)
            };
            let rim = if (5..=7).contains(&i) { 1.14 } else { 1.0 };
            let tone = 0.94 + 0.12 * unit(key.rotate_right((side * 13) as u32));
            batch.face(
                [
                    ring(band[0], side),
                    ring(band[0], side + 1),
                    ring(band[1], side + 1),
                    ring(band[1], side),
                ],
                color(clay, rim * tone),
            );
        }
    }
    let soil = base + Vec3::Y * 0.279;
    for side in 0..SIDES {
        let rim = |j: usize| {
            let angle = -std::f32::consts::TAU * j as f32 / SIDES as f32;
            soil + Vec3::new(0.252 * angle.cos(), 0., 0.252 * angle.sin())
        };
        batch.face(
            [soil, rim(side), rim(side + 1), rim(side + 1)],
            color([0.31, 0.243, 0.165], 1.),
        );
    }
    soil
}

fn stone_planter(
    batch: &mut Batch,
    base: Vec3,
    rotation: Quat,
    school: DesignSchool,
    key: u64,
) -> Vec3 {
    let stone = if school == DesignSchool::ArtDeco {
        [0.48, 0.49, 0.452]
    } else {
        [0.67, 0.63, 0.558]
    };
    let tint = color(stone, 0.94 + 0.12 * unit(key));
    rect_container(batch, base, rotation, Vec3::new(0.72, 0.291, 0.59), tint)
}

fn rect_container(batch: &mut Batch, base: Vec3, rotation: Quat, size: Vec3, tint: Tint) -> Vec3 {
    let at = |x, y, z| base + rotation * Vec3::new(x, y, z);
    let profile = |y, x: f32, z: f32| {
        let chamfer = 0.038f32.min(z * 0.32);
        [
            (-x + chamfer, -z),
            (-x, -z + chamfer),
            (-x, z - chamfer),
            (-x + chamfer, z),
            (x - chamfer, z),
            (x, z - chamfer),
            (x, -z + chamfer),
            (x - chamfer, -z),
        ]
        .map(|(x, z)| at(x, y, z))
    };
    let x = size.x * 0.5;
    let y = size.y;
    let z = size.z * 0.5;
    let wall = [
        profile(0., x - 0.041, z - 0.025),
        profile(y - 0.036, x - 0.014, z - 0.012),
        profile(y, x, z),
        profile(y, x - 0.028, z - 0.023),
        profile(y - 0.046, x - 0.033, z - 0.027),
    ];
    for (band, pair) in wall.windows(2).enumerate() {
        let strength = [1.0, 0.94, 1.16, 0.70][band];
        let finish = [
            tint[0] * strength,
            tint[1] * strength,
            tint[2] * strength,
            tint[3],
        ];
        for i in 0..8 {
            let next = (i + 1) % 8;
            batch.face(
                [pair[0][i], pair[0][next], pair[1][next], pair[1][i]],
                finish,
            );
        }
    }
    let soil = base + Vec3::Y * (y - 0.044);
    for i in 0..8 {
        let p = wall[4][i] + Vec3::Y * 0.002;
        let q = wall[4][(i + 1) % 8] + Vec3::Y * 0.002;
        batch.face([soil, p, q, q], color([0.31, 0.243, 0.165], 1.));
    }
    soil
}

pub(in crate::assembly_view) fn window_box(
    batch: &mut Batch,
    face: &FacadeFace,
    opening: Opening,
    lod: Lod,
    warm: bool,
) {
    if lod == Lod::Far {
        return;
    }
    let sill = opening.center - opening.height * 0.5;
    let depth = 0.198;
    let height = 0.168;
    let span = opening.width * 0.82;
    let rotation = face.rotation;
    let base = face.base + rotation * Vec3::new(0., sill - 0.27, -0.508 - depth * 0.5);
    let tint = color(
        if warm {
            [0.56, 0.334, 0.228]
        } else {
            [0.45, 0.485, 0.453]
        },
        1.0,
    );
    let soil = rect_container(batch, base, rotation, Vec3::new(span, height, depth), tint);
    for x in [-span * 0.28, span * 0.28] {
        batch.oriented_box(
            base + rotation * Vec3::new(x, -0.029, 0.033),
            Vec3::new(0.025, 0.058, 0.122),
            rotation,
            color([0.32, 0.303, 0.265], 1.),
        );
    }
    for x in [-span * 0.23, span * 0.20] {
        let root = soil + rotation * Vec3::new(x, 0., 0.01);
        if let Some(model) = foliage(
            PlantRole::LowPlant,
            lod,
            root,
            rotation,
            Vec3::new(0.55, 0.48, 0.29),
        ) {
            batch.imported_fittings.push(model);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_follow_the_actual_sill_and_project_less_than_a_quarter_metre() {
        for turn in 0..4 {
            let rotation = Quat::from_rotation_y(-FRAC_PI_2 * turn as f32);
            let face = FacadeFace {
                base: Vec3::new(23., FLOOR, -7.),
                rotation,
            };
            let opening = Opening::new(Sash::Shopfront, 0.90, 1.56, 1.27);
            let sill = opening.center - opening.height * 0.5;
            let mut batch = Batch::default();
            window_box(&mut batch, &face, opening, Lod::Near, true);
            assert_eq!(batch.imported_fittings.len(), 2);
            assert!(batch.positions.iter().all(|&point| {
                let local = rotation.inverse() * (Vec3::from_array(point) - face.base);
                local.z >= -0.715
                    && local.z <= -0.48
                    && local.x.abs() <= opening.width * 0.5
                    && local.y < sill
            }));
            for plant in batch.imported_fittings {
                assert!(
                    plant.pose.translation.y + plant.pose.scale.y * 0.272 <= face.base.y + sill
                );
            }
        }
    }
}
