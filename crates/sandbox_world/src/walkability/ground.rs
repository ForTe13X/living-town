//! Horizontal pedestrian access, before committing a step. The geometry
//! describes a link. A doorway still needs a destination, a guest key or
//! the right to unlatch the door from the side the actor is standing on.
use crate::{Sandbox, WorldSource, agents::AgentId, cardinal_neighbors, nav, tiers::StepPlan};
use worldgen::{
    Feature, Point, Terrain,
    regional::access::TownPassage,
    storeys::{FloorEdgeKind, StoreyPosition},
};

#[derive(Clone, Copy)]
pub(crate) enum GroundLink {
    Walk(u32),
    Room,
    Entrance(u64),
    Door { at: StoreyPosition, cost: u32 },
}

#[derive(PartialEq, Eq)]
enum Parcel {
    Retained,
    Cleared,
    Open,
}

impl Sandbox {
    fn ground_parcel(&self, p: Point) -> Parcel {
        if let Some(id) = self.generated_owner(p) {
            return if self.is_suppressed_legacy_building_id(id) {
                Parcel::Cleared
            } else {
                Parcel::Retained
            };
        }
        if let WorldSource::Region(r) = self.worldgen()
            && r.features().non_grid_towns
            && (r.point_inside_non_grid_town_core(p) || r.rail_reserves_point(p, 0.))
        {
            return Parcel::Cleared;
        }
        Parcel::Open
    }

    pub(crate) fn in_non_grid_cleared_area(&self, point: Point) -> bool {
        matches!(self.worldgen(), WorldSource::Region(r) if r.features().non_grid_towns)
            && self.ground_parcel(point) == Parcel::Cleared
    }

    /// Only an intentional visit can enter a town building, unless the
    /// actor needs to leave a pocket with no other exit.
    fn may_enter(&self, target: u64, from: Point, to: Point, goal: Point) -> bool {
        let WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        let pinned = self.pinned_legacy_building();
        let goal_ng_id = region.active_town_building_at(goal, pinned).map(|b| b.id);
        if goal_ng_id == Some(target) {
            return true;
        }
        let has_non_building_exit = nav::grid::DIRS.iter().any(|&(ox, oy, _)| {
            let nb = Point::new(from.x + ox, from.y + oy);
            if nb == to || !nb.in_bounds() || self.is_blocked_by_non_grid_building(nb) {
                return false;
            }
            if matches!(self.base_tile(nb).terrain, Terrain::Water | Terrain::Rock) {
                return false;
            }
            region
                .active_town_building_at(nb, pinned)
                .is_none_or(|b| goal_ng_id == Some(b.id))
        });
        !has_non_building_exit
    }

    fn pedestrian_cost(terrain: Terrain, lane: bool, bridged: bool, crossing: bool) -> u32 {
        if !bridged && (terrain == Terrain::Road || lane) {
            if crossing {
                nav::SIDEWALK_BASE_STEP_COST
            } else {
                nav::ROADWAY_PENALTY_STEP_COST
            }
        } else if bridged
            || matches!(
                terrain,
                Terrain::Pavement | Terrain::Floor | Terrain::Bridge
            )
        {
            nav::SIDEWALK_BASE_STEP_COST
        } else {
            nav::SIDEWALK_BASE_STEP_COST + 1
        }
    }

    pub(crate) fn ground_step_plan(
        &self,
        agent: Option<AgentId>,
        from: Point,
        to: Point,
        goal: Point,
        crosswalk_hint: Option<bool>,
        curb_car_hint: Option<bool>,
    ) -> Option<StepPlan> {
        if self.floor_in_use(to, 0) {
            return None;
        }
        let link = self.ground_link(from, to, goal == to, crosswalk_hint, curb_car_hint)?;
        match link {
            GroundLink::Walk(cost) => Some(StepPlan::walk(cost)),
            GroundLink::Entrance(id) if !self.may_enter(id, from, to, goal) => None,
            GroundLink::Room | GroundLink::Entrance(_) => self
                .guest_may_cross(agent, from, to, 0)
                .then_some(StepPlan::walk(nav::SIDEWALK_BASE_STEP_COST)),
            GroundLink::Door { at, cost } => {
                if self.door_open_at(at) {
                    return Some(StepPlan::walk(cost));
                }
                if self.door_locked_at(at)
                    && !self.can_unlatch_from(
                        agent,
                        StoreyPosition {
                            point: from,
                            level: 0,
                        },
                        at,
                    )
                {
                    return None;
                }
                Some(StepPlan::open(at, cost))
            }
        }
    }

    fn transit_blocks(&self, at: Point) -> bool {
        self.bus_blocks_ground(at)
            || self.airport_link_blocks_ground(at)
            || self.airport_coach_blocks_ground(at)
    }

    fn walking_cost(
        &self,
        to: Point,
        terrain: Terrain,
        bridge: bool,
        crossing: Option<bool>,
    ) -> u32 {
        let lane = matches!(self.worldgen(), WorldSource::Region(r) if r.point_inside_non_grid_vehicle_lane(to));
        let roadway = terrain == Terrain::Road || lane;
        let bridge = roadway && bridge;
        let marked =
            roadway && !bridge && crossing.unwrap_or_else(|| self.is_crosswalk_point_uncached(to));
        Self::pedestrian_cost(terrain, lane, bridge, marked)
    }

    /// A car can stop around an existing occupant. Permit escape through
    /// the occupied cells, never a shortcut from the pavement.
    fn leaving_vehicle(&self, from: Point, to: Point, curb_car: Option<bool>) -> Option<bool> {
        let parked = self.parking.vehicle_at(to).is_some();
        if parked {
            self.parking.vehicle_at(from)?;
        }
        let curb = curb_car.unwrap_or_else(|| self.is_curb_car_point_uncached(to));
        if curb && !self.is_curb_car_point_uncached(from) {
            return None;
        }
        Some(parked || curb)
    }

    /// A shared link never decides who can enter a protected room. A
    /// router can store ordinary costs and flag conditional links without
    /// inspecting the same two buildings and door edges a second time.
    pub(crate) fn ground_link(
        &self,
        from: Point,
        to: Point,
        destination: bool,
        crosswalk: Option<bool>,
        curb_car: Option<bool>,
    ) -> Option<GroundLink> {
        use GroundLink::*;
        if !cardinal_neighbors(from, to) || self.is_blocked_by_non_grid_building(to) {
            return None;
        }
        if let WorldSource::Region(r) = self.worldgen()
            && let Some(open) = r.deck_step(from, to)
        {
            if !open || !self.ground_is_walkable_without_stretcher(to) || self.transit_blocks(to) {
                return None;
            }
            let footway = r.fitted_deck_at(to).is_some_and(|hit| hit.promenade);
            return Some(Walk(if footway {
                nav::SIDEWALK_BASE_STEP_COST
            } else {
                nav::ROADWAY_PENALTY_STEP_COST
            }));
        }
        if let WorldSource::Expedition(_) = self.worldgen() {
            let tile = self.tile(to);
            if tile.terrain != Terrain::Floor && tile.feature != Some(Feature::Door) {
                return (tile.walkable() && !self.outdoor_fixture_blocks(to)).then_some(Walk(
                    Self::pedestrian_cost(tile.terrain, false, false, false),
                ));
            }
        }
        let outside = match self.town_passage(from, to, 0) {
            TownPassage::Inside => return Some(Room),
            TownPassage::Enter(id) => return Some(Entrance(id)),
            TownPassage::Blocked => return None,
            TownPassage::Exit => false,
            TownPassage::Unclaimed => true,
        };
        let parcel = self.ground_parcel(to);
        let no_legacy = parcel != Parcel::Retained && self.effective_building_id_at(from).is_none();
        if outside && no_legacy {
            // Regraded streets have no surviving grid edges. Structures,
            // exposed water and the live street occupancy still apply.
            let cleared = parcel == Parcel::Cleared;
            if (!cleared && !self.terrain_grade_allows_step(from, to))
                || self.is_raised_plaza_obstacle([to.x as f32, to.y as f32])
                || self.is_raised_plaza_obstacle([
                    (from.x + to.x) as f32 * 0.5,
                    (from.y + to.y) as f32 * 0.5,
                ])
                || self.transit_blocks(to)
            {
                return None;
            }
            if cleared && (self.parked_vehicle_blocks(to) || self.town_trunk_at(to)) {
                return None;
            }
            let escape = !destination && self.leaving_vehicle(from, to, curb_car)?;
            if cleared {
                let terrain = self.base_tile(to).terrain;
                // Cleared parcels exist only in the fitted town layer.
                let bridge = terrain == Terrain::Bridge;
                if !bridge
                    && (matches!(terrain, Terrain::Water | Terrain::Rock)
                        || matches!(self.worldgen(), WorldSource::Region(r)
                        if r.features().pcg_v2 && r.water_table_depth_cm(to) <= 0))
                {
                    return None;
                }
                return Some(Walk(if escape {
                    nav::ROADWAY_PENALTY_STEP_COST
                } else {
                    self.walking_cost(to, terrain, bridge, crosswalk)
                }));
            }
            if escape {
                return Some(Walk(nav::ROADWAY_PENALTY_STEP_COST));
            }
        }
        let tile = self.tile(to);
        let ground_door = tile.feature == Some(Feature::Door);
        let anchor = match self.floor_edge(from, to, 0).map(|e| e.kind) {
            Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => return None,
            Some(FloorEdgeKind::Door { anchor }) => Some(anchor),
            None if ground_door => Some(self.ground_door_anchor(to)),
            None => None,
        };
        let passable = if no_legacy && parcel == Parcel::Cleared {
            !matches!(tile.terrain, Terrain::Water | Terrain::Rock)
                && !self.parked_vehicle_blocks(to)
                && !self.town_trunk_at(to)
        } else if no_legacy {
            !matches!(tile.terrain, Terrain::Water | Terrain::Floor)
                && (tile.feature.is_none() || ground_door)
                && !self.outdoor_fixture_blocks(to)
        } else if anchor.is_some() {
            !self.transit_blocks(to)
                && !self.bank_queue_blocks(from, to)
                && !self
                    .active_interior()
                    .is_some_and(|p| Self::stair_side_blocks_on(p, from, to, 0))
                && !matches!(tile.terrain, Terrain::Water | Terrain::Rock)
        } else {
            !self.transit_blocks(to) && self.ground_step_between(from, to)
        };
        if !passable {
            return None;
        }
        let bridge = tile.terrain == Terrain::Bridge
            || matches!(self.worldgen(),
            WorldSource::Region(r) if !r.features().non_grid_towns && r.bridge_at(to).is_some());
        let cost = self.walking_cost(to, tile.terrain, bridge, crosswalk);
        Some(match anchor {
            Some(point) => Door {
                at: StoreyPosition { point, level: 0 },
                cost,
            },
            None => Walk(cost),
        })
    }
}
