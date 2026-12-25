//! The moving load is a projection of a persisted waybill and its route.
use super::*;
use crate::{
    assembly_view::compound_grocery::grocery_clerk,
    character_cast::{Cc0PoseHint, CharacterAssetRegistry, SimCastActor},
};
use sandbox_world::site_cast_sim::{ActorHeldProp, ActorPosture};
use std::collections::BTreeMap;
use worldgen::furnishing::InteriorUse;
use worldgen::regional::WORKS_RECEIVING_SKIDS_REGION_GENERATOR_VERSION;

type Waybill = (Point, Point, u64);

const WORKS_CART_PORTER_LOCAL: Vec3 = Vec3::new(0.0, 0.0, -1.14);

#[derive(Default)]
pub(crate) struct Carts {
    entities: BTreeMap<Waybill, DrawnCart>,
    meshes: BTreeMap<u16, Handle<Mesh>>,
}

struct DrawnCart {
    root: Entity,
    staging: Option<Entity>,
    quantity: u16,
    porter_id: u64,
    porter: Option<Entity>,
}

impl DrawnCart {
    fn spawn_porter(
        commands: &mut Commands,
        registry: Option<&CharacterAssetRegistry>,
        porter_id: u64,
        pose: Transform,
        forward: [i32; 2],
        walking: bool,
    ) -> Option<Entity> {
        let reg = registry?;
        let world_pos = pose.transform_point(WORKS_CART_PORTER_LOCAL);
        let yaw_rad = grocery_clerk::forward_yaw_rad([forward[0] as f32, forward[1] as f32]);
        let (posture, speed) = if walking {
            (ActorPosture::WalkNatural, 1.10)
        } else {
            (ActorPosture::WorkTending, 0.0)
        };
        let dna = grocery_clerk::role_dna(porter_id, "Works Porter", InteriorUse::Woodworking);
        Some(grocery_clerk::spawn_transit_cc0_actor(
            commands,
            reg,
            format!("WorksCartPorterCC0_{porter_id}"),
            format!("works_cart_porter_{porter_id}"),
            porter_id,
            dna,
            world_pos,
            yaw_rad,
            posture,
            Cc0PoseHint::PushCart,
            ActorHeldProp::None,
            true,
            (porter_id & 31) as f32 * 0.13,
            speed,
            Visibility::Inherited,
        ))
    }

    fn spawn(
        commands: &mut Commands,
        assets: &ViewAssets,
        registry: Option<&CharacterAssetRegistry>,
        cart_mesh: Handle<Mesh>,
        cart: &sandbox_world::stock::WorksFreightCart,
        pose: Transform,
    ) -> Self {
        let root = commands
            .spawn((
                Mesh3d(cart_mesh),
                MeshMaterial3d(assets.material.clone()),
                pose,
                Visibility::Inherited,
            ))
            .id();
        let porter = Self::spawn_porter(
            commands,
            registry,
            cart.porter_id,
            pose,
            cart.direction,
            cart.walking,
        );
        Self {
            root,
            staging: None,
            quantity: cart.quantity,
            porter_id: cart.porter_id,
            porter,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn project_porter(
        &mut self,
        commands: &mut Commands,
        registry: Option<&CharacterAssetRegistry>,
        sim_actors: &mut Query<(&mut SimCastActor, &mut Transform)>,
        cart: &sandbox_world::stock::WorksFreightCart,
        pose: Transform,
        dt: f32,
        elapsed_s: f32,
    ) {
        if self.porter.is_none() && registry.is_some() {
            self.porter = Self::spawn_porter(
                commands,
                registry,
                self.porter_id,
                pose,
                cart.direction,
                cart.walking,
            );
            return;
        }
        let Some(porter_ent) = self.porter else {
            return;
        };
        if let Ok((mut actor, mut tf)) = sim_actors.get_mut(porter_ent) {
            let world_pos = pose.transform_point(WORKS_CART_PORTER_LOCAL);
            let yaw_rad = grocery_clerk::forward_yaw_rad([
                cart.direction[0] as f32,
                cart.direction[1] as f32,
            ]);
            let (posture, speed) = if cart.walking {
                (ActorPosture::WalkNatural, 1.10)
            } else {
                (ActorPosture::WorkTending, 0.0)
            };
            grocery_clerk::update_transit_cc0_actor(
                &mut actor,
                &mut tf,
                world_pos,
                yaw_rad,
                posture,
                Cc0PoseHint::PushCart,
                speed,
                ActorHeldProp::None,
                dt,
                elapsed_s,
            );
        }
    }

    fn stage(
        &mut self,
        commands: &mut Commands,
        assets: &ViewAssets,
        transforms: &mut Query<&mut Transform, Without<SimCastActor>>,
        placement: Option<(Transform, [f32; 2])>,
    ) {
        let Some((pose, offsets)) = placement else {
            if let Some(root) = self.staging.take() {
                commands.entity(root).despawn();
            }
            return;
        };
        if let Some(root) = self.staging {
            if let Ok(mut transform) = transforms.get_mut(root) {
                *transform = pose;
            }
            return;
        }

        // Unlike the porter and the load, the yard furniture stays on the pad.
        let root = commands.spawn((pose, Visibility::Inherited)).id();
        for x in offsets {
            commands.spawn((
                WorldAssetRoot(assets.works_loading.skid()),
                Transform::from_xyz(x, 0.0, 0.0),
                Visibility::Inherited,
                ChildOf(root),
            ));
        }
        self.staging = Some(root);
    }

    fn despawn(self, commands: &mut Commands) {
        commands.entity(self.root).despawn();
        if let Some(porter) = self.porter {
            commands.entity(porter).despawn();
        }
        if let Some(root) = self.staging {
            commands.entity(root).despawn();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    registry: Option<Res<CharacterAssetRegistry>>,
    time: Res<Time>,
    mut sim_actors: Query<(&mut SimCastActor, &mut Transform)>,
    mut transforms: Query<&mut Transform, Without<SimCastActor>>,
    mut scene: Local<Carts>,
) {
    let world = &expedition.world;
    let dt = time.delta_secs();
    let elapsed_s = time.elapsed_secs();
    let mut previous = std::mem::take(&mut scene.entities);
    let show_skids = assets.live.is_some()
        && world.generation_version() >= WORKS_RECEIVING_SKIDS_REGION_GENERATOR_VERSION;
    if world.player_level() == 0 {
        let interior = world.active_building_plan().map(|building| building.id);
        let player = world.player();
        for cart in world.works_freight_carts() {
            let bay = match world.worldgen() {
                WorldSource::Region(region) => {
                    cart.bay.and_then(|at| region.works_loading_bay_at(at))
                }
                _ => None,
            };
            if let Some(building) = interior
                && (building != cart.receiver || bay.is_none())
            {
                continue;
            }
            let [x, z] = cart.position;
            if (x - player.x as f32).abs() > 48. || (z - player.y as f32).abs() > 48. {
                continue;
            }
            let at = Vec3::new(
                x - expedition.render_origin.x as f32,
                PAVEMENT_HEIGHT,
                z - expedition.render_origin.y as f32,
            );
            let yaw = grocery_clerk::forward_yaw_rad([
                cart.direction[0] as f32,
                cart.direction[1] as f32,
            ]);
            let pose = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw));
            let key = (cart.origin, cart.receiver, cart.departed);
            let mesh = scene
                .meshes
                .entry(cart.quantity)
                .or_insert_with(|| meshes.add(cart_mesh(cart.quantity).into_mesh()))
                .clone();
            let mut rig = if let Some(mut rig) = previous.remove(&key) {
                if let Ok(mut transform) = transforms.get_mut(rig.root) {
                    *transform = pose;
                }
                if rig.quantity != cart.quantity {
                    commands.entity(rig.root).insert(Mesh3d(mesh));
                    rig.quantity = cart.quantity;
                }
                rig
            } else {
                DrawnCart::spawn(
                    &mut commands,
                    &assets,
                    registry.as_deref(),
                    mesh,
                    &cart,
                    pose,
                )
            };
            rig.project_porter(
                &mut commands,
                registry.as_deref(),
                &mut sim_actors,
                &cart,
                pose,
                dt,
                elapsed_s,
            );
            let staging = if show_skids && cart.at_receiving {
                bay.and_then(|bay| loading::fit_skids(bay, expedition.render_origin))
            } else {
                None
            };
            rig.stage(&mut commands, &assets, &mut transforms, staging);
            scene.entities.insert(key, rig);
        }
    }
    for (_, rig) in previous {
        rig.despawn(&mut commands);
    }
}

fn cart_mesh(quantity: u16) -> Batch {
    let mut b = Batch::default();
    let steel = color([0.26, 0.37, 0.37], 1.);
    let timber = color([0.64, 0.45, 0.26], 1.);
    for x in [-0.314, 0.314] {
        b.box_at(Vec3::new(x, 0.274, 0.), Vec3::new(0.044, 0.09, 1.58), steel);
        b.box_at(
            Vec3::new(x, 0.68, -0.71),
            Vec3::new(0.042, 0.76, 0.044),
            steel,
        );
    }
    b.box_at(
        Vec3::new(0., 1.05, -0.71),
        Vec3::new(0.68, 0.046, 0.053),
        steel,
    );
    for z in [-0.58, 0.58] {
        b.box_at(Vec3::new(0., 0.22, z), Vec3::new(0.62, 0.052, 0.048), steel);
        for x in [-0.325, 0.325] {
            wheel(&mut b, Vec3::new(x, 0.158, z));
        }
    }
    for n in -2..=2 {
        b.box_at(
            Vec3::new(n as f32 * 0.134, 0.347, 0.),
            Vec3::new(0.127, 0.064, 1.50),
            timber,
        );
    }
    for n in 0..quantity {
        let x = (f32::from(n % 3) - 1.) * 0.194;
        let y = 0.417 + f32::from(n / 3) * 0.073;
        b.box_at(
            Vec3::new(x, y, 0.062 + f32::from(n % 2) * 0.043),
            Vec3::new(0.187, 0.067, 1.51),
            color(
                if n % 2 == 0 {
                    [0.76, 0.57, 0.33]
                } else {
                    [0.65, 0.47, 0.29]
                },
                1.,
            ),
        );
    }
    if quantity > 0 {
        for z in [-0.32, 0.42] {
            let top = 0.453 + f32::from((quantity - 1) / 3) * 0.073;
            let n = quantity.min(3) as f32;
            b.box_at(
                Vec3::new((n - 3.) * 0.097, top, z),
                Vec3::new(0.193 * n, 0.008, 0.035),
                color([0.25, 0.28, 0.24], 1.),
            );
        }
    }
    b
}

fn wheel(b: &mut Batch, center: Vec3) {
    let tire = color([0.14, 0.15, 0.14], 1.);
    let hub = color([0.50, 0.52, 0.47], 1.);
    let radius = 0.152;
    let point = |i: u32, x: f32, r: f32| {
        let a = std::f32::consts::TAU * i as f32 / 12.;
        center + Vec3::new(x, a.cos() * r, a.sin() * r)
    };
    for i in 0..12 {
        b.face(
            [
                point(i, -0.04, radius),
                point(i + 1, -0.04, radius),
                point(i + 1, 0.04, radius),
                point(i, 0.04, radius),
            ],
            tire,
        );
        for side in [-1., 1.] {
            let ring = |j, r| point(j, side * 0.04, r);
            let mut quad = [
                ring(i, radius),
                ring(i + 1, radius),
                ring(i + 1, 0.061),
                ring(i, 0.061),
            ];
            if side < 0. {
                quad.reverse();
            }
            b.face(quad, tire);
            let mut cap = [
                ring(i, 0.062),
                ring(i + 1, 0.062),
                ring(i + 1, 0.),
                ring(i, 0.),
            ];
            if side < 0. {
                cap.reverse();
            }
            b.face(cap, hub);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn works_cart_porter_stands_behind_push_bar_with_canonical_yaw() {
        let offset = std::hint::black_box(WORKS_CART_PORTER_LOCAL);
        assert_eq!(offset.y, 0.0);
        assert!(offset.z < -0.71);
        for dir in [[0, 1], [1, 0], [0, -1], [-1, 0]] {
            let yaw = grocery_clerk::forward_yaw_rad([dir[0] as f32, dir[1] as f32]);
            let fwd = Quat::from_rotation_y(yaw) * Vec3::Z;
            assert!((fwd.x - dir[0] as f32).abs() < 1e-5);
            assert!((fwd.z - dir[1] as f32).abs() < 1e-5);
        }
    }
}
