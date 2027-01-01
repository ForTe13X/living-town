//! Chunk-local visual assemblies built from semantic terrain and building plans.
use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    gltf::GltfAssetLabel,
    light::NotShadowCaster,
    math::Affine3A,
    mesh::{Indices, PrimitiveTopology},
    picking::mesh_picking::ray_cast::{Backfaces, ray_aabb_intersection_3d, ray_mesh_intersection},
    prelude::*,
    world_serialization::{WorldAsset, WorldInstanceReady},
};
use sandbox_world::{Sandbox, WorldSource};
pub(in crate::assembly_view) use std::f32::consts::FRAC_PI_2;
use std::{collections::HashSet, sync::Arc};
pub(in crate::assembly_view) use worldgen::Point;
use worldgen::regional::{RegionalWorld, TerrainSurface};
use worldgen::{
    BuildingKind, BuildingPlan, CHUNK_SIZE, ChunkCoord, Feature, FringeSite, IndustrialSite,
    PropRole, RoomKind, Terrain, Tile,
    regional::{BridgeSpan, ShopAccess},
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

use super::scene_kit::{Kit, Role, Style, Variant};

mod admissions;
pub(crate) mod airport;
pub(crate) mod airport_coach;
pub(crate) mod airport_link;
pub(crate) mod airport_passenger_hall;
pub(crate) mod airport_traveler;
mod apartment_commons;
mod apartment_setback;
mod approach_curve;
mod arterial;
mod assets;
mod attached;
mod batch;
mod bridges;
mod campus_shell;
mod canopy;
pub(crate) mod carton_works;
mod cellar;
pub(crate) use cellar::parcel_pad_y;
mod chunk;
mod citadel;
mod civic;
mod civic_interiors;
pub(crate) mod cladding;
pub(crate) mod clinical;
mod commercial_entry;
mod compact;
mod compound_grocery;
mod construction_yard;
mod corner_commons;
mod county_edges;
mod courts;
pub mod crowd;
pub use compound_grocery::grocery_clerk::LegacyClerkBody;
pub use inhabited::{CharacterAssetPool, MAX_CHARACTER_ARCHETYPES};
pub(crate) mod alpine_sanctuary;
pub mod ambient_vfx;
pub(crate) mod biopic_setpieces;
pub mod cloth_sim;
pub mod continuum_field;
pub(crate) mod curtains;
mod design;
mod detached;
pub mod distant_lod;
pub(crate) mod dressing;
mod emergency;
mod estate;
mod facade;
mod farm_garden;
mod farm_work_court;
pub(crate) mod feed_mill;
mod fenestration;
pub(crate) mod ferry;
mod fittings;
pub(crate) use fittings::bedding::{BedMotion, bed_motion, sleep_phase};
pub(crate) use fittings::contact::{BodyContact, body_contact, body_contact_for};
pub(crate) use fittings::cook::MealContact;
pub(crate) use fittings::eating::{Eating, eating_for};
pub(crate) use fittings::models::preview_fittings;
pub(crate) use fittings::operation::{StationPose, StationTask, station_pose, station_pose_for};
mod foreground;
pub mod forest_aggregate;
mod fringe;
mod frontage;
mod frontage_operations;
mod gallery_house;
pub(crate) mod grain_elevator;
pub(crate) mod grocery_section;
pub mod ground_mist;
mod highstreet_entry;
mod highstreet_facade;
pub(crate) mod hospital_lift;
pub(crate) mod hotel;
pub(crate) mod hotel_escalator;
mod house_finish;
mod industrial_racks;
mod industry;
pub(crate) mod inhabited;
pub(crate) mod interior_light;
mod landscape;
pub(crate) mod laundry;
pub(crate) mod library_print;
pub mod livestock_farm;
pub(crate) mod market_pavilion;
mod market_porter;
pub(crate) mod market_receiving;
pub(crate) mod megaprojects;
mod mesh_lod;
mod modular_venues;
mod motel;
mod neighborhood_hall;
pub(crate) mod non_grid;
pub(crate) use fittings::water::Water as TownWater;
pub(crate) use non_grid::interior::drives::Drive as TownDrive;
pub(crate) use non_grid::interior::projection::Projection as TownProjection;
pub(crate) type TownCourse = fittings::live::Live<fittings::cook::Cooking>;
pub use non_grid::{
    ActiveNonGridInterior, ActiveNonGridInteriorRoot, NON_GRID_WALL_THICKNESS_M,
    NonGridInteriorKey, NonGridShellPiece, effective_crop_day_of_year, non_grid_floor_y,
    non_grid_storey_height, set_crop_day_of_year_override,
};
mod grove;
mod nts_micro;
mod occlusion;
pub(crate) mod oilseed_press;
pub(crate) mod outdoor_worktop;
pub(crate) mod outdoors;
pub(crate) mod parking;
pub(crate) mod postal;
mod pottery;
pub(crate) mod preserves_market;
pub(crate) mod proc_interior;
pub(crate) mod public_venue;
pub mod quality;
mod r2_props;
pub(crate) mod rail;
mod residential_front_gardens;
pub(crate) mod residential_suite;
mod residential_walk;
mod retail_front;
mod retail_reserve;
mod retail_sales;
mod river_street_ends;
mod roof;
mod roof_service;
mod room_floors;
mod row_edges;
pub(crate) mod rue_de_seine;
mod shop_merchandise;
pub(crate) mod shop_service;
pub(crate) mod signage;
mod site_frontage;
pub(crate) mod sku_atlas;
#[cfg(feature = "solari")]
pub mod solari;
pub(crate) mod stairwell;
mod storefront;
mod storeys;
mod studio;
pub(crate) mod substrate;
pub mod subway;
pub(crate) mod subway_transfer;
pub(crate) mod surface_rail;
pub(crate) mod surfaces;
mod sward;
mod third_places;
mod tower;
mod tract;
mod tract_trade;
pub(crate) mod transit;
mod twin_cinema_front;
pub(crate) mod upper_windows;
pub(crate) mod vegetation_cost;
mod vocational;
pub(crate) mod weathering;
mod wildlife_models;
mod work_block;
mod workshop_equipment;
mod workshop_front;
pub(crate) mod workshop_section;

pub(crate) use assets::ChunkBuildConfig;
#[allow(unused_imports)]
pub(in crate::assembly_view) use assets::{
    ImportedFixture, ModelPlacement, append_static_fixture, attach_imports, fixture, fixture_mesh,
    fixture_role, spawn_fixture, tree,
};
pub use assets::{ImportedProp, ProceduralProp, ViewAssets};
pub(in crate::assembly_view) use batch::{Batch, Tint, color, mix_color, unit, visual_sample};
pub(crate) use canopy::{OrchardTrees, orchard_model};
pub(crate) use cellar::CellarGrade;
pub use chunk::draw_chunk;
pub(crate) use chunk::tile_inside_non_grid_footprint as point_inside_non_grid;
pub(crate) use chunk::{BuiltChunk, CurbsideLampAnchor, build_chunk_cpu, commit_built_chunk};
pub(in crate::assembly_view) use chunk::{ChunkGeometry, loam_tint, pavement_fascia};
pub(crate) use compound_grocery::delivery::sync as sync_grocery_delivery;
pub(crate) use design::school as design_school;
pub(crate) use dressing::upper_home::wall_shelf_grip;
pub(crate) use emergency::sync_roof as sync_emergency_roof;
pub(crate) use facade::face_exterior_detail;
#[allow(unused_imports)]
pub(in crate::assembly_view) use facade::{
    BuildingGeometry, Entry, ExteriorDetailFacing, ExteriorLevels, FacadeFace, FacadeOutput,
    FacadeShape, RegionalFacade, cutaway_partition, exterior_faces, fitted_apartment_facade,
    mark_cutaway, partition_door_face, supply, tile_foundation, wall_tile,
};
pub(in crate::assembly_view) use fenestration::{Opening, Sash};
pub(crate) use foreground::{ForegroundCutaway, solve_foreground};
#[cfg_attr(not(feature = "demos"), allow(unused_imports))]
pub(crate) use hotel::perception::HallSight;
#[cfg_attr(not(feature = "demos"), allow(unused_imports))]
pub(crate) use hotel::windows::{HallPane, sync as sync_hall_windows};
pub(crate) use hotel::{HotelCutaway, HotelLayout};
pub(in crate::assembly_view) use inhabited::stock::Furnishings;
#[cfg_attr(not(feature = "demos"), allow(unused_imports))]
pub(crate) use motel::{active_section as motel_section, shadows as motel_shadows};
mod site_footprints;
pub(in crate::assembly_view) use occlusion::exterior_blocks_actor;
#[cfg(test)]
pub(in crate::assembly_view) use occlusion::orthographic_occlusion_view;
pub use occlusion::{
    Cutaway, CutawayEpoch, OcclusionCue, OcclusionViewer, PartyWall, RegionalOccluder,
};
pub(crate) use occlusion::{spawn_occlusion_cue, update_occlusion_cue};
pub(crate) use retail_front::sight::{Sight as RetailSight, sync as sync_retail_sight};
pub(in crate::assembly_view) use roof::{RoofProfile, chimney_stack, chimney_tile, low_wall};
pub(crate) use site_footprints::SiteFootprints;
pub(crate) use storeys::{StoreyView, draw_active_storey, storey_elevation};
pub(crate) use studio::StudioDoors;
pub(in crate::assembly_view) use surfaces::Surface;
pub(crate) use work_block::cart::sync as sync_works_carts;
pub(crate) use work_block::loading::sync as sync_works_loading;
pub(crate) use worldgen::regional::ShopGoods;

pub(crate) const FLOOR: f32 = 0.045;
/// Top of the indoor floor finish, relative to the building pad.
pub(crate) const FINISHED_FLOOR: f32 = FLOOR + room_floors::FINISH_HEIGHT;
pub(crate) const PAVEMENT_HEIGHT: f32 = 0.065;
const BRIDGE_DECK: f32 = 0.15;
pub(in crate::assembly_view) const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Lod {
    Near,
    Mid,
    Far,
}

pub(crate) fn shelf_grip(
    world: &Sandbox,
    before: &sandbox_world::stock::StockContainer,
    item: sandbox_world::stock::ItemKind,
) -> Option<Vec3> {
    preserves_market::grip(world, before, item)
        .or_else(|| dressing::home_worktop_grip(world, before, item))
        .or_else(|| dressing::bedroom::grip(world, before, item))
        .or_else(|| compound_grocery::grip(world, before, item))
        .or_else(|| tract_trade::shelf_grip(world, before, item))
        .or_else(|| pottery::shelf_grip(world, before, item))
        .or_else(|| outdoor_worktop::grip(world, before, item))
}

pub fn ground(point: Point) -> Vec3 {
    Vec3::new(point.x as f32, 0.0, point.y as f32)
}

/// World-to-render-local ground offset performing signed `i32` subtraction before `f32`
/// conversion so sub-millimetre precision holds across the full `±300 km` regional domain.
#[inline]
pub fn ground_rel(pt: Point, origin: Point) -> Vec3 {
    Vec3::new(
        pt.x.saturating_sub(origin.x) as f32,
        0.0,
        pt.y.saturating_sub(origin.y) as f32,
    )
}

pub(crate) const MAX_COASTAL_RELIEF: f32 = RegionalWorld::MAX_COASTAL_RELIEF;

#[inline]
pub(crate) fn terrain_surface_y(surface: &TerrainSurface, x: f32, z: f32) -> f32 {
    surface.elevation_m(x, z)
}
pub fn terrain_active(world: &Sandbox, at: Point) -> bool {
    matches!(world.worldgen(), WorldSource::Region(region)
        if region.features().pcg_v2
            || region.may_have_coastal_relief(at, CHUNK_SIZE + 2)
            || region.may_have_inland_relief(at.chunk()))
}

pub fn terrain_y(world: &Sandbox, origin: Point, x: f32, z: f32) -> f32 {
    let WorldSource::Region(region) = world.worldgen() else {
        return 0.0;
    };
    region.terrain_y_at(
        f64::from(origin.x) + f64::from(x),
        f64::from(origin.y) + f64::from(z),
    )
}
#[derive(Resource, Default)]
pub struct ActiveStoreyView {
    pub scene: Option<(StoreySceneKey, Entity)>,
    pub render_origin: Option<Point>,
    pub opened: std::collections::BTreeSet<StoreyPosition>,
    pub pad_y: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct StoreySceneKey {
    pub view_sign: Point,
    pub seed: u64,
    pub version: u32,
    pub building: Point,
    pub level: i8,
    pub hotel_light_restore_epoch: u64,
    pub fringe_doors: [bool; 2],
    pub shop_doors: [bool; 2],
    pub apartment_grade_door_open: bool,
    pub flat_room: Option<(RoomKind, Point)>,
    pub gallery_unit: Option<Point>,
    pub clinical_view: Option<(Point, Point)>,
    pub open_door_from_hall: Option<Point>,
    pub estate_doors: [bool; 2],
    pub tract_door_open: bool,
    pub attached_doors: [bool; 2],
    pub(crate) hotel: Option<(HotelLayout, HotelCutaway)>,
}

pub(crate) fn on_open_shop_stair(world: &Sandbox) -> bool {
    world.player_level() > 0
        && world
            .active_shop_access()
            .is_some_and(|a| a.is_exterior_stair_cell(world.player(), world.player_level()))
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct VehicleCutawayRoof(pub sandbox_world::VehicleCutawayKind);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct VehicleCutawayLight(pub sandbox_world::VehicleCutawayKind);

/// Specific vehicle instance identity so cutaway roof hiding and interior lights
/// affect ONLY the actually boarded/inspected vehicle rather than neighboring vehicles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VehicleCutawayTarget {
    LocalBus(Point),
    AirportLink(Point),
    AirportCoach(Point),
    Car(Option<u32>),
    Rv(Option<u32>),
    RvBay(Point),
    SurfaceRail(Point),
    Ferry(Point),
    Subway,
    Airplane,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct VehicleCutawayOwner(pub VehicleCutawayTarget);

pub(crate) fn active_vehicle_cutaway_target(world: &Sandbox) -> Option<VehicleCutawayTarget> {
    if let Some(id) = world.riding_bus() {
        return Some(VehicleCutawayTarget::LocalBus(id));
    }
    if let Some(id) = world.riding_airport_link() {
        return Some(VehicleCutawayTarget::AirportLink(id));
    }
    if let Some(id) = world.riding_airport_coach() {
        return Some(VehicleCutawayTarget::AirportCoach(id));
    }
    if let Some(line) = world.riding_surface_rail() {
        return Some(VehicleCutawayTarget::SurfaceRail(line));
    }
    if let Some(route) = world.riding_ferry() {
        return Some(VehicleCutawayTarget::Ferry(route));
    }
    if let Some(driven) = world.driven_vehicle() {
        return match driven.kind {
            sandbox_world::nav::VehicleKind::Car => {
                Some(VehicleCutawayTarget::Car(Some(driven.vehicle_id)))
            }
            sandbox_world::nav::VehicleKind::Rv => {
                Some(VehicleCutawayTarget::Rv(Some(driven.vehicle_id)))
            }
            _ => None,
        };
    }
    if let Some(vid) = world.active_car() {
        return Some(VehicleCutawayTarget::Car(Some(vid)));
    }
    if let Some(vid) = world.active_rv() {
        return Some(VehicleCutawayTarget::Rv(Some(vid)));
    }
    let kind = world.vehicle_cutaway_target()?;
    match kind {
        sandbox_world::VehicleCutawayKind::Bus => {
            let player = world.player();
            if let WorldSource::Region(region) = world.worldgen() {
                if let Some(line) = region
                    .bus_loops()
                    .min_by_key(|line| line.id.x.abs_diff(player.x) + line.id.y.abs_diff(player.y))
                {
                    return Some(VehicleCutawayTarget::LocalBus(line.id));
                }
                if let Some(link) = region
                    .airport_links()
                    .min_by_key(|link| link.id.x.abs_diff(player.x) + link.id.y.abs_diff(player.y))
                {
                    return Some(VehicleCutawayTarget::AirportLink(link.id));
                }
                if let Some(coach) = region
                    .airport_coach_circuits()
                    .min_by_key(|c| c.airport.x.abs_diff(player.x) + c.airport.y.abs_diff(player.y))
                {
                    return Some(VehicleCutawayTarget::AirportCoach(coach.airport));
                }
            }
            None
        }
        sandbox_world::VehicleCutawayKind::Car => {
            Some(VehicleCutawayTarget::Car(world.active_car()))
        }
        sandbox_world::VehicleCutawayKind::Rv => Some(VehicleCutawayTarget::Rv(world.active_rv())),
        sandbox_world::VehicleCutawayKind::SurfaceRail => {
            surface_rail::active_line(world).map(VehicleCutawayTarget::SurfaceRail)
        }
        sandbox_world::VehicleCutawayKind::Ferry => {
            ferry::active_route(world).map(VehicleCutawayTarget::Ferry)
        }
        sandbox_world::VehicleCutawayKind::Subway => Some(VehicleCutawayTarget::Subway),
        sandbox_world::VehicleCutawayKind::Airplane => Some(VehicleCutawayTarget::Airplane),
    }
}

#[inline]
pub(crate) fn cutaway_matches(
    active_kind: Option<sandbox_world::VehicleCutawayKind>,
    active_target: Option<VehicleCutawayTarget>,
    kind: sandbox_world::VehicleCutawayKind,
    owner: Option<VehicleCutawayOwner>,
) -> bool {
    if active_kind != Some(kind) {
        return false;
    }
    match owner {
        Some(VehicleCutawayOwner(owned)) => active_target == Some(owned),
        None => true,
    }
}

/// Whether a vehicle roof should be hidden for interior cutaway inspection.
///
/// Only top-down `CameraMode::Orthographic` interior cutaway mode hides the boarded vehicle's
/// roof. In exterior `CameraMode::ArchVizPerspective` follow-cam (or when `force_exterior` or
/// `door_transfer` is active), roofs remain `Visibility::Inherited` so driven cars and RVs
/// render as closed exterior vehicles with roof, pillars, and cabin glass intact.
#[inline]
pub(crate) fn should_hide_vehicle_cutaway_roof(
    camera_mode: crate::CameraMode,
    force_exterior: bool,
    transferring: bool,
    active_kind: Option<sandbox_world::VehicleCutawayKind>,
    active_target: Option<VehicleCutawayTarget>,
    kind: sandbox_world::VehicleCutawayKind,
    owner: Option<VehicleCutawayOwner>,
) -> bool {
    if camera_mode == crate::CameraMode::ArchVizPerspective || force_exterior || transferring {
        return false;
    }
    cutaway_matches(active_kind, active_target, kind, owner)
}

pub(crate) fn update_vehicle_cutaways(
    expedition: Res<crate::Expedition>,
    mut roofs: Query<(
        &VehicleCutawayRoof,
        Option<&VehicleCutawayOwner>,
        &mut Visibility,
    )>,
    mut lights: Query<
        (
            &VehicleCutawayLight,
            Option<&VehicleCutawayOwner>,
            &mut PointLight,
        ),
        Without<VehicleCutawayRoof>,
    >,
) {
    let target_kind = expedition.world.vehicle_cutaway_target();
    let target_owner = active_vehicle_cutaway_target(&expedition.world);
    let transferring = expedition.door_transfer.is_some();
    for (roof, owner, mut vis) in &mut roofs {
        let hide = should_hide_vehicle_cutaway_roof(
            expedition.camera_mode,
            expedition.force_exterior,
            transferring,
            target_kind,
            target_owner,
            roof.0,
            owner.copied(),
        );
        vis.set_if_neq(if hide {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
    for (light_tag, owner, mut light) in &mut lights {
        let active = should_hide_vehicle_cutaway_roof(
            expedition.camera_mode,
            expedition.force_exterior,
            false,
            target_kind,
            target_owner,
            light_tag.0,
            owner.copied(),
        );
        let desired = if active {
            match light_tag.0 {
                sandbox_world::VehicleCutawayKind::Car => 2_200.0,
                sandbox_world::VehicleCutawayKind::Rv => 5_500.0,
                sandbox_world::VehicleCutawayKind::Bus => 8_500.0,
                sandbox_world::VehicleCutawayKind::Subway => 4_500.0,
                sandbox_world::VehicleCutawayKind::SurfaceRail => 8_000.0,
                sandbox_world::VehicleCutawayKind::Airplane => 7_500.0,
                sandbox_world::VehicleCutawayKind::Ferry => 7_000.0,
            }
        } else {
            0.0
        };
        if (light.intensity - desired).abs() > 1.0 {
            light.intensity = desired;
        }
    }
}

/// Vehicle class emitted into [`LiveMovingVehicles`] for spatial Doppler passby audio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MovingVehicleKind {
    LocalBus,
    AirportShuttle,
    RegionalCoach,
    SurfaceRail,
    Ferry,
    PlayerCar,
    PlayerRv,
    PlayerBicycle,
}

/// Live world-space pose and measured velocity of an active visible vehicle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveMovingVehicle {
    pub id: u64,
    pub kind: MovingVehicleKind,
    pub world_pos: Vec3,
    pub render_pos: Vec3,
    pub velocity_mps: Vec3,
    pub speed_mps: f32,
    pub player_aboard: bool,
}

/// Per-frame snapshot of live moving vehicles near the player for spatial Doppler passbys.
#[derive(Resource, Default, Clone, Debug)]
pub struct LiveMovingVehicles {
    pub vehicles: Vec<LiveMovingVehicle>,
}

impl LiveMovingVehicles {
    /// Nearest moving vehicle the player is NOT riding, within `max_dist_m` and at least `min_speed_mps`.
    pub fn nearest_moving(
        &self,
        ear_render_pos: Vec3,
        max_dist_m: f32,
        min_speed_mps: f32,
    ) -> Option<&LiveMovingVehicle> {
        let max_d2 = max_dist_m * max_dist_m;
        self.vehicles
            .iter()
            .filter(|v| !v.player_aboard && v.speed_mps >= min_speed_mps)
            .filter_map(|v| {
                let d2 = v.render_pos.distance_squared(ear_render_pos);
                (d2 <= max_d2).then_some((d2, v))
            })
            .min_by(|(a, _), (b, _)| a.total_cmp(b))
            .map(|(_, v)| v)
    }
}

fn vehicle_telemetry_id(tag: u64, pt: Point) -> u64 {
    (tag << 56)
        ^ (((pt.x as i64 as u64) & 0x0FFF_FFFF) << 28)
        ^ ((pt.y as i64 as u64) & 0x0FFF_FFFF)
}

pub(crate) fn sync_live_moving_vehicles(
    expedition: Res<crate::Expedition>,
    time: Res<Time>,
    mut telemetry: ResMut<LiveMovingVehicles>,
    mut prev_positions: Local<std::collections::HashMap<u64, bevy::math::DVec3>>,
) {
    const TELEMETRY_RANGE_M: u32 = 96;
    let world = &expedition.world;
    let origin = expedition.render_origin;
    let player = world.player();
    let dt = time.delta_secs();
    telemetry.vehicles.clear();
    let mut next_prev = std::collections::HashMap::new();

    let ground_position = |[x, z]: [f32; 2], offset: f32| {
        let (dx, dz) = (x - origin.x as f32, z - origin.y as f32);
        let y = match world.worldgen() {
            WorldSource::Region(r) if r.features().pcg_v2 => {
                let (wx, wz) = (f64::from(x), f64::from(z));
                r.ground_patch(
                    worldgen::regional::contact_chunk(wx, wz),
                    world.pinned_legacy_building(),
                )
                .surface_y(wx, wz, offset)
            }
            _ => terrain_y(world, origin, dx, dz) + offset,
        };
        Vec3::new(dx, y, dz)
    };

    let mut push_vehicle =
        |id: u64, kind: MovingVehicleKind, render_pos: Vec3, player_aboard: bool| {
            let precise = render_pos.as_dvec3()
                + bevy::math::DVec3::new(f64::from(origin.x), 0., f64::from(origin.y));
            let world_pos = precise.as_vec3();
            let velocity_mps = if let Some(&prev) = prev_positions.get(&id)
                && dt > 1e-4
            {
                let raw = (precise - prev).as_vec3() / dt;
                let spd = raw.length();
                if spd > 45.0 { Vec3::ZERO } else { raw }
            } else {
                Vec3::ZERO
            };
            let speed_mps = velocity_mps.length();
            next_prev.insert(id, precise);
            telemetry.vehicles.push(LiveMovingVehicle {
                id,
                kind,
                world_pos,
                render_pos,
                velocity_mps,
                speed_mps,
                player_aboard,
            });
        };

    if let WorldSource::Region(region) = world.worldgen() {
        for line in region.bus_loops() {
            if let Some(pose) = world.bus_pose(line.id)
                && (pose.anchor.x.abs_diff(player.x) + pose.anchor.y.abs_diff(player.y)
                    <= TELEMETRY_RANGE_M
                    || world.riding_bus() == Some(line.id))
            {
                push_vehicle(
                    vehicle_telemetry_id(1, line.id),
                    MovingVehicleKind::LocalBus,
                    ground_position(pose.position, 0.),
                    world.riding_bus() == Some(line.id),
                );
            }
        }
        for link in region.airport_links() {
            if let Some(pose) = world.airport_link_pose(link.id)
                && (pose.anchor.x.abs_diff(player.x) + pose.anchor.y.abs_diff(player.y)
                    <= TELEMETRY_RANGE_M
                    || world.riding_airport_link() == Some(link.id))
            {
                push_vehicle(
                    vehicle_telemetry_id(2, link.id),
                    MovingVehicleKind::AirportShuttle,
                    ground_position(pose.position, 0.),
                    world.riding_airport_link() == Some(link.id),
                );
            }
        }
        for coach in region.airport_coach_circuits() {
            if let Some(pose) = world.airport_coach_pose(coach.airport)
                && (pose.anchor.x.abs_diff(player.x) + pose.anchor.y.abs_diff(player.y)
                    <= TELEMETRY_RANGE_M
                    || world.riding_airport_coach() == Some(coach.airport))
            {
                push_vehicle(
                    vehicle_telemetry_id(3, coach.airport),
                    MovingVehicleKind::RegionalCoach,
                    ground_position(pose.position, 0.),
                    world.riding_airport_coach() == Some(coach.airport),
                );
            }
        }
    }

    if let Some(line) = surface_rail::active_line(world)
        && let Some(pose) = world.surface_rail_pose(line)
        && (pose.anchor.x.abs_diff(player.x) + pose.anchor.y.abs_diff(player.y)
            <= TELEMETRY_RANGE_M
            || world.riding_surface_rail() == Some(line))
    {
        push_vehicle(
            vehicle_telemetry_id(4, line),
            MovingVehicleKind::SurfaceRail,
            surface_rail::body_pose(world, &pose, origin).translation,
            world.riding_surface_rail() == Some(line),
        );
    }

    if let Some(route) = ferry::active_route(world)
        && let Some(pose) = world.ferry_pose(route)
        && (pose.anchor.x.abs_diff(player.x) + pose.anchor.y.abs_diff(player.y)
            <= TELEMETRY_RANGE_M
            || world.riding_ferry() == Some(route))
    {
        push_vehicle(
            vehicle_telemetry_id(5, route),
            MovingVehicleKind::Ferry,
            ground_position(pose.position, 0.04),
            world.riding_ferry() == Some(route),
        );
    }

    if let Some(driven) = world.driven_vehicle() {
        let kind = match driven.kind {
            sandbox_world::nav::VehicleKind::Car => Some(MovingVehicleKind::PlayerCar),
            sandbox_world::nav::VehicleKind::Rv => Some(MovingVehicleKind::PlayerRv),
            sandbox_world::nav::VehicleKind::Bicycle => Some(MovingVehicleKind::PlayerBicycle),
            _ => None,
        };
        if let Some(kind) = kind {
            push_vehicle(
                (6u64 << 56) ^ u64::from(driven.vehicle_id),
                kind,
                ground_position(
                    [driven.position.x as f32, driven.position.y as f32],
                    PAVEMENT_HEIGHT,
                ),
                true,
            );
        }
    }

    *prev_positions = next_prev;
}

fn active_megaproject_anchor(world: &Sandbox) -> Option<Point> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    if !region.features().megaprojects {
        return None;
    }
    let player = world.player();
    let px = f64::from(player.x);
    let pz = f64::from(player.y);
    region.megaprojects().iter().find_map(|m| {
        if !matches!(
            m.kind,
            worldgen::regional::MegaKind::GrandCentralStation
                | worldgen::regional::MegaKind::CathedralCistern
        ) {
            return None;
        }
        let dx = (px - f64::from(m.anchor.x)).abs();
        let dz = (pz - f64::from(m.anchor.y)).abs();
        (dx <= m.bounds.half_extents[0] && dz <= m.bounds.half_extents[1]).then_some(m.anchor)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CutawayStateSignature {
    seed: u64,
    version: u32,
    force_exterior: bool,
    archviz: bool,
    active: Option<Point>,
    active_non_grid_id: Option<u64>,
    level: i8,
    above: Option<Point>,
    in_hotel: bool,
    foreground_hash: u64,
}

fn hash_foreground_limits(limits: &std::collections::BTreeMap<Point, i8>) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64 ^ (limits.len() as u64);
    for (&pt, &lvl) in limits {
        h ^= (pt.x as u32 as u64) << 32 | (pt.y as u32 as u64);
        h = h.wrapping_mul(0x1000_0000_01b3);
        h ^= lvl as u8 as u64;
        h = h.rotate_left(11);
    }
    h
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn update_cutaway(
    expedition: Res<crate::Expedition>,
    foreground: Res<ForegroundCutaway>,
    mut cutaway_epoch: Option<ResMut<CutawayEpoch>>,
    mut grocery_section: Local<grocery_section::Selection>,
    mut last_sig: Local<Option<CutawayStateSignature>>,
    added_pieces: Query<(), Added<Cutaway>>,
    added_cellars: Query<(), Added<CellarGrade>>,
    added_non_grid_shells: Query<(), Added<NonGridShellPiece>>,
    mut pieces: Query<(
        &Cutaway,
        Option<&RegionalOccluder>,
        Option<&PartyWall>,
        &mut Visibility,
    )>,
    mut cellar_grades: Query<(&CellarGrade, &mut Visibility), Without<Cutaway>>,
    mut non_grid_shells: Query<
        (&NonGridShellPiece, &mut Visibility),
        (Without<Cutaway>, Without<CellarGrade>),
    >,
) {
    let active = if expedition.force_exterior {
        None
    } else {
        crate::streaming::active_building(&expedition.world)
            .or_else(|| active_megaproject_anchor(&expedition.world))
    };
    let active_non_grid_id = if expedition.force_exterior {
        None
    } else {
        expedition.world.active_non_grid_building().map(|b| b.id)
    };
    let level = stairwell::level(&expedition);
    let grocery = if expedition.force_exterior {
        None
    } else {
        grocery_section.update(&expedition.world, active)
    };
    let above = active
        .filter(|_| level == 0)
        .and_then(|_| {
            expedition
                .world
                .compact_owner_at(expedition.world.player(), 1)
        })
        .filter(|&owner| Some(owner) != active);
    let archviz = expedition.is_archviz();
    let in_hotel = !expedition.force_exterior
        && expedition.world.active_building_kind() == Some(BuildingKind::Hotel);
    let foreground_hash = if archviz {
        0
    } else {
        hash_foreground_limits(foreground.limits())
    };
    let sig = CutawayStateSignature {
        seed: expedition.world.seed(),
        version: expedition.world.generation_version(),
        force_exterior: expedition.force_exterior,
        archviz,
        active,
        active_non_grid_id,
        level,
        above,
        in_hotel,
        foreground_hash,
    };
    if *last_sig == Some(sig)
        && added_pieces.is_empty()
        && added_cellars.is_empty()
        && added_non_grid_shells.is_empty()
    {
        return;
    }
    *last_sig = Some(sig);

    let mut changed = false;
    for (cutaway, layer, party, mut visibility) in &mut pieces {
        let next = if expedition.force_exterior {
            cutaway.visibility_at(None, level)
        } else if (above == Some(cutaway.building)
            && layer.is_some_and(|layer| layer.level > level))
            || grocery
                .zip(layer)
                .is_some_and(|(section, layer)| section.hides(cutaway.building, layer.level))
            || party.is_some_and(|p| {
                active == Some(p.0) || above == Some(p.0) && layer.is_some_and(|l| l.level > level)
            })
            || (!archviz
                && layer.is_some_and(|layer| foreground.hidden(cutaway.building, layer.level)))
        {
            Visibility::Hidden
        } else if in_hotel
            && active == Some(cutaway.building)
            && layer.is_some_and(|l| l.level < level)
        {
            Visibility::Inherited
        } else {
            cutaway.visibility_at(active, level)
        };
        if visibility.set_if_neq(next) {
            changed = true;
        }
    }
    for (grade, mut visibility) in &mut cellar_grades {
        if visibility.set_if_neq(grade.visibility_at(active, level)) {
            changed = true;
        }
    }
    for (shell, mut visibility) in &mut non_grid_shells {
        let next = if active_non_grid_id == Some(shell.0) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if visibility.set_if_neq(next) {
            changed = true;
        }
    }
    if changed && let Some(epoch) = cutaway_epoch.as_deref_mut() {
        epoch.bump();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreyQuickSignature {
    force_exterior: bool,
    render_origin: Point,
    restore_epoch: u64,
    player: Point,
    level: i8,
    view_sign: Point,
    seed: u64,
    version: u32,
    scenery_rev: u64,
    open_storey_doors_len: usize,
}

pub fn sync_storey_view(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    mut view: ResMut<ActiveStoreyView>,
    mut last_quick_sig: Local<Option<StoreyQuickSignature>>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<ViewAssets>,
) {
    let eye = expedition.view_offset().unwrap_or(crate::CAMERA_OFFSET);
    let view_sign = Point::new(eye.x.signum() as i32, eye.z.signum() as i32);
    let level = stairwell::level(&expedition);
    let quick_sig = StoreyQuickSignature {
        force_exterior: expedition.force_exterior,
        render_origin: expedition.render_origin,
        restore_epoch: expedition.view_restore_epoch,
        player: expedition.world.player(),
        level,
        view_sign,
        seed: expedition.world.seed(),
        version: expedition.world.generation_version(),
        scenery_rev: expedition.world.scenery_revision(),
        open_storey_doors_len: expedition.world.open_storey_doors().len(),
    };
    if *last_quick_sig == Some(quick_sig) {
        return;
    }
    *last_quick_sig = Some(quick_sig);

    // Fast path when outdoors: zero multi-storey interior building queries needed.
    if expedition.force_exterior || expedition.world.active_building_plan().is_none() {
        if let Some((_, entity)) = view.scene.take() {
            commands.entity(entity).despawn();
        }
        view.opened.clear();
        view.render_origin = Some(expedition.render_origin);
        return;
    }
    let hotel = if expedition.world.active_building_kind() == Some(BuildingKind::Hotel) {
        match expedition.world.worldgen() {
            WorldSource::Region(r) => r
                .hall_hotel_building_on(expedition.world.player(), expedition.world.player_level())
                .map(|h| HotelLayout::Hall(h.site))
                .or_else(|| {
                    r.hotel_building_on(expedition.world.player(), expedition.world.player_level())
                        .map(|h| HotelLayout::City(h.site))
                }),
            _ => None,
        }
    } else {
        None
    };
    let storeys = if expedition.force_exterior {
        None
    } else {
        expedition.world.active_storeys().filter(|_| {
            !on_open_shop_stair(&expedition.world)
                && !expedition.world.on_service_roof()
                && expedition.world.active_subway_station().is_none()
                && airport::active(&expedition.world).is_none()
        })
    };
    let fringe = storeys.and_then(|plan| {
        expedition
            .world
            .fringe_site_at(plan.id)
            .filter(|site| site.id == plan.id)
    });
    let shop_access = storeys
        .filter(|_| level > 0)
        .and_then(|_| expedition.world.active_shop_access());
    let estate_building = storeys.filter(|_| level > 0).and_then(|plan| {
        expedition
            .world
            .employment_estate_at(plan.id)?
            .building_at(plan.id)
    });
    let tract_parcel = storeys
        .filter(|_| level > 0)
        .and_then(|plan| tract::parcel(&expedition.world, plan.id));
    let attached = storeys
        .filter(|_| level > 0)
        .and_then(|plan| expedition.world.attached_bay_at(plan.id));
    let fitted_grade_lighting = hotel.is_some()
        && expedition.world.player_level() == 0
        && expedition.world.generation_version()
            >= worldgen::regional::HOTEL_LIGHTING_REGION_GENERATOR_VERSION;
    let eye = expedition.view_offset().unwrap_or(crate::CAMERA_OFFSET);
    let active_building = expedition.world.active_building_plan();
    let key = storeys.map(|plan| StoreySceneKey {
        view_sign: Point::new(eye.x.signum() as i32, eye.z.signum() as i32),
        hotel_light_restore_epoch: if fitted_grade_lighting {
            expedition.view_restore_epoch
        } else {
            0
        },
        clinical_view: active_building
            .filter(|b| b.kind == BuildingKind::Hospital && expedition.world.player_level() > 0)
            .and_then(|b| {
                clinical::clinical_sightline(
                    &expedition.world,
                    b,
                    expedition.view_offset().unwrap_or(crate::CAMERA_OFFSET),
                )
            }),
        hotel: hotel.map(|site| {
            (
                site,
                HotelCutaway::new(
                    site,
                    &expedition.world,
                    expedition.view_offset().unwrap_or(crate::CAMERA_OFFSET),
                ),
            )
        }),
        seed: expedition.world.seed(),
        version: expedition.world.generation_version(),
        building: plan.id,
        level,
        fringe_doors: fringe
            .filter(|site| site.compact_family().is_some())
            .map_or([false; 2], |site| {
                [
                    expedition.world.door_open(site.id),
                    site.kitchen_yard_door()
                        .is_some_and(|door| expedition.world.door_open(door)),
                ]
            }),
        shop_doors: shop_access.map_or([false; 2], |access| {
            [access.shop_entrance, access.resident_entrance]
                .map(|door| expedition.world.door_open(door))
        }),
        apartment_grade_door_open: level > 0
            && expedition.world.generation_version()
                >= worldgen::regional::RESIDENTIAL_FRONT_WALK_REGION_GENERATOR_VERSION
            && active_building
                .filter(|building| building.kind == BuildingKind::Apartment)
                .is_some_and(|building| expedition.world.door_open(building.door)),
        open_door_from_hall: shop_access
            .filter(|a| {
                a.is_gallery_hall_cell(expedition.world.player(), expedition.world.player_level())
            })
            .and_then(|a| {
                a.dwelling_doors()
                    .find(|&door| {
                        crate::manhattan(door.point, expedition.world.player()) == 1
                            && expedition.world.door_open_at(door)
                    })
                    .map(|d| d.point)
            }),
        gallery_unit: shop_access
            .filter(|s| s.has_shared_gallery())
            .and_then(|_| expedition.world.occupied_dwelling())
            .or_else(|| expedition.world.occupied_patient_room())
            .map(|u| u.entrance.point),
        flat_room: shop_access
            .filter(|a| {
                matches!(
                    a.kind,
                    worldgen::regional::ShopAccessKind::ExteriorStair
                        | worldgen::regional::ShopAccessKind::ThroughSales
                )
            })
            .and_then(|_| {
                expedition
                    .world
                    .active_interior()?
                    .floor(expedition.world.player_level())?
                    .cell(expedition.world.player())
            })
            .and_then(|c| match c {
                FloorCellKind::Room(r) => {
                    let eye = expedition.view_offset().unwrap_or(crate::CAMERA_OFFSET);
                    Some((r, Point::new(eye.x.signum() as i32, eye.z.signum() as i32)))
                }
                _ => None,
            }),
        estate_doors: estate_building.map_or([false; 2], |building| {
            [
                expedition.world.door_open(building.id),
                building
                    .loading_door
                    .is_some_and(|door| expedition.world.door_open(door)),
            ]
        }),
        attached_doors: attached.map_or([false; 2], |bay| {
            [
                expedition.world.door_open(bay.door),
                expedition.world.door_open(bay.rear_door),
            ]
        }),
        tract_door_open: tract_parcel.is_some_and(|parcel| expedition.world.door_open(parcel.id)),
    });
    let grade_doors;
    let opened = if expedition.world.player_level() == 0
        && hotel.is_some_and(|hotel| fitted_grade_lighting || matches!(hotel, HotelLayout::Hall(_)))
    {
        grade_doors = expedition
            .world
            .active_interior()
            .and_then(|s| s.floor(0))
            .into_iter()
            .flat_map(|f| &f.edges)
            .filter_map(|e| match e.kind {
                worldgen::storeys::FloorEdgeKind::Door { anchor }
                    if expedition.world.door_open(anchor) =>
                {
                    Some(StoreyPosition {
                        point: anchor,
                        level: 0,
                    })
                }
                _ => None,
            })
            .collect();
        &grade_doors
    } else {
        expedition.world.open_storey_doors()
    };
    if view.scene.map(|(key, _)| key) != key || view.opened != *opened {
        view.opened.clone_from(opened);
        if let Some((_, entity)) = view.scene.take() {
            commands.entity(entity).despawn();
        }
        if let (Some(key), Some(storeys)) = (key, storeys)
            && let Some(building) = active_building
        {
            let industry = expedition
                .world
                .industrial_site_at(key.building)
                .filter(|site| site.id == key.building);
            let pad_y = cellar::parcel_pad_y(&expedition.world, building.id);
            let entity = draw_active_storey(
                &mut commands,
                &mut meshes,
                &assets,
                &expedition.world,
                StoreyView {
                    building,
                    room_focus: expedition.world.player(),
                    view_sign: key.view_sign,
                    hotel: key.hotel,
                    studio: StudioDoors::for_building(&expedition.world, building),
                    fringe,
                    attached: attached.map(|bay| (bay, key.attached_doors)),
                    fringe_doors: key.fringe_doors,
                    shop_access,
                    shop_doors: key.shop_doors,
                    flat_room: key.flat_room,
                    gallery_unit: key.gallery_unit,
                    clinical_view: key.clinical_view,
                    estate: estate_building.map(|building| (building, key.estate_doors)),
                    tract: tract_parcel.map(|parcel| (parcel, key.tract_door_open)),
                    industry,
                    industry_doors: industry.map_or([false; 2], |site| {
                        [site.id, site.loading_door].map(|door| expedition.world.door_open(door))
                    }),
                    storeys,
                    level: key.level,
                    render_origin: expedition.render_origin,
                    seed: key.seed,
                    opened,
                    pad_y,
                },
            );
            view.scene = Some((key, entity));
            view.pad_y = pad_y;
        }
    }
    if view.render_origin != Some(expedition.render_origin) {
        if let Some((key, entity)) = view.scene {
            commands.entity(entity).insert(Transform::from_translation(
                ground_rel(key.building, expedition.render_origin) + Vec3::Y * view.pad_y,
            ));
        }
        view.render_origin = Some(expedition.render_origin);
    }
}

pub(crate) fn install_room_view(app: &mut App) {
    sward::install(app);
    interior_light::install(app);
    inhabited::install_palette_material(app);
    if !app.is_plugin_added::<MaterialPlugin<substrate::NaturalSoil>>() {
        app.add_plugins(MaterialPlugin::<substrate::NaturalSoil>::default());
    }
    if !app.is_plugin_added::<MaterialPlugin<surfaces::WaterMaterial>>() {
        app.add_plugins(MaterialPlugin::<surfaces::WaterMaterial>::default());
    }
    if !app.is_plugin_added::<MaterialPlugin<surfaces::FacadeGlassMaterial>>() {
        app.add_plugins(MaterialPlugin::<surfaces::FacadeGlassMaterial>::default());
    }
    if !app.is_plugin_added::<MaterialPlugin<surfaces::ParallaxCityFacadeMaterial>>() {
        app.add_plugins(MaterialPlugin::<surfaces::ParallaxCityFacadeMaterial>::default());
    }
    if !app.is_plugin_added::<MaterialPlugin<surfaces::PatchyWetnessMaterial>>() {
        app.add_plugins(MaterialPlugin::<surfaces::PatchyWetnessMaterial>::default());
    }
    if !app.is_plugin_added::<MaterialPlugin<surfaces::FacadeWeatheringMaterial>>() {
        app.add_plugins(MaterialPlugin::<surfaces::FacadeWeatheringMaterial>::default());
    }
    app.add_systems(
        PostStartup,
        inhabited::enable.run_if(resource_exists::<crate::Expedition>),
    )
    .add_systems(
        Update,
        substrate::prepare
            .in_set(crate::SimSet::Stream)
            .before(crate::streaming::stream_view)
            .run_if(crate::native_movie::fixed::gameplay_step),
    )
    .add_systems(
        PostUpdate,
        (
            interior_light::update,
            surfaces::sync_facade_glass_lighting,
            curtains::update,
            upper_windows::update,
            // A restore can change identities, poses and stock in this frame.
            inhabited::sync.before(crate::character_cast::CharacterCastPostSet),
            fittings::bedroll::sync
                .after(inhabited::sync)
                .run_if(resource_exists::<ViewAssets>),
            dressing::update,
        )
            .before(bevy::transform::TransformSystems::Propagate)
            .run_if(resource_exists::<crate::Expedition>),
    );
}

fn has_oilseed_presses(exp: Option<Res<crate::Expedition>>) -> bool {
    exp.is_some_and(|e| {
        matches!(
            e.world.worldgen(),
            WorldSource::Region(r)
                if r.features().oilseed_presses && !r.oilseed_presses().is_empty()
        )
    })
}

fn has_construction_pairs(exp: Option<Res<crate::Expedition>>) -> bool {
    exp.is_some_and(|e| {
        matches!(
            e.world.worldgen(),
            WorldSource::Region(r)
                if r.features().construction_materials && !r.construction_pairs().is_empty()
        )
    })
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
struct SyncExplorerChain;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct SyncParallelViews;

#[derive(Default)]
pub struct AssemblyViewPlugin;

impl Plugin for AssemblyViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            quality::QualityPlugin,
            weathering::WeatheringPlugin,
            distant_lod::DistantLodPlugin,
            crowd::CrowdPlugin,
            continuum_field::Ring1ContinuumPlugin,
            ground_mist::GroundMistFluidPlugin,
        ));
        #[cfg(feature = "solari")]
        app.add_plugins(solari::SolariQualityPlugin);
        outdoors::install(app);
        public_venue::install(app);
        install_room_view(app);
        app.add_systems(
            Update,
            megaprojects::sync_landmarks
                .in_set(crate::SimSet::Stream)
                .after(crate::streaming::stream_view)
                .run_if(resource_exists::<crate::Expedition>)
                .run_if(resource_exists::<ViewAssets>),
        );
        app.init_resource::<ActiveStoreyView>()
            .init_resource::<ActiveNonGridInterior>()
            .init_resource::<ForegroundCutaway>()
            .init_resource::<RetailSight>()
            .init_resource::<CutawayEpoch>()
            .init_resource::<LiveMovingVehicles>()
            .init_resource::<parking::ActiveVehicleSmoothPose>()
            .init_resource::<crate::room_camera::RoomAim>()
            .init_resource::<occlusion::OcclusionCache>()
            .init_resource::<inhabited::CharacterAssetPool>()
            .init_resource::<livestock_farm::FaunaPool>()
            .allow_ambiguous_resource::<inhabited::CharacterAssetPool>()
            .allow_ambiguous_resource::<Assets<Mesh>>()
            .allow_ambiguous_resource::<Assets<StandardMaterial>>()
            .allow_ambiguous_resource::<Assets<inhabited::CharacterPaletteMaterial>>()
            .allow_ambiguous_resource::<Assets<Image>>()
            .allow_ambiguous_resource::<Messages<crate::SoundCueMessage>>()
            .allow_ambiguous_resource::<crate::unified_motion::SkuGestureOverlayQueue>()
            .allow_ambiguous_component::<Transform>()
            .allow_ambiguous_component::<crate::unified_motion::ActorSimLink>()
            .allow_ambiguous_component::<crate::unified_motion::Cc0UnifiedActorRig>()
            .allow_ambiguous_component::<crate::unified_motion::ActorLocomotionState>()
            .allow_ambiguous_component::<crate::unified_motion::SkuGestureOverlay>()
            .allow_ambiguous_component::<crate::unified_motion::ActorPostureInertializer>()
            .allow_ambiguous_component::<Visibility>()
            .allow_ambiguous_component::<Mesh3d>()
            .allow_ambiguous_component::<MeshMaterial3d<StandardMaterial>>()
            .allow_ambiguous_component::<MeshMaterial3d<inhabited::CharacterPaletteMaterial>>()
            .allow_ambiguous_component::<PointLight>()
            .allow_ambiguous_component::<bevy::light::RectLight>()
            .allow_ambiguous_component::<bevy::light::LightProbe>()
            .configure_sets(
                Update,
                SyncExplorerChain
                    .in_set(crate::SimSet::SyncViews)
                    .before(SyncParallelViews),
            )
            .configure_sets(Update, SyncParallelViews.in_set(crate::SimSet::SyncViews))
            .add_systems(
                PostUpdate,
                (
                    clinical::show_walls,
                    public_venue::project,
                    public_venue::project_twin,
                    public_venue::enclosure,
                    public_venue::enclose_twin,
                    update_vehicle_cutaways,
                    sync_live_moving_vehicles,
                )
                    .before(bevy::transform::TransformSystems::Propagate)
                    .run_if(resource_exists::<crate::Expedition>),
            )
            .add_systems(
                Update,
                parking::register_nearby_curb_vehicles
                    .in_set(crate::SimSet::SyncViews)
                    .after(SyncExplorerChain)
                    .before(SyncParallelViews)
                    .run_if(crate::native_movie::fixed::gameplay_step),
            )
            .add_systems(
                Update,
                (
                    crate::follow_explorer,
                    parking::sync,
                    crate::explorer_figure::animate,
                    crate::explorer_figure::sync_skin,
                    crate::room_camera::finish_aim,
                    crate::houseplants::carry_model,
                    crate::postal::sync,
                    crate::laundry::carry_model,
                    carton_works::carry_model,
                    mesh_lod::attach_import_lods,
                )
                    .chain()
                    .in_set(SyncExplorerChain)
                    .run_if(crate::native_movie::fixed::gameplay_step),
            )
            .add_systems(
                Update,
                (
                    sync_storey_view,
                    (
                        non_grid::sync_active_non_grid_interior,
                        non_grid::interior::projection::play,
                        non_grid::interior::drives::run,
                        fittings::live::run::<fittings::water::Outlet>,
                        fittings::live::run::<fittings::cook::Cooking>,
                        fittings::live::run::<fittings::trundle::Trundle>,
                    )
                        .chain(),
                    sync_hall_windows.run_if(any_with_component::<HallPane>),
                    sync_retail_sight.before(workshop_section::update),
                    workshop_section::update
                        .run_if(any_with_component::<workshop_section::StreetSection>),
                    crate::shop_lighting::sync,
                    sync_works_carts,
                    sync_works_loading.run_if(any_with_component::<work_block::loading::Shutter>),
                    outdoor_worktop::sync.run_if(any_with_component::<outdoor_worktop::Goods>),
                    grain_elevator::sync.run_if(any_with_component::<grain_elevator::GrainTruck>),
                    feed_mill::sync.run_if(
                        any_with_component::<feed_mill::FeedTruck>
                            .or_else(any_with_component::<feed_mill::StageLight>),
                    ),
                    oilseed_press::sync.run_if(
                        any_with_component::<oilseed_press::PressLamp>
                            .or_else(any_with_component::<oilseed_press::Packout>)
                            .or_else(any_with_component::<oilseed_press::MealHaul>)
                            .or_else(has_oilseed_presses),
                    ),
                    construction_yard::sync.run_if(
                        any_with_component::<construction_yard::MachineLight>
                            .or_else(any_with_component::<construction_yard::YardStock>)
                            .or_else(any_with_component::<construction_yard::AggregateTruck>)
                            .or_else(has_construction_pairs),
                    ),
                    carton_works::sync,
                    cladding::sync_finishes.run_if(any_with_component::<cladding::BindFinish>),
                    livestock_farm::sync_hogs.run_if(any_with_component::<livestock_farm::Hog>),
                    livestock_farm::sync_fauna,
                    livestock_farm::sync_trucks.run_if(any_with_component::<livestock_farm::Truck>),
                )
                    .in_set(SyncParallelViews)
                    .run_if(crate::native_movie::fixed::gameplay_step),
            )
            .add_systems(
                Update,
                (
                    hospital_lift::sync,
                    hotel_escalator::sync,
                    residential_suite::sync,
                    sync_emergency_roof.run_if(any_with_component::<emergency::CoveredRoof>),
                    market_pavilion::sync_roofs
                        .run_if(any_with_component::<market_pavilion::RoofCover>),
                    market_receiving::sync
                        .run_if(any_with_component::<market_receiving::MovingLoad>),
                    sync_grocery_delivery,
                    preserves_market::sync,
                    transit::sync.before(airport_link::sync),
                    subway::sync,
                    rail::sync,
                    surface_rail::sync.before(transit::sync),
                    ferry::sync,
                )
                    .in_set(SyncParallelViews)
                    .run_if(crate::native_movie::fixed::gameplay_step),
            )
            .add_systems(
                Update,
                (
                    airport::sync,
                    airport_link::sync,
                    airport_traveler::sync,
                    airport_passenger_hall::sync,
                    airport_coach::sync,
                    subway_transfer::sync,
                    laundry::sync_room
                        .after(sync_storey_view)
                        .before(laundry::animate),
                    laundry::animate.run_if(any_with_component::<laundry::LaundryDrum>),
                    library_print::sync.before(library_print::animate),
                    library_print::animate.run_if(any_with_component::<library_print::PrintScan>),
                    crate::stretcher::sync,
                )
                    .in_set(SyncParallelViews)
                    .run_if(crate::native_movie::fixed::gameplay_step),
            )
            .add_systems(
                Update,
                (
                    crate::room_probes::prepare,
                    solve_foreground,
                    update_cutaway,
                    motel_shadows,
                    face_exterior_detail,
                    update_occlusion_cue,
                )
                    .chain()
                    .in_set(crate::SimSet::Cutaway)
                    .run_if(crate::native_movie::fixed::gameplay_step),
            );
    }
}

#[cfg(test)]
mod town_survey {
    use sandbox_world::{Sandbox, WorldSource};
    use std::sync::{Arc, OnceLock};
    use worldgen::Point;
    use worldgen::regional::{
        NonGridBuilding, NonGridInteriorFixtures, PCG_V3_REGION_GENERATOR_VERSION, ParcelUse,
        RegionalWorld,
    };

    // Only the immutable generator lives for the duration of the test
    // binary. Each camera, shop or lighting visit gets a fresh simulation.
    pub(super) fn source() -> &'static Arc<WorldSource> {
        static TOWN: OnceLock<Arc<WorldSource>> = OnceLock::new();
        TOWN.get_or_init(|| {
            let region = RegionalWorld::with_version(42, PCG_V3_REGION_GENERATOR_VERSION)
                .expect("v400 regional world");
            Arc::new(WorldSource::Region(Box::new(region)))
        })
    }

    pub(super) fn region() -> &'static RegionalWorld {
        let WorldSource::Region(region) = source().as_ref() else {
            unreachable!()
        };
        region
    }

    pub(super) fn at(point: Point) -> Sandbox {
        Sandbox::from_source_at(source().clone(), point)
            .unwrap_or_else(|| panic!("unwalkable start at {point:?}"))
    }

    pub(super) fn entrances() -> impl Iterator<Item = (NonGridBuilding, NonGridInteriorFixtures)> {
        let region = region();
        region
            .non_grid_towns()
            .iter()
            .flat_map(|town| &town.buildings)
            .copied()
            .filter_map(|b| {
                if b.use_kind == ParcelUse::PocketPark
                    || region
                        .non_grid_building_at_door_or_interior(b.approach_world)
                        .is_some()
                {
                    return None;
                }
                let fixtures = region.non_grid_interior_fixtures(b.id)?;
                let hit = region.non_grid_building_at_door_or_interior(fixtures.entry)?;
                (hit.id == b.id).then_some((b, fixtures))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facade_visibility_tracks_rebased_coordinates_and_cutaway() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>();
        app.add_systems(Update, update_occlusion_cue);
        let world = app.world_mut();
        let camera_transform = Transform::from_xyz(0.0, 0.54, 12.0);
        let viewer = world.spawn((OcclusionViewer, Transform::IDENTITY)).id();
        let camera = world.spawn((Camera3d::default(), camera_transform)).id();
        let cue = world
            .spawn((OcclusionCue, Visibility::Hidden, Transform::IDENTITY))
            .id();
        let chunk = world.spawn(Transform::from_xyz(0.0, 0.0, 3.0)).id();
        let mut batch = Batch::default();
        batch.box_at(Vec3::Y, Vec3::splat(2.0), [1.0; 4]);
        let bounds =
            Aabb::enclosing(batch.positions.iter().copied().map(Vec3::from_array)).unwrap();
        let wall = world.resource_mut::<Assets<Mesh>>().add(batch.into_mesh());
        let exterior = world
            .spawn((
                RegionalOccluder {
                    level: 0,
                    storeys: 1,
                },
                bounds,
                Mesh3d(wall),
                ChildOf(chunk),
                Visibility::Inherited,
            ))
            .id();
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(cue).unwrap(),
            Visibility::Visible
        );
        let initial = *app.world().get::<Transform>(cue).unwrap();
        assert!(
            initial
                .translation
                .abs_diff_eq(Vec3::new(0.0, 0.54, 10.0), 0.0001)
        );
        let rebase = Vec3::new(-24.0, 0.0, 48.0);
        for entity in [viewer, camera, chunk] {
            app.world_mut()
                .get_mut::<Transform>(entity)
                .unwrap()
                .translation += rebase;
        }
        app.update();
        let shifted = app.world().get::<Transform>(cue).unwrap();
        assert!(
            shifted
                .translation
                .abs_diff_eq(initial.translation + rebase, 0.0001)
        );
        assert_eq!(
            *app.world().get::<Visibility>(cue).unwrap(),
            Visibility::Visible
        );
        *app.world_mut().get_mut::<Visibility>(exterior).unwrap() = Visibility::Hidden;
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(cue).unwrap(),
            Visibility::Hidden
        );
    }

    #[test]
    fn visibility_ray_passes_through_facade_gaps_and_stops_at_the_actor() {
        let camera = Transform::from_xyz(0.0, 0.54, 12.0);
        let (ray, distance, _) = orthographic_occlusion_view(Vec3::ZERO, &camera);
        let mut batch = Batch::default();
        for center in [Vec3::new(-1.0, 1.0, 3.0), Vec3::new(1.0, 1.0, 3.0)] {
            batch.box_at(center, Vec3::splat(1.0), [1.0; 4]);
        }
        batch.box_at(Vec3::new(0.0, 1.0, -2.0), Vec3::splat(1.0), [1.0; 4]);
        let bounds =
            Aabb::enclosing(batch.positions.iter().copied().map(Vec3::from_array)).unwrap();
        assert!(ray_aabb_intersection_3d(ray, &bounds.into(), &Affine3A::IDENTITY).is_some());
        assert!(!exterior_blocks_actor(
            &batch.into_mesh(),
            &Affine3A::IDENTITY,
            ray,
            distance
        ));
    }

    #[test]
    fn multi_storey_roofs_match_across_signed_chunk_and_lod_edges() {
        let kit = Kit::default();
        let tiles = (-1..=1)
            .flat_map(|y| (-2..=1).map(move |x| Point::new(x, y)))
            .collect::<Vec<_>>();
        let footprint = tiles.iter().copied().collect();
        let door = Point::new(0, -1);
        for kind in [
            BuildingKind::House,
            BuildingKind::Apartment,
            BuildingKind::Shop,
        ] {
            let plan = BuildingPlan {
                id: door,
                kind,
                storeys: 3,
                door,
                supply: Point::new(0, 0),
                tiles: tiles.clone(),
                room_tiles: Vec::new(),
                props: Vec::new(),
                resolved_storeys: None,
                dwellings: Vec::new(),
                detached_family: None,
                storefront: None,
            };
            let facade = RegionalFacade::new(
                &plan,
                &footprint,
                kit.style(Role::Wall),
                kit.style(Role::Door),
                731,
            )
            .unwrap();
            let roof = RoofProfile::from_plan(&plan, &kit, Some(&facade));
            if roof.pitch == 0.0 {
                let mut perimeter = Batch::default();
                roof.flat_tile_at(&mut perimeter, door, Vec3::ZERO, [true; 4], Lod::Near);
                // Coplanar parapet and wall faces compete for the same depth.
                assert!(perimeter.positions.iter().all(|p| p[1] >= 0.0));
                assert!(perimeter.positions.iter().any(|p| p[1] == 0.25));
            }
            let edge = |point: Point, lod| {
                let origin = ground(point.chunk().origin());
                let mut exterior = ExteriorLevels::new(plan.storeys);
                let batch = exterior.at(plan.storeys);
                roof.tile(
                    batch,
                    point,
                    ground(point) - origin,
                    exterior_faces(&footprint, point),
                    lod,
                );
                let mut samples = batch
                    .positions
                    .iter()
                    .map(|&vertex| Vec3::from_array(vertex) + origin)
                    .filter(|v| v.x == -0.5)
                    .map(|v| v.to_array())
                    .collect::<Vec<_>>();
                samples.sort_by(|a, b| a[2].total_cmp(&b[2]));
                samples.dedup();
                samples
            };
            let left = edge(Point::new(-1, 0), Lod::Near);
            assert_eq!(left.len(), 2);
            assert!(left.iter().all(|p| p[1] >= facade.wall_top()));
            assert_eq!(left, edge(Point::new(0, 0), Lod::Far));

            let wall = |point: Point, lod, level| {
                let origin = ground(point.chunk().origin());
                let mut exterior = ExteriorLevels::new(plan.storeys);
                facade.exterior_tile(
                    &mut exterior,
                    point,
                    ground(point) - origin,
                    exterior_faces(&footprint, point),
                    lod,
                    false,
                );
                let mut edge: Vec<f32> = exterior.at(level).positions[..4]
                    .iter()
                    .map(|&vertex| Vec3::from_array(vertex) + origin)
                    .filter(|vertex| vertex.x == -0.5)
                    .map(|vertex| vertex.y)
                    .collect();
                edge.sort_by(f32::total_cmp);
                edge
            };
            for level in 0..plan.storeys {
                let near = wall(Point::new(-1, -2), Lod::Near, level);
                assert_eq!(
                    near,
                    [
                        f32::from(level) * facade.storey_height,
                        f32::from(level + 1) * facade.storey_height
                    ],
                );
                assert_eq!(near, wall(Point::new(0, -2), Lod::Far, level));
            }
        }
    }

    #[test]
    fn regional_exterior_pieces_keep_level_bounds_and_ownership_across_chunks() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>();
        app.add_systems(
            Startup,
            |mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>| {
                let assets = ViewAssets::for_tests();
                let id = Point::new(-1, -2);
                for point in [Point::new(-1, -2), Point::new(0, -2)] {
                    let origin = ground(point.chunk().origin());
                    let root = commands.spawn(Transform::from_translation(origin)).id();
                    let mut levels = ExteriorLevels::new(2);
                    for level in 0..=2 {
                        let at = ground(point) - origin + Vec3::Y * f32::from(level);
                        levels.at(level).horizontal(at, Vec2::ONE, [1.0; 4]);
                    }
                    levels.attach(
                        &mut commands,
                        &mut meshes,
                        &assets,
                        (root, point.chunk().origin()),
                        (id, None),
                    );
                }
                let root = commands.spawn(Transform::IDENTITY).id();
                let mut legacy = ExteriorLevels::default();
                legacy.at(0).horizontal(Vec3::ZERO, Vec2::ONE, [1.0; 4]);
                legacy.attach(
                    &mut commands,
                    &mut meshes,
                    &assets,
                    (root, Point::new(0, 0)),
                    (Point::new(10, -2), None),
                );
            },
        );
        app.update();
        let world = app.world_mut();
        let mut pieces =
            world.query::<(&Cutaway, Option<&RegionalOccluder>, Option<&Aabb>, &ChildOf)>();
        let mut counts = [0; 3];
        let mut legacy = 0;
        for (owner, piece, bounds, chunk) in pieces.iter(world) {
            assert!(!owner.inside);
            if let Some(piece) = piece {
                let bounds = bounds.unwrap();
                let base = world.get::<Transform>(chunk.parent()).unwrap().translation;
                assert_eq!(owner.building, Point::new(-1, -2));
                assert_eq!(bounds.center.y, f32::from(piece.level));
                assert_eq!(bounds.half_extents.y, 0.0);
                assert!([-1.0, 0.0].contains(&(base.x + bounds.center.x)));
                counts[piece.level as usize] += 1;
            } else {
                assert_eq!(owner.building, Point::new(10, -2));
                assert!(bounds.is_none());
                legacy += 1;
            }
        }
        assert_eq!(counts, [2, 2, 2]);
        assert_eq!(legacy, 1);
    }

    #[test]
    fn adjoining_tiles_share_position_across_lod() {
        let world = Sandbox::new(731);
        let kit = Kit::default();
        let mut near = ChunkGeometry::default();
        let mut far = ChunkGeometry::default();
        let left = Point::new(-1, 0);
        let right = Point::new(0, 0);

        near.tile(&world, left, world.tile(left), None, Some(Lod::Near), &kit);
        far.tile(&world, right, world.tile(right), None, Some(Lod::Far), &kit);
        let edge = |geometry: ChunkGeometry, point: Point| {
            let origin = ground(point.chunk().origin());
            let mut edge: Vec<_> = geometry
                .ground
                .positions
                .into_iter()
                .map(|p| Vec3::from_array(p) + origin)
                .filter(|p| p.x == -0.5)
                .map(|point| point.to_array())
                .collect();
            edge.sort_by(|a, b| a[2].total_cmp(&b[2]));
            edge
        };

        let left_edge = edge(near, left);
        assert_eq!(left_edge.len(), 2);
        assert_eq!(left_edge, edge(far, right));
    }

    #[test]
    fn vehicle_cutaway_roof_scopes_to_boarded_vehicle_only_and_telemetry_filters_passbys() {
        let bus_a = Point::new(10, 20);
        let bus_b = Point::new(80, 90);
        let shuttle = Point::new(140, 20);
        let coach = Point::new(220, 40);
        let active_kind = Some(sandbox_world::VehicleCutawayKind::Bus);
        let active_owner = Some(VehicleCutawayTarget::LocalBus(bus_a));

        // Only the boarded Bus A roof hides; neighbor Bus B, Airport Link, and Regional Coach keep roofs.
        assert!(cutaway_matches(
            active_kind,
            active_owner,
            sandbox_world::VehicleCutawayKind::Bus,
            Some(VehicleCutawayOwner(VehicleCutawayTarget::LocalBus(bus_a))),
        ));
        assert!(!cutaway_matches(
            active_kind,
            active_owner,
            sandbox_world::VehicleCutawayKind::Bus,
            Some(VehicleCutawayOwner(VehicleCutawayTarget::LocalBus(bus_b))),
        ));
        assert!(!cutaway_matches(
            active_kind,
            active_owner,
            sandbox_world::VehicleCutawayKind::Bus,
            Some(VehicleCutawayOwner(VehicleCutawayTarget::AirportLink(
                shuttle
            ))),
        ));
        assert!(!cutaway_matches(
            active_kind,
            active_owner,
            sandbox_world::VehicleCutawayKind::Bus,
            Some(VehicleCutawayOwner(VehicleCutawayTarget::AirportCoach(
                coach
            ))),
        ));
        // Static parked RV bay never loses its roof when another RV is boarded.
        assert!(!cutaway_matches(
            Some(sandbox_world::VehicleCutawayKind::Rv),
            Some(VehicleCutawayTarget::Rv(Some(7))),
            sandbox_world::VehicleCutawayKind::Rv,
            Some(VehicleCutawayOwner(VehicleCutawayTarget::RvBay(
                Point::new(12, 12)
            ))),
        ));

        // LiveMovingVehicles::nearest_moving ignores boarded or stationary vehicles.
        let telemetry = LiveMovingVehicles {
            vehicles: vec![
                LiveMovingVehicle {
                    id: 1,
                    kind: MovingVehicleKind::LocalBus,
                    world_pos: Vec3::new(3.0, 0.0, 0.0),
                    render_pos: Vec3::new(3.0, 0.0, 0.0),
                    velocity_mps: Vec3::new(10.0, 0.0, 0.0),
                    speed_mps: 10.0,
                    player_aboard: true,
                },
                LiveMovingVehicle {
                    id: 2,
                    kind: MovingVehicleKind::LocalBus,
                    world_pos: Vec3::new(5.0, 0.0, 0.0),
                    render_pos: Vec3::new(5.0, 0.0, 0.0),
                    velocity_mps: Vec3::ZERO,
                    speed_mps: 0.0,
                    player_aboard: false,
                },
                LiveMovingVehicle {
                    id: 3,
                    kind: MovingVehicleKind::AirportShuttle,
                    world_pos: Vec3::new(14.0, 0.0, 2.0),
                    render_pos: Vec3::new(14.0, 0.0, 2.0),
                    velocity_mps: Vec3::new(0.0, 0.0, -9.5),
                    speed_mps: 9.5,
                    player_aboard: false,
                },
            ],
        };
        let nearest = telemetry
            .nearest_moving(Vec3::ZERO, 40.0, 2.0)
            .expect("moving non-boarded shuttle should match");
        assert_eq!(nearest.id, 3);
        assert_eq!(nearest.kind, MovingVehicleKind::AirportShuttle);
    }

    #[test]
    fn ground_rel_preserves_exact_submillimetre_precision_at_250km() {
        let origin = Point::new(268_416, -279_984);
        let pt = Point::new(268_419, -279_971);
        let rel = ground_rel(pt, origin);
        assert_eq!(rel, Vec3::new(3.0, 0.0, 13.0));

        // Shifting both world point and render origin by +96 m preserves identical local coordinates.
        let origin_rebased = Point::new(origin.x + 96, origin.y - 96);
        let rel_rebased = ground_rel(pt, origin_rebased);
        let shift = ground_rel(origin, origin_rebased);
        assert_eq!(rel + shift, rel_rebased);
        assert_eq!(rel_rebased, Vec3::new(-93.0, 0.0, 109.0));
    }

    #[test]
    fn update_cutaway_signature_skips_unchanged_frames_and_catches_newly_added_pieces() {
        let mut app = App::new();
        app.insert_resource(crate::Expedition::test_instance(Sandbox::new(42)))
            .init_resource::<ForegroundCutaway>()
            .init_resource::<CutawayEpoch>()
            .add_systems(Update, update_cutaway);

        let bldg = Point::new(10, 10);
        let piece = app
            .world_mut()
            .spawn((
                Cutaway {
                    building: bldg,
                    inside: true,
                },
                Visibility::Visible,
            ))
            .id();

        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(piece).unwrap(),
            Visibility::Hidden
        );
        let epoch1 = app.world().resource::<CutawayEpoch>().0;

        // Stationary frame with zero changes skips full-world scan cleanly.
        app.update();
        assert_eq!(app.world().resource::<CutawayEpoch>().0, epoch1);

        // Streaming a new chunk with an Added<Cutaway> piece evaluates even while player is stationary.
        let added_piece = app
            .world_mut()
            .spawn((
                Cutaway {
                    building: bldg,
                    inside: true,
                },
                Visibility::Visible,
            ))
            .id();
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(added_piece).unwrap(),
            Visibility::Hidden
        );
    }

    #[test]
    fn update_cutaway_hides_active_non_grid_shell_and_restores_on_exit() {
        let (bldg, fixtures) = crate::assembly_view::town_survey::entrances()
            .next()
            .expect("outdoor approach with an entrance");
        let world = crate::assembly_view::town_survey::at(bldg.approach_world);
        let mut app = App::new();
        app.insert_resource(crate::Expedition::test_instance(world))
            .init_resource::<ForegroundCutaway>()
            .init_resource::<CutawayEpoch>()
            .add_systems(Update, update_cutaway);

        let active_shell = app
            .world_mut()
            .spawn((NonGridShellPiece(bldg.id), Visibility::Inherited))
            .id();
        let neighbor_shell = app
            .world_mut()
            .spawn((
                NonGridShellPiece(bldg.id.wrapping_add(1)),
                Visibility::Inherited,
            ))
            .id();

        // Outdoors -> both shells stay visible.
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(active_shell).unwrap(),
            Visibility::Inherited
        );
        assert_eq!(
            *app.world().get::<Visibility>(neighbor_shell).unwrap(),
            Visibility::Inherited
        );

        // Entering `bldg` hides ONLY `NonGridShellPiece(bldg.id)` instantaneously.
        assert!(
            app.world_mut()
                .resource_mut::<crate::Expedition>()
                .world
                .teleport_to_storey(StoreyPosition {
                    point: fixtures.entry,
                    level: 0,
                })
        );
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(active_shell).unwrap(),
            Visibility::Hidden
        );
        assert_eq!(
            *app.world().get::<Visibility>(neighbor_shell).unwrap(),
            Visibility::Inherited
        );

        // `--exterior` restores the shell even while inside.
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .force_exterior = true;
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(active_shell).unwrap(),
            Visibility::Inherited
        );
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .force_exterior = false;
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(active_shell).unwrap(),
            Visibility::Hidden
        );

        // Exiting outdoors restores `Visibility::Inherited`.
        assert!(
            app.world_mut()
                .resource_mut::<crate::Expedition>()
                .world
                .teleport_to_storey(StoreyPosition {
                    point: bldg.approach_world,
                    level: 0,
                })
        );
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(active_shell).unwrap(),
            Visibility::Inherited
        );
    }
}
