//! Short ground cover rooted in the composed habitat, with no collision state.

use std::collections::VecDeque;

use super::CanopyStem;
use crate::{
    CHUNK_SIZE, ChunkCoord, Point, Terrain, Tile, WORLD_LIMIT,
    landscape::noise,
    region::ClimateSample,
    regional::{
        DENSE_HABITAT_COVER_REGION_GENERATOR_VERSION, HABITAT_COVER_REGION_GENERATOR_VERSION,
        INLAND_RELIEF_REGION_GENERATOR_VERSION, LANDSCAPE_TURF_REGION_GENERATOR_VERSION,
    },
    sample,
};

const MAX_BANK_STEPS: usize = 6;
const SHADE_RADIUS: u32 = 5;
const MAX_BANK_STEP_RISE: u8 = 2;
const ROOT_SIDE: usize = CHUNK_SIZE as usize;
const SHELTER_SIDE: usize = ROOT_SIDE + 2;
const QUARTERS_PER_METRE: i32 = 4;
const TRUNK: u8 = u8::MAX;
const SIDE: usize = CHUNK_SIZE as usize + 2 * MAX_BANK_STEPS;
const GROUPS: u64 = 0xd09c_8001_dce8_ce6d;
const POCKETS: u64 = 0x32cc_afce_548e_6fa1;
const ROOT: u64 = 0x261e_c99b_81ce_bea5;
const MIX: u64 = 0x753c_cf09_ad46_18e7;
const SHIFT: u64 = 0x8cae_809b_eec6_c99a;
const GRASS_TONE: u64 = 0xf2ee_a8a9_36bd_7c85;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum CoverKind {
    Bunchgrass,
    Straw,
    Fern,
    LeafLitter,
    Moss,
    Sedge,
    Rush,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CoverPatch {
    /// Owning tile center. Offset components are along world x and y.
    pub at: Point,
    /// Signed local placement in millimetres, bounded by ±180 on each axis.
    pub offset_mm: [i16; 2],
    pub kind: CoverKind,
    pub variant: u8,
    /// Relative density at this root, from one to three stems or clusters.
    pub density: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HabitatGround {
    /// Final ground including paved surfaces, buildings, walls and crops.
    pub tile: Tile,
    pub climate: ClimateSample,
    /// Signed standing or flowing water, including water beneath a bridge.
    pub water: bool,
    /// Already allocated ground, such as a clear approach or managed bed.
    pub reserved: bool,
}

impl HabitatGround {
    fn accepts_cover(self) -> bool {
        !self.water
            && !self.reserved
            && self.tile.feature.is_none()
            && matches!(
                self.tile.terrain,
                Terrain::Grass | Terrain::Forest | Terrain::Sand
            )
    }

    fn has_clear_margin(self) -> bool {
        !self.reserved
            && self.tile.feature.is_none()
            && matches!(
                self.tile.terrain,
                Terrain::Water | Terrain::Grass | Terrain::Forest | Terrain::Sand
            )
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HabitatCover {
    /// Owned roots in row-major tile order, without anchors from adjacent chunks.
    pub patches: Vec<CoverPatch>,
}

/// Crown shelter at one-metre tile centres plus a one-metre halo.
///
/// Adjacent chunks interpolate the same four signed samples at their shared
/// ground vertices. A trunk contributes its crown strength at its centre, so
/// the material field stays continuous across the trunk's tile.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WoodlandShelter {
    centres: [[u8; SHELTER_SIDE]; SHELTER_SIDE],
}

impl WoodlandShelter {
    /// The owner tile centres and their one-metre halo may receive shelter
    /// from natural stems this far outside the owner tile centres.
    pub const STEM_HALO: i32 = SHADE_RADIUS as i32 + 1;

    /// Supply natural stems in the chunk and its six-metre halo.
    pub fn from_canopy(coord: ChunkCoord, canopy: &[CanopyStem]) -> Self {
        let origin = coord.origin();
        let halo = Point::new(origin.x.saturating_sub(1), origin.y.saturating_sub(1));
        Self {
            centres: shelter_field(canopy, halo, false),
        }
    }

    /// Bilinearly interpolate local quarter-metre addresses. The integer
    /// tile at the chunk origin is (0, 0), so the ground edges are at
    /// -2 and (4 * CHUNK_SIZE - 2) on each axis. The returned shade is 0–95.
    pub fn at_local_quarters(&self, x: i32, z: i32) -> u8 {
        const SCALE: usize = QUARTERS_PER_METRE as usize;
        let index = |value: i32| {
            let q = (value.clamp(-QUARTERS_PER_METRE, CHUNK_SIZE * QUARTERS_PER_METRE)
                + QUARTERS_PER_METRE) as usize;
            let lower = q / SCALE;
            (lower, (lower + 1).min(SHELTER_SIDE - 1), q % SCALE)
        };
        let (x0, x1, fx) = index(x);
        let (z0, z1, fz) = index(z);
        let interpolate = |row: &[u8; SHELTER_SIDE]| {
            usize::from(row[x0]) * (SCALE - fx) + usize::from(row[x1]) * fx
        };
        let weighted =
            interpolate(&self.centres[z0]) * (SCALE - fz) + interpolate(&self.centres[z1]) * fz;
        ((weighted + SCALE * SCALE / 2) / (SCALE * SCALE)) as u8
    }
}

impl HabitatCover {
    /// Fit cover with the original habitat profile.
    pub fn generate(
        seed: u64,
        coord: ChunkCoord,
        canopy: &[CanopyStem],
        ground_at: impl FnMut(Point) -> Option<HabitatGround>,
    ) -> Self {
        Self::generate_for_version(
            seed,
            coord,
            canopy,
            HABITAT_COVER_REGION_GENERATOR_VERSION,
            ground_at,
        )
    }

    /// Fit cover from committed tiles and long-run climate. Supply the same
    /// ground on both sides of a seam, including its six-metre bank halo.
    /// Include canopy stems within five metres of the chunk to model shelter.
    /// With an empty slice, climate and ground cover class determine the fit.
    pub fn generate_for_version(
        seed: u64,
        coord: ChunkCoord,
        canopy: &[CanopyStem],
        region_version: u32,
        mut ground_at: impl FnMut(Point) -> Option<HabitatGround>,
    ) -> Self {
        let extent = (-WORLD_LIMIT).div_euclid(CHUNK_SIZE)..=WORLD_LIMIT.div_euclid(CHUNK_SIZE);
        if !extent.contains(&coord.x) || !extent.contains(&coord.y) {
            return Self::default();
        }
        let origin = coord.origin();
        let halo = Point::new(
            origin.x - MAX_BANK_STEPS as i32,
            origin.y - MAX_BANK_STEPS as i32,
        );
        let ground: [[Option<HabitatGround>; SIDE]; SIDE] = std::array::from_fn(|row| {
            std::array::from_fn(|column| {
                let at = Point::new(halo.x + column as i32, halo.y + row as i32);
                at.in_bounds().then(|| ground_at(at)).flatten()
            })
        });
        let distances = bank_distances(&ground);
        let shelter = shelter_field::<ROOT_SIDE>(canopy, origin, true);
        let dense_cover = region_version >= DENSE_HABITAT_COVER_REGION_GENERATOR_VERSION;
        let mut patches = Vec::new();
        for row in MAX_BANK_STEPS..SIDE - MAX_BANK_STEPS {
            for column in MAX_BANK_STEPS..SIDE - MAX_BANK_STEPS {
                let Some(site) = ground[row][column].filter(|site| site.accepts_cover()) else {
                    continue;
                };
                let at = Point::new(halo.x + column as i32, halo.y + row as i32);
                let shade = shelter[row - MAX_BANK_STEPS][column - MAX_BANK_STEPS];
                if shade == TRUNK {
                    continue;
                }
                if let Some(patch) = fit(
                    seed,
                    at,
                    site,
                    distances[row][column],
                    i32::from(shade),
                    region_version,
                    || {
                        dense_cover
                            && ground[row - 1..=row + 1].iter().all(|nearby| {
                                nearby[column - 1..=column + 1]
                                    .iter()
                                    .all(|site| site.is_some_and(HabitatGround::has_clear_margin))
                            })
                    },
                ) {
                    patches.push(patch);
                }
            }
        }
        Self { patches }
    }
}

fn bank_distances(ground: &[[Option<HabitatGround>; SIDE]; SIDE]) -> [[u8; SIDE]; SIDE] {
    let mut distances = [[u8::MAX; SIDE]; SIDE];
    let mut frontier = VecDeque::new();
    for (row, sites) in ground.iter().enumerate() {
        for (column, site) in sites.iter().enumerate() {
            if let Some(site) = site.filter(|site| site.water) {
                distances[row][column] = 0;
                frontier.push_back((row, column, site.tile.elevation, 0));
            }
        }
    }
    while let Some((row, column, elevation, distance)) = frontier.pop_front() {
        if usize::from(distance) == MAX_BANK_STEPS {
            continue;
        }
        for (dy, dx) in [(-1, 0), (0, -1), (0, 1), (1, 0)] {
            let y = row.wrapping_add_signed(dy);
            let x = column.wrapping_add_signed(dx);
            let Some(Some(site)) = ground.get(y).and_then(|row| row.get(x)) else {
                continue;
            };
            if distances[y][x] == u8::MAX
                && site.accepts_cover()
                && elevation.abs_diff(site.tile.elevation) <= MAX_BANK_STEP_RISE
            {
                distances[y][x] = distance + 1;
                frontier.push_back((y, x, site.tile.elevation, distance + 1));
            }
        }
    }
    distances
}

fn shelter_field<const N: usize>(
    canopy: &[CanopyStem],
    origin: Point,
    block_trunks: bool,
) -> [[u8; N]; N] {
    let mut field = [[0; N]; N];
    let radius = i64::from(SHADE_RADIUS);
    let tile_bounds = |position: i32, offset: i32| {
        let relative = i64::from(position) - i64::from(offset);
        let first = (relative - radius).max(0);
        let last = (relative + radius).min((N - 1) as i64);
        (first <= last).then_some((relative, first as usize, last as usize))
    };
    for stem in canopy {
        let Some((cx, left, right)) = tile_bounds(stem.at.x, origin.x) else {
            continue;
        };
        let Some((cy, top, bottom)) = tile_bounds(stem.at.y, origin.y) else {
            continue;
        };
        let crown = 128 + u32::from(stem.maturity);
        for (y, row) in field.iter_mut().enumerate().take(bottom + 1).skip(top) {
            let dy_squared = (y as i64 - cy).pow(2) as u32;
            for (x, cell) in row.iter_mut().enumerate().take(right + 1).skip(left) {
                let distance_squared = dy_squared + (x as i64 - cx).pow(2) as u32;
                if distance_squared == 0 && block_trunks {
                    *cell = TRUNK;
                } else if distance_squared <= SHADE_RADIUS * SHADE_RADIUS {
                    let remaining = SHADE_RADIUS * SHADE_RADIUS - distance_squared;
                    *cell = (*cell).max((remaining * crown / 100) as u8);
                }
            }
        }
    }
    field
}

#[cfg(test)]
#[test]
fn stamped_shelter_matches_point_sampling_on_signed_chunk_edges() {
    use crate::ecology::CanopyKind;

    let origin = ChunkCoord::new(-13, -7).origin();
    let stem = |x, y, maturity| CanopyStem {
        at: Point::new(x, y),
        kind: CanopyKind::Oak,
        variant: 0,
        maturity,
    };
    let mut canopy = vec![
        stem(origin.x - 5, origin.y + 10, 255),
        stem(origin.x + CHUNK_SIZE, origin.y, 0),
        stem(origin.x + 1, origin.y + CHUNK_SIZE - 1, 140),
        stem(origin.x, origin.y, 255),
        stem(i32::MIN, i32::MAX, 40),
        stem(i32::MAX, i32::MIN, 40),
    ];
    for n in 0..48 {
        let variety = sample(42, ROOT, n, -7);
        canopy.push(stem(
            origin.x - 7 + (variety % 38) as i32,
            origin.y - 7 + ((variety >> 16) % 38) as i32,
            (variety >> 32) as u8,
        ));
    }
    let field = shelter_field::<ROOT_SIDE>(&canopy, origin, true);
    canopy.reverse();
    assert_eq!(field, shelter_field::<ROOT_SIDE>(&canopy, origin, true));
    for (y, row) in field.iter().enumerate() {
        for (x, &value) in row.iter().enumerate() {
            let at = Point::new(origin.x + x as i32, origin.y + y as i32);
            let expected = canopy
                .iter()
                .filter_map(|stem| {
                    let dx = stem.at.x.abs_diff(at.x);
                    let dy = stem.at.y.abs_diff(at.y);
                    if dx > SHADE_RADIUS || dy > SHADE_RADIUS {
                        return None;
                    }
                    let squared = dx * dx + dy * dy;
                    if squared == 0 {
                        Some(TRUNK)
                    } else if squared <= SHADE_RADIUS * SHADE_RADIUS {
                        Some(
                            ((SHADE_RADIUS * SHADE_RADIUS - squared)
                                * (128 + u32::from(stem.maturity))
                                / 100) as u8,
                        )
                    } else {
                        None
                    }
                })
                .max()
                .unwrap_or(0);
            assert_eq!(value, expected, "{at:?}");
        }
    }
}

#[cfg(test)]
#[test]
fn woodland_shelter_shares_fractional_vertices_across_both_chunk_axes() {
    use crate::ecology::CanopyKind;

    let edge = CHUNK_SIZE * QUARTERS_PER_METRE - 2;
    let halo = WoodlandShelter::STEM_HALO;
    for coord in [
        ChunkCoord::new(-3, -4),
        ChunkCoord::new(-1, -1),
        ChunkCoord::new(2, 3),
    ] {
        let origin = coord.origin();
        let stems: Vec<_> = [(22, 6), (24, 8), (14, 23), (17, 25), (24, 24), (29, 24)]
            .into_iter()
            .map(|(x, y)| CanopyStem {
                at: Point::new(origin.x + x, origin.y + y),
                kind: CanopyKind::Oak,
                variant: 0,
                maturity: 255,
            })
            .collect();
        let chunk = |coord: ChunkCoord| {
            let origin = coord.origin();
            let around = |centre| centre - halo..centre + CHUNK_SIZE + halo;
            let local: Vec<_> = stems
                .iter()
                .copied()
                .filter(|stem| around(origin.x).contains(&stem.at.x))
                .filter(|stem| around(origin.y).contains(&stem.at.y))
                .collect();
            WoodlandShelter::from_canopy(coord, &local)
        };
        let west = chunk(coord);
        let east = chunk(ChunkCoord::new(coord.x + 1, coord.y));
        let south = chunk(ChunkCoord::new(coord.x, coord.y + 1));
        let diagonal = chunk(ChunkCoord::new(coord.x + 1, coord.y + 1));
        for q in -2..=edge {
            assert_eq!(
                west.at_local_quarters(edge, q),
                east.at_local_quarters(-2, q),
                "{coord:?}, west/east local quarter {q}",
            );
            assert_eq!(
                west.at_local_quarters(q, edge),
                south.at_local_quarters(q, -2),
                "{coord:?}, north/south local quarter {q}",
            );
        }
        assert_eq!(
            west.at_local_quarters(edge, edge),
            diagonal.at_local_quarters(-2, -2)
        );
        assert!(west.at_local_quarters(edge, edge) > 60);
        assert_eq!(west.at_local_quarters(-2, -2), 0);
    }
}

#[cfg(test)]
#[test]
fn woodland_edge_fades_over_grass_and_preserves_signed_understory() {
    use crate::{
        ecology::canopy_in_chunk, region::MoistureRegime,
        regional::WOODLAND_FLOOR_REGION_GENERATOR_VERSION,
    };

    let seed = 42;
    let climate = ClimateSample {
        temperature: 515,
        moisture: 620,
        regime: MoistureRegime::Damp,
    };
    let ground = |at: Point| {
        Some(HabitatGround {
            tile: Tile {
                terrain: if at.x < 0 {
                    Terrain::Forest
                } else {
                    Terrain::Grass
                },
                elevation: 150,
                feature: None,
            },
            climate,
            water: false,
            reserved: false,
        })
    };
    let mut edge_shelter = 0;
    for y in -3..=2 {
        let coord = ChunkCoord::new(0, y);
        let canopy: Vec<_> = (y - 1..=y + 1)
            .flat_map(|y| {
                canopy_in_chunk(seed, ChunkCoord::new(-1, y), |p| ground(p).map(|g| g.tile))
            })
            .collect();
        let field = WoodlandShelter::from_canopy(coord, &canopy);
        for z in -2..=CHUNK_SIZE * QUARTERS_PER_METRE - 2 {
            edge_shelter = edge_shelter.max(field.at_local_quarters(0, z));
            assert_eq!(field.at_local_quarters(5 * QUARTERS_PER_METRE, z), 0);
        }
        let cover =
            |version| HabitatCover::generate_for_version(seed, coord, &canopy, version, ground);
        assert_eq!(
            cover(DENSE_HABITAT_COVER_REGION_GENERATOR_VERSION),
            cover(WOODLAND_FLOOR_REGION_GENERATOR_VERSION)
        );
    }
    assert!(edge_shelter > 30);
}

#[cfg(test)]
#[test]
fn infill_closes_habitat_gaps_and_keeps_existing_roots_and_clearances() {
    use crate::{region::MoistureRegime, regional::WOODLAND_FLOOR_REGION_GENERATOR_VERSION};

    let climate = ClimateSample {
        temperature: 490,
        moisture: 650,
        regime: MoistureRegime::Damp,
    };
    let ground = |at: Point| {
        let terrain = match at.x {
            ..=-19 => Terrain::Water,
            -18..=-13 => Terrain::Sand,
            7 => Terrain::Road,
            14.. => Terrain::Forest,
            _ => Terrain::Grass,
        };
        Some(HabitatGround {
            tile: Tile {
                terrain,
                elevation: 130,
                feature: None,
            },
            climate,
            water: terrain == Terrain::Water,
            reserved: at.y == 4 && (9..=13).contains(&at.x),
        })
    };
    let habitat = |x| match x {
        ..=-13 => 0,
        14.. => 2,
        _ => 1,
    };
    let mut before = [0; 3];
    let mut after = [0; 3];
    let mut ferns = [0; 2];
    for seed in [42, 731, 20_261_117] {
        for y in -2..=1 {
            for x in -1..=0 {
                let coord = ChunkCoord::new(x, y);
                let cover =
                    |version| HabitatCover::generate_for_version(seed, coord, &[], version, ground);
                let older = cover(WOODLAND_FLOOR_REGION_GENERATOR_VERSION);
                let current = cover(INLAND_RELIEF_REGION_GENERATOR_VERSION);
                for pair in current.patches.windows(2) {
                    let key = |p: Point| (p.y, p.x);
                    assert!(key(pair[0].at) < key(pair[1].at));
                }
                for patch in &older.patches {
                    assert!(current.patches.contains(patch));
                    before[habitat(patch.at.x)] += 1;
                    ferns[0] += usize::from(patch.kind == CoverKind::Fern);
                }
                for patch in current.patches {
                    after[habitat(patch.at.x)] += 1;
                    ferns[1] += usize::from(patch.kind == CoverKind::Fern);
                    if older.patches.contains(&patch) {
                        continue;
                    }
                    assert_eq!(patch.at.chunk(), coord);
                    assert!(ground(patch.at).unwrap().accepts_cover());
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let neighbor = Point::new(patch.at.x + dx, patch.at.y + dy);
                            assert!(ground(neighbor).unwrap().has_clear_margin());
                        }
                    }
                    assert!(patch.density <= 2);
                    assert_ne!(patch.kind, CoverKind::LeafLitter);
                }
            }
        }
    }
    assert!(after[0] * 100 >= before[0] * 108, "{before:?} -> {after:?}");
    assert!(after[1] * 100 >= before[1] * 104, "{before:?} -> {after:?}");
    assert!(after[2] * 100 >= before[2] * 115, "{before:?} -> {after:?}");
    assert!(ferns[1] * 100 >= ferns[0] * 125, "{ferns:?}");
}

struct Profile {
    capacity: i32,
    kinds: [(CoverKind, i32); 3],
}

fn profile(terrain: Terrain, moisture: i32, patch: i32, bank: u8, shelter: i32) -> Option<Profile> {
    use CoverKind::*;
    let profile = if bank != u8::MAX && terrain != Terrain::Forest {
        let influence = (MAX_BANK_STEPS as i32 + 1) - i32::from(bank);
        let sustained_moisture = (moisture - 630).max(0) / 5;
        Profile {
            capacity: 126 + influence * 9 + patch / 6,
            kinds: [
                (Rush, (influence - 2).max(0) * 35 + sustained_moisture),
                (Sedge, 65 + patch / 4 + moisture / 20),
                (Bunchgrass, 0),
            ],
        }
    } else if terrain == Terrain::Forest {
        Profile {
            capacity: 105 + patch / 5 + moisture / 22 + shelter / 5,
            kinds: [
                (Fern, 26 + moisture / 15 + shelter / 2),
                (LeafLitter, 65 + (1_000 - moisture) / 18 + (255 - patch) / 6),
                (
                    Moss,
                    ((moisture - 360).max(0) / 14 + shelter / 2) * patch / 180,
                ),
            ],
        }
    } else if terrain == Terrain::Grass {
        let dryness = 1_000 - moisture;
        Profile {
            capacity: 80 + patch / 3 + dryness / 35,
            kinds: [
                (Bunchgrass, 105 + moisture / 9 + patch / 4),
                (Straw, (dryness - 300).max(0) / 4 + (255 - patch) / 5),
                (LeafLitter, 0),
            ],
        }
    } else {
        return None;
    };
    Some(profile)
}

fn infill_limit(terrain: Terrain, patch: i32, moisture: i32, bank: u8, shelter: i32) -> i32 {
    let productive = (patch - 85).max(0);
    let limit = if bank != u8::MAX && terrain != Terrain::Forest {
        // Dense fringes retreat to broken stands at the back of the bank.
        let shore = MAX_BANK_STEPS as i32 - i32::from(bank);
        218 + productive / 4 + shore * 3 + (moisture - 490).max(0) / 24
    } else if terrain == Terrain::Forest {
        179 + productive / 2 + (moisture - 330).max(0) / 9 + shelter / 3
    } else {
        188 + productive / 2 + moisture / 15
    };
    limit.min(246)
}

fn fit(
    seed: u64,
    at: Point,
    site: HabitatGround,
    bank: u8,
    shelter: i32,
    region_version: u32,
    room_to_spread: impl FnOnce() -> bool,
) -> Option<CoverPatch> {
    let patch = (noise(seed, GROUPS, at, 13) * 3 + noise(seed, POCKETS, at, 5)) / 4;
    let moisture = (i32::from(site.climate.moisture)
        + (550 - i32::from(site.climate.temperature)) / 5)
        .clamp(0, 1_000);
    let profile = profile(site.tile.terrain, moisture, patch, bank, shelter)?;
    let capacity = profile.capacity.min(220);
    let continuous_grass = region_version >= LANDSCAPE_TURF_REGION_GENERATOR_VERSION;
    let open_grass =
        continuous_grass && site.tile.terrain == Terrain::Grass && bank == u8::MAX && shelter == 0;
    let root_budget = if open_grass {
        (capacity + 25 + patch / 5 + moisture / 60).min(220)
    } else {
        capacity
    };
    let root = sample(seed, ROOT, at.x, at.y);
    let draw = i32::from(root as u8);
    let additional_root = draw >= root_budget;
    let mut infill = false;
    if additional_root {
        if !room_to_spread() {
            return None;
        }
        // Expand productive pockets from the existing patch field, with sparse
        // openings between them. Shared shade favours woodland understory,
        // while the signed bank distance confines extra sedges and rushes.
        let pocket = (patch - 75).max(0) / 2;
        let bonus = if bank != u8::MAX && site.tile.terrain != Terrain::Forest {
            let bank_bonus = (MAX_BANK_STEPS as i32 - i32::from(bank)) * 4;
            (pocket + bank_bonus + (moisture - 390).max(0) / 32).min(62)
        } else if site.tile.terrain == Terrain::Forest {
            (pocket + (moisture - 360).max(0) / 24 + shelter / 4).min(70)
        } else {
            (pocket + (moisture - 325).max(0) / 32).min(52)
        };
        if draw >= (root_budget + bonus).min(236) {
            if region_version < INLAND_RELIEF_REGION_GENERATOR_VERSION
                || draw >= infill_limit(site.tile.terrain, patch, moisture, bank, shelter)
            {
                return None;
            }
            infill = true;
        }
    }
    let mix = sample(seed, MIX, at.x, at.y);
    let kinds = if infill && site.tile.terrain == Terrain::Forest {
        [
            (CoverKind::Fern, 55 + moisture / 12),
            (CoverKind::Moss, (moisture - 460).max(0) / 12 + shelter / 2),
            (CoverKind::LeafLitter, 0),
        ]
    } else if open_grass {
        let variation = (noise(seed, GRASS_TONE, at, 17) * 3 + patch) / 4 - 128;
        let green = (50 + (moisture - 340) / 8 + variation * 2).clamp(2, 98);
        [
            (CoverKind::Bunchgrass, green),
            (CoverKind::Straw, 100 - green),
            (CoverKind::LeafLitter, 0),
        ]
    } else {
        profile.kinds
    };
    let total: i32 = kinds.iter().map(|&(_, weight)| weight).sum();
    let mut pick = (mix % total as u64) as i32;
    let kind = kinds.into_iter().find_map(|(kind, weight)| {
        pick -= weight;
        (pick < 0).then_some(kind)
    })?;
    let shift = sample(seed, SHIFT, at.x, at.y);
    // At most one root per tile, at least .64 m away from adjacent-tile roots.
    // The contact envelope leaves .32 m to the nearest tile edge.
    let offset_mm = [
        (shift % 361) as i16 - 180,
        ((shift >> 32) % 361) as i16 - 180,
    ];
    let fullness = capacity + ((root >> 8) % 97) as i32 - 48;
    let density = 1 + u8::from(fullness >= 146) + u8::from(!additional_root && fullness >= 198);
    Some(CoverPatch {
        at,
        offset_mm,
        kind,
        variant: (mix >> 32) as u8,
        density,
    })
}
