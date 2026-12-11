//! An Airport Link passenger and their luggage, projected from the same service clock.
use std::collections::BTreeMap;

use bevy::{gltf::GltfAssetLabel, prelude::*, world_serialization::WorldAssetRoot};
use sandbox_world::{
    AirportLinkTraveler, AirportLinkTravelerActivity as Activity, Sandbox, WorldSource,
};
use worldgen::{Point, Terrain, furnishing::InteriorUse};

use super::{
    PAVEMENT_HEIGHT, ViewAssets,
    airport_link::vehicle_pose,
    compound_grocery::grocery_clerk::{Clerk, ClerkLoad, ClerkMotion},
};
use crate::Expedition;

const BAG: &str = "kits/models/airport178-carry-on.glb";
const HANDLE: Vec3 = Vec3::new(0., 0.805, 0.086);
const STOWED: Vec3 = Vec3::new(0.585, 0.525, 2.539);
const VIEW_METRES: u32 = 59;
const STEP_HEIGHT: f32 = 0.35;

#[derive(Default)]
pub(crate) struct Travelers(BTreeMap<Point, Traveler>);

struct Traveler {
    root: Entity,
    body: Clerk,
    bag: Entity,
    identity: u64,
}

impl Traveler {
    fn spawn(
        commands: &mut Commands,
        server: &AssetServer,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut super::inhabited::CharacterAssetPool,
        identity: u64,
    ) -> Self {
        let root = commands
            .spawn((Transform::IDENTITY, Visibility::Inherited))
            .id();
        let body = Clerk::attach_for_pooled(
            commands,
            meshes,
            assets,
            pool,
            root,
            identity,
            InteriorUse::Domestic,
        );
        let bag = commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(BAG))),
                Transform::IDENTITY,
                Visibility::Inherited,
            ))
            .id();
        Self {
            root,
            body,
            bag,
            identity,
        }
    }

    fn project(
        &self,
        commands: &mut Commands,
        transforms: &mut Query<&mut Transform>,
        world: &Sandbox,
        line: Point,
        origin: Point,
        traveler: AirportLinkTraveler,
    ) {
        let [x, z] = traveler.position;
        let [fx, fz] = traveler.forward;
        let seat = traveler.activity == Activity::Aboard;
        let transfer = matches!(traveler.activity, Activity::Boarding | Activity::Alighting);
        let point = Point::new(x.round() as i32, z.round() as i32);
        let grade = match world.tile(point).terrain {
            Terrain::Pavement => PAVEMENT_HEIGHT,
            Terrain::Road => 0.027,
            _ => 0.,
        };
        let foot = grade + (0.027 + STEP_HEIGHT - grade) * traveler.vehicle_fraction;
        let body = Transform::from_xyz(x - origin.x as f32, foot, z - origin.y as f32)
            .with_rotation(Quat::from_rotation_y((-fx).atan2(-fz)));
        if let Ok(mut t) = transforms.get_mut(self.root) {
            *t = body;
        } else {
            commands.entity(self.root).insert(body);
        }
        let offset = if transfer {
            Vec3::new(0.21, 0., 0.124)
        } else {
            Vec3::new(0.33, 0., 0.159)
        };
        let luggage = if seat {
            world
                .airport_link_pose(line)
                .map(|pose| {
                    vehicle_pose(pose, origin).mul_transform(Transform::from_translation(STOWED))
                })
                .unwrap_or_else(|| body.mul_transform(Transform::from_translation(offset)))
        } else {
            body.mul_transform(Transform::from_translation(offset))
        };
        if let Ok(mut t) = transforms.get_mut(self.bag) {
            *t = luggage;
        } else {
            commands.entity(self.bag).insert(luggage);
        }
        let motion = ClerkMotion {
            walk_metres: traveler.walked_metres,
            stride: if transfer {
                0.46
            } else if traveler.activity == Activity::Walking {
                0.74
            } else {
                0.
            },
            load: ClerkLoad::Empty,
        };
        self.body
            .apply_traveler_poses(motion, offset + HANDLE, seat, commands, transforms);
    }

    fn despawn(self, commands: &mut Commands) {
        commands.entity(self.root).despawn();
        commands.entity(self.bag).despawn();
    }
}

pub(crate) fn sync(
    mut commands: Commands,
    server: Res<AssetServer>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut pool: ResMut<super::inhabited::CharacterAssetPool>,
    mut transforms: Query<&mut Transform>,
    expedition: Res<Expedition>,
    mut scene: Local<Travelers>,
) {
    let world = &expedition.world;
    let mut old = std::mem::take(&mut scene.0);
    if world.player_level() == 0
        && !world.flying()
        && let WorldSource::Region(region) = world.worldgen()
    {
        let player = world.player();
        for line in region.airport_links() {
            let Some(pose) = world.airport_link_traveler(line.id) else {
                continue;
            };
            let [x, z] = pose.position.map(|value| value.round() as i32);
            if player.x.abs_diff(x) + player.y.abs_diff(z) > VIEW_METRES {
                continue;
            }
            let mut traveler = old.remove(&line.id).unwrap_or_else(|| {
                Traveler::spawn(
                    &mut commands,
                    &server,
                    &mut meshes,
                    &assets,
                    &mut pool,
                    pose.id,
                )
            });
            if traveler.identity != pose.id {
                traveler.despawn(&mut commands);
                traveler = Traveler::spawn(
                    &mut commands,
                    &server,
                    &mut meshes,
                    &assets,
                    &mut pool,
                    pose.id,
                );
            }
            traveler.project(
                &mut commands,
                &mut transforms,
                world,
                line.id,
                expedition.render_origin,
                pose,
            );
            scene.0.insert(line.id, traveler);
        }
    }
    for traveler in old.into_values() {
        traveler.despawn(&mut commands);
    }
}
