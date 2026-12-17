//! Chunk-owned yards and street-facing details on roadside housing parcels.

use bevy::prelude::*;
use std::f32::consts::TAU;
use worldgen::{FringeSite, FringeTile};

use super::{
    Batch, CHUNK_SIZE, ChunkCoord, FLOOR, FRAC_PI_2, FacadeFace, Kit, Lod, Point, RegionalFacade,
    Role, SIDES, Surface, Tint, color, compact, ground, mix_color, unit, visual_sample,
};

const YARD_KEY: u64 = 0x3a9e_b996_f7f2_e6bf;
const SIDE: usize = CHUNK_SIZE as usize;
const DRIVE_TOP: f32 = 0.012;

pub(super) struct ChunkFringe {
    origin: Point,
    sites: Vec<FringeSite>,
    tiles: Vec<Option<YardTile>>,
    palette: Palette,
    fitted_turf: bool,
}

#[derive(Clone, Copy)]
struct YardTile {
    site: usize,
    role: FringeTile,
    landing: Option<u8>,
}

impl ChunkFringe {
    pub(super) fn new(
        coord: ChunkCoord,
        sites: Vec<FringeSite>,
        kit: &Kit,
        fitted_turf: bool,
    ) -> Self {
        let origin = coord.origin();
        let mut tiles = if sites.is_empty() {
            Vec::new()
        } else {
            vec![None; SIDE * SIDE]
        };
        // The world query already spatially indexes sites. Only the owned
        // intersection enters the grid used by the per-tile drawing loop.
        for (index, site) in sites.iter().enumerate() {
            let landing = site
                .kitchen_yard_door()
                .zip(site.kitchen_yard_approach())
                .and_then(|(door, at)| compact::doorway_side(door, at).map(|side| (at, side)));
            let xmin = site.min.x.max(origin.x);
            let xmax = site.max.x.min(origin.x + CHUNK_SIZE);
            let zmin = site.min.y.max(origin.y);
            let zmax = site.max.y.min(origin.y + CHUNK_SIZE);
            for z in zmin..zmax {
                for x in xmin..xmax {
                    let point = Point::new(x, z);
                    if let Some(
                        role @ (FringeTile::Lawn | FringeTile::Drive | FringeTile::Planting),
                    ) = site.tile(point)
                    {
                        let slot = (z - origin.y) as usize * SIDE + (x - origin.x) as usize;
                        tiles[slot] = Some(YardTile {
                            site: index,
                            role,
                            landing: landing.and_then(|(at, side)| {
                                (at == point && role == FringeTile::Lawn).then_some(side as u8)
                            }),
                        });
                    }
                }
            }
        }
        Self {
            origin,
            sites,
            tiles,
            palette: Palette::new(kit),
            fitted_turf,
        }
    }

    pub(super) fn site_for_building(&self, id: Point) -> Option<FringeSite> {
        self.sites.iter().copied().find(|site| site.id == id)
    }

    pub(super) fn draw_tile(
        &self,
        surface: &mut Batch,
        decor: &mut Batch,
        point: Point,
        lod: Lod,
        seed: u64,
    ) -> bool {
        if self.tiles.is_empty() {
            return false;
        }
        let x = (point.x - self.origin.x) as usize;
        let z = (point.y - self.origin.y) as usize;
        let Some(tile) = self.tiles[z * SIDE + x] else {
            return false;
        };
        let site = self.sites[tile.site];
        let palette = &self.palette;
        let base = Vec3::new(x as f32, 0.0, z as f32);
        let key = visual_sample(seed ^ YARD_KEY, point);
        let (across, depth) = local(site, site.id, point);
        match tile.role {
            FringeTile::Lawn | FringeTile::Planting => {
                let broad = visual_sample(
                    seed ^ YARD_KEY,
                    Point::new(point.x.div_euclid(5), point.y.div_euclid(5)),
                );
                let tone = 0.96 + 0.06 * unit(broad) + 0.025 * unit(key);
                if tile.role == FringeTile::Lawn && self.fitted_turf {
                    surface.cut_turf(base, 1.0);
                } else {
                    surface.horizontal(base, Vec2::ONE, shade(palette.lawn, tone));
                }
                if let Some(side) = tile.landing {
                    compact::kitchen_landing(surface, base, usize::from(side), palette.landing);
                }
                if tile.role == FringeTile::Planting {
                    if point == site.mailbox {
                        mailbox(decor, base, site, palette, lod);
                    } else {
                        garden(decor, base, palette, lod, key, across);
                    }
                }
            }
            FringeTile::Drive => driveway(
                surface,
                decor,
                DriveCell {
                    site,
                    point,
                    base,
                    across,
                    depth,
                },
                palette,
                lod,
                key,
            ),
            _ => unreachable!("only grounds are indexed for fringe drawing"),
        }
        true
    }
}

struct Palette {
    lawn: Tint,
    landing: Tint,
    drive: Tint,
    drive_edge: Tint,
    wood: Tint,
    trim: Tint,
    roof: Tint,
    soil: Tint,
    leaf: Tint,
    shrub: Tint,
    bright: Tint,
    blossom: [Tint; 2],
    mailbox: Tint,
    flag: Tint,
    tree_height: f32,
}

impl Palette {
    fn new(kit: &Kit) -> Self {
        let grass = kit.style(Role::Grass);
        let tree = kit.style(Role::Tree);
        let road = kit.style(Role::Road);
        let wall = kit.style(Role::Wall);
        let wood = kit.style(Role::Floor);
        Self {
            lawn: mix_color(grass.color, [0.38, 0.53, 0.31], 0.46),
            landing: mix_color(road.accent, [0.58, 0.54, 0.47], 0.66),
            drive: mix_color(road.color, [0.39, 0.40, 0.38], 0.67),
            drive_edge: mix_color(road.accent, [0.50, 0.49, 0.43], 0.75),
            wood: mix_color(wood.color, [0.62, 0.50, 0.36], 0.59),
            trim: mix_color(wall.accent, [0.82, 0.78, 0.65], 0.83),
            roof: mix_color(kit.style(Role::Roof).color, [0.34, 0.37, 0.36], 0.44),
            soil: mix_color(wood.color, [0.34, 0.27, 0.21], 0.88),
            leaf: mix_color(tree.color, [0.31, 0.46, 0.30], 0.63),
            shrub: mix_color(tree.color, [0.39, 0.49, 0.33], 0.71),
            bright: mix_color(grass.accent, [0.71, 0.69, 0.40], 0.71),
            blossom: [
                color([0.84, 0.71, 0.43], 1.05),
                color([0.70, 0.43, 0.39], 1.05),
            ],
            mailbox: mix_color(wall.accent, [0.26, 0.30, 0.29], 0.71),
            flag: color([0.74, 0.34, 0.25], 1.08),
            tree_height: (tree.size[1] * 1.28).clamp(2.0, 3.2),
        }
    }
}

fn local(site: FringeSite, origin: Point, point: Point) -> (i32, i32) {
    let [dx, dz] = site.forward;
    let (x, z) = (point.x - origin.x, point.y - origin.y);
    (x * dz - z * dx, x * dx + z * dz)
}

fn turn(site: FringeSite) -> usize {
    let [dx, dz] = site.forward;
    SIDES
        .iter()
        .position(|&side| side == (-dx, -dz))
        .expect("fringe entrance is cardinal")
}

/// Match the ordinary house facade and its restored above-ground cutaway.
pub(super) fn dress_facade(site: FringeSite, facade: &mut RegionalFacade, kit: &Kit, seed: u64) {
    let board_colors = [[0.73, 0.73, 0.63], [0.61, 0.67, 0.64], [0.72, 0.61, 0.51]];
    let choice = (visual_sample(seed ^ YARD_KEY, site.id) % 3) as usize;
    let siding = kit.style(Role::Wall);
    facade.skin = std::array::from_fn(|i| board_colors[choice][i] * 0.79 + siding.color[i] * 0.21);
    facade.frame = mix_color(siding.accent, [0.82, 0.79, 0.70], 0.75);
    facade.street_face = turn(site);
    facade.finish = super::Surface::Siding;
    facade.compact_home = site.compact_family().is_some();
}

struct DriveCell {
    site: FringeSite,
    point: Point,
    base: Vec3,
    across: i32,
    depth: i32,
}

fn driveway(
    surface: &mut Batch,
    decor: &mut Batch,
    cell: DriveCell,
    palette: &Palette,
    lod: Lod,
    key: u64,
) {
    let DriveCell {
        site,
        point,
        base,
        across,
        depth,
    } = cell;
    let paving = base + Vec3::Y * DRIVE_TOP;
    let frontage = turn(site);
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * frontage as f32);
    let driveway_tint = shade(palette.drive, 0.98 + 0.045 * unit(key));
    if site.is_drive_mouth(point) {
        // The pavement mouth shares the last road tile's ground silhouette.
        driveway_mouth(surface, base, rotation, driveway_tint);
        return;
    }
    surface.horizontal(paving, Vec2::ONE, driveway_tint);

    // The little deck is applied only on the accessible driveway immediately
    // outside the front door. Its shallow riser meets the house slab.
    if depth == -1 && across.abs() <= 1 {
        let center = paving + rotation * Vec3::new(0.0, 0.017, 0.08);
        decor.surface_oriented_box(
            center,
            Vec3::new(1.0, 0.037, 0.82),
            rotation,
            palette.wood,
            Surface::Oak,
        );
        if lod != Lod::Far {
            for row in [-0.24, -0.075, 0.09, 0.255, 0.42] {
                let deck_joint = paving + rotation * Vec3::new(0.0, 0.037, row);
                let extent = oriented_extent(frontage, 1.0, 0.010);
                decor.horizontal(deck_joint, extent, shade(palette.wood, 0.77));
            }
            if across == 0 {
                decor.horizontal(
                    paving + rotation * Vec3::new(0.0, 0.040, 0.20),
                    oriented_extent(frontage, 0.58, 0.37),
                    shade(palette.mailbox, 0.83),
                );
            }
        }
        return;
    }

    let [dx, dz] = site.forward;
    for sign in [-1, 1] {
        let adjacent = Point::new(point.x + sign * dz, point.y - sign * dx);
        if site.tile(adjacent) != Some(FringeTile::Drive) {
            let edge_x = sign as f32 * 0.46;
            let [left, right] = [edge_x - 0.03, edge_x + 0.03];
            let at = |x, z| paving + rotation * Vec3::new(x, 0.003, z);
            decor.face(
                [
                    at(left, -0.5),
                    at(left, 0.5),
                    at(right, 0.5),
                    at(right, -0.5),
                ],
                palette.drive_edge,
            );
        }
    }
}

fn driveway_mouth(batch: &mut Batch, center: Vec3, rotation: Quat, tint: Tint) {
    let at = |x, y, z| center + rotation * Vec3::new(x, 0.0, z) + Vec3::Y * y;
    batch.face(
        [
            at(-0.5, 0.0, -0.5),
            at(-0.5, DRIVE_TOP, 0.5),
            at(0.5, DRIVE_TOP, 0.5),
            at(0.5, 0.0, -0.5),
        ],
        tint,
    );
}

fn oriented_extent(turn: usize, across: f32, depth: f32) -> Vec2 {
    if turn.is_multiple_of(2) {
        Vec2::new(across, depth)
    } else {
        Vec2::new(depth, across)
    }
}

pub(super) fn porch(batch: &mut Batch, site: FringeSite, origin: Vec3, kit: &Kit) {
    let [dx, dz] = site.forward;
    let approach = Point::new(site.id.x - dx, site.id.y - dz);
    if site.tile(approach) != Some(FringeTile::Drive) {
        return;
    }
    let palette = Palette::new(kit);
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * turn(site) as f32);
    let base = ground(site.id) - origin + Vec3::Y * FLOOR;
    let at = |across, height, depth| base + rotation * Vec3::new(across, height, depth);
    let eave = 2.31;
    let ridge = 2.67;
    let front = -1.45;
    let wall = -0.47;
    for (left, right) in [((-1.26, eave), (0.0, ridge)), ((0.0, ridge), (1.26, eave))] {
        let a = at(left.0, left.1, front);
        let b = at(right.0, right.1, front);
        batch.face(
            [a, at(left.0, left.1, wall), at(right.0, right.1, wall), b],
            palette.roof,
        );
        let lip = Vec3::Y * 0.10;
        batch.face([b, b - lip, a - lip, a], palette.trim);
        let fascia = FacadeFace { base, rotation };
        fascia.panel(
            batch,
            Vec3::new((left.0 + right.0) * 0.5, eave - 0.075, front + 0.018),
            Vec2::new(1.26, 0.15),
            palette.wood,
        );
    }
    batch.face(
        [
            at(1.26, eave, front + 0.025),
            at(-1.26, eave, front + 0.025),
            at(0.0, ridge - 0.025, front + 0.025),
            at(0.0, ridge - 0.025, front + 0.025),
        ],
        palette.wood,
    );
    for side in [-0.99, 0.99] {
        batch.surface_oriented_box(
            at(side, eave - 0.14, -0.75),
            Vec3::new(0.14, 0.20, 0.55),
            rotation,
            palette.trim,
            Surface::Concrete,
        );
    }
}

fn mailbox(batch: &mut Batch, base: Vec3, site: FringeSite, palette: &Palette, lod: Lod) {
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * turn(site) as f32);
    let at = |across, y, depth| base + rotation * Vec3::new(across, y, depth);
    for (center, size, tint) in [
        (
            at(0.0, 0.50, 0.03),
            Vec3::new(0.10, 1.00, 0.10),
            palette.trim,
        ),
        (
            at(0.0, 1.05, 0.00),
            Vec3::new(0.28, 0.18, 0.41),
            palette.mailbox,
        ),
        (
            at(0.0, 1.155, 0.00),
            Vec3::new(0.22, 0.05, 0.41),
            palette.mailbox,
        ),
        (
            at(0.151, 1.13, 0.074),
            Vec3::new(0.025, 0.23, 0.042),
            palette.flag,
        ),
        (
            at(0.152, 1.24, 0.026),
            Vec3::new(0.026, 0.07, 0.12),
            palette.flag,
        ),
    ] {
        batch.surface_oriented_box(center, size, rotation, tint, Surface::Concrete);
    }
    if lod == Lod::Far {
        return;
    }
    let face = FacadeFace { base, rotation };
    face.panel(
        batch,
        Vec3::new(0.0, 1.054, -0.209),
        Vec2::new(0.24, 0.12),
        palette.trim,
    );
    let number = 100 + visual_sample(YARD_KEY, site.id) % 900;
    for (index, divisor) in [100, 10, 1].into_iter().enumerate() {
        let glyph = DIGITS[((number / divisor) % 10) as usize];
        for (row, mask) in glyph.into_iter().enumerate() {
            for col in 0..3 {
                if mask & (4 >> col) != 0 {
                    let x = (5.0 - (index * 4 + col) as f32) * 0.014;
                    let y = 1.054 + (2.0 - row as f32) * 0.014;
                    face.panel(
                        batch,
                        Vec3::new(x, y, -0.212),
                        Vec2::splat(0.0141),
                        palette.mailbox,
                    );
                }
            }
        }
    }
}

const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 2, 2, 2],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

fn garden(batch: &mut Batch, base: Vec3, palette: &Palette, lod: Lod, key: u64, across: i32) {
    batch.horizontal(base + Vec3::Y * 0.009, Vec2::splat(0.87), palette.soil);
    if across.abs() >= 4 && key.is_multiple_of(4) {
        let height = palette.tree_height * (0.90 + 0.18 * unit(key >> 8));
        let trunk = height * 0.67;
        batch.surface_box(
            base + Vec3::Y * trunk * 0.5,
            Vec3::new(0.14, trunk, 0.13),
            palette.soil,
            Surface::Soil,
        );
        foliage(
            batch,
            base + Vec3::Y * (height * 0.39),
            Vec3::new(0.74, height * 0.62, 0.68),
            palette.leaf,
            lod,
            key,
        );
        if lod != Lod::Far {
            foliage(
                batch,
                base + Vec3::new(0.27, height * 0.49, -0.14),
                Vec3::new(0.47, height * 0.44, 0.46),
                shade(palette.leaf, 1.13),
                lod,
                key >> 8,
            );
        }
    } else {
        let height = 0.41 + 0.22 * unit(key >> 13);
        foliage(
            batch,
            base + Vec3::Y * 0.04,
            Vec3::new(0.43, height, 0.38),
            shade(palette.shrub, 0.94 + 0.14 * unit(key >> 22)),
            lod,
            key,
        );
        if lod != Lod::Far {
            let blooms = if lod == Lod::Near { 5 } else { 3 };
            for i in 0..blooms {
                let angle = i as f32 * 2.4 + unit(key) * TAU;
                let (s, c) = angle.sin_cos();
                let offset = Vec3::new(c * 0.24, height * 0.84, s * 0.22);
                let tint = palette.blossom[((key as usize) ^ i) & 1];
                batch.tapered(base + offset, Vec3::new(0.10, 0.082, 0.10), 0.55, tint);
            }
            batch.tapered(
                base + Vec3::new(-0.16, height * 0.05, 0.26),
                Vec3::new(0.36, 0.21, 0.23),
                0.42,
                palette.bright,
            );
        }
    }
}

/// Low-poly leaves from joined rings. The same x/z footprint is retained in
/// the cheaper tier and all vertices remain part of the parcel's shared batch.
fn foliage(batch: &mut Batch, base: Vec3, size: Vec3, tint: Tint, lod: Lod, key: u64) {
    let sides = if lod == Lod::Far { 5 } else { 7 };
    let phase = unit(key >> 12) * TAU;
    let ring = |index, height, radius| {
        let angle = phase + index as f32 * TAU / sides as f32;
        let (s, c) = angle.sin_cos();
        base + size * Vec3::new(c * radius, height, s * radius)
    };
    for index in 0..sides {
        let next = (index + 1) % sides;
        let lower = |i| ring(i, 0.05, 0.52);
        let mid = |i| ring(i, 0.41, 1.0);
        let high = |i| ring(i, 0.72, 0.76);
        let top = base + Vec3::Y * size.y * 1.02;
        batch.face([lower(index), mid(index), mid(next), lower(next)], tint);
        batch.face(
            [mid(index), high(index), high(next), mid(next)],
            shade(tint, 1.04),
        );
        batch.face(
            [high(index), top, high(next), high(next)],
            shade(tint, 1.10),
        );
    }
}

fn shade(tint: Tint, amount: f32) -> Tint {
    [
        tint[0] * amount,
        tint[1] * amount,
        tint[2] * amount,
        tint[3],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn driveway_mouth_meets_road_and_drive_across_every_frontage() {
        let point = Point::new(-24, 23);
        for direction in 0..4 {
            let rotation = Quat::from_rotation_y(-FRAC_PI_2 * direction as f32);
            let mut paving = Batch::default();
            driveway_mouth(
                &mut paving,
                ground(point) - ground(point.chunk().origin()),
                rotation,
                [1.0; 4],
            );
            let positions: Vec<_> = paving
                .positions
                .iter()
                .copied()
                .map(Vec3::from_array)
                .collect();
            assert_eq!(positions[0].y, 0.0);
            assert_eq!(positions[3].y, 0.0);
            assert_eq!(positions[1].y, DRIVE_TOP);
            assert_eq!(positions[2].y, DRIVE_TOP);
            assert!(((positions[3] - positions[0]).length() - 1.0).abs() < 0.0001);
            assert!(((positions[1] - positions[2]).length() - 1.0).abs() < 0.0001);
            assert!(paving.normals[0][1] > 0.99);
        }
    }
}
