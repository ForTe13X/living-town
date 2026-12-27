use super::compound_grocery::grocery_clerk;
use super::*;
use crate::{
    Expedition,
    character_cast::{Cc0PoseHint, CharacterAssetRegistry, SimCastActor},
};
use bevy::{ecs::system::SystemParam, mesh::VertexAttributeValues, render::render_resource::Face};
use sandbox_world::{
    VehicleCutawayKind,
    inhabitants::Temperament,
    nav::VehicleKind,
    resident_dna::ResidentDNA,
    site_cast_sim::{ActorHeldProp, ActorPosture},
};
use std::collections::VecDeque;
use worldgen::regional::ParkedBody;

#[path = "parking/islands.rs"]
mod islands;
#[path = "parking/residential.rs"]
mod residential;
pub(super) use islands::draw_tile as island_tile;
pub(super) use islands::foliage::draw as low_plant;
pub(super) use residential::draw_tile as drive_tile;

const SEDAN_INTERIOR: &str = "kits/models/street-sedan-interior.glb";
const SEDAN_ROOF: &str = "kits/models/street-sedan-roof.glb";
const RV_BODY: &str = "kits/models/vehicle-rv.glb";
const RV_ROOF: &str = "kits/models/vehicle-rv-roof.glb";
const BICYCLE_BODY: &str = "kits/models/bicycle_parked.glb";

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ParkedSedanBay(pub Point);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ParkedRvBay(pub Point);

/// Dynamic forward headlight emitter attached as a child of the active driven vehicle.
/// Stores its physical active luminous flux (`lm`) so `parking::sync` can modulate it cleanly
/// across dusk/night/fog/rain transitions without respawning entities.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct DrivenVehicleHeadlight(pub f32);

/// Whether driven vehicle forward headlights should illuminate (`dusk`, `night`, or `fog/rain/storm`).
#[inline]
pub(crate) fn driven_vehicle_headlights_active(
    minute_of_day: u16,
    weather: sandbox_world::WeatherKind,
) -> bool {
    let hour = f32::from(minute_of_day % 1_440) / 60.0;
    !(6.75..18.25).contains(&hour)
        || matches!(
            weather,
            sandbox_world::WeatherKind::Fog
                | sandbox_world::WeatherKind::Rain
                | sandbox_world::WeatherKind::Storm
        )
}

fn spawn_driven_vehicle_headlights(
    commands: &mut Commands,
    root: Entity,
    kind: DrivenVisualKind,
    active: bool,
) {
    let specs: &[(&str, Vec3, Vec3, f32, f32, f32, f32)] = match kind {
        DrivenVisualKind::Car => &[
            (
                "DrivenCarHeadlightLeft",
                Vec3::new(0.62, 0.86, 2.48),
                Vec3::new(0.45, -0.10, 28.0),
                1_450_000.0,
                82.0,
                0.30,
                0.68,
            ),
            (
                "DrivenCarHeadlightRight",
                Vec3::new(-0.62, 0.86, 2.48),
                Vec3::new(-0.45, -0.10, 28.0),
                1_450_000.0,
                82.0,
                0.30,
                0.68,
            ),
            (
                "DrivenCarHeadlightApronFill",
                Vec3::new(0.0, 0.92, 2.52),
                Vec3::new(0.0, -0.35, 14.0),
                320_000.0,
                34.0,
                0.50,
                0.98,
            ),
        ],
        DrivenVisualKind::Rv => &[
            (
                "DrivenRvHeadlightLeft",
                Vec3::new(0.84, 1.04, -3.72),
                Vec3::new(0.65, -0.10, -30.0),
                1_600_000.0,
                86.0,
                0.30,
                0.68,
            ),
            (
                "DrivenRvHeadlightRight",
                Vec3::new(-0.84, 1.04, -3.72),
                Vec3::new(-0.65, -0.10, -30.0),
                1_600_000.0,
                86.0,
                0.30,
                0.68,
            ),
            (
                "DrivenRvHeadlightApronFill",
                Vec3::new(0.0, 1.08, -3.76),
                Vec3::new(0.0, -0.30, -15.0),
                360_000.0,
                36.0,
                0.50,
                0.98,
            ),
        ],
        DrivenVisualKind::Bicycle => &[(
            "DrivenBicycleHeadlight",
            Vec3::new(0.0, 0.98, 0.88),
            Vec3::new(0.0, 0.10, 16.0),
            240_000.0,
            30.0,
            0.30,
            0.68,
        )],
    };

    for &(label, origin, target, lumens, range, inner_angle, outer_angle) in specs {
        commands.spawn((
            Name::new(label),
            DrivenVehicleHeadlight(lumens),
            SpotLight {
                color: Color::srgb(1.0, 0.95, 0.85),
                intensity: if active { lumens } else { 0.0 },
                range,
                radius: 0.16,
                inner_angle,
                outer_angle,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(origin).looking_at(target, Vec3::Y),
            ChildOf(root),
        ));
    }
}

#[derive(Clone, Copy, Debug)]
struct CurbCarSpec {
    cell: Point,
    wx: f64,
    wz: f64,
    fx: f32,
    fz: f32,
    yaw_j: f32,
    model: usize,
    paint_idx: usize,
    label: &'static str,
}

fn facing_from_forward(fx: f32, fz: f32) -> u8 {
    if fx.abs() >= fz.abs() {
        if fx >= 0.0 { 1 } else { 3 }
    } else if fz >= 0.0 {
        2
    } else {
        0
    }
}

fn collect_non_grid_curb_cars(
    world: &Sandbox,
    region: &RegionalWorld,
    coord: ChunkCoord,
) -> Vec<CurbCarSpec> {
    let slots = worldgen::regional::nav_topology::non_grid_curb_car_slots_in_chunk(region, coord);
    if slots.is_empty() {
        return Vec::new();
    }
    let pinned = world.pinned_legacy_building();
    let mut kept_entries: Vec<[f64; 2]> = Vec::new();
    let mut push_entry = |min: Point, max: Point, door_x: i32| {
        kept_entries.extend(super::site_frontage::site_crosswalk_points(
            world, region, min, max, door_x,
        ));
    };
    for site in region.third_places() {
        if !region.is_legacy_building_suppressed(site.id, pinned) {
            push_entry(site.min, site.max, (site.min.x + site.max.x) / 2);
        }
    }
    for site in region.modular_variants() {
        if !region.is_legacy_building_suppressed(site.id, pinned) {
            push_entry(site.min, site.max, (site.min.x + site.max.x) / 2);
        }
    }
    for unit in region.nts_micro_units() {
        if !region.is_legacy_building_suppressed(unit.id, pinned) {
            push_entry(unit.min, unit.max, (unit.min.x + unit.max.x) / 2);
        }
    }
    let mut specs = Vec::with_capacity(slots.len());
    for slot in slots {
        let wx = slot.center[0];
        let wz = slot.center[1];
        let tx = slot.forward[0];
        let tz = slot.forward[1];
        let hits_kept = [-2.0_f64, 0.0, 2.0].into_iter().any(|s| {
            let p = Point::new((wx + tx * s).round() as i32, (wz + tz * s).round() as i32);
            world.effective_building_id_at(p).is_some()
        }) || kept_entries
            .iter()
            .any(|e| (e[0] - wx).hypot(e[1] - wz) < 6.0);
        if hits_kept {
            continue;
        }
        specs.push(CurbCarSpec {
            cell: slot.cell,
            wx,
            wz,
            fx: tx as f32,
            fz: tz as f32,
            yaw_j: slot.yaw_jitter,
            model: usize::from(slot.model_variant) % 4,
            paint_idx: usize::from(slot.paint_idx) % 6,
            label: slot.label(),
        });
    }
    specs
}

/// Deterministically register nearby v300 curb sedans, legacy parking bay vehicles, and RV turnout
/// sites into `world.parking` so walking up to a visible curb vehicle and pressing `[E]` boards it.
pub(crate) fn ensure_nearby_curb_vehicles(world: &mut Sandbox) {
    let center = world.player().chunk();
    let mut to_register: Vec<(Point, u8, VehicleKind)> = Vec::new();
    if let WorldSource::Region(region) = world.worldgen() {
        let ng_enabled = region.features().non_grid_towns;
        for dz in -1..=1 {
            for dx in -1..=1 {
                let coord = ChunkCoord::new(center.x + dx, center.y + dz);
                let ng_in_core = ng_enabled && region.chunk_inside_non_grid_town_core(coord);
                let ng_mask = ng_enabled.then(|| {
                    (
                        region.non_grid_road_edges_in_chunk(coord),
                        region.non_grid_parcels_in_chunk(coord),
                    )
                });
                for bay in region.parking_bays_in_chunk(coord) {
                    if ng_in_core
                        || ng_mask.as_ref().is_some_and(|(roads, parcels)| {
                            super::chunk::tile_inside_non_grid_footprint(bay.center, roads, parcels)
                        })
                    {
                        continue;
                    }
                    let Some(car) = bay.vehicle else { continue };
                    let forward = Vec3::new(bay.forward[0] as f32, 0.0, bay.forward[1] as f32);
                    let front = if car.reversed { -forward } else { forward };
                    to_register.push((
                        bay.center,
                        facing_from_forward(front.x, front.z),
                        VehicleKind::Car,
                    ));
                }
                if ng_enabled {
                    for spec in collect_non_grid_curb_cars(world, region, coord) {
                        to_register.push((
                            spec.cell,
                            facing_from_forward(spec.fx, spec.fz),
                            VehicleKind::Car,
                        ));
                    }
                }
                for site in region.rv_sites_in_chunk(coord) {
                    if ng_in_core
                        || ng_mask.as_ref().is_some_and(|(roads, parcels)| {
                            super::chunk::tile_inside_non_grid_footprint(
                                site.center,
                                roads,
                                parcels,
                            )
                        })
                    {
                        continue;
                    }
                    to_register.push((
                        site.center,
                        facing_from_forward(site.forward[0] as f32, site.forward[1] as f32),
                        VehicleKind::Rv,
                    ));
                }
            }
        }
    }
    for (at, facing, kind) in to_register {
        world.parking.ensure_curb_vehicle(at, facing, kind);
    }
}

pub(crate) fn register_nearby_curb_vehicles(
    mut expedition: ResMut<Expedition>,
    mut last_chunk: Local<Option<ChunkCoord>>,
) {
    let chunk = expedition.world.player().chunk();
    if *last_chunk != Some(chunk) {
        *last_chunk = Some(chunk);
        ensure_nearby_curb_vehicles(&mut expedition.world);
    }
}

#[derive(Default)]
pub(super) struct StreetVehicles {
    bodies: [[Handle<WorldAsset>; 6]; 4],
    sedan_taillamp_meshes: Vec<Handle<Mesh>>,
    sedan_glass_meshes: Vec<Handle<Mesh>>,
    rv_body: Handle<WorldAsset>,
    rv_roof: Handle<WorldAsset>,
    islands: islands::Models,
}

impl StreetVehicles {
    pub fn load(server: &AssetServer) -> Self {
        let mut sedan_taillamp_meshes = Vec::with_capacity(12);
        let mut sedan_glass_meshes = Vec::with_capacity(12);
        for paint_idx in 0..6 {
            sedan_taillamp_meshes.push(
                server.load(
                    GltfAssetLabel::Primitive {
                        mesh: paint_idx,
                        primitive: 8,
                    }
                    .from_asset("kits/models/street-sedan.glb"),
                ),
            );
            sedan_taillamp_meshes.push(
                server.load(
                    GltfAssetLabel::Primitive {
                        mesh: paint_idx,
                        primitive: 7,
                    }
                    .from_asset(SEDAN_INTERIOR),
                ),
            );
            sedan_glass_meshes.push(
                server.load(
                    GltfAssetLabel::Primitive {
                        mesh: paint_idx,
                        primitive: 6,
                    }
                    .from_asset("kits/models/street-sedan.glb"),
                ),
            );
            sedan_glass_meshes.push(
                server.load(
                    GltfAssetLabel::Primitive {
                        mesh: paint_idx,
                        primitive: 1,
                    }
                    .from_asset(SEDAN_ROOF),
                ),
            );
        }
        Self {
            bodies: [
                "street-sedan.glb",
                "street-cargo-van.glb",
                "street-wagon.glb",
                "street-compact.glb",
            ]
            .map(|file| {
                std::array::from_fn(|i| {
                    server.load(GltfAssetLabel::Scene(i).from_asset(format!("kits/models/{file}")))
                })
            }),
            sedan_taillamp_meshes,
            sedan_glass_meshes,
            rv_body: server.load(GltfAssetLabel::Scene(0).from_asset(RV_BODY)),
            rv_roof: server.load(GltfAssetLabel::Scene(0).from_asset(RV_ROOF)),
            islands: islands::Models::load(server),
        }
    }

    pub fn draw(
        &self,
        world: &Sandbox,
        coord: ChunkCoord,
        commands: &mut Commands,
        parent: Entity,
        paint: &mut Batch,
    ) {
        let WorldSource::Region(region) = world.worldgen() else {
            return;
        };
        let ng_enabled = region.features().non_grid_towns;
        let ng_in_core = ng_enabled && region.chunk_inside_non_grid_town_core(coord);
        let ng_mask = ng_enabled.then(|| {
            (
                region.non_grid_road_edges_in_chunk(coord),
                region.non_grid_parcels_in_chunk(coord),
            )
        });
        for bay in region.parking_bays_in_chunk(coord) {
            if ng_in_core
                || ng_mask.as_ref().is_some_and(|(roads, parcels)| {
                    super::chunk::tile_inside_non_grid_footprint(bay.center, roads, parcels)
                })
            {
                continue;
            }
            let bay_y = terrain_y(
                world,
                coord.origin(),
                (bay.center.x - coord.origin().x) as f32,
                (bay.center.y - coord.origin().y) as f32,
            );
            let center =
                ground(bay.center) - ground(coord.origin()) + Vec3::Y * (bay_y + PAVEMENT_HEIGHT);
            let forward = Vec3::new(bay.forward[0] as f32, 0., bay.forward[1] as f32);
            let right = Vec3::new(forward.z, 0., -forward.x);
            if bay.needs_paint {
                // Adjacent bays share the same edge. Each line ends before the apron.
                let length = 4.62;
                let tint = color([0.72, 0.70, 0.59], 0.90);
                for sign in [-1., 1.] {
                    paint.horizontal(
                        center + right * sign * 1.455 + forward * 0.055 + Vec3::Y * 0.008,
                        Vec2::new(
                            right.x.abs() * 0.075 + forward.x.abs() * length,
                            right.z.abs() * 0.075 + forward.z.abs() * length,
                        ),
                        tint,
                    );
                }
            }
            if bay.has_wheel_stop(world.seed()) {
                let at = center + forward * 2.26;
                let rotation = Quat::from_rotation_y(forward.x.atan2(forward.z));
                paint.oriented_box(
                    at + Vec3::Y * 0.049,
                    Vec3::new(1.65, 0.098, 0.23),
                    rotation,
                    color([0.58, 0.57, 0.52], 1.0),
                );
                paint.oriented_box(
                    at + Vec3::Y * 0.121,
                    Vec3::new(1.57, 0.046, 0.17),
                    rotation,
                    color([0.73, 0.71, 0.64], 1.0),
                );
                for side in [-0.55, 0.55] {
                    paint.horizontal(
                        at + right * side + Vec3::Y * 0.147,
                        Vec2::splat(0.048),
                        color([0.27, 0.27, 0.25], 1.0),
                    );
                }
            }
            let Some(car) = bay.vehicle else { continue };
            let model = match car.body {
                ParkedBody::Sedan => 0,
                ParkedBody::CargoVan => 1,
                ParkedBody::Wagon => 2,
                ParkedBody::Compact => 3,
            };
            let front = if car.reversed { -forward } else { forward };
            let mut entity_cmd = commands.spawn((
                Name::new(match car.body {
                    ParkedBody::Sedan => "Parked sedan",
                    ParkedBody::CargoVan => "Parked cargo van",
                    ParkedBody::Wagon => "Parked station wagon",
                    ParkedBody::Compact => "Parked compact hatchback",
                }),
                WorldAssetRoot(self.bodies[model][usize::from(car.paint)].clone()),
                ChildOf(parent),
                Transform::from_translation(center + right * f32::from(car.offset_cm) * 0.01)
                    .with_rotation(Quat::from_rotation_y(front.x.atan2(front.z))),
                Visibility::Inherited,
            ));
            if car.body == ParkedBody::Sedan {
                entity_cmd.insert(ParkedSedanBay(bay.center));
            }
        }
        // Parallel-park clearcoated multi-paint GLB vehicles along non-grid curbs driven 1:1 by
        // shared `worldgen::regional::nav_topology::non_grid_curb_car_slots_in_chunk`.
        if ng_enabled {
            let origin = coord.origin();
            for spec in collect_non_grid_curb_cars(world, region, coord) {
                let local_x = (spec.wx - f64::from(origin.x)) as f32;
                let local_z = (spec.wz - f64::from(origin.y)) as f32;
                let car_y = terrain_y(world, origin, local_x, local_z) + 0.028;
                commands.spawn((
                    Name::new(spec.label),
                    ParkedSedanBay(spec.cell),
                    WorldAssetRoot(self.bodies[spec.model][spec.paint_idx].clone()),
                    ChildOf(parent),
                    Transform::from_translation(Vec3::new(local_x, car_y, local_z))
                        .with_rotation(Quat::from_rotation_y(spec.fx.atan2(spec.fz) + spec.yaw_j)),
                    Visibility::Inherited,
                ));
            }
        }
        for site in region.rv_sites_in_chunk(coord) {
            if ng_in_core
                || ng_mask.as_ref().is_some_and(|(roads, parcels)| {
                    super::chunk::tile_inside_non_grid_footprint(site.center, roads, parcels)
                })
            {
                continue;
            }
            let rv_y = terrain_y(
                world,
                coord.origin(),
                (site.center.x - coord.origin().x) as f32,
                (site.center.y - coord.origin().y) as f32,
            );
            let center =
                ground_rel(site.center, coord.origin()) + Vec3::Y * (rv_y + PAVEMENT_HEIGHT);
            let fwd = Vec3::new(site.forward[0] as f32, 0.0, site.forward[1] as f32);
            let rot = Quat::from_rotation_y((-fwd.x).atan2(-fwd.z));
            // Compact gravel/concrete camp-bay apron underneath every RV turnout aligned with RV yaw.
            paint.oriented_box(
                center - Vec3::Y * (PAVEMENT_HEIGHT * 0.45),
                Vec3::new(4.8, 0.07, 9.6),
                rot,
                color([0.46, 0.45, 0.41], 1.0),
            );
            paint.oriented_box(
                center - Vec3::Y * (PAVEMENT_HEIGHT * 0.25) + rot * Vec3::new(0.0, 0.0, -4.25),
                Vec3::new(2.2, 0.12, 0.22),
                rot,
                color([0.68, 0.67, 0.63], 1.0),
            );
            let rv_root = commands
                .spawn((
                    Name::new("Parked RV"),
                    ParkedRvBay(site.center),
                    WorldAssetRoot(self.rv_body.clone()),
                    ChildOf(parent),
                    Transform::from_translation(center).with_rotation(rot),
                    Visibility::Inherited,
                ))
                .id();
            commands.spawn((
                WorldAssetRoot(self.rv_roof.clone()),
                VehicleCutawayRoof(VehicleCutawayKind::Rv),
                VehicleCutawayOwner(VehicleCutawayTarget::RvBay(site.center)),
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(rv_root),
            ));
        }
        self.islands.draw(region, coord, commands, parent, paint);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DrivenVisualKind {
    Car,
    Rv,
    Bicycle,
}

/// Live smoothed render-local pose of the player's active car, RV, or bicycle, published every
/// frame by `parking::sync` strictly before `follow_explorer` so the seated driver and ArchViz
/// chase camera stay rigidly locked to the rendered vehicle mesh at every speed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SmoothedActiveVehicle {
    pub kind: DrivenVisualKind,
    pub vehicle_id: Option<u32>,
    pub render_origin: Point,
    pub smooth_pose: Transform,
    /// Continuous travel heading in radians (`+Z` forward: `dx.atan2(dz)`).
    pub heading_rad: f32,
}

/// Interior headliner/soffit height (`m`) of `kits/models/street-sedan.glb` (`roof tri[80..81]`).
#[cfg(test)]
pub(crate) const SEDAN_INTERIOR_ROOF_SOFFIT_Y_M: f32 = 1.390;
/// Exterior roof panel height (`m`) of `kits/models/street-sedan.glb` (`roof tri[84..85]`).
#[cfg(test)]
pub(crate) const SEDAN_EXTERIOR_ROOF_Y_M: f32 = 1.425;
/// Cabin carpet floor pan elevation (`m`) of `kits/models/street-sedan.glb`.
#[cfg(test)]
pub(crate) const SEDAN_CABIN_FLOOR_Y_M: f32 = 0.340;
/// Seated CC0 hip drop (`m`) applied by `explorer_figure.rs` when `gait.seated == 1.0`.
#[cfg(test)]
pub(crate) const SEATED_DRIVER_HIPS_DROP_M: f32 = 0.340;
/// Standing CC0 body scalp height (`m`) (`cc0_human_v3_sculpt_lod0.glb` `max.y = 1.718`).
#[cfg(test)]
pub(crate) const CC0_STANDING_HEAD_TOP_Y_M: f32 = 1.718;
/// Standing CC0 tallest hairstyle crown (`m`) across all 48 modular hairstyles (`1.775`).
#[cfg(test)]
pub(crate) const CC0_STANDING_TALLEST_HAIR_CROWN_Y_M: f32 = 1.775;

/// Rear trunk paint plane `Z` (`m`) of `street-sedan.glb` (`rear-paint tri[49..51]`).
#[cfg(test)]
pub(crate) const SEDAN_REAR_TRUNK_PLANE_Z_M: f32 = -2.440;
/// Rear trunk lateral half-width (`m`) of `street-sedan.glb` at `z = -2.440`.
#[cfg(test)]
pub(crate) const SEDAN_REAR_TRUNK_HALF_WIDTH_M: f32 = 0.805;
/// Clean rear tail-lamp lens plane `Z` (`m`) proud by `+8 mm` of the `-2.440 m` trunk face
/// (eliminates coplanar z-fighting red streak on the left rear trunk corner).
pub(crate) const SEDAN_TAILLAMP_PROUD_Z_M: f32 = -2.448;
/// Symmetric outer tail-lamp housing half-width (`m`) inset `9 mm` inside the `±0.805 m`
/// rear trunk corner seam so left and right tail housings sit flush and symmetric.
pub(crate) const SEDAN_TAILLAMP_FLUSH_HALF_WIDTH_M: f32 = 0.796;

/// Clean up `street-sedan.glb` / `street-sedan-interior.glb` tail-lamp geometry in place so
/// rear lens faces sit cleanly proud (`-2.448 m` vs `-2.440 m` trunk fascia, zero z-fighting
/// red streak) and outer edges sit flush & symmetric (`|x| <= 0.796 m < 0.805 m` trunk corner).
pub(crate) fn fix_sedan_taillamp_mesh(mesh: &mut Mesh) -> usize {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    else {
        return 0;
    };
    let mut adjusted = 0usize;
    for p in positions.iter_mut() {
        let mut changed = false;
        if p[2] < -2.420 && (p[2] - SEDAN_TAILLAMP_PROUD_Z_M).abs() > 1e-5 {
            p[2] = SEDAN_TAILLAMP_PROUD_Z_M;
            changed = true;
        }
        if p[0].abs() > SEDAN_TAILLAMP_FLUSH_HALF_WIDTH_M + 1e-4 {
            p[0] = p[0].signum() * SEDAN_TAILLAMP_FLUSH_HALF_WIDTH_M;
            changed = true;
        }
        if changed {
            adjusted += 1;
        }
    }
    adjusted
}

/// Tune the loaded textured `street-sedan.glb` / `street-sedan-roof.glb` `dark_glass` material
/// in place for subtle dark-smoke automotive tint and crisp glossy sky/sun specular reflectivity
/// (`0` new untextured `StandardMaterial` literals for `G6`, `0` new material allocations for `G5`).
pub(crate) fn polish_sedan_dark_glass_material(mat: &mut StandardMaterial) {
    mat.base_color = Color::srgba(0.09, 0.13, 0.18, 0.76);
    mat.perceptual_roughness = 0.12;
    mat.metallic = 0.18;
    mat.reflectance = 0.92;
    mat.clearcoat = 0.90;
    mat.clearcoat_perceptual_roughness = 0.06;
    mat.alpha_mode = AlphaMode::Blend;
    mat.double_sided = false;
    mat.cull_mode = Some(Face::Back);
}

#[derive(Default)]
pub(crate) struct SedanVisualPolishState {
    polished_taillamp_meshes: HashSet<AssetId<Mesh>>,
    polished_glass_mats: HashSet<AssetId<StandardMaterial>>,
    pending_glass_mats: Vec<Handle<StandardMaterial>>,
}

#[derive(SystemParam)]
pub(crate) struct SedanPolishParams<'w, 's> {
    meshes: Option<ResMut<'w, Assets<Mesh>>>,
    materials: Option<ResMut<'w, Assets<StandardMaterial>>>,
    glass_entities: Query<
        'w,
        's,
        (&'static Mesh3d, &'static MeshMaterial3d<StandardMaterial>),
        Or<(Added<Mesh3d>, Added<MeshMaterial3d<StandardMaterial>>)>,
    >,
    state: Local<'s, SedanVisualPolishState>,
}

fn polish_loaded_sedan_visuals(assets: &StreetVehicles, params: &mut SedanPolishParams<'_, '_>) {
    if let Some(meshes) = params.meshes.as_deref_mut()
        && params.state.polished_taillamp_meshes.len() < assets.sedan_taillamp_meshes.len()
    {
        for handle in &assets.sedan_taillamp_meshes {
            let id = handle.id();
            if params.state.polished_taillamp_meshes.contains(&id) {
                continue;
            }
            if let Some(mut mesh) = meshes.get_mut(handle) {
                fix_sedan_taillamp_mesh(&mut mesh);
                params.state.polished_taillamp_meshes.insert(id);
            }
        }
    }

    if !assets.sedan_glass_meshes.is_empty() {
        for (mesh3d, mat3d) in &params.glass_entities {
            let mid = mesh3d.0.id();
            if assets.sedan_glass_meshes.iter().any(|h| h.id() == mid) {
                let mat_id = mat3d.0.id();
                if !params.state.polished_glass_mats.contains(&mat_id)
                    && !params
                        .state
                        .pending_glass_mats
                        .iter()
                        .any(|h| h.id() == mat_id)
                {
                    params.state.pending_glass_mats.push(mat3d.0.clone());
                }
            }
        }
        if let Some(materials) = params.materials.as_deref_mut()
            && !params.state.pending_glass_mats.is_empty()
        {
            let mut still_pending = Vec::new();
            let pending = std::mem::take(&mut params.state.pending_glass_mats);
            for handle in pending {
                let id = handle.id();
                if params.state.polished_glass_mats.contains(&id) {
                    continue;
                }
                if let Some(mut mat) = materials.get_mut(&handle) {
                    polish_sedan_dark_glass_material(&mut mat);
                    params.state.polished_glass_mats.insert(id);
                } else {
                    still_pending.push(handle);
                }
            }
            params.state.pending_glass_mats = still_pending;
        }
    }
}

impl SmoothedActiveVehicle {
    /// Local seated driver offset inside the vehicle mesh coordinate frame.
    /// For `Car`, sits cleanly inside the `street-sedan.glb` cabin (`y = -0.11 m` -> seated CC0
    /// hips `0.457 m` above the `0.340 m` floor pan, scalp `1.268 m` aligned with the `1.280 m`
    /// headrest, and tallest modular hair crown `1.325 m` with `0.065 m >= 0.06 m` clearance
    /// below the `1.390 m` interior roof soffit and `0.100 m` below the `1.425 m` roof panel).
    #[inline]
    pub(crate) fn local_driver_seat(kind: DrivenVisualKind) -> Vec3 {
        match kind {
            DrivenVisualKind::Car => Vec3::new(0.42, -0.11, -0.02),
            DrivenVisualKind::Rv => Vec3::new(-0.54, 0.49, -1.68),
            DrivenVisualKind::Bicycle => Vec3::new(0.0, 0.56, -0.08),
        }
    }

    /// Computed `(seated_body_head_top_y, seated_tallest_hair_crown_y)` in sedan-local meters
    /// for the seated CC0 driver (`height_scale = 1.0`, `SEATED_DRIVER_HIPS_DROP_M = 0.340 m`).
    #[cfg(test)]
    #[inline]
    pub(crate) fn sedan_seated_driver_head_and_hair_top_y() -> (f32, f32) {
        let seat_y = Self::local_driver_seat(DrivenVisualKind::Car).y;
        (
            seat_y + CC0_STANDING_HEAD_TOP_Y_M - SEATED_DRIVER_HIPS_DROP_M,
            seat_y + CC0_STANDING_TALLEST_HAIR_CROWN_Y_M - SEATED_DRIVER_HIPS_DROP_M,
        )
    }

    /// Driver position in `origin`-local coordinates derived directly from `smooth_pose`.
    #[inline]
    pub(crate) fn rider_position(&self, origin: Point) -> Vec3 {
        let rebase = if self.render_origin != origin {
            ground_rel(self.render_origin, origin)
        } else {
            Vec3::ZERO
        };
        self.smooth_pose.translation
            + rebase
            + self.smooth_pose.rotation * Self::local_driver_seat(self.kind)
    }
}

#[derive(Resource, Clone, Debug)]
pub(crate) struct ActiveVehicleSmoothPose {
    pub active: Option<SmoothedActiveVehicle>,
    smooth_world_pos: Vec3,
    last_render_origin: Point,
    smooth_yaw_rad: f32,
    trail: VecDeque<Point>,
    last_step_elapsed_s: Option<f64>,
}

impl Default for ActiveVehicleSmoothPose {
    fn default() -> Self {
        Self {
            active: None,
            smooth_world_pos: Vec3::ZERO,
            last_render_origin: Point::new(0, 0),
            smooth_yaw_rad: 0.0,
            trail: VecDeque::new(),
            last_step_elapsed_s: None,
        }
    }
}

impl ActiveVehicleSmoothPose {
    /// Return the live smoothed vehicle pose only if it matches `world`'s currently active
    /// driven or cutaway vehicle (preventing stale poses on alight or vehicle switch).
    pub(crate) fn matching(&self, world: &Sandbox) -> Option<SmoothedActiveVehicle> {
        let v = self.active?;
        if let Some(driven) = world.driven_vehicle() {
            let expected_kind = match driven.kind {
                VehicleKind::Car => DrivenVisualKind::Car,
                VehicleKind::Rv => DrivenVisualKind::Rv,
                VehicleKind::Bicycle => DrivenVisualKind::Bicycle,
                _ => return None,
            };
            return (v.kind == expected_kind && v.vehicle_id == Some(driven.vehicle_id))
                .then_some(v);
        }
        match world.vehicle_cutaway_target()? {
            VehicleCutawayKind::Car => (v.kind == DrivenVisualKind::Car).then_some(v),
            VehicleCutawayKind::Rv => (v.kind == DrivenVisualKind::Rv).then_some(v),
            _ => None,
        }
    }

    /// Advance the authoritative smoothed vehicle pose (position + continuous road-tangent /
    /// lookahead chord yaw) at most once per simulation timestamp `elapsed_s` so both
    /// `follow_explorer` (driver seat + ArchViz chase camera) and `parking::sync` (vehicle mesh)
    /// share the exact same transform with zero frame lag and zero schedule ambiguity.
    pub(crate) fn step_for_frame(
        &mut self,
        expedition: &Expedition,
        horizon_nav: Option<&crate::HorizonNavState>,
        dt: f32,
        elapsed_s: f64,
    ) -> Option<SmoothedActiveVehicle> {
        let world = &expedition.world;
        let origin = expedition.render_origin;
        if self.last_step_elapsed_s == Some(elapsed_s)
            && let Some(existing) = self.matching(world)
            && existing.render_origin == origin
        {
            return Some(existing);
        }
        let Some(active) = active_vehicle_pose(world, origin) else {
            self.active = None;
            self.trail.clear();
            self.last_step_elapsed_s = Some(elapsed_s);
            return None;
        };

        let ahead_pts = collect_route_lookahead(expedition, horizon_nav, 12);
        let same_vehicle = self
            .active
            .is_some_and(|v| v.kind == active.kind && v.vehicle_id == active.vehicle_id);

        if !same_vehicle {
            let init_fwd =
                compute_lookahead_chord_forward(active.point, &ahead_pts, &[], active.forward);
            let init_yaw = init_fwd[0].atan2(init_fwd[1]);
            self.smooth_world_pos = active.pose.translation;
            self.last_render_origin = origin;
            self.smooth_yaw_rad = init_yaw;
            self.trail.clear();
            self.trail.push_back(active.point);
        } else {
            if self
                .trail
                .back()
                .is_some_and(|&last| crate::manhattan(last, active.point) > 12)
            {
                self.trail.clear();
            }
            if self.trail.back() != Some(&active.point) {
                if self.trail.len() >= 10 {
                    self.trail.pop_front();
                }
                self.trail.push_back(active.point);
            }
            let trail_slice: Vec<Point> = self.trail.iter().copied().collect();
            let target_fwd = compute_lookahead_chord_forward(
                active.point,
                &ahead_pts,
                &trail_slice,
                active.forward,
            );
            let target_yaw = target_fwd[0].atan2(target_fwd[1]);

            if self.last_render_origin != origin {
                let shift = ground_rel(self.last_render_origin, origin);
                self.smooth_world_pos.x += shift.x;
                self.smooth_world_pos.z += shift.z;
                self.last_render_origin = origin;
            }
            let clamped_dt = dt.clamp(0.0, 0.1);
            let jump_dist = self.smooth_world_pos.distance(active.pose.translation);
            if jump_dist > 12.0 || clamped_dt <= 0.0 {
                self.smooth_world_pos = active.pose.translation;
                self.smooth_yaw_rad = target_yaw;
            } else {
                let pos_alpha = 1.0 - (-clamped_dt * 14.0).exp();
                self.smooth_world_pos = self
                    .smooth_world_pos
                    .lerp(active.pose.translation, pos_alpha);
                self.smooth_yaw_rad =
                    damp_yaw_shortest_rad(self.smooth_yaw_rad, target_yaw, clamped_dt, 9.0);
            }
        }

        let render_dx = self.smooth_world_pos.x;
        let render_dz = self.smooth_world_pos.z;
        let smooth_pose = vehicle_grounded_pose_for_world(
            world,
            origin,
            active.kind,
            render_dx,
            render_dz,
            self.smooth_yaw_rad,
            world.driven_vehicle().is_some(),
        );
        let smoothed = SmoothedActiveVehicle {
            kind: active.kind,
            vehicle_id: active.vehicle_id,
            render_origin: origin,
            smooth_pose,
            heading_rad: self.smooth_yaw_rad,
        };
        self.active = Some(smoothed);
        self.last_step_elapsed_s = Some(elapsed_s);
        Some(smoothed)
    }
}

#[inline]
fn normalize_xz(dx: f32, dz: f32) -> Option<[f32; 2]> {
    let len = dx.hypot(dz);
    (len > 1e-4 && len.is_finite()).then(|| [dx / len, dz / len])
}

/// Shortest-angle exponential yaw damping in radians, wrapped cleanly to `[-PI, PI]`.
pub(crate) fn damp_yaw_shortest_rad(
    current_rad: f32,
    target_rad: f32,
    dt: f32,
    rate_hz: f32,
) -> f32 {
    let pi = std::f32::consts::PI;
    let tau = std::f32::consts::TAU;
    let delta = (target_rad - current_rad + pi).rem_euclid(tau) - pi;
    let dt = dt.clamp(0.0, 0.1);
    let alpha = if dt <= 0.0 || rate_hz <= 0.0 {
        0.0
    } else {
        1.0 - (-dt * rate_hz).exp()
    };
    (current_rad + delta * alpha + pi).rem_euclid(tau) - pi
}

/// Vehicle mesh rotation quaternion from continuous `+Z` travel heading `heading_rad`.
#[cfg(test)]
#[inline]
pub(crate) fn vehicle_mesh_rotation(kind: DrivenVisualKind, heading_rad: f32) -> Quat {
    match kind {
        // street-sedan & bicycle are +Z forward; vehicle-rv is -Z forward
        DrivenVisualKind::Car | DrivenVisualKind::Bicycle => Quat::from_rotation_y(heading_rad),
        DrivenVisualKind::Rv => Quat::from_rotation_y(heading_rad + std::f32::consts::PI),
    }
}

/// Positive tire-on-road vertical contact offset (`m`) so driven tires sit cleanly on top of
/// asphalt/non-grid/terrain surfaces without sinking or z-fighting.
pub(crate) const DRIVEN_TIRE_CONTACT_OFFSET_M: f32 = 0.035;

/// Whether a driven or active sedan should render its complete closed exterior
/// (`kits/models/street-sedan.glb`, with intact rear windshield & outer beltline) rather than the
/// top-down ISO cutaway (`SEDAN_INTERIOR` + `SEDAN_ROOF`).
#[inline]
pub(crate) fn should_use_closed_exterior_sedan(
    camera_mode: crate::CameraMode,
    force_exterior: bool,
) -> bool {
    camera_mode == crate::CameraMode::ArchVizPerspective || force_exterior
}

/// Compute a slope-conforming, wheel-grounded vehicle `Transform` from exact ground heights across
/// the vehicle's center, all four wheel contact patches, and front/rear bumper overhangs so tires
/// and chassis never sink below road grade, curbs, or terrain slopes.
pub(crate) fn compute_vehicle_wheel_grounded_pose(
    kind: DrivenVisualKind,
    center_x: f32,
    center_z: f32,
    heading_rad: f32,
    tire_clearance_m: f32,
    sample_surface_y: impl Fn(f32, f32) -> f32,
) -> Transform {
    let (half_x, half_z, overhang_z, bumper_bottom_y) = match kind {
        DrivenVisualKind::Car => (0.80_f32, 1.44_f32, 2.34_f32, 0.19_f32),
        DrivenVisualKind::Rv => (1.05_f32, 2.45_f32, 3.60_f32, 0.28_f32),
        DrivenVisualKind::Bicycle => (0.12_f32, 0.65_f32, 0.85_f32, 0.16_f32),
    };
    let (sin_h, cos_h) = heading_rad.sin_cos();
    // Travel frame (`+Z` forward, `+X` left): matches `Quat::from_rotation_y(heading_rad)`.
    let sample_local = |lx: f32, lz: f32| -> f32 {
        let wx = center_x + lx * cos_h + lz * sin_h;
        let wz = center_z - lx * sin_h + lz * cos_h;
        sample_surface_y(wx, wz)
    };

    let yc = sample_local(0.0, 0.0);
    let y_fl = sample_local(half_x, half_z);
    let y_fr = sample_local(-half_x, half_z);
    let y_rl = sample_local(half_x, -half_z);
    let y_rr = sample_local(-half_x, -half_z);
    let y_fb = sample_local(0.0, overhang_z);
    let y_rb = sample_local(0.0, -overhang_z);

    let front_y = 0.5 * (y_fl + y_fr);
    let rear_y = 0.5 * (y_rl + y_rr);
    let left_y = 0.5 * (y_fl + y_rl);
    let right_y = 0.5 * (y_fr + y_rr);

    // Negative X rotation raises `+Z` (uphill); positive Z rotation raises `+X` (left side higher).
    const MAX_PITCH_RAD: f32 = 16.0_f32.to_radians();
    const MAX_ROLL_RAD: f32 = 12.0_f32.to_radians();
    let pitch = -((front_y - rear_y) / (2.0 * half_z))
        .atan()
        .clamp(-MAX_PITCH_RAD, MAX_PITCH_RAD);
    let roll = ((left_y - right_y) / (2.0 * half_x))
        .atan()
        .clamp(-MAX_ROLL_RAD, MAX_ROLL_RAD);

    let travel_rot = Quat::from_rotation_y(heading_rad)
        * Quat::from_rotation_x(pitch)
        * Quat::from_rotation_z(roll);

    // Enforce positive contact clearance at center + all 4 wheels + front/rear bumper overhangs.
    let clearance = tire_clearance_m.max(0.0);
    let mut base_y = yc + clearance;
    for (lx, lz, gy) in [
        (half_x, half_z, y_fl),
        (-half_x, half_z, y_fr),
        (half_x, -half_z, y_rl),
        (-half_x, -half_z, y_rr),
    ] {
        let dy = (travel_rot * Vec3::new(lx, 0.0, lz)).y;
        base_y = base_y.max(gy + clearance - dy);
    }
    for (lz, gy) in [(overhang_z, y_fb), (-overhang_z, y_rb)] {
        let dy = (travel_rot * Vec3::new(0.0, 0.0, lz)).y;
        base_y = base_y.max(gy + 0.02 - bumper_bottom_y - dy);
    }

    let mesh_rot = match kind {
        DrivenVisualKind::Car | DrivenVisualKind::Bicycle => travel_rot,
        DrivenVisualKind::Rv => travel_rot * Quat::from_rotation_y(std::f32::consts::PI),
    };
    Transform::from_xyz(center_x, base_y, center_z).with_rotation(mesh_rot)
}

pub(crate) fn vehicle_grounded_pose_for_world(
    world: &Sandbox,
    origin: Point,
    kind: DrivenVisualKind,
    render_dx: f32,
    render_dz: f32,
    heading_rad: f32,
    is_driven: bool,
) -> Transform {
    let clearance = if is_driven {
        DRIVEN_TIRE_CONTACT_OFFSET_M
    } else {
        PAVEMENT_HEIGHT.max(DRIVEN_TIRE_CONTACT_OFFSET_M)
    };
    compute_vehicle_wheel_grounded_pose(
        kind,
        render_dx,
        render_dz,
        heading_rad,
        clearance,
        |x, z| {
            let surf = crate::rendered_walkable_surface_y(world, origin, x, z);
            let raw = terrain_y(world, origin, x, z);
            surf.max(raw)
        },
    )
}

/// Sample the nearest road centerline tangent (`NonGridRoadEdge` or regional `RoadLink`) around
/// `pos`, sign-aligned with `hint_fwd`, avoiding 90° cardinal snapping on angled roads.
pub(crate) fn road_tangent_forward_at(
    world: &Sandbox,
    pos: Point,
    hint_fwd: [f32; 2],
) -> Option<[f32; 2]> {
    let hint = normalize_xz(hint_fwd[0], hint_fwd[1])?;
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let wx = f64::from(pos.x);
    let wz = f64::from(pos.y);
    let max_d2 = 12.0 * 12.0;
    let mut best: Option<(f64, f64, f64)> = None;

    if region.features().non_grid_towns {
        let cc = pos.chunk();
        for dz in -1..=1 {
            for dx in -1..=1 {
                for edge in
                    region.non_grid_road_edges_iter_in_chunk(ChunkCoord::new(cc.x + dx, cc.y + dz))
                {
                    for seg in edge.points.windows(2) {
                        let vx = seg[1][0] - seg[0][0];
                        let vz = seg[1][1] - seg[0][1];
                        let l2 = vx * vx + vz * vz;
                        if l2 < 1e-4 {
                            continue;
                        }
                        let t =
                            (((wx - seg[0][0]) * vx + (wz - seg[0][1]) * vz) / l2).clamp(0.0, 1.0);
                        let px = seg[0][0] + vx * t;
                        let pz = seg[0][1] + vz * t;
                        let d2 = (wx - px) * (wx - px) + (wz - pz) * (wz - pz);
                        if d2 <= max_d2 && best.is_none_or(|b| d2 < b.0) {
                            let inv_l = l2.sqrt().recip();
                            let tx = vx * inv_l;
                            let tz = vz * inv_l;
                            let dot = tx * f64::from(hint[0]) + tz * f64::from(hint[1]);
                            if dot.abs() >= 0.25 {
                                let sign = if dot < 0.0 { -1.0 } else { 1.0 };
                                best = Some((d2, tx * sign, tz * sign));
                            }
                        }
                    }
                }
            }
        }
    }

    if best.is_none() {
        for road in region.atlas().roads() {
            for seg in road.points.windows(2) {
                let ax = f64::from(seg[0].x);
                let az = f64::from(seg[0].y);
                let bx = f64::from(seg[1].x);
                let bz = f64::from(seg[1].y);
                if wx < ax.min(bx) - 14.0
                    || wx > ax.max(bx) + 14.0
                    || wz < az.min(bz) - 14.0
                    || wz > az.max(bz) + 14.0
                {
                    continue;
                }
                let vx = bx - ax;
                let vz = bz - az;
                let l2 = vx * vx + vz * vz;
                if l2 < 1.0 {
                    continue;
                }
                let t = (((wx - ax) * vx + (wz - az) * vz) / l2).clamp(0.0, 1.0);
                let px = ax + vx * t;
                let pz = az + vz * t;
                let d2 = (wx - px) * (wx - px) + (wz - pz) * (wz - pz);
                if d2 <= max_d2 && best.is_none_or(|b| d2 < b.0) {
                    let inv_l = l2.sqrt().recip();
                    let tx = vx * inv_l;
                    let tz = vz * inv_l;
                    let dot = tx * f64::from(hint[0]) + tz * f64::from(hint[1]);
                    if dot.abs() >= 0.25 {
                        let sign = if dot < 0.0 { -1.0 } else { 1.0 };
                        best = Some((d2, tx * sign, tz * sign));
                    }
                }
            }
        }
    }

    best.and_then(|(_, tx, tz)| normalize_xz(tx as f32, tz as f32))
}

/// Compute a continuous travel-direction unit forward `[dx, dz]` from a multi-tile lookahead
/// route window (`ahead_pts`) and recent driven trail (`trail`), cancelling diagonal staircase
/// parity so diagonal roads drive at smooth continuous yaw instead of snapping 90° every tile.
pub(crate) fn compute_lookahead_chord_forward(
    pos: Point,
    ahead_pts: &[Point],
    trail: &[Point],
    fallback_fwd: [f32; 2],
) -> [f32; 2] {
    let mut ahead_opt: Option<Point> = None;
    for &pt in ahead_pts {
        let d = ((pt.x - pos.x) as f32).hypot((pt.y - pos.y) as f32);
        if d < 1.5 {
            continue;
        }
        ahead_opt = Some(pt);
        if d >= 5.5 {
            break;
        }
    }

    let mut behind_opt: Option<Point> = None;
    for &pt in trail.iter().rev() {
        let d = ((pos.x - pt.x) as f32).hypot((pos.y - pt.y) as f32);
        if d < 1.5 {
            continue;
        }
        behind_opt = Some(pt);
        if d >= 4.0 {
            break;
        }
    }

    if let Some(ahead) = ahead_opt {
        let fwd_dx = (ahead.x - pos.x) as f32;
        let fwd_dz = (ahead.y - pos.y) as f32;
        if let Some(behind) = behind_opt {
            let cdx = (ahead.x - behind.x) as f32;
            let cdz = (ahead.y - behind.y) as f32;
            if cdx.hypot(cdz) >= 2.0
                && (cdx * fwd_dx + cdz * fwd_dz) > 0.0
                && let Some(n) = normalize_xz(cdx, cdz)
            {
                return n;
            }
        }
        if let Some(n) = normalize_xz(fwd_dx, fwd_dz) {
            return n;
        }
    }

    if let Some(behind) = behind_opt
        && let Some(n) = normalize_xz((pos.x - behind.x) as f32, (pos.y - behind.y) as f32)
    {
        return n;
    }

    normalize_xz(fallback_fwd[0], fallback_fwd[1]).unwrap_or([0.0, 1.0])
}

fn collect_route_lookahead(
    expedition: &Expedition,
    horizon_nav: Option<&crate::HorizonNavState>,
    max_pts: usize,
) -> Vec<Point> {
    let mut out = Vec::with_capacity(max_pts);
    if let Some(lr) = horizon_nav.and_then(|n| n.long_route.as_ref()) {
        out.extend(lr.local_window.iter().copied().take(max_pts));
        if out.len() < max_pts && lr.macro_cursor < lr.macro_waypoints.len() {
            let need = max_pts - out.len();
            out.extend(
                lr.macro_waypoints[lr.macro_cursor..]
                    .iter()
                    .copied()
                    .take(need),
            );
        }
    } else if !expedition.path.is_empty() {
        out.extend(expedition.path.iter().copied().take(max_pts));
    }
    out
}

struct ActiveVehiclePose {
    kind: DrivenVisualKind,
    vehicle_id: Option<u32>,
    pose: Transform,
    forward: [f32; 2],
    paint: usize,
    point: Point,
}

fn facing_to_forward(facing: u8) -> [f32; 2] {
    match facing % 4 {
        0 => [0.0f32, -1.0],
        1 => [1.0, 0.0],
        2 => [0.0, 1.0],
        _ => [-1.0, 0.0],
    }
}

fn active_vehicle_pose(world: &Sandbox, origin: Point) -> Option<ActiveVehiclePose> {
    if let Some(driven) = world.driven_vehicle() {
        let visual_kind = match driven.kind {
            VehicleKind::Car => DrivenVisualKind::Car,
            VehicleKind::Rv => DrivenVisualKind::Rv,
            VehicleKind::Bicycle => DrivenVisualKind::Bicycle,
            _ => return None,
        };
        let raw_fwd = if driven.forward != [0, 0] {
            [driven.forward[0] as f32, driven.forward[1] as f32]
        } else {
            facing_to_forward(driven.facing)
        };
        let fwd = road_tangent_forward_at(world, driven.position, raw_fwd).unwrap_or(raw_fwd);
        let rel = ground_rel(driven.position, origin);
        let dx = rel.x;
        let dz = rel.z;
        let heading_rad = fwd[0].atan2(fwd[1]);
        let pose =
            vehicle_grounded_pose_for_world(world, origin, visual_kind, dx, dz, heading_rad, true);
        let paint = driven
            .bay_id
            .map_or(driven.vehicle_id as usize, |b| b as usize)
            % 6;
        return Some(ActiveVehiclePose {
            kind: visual_kind,
            vehicle_id: Some(driven.vehicle_id),
            pose,
            forward: fwd,
            paint,
            point: driven.position,
        });
    }

    let target = world.vehicle_cutaway_target()?;
    let (visual_kind, desired_kind) = match target {
        VehicleCutawayKind::Car => (DrivenVisualKind::Car, VehicleKind::Car),
        VehicleCutawayKind::Rv => (DrivenVisualKind::Rv, VehicleKind::Rv),
        _ => return None,
    };
    let vid = match target {
        VehicleCutawayKind::Car => world.active_car(),
        VehicleCutawayKind::Rv => world.active_rv(),
        _ => None,
    }
    .or_else(|| {
        world
            .parking
            .vehicles
            .values()
            .find(|v| v.kind == desired_kind)
            .map(|v| v.id)
    });
    let (point, facing, bay_id) = if let Some(vid) = vid
        && let Some(v) = world.parking.vehicles.get(&vid)
    {
        let pt = if v.in_use_by.is_some() {
            world.player()
        } else {
            v.parked_at
        };
        let best_facing = if v.facing < 4 {
            v.facing
        } else {
            v.bay_id
                .and_then(|bid| world.parking.bays.get(&bid).map(|b| b.facing))
                .unwrap_or(0)
        };
        (pt, best_facing, v.bay_id.unwrap_or(v.id) as usize)
    } else {
        (world.player(), 0, 0)
    };
    let fwd = if visual_kind == DrivenVisualKind::Rv
        && let sandbox_world::WorldSource::Region(region) = world.worldgen()
        && let Some(site) = region.rv_sites().iter().find(|s| s.center == point)
    {
        [site.forward[0] as f32, site.forward[1] as f32]
    } else {
        let raw = facing_to_forward(facing);
        road_tangent_forward_at(world, point, raw).unwrap_or(raw)
    };
    let rel = ground_rel(point, origin);
    let dx = rel.x;
    let dz = rel.z;
    let heading_rad = fwd[0].atan2(fwd[1]);
    let pose =
        vehicle_grounded_pose_for_world(world, origin, visual_kind, dx, dz, heading_rad, false);
    let paint = bay_id % 6;
    Some(ActiveVehiclePose {
        kind: visual_kind,
        vehicle_id: vid,
        pose,
        forward: fwd,
        paint,
        point,
    })
}

pub(crate) fn car_or_rv_rider_position(world: &Sandbox, origin: Point) -> Option<Vec3> {
    let active = active_vehicle_pose(world, origin)?;
    let local_seat = SmoothedActiveVehicle::local_driver_seat(active.kind);
    Some(active.pose.translation + active.pose.rotation * local_seat)
}

/// Resolve the seated driver world position directly from `ActiveVehicleSmoothPose` (the exact
/// smoothed vehicle mesh transform & continuous yaw) when live, falling back to stateless pose
/// only before the first `parking::sync` tick.
pub(crate) fn car_or_rv_rider_position_from_smooth(
    smooth: Option<&ActiveVehicleSmoothPose>,
    world: &Sandbox,
    origin: Point,
) -> Option<Vec3> {
    if let Some(live) = smooth.and_then(|s| s.matching(world)) {
        return Some(live.rider_position(origin));
    }
    car_or_rv_rider_position(world, origin)
}

pub(crate) fn car_or_rv_rider_forward(world: &Sandbox) -> Option<[f32; 2]> {
    Some(active_vehicle_pose(world, Point::new(0, 0))?.forward)
}

/// Hard cap on pooled ambient delivery-van and commuter-car entities reusing `StreetVehicles::bodies`
/// (`0` new textures, `0` per-frame despawn/respawn churn).
pub const MAX_AMBIENT_TRAFFIC_VEHICLES: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AmbientVehicleKind {
    FreightVan,
    CommuterCar,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AmbientVehicleSample {
    pub id: u64,
    pub kind: AmbientVehicleKind,
    pub model: usize,
    pub paint: usize,
    pub world_pos: Vec3,
    pub rotation: Quat,
}

/// Snap an ambient freight van or commuter car onto the nearest non-grid road travel lane
/// (aligning heading to the road tangent) and reject any position overlapping a building OBB.
fn snap_ambient_vehicle_to_road(
    world: &Sandbox,
    wx: f64,
    wz: f64,
    dir_x: f32,
    dir_z: f32,
) -> Option<(f64, f64, f32)> {
    let default_yaw = if dir_x.abs() + dir_z.abs() > 1e-3 {
        dir_x.atan2(dir_z)
    } else {
        0.0
    };
    let WorldSource::Region(region) = world.worldgen() else {
        return Some((wx, wz, default_yaw));
    };
    if !region.features().non_grid_towns {
        let pt = Point::new(wx.round() as i32, wz.round() as i32);
        return world
            .effective_building_id_at(pt)
            .is_none()
            .then_some((wx, wz, default_yaw));
    }
    let center_chunk = Point::new(wx.round() as i32, wz.round() as i32).chunk();
    let mut best: Option<(f64, f64, f64, f64, f64, f64)> = None;
    let max_snap_sq = 34.0 * 34.0;
    for dz in -1..=1 {
        for dx in -1..=1 {
            let nc = ChunkCoord::new(center_chunk.x + dx, center_chunk.y + dz);
            for edge in region.non_grid_road_edges_iter_in_chunk(nc) {
                if edge.tier == worldgen::regional::RoadTier::Alley {
                    continue;
                }
                let hw = f64::from(edge.tier.half_width_m());
                for seg in edge.points.windows(2) {
                    let vx = seg[1][0] - seg[0][0];
                    let vz = seg[1][1] - seg[0][1];
                    let l2 = vx * vx + vz * vz;
                    if l2 < 1e-4 {
                        continue;
                    }
                    let t = (((wx - seg[0][0]) * vx + (wz - seg[0][1]) * vz) / l2).clamp(0.0, 1.0);
                    let px = seg[0][0] + vx * t;
                    let pz = seg[0][1] + vz * t;
                    let d2 = (wx - px) * (wx - px) + (wz - pz) * (wz - pz);
                    if d2 <= max_snap_sq && best.is_none_or(|b| d2 < b.0) {
                        let inv_l = l2.sqrt().recip();
                        best = Some((d2, px, pz, vx * inv_l, vz * inv_l, hw));
                    }
                }
            }
        }
    }
    let (sx, sz, yaw) = if let Some((_, px, pz, mut tx, mut tz, hw)) = best {
        if tx * f64::from(dir_x) + tz * f64::from(dir_z) < 0.0 {
            tx = -tx;
            tz = -tz;
        }
        // Right-hand travel lane inset well clear of parked curb vehicles and sidewalks.
        let lane_off = (hw * 0.42).clamp(0.85, 2.10);
        let rx = -tz;
        let rz = tx;
        (
            px + rx * lane_off,
            pz + rz * lane_off,
            (tx as f32).atan2(tz as f32),
        )
    } else {
        (wx, wz, default_yaw)
    };
    let snap_pt = Point::new(sx.round() as i32, sz.round() as i32);
    if world.effective_building_id_at(snap_pt).is_some() {
        return None;
    }
    let snap_chunk = snap_pt.chunk();
    for dz in -1..=1 {
        for dx in -1..=1 {
            for b in region
                .non_grid_buildings_in_chunk(ChunkCoord::new(snap_chunk.x + dx, snap_chunk.y + dz))
            {
                if b.use_kind != worldgen::regional::ParcelUse::PocketPark
                    && b.contains_padded(sx, sz, 1.35)
                {
                    return None;
                }
            }
        }
    }
    Some((sx, sz, yaw))
}

/// Pure, unit-testable traffic sampler driving up to [`MAX_AMBIENT_TRAFFIC_VEHICLES`] (`<= 24`)
/// pooled freight delivery vans (`WorldSupplySnapshot::active_deliveries`) and commuter cars
/// (`AgentStore` transit agents) snapped cleanly onto road edges using existing
/// `StreetVehicles::bodies` GLB meshes.
pub(crate) fn compute_ambient_traffic_samples(
    world: &Sandbox,
    origin: Point,
    supply: &sandbox_world::economy::WorldSupplySnapshot,
) -> Vec<AmbientVehicleSample> {
    let player = world.player();
    let player_rel = ground_rel(player, origin);
    let mut out: Vec<AmbientVehicleSample> = Vec::with_capacity(MAX_AMBIENT_TRAFFIC_VEHICLES);

    // 1. Live freight replenishment vans supplying shops, diners, clinics & restrooms (up to 16).
    let mut deliveries: Vec<_> = supply
        .active_deliveries
        .iter()
        .filter(|o| o.in_transit)
        .filter_map(|o| {
            let t = o.progress_01.clamp(0.0, 1.0);
            let wx = f64::from(o.origin.x)
                + (f64::from(o.dest.x) - f64::from(o.origin.x)) * f64::from(t);
            let wz = f64::from(o.origin.y)
                + (f64::from(o.dest.y) - f64::from(o.origin.y)) * f64::from(t);
            let approx_rel_x = (wx - f64::from(origin.x)) as f32;
            let approx_rel_z = (wz - f64::from(origin.y)) as f32;
            let approx_dist_sq =
                (approx_rel_x - player_rel.x).powi(2) + (approx_rel_z - player_rel.z).powi(2);
            if approx_dist_sq > 280.0 * 280.0 {
                return None;
            }
            let dir_x = (o.dest.x - o.origin.x) as f32;
            let dir_z = (o.dest.y - o.origin.y) as f32;
            let (sx, sz, yaw) = snap_ambient_vehicle_to_road(world, wx, wz, dir_x, dir_z)?;
            let rel_x = (sx - f64::from(origin.x)) as f32;
            let rel_z = (sz - f64::from(origin.y)) as f32;
            let dist_sq = (rel_x - player_rel.x).powi(2) + (rel_z - player_rel.z).powi(2);
            if dist_sq > 280.0 * 280.0 {
                return None;
            }
            let y = terrain_y(world, origin, rel_x, rel_z) + 0.028;
            Some((
                dist_sq,
                AmbientVehicleSample {
                    id: o.id | 0x4000_0000_0000_0000,
                    kind: AmbientVehicleKind::FreightVan,
                    model: 1, // street-cargo-van.glb
                    paint: (o.id as usize) % 6,
                    world_pos: Vec3::new(rel_x, y, rel_z),
                    rotation: Quat::from_rotation_y(yaw),
                },
            ))
        })
        .collect();
    deliveries.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    for (_, sample) in deliveries.into_iter().take(16) {
        if out
            .iter()
            .any(|p| p.world_pos.distance_squared(sample.world_pos) < 36.0)
        {
            continue;
        }
        out.push(sample);
    }

    // 2. Ambient commuter cars driven by in-transit living agents across zones (remaining slots up to 24).
    if out.len() < MAX_AMBIENT_TRAFFIC_VEHICLES && !world.agents.is_empty() {
        let tick_frac = world.tick_fraction().clamp(0.0, 1.0);
        let mut commuters: Vec<(f32, AmbientVehicleSample)> = Vec::new();
        for (k, w) in world
            .agents
            .kinematics()
            .iter()
            .zip(world.agents.warm().iter())
            .skip(1)
        {
            if (k.flags & sandbox_world::agents::FLAG_ALIVE) == 0
                || k.level != 0
                || w.stable_id == 0
            {
                continue;
            }
            let in_car = (w.flags & sandbox_world::agents::WARM_FLAG_VEHICLE_CAR) != 0;
            let in_transit = (k.flags & sandbox_world::agents::FLAG_IN_TRANSIT) != 0;
            let gdx = (k.goal_x - k.pos_x) as f32;
            let gdz = (k.goal_y - k.pos_y) as f32;
            let goal_dist_sq = gdx * gdx + gdz * gdz;
            if !in_car && !(in_transit && goal_dist_sq >= 20.0 * 20.0) {
                continue;
            }
            let pt = Point::new(k.pos_x, k.pos_y);
            if !in_car && world.tile(pt).terrain != Terrain::Road {
                continue;
            }
            let step_len = goal_dist_sq.sqrt().max(1.0);
            let dir_x = gdx / step_len;
            let dir_z = gdz / step_len;
            let raw_wx = f64::from(pt.x) + f64::from(dir_x * tick_frac);
            let raw_wz = f64::from(pt.y) + f64::from(dir_z * tick_frac);
            let approx_rel_x = (raw_wx - f64::from(origin.x)) as f32;
            let approx_rel_z = (raw_wz - f64::from(origin.y)) as f32;
            let approx_dist_sq =
                (approx_rel_x - player_rel.x).powi(2) + (approx_rel_z - player_rel.z).powi(2);
            if !(64.0..=220.0 * 220.0).contains(&approx_dist_sq) {
                continue;
            }
            let Some((sx, sz, yaw)) =
                snap_ambient_vehicle_to_road(world, raw_wx, raw_wz, dir_x, dir_z)
            else {
                continue;
            };
            let rel_x = (sx - f64::from(origin.x)) as f32;
            let rel_z = (sz - f64::from(origin.y)) as f32;
            let dist_sq = (rel_x - player_rel.x).powi(2) + (rel_z - player_rel.z).powi(2);
            if !(64.0..=220.0 * 220.0).contains(&dist_sq) {
                continue;
            }
            let y = terrain_y(world, origin, rel_x, rel_z) + 0.028;
            let model = match w.stable_id % 3 {
                0 => 0, // street-sedan.glb
                1 => 2, // street-wagon.glb
                _ => 3, // street-compact.glb
            };
            commuters.push((
                dist_sq,
                AmbientVehicleSample {
                    id: w.stable_id,
                    kind: AmbientVehicleKind::CommuterCar,
                    model,
                    paint: ((w.stable_id >> 4) as usize) % 6,
                    world_pos: Vec3::new(rel_x, y, rel_z),
                    rotation: Quat::from_rotation_y(yaw),
                },
            ));
        }
        commuters.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        for (_, sample) in commuters {
            if out.len() >= MAX_AMBIENT_TRAFFIC_VEHICLES {
                break;
            }
            if out
                .iter()
                .any(|p| p.world_pos.distance_squared(sample.world_pos) < 64.0)
            {
                continue;
            }
            out.push(sample);
        }
    }

    out.truncate(MAX_AMBIENT_TRAFFIC_VEHICLES);
    out
}

struct AmbientTrafficSlot {
    entity: Entity,
    assigned_id: Option<u64>,
    model: usize,
    paint: usize,
    smooth_pos: Vec3,
    last_origin: Point,
    smooth_rot: Quat,
}

#[derive(Default)]
pub(crate) struct AmbientTrafficPool {
    slots: Vec<AmbientTrafficSlot>,
}

#[allow(clippy::too_many_arguments)]
fn sync_ambient_traffic_pool(
    commands: &mut Commands,
    assets: &ViewAssets,
    world: &Sandbox,
    origin: Point,
    dt: f32,
    transforms: &mut Query<&mut Transform, Without<SimCastActor>>,
    traffic_pool: &mut AmbientTrafficPool,
) {
    let below_street = super::subway::below_street(world);
    if below_street || world.active_building_plan().is_some() {
        for slot in &mut traffic_pool.slots {
            slot.assigned_id = None;
            commands.entity(slot.entity).insert(Visibility::Hidden);
        }
        return;
    }

    let supply = world.world_supply_snapshot();
    let samples = compute_ambient_traffic_samples(world, origin, &supply);

    for (idx, sample) in samples.iter().enumerate() {
        if idx >= traffic_pool.slots.len() {
            let body = assets.street_vehicles.bodies[sample.model][sample.paint].clone();
            let entity = commands
                .spawn((
                    Name::new(match sample.kind {
                        AmbientVehicleKind::FreightVan => "AmbientFreightVan",
                        AmbientVehicleKind::CommuterCar => "AmbientCommuterCar",
                    }),
                    WorldAssetRoot(body),
                    Transform::from_translation(sample.world_pos).with_rotation(sample.rotation),
                    Visibility::Inherited,
                ))
                .id();
            traffic_pool.slots.push(AmbientTrafficSlot {
                entity,
                assigned_id: Some(sample.id),
                model: sample.model,
                paint: sample.paint,
                smooth_pos: sample.world_pos,
                last_origin: origin,
                smooth_rot: sample.rotation,
            });
            continue;
        }
        let slot = &mut traffic_pool.slots[idx];
        let same_vehicle = slot.assigned_id == Some(sample.id);
        if slot.model != sample.model || slot.paint != sample.paint {
            slot.model = sample.model;
            slot.paint = sample.paint;
            commands.entity(slot.entity).insert(WorldAssetRoot(
                assets.street_vehicles.bodies[sample.model][sample.paint].clone(),
            ));
        }
        if same_vehicle {
            step_rebased_vehicle_smooth(
                &mut slot.smooth_pos,
                &mut slot.last_origin,
                &mut slot.smooth_rot,
                origin,
                sample.world_pos,
                sample.rotation,
                dt,
            );
        } else {
            slot.assigned_id = Some(sample.id);
            slot.smooth_pos = sample.world_pos;
            slot.last_origin = origin;
            slot.smooth_rot = sample.rotation;
        }
        let pose = Transform::from_translation(slot.smooth_pos).with_rotation(slot.smooth_rot);
        if let Ok(mut tf) = transforms.get_mut(slot.entity) {
            *tf = pose;
        } else {
            commands.entity(slot.entity).insert(pose);
        }
        commands.entity(slot.entity).insert(Visibility::Inherited);
    }

    for slot in traffic_pool.slots.iter_mut().skip(samples.len()) {
        if slot.assigned_id.is_some() {
            slot.assigned_id = None;
            commands.entity(slot.entity).insert(Visibility::Hidden);
        }
    }
}

const RV_PASSENGER_SEAT_LOCAL: Vec3 = Vec3::new(0.54, 0.52, -1.68);

#[derive(Default)]
pub(crate) struct ActiveCutawayScene {
    active: Option<ActiveVehicleEntity>,
}

struct ActiveVehicleEntity {
    kind: DrivenVisualKind,
    vehicle_id: Option<u32>,
    paint: usize,
    closed_exterior: bool,
    root: Entity,
    passenger_seed: u64,
    passenger: Option<Entity>,
    origin_parked_at: Point,
    /// Render-local smoothed XZ/Y vehicle position relative to `last_render_origin`.
    smooth_world_pos: Vec3,
    last_render_origin: Point,
    /// Continuous smoothed travel heading in radians (`+Z` forward: `dx.atan2(dz)`).
    smooth_yaw_rad: f32,
    smooth_rot: Quat,
    /// Recent distinct grid tiles driven by this vehicle for centered chord yaw estimation.
    trail: VecDeque<Point>,
}

impl ActiveVehicleEntity {
    fn spawn_rv_passenger(
        commands: &mut Commands,
        registry: Option<&CharacterAssetRegistry>,
        seed_id: u64,
        rv_pose: Transform,
    ) -> Option<Entity> {
        let reg = registry?;
        let age = (26 + ((seed_id.wrapping_mul(31)) % 38)) as u8;
        let dna = ResidentDNA::from_stable_id(seed_id, age, Temperament::Steady);
        let seat_world = rv_pose.transform_point(RV_PASSENGER_SEAT_LOCAL);
        let yaw = grocery_clerk::neg_z_vehicle_forward_yaw_rad(rv_pose);
        Some(grocery_clerk::spawn_transit_cc0_actor(
            commands,
            reg,
            format!("RvPassengerCC0_{seed_id}"),
            format!("rv_passenger_{seed_id}"),
            seed_id,
            dna,
            seat_world,
            yaw,
            ActorPosture::SitTable,
            Cc0PoseHint::None,
            ActorHeldProp::None,
            false,
            0.23,
            0.0,
            Visibility::Inherited,
        ))
    }

    fn despawn(self, commands: &mut Commands) {
        commands.entity(self.root).despawn();
        if let Some(passenger) = self.passenger {
            commands.entity(passenger).despawn();
        }
    }
}

/// Rebase a render-local smoothed vehicle position across `prev_origin -> next_origin`
/// using exact `i32` subtraction first, then advance exponential driving interpolation.
pub(crate) fn step_rebased_vehicle_smooth(
    smooth_render_pos: &mut Vec3,
    last_origin: &mut Point,
    smooth_rot: &mut Quat,
    next_origin: Point,
    target_render_pos: Vec3,
    target_rot: Quat,
    dt: f32,
) {
    if *last_origin != next_origin {
        let shift = ground_rel(*last_origin, next_origin);
        smooth_render_pos.x += shift.x;
        smooth_render_pos.z += shift.z;
        *last_origin = next_origin;
    }
    let dt = dt.clamp(0.0, 0.1);
    let jump_dist = smooth_render_pos.distance(target_render_pos);
    if jump_dist > 8.0 || dt <= 0.0 {
        *smooth_render_pos = target_render_pos;
        *smooth_rot = target_rot;
    } else {
        let alpha = 1.0 - (-dt * 14.0).exp();
        *smooth_render_pos = smooth_render_pos.lerp(target_render_pos, alpha);
        *smooth_rot = smooth_rot.slerp(target_rot, alpha);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    mut commands: Commands,
    server: Res<AssetServer>,
    assets: Res<ViewAssets>,
    registry: Option<Res<CharacterAssetRegistry>>,
    mut sim_actors: Query<(&mut SimCastActor, &mut Transform)>,
    mut transforms: Query<&mut Transform, Without<SimCastActor>>,
    mut static_sedans: Query<(&ParkedSedanBay, &mut Visibility)>,
    mut static_rvs: Query<(&ParkedRvBay, &mut Visibility), Without<ParkedSedanBay>>,
    mut driven_headlights: Query<(&DrivenVehicleHeadlight, &mut SpotLight)>,
    expedition: Res<Expedition>,
    horizon_nav: Option<Res<crate::HorizonNavState>>,
    time: Res<Time>,
    mut smooth_state: Option<ResMut<ActiveVehicleSmoothPose>>,
    mut scene: Local<ActiveCutawayScene>,
    mut traffic_pool: Local<AmbientTrafficPool>,
    mut sedan_polish: SedanPolishParams,
) {
    polish_loaded_sedan_visuals(&assets.street_vehicles, &mut sedan_polish);
    let world = &expedition.world;
    let origin = expedition.render_origin;
    let dt = time.delta_secs();
    let elapsed_s = time.elapsed_secs();
    sync_ambient_traffic_pool(
        &mut commands,
        &assets,
        world,
        origin,
        dt,
        &mut transforms,
        &mut traffic_pool,
    );
    let Some(active) = active_vehicle_pose(world, origin) else {
        if let Some(old) = scene.active.take() {
            old.despawn(&mut commands);
        }
        if let Some(state) = smooth_state.as_deref_mut() {
            state.active = None;
            state.trail.clear();
            state.last_step_elapsed_s = Some(time.elapsed_secs_f64());
        }
        for (_, mut vis) in &mut static_sedans {
            vis.set_if_neq(Visibility::Inherited);
        }
        for (_, mut vis) in &mut static_rvs {
            vis.set_if_neq(Visibility::Inherited);
        }
        return;
    };

    // Reuse the exact `ActiveVehicleSmoothPose` already stepped by `follow_explorer` in this
    // frame (or step it once if `parking::sync` ran standalone in a test), guaranteeing 0-frame
    // lock between the rendered vehicle mesh and the seated driver avatar.
    let shared_smooth = smooth_state.as_deref_mut().and_then(|s| {
        s.step_for_frame(
            &expedition,
            horizon_nav.as_deref(),
            dt,
            time.elapsed_secs_f64(),
        )
    });
    let ahead_pts = collect_route_lookahead(&expedition, horizon_nav.as_deref(), 12);

    let use_closed_exterior = active.kind == DrivenVisualKind::Car
        && should_use_closed_exterior_sedan(expedition.camera_mode, expedition.force_exterior);
    let needs_spawn = scene.active.as_ref().is_none_or(|a| {
        a.kind != active.kind
            || a.paint != active.paint
            || a.vehicle_id != active.vehicle_id
            || a.closed_exterior != use_closed_exterior
    });
    if needs_spawn {
        let prev_same_vehicle = scene.active.take().and_then(|old| {
            let same = old.kind == active.kind
                && old.paint == active.paint
                && old.vehicle_id == active.vehicle_id;
            let saved = same.then(|| {
                (
                    old.origin_parked_at,
                    old.smooth_world_pos,
                    old.last_render_origin,
                    old.smooth_yaw_rad,
                    old.smooth_rot,
                    old.trail.clone(),
                )
            });
            old.despawn(&mut commands);
            saved
        });
        let (init_pose, init_yaw, init_rot) = if let Some(s) = shared_smooth {
            (s.smooth_pose, s.heading_rad, s.smooth_pose.rotation)
        } else if let Some((_, pos, prev_orig, yaw, rot, _)) = prev_same_vehicle.as_ref() {
            let mut p = *pos;
            if *prev_orig != origin {
                let shift = ground_rel(*prev_orig, origin);
                p.x += shift.x;
                p.z += shift.z;
            }
            (
                Transform::from_translation(p).with_rotation(*rot),
                *yaw,
                *rot,
            )
        } else {
            let init_fwd =
                compute_lookahead_chord_forward(active.point, &ahead_pts, &[], active.forward);
            let yaw = init_fwd[0].atan2(init_fwd[1]);
            let pose = vehicle_grounded_pose_for_world(
                world,
                origin,
                active.kind,
                active.pose.translation.x,
                active.pose.translation.z,
                yaw,
                world.driven_vehicle().is_some(),
            );
            (pose, yaw, pose.rotation)
        };
        let target_kind = world.vehicle_cutaway_target();
        let target_owner = super::active_vehicle_cutaway_target(world);
        let transferring = expedition.door_transfer.is_some();
        let passenger_seed = world.seed() ^ 0x5256_0001;
        let headlights_on = driven_vehicle_headlights_active(
            world.world_clock().minute_of_day,
            world.weather().kind,
        );
        let (root, passenger) = match active.kind {
            DrivenVisualKind::Car if use_closed_exterior => {
                // In exterior ArchViz follow-cam (or `--exterior`), render the complete closed
                // `street-sedan.glb` exterior with intact tinted rear glass, C-pillars, and
                // beltline trim instead of the top-down cutaway `SEDAN_INTERIOR` + `SEDAN_ROOF`.
                let root = commands
                    .spawn((
                        WorldAssetRoot(assets.street_vehicles.bodies[0][active.paint].clone()),
                        init_pose,
                        Visibility::Inherited,
                    ))
                    .id();
                spawn_driven_vehicle_headlights(
                    &mut commands,
                    root,
                    DrivenVisualKind::Car,
                    headlights_on,
                );
                (root, None)
            }
            DrivenVisualKind::Car => {
                let owner = VehicleCutawayOwner(VehicleCutawayTarget::Car(active.vehicle_id));
                let hide_roof = super::should_hide_vehicle_cutaway_roof(
                    expedition.camera_mode,
                    expedition.force_exterior,
                    transferring,
                    target_kind,
                    target_owner,
                    VehicleCutawayKind::Car,
                    Some(owner),
                );
                let root =
                    commands
                        .spawn((
                            WorldAssetRoot(server.load(
                                GltfAssetLabel::Scene(active.paint).from_asset(SEDAN_INTERIOR),
                            )),
                            init_pose,
                            Visibility::Inherited,
                        ))
                        .id();
                commands.spawn((
                    WorldAssetRoot(
                        server.load(GltfAssetLabel::Scene(active.paint).from_asset(SEDAN_ROOF)),
                    ),
                    VehicleCutawayRoof(VehicleCutawayKind::Car),
                    owner,
                    Transform::IDENTITY,
                    if hide_roof {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    },
                    ChildOf(root),
                ));
                commands.spawn((
                    VehicleCutawayLight(VehicleCutawayKind::Car),
                    owner,
                    PointLight {
                        color: Color::srgb(1.0, 0.94, 0.84),
                        intensity: if hide_roof { 2_200.0 } else { 0.0 },
                        range: 6.5,
                        radius: 0.32,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(0.0, 1.48, -0.05),
                    ChildOf(root),
                ));
                spawn_driven_vehicle_headlights(
                    &mut commands,
                    root,
                    DrivenVisualKind::Car,
                    headlights_on,
                );
                (root, None)
            }
            DrivenVisualKind::Rv => {
                let owner = VehicleCutawayOwner(VehicleCutawayTarget::Rv(active.vehicle_id));
                let hide_roof = super::should_hide_vehicle_cutaway_roof(
                    expedition.camera_mode,
                    expedition.force_exterior,
                    transferring,
                    target_kind,
                    target_owner,
                    VehicleCutawayKind::Rv,
                    Some(owner),
                );
                let root = commands
                    .spawn((
                        WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(RV_BODY))),
                        init_pose,
                        Visibility::Inherited,
                    ))
                    .id();
                commands.spawn((
                    WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(RV_ROOF))),
                    VehicleCutawayRoof(VehicleCutawayKind::Rv),
                    owner,
                    Transform::IDENTITY,
                    if hide_roof {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    },
                    ChildOf(root),
                ));
                commands.spawn((
                    VehicleCutawayLight(VehicleCutawayKind::Rv),
                    owner,
                    PointLight {
                        color: Color::srgb(1.0, 0.94, 0.84),
                        intensity: if hide_roof { 5_500.0 } else { 0.0 },
                        range: 6.5,
                        radius: 0.32,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(0.0, 2.25, -0.4),
                    ChildOf(root),
                ));
                spawn_driven_vehicle_headlights(
                    &mut commands,
                    root,
                    DrivenVisualKind::Rv,
                    headlights_on,
                );
                let passenger = ActiveVehicleEntity::spawn_rv_passenger(
                    &mut commands,
                    registry.as_deref(),
                    passenger_seed,
                    init_pose,
                );
                (root, passenger)
            }
            DrivenVisualKind::Bicycle => {
                let root = commands
                    .spawn((
                        WorldAssetRoot(
                            server.load(GltfAssetLabel::Scene(0).from_asset(BICYCLE_BODY)),
                        ),
                        init_pose,
                        Visibility::Inherited,
                    ))
                    .id();
                spawn_driven_vehicle_headlights(
                    &mut commands,
                    root,
                    DrivenVisualKind::Bicycle,
                    headlights_on,
                );
                (root, None)
            }
        };
        let (origin_parked_at, trail) =
            if let Some((orig_pt, _, _, _, _, prev_trail)) = prev_same_vehicle {
                (orig_pt, prev_trail)
            } else {
                let mut t = VecDeque::with_capacity(12);
                t.push_back(active.point);
                (active.point, t)
            };
        scene.active = Some(ActiveVehicleEntity {
            kind: active.kind,
            vehicle_id: active.vehicle_id,
            paint: active.paint,
            closed_exterior: use_closed_exterior,
            root,
            passenger_seed,
            passenger,
            origin_parked_at,
            smooth_world_pos: init_pose.translation,
            last_render_origin: origin,
            smooth_yaw_rad: init_yaw,
            smooth_rot: init_rot,
            trail,
        });
    }

    if let Some(ent) = scene.active.as_mut() {
        let origin_pt = ent.origin_parked_at;
        for (bay, mut vis) in &mut static_sedans {
            let hide = active.kind == DrivenVisualKind::Car
                && (bay.0 == active.point || bay.0 == origin_pt);
            vis.set_if_neq(if hide {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            });
        }
        for (bay, mut vis) in &mut static_rvs {
            let hide_static = active.kind == DrivenVisualKind::Rv
                && (bay.0 == active.point
                    || bay.0 == origin_pt
                    || (bay.0.x.abs_diff(active.point.x) <= 24
                        && bay.0.y.abs_diff(active.point.y) <= 24));
            vis.set_if_neq(if hide_static {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            });
        }

        let smooth_pose = if let Some(shared) = shared_smooth {
            ent.smooth_world_pos = shared.smooth_pose.translation;
            ent.last_render_origin = origin;
            ent.smooth_yaw_rad = shared.heading_rad;
            ent.smooth_rot = shared.smooth_pose.rotation;
            shared.smooth_pose
        } else {
            if ent
                .trail
                .back()
                .is_some_and(|&last| crate::manhattan(last, active.point) > 12)
            {
                ent.trail.clear();
            }
            if ent.trail.back() != Some(&active.point) {
                if ent.trail.len() >= 10 {
                    ent.trail.pop_front();
                }
                ent.trail.push_back(active.point);
            }
            let trail_slice: Vec<Point> = ent.trail.iter().copied().collect();
            let target_fwd = compute_lookahead_chord_forward(
                active.point,
                &ahead_pts,
                &trail_slice,
                active.forward,
            );
            let target_yaw = target_fwd[0].atan2(target_fwd[1]);

            if ent.last_render_origin != origin {
                let shift = ground_rel(ent.last_render_origin, origin);
                ent.smooth_world_pos.x += shift.x;
                ent.smooth_world_pos.z += shift.z;
                ent.last_render_origin = origin;
            }
            let clamped_dt = dt.clamp(0.0, 0.1);
            let jump_dist = ent.smooth_world_pos.distance(active.pose.translation);
            if jump_dist > 12.0 || clamped_dt <= 0.0 {
                ent.smooth_world_pos = active.pose.translation;
                ent.smooth_yaw_rad = target_yaw;
            } else {
                let pos_alpha = 1.0 - (-clamped_dt * 14.0).exp();
                ent.smooth_world_pos = ent
                    .smooth_world_pos
                    .lerp(active.pose.translation, pos_alpha);
                ent.smooth_yaw_rad =
                    damp_yaw_shortest_rad(ent.smooth_yaw_rad, target_yaw, clamped_dt, 9.0);
            }
            let render_dx = ent.smooth_world_pos.x;
            let render_dz = ent.smooth_world_pos.z;
            let pose = vehicle_grounded_pose_for_world(
                world,
                origin,
                ent.kind,
                render_dx,
                render_dz,
                ent.smooth_yaw_rad,
                world.driven_vehicle().is_some(),
            );
            ent.smooth_rot = pose.rotation;
            pose
        };
        if let Ok(mut t) = transforms.get_mut(ent.root) {
            *t = smooth_pose;
        } else {
            commands.entity(ent.root).insert(smooth_pose);
        }
        let headlights_on = driven_vehicle_headlights_active(
            world.world_clock().minute_of_day,
            world.weather().kind,
        );
        for (lamp, mut spot) in &mut driven_headlights {
            let target_intensity = if headlights_on { lamp.0 } else { 0.0 };
            if (spot.intensity - target_intensity).abs() > 1.0 {
                spot.intensity = target_intensity;
            }
        }
        if ent.kind == DrivenVisualKind::Rv && ent.passenger.is_none() && registry.is_some() {
            ent.passenger = ActiveVehicleEntity::spawn_rv_passenger(
                &mut commands,
                registry.as_deref(),
                ent.passenger_seed,
                smooth_pose,
            );
        }
        if let Some(passenger_ent) = ent.passenger
            && let Ok((mut actor, mut tf)) = sim_actors.get_mut(passenger_ent)
        {
            let seat_world = smooth_pose.transform_point(RV_PASSENGER_SEAT_LOCAL);
            let yaw = grocery_clerk::neg_z_vehicle_forward_yaw_rad(smooth_pose);
            grocery_clerk::update_transit_cc0_actor(
                &mut actor,
                &mut tf,
                seat_world,
                yaw,
                ActorPosture::SitTable,
                Cc0PoseHint::None,
                0.0,
                ActorHeldProp::None,
                dt,
                elapsed_s,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_vehicle_smooth_pos_rebases_continuously_without_snap_at_250km() {
        let mut origin = Point::new(249_984, -250_008);
        let car_pt0 = Point::new(250_079, -250_002);
        let mut smooth_pos = ground_rel(car_pt0, origin) + Vec3::new(-0.35, 0.028, 0.0);
        let mut smooth_rot = Quat::IDENTITY;

        // Rebase render_origin by +96 m while the car steps +1 m east across 250 km.
        let next_origin = Point::new(origin.x + 96, origin.y);
        let car_pt1 = Point::new(car_pt0.x + 1, car_pt0.y);
        let target_render = ground_rel(car_pt1, next_origin) + Vec3::Y * 0.028;

        let world_x_before = f64::from(origin.x) + f64::from(smooth_pos.x);
        step_rebased_vehicle_smooth(
            &mut smooth_pos,
            &mut origin,
            &mut smooth_rot,
            next_origin,
            target_render,
            Quat::IDENTITY,
            1.0 / 60.0,
        );
        let world_x_after = f64::from(origin.x) + f64::from(smooth_pos.x);
        let step_delta = world_x_after - world_x_before;

        // Instead of snapping the full 1.35 m gap due to a false 96 m jump, exponential smoothing
        // advances smoothly by ~0.28 m with sub-millimetre continuity at 250 km!
        assert!(
            (0.20..0.45).contains(&step_delta),
            "expected smooth sub-tile progression across 96 m origin rebase at 250 km, got delta={step_delta}"
        );
        assert_eq!(origin, next_origin);
    }

    #[test]
    fn wave5_pooled_ambient_freight_vans_track_active_deliveries_under_24_cap() {
        use sandbox_world::economy::{
            FreightReplenishmentOrder, SupplySkuFamily, WorldSupplySnapshot,
        };

        let world = Sandbox::new(7);
        let origin = world.player();
        let mut supply = WorldSupplySnapshot::default();
        // Inject 28 in-transit deliveries across spaced corridors + 2 completed ones (must be skipped).
        for i in 0..30_u64 {
            let row = (i as i32) * 10 - 100;
            supply.active_deliveries.push(FreightReplenishmentOrder {
                id: i + 1,
                origin: Point::new(origin.x - 40, origin.y + row),
                dest: Point::new(origin.x + 40, origin.y + row),
                sku_family: if i % 2 == 0 {
                    SupplySkuFamily::Bread
                } else {
                    SupplySkuFamily::Soap
                },
                qty: 12,
                progress_01: 0.5,
                in_transit: i < 28,
            });
        }

        let samples = compute_ambient_traffic_samples(&world, origin, &supply);
        assert!(
            !samples.is_empty() && samples.len() <= MAX_AMBIENT_TRAFFIC_VEHICLES,
            "ambient vehicle pool must stay strictly within 1..={MAX_AMBIENT_TRAFFIC_VEHICLES}, got {}",
            samples.len()
        );
        // Every freight order spawns a cargo van (`model == 1`) interpolated at midpoint `x == 0`.
        for s in &samples {
            if s.kind == AmbientVehicleKind::FreightVan {
                assert_eq!(s.model, 1);
                assert!(s.paint < 6);
                assert!(
                    s.world_pos.x.abs() < 1.0,
                    "50% progress between -40 and +40 must sit near x=0, got {}",
                    s.world_pos.x
                );
            }
        }
    }

    #[test]
    fn rv_passenger_yaw_matches_rv_forward_direction() {
        for fwd in [[0.0_f32, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]] {
            let rv_pose = Transform::from_rotation(Quat::from_rotation_y((-fwd[0]).atan2(-fwd[1])));
            let yaw = grocery_clerk::neg_z_vehicle_forward_yaw_rad(rv_pose);
            let actor_fwd = Quat::from_rotation_y(yaw) * Vec3::Z;
            assert!((actor_fwd.x - fwd[0]).abs() < 1e-5);
            assert!((actor_fwd.z - fwd[1]).abs() < 1e-5);
        }
    }

    #[test]
    fn continuous_lookahead_chord_eliminates_diagonal_crab_drift_and_damps_shortest_angle() {
        // 45° NE diagonal staircase stepping alternately (+1,0) and (0,+1).
        let staircase = [
            Point::new(0, 0),
            Point::new(1, 0),
            Point::new(1, 1),
            Point::new(2, 1),
            Point::new(2, 2),
            Point::new(3, 2),
            Point::new(3, 3),
            Point::new(4, 3),
            Point::new(4, 4),
            Point::new(5, 4),
            Point::new(5, 5),
            Point::new(6, 5),
            Point::new(6, 6),
            Point::new(7, 6),
            Point::new(7, 7),
        ];
        // Test BOTH an even step (3,3) and an odd step (4,3): centered lookahead chord stays
        // smoothly aligned at ~45° instead of snapping 0° / 90° every tile!
        for idx in [6usize, 7usize] {
            let pos = staircase[idx];
            let trail = &staircase[..=idx];
            let ahead = &staircase[idx + 1..];
            let cardinal_snap = if idx % 2 == 0 {
                [1.0_f32, 0.0]
            } else {
                [0.0_f32, 1.0]
            };
            let fwd = compute_lookahead_chord_forward(pos, ahead, trail, cardinal_snap);
            let yaw_deg = fwd[0].atan2(fwd[1]).to_degrees();
            assert!(
                (yaw_deg - 45.0).abs() < 6.0,
                "diagonal road step {idx} must stay near 45° continuous yaw, got {yaw_deg:.2}°"
            );
        }

        // Shortest-angle damping across the ±PI seam turns smoothly through PI, never the long way.
        let cur = 175.0_f32.to_radians();
        let target = (-175.0_f32).to_radians();
        let next = damp_yaw_shortest_rad(cur, target, 1.0 / 30.0, 9.0);
        let delta_deg = ((next - cur + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI)
            .to_degrees();
        assert!(
            delta_deg > 0.0 && delta_deg < 10.0,
            "shortest-angle damping across ±180° must advance positively by <10°, got {delta_deg:.2}°"
        );
    }

    #[test]
    fn smooth_pose_driver_position_locks_to_vehicle_mesh_across_speed_and_origin_rebase() {
        let mut world = Sandbox::new_region(crate::DEFAULT_SEED).expect("regional world");
        assert!(world.board_showcase_vehicle(VehicleCutawayKind::Car));
        let vid = world.driven_vehicle().map(|d| d.vehicle_id);
        let origin_a = world.player().chunk().origin();
        let heading = 0.68_f32;
        let rot = vehicle_mesh_rotation(DrivenVisualKind::Car, heading);
        // Simulate vehicle mesh lagging 3.5 m behind the discrete integer tile at highway speed.
        let mesh_pos = Vec3::new(12.4, 2.02, -7.8);
        let smooth_pose = Transform::from_translation(mesh_pos).with_rotation(rot);
        let smooth_res = ActiveVehicleSmoothPose {
            active: Some(SmoothedActiveVehicle {
                kind: DrivenVisualKind::Car,
                vehicle_id: vid,
                render_origin: origin_a,
                smooth_pose,
                heading_rad: heading,
            }),
            ..Default::default()
        };

        let rider = car_or_rv_rider_position_from_smooth(Some(&smooth_res), &world, origin_a)
            .expect("smooth rider pose");
        let expected =
            mesh_pos + rot * SmoothedActiveVehicle::local_driver_seat(DrivenVisualKind::Car);
        assert!(
            rider.distance(expected) < 1e-5,
            "driver must lock rigidly to ActiveVehicleEntity::smooth_pose ({expected:?}), got {rider:?}"
        );

        // Across a +96 m render_origin rebase, rider position rebases cleanly in sync with mesh.
        let origin_b = Point::new(origin_a.x + 96, origin_a.y);
        let rebased_rider =
            car_or_rv_rider_position_from_smooth(Some(&smooth_res), &world, origin_b)
                .expect("rebased smooth rider pose");
        assert!(
            (rebased_rider.x - (expected.x - 96.0)).abs() < 1e-4
                && (rebased_rider.z - expected.z).abs() < 1e-4,
            "driver must rebase identically with smooth vehicle pose, got {rebased_rider:?}"
        );
    }

    #[test]
    fn archviz_camera_keeps_sedan_roof_visible_while_iso_hides_boarded_cutaway_roof() {
        let car_owner = VehicleCutawayOwner(VehicleCutawayTarget::Car(Some(7)));
        // Exterior ArchViz follow camera MUST keep SEDAN_ROOF visible (never roofless cutaway tub!).
        assert!(
            !crate::assembly_view::should_hide_vehicle_cutaway_roof(
                crate::CameraMode::ArchVizPerspective,
                false,
                false,
                Some(VehicleCutawayKind::Car),
                Some(VehicleCutawayTarget::Car(Some(7))),
                VehicleCutawayKind::Car,
                Some(car_owner),
            ),
            "ArchViz exterior follow-cam must keep SEDAN_ROOF visible"
        );
        // Top-down ISO mode hides ONLY the boarded vehicle's roof for interior cutaway inspection.
        assert!(
            crate::assembly_view::should_hide_vehicle_cutaway_roof(
                crate::CameraMode::Orthographic,
                false,
                false,
                Some(VehicleCutawayKind::Car),
                Some(VehicleCutawayTarget::Car(Some(7))),
                VehicleCutawayKind::Car,
                Some(car_owner),
            ),
            "Orthographic ISO interior cutaway mode must hide the boarded sedan roof"
        );
        // Even in ISO mode, `force_exterior` keeps the roof closed.
        assert!(!crate::assembly_view::should_hide_vehicle_cutaway_roof(
            crate::CameraMode::Orthographic,
            true,
            false,
            Some(VehicleCutawayKind::Car),
            Some(VehicleCutawayTarget::Car(Some(7))),
            VehicleCutawayKind::Car,
            Some(car_owner),
        ));
    }

    #[test]
    fn archviz_sedan_uses_closed_exterior_glb_and_wheel_grounding_clears_slopes() {
        assert!(should_use_closed_exterior_sedan(
            crate::CameraMode::ArchVizPerspective,
            false
        ));
        assert!(should_use_closed_exterior_sedan(
            crate::CameraMode::Orthographic,
            true
        ));
        assert!(!should_use_closed_exterior_sedan(
            crate::CameraMode::Orthographic,
            false
        ));

        // 1. Flat road: tires rest strictly at `ground + DRIVEN_TIRE_CONTACT_OFFSET_M` with level attitude.
        let flat = compute_vehicle_wheel_grounded_pose(
            DrivenVisualKind::Car,
            10.0,
            -4.0,
            0.0,
            DRIVEN_TIRE_CONTACT_OFFSET_M,
            |_, _| 12.0,
        );
        assert!((flat.translation.y - (12.0 + DRIVEN_TIRE_CONTACT_OFFSET_M)).abs() < 1e-4);

        // 2. Steep uphill + cross-slope grade: pitch & roll conform to road and NO wheel or bumper sinks.
        let slope_fn = |x: f32, z: f32| 20.0 + 0.22 * (z - 5.0) + 0.12 * (x - 2.0);
        let sloped = compute_vehicle_wheel_grounded_pose(
            DrivenVisualKind::Car,
            2.0,
            5.0,
            0.0,
            DRIVEN_TIRE_CONTACT_OFFSET_M,
            slope_fn,
        );
        for (lx, lz) in [
            (0.0_f32, 0.0_f32),
            (0.80, 1.44),
            (-0.80, 1.44),
            (0.80, -1.44),
            (-0.80, -1.44),
        ] {
            let p = sloped.transform_point(Vec3::new(lx, 0.0, lz));
            let gy = slope_fn(p.x, p.z);
            assert!(
                p.y >= gy + DRIVEN_TIRE_CONTACT_OFFSET_M - 0.02,
                "wheel at local ({lx}, {lz}) must stay above road slope ({gy:.3}), got y={:.3}",
                p.y
            );
        }
        // Front wheels must sit higher than rear wheels on uphill slope.
        let front_wheel_y = sloped.transform_point(Vec3::new(0.0, 0.0, 1.44)).y;
        let rear_wheel_y = sloped.transform_point(Vec3::new(0.0, 0.0, -1.44)).y;
        assert!(
            front_wheel_y > rear_wheel_y + 0.40,
            "uphill sedan must pitch nose up (front={front_wheel_y:.3}, rear={rear_wheel_y:.3})"
        );

        // 3. Concave terrain bowl (wheels higher than center): chassis lifts so zero wheels bury.
        let bowl_fn = |x: f32, z: f32| 10.0 + 0.35 * (x * x + z * z).sqrt();
        let bowl = compute_vehicle_wheel_grounded_pose(
            DrivenVisualKind::Car,
            0.0,
            0.0,
            0.35,
            DRIVEN_TIRE_CONTACT_OFFSET_M,
            bowl_fn,
        );
        assert!(
            bowl.translation.y > 10.50,
            "concave terrain must raise sedan above wheel contact elevation, got y={:.3}",
            bowl.translation.y
        );

        // 4. Seated driver sits inside the sedan cabin with >= 0.06 m hair-crown headroom below
        //    the 1.390 m interior roof soffit (zero exterior roof poke-through!).
        let seat = SmoothedActiveVehicle::local_driver_seat(DrivenVisualKind::Car);
        let seated_hips_y = seat.y + 0.9067 - SEATED_DRIVER_HIPS_DROP_M;
        let (seated_head_top_y, seated_hair_crown_y) =
            SmoothedActiveVehicle::sedan_seated_driver_head_and_hair_top_y();
        assert!(
            seated_hips_y >= SEDAN_CABIN_FLOOR_Y_M
                && seated_head_top_y <= SEDAN_INTERIOR_ROOF_SOFFIT_Y_M - 0.05
                && seated_hair_crown_y <= SEDAN_INTERIOR_ROOF_SOFFIT_Y_M - 0.06,
            "driver hips ({seated_hips_y:.3}) must clear floor ({SEDAN_CABIN_FLOOR_Y_M:.3}) and head/hair ({seated_head_top_y:.3}/{seated_hair_crown_y:.3}) must stay >=0.06m below interior roof soffit ({SEDAN_INTERIOR_ROOF_SOFFIT_Y_M:.3})"
        );
    }

    #[test]
    fn sedan_driver_headroom_tinted_rear_glass_and_flush_symmetric_taillamps() {
        // 1. Driver headroom strictly clears sedan interior roof soffit by >= 0.05 m (and >= 0.06 m
        //    even for the tallest CC0 hairstyle in modular_wardrobe_v3_sculpt.glb).
        let (head_top_y, tallest_hair_y) =
            SmoothedActiveVehicle::sedan_seated_driver_head_and_hair_top_y();
        let head_clearance = SEDAN_INTERIOR_ROOF_SOFFIT_Y_M - head_top_y;
        let hair_clearance = SEDAN_INTERIOR_ROOF_SOFFIT_Y_M - tallest_hair_y;
        assert!(
            head_clearance >= 0.05,
            "driver head top ({head_top_y:.3} m) must stay >= 0.05 m below interior roof ({SEDAN_INTERIOR_ROOF_SOFFIT_Y_M:.3} m), headroom={head_clearance:.3} m"
        );
        assert!(
            hair_clearance >= 0.06 && tallest_hair_y < SEDAN_EXTERIOR_ROOF_Y_M - 0.09,
            "driver tallest hair crown ({tallest_hair_y:.3} m) must stay >= 0.06 m below interior soffit ({SEDAN_INTERIOR_ROOF_SOFFIT_Y_M:.3} m), headroom={hair_clearance:.3} m"
        );

        // 2. Tail-lamp geometry fix pushes coplanar rear lens faces (-2.440 m) cleanly proud
        //    (-2.448 m) and insets outer edges (±0.810 m -> ±0.796 m) flush inside the ±0.805 m
        //    trunk corner seam with exact left-right symmetry.
        let mut lamp_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        lamp_mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                // Left housing corners (mirroring street-sedan.glb Prim[8])
                [-0.810_f32, 0.730, -2.440],
                [-0.470, 0.730, -2.440],
                [-0.810, 0.830, -2.360],
                // Right housing corners
                [0.470, 0.730, -2.440],
                [0.810, 0.730, -2.440],
                [0.810, 0.830, -2.360],
            ],
        );
        let adjusted = fix_sedan_taillamp_mesh(&mut lamp_mesh);
        assert_eq!(adjusted, 6);
        let Some(VertexAttributeValues::Float32x3(pts)) =
            lamp_mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("expected Float32x3 positions");
        };
        let min_x = pts.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min);
        let max_x = pts.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
        let min_z = pts.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min);
        assert!(
            (min_x + max_x).abs() < 1e-5,
            "left and right tail-lamp housings must be symmetric: [{min_x:.4}, {max_x:.4}]"
        );
        assert!(
            max_x < SEDAN_REAR_TRUNK_HALF_WIDTH_M - 0.005,
            "tail-lamp outer edge ({max_x:.4} m) must sit flush inside trunk corner ({SEDAN_REAR_TRUNK_HALF_WIDTH_M:.4} m)"
        );
        assert!(
            min_z <= SEDAN_REAR_TRUNK_PLANE_Z_M - 0.005,
            "tail-lamp rear lens ({min_z:.4} m) must sit cleanly proud of trunk plane ({SEDAN_REAR_TRUNK_PLANE_Z_M:.4} m)"
        );

        // 3. Rear windshield `dark_glass` polish yields subtle dark-smoke tint + crisp specular gloss.
        let mut glass_mat = StandardMaterial::default();
        polish_sedan_dark_glass_material(&mut glass_mat);
        let srgba = glass_mat.base_color.to_srgba();
        assert!(
            (0.68..=0.84).contains(&srgba.alpha),
            "rear glass alpha must be clean dark-smoke tint in [0.68, 0.84], got {}",
            srgba.alpha
        );
        assert!(
            srgba.red <= 0.16 && srgba.green <= 0.20 && srgba.blue <= 0.24,
            "rear glass tint must remain dark-smoke charcoal/slate, got {srgba:?}"
        );
        assert!(
            glass_mat.perceptual_roughness <= 0.16
                && glass_mat.reflectance >= 0.85
                && glass_mat.clearcoat >= 0.80
                && glass_mat.alpha_mode == AlphaMode::Blend,
            "rear glass must carry crisp specular reflectivity and smooth blend mode"
        );
    }

    #[test]
    fn driven_vehicle_headlights_activate_at_dusk_night_and_inclement_weather() {
        use sandbox_world::WeatherKind;

        // Clear midday stays off; dawn, dusk, night, fog, rain, and storm all activate beams.
        assert!(!driven_vehicle_headlights_active(
            12 * 60,
            WeatherKind::Clear
        ));
        assert!(!driven_vehicle_headlights_active(
            14 * 60 + 30,
            WeatherKind::Overcast
        ));
        assert!(driven_vehicle_headlights_active(
            5 * 60 + 30,
            WeatherKind::Clear
        ));
        assert!(driven_vehicle_headlights_active(
            19 * 60,
            WeatherKind::Clear
        ));
        assert!(driven_vehicle_headlights_active(
            23 * 60 + 45,
            WeatherKind::Clear
        ));
        assert!(driven_vehicle_headlights_active(12 * 60, WeatherKind::Fog));
        assert!(driven_vehicle_headlights_active(13 * 60, WeatherKind::Rain));
        assert!(driven_vehicle_headlights_active(
            15 * 60,
            WeatherKind::Storm
        ));
    }
}
