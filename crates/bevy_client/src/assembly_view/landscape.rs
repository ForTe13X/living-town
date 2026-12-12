//! Render the regional shoreline from the same tile mask used for movement.

use super::{
    Batch, CHUNK_SIZE, Kit, Lod, Point, Role, Terrain, Tile, Tint, color, mix_color, unit,
};
use bevy::prelude::*;
use worldgen::{ecology::WoodlandShelter, region::RegionAtlas};

use super::substrate;

const HALO: usize = 5;
const SIDE: usize = CHUNK_SIZE as usize;
const WIDTH: usize = SIDE + 2 * HALO;
// Distances are stored in tenths of a tile. The halo also covers the one-neighbor
// stencil used to reconstruct the surface at a shared edge.
const LIMIT: u8 = 44;
const RIPARIAN_WIDTH: i16 = 31;

pub(super) struct Landscaping {
    origin: Point,
    tiles: [[Tile; SIDE]; SIDE],
    wet: [[bool; WIDTH]; WIDTH],
    distance: [[u8; WIDTH]; WIDTH],
    smooth_sdf: [[f32; WIDTH]; WIDTH],
    palette: Palette,
    substrate: Option<substrate::Field>,
}

impl Landscaping {
    pub(super) fn sample(
        origin: Point,
        kit: &Kit,
        mut tile_at: impl FnMut(Point) -> Tile,
        mut water_at: impl FnMut(Point) -> bool,
    ) -> Self {
        let tiles = std::array::from_fn(|z| {
            std::array::from_fn(|x| tile_at(Point::new(origin.x + x as i32, origin.y + z as i32)))
        });
        let wet = std::array::from_fn(|z| {
            std::array::from_fn(|x| {
                // Wet ground under a crossing counts as submerged. The halo
                // queries atlas water directly to skip procedural lots and roads.
                if (HALO..HALO + SIDE).contains(&x) && (HALO..HALO + SIDE).contains(&z) {
                    submerged(tiles[z - HALO][x - HALO])
                } else {
                    water_at(halo_point(origin, x, z))
                }
            })
        });
        let mut distance = [[LIMIT; WIDTH]; WIDTH];
        distance_to_shore(&wet, &mut distance);
        let smooth_sdf = smooth_signed_distance(&wet, &distance);
        Self {
            origin,
            tiles,
            wet,
            distance,
            smooth_sdf,
            palette: Palette::new(kit),
            substrate: None,
        }
    }

    pub(super) fn with_substrate(
        mut self,
        atlas: Option<&RegionAtlas>,
        version: u32,
        mut tile_at: impl FnMut(Point) -> Tile,
        canopy_shelter: impl FnOnce() -> Option<WoodlandShelter>,
    ) -> Self {
        if let Some(atlas) = atlas {
            let origin = self.origin;
            self.substrate = Some(substrate::Field::sample_with_geology(
                origin,
                atlas.seed(),
                version,
                atlas.is_geology_v3(),
                |p| atlas.climate_at(p),
                |p| {
                    let x = p.x - origin.x;
                    let z = p.y - origin.y;
                    if (0..CHUNK_SIZE).contains(&x) && (0..CHUNK_SIZE).contains(&z) {
                        self.tiles[z as usize][x as usize]
                    } else {
                        tile_at(p)
                    }
                },
                canopy_shelter,
            ));
        }
        self
    }

    pub(super) fn at(&self, x: i32, z: i32) -> Cell<'_> {
        Cell {
            land: self,
            x: x as usize + HALO,
            z: z as usize + HALO,
        }
    }

    fn distance(&self, x: usize, z: usize) -> i16 {
        let distance = i16::from(self.distance[z][x]);
        if self.wet[z][x] { -distance } else { distance }
    }
}

fn submerged(tile: Tile) -> bool {
    matches!(tile.terrain, Terrain::Water | Terrain::Bridge)
}

fn halo_point(origin: Point, x: usize, z: usize) -> Point {
    Point::new(
        origin.x + x as i32 - HALO as i32,
        origin.y + z as i32 - HALO as i32,
    )
}

#[derive(Clone, Copy)]
pub(super) struct Cell<'a> {
    land: &'a Landscaping,
    x: usize,
    z: usize,
}

impl Cell<'_> {
    pub(super) fn tile(self) -> Tile {
        self.land.tiles[self.z - HALO][self.x - HALO]
    }

    pub(super) fn riparian(self) -> bool {
        self.land.distance(self.x, self.z) < RIPARIAN_WIDTH
    }

    pub(super) fn draw_substrate(
        self,
        mesh: &mut substrate::Geometry,
        center: Vec3,
        tile: Tile,
        curved: bool,
    ) -> bool {
        let Some(field) = &self.land.substrate else {
            return false;
        };
        if !substrate::supports_geology(tile, field.is_geology_v3()) {
            return false;
        }
        let profile = self.profile();
        let x = self.x - HALO;
        let z = self.z - HALO;
        let corners = [(0, 0, 0), (1, 0, 2), (0, 1, 6), (1, 1, 8)]
            .map(|(dx, dz, i)| field.at_corner(x + dx, z + dz, profile[i]));
        mesh.draw(center, corners, profile, curved);
        true
    }

    pub(super) fn row_ends(
        self,
        across_x: bool,
        mut terrain_at: impl FnMut(Point) -> Terrain,
    ) -> [f32; 2] {
        let [before, after] = if across_x {
            [(self.x - 1, self.z), (self.x + 1, self.z)]
        } else {
            [(self.x, self.z - 1), (self.x, self.z + 1)]
        };
        let mut reaches = |(x, z): (usize, usize)| {
            if self.land.distance(x, z) < RIPARIAN_WIDTH {
                return false;
            }
            let terrain = if (HALO..HALO + SIDE).contains(&x) && (HALO..HALO + SIDE).contains(&z) {
                self.land.tiles[z - HALO][x - HALO].terrain
            } else {
                terrain_at(halo_point(self.land.origin, x, z))
            };
            terrain == Terrain::Field
        };
        [
            if reaches(before) { -0.5 } else { -0.30 },
            if reaches(after) { 0.5 } else { 0.30 },
        ]
    }

    pub(super) fn draw(
        self,
        ground: &mut Batch,
        center: Vec3,
        terrain: Terrain,
        dry: Tint,
    ) -> bool {
        let d = self.land.distance(self.x, self.z);
        let palette = &self.land.palette;
        match terrain {
            Terrain::Water if d <= -39 => ground.ground_patch(center, [palette.deep; 9]),
            Terrain::Water | Terrain::Field | Terrain::Grass | Terrain::Forest | Terrain::Sand
                if d < 39 =>
            {
                ground.ground_patch(center, self.profile().map(|depth| palette.at(depth, dry)));
            }
            _ => return false,
        }
        true
    }

    pub(super) fn draw_smooth_water_contour(
        self,
        water: &mut Batch,
        mut bed: Option<&mut Batch>,
        center: Vec3,
        terrain: Terrain,
        dry: Tint,
    ) -> bool {
        let d = self.land.distance(self.x, self.z);
        let palette = &self.land.palette;

        if terrain == Terrain::Water && d <= -39 {
            water.ground_patch(center, [palette.deep; 9]);
            if let Some(bed) = bed {
                bed.ground_patch(center - Vec3::Y * 0.42, [palette.silt; 9]);
            }
            return true;
        }

        let smooth = self.smooth_profile();
        let is_shore_dry = matches!(
            terrain,
            Terrain::Field | Terrain::Grass | Terrain::Forest | Terrain::Sand
        ) && d <= 20;
        if terrain != Terrain::Water && !is_shore_dry {
            return false;
        }

        if terrain == Terrain::Water
            && let Some(bed) = bed.as_deref_mut()
        {
            // Keep shallow wet corners rising continuously to y = 0.0 instead of clamping to a
            // hard -0.02 m 1x1 m vertical step ledge right underneath transparent water edges.
            let bed_y = smooth.map(|depth| ((depth - 0.16) * 0.24).clamp(-0.42, 0.0));
            let bed_tints = smooth.map(|depth| palette.at(depth.max(0.0), dry));
            let i = bed.positions.len() as u32;
            for (idx, (z, x)) in [-0.5_f32, 0.0, 0.5]
                .into_iter()
                .flat_map(|z| [-0.5_f32, 0.0, 0.5].into_iter().map(move |x| (z, x)))
                .enumerate()
            {
                bed.positions
                    .push((center + Vec3::new(x, bed_y[idx], z)).to_array());
            }
            bed.normals.extend([[0.0, 1.0, 0.0]; 9]);
            bed.colors.extend(bed_tints);
            for cell in [i, i + 1, i + 3, i + 4] {
                bed.indices
                    .extend([cell, cell + 3, cell + 4, cell, cell + 4, cell + 1]);
            }
        }

        // Clip each 0.5 x 0.5 sub-quad against the smoothed signed distance contour using a
        // uniform water height (no 0.0 vs 0.012 m wet/dry discontinuity) and a genuine sloped
        // wet-bank collar (`d` is stored in tenths of a tile, seeded at +/-5).
        const SHORE_CONTOUR: f32 = 0.28;
        const SHORE_BANK_EDGE: f32 = -0.22;
        const FEATHER_WIDTH: f32 = 0.72;
        let y_off = 0.004_f32;
        let sub_coords = [
            (-0.5_f32, -0.5_f32),
            (0.0, -0.5),
            (0.5, -0.5),
            (-0.5, 0.0),
            (0.0, 0.0),
            (0.5, 0.0),
            (-0.5, 0.5),
            (0.0, 0.5),
            (0.5, 0.5),
        ];
        let sub_quads = [[0, 3, 4, 1], [1, 4, 5, 2], [3, 6, 7, 4], [4, 7, 8, 5]];
        let mut poly_buf: Vec<(f32, f32, f32)> = Vec::with_capacity(8);
        let mut clipped: Vec<(f32, f32, f32)> = Vec::with_capacity(8);
        let mut verts: Vec<(Vec3, Tint)> = Vec::with_capacity(8);
        let smooth_bank = (-14..=14).contains(&d);

        for quad in sub_quads {
            poly_buf.clear();
            for idx in quad {
                let (lx, lz) = sub_coords[idx];
                poly_buf.push((lx, lz, smooth[idx]));
            }
            if smooth_bank
                && let Some(bank) = bed.as_deref_mut()
                && !poly_buf.iter().all(|&(_, _, s)| s < SHORE_BANK_EDGE)
            {
                clipped.clear();
                for i in 0..poly_buf.len() {
                    let a = poly_buf[i];
                    let b = poly_buf[(i + 1) % poly_buf.len()];
                    let a_in = a.2 >= SHORE_BANK_EDGE;
                    let b_in = b.2 >= SHORE_BANK_EDGE;
                    if a_in {
                        clipped.push(a);
                    }
                    if a_in != b_in {
                        let denom = b.2 - a.2;
                        let t = if denom.abs() > 1e-6 {
                            ((SHORE_BANK_EDGE - a.2) / denom).clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        clipped.push((
                            a.0 + (b.0 - a.0) * t,
                            a.1 + (b.1 - a.1) * t,
                            SHORE_BANK_EDGE,
                        ));
                    }
                }
                if clipped.len() >= 3 {
                    verts.clear();
                    for &(lx, lz, sdf) in &clipped {
                        let slope_t = ((0.30 - sdf) / 0.52).clamp(0.0, 1.0);
                        let bank_y = -0.10 * slope_t * slope_t;
                        let mut tint = palette.at(sdf.max(0.02), dry);
                        tint[3] = 1.0;
                        verts.push((center + Vec3::new(lx, bank_y, lz), tint));
                    }
                    bank.triangle_fan_colors(&verts, Vec3::Y);
                }
            }
            if poly_buf.iter().all(|&(_, _, s)| s > SHORE_CONTOUR) {
                continue;
            }
            clipped.clear();
            for i in 0..poly_buf.len() {
                let a = poly_buf[i];
                let b = poly_buf[(i + 1) % poly_buf.len()];
                let a_in = a.2 <= SHORE_CONTOUR;
                let b_in = b.2 <= SHORE_CONTOUR;
                if a_in {
                    clipped.push(a);
                }
                if a_in != b_in {
                    let denom = b.2 - a.2;
                    let t = if denom.abs() > 1e-6 {
                        ((SHORE_CONTOUR - a.2) / denom).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    clipped.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, SHORE_CONTOUR));
                }
            }
            if clipped.len() >= 3 {
                verts.clear();
                for &(lx, lz, sdf) in &clipped {
                    let mut tint = palette.at(sdf, dry);
                    tint[3] = ((SHORE_CONTOUR - sdf) / FEATHER_WIDTH).clamp(0.0, 1.0);
                    verts.push((center + Vec3::new(lx, y_off, lz), tint));
                }
                water.triangle_fan_colors(&verts, Vec3::Y);
            }
        }
        terrain == Terrain::Water || (is_shore_dry && d <= 5 && smooth.iter().all(|&s| s <= 0.65))
    }

    fn smooth_profile(self) -> [f32; 9] {
        let Self { land, x, z } = self;
        let at = |x: usize, z: usize| land.smooth_sdf[z][x];
        let [nw, n, ne, w, c, e, sw, s, se] = [
            at(x - 1, z - 1),
            at(x, z - 1),
            at(x + 1, z - 1),
            at(x - 1, z),
            at(x, z),
            at(x + 1, z),
            at(x - 1, z + 1),
            at(x, z + 1),
            at(x + 1, z + 1),
        ];
        [
            ((nw + n) + (w + c)) * 0.25,
            (n + c) * 0.5,
            ((n + ne) + (c + e)) * 0.25,
            (w + c) * 0.5,
            c,
            (c + e) * 0.5,
            ((w + c) + (sw + s)) * 0.25,
            (c + s) * 0.5,
            ((c + e) + (s + se)) * 0.25,
        ]
    }

    fn profile(self) -> [f32; 9] {
        let Self { land, x, z } = self;
        let at = |x, z| land.distance(x, z) as f32 * 0.1;
        let [nw, n, ne, w, c, e, sw, s, se] = [
            at(x - 1, z - 1),
            at(x, z - 1),
            at(x + 1, z - 1),
            at(x - 1, z),
            at(x, z),
            at(x + 1, z),
            at(x - 1, z + 1),
            at(x, z + 1),
            at(x + 1, z + 1),
        ];
        // Compute shared north/south and east/west values in the same order in
        // adjoining chunks. Keep the original class at the center of each tile.
        [
            ((nw + n) + (w + c)) * 0.25,
            (n + c) * 0.5,
            ((n + ne) + (c + e)) * 0.25,
            (w + c) * 0.5,
            c,
            (c + e) * 0.5,
            ((w + c) + (sw + s)) * 0.25,
            (c + s) * 0.5,
            ((c + e) + (s + se)) * 0.25,
        ]
    }

    pub(super) fn details(
        self,
        decor: &mut Batch,
        center: Vec3,
        terrain: Terrain,
        kit: &Kit,
        sample: u64,
        lod: Lod,
    ) {
        let depth = self.land.distance(self.x, self.z);
        if terrain == Terrain::Water && lod != Lod::Far && depth <= -9 {
            let shallows = depth > -25;
            if sample.is_multiple_of(if shallows { 6 } else { 19 }) {
                let gradient = Vec2::new(
                    f32::from(self.land.distance(self.x + 1, self.z) - depth),
                    f32::from(self.land.distance(self.x, self.z + 1) - depth),
                );
                let along = Vec2::new(-gradient.y, gradient.x)
                    .try_normalize()
                    .unwrap_or(Vec2::X);
                let style = kit.style(Role::Water);
                let streak = mix_color(
                    style.accent,
                    [0.61, 0.66, 0.55],
                    if shallows { 0.31 } else { 0.13 },
                );
                let offset =
                    Vec3::new(unit(sample >> 15) - 0.5, 0.0, unit(sample >> 32) - 0.5) * 0.31;
                let rotation = Quat::from_rotation_y(-along.y.atan2(along.x));
                let at = |x, z| center + offset + Vec3::Y * 0.007 + rotation * Vec3::new(x, 0.0, z);
                let length = 0.19 + 0.16 * unit(sample >> 37);
                decor.face(
                    [
                        at(-length, 0.0),
                        at(-0.08, 0.025),
                        at(length, 0.0),
                        at(0.07, -0.016),
                    ],
                    streak,
                );
            }
        } else if matches!(terrain, Terrain::Field | Terrain::Sand | Terrain::Grass)
            && (10..RIPARIAN_WIDTH).contains(&depth)
            && lod != Lod::Far
            && sample % 19 < 3
        {
            let reed = kit.style(Role::Grass);
            let origin =
                center + Vec3::new(unit(sample >> 15) - 0.5, 0.0, unit(sample >> 23) - 0.5) * 0.51;
            let height = 0.26 + 0.25 * unit(sample >> 31);
            for (x, z, tilt) in [
                (-0.05, -0.04, 0.24),
                (0.0, 0.01, -0.12),
                (0.06, 0.05, -0.32),
            ] {
                let stalk = mix_color(reed.color, [0.61, 0.54, 0.32], 0.36 + tilt);
                decor.oriented_box(
                    origin + Vec3::new(x, 0.5 * height, z),
                    Vec3::new(0.036, height, 0.033),
                    Quat::from_rotation_z(tilt),
                    stalk,
                );
            }
        }
    }
}

struct Palette {
    deep: Tint,
    shallow: Tint,
    silt: Tint,
    verge: Tint,
}

impl Palette {
    fn new(kit: &Kit) -> Self {
        let water = kit.style(Role::Water);
        let grass = kit.style(Role::Grass);
        Self {
            deep: mix_color(water.color, [0.16, 0.31, 0.31], 0.35),
            shallow: mix_color(water.accent, [0.39, 0.51, 0.39], 0.49),
            silt: color([0.45, 0.41, 0.30], 1.0),
            verge: mix_color(grass.color, [0.37, 0.46, 0.29], 0.58),
        }
    }

    fn at(&self, depth: f32, dry: Tint) -> Tint {
        let blend = |a: Tint, b: Tint, lo: f32, hi: f32| {
            let weight = ((depth - lo) / (hi - lo)).clamp(0.0, 1.0);
            std::array::from_fn(|i| a[i] + (b[i] - a[i]) * weight)
        };
        if depth <= -0.6 {
            blend(self.deep, self.shallow, -2.8, -0.6)
        } else if depth <= 0.2 {
            blend(self.shallow, self.silt, -0.6, 0.2)
        } else if depth <= 1.15 {
            blend(self.silt, self.verge, 0.2, 1.15)
        } else {
            blend(self.verge, dry, 1.65, 2.8)
        }
    }
}

pub(super) fn water_to_silt(kit: &Kit) -> [Tint; 3] {
    let palette = Palette::new(kit);
    [palette.deep, palette.shallow, palette.silt]
}

fn smooth_signed_distance(
    wet: &[[bool; WIDTH]; WIDTH],
    distance: &[[u8; WIDTH]; WIDTH],
) -> [[f32; WIDTH]; WIDTH] {
    let mut cur = [[0.0_f32; WIDTH]; WIDTH];
    for z in 0..WIDTH {
        for x in 0..WIDTH {
            let mag = f32::from(distance[z][x]) * 0.1;
            cur[z][x] = if wet[z][x] { -mag } else { mag };
        }
    }
    // Two symmetric separable [0.25, 0.5, 0.25] passes fit comfortably within HALO = 5 so
    // diagonal staircase corners round into smooth contours while matching across chunk borders.
    let mut tmp = cur;
    for _ in 0..2 {
        for z in 0..WIDTH {
            for x in 1..WIDTH - 1 {
                tmp[z][x] = (cur[z][x - 1] + cur[z][x + 1]) * 0.25 + cur[z][x] * 0.5;
            }
        }
        for z in 1..WIDTH - 1 {
            for x in 0..WIDTH {
                cur[z][x] = (tmp[z - 1][x] + tmp[z + 1][x]) * 0.25 + tmp[z][x] * 0.5;
            }
        }
    }
    cur
}

fn distance_to_shore(wet: &[[bool; WIDTH]; WIDTH], distance: &mut [[u8; WIDTH]; WIDTH]) {
    let mut edge = false;
    for z in 1..WIDTH - 1 {
        for x in 1..WIDTH - 1 {
            if [wet[z][x - 1], wet[z][x + 1], wet[z - 1][x], wet[z + 1][x]]
                .into_iter()
                .any(|neighbor| neighbor != wet[z][x])
            {
                distance[z][x] = 5;
                edge = true;
            }
        }
    }
    if !edge {
        return;
    }
    // A bounded chamfer distance keeps sampling proportional to chunk area.
    for z in 1..WIDTH - 1 {
        for x in 1..WIDTH - 1 {
            distance[z][x] = distance[z][x]
                .min(distance[z][x - 1] + 10)
                .min(distance[z - 1][x] + 10)
                .min(distance[z - 1][x - 1] + 14)
                .min(distance[z - 1][x + 1] + 14);
        }
    }
    for z in (1..WIDTH - 1).rev() {
        for x in (1..WIDTH - 1).rev() {
            distance[z][x] = distance[z][x]
                .min(distance[z][x + 1] + 10)
                .min(distance[z + 1][x] + 10)
                .min(distance[z + 1][x + 1] + 14)
                .min(distance[z + 1][x - 1] + 14)
                .min(LIMIT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(terrain: Terrain) -> Tile {
        Tile {
            terrain,
            feature: None,
            elevation: 90,
        }
    }

    #[test]
    fn shared_shore_vertices_match_on_signed_chunk_edges() {
        let wet_or_dry = |p: Point| {
            tile(if 2 * p.x < p.y {
                Terrain::Water
            } else {
                Terrain::Field
            })
        };
        let kit = Kit::default();
        let at = |p: Point| {
            let origin = p.chunk().origin();
            let land = Landscaping::sample(origin, &kit, wet_or_dry, |p| submerged(wet_or_dry(p)));
            let cell = land.at(p.x - origin.x, p.y - origin.y);
            let dry = color([0.45, 0.37, 0.22], 1.0);
            let mut batch = Batch::default();
            assert!(cell.draw(
                &mut batch,
                Vec3::new(p.x as f32, 0.0, p.y as f32),
                cell.tile().terrain,
                dry
            ));
            batch
                .positions
                .into_iter()
                .zip(batch.colors)
                .collect::<Vec<_>>()
        };
        let shared = |p: Point, axis: usize| {
            at(p)
                .into_iter()
                .filter(|(v, _)| v[axis] == -0.5)
                .collect::<Vec<_>>()
        };
        let edge_x = shared(Point::new(-1, 0), 0);
        let edge_z = shared(Point::new(0, -1), 2);
        assert_eq!(edge_x.len(), 3);
        assert_eq!(edge_z.len(), 3);
        assert_eq!(edge_x, shared(Point::new(0, 0), 0));
        assert_eq!(edge_z, shared(Point::new(0, 0), 2));
    }

    #[test]
    fn furrows_retreat_from_shore_and_end_at_dry_field_edges() {
        let terrain = |p: Point| match p.x {
            ..=0 => Terrain::Water,
            1..=6 => Terrain::Field,
            _ => Terrain::Road,
        };
        let land = Landscaping::sample(
            Point::new(0, 0),
            &Kit::default(),
            |p| tile(terrain(p)),
            |p| terrain(p) == Terrain::Water,
        );
        for x in 1..=3 {
            assert!(land.at(x, 0).riparian());
        }
        assert!(!land.at(4, 0).riparian());
        assert_eq!(land.at(4, 0).row_ends(true, terrain), [-0.30, 0.5]);
        assert_eq!(land.at(5, 0).row_ends(true, terrain), [-0.5, 0.5]);
        assert_eq!(land.at(6, 0).row_ends(true, terrain), [-0.5, 0.30]);
    }

    #[test]
    fn natural_material_weights_follow_shared_vertices_across_both_signed_seams() {
        let atlas = RegionAtlas::with_connected_lakes(731);
        let ground_at = |p: Point| {
            tile(match p.x + p.y {
                ..=-2 => Terrain::Water,
                -1 => Terrain::Sand,
                0..=1 => Terrain::Grass,
                _ => Terrain::Forest,
            })
        };
        let at = |point: Point| {
            let origin = point.chunk().origin();
            let land = Landscaping::sample(origin, &Kit::default(), ground_at, |p| {
                submerged(ground_at(p))
            })
            .with_substrate(Some(&atlas), 0, ground_at, || None);
            let cell = land.at(point.x - origin.x, point.y - origin.y);
            let mut mesh = substrate::Geometry::default();
            assert!(cell.draw_substrate(
                &mut mesh,
                Vec3::new(point.x as f32, 0.0, point.y as f32),
                cell.tile(),
                false,
            ));
            mesh.samples().collect::<Vec<_>>()
        };
        for (left, right, axis) in [
            (Point::new(-1, 0), Point::new(0, 0), 0),
            (Point::new(1, -1), Point::new(1, 0), 2),
        ] {
            let shared = |p| {
                let mut edge: Vec<_> = at(p)
                    .into_iter()
                    .filter(|(pos, _, _)| pos[axis] == -0.5)
                    .collect();
                edge.sort_by(|(a, _, _), (b, _, _)| a[2 - axis].total_cmp(&b[2 - axis]));
                edge
            };
            let left = shared(left);
            assert_eq!(left.len(), 3);
            assert_eq!(left, shared(right));
            for (_, weights, _) in left {
                assert!((weights.iter().sum::<f32>() - 1.0).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn sediment_shares_all_three_waterline_samples_across_a_chunk_edge() {
        let atlas = RegionAtlas::with_connected_lakes(731);
        let at = |p: Point| {
            tile(if p.x * 2 < p.y {
                Terrain::Water
            } else {
                Terrain::Sand
            })
        };
        let left = Landscaping::sample(Point::new(-24, 0), &Kit::default(), at, |p| {
            submerged(at(p))
        });
        let right =
            Landscaping::sample(Point::new(0, 0), &Kit::default(), at, |p| submerged(at(p)))
                .with_substrate(Some(&atlas), 0, at, || None);
        let wet = left.at(23, 0);
        let bank = right.at(0, 0);
        assert_eq!(wet.tile().terrain, Terrain::Water);
        assert_eq!(bank.tile().terrain, Terrain::Sand);
        let mut mesh = substrate::Geometry::default();
        assert!(bank.draw_substrate(&mut mesh, Vec3::ZERO, bank.tile(), false));
        let shared: Vec<_> = mesh
            .samples()
            .filter_map(|(pos, _, depth)| (pos[0] == -0.5).then_some(depth))
            .collect();
        assert_eq!(shared, [2, 5, 8].map(|i| wet.profile()[i]));
    }
}
