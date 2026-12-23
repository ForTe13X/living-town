use super::compound_grocery::grocery_clerk::{Clerk, ClerkLoad, ClerkMotion};
use super::*;
use crate::Expedition;
use sandbox_world::{VehicleCutawayKind, nav::VehicleKind};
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
    roads: &[worldgen::regional::NonGridRoadEdge],
) -> Vec<CurbCarSpec> {
    use worldgen::regional::RoadTier;
    let mut segs: Vec<(usize, [f64; 2], [f64; 2], f64)> = Vec::new();
    let mut seen_seg_edges = std::collections::HashSet::new();
    for dy in -1..=1 {
        for dx in -1..=1 {
            for e in
                region.non_grid_road_edges_in_chunk(ChunkCoord::new(coord.x + dx, coord.y + dy))
            {
                if !seen_seg_edges.insert(e.id) {
                    continue;
                }
                let ehw = f64::from(e.tier.half_width_m());
                for w in e.points.windows(2) {
                    segs.push((e.id, w[0], w[1], ehw));
                }
            }
        }
    }
    let inside_other_road = |self_edge_id: usize, wx: f64, wz: f64, pad: f64| {
        segs.iter().any(|&(eid, a, b, ehw)| {
            if eid == self_edge_id {
                return false;
            }
            let vx = b[0] - a[0];
            let vz = b[1] - a[1];
            let l2 = vx * vx + vz * vz;
            let t = if l2 > 1e-6 {
                (((wx - a[0]) * vx + (wz - a[1]) * vz) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let dx = wx - (a[0] + vx * t);
            let dz = wz - (a[1] + vz * t);
            let lim = ehw + pad;
            dx * dx + dz * dz < lim * lim
        })
    };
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
    let mut nearby_bldgs = Vec::new();
    for dy in -1..=1 {
        for dx in -1..=1 {
            nearby_bldgs.extend(
                region.non_grid_buildings_in_chunk(ChunkCoord::new(coord.x + dx, coord.y + dy)),
            );
        }
    }
    let seed = world.seed();
    let mut seen_edges = std::collections::HashSet::new();
    let mut placed: Vec<[f64; 2]> = Vec::new();
    let mut specs = Vec::new();
    for edge in roads {
        if !seen_edges.insert(edge.id) || edge.tier == RoadTier::Alley {
            continue;
        }
        let hw = f64::from(edge.tier.half_width_m());
        if hw < 2.65 || edge.points.len() < 2 {
            continue;
        }
        if edge.has_bike_lane && hw < 5.6 {
            continue;
        }
        let lane_off = if edge.has_bike_lane {
            (hw - 2.30).max(3.55)
        } else {
            (hw - 0.96).max(1.22)
        };
        let total_len: f64 = edge
            .points
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum();
        let end_clear =
            if matches!(edge.tier, RoadTier::Arterial | RoadTier::Collector) && total_len >= 16.0 {
                7.8_f64
            } else {
                6.4_f64
            };
        if total_len < end_clear * 2.0 + 1.5 {
            continue;
        }
        let sample_at = |target: f64| -> Option<(f64, f64, f64, f64)> {
            let mut acc = 0.0_f64;
            for w in edge.points.windows(2) {
                let dx = w[1][0] - w[0][0];
                let dz = w[1][1] - w[0][1];
                let sl = dx.hypot(dz);
                if sl < 1e-4 {
                    continue;
                }
                if acc + sl >= target {
                    let u = (target - acc) / sl;
                    return Some((w[0][0] + dx * u, w[0][1] + dz * u, dx / sl, dz / sl));
                }
                acc += sl;
            }
            None
        };
        let mut dist = end_clear;
        let mut slot_i = 0usize;
        while dist < total_len - end_clear {
            if let Some((bx, bz, tx, tz)) = sample_at(dist) {
                let nx = tz;
                let nz = -tx;
                for (si, side) in [-1.0_f64, 1.0].into_iter().enumerate() {
                    let h = visual_sample(
                        seed ^ 0x5041_524b_u64 ^ (edge.id as u64).wrapping_mul(31),
                        Point::new(slot_i as i32, si as i32),
                    );
                    if (h % 100) >= 66 {
                        continue;
                    }
                    let lat_j = (((h >> 8) & 0xff) as f64 / 255.0 - 0.5) * 0.10;
                    let wx = bx + nx * (side * lane_off + lat_j);
                    let wz = bz + nz * (side * lane_off + lat_j);
                    let cell = Point::new(wx.round() as i32, wz.round() as i32);
                    if cell.chunk() != coord {
                        continue;
                    }
                    let hits_cross_road = [-2.35_f64, 0.0, 2.35]
                        .into_iter()
                        .any(|s| inside_other_road(edge.id, wx + tx * s, wz + tz * s, 1.35));
                    let hits_kept = [-2.0_f64, 0.0, 2.0].into_iter().any(|s| {
                        let p =
                            Point::new((wx + tx * s).round() as i32, (wz + tz * s).round() as i32);
                        world.effective_building_id_at(p).is_some()
                    }) || kept_entries
                        .iter()
                        .any(|e| (e[0] - wx).hypot(e[1] - wz) < 6.0);
                    if hits_cross_road
                        || hits_kept
                        || nearby_bldgs.iter().any(|b| b.contains_padded(wx, wz, 1.05))
                        || placed.iter().any(|p| (p[0] - wx).hypot(p[1] - wz) < 5.8)
                    {
                        continue;
                    }
                    placed.push([wx, wz]);
                    let roll = (h >> 16) % 100;
                    let (model, label) = if roll < 38 {
                        (0usize, "Parked street sedan")
                    } else if roll < 66 {
                        (3, "Parked street compact")
                    } else if roll < 88 {
                        (2, "Parked street wagon")
                    } else {
                        (1, "Parked street cargo van")
                    };
                    let paint_idx = ((h >> 24) as usize) % 6;
                    let yaw_j = (((h >> 32) & 0xff) as f32 / 255.0 - 0.5) * 0.04;
                    let fx = (tx * side) as f32;
                    let fz = (tz * side) as f32;
                    specs.push(CurbCarSpec {
                        cell,
                        wx,
                        wz,
                        fx,
                        fz,
                        yaw_j,
                        model,
                        paint_idx,
                        label,
                    });
                }
            }
            dist += 7.6;
            slot_i += 1;
        }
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
                let ng_mask = ng_enabled.then(|| {
                    (
                        region.non_grid_road_edges_in_chunk(coord),
                        region.non_grid_parcels_in_chunk(coord),
                    )
                });
                for bay in region.parking_bays_in_chunk(coord) {
                    if let Some((ref roads, ref parcels)) = ng_mask
                        && super::chunk::tile_inside_non_grid_footprint(bay.center, roads, parcels)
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
                if let Some((ref roads, _)) = ng_mask {
                    for spec in collect_non_grid_curb_cars(world, region, coord, roads) {
                        to_register.push((
                            spec.cell,
                            facing_from_forward(spec.fx, spec.fz),
                            VehicleKind::Car,
                        ));
                    }
                }
                for site in region.rv_sites_in_chunk(coord) {
                    if let Some((ref roads, ref parcels)) = ng_mask
                        && super::chunk::tile_inside_non_grid_footprint(site.center, roads, parcels)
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
    rv_body: Handle<WorldAsset>,
    rv_roof: Handle<WorldAsset>,
    islands: islands::Models,
}

impl StreetVehicles {
    pub fn load(server: &AssetServer) -> Self {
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
        let ng_mask = region.features().non_grid_towns.then(|| {
            (
                region.non_grid_road_edges_in_chunk(coord),
                region.non_grid_parcels_in_chunk(coord),
            )
        });
        for bay in region.parking_bays_in_chunk(coord) {
            if let Some((ref roads, ref parcels)) = ng_mask
                && super::chunk::tile_inside_non_grid_footprint(bay.center, roads, parcels)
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
        // `v12b`/`v12e`: parallel-park clearcoated multi-paint GLB vehicles along non-grid curbs,
        // gathering `3x3` neighbor road edges so cross-chunk intersections and venue crosswalks stay clear.
        if let Some((ref roads, _)) = ng_mask {
            let origin = coord.origin();
            for spec in collect_non_grid_curb_cars(world, region, coord, roads) {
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
            if let Some((ref roads, ref parcels)) = ng_mask
                && super::chunk::tile_inside_non_grid_footprint(site.center, roads, parcels)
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
                ground(site.center) - ground(coord.origin()) + Vec3::Y * (rv_y + PAVEMENT_HEIGHT);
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
enum DrivenVisualKind {
    Car,
    Rv,
    Bicycle,
}

struct ActiveVehiclePose {
    kind: DrivenVisualKind,
    vehicle_id: Option<u32>,
    pose: Transform,
    world_pos: Vec3,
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
        let fwd = if driven.forward != [0, 0] {
            [driven.forward[0] as f32, driven.forward[1] as f32]
        } else {
            facing_to_forward(driven.facing)
        };
        let dx = (driven.position.x - origin.x) as f32;
        let dz = (driven.position.y - origin.y) as f32;
        let base_y = terrain_y(world, origin, dx, dz) + 0.028;
        let rot = match visual_kind {
            // street-sedan & bicycle are +Z forward; vehicle-rv is -Z forward
            DrivenVisualKind::Car | DrivenVisualKind::Bicycle => {
                Quat::from_rotation_y(fwd[0].atan2(fwd[1]))
            }
            DrivenVisualKind::Rv => Quat::from_rotation_y((-fwd[0]).atan2(-fwd[1])),
        };
        let paint = driven
            .bay_id
            .map_or(driven.vehicle_id as usize, |b| b as usize)
            % 6;
        return Some(ActiveVehiclePose {
            kind: visual_kind,
            vehicle_id: Some(driven.vehicle_id),
            pose: Transform::from_xyz(dx, base_y, dz).with_rotation(rot),
            world_pos: Vec3::new(driven.position.x as f32, base_y, driven.position.y as f32),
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
        facing_to_forward(facing)
    };
    let dx = (point.x - origin.x) as f32;
    let dz = (point.y - origin.y) as f32;
    let base_y = terrain_y(world, origin, dx, dz) + PAVEMENT_HEIGHT;
    let rot = match visual_kind {
        DrivenVisualKind::Car | DrivenVisualKind::Bicycle => {
            Quat::from_rotation_y(fwd[0].atan2(fwd[1]))
        }
        DrivenVisualKind::Rv => Quat::from_rotation_y((-fwd[0]).atan2(-fwd[1])),
    };
    let paint = bay_id % 6;
    Some(ActiveVehiclePose {
        kind: visual_kind,
        vehicle_id: vid,
        pose: Transform::from_xyz(dx, base_y, dz).with_rotation(rot),
        world_pos: Vec3::new(point.x as f32, base_y, point.y as f32),
        forward: fwd,
        paint,
        point,
    })
}

pub(crate) fn car_or_rv_rider_position(world: &Sandbox, origin: Point) -> Option<Vec3> {
    let active = active_vehicle_pose(world, origin)?;
    let local_seat = match active.kind {
        DrivenVisualKind::Car => Vec3::new(0.42, 0.02, -0.08),
        DrivenVisualKind::Rv => Vec3::new(-0.54, 0.49, -1.68),
        DrivenVisualKind::Bicycle => Vec3::new(0.0, 0.56, -0.08),
    };
    Some(active.pose.translation + active.pose.rotation * local_seat)
}

pub(crate) fn car_or_rv_rider_forward(world: &Sandbox) -> Option<[f32; 2]> {
    Some(active_vehicle_pose(world, Point::new(0, 0))?.forward)
}

#[derive(Default)]
pub(crate) struct ActiveCutawayScene {
    active: Option<ActiveVehicleEntity>,
}

struct ActiveVehicleEntity {
    kind: DrivenVisualKind,
    vehicle_id: Option<u32>,
    paint: usize,
    root: Entity,
    roof: Option<Entity>,
    passenger: Option<(Entity, Clerk)>,
    origin_parked_at: Point,
    smooth_world_pos: Vec3,
    smooth_rot: Quat,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    mut commands: Commands,
    server: Res<AssetServer>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut pool: ResMut<super::inhabited::CharacterAssetPool>,
    mut transforms: Query<&mut Transform>,
    mut static_sedans: Query<(&ParkedSedanBay, &mut Visibility)>,
    mut static_rvs: Query<(&ParkedRvBay, &mut Visibility), Without<ParkedSedanBay>>,
    expedition: Res<Expedition>,
    time: Res<Time>,
    mut scene: Local<ActiveCutawayScene>,
) {
    let world = &expedition.world;
    let origin = expedition.render_origin;
    let Some(active) = active_vehicle_pose(world, origin) else {
        if let Some(old) = scene.active.take() {
            commands.entity(old.root).despawn();
        }
        for (_, mut vis) in &mut static_sedans {
            vis.set_if_neq(Visibility::Inherited);
        }
        for (_, mut vis) in &mut static_rvs {
            vis.set_if_neq(Visibility::Inherited);
        }
        return;
    };

    let needs_spawn = scene.active.as_ref().is_none_or(|a| {
        a.kind != active.kind || a.paint != active.paint || a.vehicle_id != active.vehicle_id
    });
    if needs_spawn {
        if let Some(old) = scene.active.take() {
            commands.entity(old.root).despawn();
        }
        let (root, roof, passenger) = match active.kind {
            DrivenVisualKind::Car => {
                let owner = VehicleCutawayOwner(VehicleCutawayTarget::Car(active.vehicle_id));
                let root =
                    commands
                        .spawn((
                            WorldAssetRoot(server.load(
                                GltfAssetLabel::Scene(active.paint).from_asset(SEDAN_INTERIOR),
                            )),
                            active.pose,
                            Visibility::Inherited,
                        ))
                        .id();
                let roof = commands
                    .spawn((
                        WorldAssetRoot(
                            server.load(GltfAssetLabel::Scene(active.paint).from_asset(SEDAN_ROOF)),
                        ),
                        VehicleCutawayRoof(VehicleCutawayKind::Car),
                        owner,
                        Transform::IDENTITY,
                        Visibility::Hidden,
                        ChildOf(root),
                    ))
                    .id();
                commands.spawn((
                    VehicleCutawayLight(VehicleCutawayKind::Car),
                    owner,
                    PointLight {
                        color: Color::srgb(1.0, 0.94, 0.84),
                        intensity: 2_200.0,
                        range: 6.5,
                        radius: 0.32,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(0.0, 1.48, -0.05),
                    ChildOf(root),
                ));
                (root, Some(roof), None)
            }
            DrivenVisualKind::Rv => {
                let owner = VehicleCutawayOwner(VehicleCutawayTarget::Rv(active.vehicle_id));
                let root = commands
                    .spawn((
                        WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(RV_BODY))),
                        active.pose,
                        Visibility::Inherited,
                    ))
                    .id();
                let roof = commands
                    .spawn((
                        WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(RV_ROOF))),
                        VehicleCutawayRoof(VehicleCutawayKind::Rv),
                        owner,
                        Transform::IDENTITY,
                        Visibility::Hidden,
                        ChildOf(root),
                    ))
                    .id();
                commands.spawn((
                    VehicleCutawayLight(VehicleCutawayKind::Rv),
                    owner,
                    PointLight {
                        color: Color::srgb(1.0, 0.94, 0.84),
                        intensity: 5_500.0,
                        range: 6.5,
                        radius: 0.32,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(0.0, 2.25, -0.4),
                    ChildOf(root),
                ));
                let p_root = commands
                    .spawn((
                        Transform::from_translation(Vec3::new(0.54, 0.52, -1.68)),
                        Visibility::Inherited,
                        ChildOf(root),
                    ))
                    .id();
                let person = Clerk::attach_for_pooled(
                    &mut commands,
                    &mut meshes,
                    &assets,
                    &mut pool,
                    p_root,
                    world.seed() ^ 0x5256_0001,
                    worldgen::furnishing::InteriorUse::Domestic,
                );
                (root, Some(roof), Some((p_root, person)))
            }
            DrivenVisualKind::Bicycle => {
                let root = commands
                    .spawn((
                        WorldAssetRoot(
                            server.load(GltfAssetLabel::Scene(0).from_asset(BICYCLE_BODY)),
                        ),
                        active.pose,
                        Visibility::Inherited,
                    ))
                    .id();
                (root, None, None)
            }
        };
        scene.active = Some(ActiveVehicleEntity {
            kind: active.kind,
            vehicle_id: active.vehicle_id,
            paint: active.paint,
            root,
            roof,
            passenger,
            origin_parked_at: active.point,
            smooth_world_pos: active.world_pos,
            smooth_rot: active.pose.rotation,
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

        // Smoothly interpolate street driving motion & heading across tile steps so the
        // player-driven sedan/RV/bicycle glides cleanly along streets over live terrain_y.
        let dt = time.delta_secs().clamp(0.0, 0.1);
        let jump_dist = ent.smooth_world_pos.distance(active.world_pos);
        if jump_dist > 8.0 || dt <= 0.0 {
            ent.smooth_world_pos = active.world_pos;
            ent.smooth_rot = active.pose.rotation;
        } else {
            let alpha = 1.0 - (-dt * 14.0).exp();
            ent.smooth_world_pos = ent.smooth_world_pos.lerp(active.world_pos, alpha);
            ent.smooth_rot = ent.smooth_rot.slerp(active.pose.rotation, alpha);
        }
        let render_dx = ent.smooth_world_pos.x - origin.x as f32;
        let render_dz = ent.smooth_world_pos.z - origin.y as f32;
        let live_y = terrain_y(world, origin, render_dx, render_dz)
            + if world.driven_vehicle().is_some() {
                0.028
            } else {
                PAVEMENT_HEIGHT
            };
        let smooth_pose =
            Transform::from_xyz(render_dx, live_y, render_dz).with_rotation(ent.smooth_rot);
        if let Ok(mut t) = transforms.get_mut(ent.root) {
            *t = smooth_pose;
        } else {
            commands.entity(ent.root).insert(smooth_pose);
        }
        if let Some(roof) = ent.roof {
            commands.entity(roof).insert(Visibility::Hidden);
        }
        if let Some((_, ref person)) = ent.passenger {
            let motion = ClerkMotion {
                walk_metres: 0.0,
                stride: 0.0,
                load: ClerkLoad::Empty,
            };
            person.apply_traveler_poses(motion, Vec3::ZERO, true, &mut commands, &mut transforms);
        }
    }
}
