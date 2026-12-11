//! Ground finishes and fittings within the two signed sidewalk mouths.
use super::*;
use std::sync::Arc;
use worldgen::{
    design::DesignSchool,
    region::SettlementKind,
    regional::{CornerCommons, CornerCommonsTile, ParkPlant, ParkPlantKind},
};

pub(super) struct ChunkCorners(Vec<CornerFinish>);

struct CornerFinish {
    site: Arc<CornerCommons>,
    school: DesignSchool,
    bench: &'static str,
}

impl ChunkCorners {
    pub(super) fn new(world: &Sandbox, coord: ChunkCoord) -> Self {
        let WorldSource::Region(region) = world.worldgen() else {
            return Self(Vec::new());
        };
        Self(
            region
                .corner_commons_in_chunk(coord)
                .into_iter()
                .map(|site| {
                    let school = region.design_school_at(site.id);
                    let metro = region
                        .atlas()
                        .sample(site.id)
                        .and_then(|place| place.settlement)
                        .is_some_and(|settlement| settlement.kind == SettlementKind::Metro);
                    let bench =
                        if metro && site.max.x - site.min.x > 9 && site.max.y - site.min.y > 9 {
                            "kits/models/park126-bench-civic.glb"
                        } else {
                            "kits/models/park126-bench-timber.glb"
                        };
                    CornerFinish {
                        site,
                        school,
                        bench,
                    }
                })
                .collect(),
        )
    }

    pub(super) fn trees(&self) -> impl Iterator<Item = ParkPlant> + '_ {
        self.0.iter().map(|CornerFinish { site, school, .. }| {
            let sample = visual_sample(u64::from(site.settlement), site.tree);
            let (kind, height_dm) = match school {
                DesignSchool::ArtsAndCrafts => (ParkPlantKind::Oak, 46),
                DesignSchool::ArtDeco | DesignSchool::Bauhaus => (ParkPlantKind::Birch, 49),
            };
            ParkPlant {
                at: site.tree,
                kind,
                variant: sample as u8,
                yaw: (sample >> 12) as u8,
                radius_dm: site.tree_radius_dm,
                height_dm,
            }
        })
    }

    pub(super) fn draw(
        &self,
        geom: &mut ChunkGeometry,
        point: Point,
        origin: Point,
        lod: Lod,
        seed: u64,
    ) -> bool {
        let Some((finish, role)) = self
            .0
            .iter()
            .find_map(|finish| finish.site.tile(point).map(|role| (finish, role)))
        else {
            return false;
        };
        let CornerFinish {
            site,
            school,
            bench,
        } = finish;
        let base = ground(point) - ground(origin);
        let key = visual_sample(seed ^ 0x3309_598e_9daa_83e1, point);
        let variation = 0.97 + 0.06 * unit(key);
        match role {
            CornerCommonsTile::Bench | CornerCommonsTile::Paving => {
                let (pavers, border, tone, trim) = match school {
                    DesignSchool::ArtsAndCrafts => (
                        Surface::CornerClaySetts,
                        Surface::CornerClaySetts,
                        [0.68, 0.60, 0.51],
                        [0.54, 0.41, 0.34],
                    ),
                    DesignSchool::ArtDeco => (
                        Surface::CornerClaySetts,
                        Surface::TowerDressedStone,
                        [0.65, 0.63, 0.59],
                        [0.49, 0.50, 0.48],
                    ),
                    DesignSchool::Bauhaus => (
                        Surface::CornerClaySetts,
                        Surface::FrontageBroomConcrete,
                        [0.62, 0.62, 0.59],
                        [0.54, 0.54, 0.50],
                    ),
                };
                let top = base + Vec3::Y * PAVEMENT_HEIGHT;
                ground_finish(geom, pavers).horizontal(top, Vec2::ONE, color(tone, variation));
                let edges = SIDES.map(|(dx, dz)| {
                    let next = Point::new(point.x + dx, point.y + dz);
                    matches!(
                        site.tile(next),
                        Some(
                            CornerCommonsTile::Lawn
                                | CornerCommonsTile::Planting
                                | CornerCommonsTile::Tree
                        )
                    )
                });
                for ((dx, dz), edge) in SIDES.into_iter().zip(edges) {
                    if !edge {
                        continue;
                    }
                    let outward = Vec3::new(dx as f32, 0., dz as f32);
                    let along = Vec3::new(-dz as f32, 0., dx as f32);
                    let at = top + outward * 0.5;
                    ground_finish(geom, border).face(
                        [
                            at - along * 0.5,
                            at + along * 0.5,
                            at + along * 0.5 - Vec3::Y * PAVEMENT_HEIGHT,
                            at - along * 0.5 - Vec3::Y * PAVEMENT_HEIGHT,
                        ],
                        color(trim, 0.91),
                    );
                    if lod != Lod::Far {
                        const TRIM: f32 = 0.085;
                        let mut offset = outward * (0.5 - TRIM * 0.5);
                        let size = if dx == 0 {
                            Vec2::new(1., TRIM)
                        } else {
                            let north = if edges[0] { TRIM } else { 0. };
                            let south = if edges[2] { TRIM } else { 0. };
                            offset.z = 0.5 * (north - south);
                            Vec2::new(TRIM, 1. - north - south)
                        };
                        ground_finish(geom, border).horizontal(
                            top + offset + Vec3::Y * 0.002,
                            size,
                            color(trim, 1.),
                        );
                    }
                }
                if role == CornerCommonsTile::Bench {
                    let facing =
                        Quat::from_rotation_y(FRAC_PI_2 * (2. - f32::from(site.bench_facing)));
                    geom.outdoor_imports.push(ImportedFixture {
                        path: bench,
                        pose: Transform::from_translation(top).with_rotation(facing),
                    });
                }
            }
            CornerCommonsTile::Lawn | CornerCommonsTile::Tree => {
                ground_finish(geom, Surface::CutTurf).horizontal(
                    base,
                    Vec2::ONE,
                    color([0.72, 0.76, 0.66], variation),
                );
                if role == CornerCommonsTile::Tree {
                    tree_basin(geom, base, key);
                }
            }
            CornerCommonsTile::Planting => {
                let mulch = match school {
                    DesignSchool::ArtsAndCrafts => [0.48, 0.37, 0.28],
                    DesignSchool::ArtDeco => [0.43, 0.39, 0.35],
                    DesignSchool::Bauhaus => [0.45, 0.40, 0.34],
                };
                ground_finish(geom, Surface::GroundedBark).horizontal(
                    base,
                    Vec2::ONE,
                    color(mulch, variation),
                );
                bed_plant(geom, point, base, site, *school, lod, key);
            }
        }
        true
    }
}

fn tree_basin(geom: &mut ChunkGeometry, base: Vec3, key: u64) {
    const SEGMENTS: usize = 20;
    let center = base + Vec3::Y * 0.002;
    let ring: [Vec3; SEGMENTS] = std::array::from_fn(|i| {
        let angle = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
        let (sin, cos) = angle.sin_cos();
        let radius = 0.41 + 0.025 * unit(key.rotate_left(i as u32 * 7));
        center + Vec3::new(cos * radius, 0., sin * radius)
    });
    let mulch = ground_finish(geom, Surface::GroundedBark);
    for (i, &a) in ring.iter().enumerate() {
        mulch.face(
            [center, ring[(i + 1) % SEGMENTS], a, a],
            color([0.45, 0.37, 0.28], 1.),
        );
    }
}

fn ground_finish(geom: &mut ChunkGeometry, surface: Surface) -> &mut Batch {
    if geom.habitat_trees {
        geom.ground_surfaces.with(surface)
    } else {
        &mut geom.ground
    }
}

fn bed_plant(
    geom: &mut ChunkGeometry,
    point: Point,
    base: Vec3,
    site: &CornerCommons,
    school: DesignSchool,
    lod: Lod,
    key: u64,
) {
    let rank = (point.x - site.min.x) + (point.y - site.min.y);
    let shrub = match school {
        DesignSchool::ArtsAndCrafts => rank % 5 <= 1,
        DesignSchool::ArtDeco => rank % 3 == 0,
        DesignSchool::Bauhaus => rank % 4 <= 1,
    };
    let yaw = Quat::from_rotation_y(unit(key >> 17) * std::f32::consts::TAU);
    let form = (shrub, school == DesignSchool::ArtDeco, lod);
    let path = match form {
        (_, _, Lod::Far) => {
            if shrub {
                parking::low_plant(
                    &mut geom.decor,
                    base,
                    &ParkPlant {
                        at: point,
                        kind: ParkPlantKind::Shrub,
                        variant: key as u8,
                        yaw: (key >> 17) as u8,
                        radius_dm: 4,
                        height_dm: 4,
                    },
                    lod,
                    key,
                );
            }
            return;
        }
        (true, true, Lod::Near) => "kits/models/frontage-plants-clipped-near.glb",
        (true, true, Lod::Mid) => "kits/models/frontage-plants-clipped-mid.glb",
        (true, false, Lod::Near) => "kits/models/frontage-plants-round-near.glb",
        (true, false, Lod::Mid) => "kits/models/frontage-plants-round-mid.glb",
        (false, _, Lod::Near) => "kits/models/frontage-plants-shade-near.glb",
        (false, _, Lod::Mid) => "kits/models/frontage-plants-shade-mid.glb",
    };
    let scale = if shrub {
        0.83 + 0.09 * unit(key >> 8)
    } else {
        1.18 + 0.11 * unit(key >> 8)
    };
    let offset = Vec3::new(unit(key >> 27) - 0.5, 0., unit(key >> 39) - 0.5) * 0.085;
    geom.outdoor_imports.push(ImportedFixture {
        path,
        pose: Transform::from_translation(base + offset)
            .with_rotation(yaw)
            .with_scale(Vec3::splat(scale)),
    });
}
