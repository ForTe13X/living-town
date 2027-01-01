//! A portable potted plant keeps its generated identity when taken to another room.
use crate::{Sandbox, SaveError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    BuildingPlan, Point,
    furnishing::houseplants::{Houseplant, PlantMount, houseplants, placement},
    regional::HOUSEPLANT_REGION_GENERATOR_VERSION,
    storeys::{BuildingStoreys, FloorEdgeKind, FloorPlan, StoreyPosition, plan_building},
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlantId {
    pub building: Point,
    pub at: StoreyPosition,
}

impl PlantId {
    fn of(plant: Houseplant) -> Self {
        Self {
            building: plant.building,
            at: StoreyPosition {
                point: plant.anchor,
                level: plant.level,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlacedPlant {
    pub origin: PlantId,
    pub plant: Houseplant,
}

impl PlacedPlant {
    /// Inventory weight derived from the moveable's species, independent of its current support.
    pub fn inventory_weight(self) -> u8 {
        if self.plant.species.floor_standing() {
            15
        } else {
            1
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlantEdit {
    origin: PlantId,
    destination: Option<PlantId>,
}

#[derive(Clone, Copy)]
struct Relocation {
    original: Houseplant,
    placed: Houseplant,
}

#[derive(Default)]
pub(crate) struct PlantLedger {
    // Vacated origins are implicit in the moved and carried keys.
    moved: BTreeMap<PlantId, Relocation>,
    carried: Option<PlacedPlant>,
    revision: u64,
}

impl PlantLedger {
    pub(crate) fn snapshot(&self) -> Vec<PlantEdit> {
        let mut edits: Vec<_> = self
            .moved
            .iter()
            .map(|(&origin, p)| PlantEdit {
                origin,
                destination: Some(PlantId::of(p.placed)),
            })
            .collect();
        if let Some(p) = self.carried {
            edits.push(PlantEdit {
                origin: p.origin,
                destination: None,
            });
            edits.sort_unstable_by_key(|v| v.origin);
        }
        edits
    }
}

impl Sandbox {
    pub fn plant_revision(&self) -> u64 {
        self.plants.revision
    }

    pub fn carried_plant(&self) -> Option<PlacedPlant> {
        self.plants.carried
    }

    pub fn houseplants_on_floor(&self, level: i8) -> Vec<PlacedPlant> {
        if self.generation_version() < HOUSEPLANT_REGION_GENERATOR_VERSION {
            return vec![];
        }
        let Some(b) = self.active_building_plan() else {
            return vec![];
        };
        let Some(floor) = self.active_interior().and_then(|s| s.floor(level)) else {
            return vec![];
        };
        self.placed_plants(b, floor)
    }

    // Survey the actual floor even when the player is in another district.
    pub(crate) fn floor_pots(
        &self,
        b: &BuildingPlan,
        floor: &FloorPlan,
    ) -> std::sync::Arc<[Point]> {
        if self.generation_version() < HOUSEPLANT_REGION_GENERATOR_VERSION {
            return Default::default();
        }
        self.placed_plants(b, floor)
            .into_iter()
            .filter(|p| p.plant.mount == PlantMount::Floor)
            .map(|p| p.plant.anchor)
            .collect()
    }

    fn placed_plants(&self, b: &BuildingPlan, floor: &FloorPlan) -> Vec<PlacedPlant> {
        let level = floor.level;
        let ledger = &self.plants;
        let mut result: Vec<_> = houseplants(self.seed(), self.generation_version(), b, floor)
            .into_iter()
            .map(|plant| PlacedPlant {
                origin: PlantId::of(plant),
                plant,
            })
            .filter(|p| {
                !ledger.moved.contains_key(&p.origin)
                    && !ledger.carried.is_some_and(|c| c.origin == p.origin)
            })
            .chain(
                ledger
                    .moved
                    .iter()
                    .filter(|(_, p)| p.placed.building == b.id && p.placed.level == level)
                    .map(|(&origin, p)| PlacedPlant {
                        origin,
                        plant: p.placed,
                    }),
            )
            .collect();
        result.sort_by_key(|p| (p.plant.anchor, p.origin));
        result
    }

    fn plant_in_reach(&self, at: StoreyPosition) -> bool {
        let eye = self.player();
        let to = at.point;
        if !self.activity.is_free()
            || self.player_level() != at.level
            || eye.x.abs_diff(to.x) > 1
            || eye.y.abs_diff(to.y) > 1
        {
            return false;
        }
        let clear = |a, b| {
            self.floor_edge(a,b,at.level).is_none_or(|e|
            matches!(e.kind,FloorEdgeKind::Door{anchor} if self.door_open_at(StoreyPosition{ point:anchor, level:at.level })))
        };
        if eye.x == to.x || eye.y == to.y {
            return clear(eye, to);
        }
        [Point::new(eye.x, to.y), Point::new(to.x, eye.y)]
            .into_iter()
            .any(|m| self.is_walkable(m) && clear(eye, m) && clear(m, to))
    }

    pub fn nearby_houseplants(&self) -> Vec<PlacedPlant> {
        let mut plants = self.houseplants_on_floor(self.player_level());
        let from = self.player();
        plants.retain(|p| self.plant_in_reach(PlantId::of(p.plant).at));
        plants.sort_by_key(|p| {
            (
                from.x.abs_diff(p.plant.anchor.x) + from.y.abs_diff(p.plant.anchor.y),
                p.plant.anchor,
            )
        });
        plants
    }

    pub fn lift_plant(&mut self, at: StoreyPosition) -> bool {
        if self.plants.carried.is_some() || !self.plant_in_reach(at) {
            return false;
        }
        let Some(p) = self
            .houseplants_on_floor(at.level)
            .into_iter()
            .find(|p| p.plant.anchor == at.point)
        else {
            return false;
        };
        let original = self
            .plants
            .moved
            .remove(&p.origin)
            .map_or(p.plant, |m| m.original);
        self.plants.carried = Some(PlacedPlant {
            origin: p.origin,
            plant: original,
        });
        self.plants.revision = self.plants.revision.wrapping_add(1);
        if p.plant.mount == PlantMount::Floor {
            self.refresh_home_floor(p.plant.building, at);
        }
        true
    }

    fn plant_target(
        &self,
        p: PlacedPlant,
        at: StoreyPosition,
        occupied: &[PlacedPlant],
    ) -> Option<Houseplant> {
        if !self.plant_in_reach(at) || occupied.iter().any(|other| other.plant.anchor == at.point) {
            return None;
        }
        let b = self.active_building_plan()?;
        let f = self.active_interior()?.floor(at.level)?;
        let target = placement(
            self.seed(),
            self.generation_version(),
            b,
            f,
            &p.plant,
            at.point,
        )?;
        if target.mount == PlantMount::Floor {
            let mut occupied = false;
            self.agents
                .for_each_neighbor(at.point.x, at.point.y, at.level, 0, |_, _| occupied = true);
            if occupied
                || self.player() == at.point
                || self.floor_in_use(at.point, at.level)
                || self.claimed_home_space(b.id, at)
            {
                return None;
            }
        }
        Some(target)
    }

    pub fn nearby_plant_destinations(&self) -> Vec<StoreyPosition> {
        let Some(p) = self.carried_plant() else {
            return vec![];
        };
        let from = self.player();
        let level = self.player_level();
        let occupied = self.houseplants_on_floor(level);
        let mut targets = Vec::new();
        for (dx, dy) in [
            (0, -1),
            (1, 0),
            (0, 1),
            (-1, 0),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ] {
            let at = StoreyPosition {
                point: Point::new(from.x + dx, from.y + dy),
                level,
            };
            if self.plant_target(p, at, &occupied).is_some() {
                targets.push(at)
            }
        }
        targets
    }

    pub fn preview_plant_placement(&self, at: StoreyPosition) -> Option<PlacedPlant> {
        let p = self.carried_plant()?;
        let plant = self.plant_target(p, at, &self.houseplants_on_floor(at.level))?;
        Some(PlacedPlant {
            origin: p.origin,
            plant,
        })
    }

    pub fn place_plant(&mut self, at: StoreyPosition) -> bool {
        let Some(p) = self.carried_plant() else {
            return false;
        };
        let Some(target) = self.plant_target(p, at, &self.houseplants_on_floor(at.level)) else {
            return false;
        };
        if p.origin != PlantId::of(target) {
            self.plants.moved.insert(
                p.origin,
                Relocation {
                    original: p.plant,
                    placed: target,
                },
            );
        }
        self.plants.carried = None;
        self.plants.revision = self.plants.revision.wrapping_add(1);
        if target.mount == PlantMount::Floor {
            self.refresh_home_floor(target.building, at);
        }
        true
    }

    pub(crate) fn restore_plant_moves(&mut self, edits: Vec<PlantEdit>) -> Result<(), SaveError> {
        if edits.is_empty() {
            return Ok(());
        }
        if self.generation_version() < HOUSEPLANT_REGION_GENERATOR_VERSION {
            return Err(SaveError::InvalidPlant(edits[0].origin.at));
        }
        let mut sites = BTreeMap::<Point, (BuildingPlan, BuildingStoreys)>::new();
        for id in edits
            .iter()
            .flat_map(|e| std::iter::once(e.origin).chain(e.destination))
        {
            if !id.at.point.in_bounds() || !id.building.in_bounds() {
                return Err(SaveError::InvalidPlant(id.at));
            }
            if let std::collections::btree_map::Entry::Vacant(entry) = sites.entry(id.building) {
                let b = self
                    .buildings_in_chunk(id.building.chunk())
                    .into_iter()
                    .find(|b| b.id == id.building)
                    .ok_or(SaveError::InvalidPlant(id.at))?;
                let floors = plan_building(&b);
                entry.insert((b, floors));
            }
        }
        let mut sources = BTreeMap::new();
        for edit in &edits {
            let id = edit.origin;
            let (b, floors) = &sites[&id.building];
            let f = floors
                .floor(id.at.level)
                .ok_or(SaveError::InvalidPlant(id.at))?;
            let original = houseplants(self.seed(), self.generation_version(), b, f)
                .into_iter()
                .find(|p| p.anchor == id.at.point)
                .ok_or(SaveError::InvalidPlant(id.at))?;
            if sources.insert(id, original).is_some() {
                return Err(SaveError::InvalidPlant(id.at));
            }
        }
        let mut occupied = BTreeSet::new();
        for edit in edits {
            let original = sources[&edit.origin];
            if let Some(id) = edit.destination {
                let (b, floors) = &sites[&id.building];
                let f = floors
                    .floor(id.at.level)
                    .ok_or(SaveError::InvalidPlant(id.at))?;
                if id == edit.origin
                    || !occupied.insert(id)
                    || (!sources.contains_key(&id)
                        && houseplants(self.seed(), self.generation_version(), b, f)
                            .iter()
                            .any(|p| p.anchor == id.at.point))
                {
                    return Err(SaveError::InvalidPlant(id.at));
                }
                let target = placement(
                    self.seed(),
                    self.generation_version(),
                    b,
                    f,
                    &original,
                    id.at.point,
                )
                .ok_or(SaveError::InvalidPlant(id.at))?;
                self.plants.moved.insert(
                    edit.origin,
                    Relocation {
                        original,
                        placed: target,
                    },
                );
            } else if self
                .plants
                .carried
                .replace(PlacedPlant {
                    origin: edit.origin,
                    plant: original,
                })
                .is_some()
            {
                return Err(SaveError::InvalidPlant(edit.origin.at));
            }
        }
        self.plants.revision = 1;
        Ok(())
    }
}
