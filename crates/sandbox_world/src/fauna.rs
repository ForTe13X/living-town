//! `P5.8` Shared-grid `AnimalAgent`s with 3-need brain (`hunger, thirst, fear`):
//! `Deer, Fox, Hare, Grouse, Turkey, Raccoon, Mallard, Heron, Dog, Cat, Crow, Rodent`.
//! Deer flee approaching player/vehicles; raccoons visit unemptied `LitterBin`s at night.

#![warn(clippy::unwrap_used)]

use crate::Sandbox;
use crate::agents::{FLAG_ALIVE, FLAG_IN_TRANSIT};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use worldgen::{ChunkCoord, Feature, Point, Terrain, Tile};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimalSpecies {
    Deer,
    Fox,
    Hare,
    Grouse,
    Turkey,
    Raccoon,
    Mallard,
    Heron,
    Dog,
    Cat,
    Crow,
    Rodent,
}

impl AnimalSpecies {
    pub const ALL: [Self; 12] = [
        Self::Deer,
        Self::Fox,
        Self::Hare,
        Self::Grouse,
        Self::Turkey,
        Self::Raccoon,
        Self::Mallard,
        Self::Heron,
        Self::Dog,
        Self::Cat,
        Self::Crow,
        Self::Rodent,
    ];

    pub const fn flees_vehicles_and_player(self) -> bool {
        matches!(
            self,
            Self::Deer | Self::Fox | Self::Hare | Self::Grouse | Self::Turkey
        )
    }

    pub const fn nocturnal_scavenger(self) -> bool {
        matches!(self, Self::Raccoon | Self::Rodent)
    }

    pub const fn water_loving(self) -> bool {
        matches!(self, Self::Mallard | Self::Heron)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimalActivity {
    Idle,
    Grazing,
    Foraging,
    Drinking,
    Fleeing,
    Sleeping,
    Scavenging,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimalNeeds {
    pub hunger: u8,
    pub thirst: u8,
    pub fear: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimalAgent {
    pub id: u32,
    pub species: AnimalSpecies,
    pub pos: Point,
    pub facing: u8,
    pub needs: AnimalNeeds,
    pub activity: AnimalActivity,
    pub home_anchor: Point,
    pub target: Option<Point>,
}

#[derive(Clone, Debug, Default)]
pub struct FaunaState {
    pub animals: Vec<AnimalAgent>,
    next_id: u32,
}

impl FaunaState {
    pub(crate) fn next_id(&self) -> u32 {
        self.next_id
    }

    pub(crate) fn restore(&mut self, animals: Vec<AnimalAgent>, next_id: u32) {
        self.animals = animals;
        self.next_id = next_id;
    }

    pub fn spawn(&mut self, species: AnimalSpecies, pos: Point, home_anchor: Point) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.animals.push(AnimalAgent {
            id,
            species,
            pos,
            facing: (id % 4) as u8,
            needs: AnimalNeeds {
                hunger: 25,
                thirst: 20,
                fear: 0,
            },
            activity: AnimalActivity::Idle,
            home_anchor,
            target: None,
        });
        id
    }
}

fn step_toward(from: Point, to: Point) -> (i32, i32) {
    let dx = (to.x - from.x).signum();
    let dy = (to.y - from.y).signum();
    if (to.x - from.x).abs() >= (to.y - from.y).abs() {
        (dx, 0)
    } else {
        (0, dy)
    }
}

fn facing_from_step(dx: i32, dy: i32, fallback: u8) -> u8 {
    match (dx, dy) {
        (0, -1) => 0,
        (1, 0) => 1,
        (0, 1) => 2,
        (-1, 0) => 3,
        _ => fallback,
    }
}

pub(super) struct WildlifeSurvey {
    center: Point,
    sites: [Option<Point>; AnimalSpecies::ALL.len()],
}

impl Sandbox {
    pub fn fauna_agents(&self) -> &[AnimalAgent] {
        &self.fauna.animals
    }

    pub fn fauna_in_chunk(&self, chunk: ChunkCoord) -> Vec<AnimalAgent> {
        self.fauna
            .animals
            .iter()
            .copied()
            .filter(|a| a.pos.chunk() == chunk)
            .collect()
    }

    pub fn fauna_near(&self, center: Point, radius_m: i32) -> Vec<AnimalAgent> {
        let r = radius_m.max(0) as u32;
        self.fauna
            .animals
            .iter()
            .copied()
            .filter(|a| a.pos.x.abs_diff(center.x) + a.pos.y.abs_diff(center.y) <= r)
            .collect()
    }

    pub fn spawn_animal(&mut self, species: AnimalSpecies, pos: Point) -> u32 {
        self.fauna.spawn(species, pos, pos)
    }

    /// Species-aware tile filter backed by [`Sandbox::is_wild_fauna_tile_allowed`]:
    /// - Wild prey (`Deer`, `Fox`, `Hare`, `Grouse`, `Turkey`) strictly require open rural
    ///   habitat (`is_wild_fauna_tile_allowed`, rejecting buildings, cellars, roads, plazas & urban cores).
    /// - Waterfowl (`Mallard`, `Heron`) allow open water tiles or wild rural habitat.
    /// - Urban-tolerant commensals/pets (`Dog`, `Cat`, `Crow`, `Raccoon`, `Rodent`) stay strictly
    ///   outdoors and clear of building interiors, non-grid OBBs, features, water, and cellars.
    pub fn is_fauna_species_tile_allowed(&self, species: AnimalSpecies, pt: Point) -> bool {
        self.fauna_site(species, pt, || self.tile(pt))
    }

    fn fauna_site(&self, species: AnimalSpecies, pt: Point, ground: impl FnOnce() -> Tile) -> bool {
        if !pt.in_bounds() {
            return false;
        }
        if species.flees_vehicles_and_player() {
            return self.wild_land_at(pt, ground);
        }
        let tile = ground();
        if species.water_loving() {
            return (tile.terrain == Terrain::Water && tile.feature.is_none())
                || self.wild_land_at(pt, || tile);
        }
        // Urban-tolerant species: never inside buildings, non-grid OBBs, features, water, or cellars.
        if tile.feature.is_some()
            || matches!(
                tile.terrain,
                Terrain::Water | Terrain::Floor | Terrain::Rock
            )
            || self.effective_building_id_at(pt).is_some()
            || self.is_non_grid_door_or_interior(pt)
            || self.is_blocked_by_non_grid_building(pt)
        {
            return false;
        }
        if let crate::WorldSource::Region(region) = self.worldgen()
            && region.features().pcg_v2
        {
            let wx = f64::from(pt.x);
            let wz = f64::from(pt.y);
            for rur in region.outer_rural_interiors_in_chunk(pt.chunk()) {
                if let Some(rc) = &rur.root_cellar {
                    let dx = wx - rc.stairwell_obb.center[0];
                    let dz = wz - rc.stairwell_obb.center[1];
                    let (s, c) = rc.stairwell_obb.angle_rad.sin_cos();
                    let lx = dx * c + dz * s;
                    let lz = -dx * s + dz * c;
                    if lx.abs() <= rc.stairwell_obb.half_extents[0] + 1.5
                        && lz.abs() <= rc.stairwell_obb.half_extents[1] + 1.5
                    {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn fauna_spawn(center: Point, index: usize, accepts: impl Fn(Point) -> bool) -> Option<Point> {
        let base = Point::new(
            center.x + (index as i32 * 7) % 29 - 14,
            center.y + (index as i32 * 11) % 29 - 14,
        );
        if accepts(base) {
            return Some(base);
        }
        // Deterministic expanding ring search so urban-core seeds place wild prey cleanly in
        // surrounding rural meadows rather than inside buildings, cellars, or plazas.
        for ring in [4i32, 8, 14, 24, 40, 64, 96, 140, 200, 280, 420, 600] {
            for step in 0..16i32 {
                let (dx, dy) = match step % 4 {
                    0 => (ring, -ring + (step / 4) * (ring / 2)),
                    1 => (-ring, ring - (step / 4) * (ring / 2)),
                    2 => (-ring + (step / 4) * (ring / 2), ring),
                    _ => (ring - (step / 4) * (ring / 2), -ring),
                };
                let cand = Point::new(base.x + dx, base.y + dy);
                if accepts(cand) {
                    return Some(cand);
                }
            }
        }
        None
    }

    // The surface and building reserves are fixed before households move
    // in. A parked car or a supply cache may change during settlement.
    // Treat those two features as absent for now so this search can never
    // skip a candidate which will be legal in the finished district.
    pub(super) fn survey_wildlife(&self, center: Point) -> WildlifeSurvey {
        let mut sites = [None; AnimalSpecies::ALL.len()];
        sites.par_iter_mut().enumerate().for_each(|(i, site)| {
            *site = Self::fauna_spawn(center, i, |pt| {
                self.fauna_site(AnimalSpecies::ALL[i], pt, || {
                    let mut tile = self.projected_tile(pt);
                    if matches!(tile.feature, Some(Feature::ParkedVehicle | Feature::Supply)) {
                        tile.feature = None;
                    }
                    tile
                })
            });
        });
        WildlifeSurvey { center, sites }
    }

    pub(super) fn settle_wildlife(&mut self, survey: WildlifeSurvey) {
        // Publish in species order so worker scheduling cannot change IDs.
        for (i, candidate) in survey.sites.into_iter().enumerate() {
            let Some(site) = candidate else { continue };
            let species = AnimalSpecies::ALL[i];
            let home = if self.tile(site).feature.is_none() {
                site
            } else if let Some(other) = Self::fauna_spawn(survey.center, i, |p| {
                self.is_fauna_species_tile_allowed(species, p)
            }) {
                other
            } else {
                continue;
            };
            self.fauna.spawn(species, home, home);
        }
    }

    /// Seed wild, aquatic and urban species against the current habitat.
    pub fn seed_wildlife_around(&mut self, center: Point) {
        self.settle_wildlife(self.survey_wildlife(center));
    }

    /// Step all wildlife `AnimalAgent`s using their 3-need brain (`hunger, thirst, fear`):
    /// - Deer & wild prey flee approaching player (`AgentId(0)`) or moving vehicles (`<= 12 m`)
    /// - Raccoons & rodents seek unemptied `LitterBin`s at night
    /// - Water birds seek water/drinking; grazers & townsfolk pets graze/forage/sleep
    pub fn step_fauna_ticks(&mut self, elapsed_ticks: u64) {
        if elapsed_ticks == 0 || self.fauna.animals.is_empty() {
            return;
        }
        let clock = self.world_clock();
        let is_night = clock.is_night();
        let tick = self.inhabitant_tick();
        let player_pos = self.player();

        // Gather active threats: player + any active vehicle (`in_use_by.is_some()` or agent `FLAG_IN_TRANSIT`).
        let mut threats: Vec<Point> = Vec::with_capacity(8);
        threats.push(player_pos);
        for v in self.parking.active_vehicles() {
            if let Some(rider) = v.in_use_by {
                threats.push(self.agent_position(rider).point);
            }
        }
        for k in self.agents.kinematics() {
            if (k.flags & FLAG_ALIVE) != 0 && (k.flags & FLAG_IN_TRANSIT) != 0 {
                threats.push(Point::new(k.pos_x, k.pos_y));
            }
        }

        // Gather unemptied litter bins for nocturnal raccoons / rodents.
        let active_bins: Vec<Point> = self
            .economy
            .waste
            .unemptied_bins()
            .map(|b| b.at.point)
            .collect();

        // Update each animal's 3-need brain and step on the shared grid.
        let count = self.fauna.animals.len();
        for idx in 0..count {
            let mut animal = self.fauna.animals[idx];
            if tick.is_multiple_of(8) {
                animal.needs.hunger = animal.needs.hunger.saturating_add(1).min(100);
                animal.needs.thirst = animal.needs.thirst.saturating_add(1).min(100);
            }

            // 1. Fear / Threat check (player & vehicles within 12 m)
            let nearest_threat = threats
                .iter()
                .copied()
                .map(|t| (t.x.abs_diff(animal.pos.x) + t.y.abs_diff(animal.pos.y), t))
                .min_by_key(|(d, _)| *d);
            if animal.species.flees_vehicles_and_player()
                && let Some((dist, threat)) = nearest_threat
                && dist <= 12
            {
                animal.needs.fear = 90;
                animal.activity = AnimalActivity::Fleeing;
                let (tdx, tdy) = step_toward(threat, animal.pos);
                let (fdx, fdy) = if tdx == 0 && tdy == 0 {
                    (1, 0)
                } else {
                    (tdx, tdy)
                };
                let steps = (elapsed_ticks as i32).clamp(1, 3);
                for _ in 0..steps {
                    let candidates = [(fdx, fdy), (-fdy, fdx), (fdy, -fdx)];
                    if let Some((sx, sy, next)) = candidates.into_iter().find_map(|(cx, cy)| {
                        let n = Point::new(animal.pos.x + cx, animal.pos.y + cy);
                        self.is_fauna_species_tile_allowed(animal.species, n)
                            .then_some((cx, cy, n))
                    }) {
                        animal.pos = next;
                        animal.facing = facing_from_step(sx, sy, animal.facing);
                    } else {
                        break;
                    }
                }
                animal.target = Some(animal.pos);
                self.fauna.animals[idx] = animal;
                continue;
            }
            animal.needs.fear = animal.needs.fear.saturating_sub(15);

            // 2. Nocturnal raccoon / rodent scavenging at unemptied LitterBins
            if animal.species.nocturnal_scavenger()
                && is_night
                && !active_bins.is_empty()
                && let Some((dist, bin_pt)) = active_bins
                    .iter()
                    .copied()
                    .map(|b| (b.x.abs_diff(animal.pos.x) + b.y.abs_diff(animal.pos.y), b))
                    .min_by_key(|(d, _)| *d)
            {
                animal.target = Some(bin_pt);
                if dist <= 1 {
                    animal.activity = AnimalActivity::Scavenging;
                    animal.needs.hunger = animal.needs.hunger.saturating_sub(30);
                } else {
                    animal.activity = AnimalActivity::Foraging;
                    let (dx, dy) = step_toward(animal.pos, bin_pt);
                    let steps = (elapsed_ticks as i32).clamp(1, 2);
                    for _ in 0..steps {
                        let candidates = [(dx, dy), (-dy, dx), (dy, -dx)];
                        if let Some((sx, sy, next)) = candidates.into_iter().find_map(|(cx, cy)| {
                            let n = Point::new(animal.pos.x + cx, animal.pos.y + cy);
                            self.is_fauna_species_tile_allowed(animal.species, n)
                                .then_some((cx, cy, n))
                        }) {
                            animal.pos = next;
                            animal.facing = facing_from_step(sx, sy, animal.facing);
                        } else {
                            break;
                        }
                    }
                }
                self.fauna.animals[idx] = animal;
                continue;
            }

            // 3. Sleep / Drink / Graze / Forage baseline
            if is_night && !animal.species.nocturnal_scavenger() {
                animal.activity = AnimalActivity::Sleeping;
            } else if animal.needs.thirst >= 60 {
                animal.activity = AnimalActivity::Drinking;
                animal.needs.thirst = animal.needs.thirst.saturating_sub(25);
            } else if animal.needs.hunger >= 50 {
                animal.activity = if matches!(
                    animal.species,
                    AnimalSpecies::Deer | AnimalSpecies::Hare | AnimalSpecies::Turkey
                ) {
                    AnimalActivity::Grazing
                } else {
                    AnimalActivity::Foraging
                };
                animal.needs.hunger = animal.needs.hunger.saturating_sub(20);
            } else {
                animal.activity = AnimalActivity::Idle;
            }

            self.fauna.animals[idx] = animal;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_wildlife_and_step_fauna_never_enter_buildings_or_urban_core() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        );
        features.pcg_v2 = true;
        features.non_grid_towns = true;
        let mut world = Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("v400 region");
        let center = match world.worldgen() {
            crate::WorldSource::Region(r) => r.non_grid_start_point(),
            crate::WorldSource::Expedition(_) => Point::new(0, 0),
        };

        let old_len = world.fauna_agents().len();
        world.seed_wildlife_around(center);
        let expected: Vec<_> = AnimalSpecies::ALL
            .into_iter()
            .enumerate()
            .filter_map(|(i, species)| {
                Sandbox::fauna_spawn(center, i, |p| {
                    world.is_fauna_species_tile_allowed(species, p)
                })
                .map(|p| (species, p))
            })
            .collect();
        let actual: Vec<_> = world.fauna_agents()[old_len..]
            .iter()
            .map(|a| (a.species, a.pos))
            .collect();
        assert_eq!(actual, expected);
        for animal in world.fauna_agents() {
            assert!(
                world.is_fauna_species_tile_allowed(animal.species, animal.pos),
                "seeded {:?} landed on disallowed tile {:?}",
                animal.species,
                animal.pos
            );
            if animal.species.flees_vehicles_and_player() {
                assert!(
                    world.is_wild_fauna_tile_allowed(animal.pos),
                    "wild prey {:?} must satisfy is_wild_fauna_tile_allowed at {:?}",
                    animal.species,
                    animal.pos
                );
            }
        }

        // Step wildlife with player near each animal; fleeing must stay strictly on allowed tiles.
        world.step_fauna_ticks(3);
        for animal in world.fauna_agents() {
            assert!(
                world.is_fauna_species_tile_allowed(animal.species, animal.pos),
                "stepped {:?} moved onto disallowed tile {:?}",
                animal.species,
                animal.pos
            );
        }
    }
}
