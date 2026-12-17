//! Public courtyard surfaces and fixtures, owned by each tile's render chunk.

use bevy::prelude::*;
use worldgen::{ChunkCoord, CourtKind, CourtTile, Point, PublicCourt};

use super::{
    Batch, FRAC_PI_2, Kit, Lod, ModelPlacement, PAVEMENT_HEIGHT, Role, SIDES, Surface, Tint,
    ground, mix_color, tree, unit, visual_sample,
};

const FINISH_SALT: u64 = 0x43cb_f96e_51b7_18ae;
const PAVER_RISE: f32 = 0.004;

pub(super) struct ChunkCourts {
    coord: ChunkCoord,
    seed: u64,
    courts: Vec<PaintedCourt>,
    fitted_turf: bool,
}

struct PaintedCourt {
    court: PublicCourt,
    palette: Palette,
}

impl ChunkCourts {
    pub(super) fn new(
        coord: ChunkCoord,
        courts: Vec<PublicCourt>,
        seed: u64,
        kit: &Kit,
        fitted_turf: bool,
    ) -> Self {
        Self {
            coord,
            seed,
            fitted_turf,
            courts: courts
                .into_iter()
                .map(|court| PaintedCourt {
                    palette: Palette::new(court.kind, kit),
                    court,
                })
                .collect(),
        }
    }

    /// Replaces only the terrain surfaces classified by a court record.
    pub(super) fn draw_tile(
        &self,
        surface: &mut Batch,
        decor: &mut Batch,
        point: Point,
        lod: Lod,
        kit: &Kit,
    ) -> bool {
        if self.courts.is_empty() {
            return false;
        }
        let Some(base) = owned_base(self.coord, point) else {
            return false;
        };
        let Some((court, tile)) = self
            .courts
            .iter()
            .find_map(|painted| painted.court.tile(point).map(|tile| (painted, tile)))
        else {
            return false;
        };
        let key = visual_sample(self.seed ^ FINISH_SALT, point);
        let palette = &court.palette;
        let center = if turf(tile) {
            base
        } else {
            base + Vec3::Y * PAVEMENT_HEIGHT
        };
        if turf(tile) {
            if tile == CourtTile::Lawn && self.fitted_turf {
                surface.cut_turf(base, 1.0);
            } else {
                surface.horizontal(
                    base,
                    Vec2::ONE,
                    shade(palette.lawn, 0.94 + 0.10 * unit(key)),
                );
            }
            for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
                if court
                    .court
                    .tile(Point::new(point.x + dx, point.y + dy))
                    .is_some_and(|next| !turf(next))
                {
                    edging(surface, base, side, palette.edge);
                }
            }
        } else {
            pave(surface, center, palette, key, lod);
            for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
                if court
                    .court
                    .tile(Point::new(point.x + dx, point.y + dy))
                    .is_none()
                {
                    border(surface, center, side, palette.edge);
                }
            }
            if matches!(tile, CourtTile::Walk)
                && court.court.entrances.into_iter().any(|entry| {
                    point.x == entry.x.clamp(court.court.min.x, court.court.max.x - 1)
                        && point.y.abs_diff(entry.y) <= 1
                })
            {
                surface.horizontal(
                    center + Vec3::Y * (PAVER_RISE * 2.0),
                    Vec2::new(0.20, 0.80),
                    palette.inlay,
                );
            }
        }
        if tile.solid() {
            let facing = if point.y < court.court.id.y {
                Quat::IDENTITY
            } else {
                Quat::from_rotation_y(std::f32::consts::PI)
            };
            fixture(decor, center, (tile, facing), palette, kit, lod, key);
        }
        true
    }
}

fn owned_base(coord: ChunkCoord, point: Point) -> Option<Vec3> {
    (point.chunk() == coord).then(|| ground(point) - ground(coord.origin()))
}

fn turf(tile: CourtTile) -> bool {
    matches!(tile, CourtTile::Lawn | CourtTile::Planter)
}

pub(super) struct Palette {
    paver: [Tint; 2],
    grout: Tint,
    edge: Tint,
    inlay: Tint,
    lawn: Tint,
    stone: Tint,
    wood: Tint,
    metal: Tint,
}

impl Palette {
    pub(super) fn new(kind: CourtKind, kit: &Kit) -> Self {
        let pavement = kit.style(Role::Road).accent;
        let (paver, accent, slate, bronze) = match kind {
            CourtKind::Garden => (
                [0.62, 0.64, 0.57],
                [0.68, 0.68, 0.59],
                [0.40, 0.44, 0.40],
                [0.74, 0.64, 0.46],
            ),
            CourtKind::Market => (
                [0.68, 0.52, 0.39],
                [0.74, 0.59, 0.45],
                [0.43, 0.37, 0.30],
                [0.82, 0.70, 0.48],
            ),
        };
        Self {
            paver: [
                mix_color(pavement, paver, 0.84),
                mix_color(pavement, accent, 0.86),
            ],
            grout: mix_color(pavement, slate, 0.77),
            edge: mix_color(pavement, slate, 0.83),
            inlay: mix_color(kit.style(Role::Floor).accent, bronze, 0.83),
            lawn: mix_color(kit.style(Role::Grass).color, [0.33, 0.49, 0.29], 0.61),
            stone: mix_color(kit.style(Role::Wall).accent, [0.51, 0.49, 0.42], 0.73),
            wood: mix_color(kit.style(Role::Chair).color, [0.53, 0.33, 0.20], 0.59),
            metal: mix_color(kit.style(Role::Wall).accent, [0.25, 0.33, 0.31], 0.79),
        }
    }
}

fn shade(tint: Tint, factor: f32) -> Tint {
    [
        tint[0] * factor,
        tint[1] * factor,
        tint[2] * factor,
        tint[3],
    ]
}

fn pave(batch: &mut Batch, center: Vec3, palette: &Palette, key: u64, lod: Lod) {
    batch.horizontal(center, Vec2::ONE, palette.grout);
    let slab = shade(
        palette.paver[(key & 1) as usize],
        0.96 + unit(key >> 11) * 0.08,
    );
    let top = center + Vec3::Y * PAVER_RISE;
    if lod == Lod::Far {
        batch.horizontal(top, Vec2::splat(0.976), slab);
        return;
    }
    for (row, z) in [-0.25, 0.25].into_iter().enumerate() {
        let length = if ((key >> 3) as usize ^ row).is_multiple_of(2) {
            0.42
        } else {
            0.58
        };
        let left = top + Vec3::new(-0.5 + length * 0.5, 0.0, z);
        let right = top + Vec3::new(length * 0.5, 0.0, z);
        batch.horizontal(left, Vec2::new(length - 0.023, 0.476), slab);
        batch.horizontal(
            right,
            Vec2::new(1.0 - length - 0.023, 0.476),
            shade(slab, 0.96 + row as f32 * 0.07),
        );
    }
}

fn border(batch: &mut Batch, center: Vec3, side: usize, tint: Tint) {
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
    let at = |x, z| center + rotation * Vec3::new(x, PAVER_RISE * 1.5, z);
    batch.face(
        [
            at(-0.49, -0.49),
            at(-0.49, -0.38),
            at(0.49, -0.38),
            at(0.49, -0.49),
        ],
        tint,
    );
}

fn edging(batch: &mut Batch, base: Vec3, side: usize, tint: Tint) {
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
    let at = |x, y, z| base + rotation * Vec3::new(x, y, z);
    let top = PAVEMENT_HEIGHT;
    batch.face(
        [
            at(-0.5, top, -0.50),
            at(-0.5, top, -0.42),
            at(0.5, top, -0.42),
            at(0.5, top, -0.50),
        ],
        tint,
    );
    batch.face(
        [
            at(-0.5, 0.0, -0.42),
            at(0.5, 0.0, -0.42),
            at(0.5, top, -0.42),
            at(-0.5, top, -0.42),
        ],
        shade(tint, 0.83),
    );
}

fn fixture(
    batch: &mut Batch,
    center: Vec3,
    (tile, rotation): (CourtTile, Quat),
    palette: &Palette,
    kit: &Kit,
    lod: Lod,
    key: u64,
) {
    match tile {
        CourtTile::Planter => planter(batch, center, palette, kit, lod),
        CourtTile::Bench => bench(batch, center, rotation, palette, lod),
        CourtTile::Stall => stall(batch, center, rotation, palette, kit, lod, key),
        CourtTile::Walk | CourtTile::Lawn => {}
    }
}

fn planter(batch: &mut Batch, center: Vec3, palette: &Palette, kit: &Kit, lod: Lod) {
    batch.surface_box(
        center + Vec3::Y * 0.19,
        Vec3::new(0.83, 0.38, 0.83),
        palette.stone,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        center + Vec3::Y * 0.39,
        Vec3::new(0.89, 0.09, 0.89),
        shade(palette.stone, 1.10),
        Surface::TowerDressedStone,
    );
    let soil = mix_color(kit.style(Role::Grass).accent, [0.29, 0.23, 0.17], 0.86);
    batch.horizontal(center + Vec3::Y * 0.437, Vec2::splat(0.70), soil);
    let style = kit.style(Role::Tree);
    tree(
        batch,
        ModelPlacement {
            role: Role::Tree,
            origin: center + Vec3::Y * 0.435,
            rotation: Quat::IDENTITY,
            scale: (0.93 / style.size[0].max(style.size[2])).min(2.4 / style.size[1]),
        },
        style,
        lod,
    );
}

pub(super) fn bench(batch: &mut Batch, center: Vec3, rotation: Quat, palette: &Palette, lod: Lod) {
    let mut piece = |x, y, z, size, tint| {
        batch.surface_oriented_box(
            center + rotation * Vec3::new(x, y, z),
            size,
            rotation,
            tint,
            Surface::Concrete,
        );
    };
    for x in [-0.33, 0.33] {
        for z in [-0.17, 0.17] {
            piece(x, 0.19, z, Vec3::new(0.065, 0.38, 0.064), palette.metal);
        }
        piece(x, 0.56, -0.20, Vec3::new(0.05, 0.32, 0.05), palette.metal);
    }
    piece(0.0, 0.41, 0.0, Vec3::new(0.92, 0.09, 0.45), palette.wood);
    piece(
        0.0,
        0.68,
        -0.20,
        Vec3::new(0.90, 0.16, 0.08),
        shade(palette.wood, 1.09),
    );
    if lod != Lod::Far {
        for z in [-0.14, 0.0, 0.14] {
            piece(
                0.0,
                0.464,
                z,
                Vec3::new(0.86, 0.015, 0.098),
                shade(palette.wood, 1.13),
            );
        }
    }
}

fn stall(
    batch: &mut Batch,
    center: Vec3,
    rotation: Quat,
    palette: &Palette,
    kit: &Kit,
    lod: Lod,
    key: u64,
) {
    let at = |x, y, z| center + rotation * Vec3::new(x, y, z);
    for z in [-0.34, 0.34] {
        let height = 2.18 - 0.18 * ((z + 0.45) / 0.91);
        for x in [-0.39, 0.39] {
            batch.surface_oriented_box(
                at(x, height * 0.5, z),
                Vec3::new(0.053, height, 0.053),
                rotation,
                palette.metal,
                Surface::Sheet,
            );
        }
        batch.surface_oriented_box(
            at(0.0, height - 0.027, z),
            Vec3::new(0.83, 0.047, 0.052),
            rotation,
            palette.metal,
            Surface::Sheet,
        );
    }
    // Slender posts and the tabletop define the same solid footprint with
    // an open leg bay visible below the counter.
    batch.surface_oriented_box(
        at(0.0, 0.88, 0.11),
        Vec3::new(0.83, 0.09, 0.46),
        rotation,
        palette.wood,
        Surface::Oak,
    );
    batch.surface_oriented_box(
        at(0.0, 0.47, -0.26),
        Vec3::new(0.79, 0.06, 0.22),
        rotation,
        palette.wood,
        Surface::Oak,
    );
    let dyed = match key % 3 {
        0 => [0.33, 0.48, 0.47],
        1 => [0.62, 0.31, 0.23],
        _ => [0.52, 0.47, 0.27],
    };
    let canopy = mix_color(kit.style(Role::Roof).color, dyed, 0.81);
    let binding = mix_color(kit.style(Role::Roof).accent, [0.78, 0.70, 0.53], 0.80);
    for band in 0..4_u8 {
        let left = -0.47 + f32::from(band) * 0.235;
        let right = left + 0.235;
        let cloth = if band.is_multiple_of(2) {
            canopy
        } else {
            binding
        };
        let back = -0.45;
        let front = 0.46;
        let peak = 2.18;
        let edge = 2.00;
        batch.face(
            [
                at(left, peak, back),
                at(left, edge, front),
                at(right, edge, front),
                at(right, peak, back),
            ],
            cloth,
        );
        batch.face(
            [
                at(left, edge - 0.12, front),
                at(right, edge - 0.12, front),
                at(right, edge, front),
                at(left, edge, front),
            ],
            cloth,
        );
    }
    if lod != Lod::Far {
        for (x, tint) in [(-0.24, palette.stone), (0.12, binding)] {
            batch.surface_oriented_box(
                at(x, 1.00, 0.04),
                Vec3::new(0.24, 0.16, 0.21),
                rotation,
                tint,
                Surface::Concrete,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    #[test]
    fn generated_court_paving_and_fixtures_follow_tile_ownership_and_collision() {
        let world = worldgen::regional::RegionalWorld::new(731).unwrap();
        let kit = Kit::default();
        for kind in [CourtKind::Garden, CourtKind::Market] {
            let court = world
                .public_courts()
                .iter()
                .copied()
                .find(|court| court.kind == kind)
                .unwrap();
            let cells = court.tiles().collect::<Vec<_>>();
            let coords = cells
                .iter()
                .map(|(point, _)| point.chunk())
                .collect::<BTreeSet<_>>();
            assert!(coords.len() > 1);
            let chunks = coords
                .into_iter()
                .map(|coord| {
                    (
                        coord,
                        ChunkCourts::new(
                            coord,
                            world.courts_in_chunk(coord),
                            world.seed(),
                            &kit,
                            false,
                        ),
                    )
                })
                .collect::<BTreeMap<_, _>>();
            for (point, role) in cells {
                let owner = point.chunk();
                let mut surface = Batch::default();
                let mut decor = Batch::default();
                assert!(chunks[&owner].draw_tile(&mut surface, &mut decor, point, Lod::Mid, &kit));
                assert!(!surface.positions.is_empty());
                assert_eq!(!decor.positions.is_empty(), role.solid());
                assert_eq!(!world.tile(point).walkable(), role.solid());
                assert!(chunks.iter().filter(|(coord, _)| **coord != owner).all(
                    |(_, renderer)| {
                        !renderer.draw_tile(&mut surface, &mut decor, point, Lod::Mid, &kit)
                    }
                ));
            }
        }
    }

    #[test]
    fn paver_support_has_one_owner_and_meets_the_next_chunk_at_any_lod() {
        let kit = Kit::default();
        let garden = Palette::new(CourtKind::Garden, &kit);
        let market = Palette::new(CourtKind::Market, &kit);
        assert_ne!(garden.paver, market.paver);
        assert_eq!(shade(garden.paver[0], 1.0), garden.paver[0]);
        let west = Point::new(-1, -24);
        let east = Point::new(0, -24);
        assert_ne!(west.chunk(), east.chunk());
        assert!(owned_base(west.chunk(), east).is_none());
        assert!(owned_base(east.chunk(), west).is_none());

        let join = |point: Point, lod| {
            let coord = point.chunk();
            let origin = ground(coord.origin());
            let center = owned_base(coord, point).unwrap() + Vec3::Y * PAVEMENT_HEIGHT;
            let mut batch = Batch::default();
            pave(&mut batch, center, &garden, visual_sample(731, point), lod);
            assert!(
                batch
                    .positions
                    .iter()
                    .all(|p| p[1] <= PAVEMENT_HEIGHT + PAVER_RISE + 0.0001)
            );
            batch
                .positions
                .into_iter()
                .map(|p| origin + Vec3::from_array(p))
                .filter(|p| (p.x + 0.5).abs() < 0.0001)
                .map(|p| ((p.y * 1000.0).round() as i32, (p.z * 1000.0).round() as i32))
                .collect::<BTreeSet<_>>()
        };
        let edge = join(west, Lod::Near);
        assert_eq!(edge.len(), 2);
        assert_eq!(edge, join(east, Lod::Far));
        assert_eq!(edge, join(east, Lod::Mid));
    }

    #[test]
    fn furniture_stays_within_solid_tiles_and_market_counters_keep_open_legs() {
        for kit in [
            Kit::builtin("coastal").unwrap(),
            Kit::builtin("survey").unwrap(),
        ] {
            let palette = Palette::new(CourtKind::Market, &kit);
            for lod in [Lod::Near, Lod::Mid, Lod::Far] {
                for tile in [
                    CourtTile::Walk,
                    CourtTile::Lawn,
                    CourtTile::Planter,
                    CourtTile::Bench,
                    CourtTile::Stall,
                ] {
                    for orientation in [Quat::IDENTITY, Quat::from_rotation_y(std::f32::consts::PI)]
                    {
                        let mut batch = Batch::default();
                        fixture(
                            &mut batch,
                            Vec3::ZERO,
                            (tile, orientation),
                            &palette,
                            &kit,
                            lod,
                            731,
                        );
                        assert_eq!(batch.positions.is_empty(), !tile.solid());
                        assert!(batch.positions.iter().all(|point| {
                            point[0].abs() < 0.5 && point[2].abs() < 0.5 && point[1] >= -0.0001
                        }));
                        if matches!(tile, CourtTile::Stall) {
                            let inverse = orientation.inverse();
                            assert!(batch.positions.iter().any(|point| point[1] > 2.1));
                            assert!(
                                !batch
                                    .positions
                                    .iter()
                                    .map(|&point| inverse * Vec3::from_array(point))
                                    .any(|point| {
                                        point.x.abs() < 0.30 && point.z > 0.0 && point.y < 0.80
                                    })
                            );
                        }
                    }
                }
            }
        }
    }
}
