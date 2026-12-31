//! Seeded ground cover and small wildlife derived from the finished terrain.
//! Tracks are bounded, cardinal loops. Only an animal's current tile owns
//! its projection, including while it steps across a signed chunk boundary.
mod habitat_cover;
mod woodland;

pub use habitat_cover::{CoverKind, CoverPatch, HabitatCover, HabitatGround, WoodlandShelter};

use std::ops::RangeInclusive;

use crate::{
    CHUNK_SIZE, ChunkCoord, Point, Terrain, Tile, WORLD_LIMIT,
    config::{FloraSpecies, WorldgenSpecs},
    landscape::noise,
    region::climate_sample_fast,
    regional::RegionalWorld,
    sample,
};

const FLORA: u64 = 0xb970_b7df_a04e_f27c;
const BLOOM: u64 = 0xbad8_500c_bf37_0066;
const FAUNA: u64 = 0x487e_0bc6_a993_7efd;
const WALK: u64 = 0x7ec1_4592_b277_e083;
const CANOPY: u64 = 0x8382_971c_5d05_e670;
const STAND: u64 = 0x3d3e_a816_22ba_0548;
const TREE_SPACING: i32 = 5;
const LAST_WOODLAND_DRAW: u8 = 221;
/// Expected roots per square metre before terrain, verge and land-use exclusions.
/// The placement rule retains each eligible draw, including after a spacing conflict.
pub const WOODLAND_STEMS_PER_M2: f64 =
    (LAST_WOODLAND_DRAW as f64 + 1.) / 256. / (TREE_SPACING * TREE_SPACING) as f64;
const RANGE: i32 = 15;
const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum PlantKind {
    MeadowGrass,
    Wildflower,
    Fern,
    Reed,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum CanopyKind {
    Oak,
    Birch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CanopyStem {
    pub at: Point,
    pub kind: CanopyKind,
    pub variant: u8,
    pub maturity: u8,
}

/// P3.4/P3.6 climate-driven expanded flora & micro-feature item (Maple, Hickory, Pine,
/// Cottonwood, Oak, Birch, Shrub, Deadwood, Boulder).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FloraItem {
    pub at: Point,
    pub species: FloraSpecies,
    pub variant: u8,
    pub maturity: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlantPatch {
    pub at: Point,
    pub kind: PlantKind,
    pub variant: u8,
    /// One to three stems or clusters, according to local cover.
    pub density: u8,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Species {
    Hare,
    Grouse,
    Mallard,
}

impl Species {
    pub fn inhabits(self, tile: Tile) -> bool {
        tile.feature.is_none()
            && match self {
                Self::Hare | Self::Grouse => {
                    matches!(tile.terrain, Terrain::Grass | Terrain::Forest)
                }
                Self::Mallard => tile.terrain == Terrain::Water,
            }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AnimalPose {
    pub id: u64,
    pub species: Species,
    pub at: Point,
    pub next: Point,
    /// Clockwise from world north, consistent with the inhabitant projection.
    pub facing: u8,
    pub phase: u8,
    pub step_ticks: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Track {
    id: u64,
    species: Species,
    route: Vec<Point>,
}

impl Track {
    fn pose(&self, tick: u64) -> AnimalPose {
        let step_ticks: u8 = match self.species {
            Species::Hare => 1,
            Species::Grouse => 2,
            Species::Mallard => 3,
        };
        let steps = self.route.len();
        let period = steps as u64 * u64::from(step_ticks);
        let time = (tick % period + self.id % period) % period;
        let index = (time / u64::from(step_ticks)) as usize;
        let at = self.route[index];
        let next = self.route[(index + 1) % steps];
        // When paused at the end of a walk, keep facing the direction of arrival.
        let delta = if at == next {
            let previous = (1..steps)
                .map(|back| self.route[(index + steps - back) % steps])
                .find(|&p| p != at)
                .unwrap_or(at);
            (at.x - previous.x, at.y - previous.y)
        } else {
            (next.x - at.x, next.y - at.y)
        };
        let facing = DIRECTIONS.iter().position(|&d| d == delta).unwrap_or(0) as u8;
        AnimalPose {
            id: self.id,
            species: self.species,
            at,
            next,
            facing,
            phase: (time % u64::from(step_ticks)) as u8,
            step_ticks,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EcologyChunk {
    coord: ChunkCoord,
    pub vegetation: Vec<PlantPatch>,
    pub canopy: Vec<CanopyStem>,
    /// P3.4/P3.6 climate- and biome-driven expanded flora (`Maple`, `Hickory`, `Pine`,
    /// `Cottonwood`, `Oak`, `Birch`, `Shrub`, `Deadwood`, `Boulder`).
    pub flora_v2: Vec<FloraItem>,
    tracks: Vec<Track>,
}

impl EcologyChunk {
    /// Read the fully composed ground tile. Return None outside the playable
    /// extent. Planning uses local samples and has no generation-order state.
    pub fn generate(seed: u64, coord: ChunkCoord, tile: impl FnMut(Point) -> Option<Tile>) -> Self {
        Self::generate_with_fringe(seed, coord, tile, |_| false)
    }

    pub fn generate_with_fringe(
        seed: u64,
        coord: ChunkCoord,
        tile: impl FnMut(Point) -> Option<Tile>,
        accepts_fringe: impl Fn(Point) -> bool,
    ) -> Self {
        Self::generate_for_version(
            seed,
            crate::regional::REGION_GENERATOR_VERSION,
            coord,
            tile,
            accepts_fringe,
        )
    }

    /// Use the same canopy layout for visible chunks and neighbouring shelter.
    pub fn generate_for_version(
        seed: u64,
        version: u32,
        coord: ChunkCoord,
        tile: impl FnMut(Point) -> Option<Tile>,
        accepts_fringe: impl Fn(Point) -> bool,
    ) -> Self {
        let specs = WorldgenSpecs::embedded().ok();
        Self::generate_with_climate_and_specs(
            seed,
            version,
            coord,
            tile,
            accepts_fringe,
            specs,
            |at| climate_sample_fast(seed, at),
        )
    }

    pub(crate) fn generate_with_climate_and_specs(
        seed: u64,
        version: u32,
        coord: ChunkCoord,
        mut tile: impl FnMut(Point) -> Option<Tile>,
        accepts_fringe: impl Fn(Point) -> bool,
        specs: Option<&WorldgenSpecs>,
        climate_at: impl Fn(Point) -> (u16, u16),
    ) -> Self {
        let mut chunk = Self {
            coord,
            vegetation: Vec::new(),
            canopy: Vec::new(),
            flora_v2: Vec::new(),
            tracks: Vec::new(),
        };
        let extent = (-WORLD_LIMIT).div_euclid(CHUNK_SIZE)..=WORLD_LIMIT.div_euclid(CHUNK_SIZE);
        if !extent.contains(&coord.x) || !extent.contains(&coord.y) {
            return chunk;
        }
        let origin = coord.origin();
        let mut chunk_tiles = [None; (CHUNK_SIZE * CHUNK_SIZE) as usize];
        let mut habitat = |p: Point| {
            if !p.in_bounds() {
                return None;
            }
            if p.chunk() == coord {
                let idx = ((p.y - origin.y) * CHUNK_SIZE + (p.x - origin.x)) as usize;
                if let Some(cached) = chunk_tiles[idx] {
                    return cached;
                }
                let val = tile(p);
                chunk_tiles[idx] = Some(val);
                val
            } else {
                tile(p)
            }
        };
        for y in origin.y..origin.y + CHUNK_SIZE {
            for x in origin.x..origin.x + CHUNK_SIZE {
                if let Some(patch) = vegetation(seed, Point::new(x, y), &mut habitat) {
                    chunk.vegetation.push(patch);
                }
            }
        }
        let last = Point::new(origin.x + CHUNK_SIZE - 1, origin.y + CHUNK_SIZE - 1);
        chunk.canopy = canopy_for_version_in_rect(
            seed,
            version,
            coord,
            origin,
            last,
            &mut habitat,
            accepts_fringe,
        );
        // Each home range owns at most one animal and all of its route. Ranges
        // overlap the chunk grid, so a neighboring chunk rebuilds the same loop.
        for y in origin.y.div_euclid(RANGE)..=last.y.div_euclid(RANGE) {
            for x in origin.x.div_euclid(RANGE)..=last.x.div_euclid(RANGE) {
                if let Some(track) = track(seed, Point::new(x, y), &mut habitat)
                    && track.route.iter().any(|p| p.chunk() == coord)
                {
                    chunk.tracks.push(track);
                }
            }
        }
        if let Some(specs) = specs {
            chunk.flora_v2 = flora_items_with_tile(seed, coord, specs, climate_at, |at| {
                let idx = ((at.y - origin.y) * CHUNK_SIZE + (at.x - origin.x)) as usize;
                match chunk_tiles[idx] {
                    Some(v) => v,
                    None => at.in_bounds().then(|| tile(at)).flatten(),
                }
            });
        }
        chunk
    }

    pub fn animals(&self, tick: u64) -> impl Iterator<Item = AnimalPose> + '_ {
        self.tracks
            .iter()
            .map(move |t| t.pose(tick))
            .filter(|p| p.at.chunk() == self.coord)
    }
}

/// Generate P3.4/P3.6 climate- and biome-driven expanded flora (Maple, Hickory, Pine, Cottonwood,
/// Oak, Birch, Shrub, Deadwood, Boulder) for a chunk.
pub fn flora_in_chunk_v2(world: &RegionalWorld, coord: ChunkCoord) -> Vec<FloraItem> {
    let origin = coord.origin();
    let seed = world.seed();
    let specs = world.specs();
    let chunk = world.chunk(coord);
    flora_items_with_tile(
        seed,
        coord,
        specs,
        |at| {
            world
                .climate_at(at, 180)
                .map_or((500, 550), |c| (c.base.temperature, c.base.moisture))
        },
        |at| {
            let dx = at.x - origin.x;
            let dy = at.y - origin.y;
            chunk.tiles.get((dy * CHUNK_SIZE + dx) as usize).copied()
        },
    )
}

fn flora_items_with_tile(
    seed: u64,
    coord: ChunkCoord,
    specs: &WorldgenSpecs,
    climate_at: impl Fn(Point) -> (u16, u16),
    mut tile_at: impl FnMut(Point) -> Option<Tile>,
) -> Vec<FloraItem> {
    let origin = coord.origin();
    let mut items = Vec::new();

    for y in 0..CHUNK_SIZE {
        for x in 0..CHUNK_SIZE {
            let at = Point::new(origin.x + x, origin.y + y);
            let Some(tile) = tile_at(at) else {
                continue;
            };
            if tile.feature.is_some() {
                continue;
            }
            let draw = sample(seed, FLORA ^ 0x2291, at.x, at.y);
            match tile.terrain {
                Terrain::Rock if draw.is_multiple_of(17) => {
                    items.push(FloraItem {
                        at,
                        species: FloraSpecies::Boulder,
                        variant: (draw >> 8) as u8,
                        maturity: (draw >> 16) as u8,
                    });
                }
                Terrain::Forest => {
                    // Use tree spacing grid + understory shrubs/deadwood.
                    if at.x.rem_euclid(TREE_SPACING) == 2 && at.y.rem_euclid(TREE_SPACING) == 2 {
                        let (temp, moist) = climate_at(at);
                        let biome = specs.select_biome(temp, moist);
                        let species = pick_weighted_species(&biome.tree_weights, draw);
                        items.push(FloraItem {
                            at,
                            species,
                            variant: (draw >> 8) as u8,
                            maturity: (draw >> 16) as u8,
                        });
                    } else if (draw & 0x3f) == 0 {
                        let species = if (draw >> 6) & 3 == 0 {
                            FloraSpecies::Deadwood
                        } else {
                            FloraSpecies::Shrub
                        };
                        items.push(FloraItem {
                            at,
                            species,
                            variant: (draw >> 8) as u8,
                            maturity: (draw >> 16) as u8,
                        });
                    }
                }
                Terrain::Grass if (draw & 0x7f) == 0 => {
                    let species = if (draw >> 8) & 7 == 0 {
                        FloraSpecies::Boulder
                    } else {
                        FloraSpecies::Shrub
                    };
                    items.push(FloraItem {
                        at,
                        species,
                        variant: (draw >> 16) as u8,
                        maturity: (draw >> 24) as u8,
                    });
                }
                _ => {}
            }
        }
    }
    items
}

fn pick_weighted_species(weights: &[(FloraSpecies, u16)], draw: u64) -> FloraSpecies {
    let total: u64 = weights.iter().map(|&(_, w)| u64::from(w)).sum();
    if total == 0 {
        return FloraSpecies::Oak;
    }
    let mut target = (draw >> 24) % total;
    for &(species, w) in weights {
        let wu = u64::from(w);
        if target < wu {
            return species;
        }
        target -= wu;
    }
    FloraSpecies::Oak
}

/// Stand locations shared by detailed habitat and distant or kit-supplied trees.
pub fn canopy_in_chunk(
    seed: u64,
    coord: ChunkCoord,
    tile: impl FnMut(Point) -> Option<Tile>,
) -> Vec<CanopyStem> {
    canopy_in_chunk_rect(
        seed,
        coord,
        Point::new(-WORLD_LIMIT, -WORLD_LIMIT),
        Point::new(WORLD_LIMIT, WORLD_LIMIT),
        tile,
    )
}

/// Select crown roots within the inclusive rectangle of this owning chunk.
/// Clearance at each retained root still samples the surrounding ground.
pub fn canopy_in_chunk_rect(
    seed: u64,
    coord: ChunkCoord,
    min: Point,
    max: Point,
    tile: impl FnMut(Point) -> Option<Tile>,
) -> Vec<CanopyStem> {
    canopy_with_fringe_in_chunk_rect(seed, coord, min, max, tile, |_| false)
}

/// Keep the same layout as unversioned ecology generation.
pub fn canopy_with_fringe_in_chunk_rect(
    seed: u64,
    coord: ChunkCoord,
    min: Point,
    max: Point,
    tile: impl FnMut(Point) -> Option<Tile>,
    accepts_fringe: impl Fn(Point) -> bool,
) -> Vec<CanopyStem> {
    canopy_for_version_in_rect(
        seed,
        crate::regional::REGION_GENERATOR_VERSION,
        coord,
        min,
        max,
        tile,
        accepts_fringe,
    )
}

/// Include only roots in the requested rectangle, while resolving spacing
/// and checking all verges across its boundaries.
pub fn canopy_for_version_in_rect(
    seed: u64,
    version: u32,
    coord: ChunkCoord,
    min: Point,
    max: Point,
    mut tile: impl FnMut(Point) -> Option<Tile>,
    accepts_fringe: impl Fn(Point) -> bool,
) -> Vec<CanopyStem> {
    let extent = (-WORLD_LIMIT).div_euclid(CHUNK_SIZE)..=WORLD_LIMIT.div_euclid(CHUNK_SIZE);
    if !extent.contains(&coord.x) || !extent.contains(&coord.y) {
        return Vec::new();
    }
    let origin = coord.origin();
    let columns = min.x.max(origin.x)..=max.x.min(origin.x + CHUNK_SIZE - 1);
    let rows = min.y.max(origin.y)..=max.y.min(origin.y + CHUNK_SIZE - 1);
    if columns.is_empty() || rows.is_empty() {
        return Vec::new();
    }
    let mut sample_tile = |p: Point| p.in_bounds().then(|| tile(p)).flatten();
    let mut stems = Vec::new();
    for y in rows.start().div_euclid(TREE_SPACING)..=rows.end().div_euclid(TREE_SPACING) {
        for x in columns.start().div_euclid(TREE_SPACING)..=columns.end().div_euclid(TREE_SPACING) {
            if let Some(stem) = canopy_stem(
                seed,
                version,
                Point::new(x, y),
                &columns,
                &rows,
                &mut sample_tile,
                &accepts_fringe,
            ) {
                stems.push(stem);
            }
        }
    }
    stems
}

fn canopy_stem(
    seed: u64,
    version: u32,
    cell: Point,
    columns: &RangeInclusive<i32>,
    rows: &RangeInclusive<i32>,
    tile: &mut impl FnMut(Point) -> Option<Tile>,
    accepts_fringe: &impl Fn(Point) -> bool,
) -> Option<CanopyStem> {
    let (at, draw) = woodland::root(seed, version, cell)?;
    if !columns.contains(&at.x) || !rows.contains(&at.y) {
        return None;
    }
    let root = tile(at)?;
    let fringe = root.terrain == Terrain::Grass;
    if root.feature.is_some()
        || match root.terrain {
            Terrain::Forest => false,
            Terrain::Grass => {
                (draw >> 56) as u8 > 164
                    || !accepts_fringe(at)
                    || !DIRECTIONS.iter().any(|&(dx, dy)| {
                        [3, 6].into_iter().any(|distance| {
                            tile(Point::new(at.x + dx * distance, at.y + dy * distance))
                                .is_some_and(|tile| {
                                    tile.terrain == Terrain::Forest && tile.feature.is_none()
                                })
                        })
                    })
            }
            _ => true,
        }
    {
        return None;
    }
    // Keep trunks out of access verges, field edges and building envelopes.
    // The canopy may naturally overhang the grassy woodland edge.
    if DIRECTIONS.iter().any(|&(dx, dy)| {
        (1..=2).any(|r| {
            !tile(Point::new(at.x + r * dx, at.y + r * dy)).is_some_and(|t| {
                t.feature.is_none() && matches!(t.terrain, Terrain::Forest | Terrain::Grass)
            })
        })
    }) {
        return None;
    }
    let stand = noise(seed, STAND, at, 34);
    let kind = if stand + ((draw >> 48) % 61) as i32 > 162 {
        CanopyKind::Birch
    } else {
        CanopyKind::Oak
    };
    Some(CanopyStem {
        at,
        kind,
        variant: (draw >> 32) as u8,
        maturity: if fringe {
            (draw >> 24) as u8 / 2
        } else {
            (draw >> 24) as u8
        },
    })
}

#[test]
fn young_woodland_extends_into_clear_grass_without_replacing_forest_stems() {
    let coord = ChunkCoord::new(-1, -1);
    let min = coord.origin();
    let max = Point::new(-1, -1);
    let ground = |p: Point| {
        Some(Tile {
            terrain: if p.y == -13 {
                Terrain::Road
            } else if p.x <= -16 {
                Terrain::Forest
            } else {
                Terrain::Grass
            },
            feature: None,
            elevation: 220,
        })
    };
    let mut young = 0;
    for seed in [42, 731, 20261117] {
        let original = canopy_in_chunk_rect(seed, coord, min, max, ground);
        let fringe = canopy_with_fringe_in_chunk_rect(seed, coord, min, max, ground, |_| true);
        assert_eq!(
            fringe
                .iter()
                .filter(|stem| stem.at.x <= -16)
                .copied()
                .collect::<Vec<_>>(),
            original
        );
        for stem in fringe.iter().filter(|stem| stem.at.x > -16) {
            assert!(stem.at.x <= -10 && stem.at.y.abs_diff(-13) > 2);
            assert!(stem.maturity <= 127);
            young += 1;
        }
        for (i, a) in fringe.iter().enumerate() {
            assert!(
                fringe[i + 1..]
                    .iter()
                    .all(|b| { a.at.x.abs_diff(b.at.x).max(a.at.y.abs_diff(b.at.y)) >= 3 })
            );
        }
    }
    assert!(young > 0);
}

#[test]
fn bounded_canopy_preserves_shelter_and_reduces_terrain_probes() {
    let halo = WoodlandShelter::STEM_HALO;
    for (seed, version, coord) in [
        (42, 215, ChunkCoord::new(-1, -1)),
        (731, 300, ChunkCoord::new(4, -13)),
        (20261117, 400, ChunkCoord::new(3957, 5541)),
        (42, 400, Point::new(-WORLD_LIMIT, WORLD_LIMIT).chunk()),
    ] {
        let origin = coord.origin();
        let x = origin.x - halo..origin.x + CHUNK_SIZE + halo;
        let y = origin.y - halo..origin.y + CHUNK_SIZE + halo;
        let min = Point::new(x.start, y.start);
        let max = Point::new(x.end - 1, y.end - 1);
        let ground = |at: Point| {
            let terrain = match (at.x - at.y).rem_euclid(19) {
                0 => Terrain::Grass,
                1 => Terrain::Road,
                _ => Terrain::Forest,
            };
            Some(Tile {
                terrain,
                elevation: 160,
                feature: None,
            })
        };
        let mut before_probes = 0;
        let mut after_probes = 0;
        let mut before = Vec::new();
        let mut after = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                let owner = ChunkCoord::new(coord.x + dx, coord.y + dy);
                let original = canopy_for_version_in_rect(
                    seed,
                    version,
                    owner,
                    Point::new(-WORLD_LIMIT, -WORLD_LIMIT),
                    Point::new(WORLD_LIMIT, WORLD_LIMIT),
                    |at| {
                        before_probes += 1;
                        ground(at)
                    },
                    |_| false,
                );
                before.extend(
                    original
                        .into_iter()
                        .filter(|stem| x.contains(&stem.at.x) && y.contains(&stem.at.y)),
                );
                after.extend(canopy_for_version_in_rect(
                    seed,
                    version,
                    owner,
                    min,
                    max,
                    |at| {
                        after_probes += 1;
                        ground(at)
                    },
                    |_| false,
                ));
            }
        }
        assert!(!after.is_empty());
        assert_eq!(before, after);
        assert_eq!(
            WoodlandShelter::from_canopy(coord, &before),
            WoodlandShelter::from_canopy(coord, &after)
        );
        assert!(after_probes * 2 < before_probes, "{coord:?}");
        eprintln!("{seed} {coord:?}: {before_probes} to {after_probes} terrain probes");
    }
}

#[test]
fn bounded_canopy_still_checks_clearance_outside_the_rectangle() {
    let coord = ChunkCoord::new(-1, 0);
    let forest = Tile {
        terrain: Terrain::Forest,
        elevation: 160,
        feature: None,
    };
    let stem = canopy_in_chunk(42, coord, |_| Some(forest))[0];
    assert_eq!(
        canopy_in_chunk_rect(42, coord, stem.at, stem.at, |_| Some(forest)),
        [stem]
    );
    let obstacle = Point::new(stem.at.x + 2, stem.at.y);
    let blocked = canopy_in_chunk_rect(42, coord, stem.at, stem.at, |at| {
        Some(Tile {
            terrain: if at == obstacle {
                Terrain::Road
            } else {
                Terrain::Forest
            },
            ..forest
        })
    });
    assert!(blocked.is_empty());
}

fn vegetation(
    seed: u64,
    at: Point,
    tile: &mut impl FnMut(Point) -> Option<Tile>,
) -> Option<PlantPatch> {
    let draw = sample(seed, FLORA, at.x, at.y);
    // Reject most cells before touching the terrain, especially in cities.
    if draw as u8 >= 82 {
        return None;
    }
    let ground = tile(at)?;
    if ground.feature.is_some()
        || !matches!(
            ground.terrain,
            Terrain::Grass | Terrain::Sand | Terrain::Forest
        )
    {
        return None;
    }
    let cover = noise(seed, BLOOM, at, 11);
    let mut shore = || {
        DIRECTIONS.iter().any(|&(dx, dy)| {
            tile(Point::new(at.x + dx, at.y + dy))
                .is_some_and(|t| t.terrain == Terrain::Water && t.feature.is_none())
        })
    };
    let kind = match ground.terrain {
        Terrain::Grass | Terrain::Sand if ((draw >> 8) as u8) < 190 && shore() => PlantKind::Reed,
        Terrain::Forest => PlantKind::Fern,
        Terrain::Grass if cover >= 148 && ((draw >> 16) as u8) < 184 => PlantKind::Wildflower,
        Terrain::Grass => PlantKind::MeadowGrass,
        _ => return None,
    };
    Some(PlantPatch {
        at,
        kind,
        variant: (draw >> 32) as u8,
        density: 1 + u8::from(cover > 92) + u8::from(cover > 167),
    })
}

fn track(seed: u64, cell: Point, tile: &mut impl FnMut(Point) -> Option<Tile>) -> Option<Track> {
    // Pack both signed words before the bijective mix. Separately scaled
    // coordinates combined by XOR can alias opposite sides of the origin.
    let address = (u64::from(cell.x as u32) << 32) | u64::from(cell.y as u32);
    let id = sample(seed ^ address, FAUNA, 0, 0);
    if id as u8 >= 140 {
        return None;
    }
    let corner = Point::new(cell.x * RANGE, cell.y * RANGE);
    // A range straddling hardscape can still find a pocket of habitat.
    let (home, species) = (0..3).find_map(|attempt| {
        let draw = sample(id, WALK, attempt, 0);
        let p = Point::new(
            corner.x + (draw % RANGE as u64) as i32,
            corner.y + ((draw >> 24) % RANGE as u64) as i32,
        );
        let t = tile(p)?;
        let species = match t.terrain {
            Terrain::Grass if (id >> 24) & 3 == 0 => Species::Grouse,
            Terrain::Forest if (id >> 24) & 3 != 0 => Species::Grouse,
            Terrain::Grass | Terrain::Forest => Species::Hare,
            Terrain::Water => Species::Mallard,
            _ => return None,
        };
        species.inhabits(t).then_some((p, species))
    })?;
    let mut route = vec![home];
    let mut last = home;
    for step in 0..5 {
        let draw = sample(id, WALK, step, 1);
        let first = draw as usize % 4;
        let stride = if draw & 4 == 0 { 1 } else { 3 };
        let next = (0..4).find_map(|i| {
            let (dx, dy) = DIRECTIONS[(first + i * stride) % 4];
            let p = Point::new(last.x + dx, last.y + dy);
            (p.x.div_euclid(RANGE) == cell.x
                && p.y.div_euclid(RANGE) == cell.y
                && !route.contains(&p)
                && tile(p).is_some_and(|t| species.inhabits(t)))
            .then_some(p)
        });
        let Some(p) = next else { break };
        route.push(p);
        last = p;
    }
    if route.len() < 2 {
        return None;
    }
    // Pause to graze or preen, then retrace known accessible neighbors.
    let outward = route.len();
    route.push(route[outward - 1]);
    for i in (0..outward - 1).rev() {
        route.push(route[i]);
    }
    route.push(home);
    Some(Track { id, species, route })
}
