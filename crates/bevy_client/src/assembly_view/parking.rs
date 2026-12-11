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

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ParkedSedanBay(pub Point);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ParkedRvBay(pub Point);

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
            let center = ground(bay.center) - ground(coord.origin()) + Vec3::Y * PAVEMENT_HEIGHT;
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
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(rv_root),
            ));
        }
        self.islands.draw(region, coord, commands, parent, paint);
    }
}

fn active_car_or_rv_pose(
    world: &Sandbox,
    origin: Point,
) -> Option<(VehicleCutawayKind, Transform, [f32; 2], usize, Point)> {
    let target = world.vehicle_cutaway_target()?;
    let desired_kind = match target {
        VehicleCutawayKind::Car => VehicleKind::Car,
        VehicleCutawayKind::Rv => VehicleKind::Rv,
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
        let bay_facing = v
            .bay_id
            .and_then(|bid| world.parking.bays.get(&bid).map(|b| b.facing))
            .unwrap_or(0);
        (pt, bay_facing, v.bay_id.unwrap_or(0) as usize)
    } else {
        (world.player(), 0, 0)
    };
    let fwd = if target == VehicleCutawayKind::Rv
        && let sandbox_world::WorldSource::Region(region) = world.worldgen()
        && let Some(site) = region.rv_sites().iter().find(|s| s.center == point)
    {
        [site.forward[0] as f32, site.forward[1] as f32]
    } else {
        match facing % 4 {
            0 => [0.0f32, -1.0],
            1 => [1.0, 0.0],
            2 => [0.0, 1.0],
            _ => [-1.0, 0.0],
        }
    };
    let dx = (point.x - origin.x) as f32;
    let dz = (point.y - origin.y) as f32;
    let base_y = terrain_y(world, origin, dx, dz) + PAVEMENT_HEIGHT;
    let rot = match target {
        // street-sedan is +Z forward; vehicle-rv is -Z forward
        VehicleCutawayKind::Car => Quat::from_rotation_y(fwd[0].atan2(fwd[1])),
        VehicleCutawayKind::Rv => Quat::from_rotation_y((-fwd[0]).atan2(-fwd[1])),
        _ => Quat::IDENTITY,
    };
    let paint = bay_id % 6;
    Some((
        target,
        Transform::from_xyz(dx, base_y, dz).with_rotation(rot),
        fwd,
        paint,
        point,
    ))
}

pub(crate) fn car_or_rv_rider_position(world: &Sandbox, origin: Point) -> Option<Vec3> {
    let (kind, pose, _, _, _) = active_car_or_rv_pose(world, origin)?;
    let local_seat = match kind {
        VehicleCutawayKind::Car => Vec3::new(0.42, 0.02, -0.08),
        VehicleCutawayKind::Rv => Vec3::new(-0.54, 0.49, -1.68),
        _ => return None,
    };
    Some(pose.translation + pose.rotation * local_seat)
}

pub(crate) fn car_or_rv_rider_forward(world: &Sandbox) -> Option<[f32; 2]> {
    let (_, _, fwd, _, _) = active_car_or_rv_pose(world, Point::new(0, 0))?;
    Some(fwd)
}

#[derive(Default)]
pub(crate) struct ActiveCutawayScene {
    active: Option<(
        VehicleCutawayKind,
        usize,
        Entity,
        Entity,
        Option<(Entity, Clerk)>,
    )>,
}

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
    mut scene: Local<ActiveCutawayScene>,
) {
    let world = &expedition.world;
    let Some((kind, pose, _, paint, occupied_pt)) =
        active_car_or_rv_pose(world, expedition.render_origin)
    else {
        if let Some((_, _, root, _, _)) = scene.active.take() {
            commands.entity(root).despawn();
        }
        for (_, mut vis) in &mut static_sedans {
            vis.set_if_neq(Visibility::Inherited);
        }
        for (_, mut vis) in &mut static_rvs {
            vis.set_if_neq(Visibility::Inherited);
        }
        return;
    };

    for (bay, mut vis) in &mut static_sedans {
        vis.set_if_neq(if kind == VehicleCutawayKind::Car && bay.0 == occupied_pt {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
    for (bay, mut vis) in &mut static_rvs {
        let hide_static = kind == VehicleCutawayKind::Rv
            && (bay.0 == occupied_pt
                || (bay.0.x.abs_diff(occupied_pt.x) <= 24
                    && bay.0.y.abs_diff(occupied_pt.y) <= 24));
        vis.set_if_neq(if hide_static {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }

    let needs_spawn = scene
        .active
        .as_ref()
        .is_none_or(|(k, p, _, _, _)| *k != kind || *p != paint);
    if needs_spawn {
        if let Some((_, _, root, _, _)) = scene.active.take() {
            commands.entity(root).despawn();
        }
        let (body_path, roof_path, light_local, init_lumens) = match kind {
            VehicleCutawayKind::Car => (
                GltfAssetLabel::Scene(paint).from_asset(SEDAN_INTERIOR),
                GltfAssetLabel::Scene(paint).from_asset(SEDAN_ROOF),
                Vec3::new(0.0, 1.48, -0.05),
                2_200.0,
            ),
            VehicleCutawayKind::Rv => (
                GltfAssetLabel::Scene(0).from_asset(RV_BODY),
                GltfAssetLabel::Scene(0).from_asset(RV_ROOF),
                Vec3::new(0.0, 2.25, -0.4),
                5_500.0,
            ),
            _ => return,
        };
        let root = commands
            .spawn((
                WorldAssetRoot(server.load(body_path)),
                pose,
                Visibility::Inherited,
            ))
            .id();
        let roof = commands
            .spawn((
                WorldAssetRoot(server.load(roof_path)),
                VehicleCutawayRoof(kind),
                Transform::IDENTITY,
                Visibility::Hidden,
                ChildOf(root),
            ))
            .id();
        commands.spawn((
            VehicleCutawayLight(kind),
            PointLight {
                color: Color::srgb(1.0, 0.94, 0.84),
                intensity: init_lumens,
                range: 6.5,
                radius: 0.32,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(light_local),
            ChildOf(root),
        ));
        let passenger = if kind == VehicleCutawayKind::Rv {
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
            Some((p_root, person))
        } else {
            None
        };
        scene.active = Some((kind, paint, root, roof, passenger));
    }

    if let Some((_, _, root, roof, passenger)) = scene.active.as_ref() {
        if let Ok(mut t) = transforms.get_mut(*root) {
            *t = pose;
        } else {
            commands.entity(*root).insert(pose);
        }
        commands.entity(*roof).insert(Visibility::Hidden);
        if let Some((_, person)) = passenger {
            let motion = ClerkMotion {
                walk_metres: 0.0,
                stride: 0.0,
                load: ClerkLoad::Empty,
            };
            person.apply_traveler_poses(motion, Vec3::ZERO, true, &mut commands, &mut transforms);
        }
    }
}
