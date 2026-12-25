mod curtains;
use std::{collections::HashSet, sync::OnceLock};
use worldgen::{
    regional::{
        COMPACT_ATTACHED_REGION_GENERATOR_VERSION,
        FITTED_WORKSHOP_EQUIPMENT_REGION_GENERATOR_VERSION, SHOP_ACCESS_REGION_GENERATOR_VERSION,
        venue::{auditoriums, twin::Auditorium},
    },
    storeys::{FloorCellKind, FloorEdgeKind, plan_building},
};

use super::{
    BuildingKind, BuildingPlan, BuildingStoreys, PlayerActivity, Point, Sandbox, StoreyPosition,
    Terrain, WorldSource,
};

pub(crate) struct Interior {
    pub(crate) building: BuildingPlan,
    legacy_storeys: OnceLock<BuildingStoreys>,
    gallery_mill: OnceLock<Option<worldgen::IndustrialSite>>,
    halls: OnceLock<Option<Vec<Auditorium>>>,
    patient_rooms: OnceLock<Vec<worldgen::storeys::DwellingPlan>>,
    pub(super) stock_floors: super::stock::FloorStockCache,
    solid_ground_furnishings: bool,
    shop_fixtures: Option<HashSet<Point>>,
    shop_access: OnceLock<Option<worldgen::regional::ShopAccess>>,
}

impl Interior {
    pub(super) fn storeys(&self) -> &BuildingStoreys {
        self.building
            .resolved_storeys
            .as_deref()
            .unwrap_or_else(|| {
                self.legacy_storeys
                    .get_or_init(|| plan_building(&self.building))
            })
    }
}

impl Sandbox {
    /// Fitted accesses for the current shop, cached until the player leaves its interior.
    /// Use `shop_access_at` to query another building by its grade entrance.
    pub fn active_shop_access(&self) -> Option<&worldgen::regional::ShopAccess> {
        let interior = self.interior.as_ref()?;
        if interior.building.kind != BuildingKind::Shop {
            return None;
        }
        interior
            .shop_access
            .get_or_init(|| self.shop_access_at(interior.building.id))
            .as_ref()
    }
    /// A fitted industrial floor whose mill keeps working under the visitor gallery.
    pub fn active_mill_gallery_site(&self) -> Option<worldgen::IndustrialSite> {
        let interior = self.interior.as_ref()?;
        if interior.building.kind != BuildingKind::Workshop {
            return None;
        }
        *interior.gallery_mill.get_or_init(|| {
            self.industrial_site_at(interior.building.id)
                .filter(|s| s.id == interior.building.id && s.mill_gallery().is_some())
        })
    }

    /// The fitted screen and booth pairs of the currently occupied cinema.
    pub fn cinema_auditoriums(&self) -> Option<&[Auditorium]> {
        let interior = self.interior.as_ref()?;
        interior
            .halls
            .get_or_init(|| auditoriums(&interior.building))
            .as_deref()
    }

    pub fn player_level(&self) -> i8 {
        self.player_level
    }

    /// The cached interior at the player's current building, including single-storey plans.
    pub fn active_interior(&self) -> Option<&BuildingStoreys> {
        self.interior.as_ref().map(Interior::storeys)
    }

    /// Complete building already selected by movement or save restoration.
    pub fn active_building_plan(&self) -> Option<&BuildingPlan> {
        self.interior.as_ref().map(|interior| &interior.building)
    }

    /// Cached `v400 --non-grid-towns` building currently occupied by the player (ground or upper floor).
    pub fn active_non_grid_building(&self) -> Option<worldgen::regional::NonGridBuilding> {
        self.active_non_grid.as_ref().map(|(b, _)| *b)
    }

    /// Cached walkable interior fixtures for the currently occupied `v400` non-grid building.
    pub fn active_non_grid_fixtures(&self) -> Option<&worldgen::regional::NonGridInteriorFixtures> {
        self.active_non_grid.as_ref().map(|(_, fx)| fx)
    }

    /// True when the player currently occupies any indoor building (legacy grid `BuildingPlan`
    /// or `v400 --non-grid-towns` `NonGridBuilding`).
    pub fn is_indoors(&self) -> bool {
        self.active_building_plan().is_some() || self.active_non_grid_building().is_some()
    }

    pub(crate) fn non_grid_level_walkable(
        b: &worldgen::regional::NonGridBuilding,
        fx: &worldgen::regional::NonGridInteriorFixtures,
        pos: StoreyPosition,
    ) -> bool {
        let storeys = i8::try_from(b.storeys.max(fx.storey_count).max(1)).unwrap_or(1);
        if pos.level < 0 || pos.level >= storeys {
            return false;
        }
        if pos.point == fx.stair_tile || fx.interior_tiles.contains(&pos.point) {
            return true;
        }
        if pos.level == 0 && (pos.point == fx.door || pos.point == fx.entry) {
            return true;
        }
        fx.anchors
            .iter()
            .any(|a| a.level == pos.level && a.point == pos.point)
    }

    pub(super) fn resolve_non_grid_at(
        &self,
        point: Point,
    ) -> Option<(
        worldgen::regional::NonGridBuilding,
        worldgen::regional::NonGridInteriorFixtures,
    )> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if !region.features().non_grid_towns {
            return None;
        }
        let b = region.non_grid_building_at_door_or_interior(point)?;
        let fx = region.non_grid_interior_fixtures(b.id)?;
        Some((b, fx))
    }

    /// The private dwelling at the player's signed storey and square.
    /// Shared stairs and halls have no dwelling owner.
    pub fn occupied_dwelling(&self) -> Option<&worldgen::storeys::DwellingPlan> {
        self.active_building_plan()?.dwellings.iter().find(|unit| {
            unit.entrance.level == self.player_level
                && (unit.entrance.point == self.player
                    || unit.cells.binary_search(&self.player).is_ok())
        })
    }

    pub fn active_patient_rooms(&self) -> &[worldgen::storeys::DwellingPlan] {
        self.interior
            .as_ref()
            .filter(|i| i.building.kind == BuildingKind::Hospital)
            .map_or(&[], |i| {
                i.patient_rooms
                    .get_or_init(|| i.building.patient_rooms())
                    .as_slice()
            })
    }

    pub fn occupied_patient_room(&self) -> Option<&worldgen::storeys::DwellingPlan> {
        self.active_patient_rooms().iter().find(|r| {
            r.entrance.level == self.player_level
                && (r.entrance.point == self.player || r.cells.binary_search(&self.player).is_ok())
        })
    }

    /// The active interior when it has stairs to render or traverse.
    pub fn active_storeys(&self) -> Option<&BuildingStoreys> {
        self.active_interior()
            .filter(|plan| !plan.stairs.is_empty())
    }

    pub fn active_building_kind(&self) -> Option<BuildingKind> {
        self.active_building_plan().map(|building| building.kind)
    }

    /// The player occupies an outdoor maintenance deck reached by a signed stair.
    pub fn on_service_roof(&self) -> bool {
        self.generation_version() >= worldgen::regional::ROOF_SERVICE_REGION_GENERATOR_VERSION
            && self.active_building_plan().is_some_and(|building| {
                building.kind == BuildingKind::Apartment
                    && i8::try_from(building.storeys) == Ok(self.player_level)
                    && building
                        .resolved_storeys
                        .as_ref()
                        .is_some_and(|storeys| storeys.floor(self.player_level).is_some())
            })
    }

    pub fn stair_destination(&self, ascending: bool) -> Option<StoreyPosition> {
        if !self.activity.can_interact_with_world() {
            return None;
        }
        self.stair_destination_at(
            StoreyPosition {
                point: self.player,
                level: self.player_level,
            },
            ascending,
        )
    }

    /// Resolve a staircase landing for any actor (`agent`) using either the active interior,
    /// `interior_lru` / on-demand `interior_at`, or `v400` `NonGridBuilding` stair tiles.
    pub fn stair_destination_for(
        &self,
        agent: crate::agents::AgentId,
        ascending: bool,
    ) -> Option<StoreyPosition> {
        if self.is_active_protagonist(agent) {
            return self.stair_destination(ascending);
        }
        if !self.actor_activity_of(agent).can_interact_with_world() {
            return None;
        }
        let pos = self.agent_position(agent);
        self.stair_destination_at(pos, ascending)
    }

    fn stair_destination_at(&self, pos: StoreyPosition, ascending: bool) -> Option<StoreyPosition> {
        if let Some(plan) = self.active_storeys()
            && let Some(destination) = plan.stair_at(pos, ascending)
        {
            let walkable = if destination.level == 0 {
                self.ground_is_walkable(destination.point)
            } else {
                self.storey_is_walkable(plan, destination)
            };
            return (walkable && !self.resident_at(destination)).then_some(destination);
        }
        if let Some(bid) = self.effective_building_id_at(pos.point) {
            let cached_plan = self
                .interior_lru
                .peek(&bid)
                .map(Interior::storeys)
                .filter(|s| !s.stairs.is_empty());
            if let Some(plan) = cached_plan {
                if let Some(destination) = plan.stair_at(pos, ascending) {
                    let walkable = if destination.level == 0 {
                        self.ground_is_walkable(destination.point)
                    } else {
                        self.storey_is_walkable(plan, destination)
                    };
                    return (walkable && !self.resident_at(destination)).then_some(destination);
                }
            } else if let Some(temp_interior) = self.interior_at(pos) {
                let plan = temp_interior.storeys();
                if !plan.stairs.is_empty()
                    && let Some(destination) = plan.stair_at(pos, ascending)
                {
                    let walkable = if destination.level == 0 {
                        self.ground_is_walkable(destination.point)
                    } else {
                        self.storey_is_walkable(plan, destination)
                    };
                    return (walkable && !self.resident_at(destination)).then_some(destination);
                }
            }
        }
        let ng_owned;
        let (b, fx) = if let Some((b, fx)) = self.active_non_grid.as_ref()
            && pos.point == fx.stair_tile
        {
            (b, fx)
        } else {
            ng_owned = self.resolve_non_grid_at(pos.point)?;
            (&ng_owned.0, &ng_owned.1)
        };
        if pos.point != fx.stair_tile {
            return None;
        }
        let storeys = i8::try_from(b.storeys.max(fx.storey_count).max(1)).unwrap_or(1);
        let next_level = if ascending {
            pos.level.checked_add(1)?
        } else {
            pos.level.checked_sub(1)?
        };
        if next_level < 0 || next_level >= storeys {
            return None;
        }
        let destination = StoreyPosition {
            point: fx.stair_tile,
            level: next_level,
        };
        let walkable = if destination.level == 0 {
            self.ground_is_walkable(destination.point)
        } else {
            Self::non_grid_level_walkable(b, fx, destination)
        };
        (walkable && !self.resident_at(destination)).then_some(destination)
    }

    /// Use the staircase from its landing. Passing over the staircase in
    /// ordinary walking leaves the player on the current floor.
    pub fn use_stairs(&mut self, ascending: bool) -> bool {
        let Some(destination) = self.stair_destination(ascending) else {
            return false;
        };
        self.release_stretcher();
        self.player = destination.point;
        self.player_level = destination.level;
        self.update_hall_sight(true);
        self.sync_player_to_agent();
        true
    }

    /// Unified staircase traversal for both active protagonist and autonomous NPCs
    /// (works across `active_interior`, `interior_lru`, and `v400` `NonGridBuilding` stairs).
    pub fn use_stairs_for(&mut self, agent: crate::agents::AgentId, ascending: bool) -> bool {
        if self.is_active_protagonist(agent) {
            return self.use_stairs(ascending);
        }
        let Some(destination) = self.stair_destination_for(agent, ascending) else {
            return false;
        };
        let _ = self.release_stretcher_for(agent);
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = destination.point.x;
            km.pos_y = destination.point.y;
            km.level = destination.level;
            km.sub_x = 0;
            km.sub_y = 0;
            km.blocked_ticks = 0;
            return true;
        }
        false
    }

    /// Relocate the observer/player directly onto a valid indoor or outdoor storey position.
    pub fn teleport_to_storey(&mut self, position: StoreyPosition) -> bool {
        let moved = self.restore_position(position);
        if moved {
            self.update_hall_sight(true);
        }
        moved
    }

    pub(super) fn restore_position(&mut self, position: StoreyPosition) -> bool {
        if self.flying() {
            return false;
        }
        if position.level == 0 {
            if !self.ground_is_walkable(position.point) {
                // A lateral step can end within a chair row. Rebuild its hall
                // before validating the saved position, even on a cold load.
                let Some(interior) = self.interior_at(position) else {
                    return false;
                };
                if !interior
                    .halls
                    .get_or_init(|| auditoriums(&interior.building))
                    .as_ref()
                    .is_some_and(|halls| {
                        halls
                            .iter()
                            .any(|h| h.seats.binary_search(&position.point).is_ok())
                    })
                {
                    return false;
                }
                self.interior = Some(interior);
            }
            if matches!(
                self.activity,
                PlayerActivity::BedRest(_) | PlayerActivity::HomeActivity(_)
            ) {
                self.activity = PlayerActivity::Free;
            }
            self.player = position.point;
            self.player_level = 0;
            self.refresh_ground_interior();
            return true;
        }

        if let Some(interior) = self.take_or_build_interior(position) {
            if !self.storey_is_walkable(interior.storeys(), position) {
                return false;
            }
            if matches!(
                self.activity,
                PlayerActivity::BedRest(_) | PlayerActivity::HomeActivity(_)
            ) {
                self.activity = PlayerActivity::Free;
            }
            self.player = position.point;
            self.player_level = position.level;
            self.set_active_interior(Some(interior));
            self.active_non_grid = None;
            return true;
        }

        let Some((b, fx)) = self.resolve_non_grid_at(position.point) else {
            return false;
        };
        if !Self::non_grid_level_walkable(&b, &fx, position) {
            return false;
        }
        if matches!(
            self.activity,
            PlayerActivity::BedRest(_) | PlayerActivity::HomeActivity(_)
        ) {
            self.activity = PlayerActivity::Free;
        }
        self.player = position.point;
        self.player_level = position.level;
        self.set_active_interior(None);
        self.active_non_grid = Some((b, fx));
        true
    }

    pub(super) fn set_active_interior(&mut self, next: Option<Interior>) {
        if let Some(prev) = self.interior.take() {
            self.interior_lru.insert(prev.building.id, prev);
        }
        if next.is_some() {
            self.active_non_grid = None;
        }
        self.interior = next;
    }

    pub(super) fn take_or_build_interior(&mut self, position: StoreyPosition) -> Option<Interior> {
        let building_id = match self.worldgen() {
            WorldSource::Region(region) => {
                if let Some(station) = region.subway_station_on(position) {
                    Some(station.building.id)
                } else {
                    self.effective_building_id_at(position.point)
                }
            }
            WorldSource::Expedition(_) => {
                if position.level == 0 {
                    self.generator.building_id_at(position.point)
                } else {
                    None
                }
            }
        };
        if let Some(id) = building_id
            && let Some(cached) = self.interior_lru.take(&id)
        {
            return Some(cached);
        }
        self.interior_at(position)
    }

    pub(super) fn refresh_ground_interior(&mut self) {
        if self.interior.as_ref().is_some_and(|interior| {
            interior
                .storeys()
                .floor(0)
                .is_some_and(|floor| floor.cell(self.player).is_some())
        }) {
            self.active_non_grid = None;
            return;
        }
        let next = self.take_or_build_interior(StoreyPosition {
            point: self.player,
            level: 0,
        });
        self.set_active_interior(next);
        if self.interior.is_some() {
            self.active_non_grid = None;
            return;
        }
        let still_inside_cached = self.active_non_grid.as_ref().is_some_and(|(b, fx)| {
            Self::non_grid_level_walkable(
                b,
                fx,
                StoreyPosition {
                    point: self.player,
                    level: 0,
                },
            )
        });
        if !still_inside_cached {
            self.active_non_grid = self.resolve_non_grid_at(self.player);
        }
    }

    pub(super) fn interior_at(&self, position: StoreyPosition) -> Option<Interior> {
        let WorldSource::Region(region) = self.worldgen() else {
            if position.level != 0 {
                return None;
            }
            let id = self.generator.building_id_at(position.point)?;
            let building = self
                .buildings_in_chunk(id.chunk())
                .into_iter()
                .find(|p| p.id == id)?;
            return Some(Interior {
                building,
                legacy_storeys: OnceLock::new(),
                gallery_mill: OnceLock::new(),
                halls: OnceLock::new(),
                patient_rooms: OnceLock::new(),
                stock_floors: Default::default(),
                solid_ground_furnishings: false,
                shop_fixtures: None,
                shop_access: OnceLock::new(),
            });
        };
        let point = position.point;
        // An upper bedroom can sit above the adjacent home's kitchen. The saved XY alone
        // identifies the grade owner, so resolve the actual storey when restoring upstairs.
        let upper_owner = (position.level > 0
            && region.version() >= COMPACT_ATTACHED_REGION_GENERATOR_VERSION)
            .then(|| {
                region
                    .tract_compound_owner_on(point, position.level)
                    .or_else(|| {
                        region
                            .motel_building_on(point, position.level)
                            .map(|site| site.site.entrance)
                    })
                    .or_else(|| {
                        region
                            .hotel_building_on(point, position.level)
                            .map(|site| site.site.entrance)
                    })
                    .or_else(|| {
                        region
                            .hall_hotel_building_on(point, position.level)
                            .map(|site| site.site.entrance)
                    })
                    .or_else(|| {
                        region
                            .studio_building_on(point, position.level)
                            .map(|site| site.site.entrance)
                    })
                    .or_else(|| region.compact_owner_at(point, position.level))
                    .or_else(|| {
                        region.medical_campuses().iter().find_map(|campus| {
                            let building = campus.building();
                            building
                                .resolved_storeys
                                .as_deref()?
                                .floor(position.level)?
                                .cell(point)
                                .map(|_| building.id)
                        })
                    })
            })
            .flatten();
        // A gallery stair starts on exterior pavement. Its exact grade landings
        // and treads belong to this property even outside the reception footprint.
        let gallery_grade = (position.level == 0
            && region.version() >= worldgen::regional::GALLERY_MOTEL_REGION_GENERATOR_VERSION)
            .then(|| {
                let parcel = region.motel_parcel_at(point)?;
                let flights = &parcel.gallery()?.stairs;
                flights
                    .iter()
                    .any(|s| s.lower.point == point || s.treads.contains(&point))
                    .then_some(parcel.site.entrance)
            })
            .flatten()
            .filter(|&id| !self.is_suppressed_legacy_building_id(id));
        let building = if let Some(station) = region.subway_station_on(position) {
            station.building.clone()
        } else if let Some(id) = upper_owner.or(gallery_grade) {
            self.buildings_in_chunk(id.chunk())
                .into_iter()
                .find(|b| b.id == id)?
        } else {
            if self.base_tile(point).terrain != Terrain::Floor {
                return None;
            }
            self.buildings_in_chunk(point.chunk())
                .into_iter()
                .find(|b| {
                    b.tiles.contains(&point) && !self.is_suppressed_legacy_building_id(b.id)
                })?
        };
        let shop_fixtures = (self.generation_version() >= SHOP_ACCESS_REGION_GENERATOR_VERSION
            && building.kind == BuildingKind::Shop
            && building.resolved_storeys.is_some())
        .then(|| building.props.iter().map(|prop| prop.point).collect());
        Some(Interior {
            shop_access: OnceLock::new(),
            solid_ground_furnishings: building.detached_family.is_some()
                || building.storefront.is_some()
                || matches!(
                    building.kind,
                    BuildingKind::Civic | BuildingKind::Motel | BuildingKind::Hotel
                )
                || self.employment_estate_at(building.id).is_some()
                || self.settlement_tract_at(building.id).is_some()
                || matches!(self.worldgen(), WorldSource::Region(region)
                    if region.compound_for_building(building.id).is_some())
                || self.urban_district_at(building.id).is_some()
                || self.fringe_site_at(building.id).is_some()
                || self.industrial_site_at(building.id).is_some()
                || matches!(building.kind, BuildingKind::House | BuildingKind::Apartment)
                    && matches!(self.worldgen(), WorldSource::Region(region)
                        if region.studio_building_at(building.id).is_some()
                            || region.housing_mix_building_at(building.id).is_some()
                            || region.attached_bay_at(building.id).is_some()),
            building,
            legacy_storeys: OnceLock::new(),
            gallery_mill: OnceLock::new(),
            halls: OnceLock::new(),
            patient_rooms: OnceLock::new(),
            stock_floors: Default::default(),
            shop_fixtures,
        })
    }

    pub(super) fn ground_detail_blocks(&self, point: Point) -> bool {
        if let Some(interior) = &self.interior
            && let Some(ground) = interior.storeys().floor(0)
            && let Some(cell) = ground.cell(point)
        {
            return cell == FloorCellKind::Opening
                || matches!(self.worldgen(), WorldSource::Region(region)
                    if region.feed_mill_at(point).is_some_and(|(site, tile)| site.id == interior.building.id && tile.blocks())
                        || region.livestock_farm_at(point).is_some_and(|(site, tile)| site.id == interior.building.id && tile.blocks()))
                || interior.storeys().domestic_blocks_at(0, point)
                || (interior.building.kind == BuildingKind::Hotel
                    && self
                        .hotel_escalator(interior.building.id)
                        .is_some_and(|layout| layout.run_at(point).is_some()))
                || interior
                    .shop_fixtures
                    .as_ref()
                    .is_some_and(|fixtures| fixtures.contains(&point))
                || (interior.building.kind == BuildingKind::Hospital
                    && matches!(self.worldgen(), WorldSource::Region(region)
                        if region.medical_exam_fixture_at(StoreyPosition { point, level: 0 }).is_some()))
                || ground.props.iter().any(|prop| {
                    let archived_front_lobby_shop = interior.building.kind == BuildingKind::Shop
                        && self.generation_version() < SHOP_ACCESS_REGION_GENERATOR_VERSION;
                    prop.point == point
                        && !self.passable_gallery_fixture(interior.building.id, 0, prop.role)
                        && (interior.solid_ground_furnishings
                            || (!archived_front_lobby_shop && is_solid_prop_role(prop.role)))
                })
                || (self.generation_version()
                    >= FITTED_WORKSHOP_EQUIPMENT_REGION_GENERATOR_VERSION
                    && interior.building.kind == BuildingKind::Workshop
                    && ground
                        .props
                        .iter()
                        .any(|p| p.point == point && p.role == worldgen::PropRole::MachineFrame)
                    && matches!(self.worldgen(), WorldSource::Region(region)
                        if region.has_fitted_workshop_at(interior.building.id)))
                || interior
                    .building
                    .kitchen_runs(0)
                    .iter()
                    .flat_map(|run| &run.modules)
                    .any(|slot| slot.point == point);
        }
        matches!(self.worldgen(), WorldSource::Region(region) if region.ground_detail_blocks_at(point))
    }

    /// An ordinary crossing is blocked from either side of a steel guard.
    /// The aligned stair approach has no guard even though its neighboring air
    /// square cannot be stood on without engaging the flight.
    /// Prevent stepping perpendicularly across an active storey's stair-flight treads (G5),
    /// while leaving lower/upper landings and aligned longitudinal transitions open.
    pub fn stair_side_blocks(&self, from: Point, to: Point) -> bool {
        if !crate::cardinal_neighbors(from, to) {
            return false;
        }
        let Some(interior) = self.active_interior() else {
            return false;
        };
        let level = self.player_level;
        let dx = to.x - from.x;
        let dy = to.y - from.y;
        let floor = interior.floor(level);
        if floor.is_some_and(|f| {
            f.edges.iter().any(|e| {
                matches!(e.kind, FloorEdgeKind::Door { .. })
                    && ((e.a == from && e.b == to) || (e.a == to && e.b == from))
            })
        }) {
            return false;
        }
        interior.stairs.iter().any(|flight| {
            if flight.lower.level != level {
                return false;
            }
            if !flight.treads.contains(&from) && !flight.treads.contains(&to) {
                return false;
            }
            let ax = (flight.treads[0].x - flight.lower.point.x).signum();
            let ay = (flight.treads[0].y - flight.lower.point.y).signum();
            dx * ay - dy * ax != 0
        })
    }

    pub fn mill_guard_between(&self, from: Point, to: Point) -> bool {
        let level = self.player_level();
        if !(1..=2).contains(&level) || !crate::cardinal_neighbors(from, to) {
            return false;
        }
        let Some(gallery) = self
            .active_mill_gallery_site()
            .and_then(|site| site.mill_gallery())
        else {
            return false;
        };
        let side = |point| StoreyPosition { point, level };
        let a = side(from);
        let b = side(to);
        let (floor, air) = match (gallery.supports(a), gallery.supports(b)) {
            (true, false) => (a, b),
            (false, true) => (b, a),
            _ => return false,
        };
        gallery.rail_neighbors(floor).any(|p| p == air.point)
    }

    // The plastic chairs on the steel viewing deck have no solid tile or directional
    // collision. Steel racks and work tables occupy their entire floor footprint.
    pub(super) fn passable_gallery_fixture(
        &self,
        building: Point,
        level: i8,
        role: worldgen::PropRole,
    ) -> bool {
        level == 1
            && role == worldgen::PropRole::Chair
            && self.generation_version()
                >= worldgen::regional::MILL_GALLERY_REGION_GENERATOR_VERSION
            && self
                .industrial_site_at(building)
                .is_some_and(|site| site.id == building && site.mill_gallery().is_some())
    }

    pub(super) fn storey_is_walkable(&self, plan: &BuildingStoreys, at: StoreyPosition) -> bool {
        plan.floor(at.level).is_some_and(|floor| {
            let access = match floor.cell(at.point) {
                Some(FloorCellKind::Room(_)) => true,
                Some(FloorCellKind::Door) => self.door_open_at(at),
                _ => false,
            };
            access
                && !self.subway_blocks_walk(at)
                && !plan.domestic_blocks_at(at.level, at.point)
                && floor.props.iter().all(|prop| {
                    prop.point != at.point
                        || self.passable_gallery_fixture(plan.id, at.level, prop.role)
                })
        })
    }

    pub(super) fn storey_door(&self, plan: &BuildingStoreys, at: StoreyPosition) -> bool {
        at.level != 0
            && plan.floor(at.level).and_then(|floor| floor.cell(at.point))
                == Some(FloorCellKind::Door)
    }

    pub(super) fn valid_storey_door(&self, at: StoreyPosition) -> bool {
        at.point.in_bounds()
            && at.level != 0
            && (self.valid_edge_anchor(at)
                || self
                    .interior_at(at)
                    .is_some_and(|interior| self.storey_door(interior.storeys(), at)))
    }

    pub(super) fn valid_edge_anchor(&self, at: StoreyPosition) -> bool {
        if !at.point.in_bounds()
            || self.generation_version() < COMPACT_ATTACHED_REGION_GENERATOR_VERSION
        {
            return false;
        }
        let adjacent = [(-1, 0), (1, 0), (0, -1), (0, 1)]
            .into_iter()
            .any(|(dx, dy)| {
                let next = Point::new(at.point.x + dx, at.point.y + dy);
                matches!(self.floor_edge(at.point,next,at.level).map(|e| e.kind),
                Some(FloorEdgeKind::Door {anchor}) if anchor == at.point)
            });
        // A cold save validates door edits before it selects the player's interior.
        adjacent
            || (self.generation_version()
                >= worldgen::regional::RESIDENTIAL_SUITE_SUBDIVISION_REGION_GENERATOR_VERSION
                && self.interior_at(at).is_some_and(|interior| {
                    let hall_door = at.level == 1
                        && matches!(self.worldgen(), WorldSource::Region(region)
                            if region.neighborhood_hall(interior.building.id).is_some())
                        && interior.storeys().floor(at.level).is_some_and(|floor| {
                            floor.edges.iter().any(|edge| {
                                matches!(edge.kind, FloorEdgeKind::Door { anchor } if anchor == at.point)
                            })
                        });
                    hall_door || interior
                        .building
                        .domestic_rooms(at.level)
                        .iter()
                        .filter_map(|room| room.bedroom.as_ref()?.subdivision.as_ref())
                        .any(|fit| fit.doors.iter().any(|door| door.anchor == at.point))
                }))
    }
}

pub(super) fn is_solid_prop_role(role: worldgen::PropRole) -> bool {
    use worldgen::PropRole;
    matches!(
        role,
        PropRole::Cot
            | PropRole::BedFoot
            | PropRole::Table
            | PropRole::Shelf
            | PropRole::Counter
            | PropRole::MachineFrame
            | PropRole::DepositBox
            | PropRole::TextileMachine
            | PropRole::WoodMachine
            | PropRole::FoodMachine
            | PropRole::MetalMachine
            | PropRole::CinemaScreen
            | PropRole::FilmProjector
            | PropRole::PottedFicus
            | PropRole::LitterBin
            | PropRole::Lamp
    )
}
