//! Project the van and the single lot transferred from its floor to the grocer.
use super::*;
use crate::Expedition;
use sandbox_world::stock::{
    CompoundGroceryVanPose, GroceryDeliveryPhase, GroceryHandlingPhase, GroceryUnloaderPose,
};
use std::{collections::BTreeMap, f32::consts::TAU};
use worldgen::regional::{
    GROCERY_DELIVERY_REGION_GENERATOR_VERSION, GroceryCourtSurface, GroceryServiceCourt,
    GroceryVanPose,
};

pub(in crate::assembly_view) const SILL: Vec3 = Vec3::new(0., 0.525, 1.910);

pub(in crate::assembly_view) fn draw_court(
    geom: &mut ChunkGeometry,
    court: &GroceryServiceCourt,
    surface: GroceryCourtSurface,
    point: Point,
    origin: Point,
    lod: Lod,
) {
    use GroceryCourtSurface::{Apron, Crossing, Drive};
    let at = ground(point) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    let (finish, rgb) = match surface {
        Drive => (Surface::Asphalt, [0.45, 0.46, 0.45]),
        Apron => (Surface::FrontageBroomConcrete, [0.74, 0.73, 0.68]),
        Crossing => (Surface::Concrete, [0.77, 0.73, 0.65]),
    };
    let paving = if geom.habitat_trees {
        geom.ground_surfaces.with(finish)
    } else {
        &mut geom.ground
    };
    paving.horizontal(at, Vec2::ONE, color(rgb, 1.));
    if lod == Lod::Far {
        return;
    }

    let [dx, dz] = court.outward;
    let forward = Vec3::new(dx as f32, 0., dz as f32);
    let right = Vec3::new(-forward.z, 0., forward.x);
    let x = point.x - court.sidewalk.x;
    let z = point.y - court.sidewalk.y;
    let along = x * dx + z * dz;
    let across = -x * dz + z * dx;
    let ink = color(rgb, 0.64);
    let face = at + Vec3::Y * 0.002;
    match surface {
        Apron => {
            // Three-metre panels continue through chunk boundaries. Joint strips
            // stay within each signed tile, including the narrow path to the door.
            let anchor = court.delivery.unload_stand;
            if (point.x - anchor.x).rem_euclid(3) == 0 {
                geom.decor
                    .horizontal(face + Vec3::X * 0.491, Vec2::new(0.018, 1.), ink);
            }
            if (point.y - anchor.y).rem_euclid(3) == 0 {
                geom.decor
                    .horizontal(face + Vec3::Z * 0.491, Vec2::new(1., 0.018), ink);
            }
        }
        Crossing if across.rem_euclid(2) == 0 => {
            // Align the scoring across the two sidewalk rows, perpendicular to
            // pedestrian travel and continuous through the driveway opening.
            let size = Vec2::new(
                forward.x.abs() + right.x.abs() * 0.018,
                forward.z.abs() + right.z.abs() * 0.018,
            );
            geom.decor.horizontal(face + right * 0.491, size, ink);
        }
        Drive
            if along == -1
                && across.abs() <= 1
                && court
                    .delivery
                    .crossing
                    .contains(&Point::new(point.x + dx, point.y + dz)) =>
        {
            // One short line of yield teeth faces the departing driver. Leave
            // the public walking surface and the unloading contact unpainted.
            let back = face + forward * 0.18;
            let tip = face - forward * 0.26;
            geom.decor.face(
                [
                    back - right * 0.18,
                    tip - right * 0.017,
                    tip + right * 0.017,
                    back + right * 0.18,
                ],
                color([0.85, 0.83, 0.73], 0.92),
            );
        }
        _ => {}
    }
}

pub(in crate::assembly_view) fn mark_bay(
    paint: &mut Batch,
    world: &Sandbox,
    plan: &BuildingPlan,
    origin: Point,
) {
    if world.generation_version() < GROCERY_DELIVERY_REGION_GENERATOR_VERSION {
        return;
    }
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    let Some(grocery) = super::fit(world, plan) else {
        return;
    };
    let Some(delivery) = region.compound_grocery_delivery(plan, &grocery) else {
        return;
    };
    let bay = delivery.route[delivery.bay_index];
    let position = center(world, origin, bay) + Vec3::Y * 0.007;
    let rotation = heading(bay);
    let amber = color([0.83, 0.59, 0.28], 0.93);
    for side in [-1., 1.] {
        for z in [-1.33, 0., 1.33] {
            paint.oriented_box(
                position + rotation * Vec3::new(side * 1.06, 0., z),
                Vec3::new(0.062, 0.002, 1.15),
                rotation,
                amber,
            );
        }
        for end in [-1., 1.] {
            paint.oriented_box(
                position + rotation * Vec3::new(side * 0.85, 0., end * 2.30),
                Vec3::new(0.48, 0.002, 0.062),
                rotation,
                amber,
            );
        }
    }
}

#[derive(Default)]
pub(crate) struct Fleet(BTreeMap<Point, Van>);

pub(in crate::assembly_view) struct VanShell {
    pub(in crate::assembly_view) root: Entity,
    closed: Entity,
    open: Entity,
    cargo_light: Entity,
}

impl VanShell {
    pub(in crate::assembly_view) fn spawn(commands: &mut Commands, server: &AssetServer) -> Self {
        let root = commands
            .spawn((Transform::IDENTITY, Visibility::Hidden))
            .id();
        let mut scene = |path| {
            commands
                .spawn((
                    WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
                    Transform::IDENTITY,
                    ChildOf(root),
                    Visibility::Hidden,
                ))
                .id()
        };
        let closed = scene("kits/models/grocer166-van-closed.glb");
        let open = scene("kits/models/grocer166-van-open.glb");
        let cargo_light = commands
            .spawn((
                PointLight {
                    color: Color::srgb(1., 0.91, 0.76),
                    intensity: 85.,
                    range: 1.35,
                    ..default()
                },
                Transform::from_xyz(0., 1.66, 1.84),
                ChildOf(root),
                Visibility::Hidden,
            ))
            .id();
        Self {
            root,
            closed,
            open,
            cargo_light,
        }
    }

    pub(in crate::assembly_view) fn show<
        TF: bevy::ecs::query::QueryFilter,
        VF: bevy::ecs::query::QueryFilter,
    >(
        &self,
        commands: &mut Commands,
        transforms: &mut Query<&mut Transform, TF>,
        visibilities: &mut Query<&mut Visibility, VF>,
        transform: Transform,
        open: bool,
    ) {
        if let Ok(mut t) = transforms.get_mut(self.root) {
            *t = transform;
        } else {
            commands.entity(self.root).insert(transform);
        }
        if let Ok(mut vis) = visibilities.get_mut(self.root) {
            vis.set_if_neq(Visibility::Inherited);
        } else {
            commands.entity(self.root).insert(Visibility::Inherited);
        }
        for (entity, show) in [
            (self.closed, !open),
            (self.open, open),
            (self.cargo_light, open),
        ] {
            let next = if show {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if let Ok(mut vis) = visibilities.get_mut(entity) {
                vis.set_if_neq(next);
            } else {
                commands.entity(entity).insert(next);
            }
        }
    }
}

struct Van {
    shell: VanShell,
    cargo: Lug,
    worker: Option<HandlingRig>,
}

impl Van {
    fn spawn(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut inhabited::CharacterAssetPool,
        server: &AssetServer,
    ) -> Self {
        let shell = VanShell::spawn(commands, server);
        let cargo = Lug::spawn(
            commands,
            meshes,
            assets,
            pool,
            lug_model(server),
            shell.root,
        );
        Self {
            shell,
            cargo,
            worker: None,
        }
    }

    fn despawn(self, commands: &mut Commands) {
        commands.entity(self.shell.root).despawn();
        if let Some(worker) = self.worker {
            worker.despawn(commands);
        }
    }

    fn project_van(
        &self,
        commands: &mut Commands,
        transforms: &mut Query<&mut Transform, Without<SimCastActor>>,
        visibilities: &mut Query<&mut Visibility>,
        world: &Sandbox,
        origin: Point,
        pose: CompoundGroceryVanPose,
    ) -> Transform {
        let fraction = world.tick_fraction();
        let position =
            center(world, origin, pose.at).lerp(center(world, origin, pose.next), fraction);
        let rotation = heading(pose.at).slerp(heading(pose.next), fraction);
        let transform = Transform::from_translation(position).with_rotation(rotation);
        let open = matches!(
            pose.phase,
            GroceryDeliveryPhase::Waiting | GroceryDeliveryPhase::Unloading
        );
        self.shell
            .show(commands, transforms, visibilities, transform, open);
        let deck = (open && pose.unloader.is_none() && pose.cargo > 0)
            .then(|| Transform::from_translation(SILL));
        self.cargo
            .project(commands, transforms, visibilities, deck, pose.cargo);
        transform
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<ViewAssets>,
    server: Res<AssetServer>,
    mut pool: ResMut<inhabited::CharacterAssetPool>,
    registry: Option<Res<CharacterAssetRegistry>>,
    time: Res<Time>,
    mut sim_actors: Query<(&mut SimCastActor, &mut Transform)>,
    mut transforms: Query<&mut Transform, Without<SimCastActor>>,
    mut visibilities: Query<&mut Visibility>,
    expedition: Res<Expedition>,
    mut fleet: Local<Fleet>,
) {
    let world = &expedition.world;
    if world.generation_version() < GROCERY_DELIVERY_REGION_GENERATOR_VERSION && fleet.0.is_empty()
    {
        return;
    }
    let dt = time.delta_secs();
    let elapsed_s = time.elapsed_secs();
    let mut previous = std::mem::take(&mut fleet.0);
    let origin = expedition.render_origin;
    let active = world.active_building_plan().map(|plan| plan.id);
    for (shop, pose) in world.compound_grocery_vans() {
        if !expedition
            .views
            .get(&pose.at.point.chunk())
            .is_some_and(|view| view.lod != Lod::Far)
            && !pose.unloader.is_some_and(|_| active == Some(shop))
        {
            continue;
        }
        let mut van = previous
            .remove(&shop)
            .unwrap_or_else(|| Van::spawn(&mut commands, &mut meshes, &assets, &mut pool, &server));
        let transform = van.project_van(
            &mut commands,
            &mut transforms,
            &mut visibilities,
            world,
            origin,
            pose,
        );
        let worker = pose.unloader.filter(|worker| {
            active == Some(shop) || world.worldgen().building_id_at(worker.at) != Some(shop)
        });
        if let Some(old) = van
            .worker
            .take_if(|old| worker.is_none_or(|pose| pose.id != old.id))
        {
            old.despawn(&mut commands);
        }
        if let Some(worker) = worker {
            let (position, motion) = unloader_motion(world, origin, shop, transform, worker);
            let moving = worker.at != worker.next;
            let yaw = grocery_clerk::cardinal_facing_yaw_rad(worker.facing);
            let (posture, held_prop, move_speed) = motion.cc0_pose(moving, true);
            let body = van.worker.get_or_insert_with(|| {
                HandlingRig::spawn_with_registry(
                    &mut commands,
                    &mut meshes,
                    &assets,
                    &mut pool,
                    registry.as_deref(),
                    lug_model(&server),
                    worker.id,
                    "Delivery Driver",
                    InteriorUse::Service,
                    position,
                    yaw,
                    posture,
                    held_prop,
                    move_speed,
                )
            });
            body.project_direct(
                &mut commands,
                registry.as_deref(),
                &mut sim_actors,
                &mut transforms,
                &mut visibilities,
                position,
                worker.facing,
                moving,
                true,
                motion,
                worker.cargo,
                dt,
                elapsed_s,
            );
        }
        fleet.0.insert(shop, van);
    }
    for van in previous.into_values() {
        van.despawn(&mut commands);
    }
}

pub(in crate::assembly_view) fn center(
    world: &Sandbox,
    origin: Point,
    pose: GroceryVanPose,
) -> Vec3 {
    let [x, z] = pose.offset_mm.map(|offset| f32::from(offset) / 1000.);
    ground_rel(pose.point, origin) + Vec3::new(x, pavement(world, pose.point), z)
}

pub(in crate::assembly_view) fn heading(pose: GroceryVanPose) -> Quat {
    Quat::from_rotation_y(-TAU * (f32::from(pose.heading) / 65536.))
}

fn pavement(world: &Sandbox, point: Point) -> f32 {
    if world.tile(point).terrain == Terrain::Pavement {
        PAVEMENT_HEIGHT
    } else {
        0.
    }
}

fn unloader_motion(
    world: &Sandbox,
    origin: Point,
    shop: Point,
    van: Transform,
    worker: GroceryUnloaderPose,
) -> (Vec3, ClerkMotion) {
    let ground_at = |point| {
        let y = if world.worldgen().building_id_at(point) == Some(shop) {
            FLOOR
        } else {
            pavement(world, point)
        };
        ground_rel(point, origin) + Vec3::Y * y
    };
    let fraction = world.tick_fraction();
    let distance = if worker.at == worker.next {
        0.
    } else {
        fraction
    };
    let position = ground_at(worker.at).lerp(ground_at(worker.next), distance);
    let portion = (f32::from(worker.phase_elapsed) + fraction) * 0.5;
    let load = match worker.phase {
        GroceryHandlingPhase::Pickup => {
            let contact = van.transform_point(SILL) - position;
            let forward = facing(worker.facing) * Vec3::NEG_Z;
            ClerkLoad::Pickup {
                deck: contact.y,
                reach: contact.dot(forward),
                portion,
            }
        }
        GroceryHandlingPhase::Carrying | GroceryHandlingPhase::Waiting => ClerkLoad::Carry,
        GroceryHandlingPhase::Handoff => ClerkLoad::Handoff {
            deck: RECEIVING_DECK.0.y,
            reach: 0.860,
            portion,
        },
    };
    (
        position,
        ClerkMotion {
            walk_metres: worker.walked_metres as f32 + distance,
            stride: (std::f32::consts::PI * distance).sin(),
            load,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::{GROCERY_SERVICE_COURT_REGION_GENERATOR_VERSION, RegionalWorld};

    #[test]
    fn signed_grocery_surfaces_stop_at_their_tile_and_yield_on_the_private_side() {
        let region =
            RegionalWorld::with_version(42, GROCERY_SERVICE_COURT_REGION_GENERATOR_VERSION)
                .unwrap();
        let court = region.grocery_service_courts().next().unwrap();
        let [dx, dz] = court.outward;
        let forward = Vec3::new(dx as f32, 0., dz as f32);
        let mut teeth = 0;
        for &(point, surface) in &court.surfaces {
            let mut geometry = ChunkGeometry::default();
            draw_court(&mut geometry, court, surface, point, point, Lod::Near);
            assert_eq!(geometry.ground.indices.len(), 6);
            for &[x, y, z] in &geometry.decor.positions {
                assert!(x.abs() <= 0.501 && z.abs() <= 0.501);
                assert!((y - PAVEMENT_HEIGHT).abs() <= 0.004);
            }
            if surface == GroceryCourtSurface::Drive && !geometry.decor.positions.is_empty() {
                let public = Point::new(point.x + dx, point.y + dz);
                assert!(court.delivery.crossing.contains(&public));
                assert_eq!(geometry.decor.positions.len(), 4);
                let base = Vec3::from(geometry.decor.positions[0]);
                let tip = Vec3::from(geometry.decor.positions[1]);
                assert!((base - tip).dot(forward) > 0.4);
                assert!(geometry.decor.normals[0][1] > 0.99);
                teeth += 1;
            }
        }
        assert!((1..=3).contains(&teeth));
    }
}
