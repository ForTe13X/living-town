//! `P5.8` Shared-grid `AnimalAgent`s with 3-need brain (`hunger, thirst, fear`):
//! `Deer, Fox, Hare, Grouse, Turkey, Raccoon, Mallard, Heron, Dog, Cat, Crow, Rodent`.
//! Deer flee approaching player/vehicles; raccoons visit unemptied `LitterBin`s at night.

#![warn(clippy::unwrap_used)]

use crate::Sandbox;
use crate::agents::{FLAG_ALIVE, FLAG_IN_TRANSIT};
use serde::{Deserialize, Serialize};
use worldgen::{ChunkCoord, Point, Terrain};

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

    /// Deterministically seed wildlife across a local/regional area covering all 12 species.
    pub fn seed_wildlife_around(&mut self, center: Point) {
        for (i, &species) in AnimalSpecies::ALL.iter().enumerate() {
            let offset_x = ((i as i32 * 7) % 29) - 14;
            let offset_y = ((i as i32 * 11) % 29) - 14;
            let pt = Point::new(center.x + offset_x, center.y + offset_y);
            if pt.in_bounds() {
                self.fauna.spawn(species, pt, pt);
            }
        }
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
        for v in self.parking.vehicles.values() {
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
                    let next = Point::new(animal.pos.x + fdx, animal.pos.y + fdy);
                    if next.in_bounds() && self.tile(next).terrain != Terrain::Water {
                        animal.pos = next;
                        animal.facing = facing_from_step(fdx, fdy, animal.facing);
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
                        let next = Point::new(animal.pos.x + dx, animal.pos.y + dy);
                        if next.in_bounds() {
                            animal.pos = next;
                            animal.facing = facing_from_step(dx, dy, animal.facing);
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
