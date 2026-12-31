//! One region-wide lattice for the small groves in pasture. The detailed pass
//! checks final obstacles and joins these to the ecology's existing stems.
//! The first terrain ring samples the same candidate without loading a chunk.
use super::{sward::anchor, visual_sample};
use bevy::prelude::Vec2;
use worldgen::region::geology::{GeologySample, WhittakerBiome as Biome, sample_geology};
use worldgen::{
    Point,
    ecology::{CanopyKind, CanopyStem},
};

pub(super) const PITCH: i32 = 6;
const _: () = assert!(worldgen::CHUNK_SIZE % PITCH == 0);

/// Broad irregular stands with gaps for meadow, then a more open fringe.
/// The whole region shares the same seed translation as the grass.
pub(super) fn cover(seed: u64, at: Point) -> f32 {
    let p = anchor(seed ^ 0x634a_5274_8cd8_44c3, at);
    let canopy = super::sward::noise(Vec2::new(p.x - p.y, 2. * p.x + p.y) / 128.);
    let edge = super::sward::noise(Vec2::new(2. * p.x + p.y, p.y - p.x) / 32.);
    let t = ((0.72 * canopy + 0.28 * edge - 0.46) / 0.28).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(super) const MIN_SPACING_SQ: i32 = (PITCH - 1) * (PITCH - 1);

fn proposal(seed: u64, center: Point) -> (Point, u64) {
    let h = visual_sample(seed ^ 0x7374_616e_6421, center);
    let axis = |bits: u8| i32::from(bits) * PITCH / 256 - PITCH / 2;
    let at = Point::new(center.x + axis(h as u8), center.y + axis((h >> 16) as u8));
    (at, h)
}

/// Resolve spacing without consulting a loaded chunk or the order in which
/// its neighbours arrived. Each root stays within the cell that owns it.
pub(super) fn candidate(seed: u64, cell: Point) -> Option<CanopyStem> {
    let (at, h) = proposal(seed, cell);
    let grows = |p, hash: u64| f32::from((hash >> 8) as u8) + 0.5 < cover(seed, p) * 256.;
    if !grows(at, h) {
        return None;
    }
    let clear = |root: Point, primary: bool| {
        for dy in [-PITCH, 0, PITCH] {
            for dx in [-PITCH, 0, PITCH] {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let (p, rank) = proposal(seed, Point::new(cell.x + dx, cell.y + dy));
                let x = p.x - root.x;
                let y = p.y - root.y;
                if x * x + y * y < MIN_SPACING_SQ
                    && (!primary || (rank, p.x, p.y) < (h, at.x, at.y))
                    && grows(p, rank)
                {
                    return false;
                }
            }
        }
        true
    };
    // Winners use the entire cell. A runner-up must avoid every original
    // proposal. Two runners-up in the central 2×2 of neighbouring cells
    // are at least PITCH - 1 apart without any further negotiation.
    let at = if clear(at, true) {
        at
    } else {
        (0..4)
            .map(|i| {
                let phase = i ^ ((h >> 26) as i32 & 3);
                Point::new(cell.x - (phase & 1), cell.y - (phase >> 1))
            })
            .find(|p| clear(*p, false))?
    };
    Some(CanopyStem {
        at,
        kind: if (h >> 24).is_multiple_of(4) {
            CanopyKind::Birch
        } else {
            CanopyKind::Oak
        },
        variant: (h >> 32) as u8,
        maturity: 80 + ((h >> 48) % 172) as u8,
    })
}

pub(super) fn pasture(region: &worldgen::regional::RegionalWorld, point: Point) -> bool {
    region.atlas().sample(point).is_some_and(|s| {
        !s.water
            && s.road.is_none()
            && s.terrain == worldgen::Terrain::Grass
            && s.land_use == worldgen::region::LandUse::Pasture
    })
}

/// The same sub-tile offset applies to the placed trunk, its cutaway
/// and the nearest distant crown. Keep the full root on its signed tile.
pub(super) const ROOT_MARGIN: f32 = 0.29;
pub(super) fn root_offset(stem: &CanopyStem) -> Vec2 {
    let h = visual_sample(0x0072_6f6f_7421 ^ u64::from(stem.variant), stem.at);
    let axis = |v: u16| (2. * f32::from(v) / f32::from(u16::MAX) - 1.) * ROOT_MARGIN;
    Vec2::new(axis(h as u16), axis((h >> 16) as u16))
}

pub(super) fn stem_scale(maturity: u8) -> f32 {
    0.84 + 0.56 * f32::from(maturity) / 255.
}

/// Habitat selection happens while preparing the chunk. A rejected stem
/// must not stamp a bare patch or an invisible trunk in the undergrowth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Species {
    Oak,
    Birch,
    Maple,
    Pine,
    Spruce,
    Fir,
    Dryland,
    Willow,
}

impl Species {
    pub(super) fn select(seed: u64, geology: bool, stem: &CanopyStem) -> Option<Self> {
        let habitat = geology.then(|| sample_geology(seed, stem.at));
        Self::at_site(stem, habitat.as_ref())
    }

    /// Distant cells reuse their stand's geological survey. The choice of
    /// species and the treeline apply equally to individuals and stands.
    fn at_site(stem: &CanopyStem, habitat: Option<&GeologySample>) -> Option<Self> {
        let deciduous = if stem.kind == CanopyKind::Oak {
            Self::Oak
        } else {
            Self::Birch
        };
        let Some(g) = habitat else {
            return Some(deciduous);
        };
        if g.elevation_m > 1540. {
            return None;
        }
        let v = stem.variant;
        Some(match g.biome {
            Biome::AlpineGlacier => return None,
            Biome::SubalpineConifer => {
                if v.is_multiple_of(3) {
                    Self::Fir
                } else {
                    Self::Spruce
                }
            }
            Biome::MontanePine => {
                if v.is_multiple_of(3) {
                    Self::Spruce
                } else {
                    Self::Pine
                }
            }
            Biome::TemperateBroadleaf if v.is_multiple_of(5) => Self::Maple,
            Biome::RiparianBottomland if v.is_multiple_of(2) => Self::Willow,
            Biome::SandDesert | Biome::RedrockBadlands | Biome::AridSteppe => {
                if !v.is_multiple_of(4) {
                    return None;
                }
                Self::Dryland
            }
            _ => deciduous,
        })
    }

    pub(super) fn conifer(self) -> bool {
        matches!(self, Self::Pine | Self::Spruce | Self::Fir)
    }

    /// Vertical growth is independent of the clearance reserved on the ground.
    pub(super) fn growth(self, stem: &CanopyStem, mature: bool) -> f32 {
        let age = f32::from(stem.maturity) / 255.;
        match self {
            Self::Fir | Self::Spruce => 1.07 + age * 0.16,
            Self::Pine => 1.12 + age * 0.20,
            Self::Dryland => 0.90,
            Self::Willow => 0.95 + age * 0.1,
            Self::Oak | Self::Maple | Self::Birch => {
                // Suppressed saplings and exposed leaders can be the same age.
                // Use the signed root, independent of the variant bits that
                // control species, root corner, rotation and crown shape.
                let vigor = f32::from(visual_sample(0x7472_6565_746f_7073, stem.at) as u8) / 255.;
                let height = if mature {
                    1.18 + age * 0.40
                } else {
                    0.96 + age * 0.21
                };
                height * (0.78 + 0.44 * vigor)
            }
        }
    }

    /// Envelope in metres before the local stand's maturity and growth.
    /// A distant tile can be built on a worker without loading Bevy meshes.
    pub(super) fn dimensions(self) -> (f32, f32) {
        match self {
            Self::Oak | Self::Maple => (2.05, 5.1),
            Self::Birch => (1.48, 6.0),
            Self::Pine => (2.55, 8.8),
            Self::Spruce => (2.18, 8.2),
            Self::Fir => (1.65, 7.6),
            Self::Dryland => (1.45, 3.1),
            Self::Willow => (2.65, 6.2),
        }
    }
}
/// Represent the upper canopy of a stand without materialising its roots.
/// Young cohorts lower a whole patch of skyline. An exposed leader can rise
/// above its neighbours. Sample both scales in absolute metres so changing
/// tile size, worker order or camera origin doesn't reset the stand.
pub(super) fn canopy_height(
    seed: u64,
    at: Point,
    habitat: Option<&GeologySample>,
    woodland: bool,
) -> Option<(Species, f32)> {
    let cohort = super::sward::noise(anchor(seed ^ 0x5469_6d62_6572, at) / 48.);
    let draw = visual_sample(seed ^ 0x7361_706c_696e_6773, at);
    let leader = f32::from((draw >> 24) as u8);
    let stem = CanopyStem {
        at,
        kind: if (draw as u8) < 98 {
            CanopyKind::Birch
        } else {
            CanopyKind::Oak
        },
        variant: (draw >> 16) as u8,
        maturity: (0.55 * leader + 0.45 * 255. * cohort + if woodland { 36. } else { 0. }) as u8,
    };
    let species = Species::at_site(&stem, habitat)?;
    let (_, height) = species.dimensions();
    Some((
        species,
        height * stem_scale(stem.maturity) * species.growth(&stem, woodland),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{CHUNK_SIZE, ChunkCoord};

    #[test]
    fn stand_heights_follow_the_local_species_and_treeline() {
        for seed in [42, 99173, 573114] {
            let mut site = sample_geology(seed, Point::new(0, 0));
            for biome in [
                Biome::SubalpineConifer,
                Biome::MontanePine,
                Biome::TemperateBroadleaf,
                Biome::RiparianBottomland,
                Biome::AridSteppe,
                Biome::AlpineGlacier,
            ] {
                site.biome = biome;
                site.elevation_m = 870.;
                let mut live = 0;
                let mut top = 0_f32;
                let mut bottom = f32::INFINITY;
                for i in -96..96 {
                    let at = Point::new(i * PITCH, 7 - i);
                    let Some((species, height)) = canopy_height(seed, at, Some(&site), true) else {
                        continue;
                    };
                    live += 1;
                    assert_eq!(
                        species.conifer(),
                        matches!(biome, Biome::SubalpineConifer | Biome::MontanePine)
                    );
                    if biome == Biome::AridSteppe {
                        assert_eq!(species, Species::Dryland);
                    }
                    top = top.max(height);
                    bottom = bottom.min(height);
                }
                match biome {
                    Biome::AlpineGlacier => assert_eq!(live, 0),
                    Biome::AridSteppe => assert!((1..96).contains(&live)),
                    _ => {
                        assert_eq!(live, 192);
                        assert!(top - bottom > 3., "{seed} {biome:?} from {bottom} to {top}");
                    }
                }
                site.elevation_m = 1600.;
                assert!(canopy_height(seed, Point::new(0, 0), Some(&site), true).is_none());
            }
        }
    }

    #[test]
    fn grove_cells_have_one_owner_and_cross_negative_chunk_seams() {
        for seed in [42, 99173, 573114] {
            let mut counts = vec![];
            let mut phases = [[false; PITCH as usize]; 2];
            for z in -7..7 {
                for x in -7..7 {
                    let chunk = ChunkCoord::new(x, z);
                    let origin = chunk.origin();
                    let mut count = 0;
                    for j in (3..CHUNK_SIZE).step_by(PITCH as usize) {
                        for i in (3..CHUNK_SIZE).step_by(PITCH as usize) {
                            let center = Point::new(origin.x + i, origin.y + j);
                            if let Some(stem) = candidate(seed, center) {
                                assert_eq!(stem.at.chunk(), chunk);
                                let to_center = |n: i32| n.div_euclid(PITCH) * PITCH + PITCH / 2;
                                let from_at =
                                    Point::new(to_center(stem.at.x), to_center(stem.at.y));
                                assert_eq!(candidate(seed, from_at).map(|s| s.at), Some(stem.at));
                                for (bins, n) in phases.iter_mut().zip([stem.at.x, stem.at.y]) {
                                    bins[n.rem_euclid(PITCH) as usize] = true;
                                }
                                for (dx, dy) in [(1, 0), (-1, 1), (0, 1), (1, 1)] {
                                    let other =
                                        Point::new(center.x + dx * PITCH, center.y + dy * PITCH);
                                    if let Some(neighbor) = candidate(seed, other) {
                                        let dx = neighbor.at.x - stem.at.x;
                                        let dy = neighbor.at.y - stem.at.y;
                                        assert!(dx * dx + dy * dy >= MIN_SPACING_SQ);
                                    }
                                }
                                count += 1;
                            }
                        }
                    }
                    counts.push(count);
                }
            }
            assert!(phases.iter().flatten().all(|seen| *seen), "seed {seed}");
            assert!(
                counts.contains(&0) && counts.iter().any(|&n| n >= 10),
                "seed {seed}"
            );
        }
    }
}
