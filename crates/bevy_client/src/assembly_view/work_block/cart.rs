//! The moving load is a projection of a persisted waybill and its route.
use super::*;
use std::collections::BTreeMap;
use worldgen::regional::WORKS_RECEIVING_SKIDS_REGION_GENERATOR_VERSION;

type Waybill = (Point, Point, u64);

#[derive(Default)]
pub(crate) struct Carts {
    entities: BTreeMap<Waybill, DrawnCart>,
    meshes: BTreeMap<u16, Handle<Mesh>>,
}

struct DrawnCart {
    root: Entity,
    staging: Option<Entity>,
    quantity: u16,
    hips: [Entity; 2],
    knees: [Entity; 2],
}

impl DrawnCart {
    fn spawn(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut inhabited::CharacterAssetPool,
        cart_mesh: Handle<Mesh>,
        cart: &sandbox_world::stock::WorksFreightCart,
        pose: Transform,
    ) -> Self {
        let root = commands
            .spawn((
                Mesh3d(cart_mesh),
                MeshMaterial3d(assets.material.clone()),
                pose,
            ))
            .id();
        let parts = pool.get_or_build_porter_parts(
            cart.porter_id,
            worldgen::furnishing::InteriorUse::Woodworking,
            meshes,
        );
        let cloth = assets
            .live
            .as_ref()
            .map_or(&assets.material, |live| &live.linen);
        let mut part = |parent: Entity,
                        mesh: Handle<Mesh>,
                        material: &Handle<StandardMaterial>,
                        transform: Transform| {
            commands
                .spawn((
                    ChildOf(parent),
                    Mesh3d(mesh),
                    MeshMaterial3d(material.clone()),
                    transform,
                ))
                .id()
        };
        // With these joint angles the palm centres fall at y=1.05, z=-0.71,
        // directly on the bar. The feet move independently of the fixed grip.
        let body = part(root, parts.torso, cloth, Transform::from_xyz(0., 0., -1.14));
        part(body, parts.trim, &assets.material, Transform::IDENTITY);
        part(body, parts.head, &assets.material, Transform::IDENTITY);
        let sleeve = parts.sleeve;
        let forearm = parts.forearm;
        let thigh = parts.thigh;
        let shin = parts.shin;
        let legs: [(Entity, Entity); 2] = [-1., 1.].map(|side| {
            let shoulder = part(
                body,
                sleeve.clone(),
                cloth,
                Transform::from_xyz(side * 0.211, 1.19, 0.)
                    .with_rotation(Quat::from_rotation_x(-0.88)),
            );
            part(
                shoulder,
                forearm.clone(),
                &assets.material,
                Transform::from_xyz(0., -0.244, 0.).with_rotation(Quat::from_rotation_x(-0.80)),
            );
            let hip = part(
                body,
                thigh.clone(),
                cloth,
                Transform::from_xyz(side * 0.094, 0.72, 0.),
            );
            let knee = part(
                hip,
                shin.clone(),
                &assets.material,
                Transform::from_xyz(0., -0.346, 0.),
            );
            (hip, knee)
        });
        Self {
            root,
            staging: None,
            quantity: cart.quantity,
            hips: legs.map(|(hip, _)| hip),
            knees: legs.map(|(_, knee)| knee),
        }
    }

    fn stride(
        &self,
        cart: &sandbox_world::stock::WorksFreightCart,
        transforms: &mut Query<&mut Transform>,
    ) {
        let phase = cart.walk_phase * std::f32::consts::TAU;
        for ((hip, knee), side) in self.hips.into_iter().zip(self.knees).zip([-1., 1.]) {
            let swing = if cart.walking {
                side * phase.sin() * 0.39
            } else {
                0.
            };
            let bend = if cart.walking {
                (side * phase.cos()).max(0.) * 0.54
            } else {
                0.
            };
            if let Ok(mut pose) = transforms.get_mut(hip) {
                pose.rotation = Quat::from_rotation_x(swing);
            }
            if let Ok(mut pose) = transforms.get_mut(knee) {
                pose.rotation = Quat::from_rotation_x(bend);
            }
        }
    }

    fn stage(
        &mut self,
        commands: &mut Commands,
        assets: &ViewAssets,
        transforms: &mut Query<&mut Transform>,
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
}

pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut pool: ResMut<inhabited::CharacterAssetPool>,
    mut transforms: Query<&mut Transform>,
    mut scene: Local<Carts>,
) {
    let world = &expedition.world;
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
            let pose = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(
                (cart.direction[0] as f32).atan2(cart.direction[1] as f32),
            ));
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
                    &mut meshes,
                    &assets,
                    &mut pool,
                    mesh,
                    &cart,
                    pose,
                )
            };
            rig.stride(&cart, &mut transforms);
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
        commands.entity(rig.root).despawn();
        if let Some(root) = rig.staging {
            commands.entity(root).despawn();
        }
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
