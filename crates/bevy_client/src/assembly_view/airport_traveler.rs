//! Seated `Aboard` Airport Link passenger and stowed luggage, projected from the service clock.
//! Non-`Aboard` waiting/walking/boarding/alighting travelers are owned exclusively by `crowd.rs`
//! so commuters never double-spawn.
use std::collections::BTreeMap;

use bevy::{gltf::GltfAssetLabel, prelude::*, world_serialization::WorldAssetRoot};
use sandbox_world::{
    AirportLinkTraveler, AirportLinkTravelerActivity as Activity, Sandbox, WorldSource,
    inhabitants::Temperament,
    resident_dna::ResidentDNA,
    site_cast_sim::{ActorHeldProp, ActorPosture},
};
use worldgen::Point;

use super::{airport_link::grounded_vehicle_pose, compound_grocery::grocery_clerk, terrain_y};
use crate::{
    Expedition,
    character_cast::{Cc0PoseHint, CharacterAssetRegistry, SimCastActor},
};

const BAG: &str = "kits/models/airport178-carry-on.glb";
const STOWED: Vec3 = Vec3::new(0.585, 0.525, 2.539);
const VIEW_METRES: u32 = 59;
const STEP_HEIGHT: f32 = 0.35;

/// Single-owner commuter partition: `airport_traveler.rs` renders ONLY `Aboard` travelers
/// seated inside the Airport Link shuttle; waiting/walking/boarding/alighting/visiting
/// travelers are owned solely by `crowd.rs`.
#[inline]
pub(crate) fn owns_traveler_activity(activity: Activity) -> bool {
    activity == Activity::Aboard
}

/// Canonical CC0 v3 forward yaw (`(sin(yaw), cos(yaw))` local `+Z`) for an Airport Link traveler.
#[inline]
pub(crate) fn traveler_forward_yaw(forward: [f32; 2]) -> f32 {
    grocery_clerk::forward_yaw_rad(forward)
}

#[derive(Default)]
pub(crate) struct Travelers(BTreeMap<Point, Traveler>);

struct Traveler {
    actor: Option<Entity>,
    bag: Entity,
    identity: u64,
}

impl Traveler {
    fn spawn_actor(
        commands: &mut Commands,
        registry: Option<&CharacterAssetRegistry>,
        identity: u64,
        world_pos: Vec3,
        yaw_rad: f32,
    ) -> Option<Entity> {
        let reg = registry?;
        let age = (24 + ((identity.wrapping_mul(29)) % 40)) as u8;
        let dna = ResidentDNA::from_stable_id(identity, age, Temperament::Steady);
        Some(grocery_clerk::spawn_transit_cc0_actor(
            commands,
            reg,
            format!("AirportLinkRiderCC0_{identity}"),
            format!("airport_link_rider_{identity}"),
            identity,
            dna,
            world_pos,
            yaw_rad,
            ActorPosture::SitTable,
            Cc0PoseHint::None,
            ActorHeldProp::None,
            false,
            (identity & 31) as f32 * 0.13,
            0.0,
            Visibility::Inherited,
        ))
    }

    fn spawn(
        commands: &mut Commands,
        server: &AssetServer,
        registry: Option<&CharacterAssetRegistry>,
        identity: u64,
        world_pos: Vec3,
        yaw_rad: f32,
    ) -> Self {
        let actor = Self::spawn_actor(commands, registry, identity, world_pos, yaw_rad);
        let bag = commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(BAG))),
                Transform::from_translation(world_pos),
                Visibility::Inherited,
            ))
            .id();
        Self {
            actor,
            bag,
            identity,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn project(
        &mut self,
        commands: &mut Commands,
        registry: Option<&CharacterAssetRegistry>,
        sim_actors: &mut Query<(&mut SimCastActor, &mut Transform)>,
        transforms: &mut Query<&mut Transform, Without<SimCastActor>>,
        world: &Sandbox,
        line: Point,
        origin: Point,
        traveler: AirportLinkTraveler,
        dt: f32,
        elapsed_s: f32,
    ) {
        let [x, z] = traveler.position;
        let dx = x - origin.x as f32;
        let dz = z - origin.y as f32;
        let ground_y = terrain_y(world, origin, dx, dz);
        let seat_pos = Vec3::new(dx, ground_y + 0.027 + STEP_HEIGHT, dz);
        let yaw_rad = traveler_forward_yaw(traveler.forward);

        if self.actor.is_none() && registry.is_some() {
            self.actor = Self::spawn_actor(commands, registry, self.identity, seat_pos, yaw_rad);
        } else if let Some(actor_ent) = self.actor
            && let Ok((mut actor, mut tf)) = sim_actors.get_mut(actor_ent)
        {
            grocery_clerk::update_transit_cc0_actor(
                &mut actor,
                &mut tf,
                seat_pos,
                yaw_rad,
                ActorPosture::SitTable,
                Cc0PoseHint::None,
                0.0,
                ActorHeldProp::None,
                dt,
                elapsed_s,
            );
        }

        let luggage = world
            .airport_link_pose(line)
            .map(|pose| {
                grounded_vehicle_pose(world, pose, origin)
                    .mul_transform(Transform::from_translation(STOWED))
            })
            .unwrap_or_else(|| {
                Transform::from_translation(seat_pos).with_rotation(Quat::from_rotation_y(yaw_rad))
            });
        if let Ok(mut t) = transforms.get_mut(self.bag) {
            *t = luggage;
        } else {
            commands.entity(self.bag).insert(luggage);
        }
    }

    fn despawn(self, commands: &mut Commands) {
        if let Some(actor) = self.actor {
            commands.entity(actor).despawn();
        }
        commands.entity(self.bag).despawn();
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    mut commands: Commands,
    server: Res<AssetServer>,
    registry: Option<Res<CharacterAssetRegistry>>,
    time: Res<Time>,
    mut sim_actors: Query<(&mut SimCastActor, &mut Transform)>,
    mut transforms: Query<&mut Transform, Without<SimCastActor>>,
    expedition: Res<Expedition>,
    mut scene: Local<Travelers>,
) {
    let world = &expedition.world;
    let origin = expedition.render_origin;
    let dt = time.delta_secs();
    let elapsed_s = time.elapsed_secs();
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
            // Single ownership: render ONLY seated `Aboard` riders; `crowd.rs` owns all other states.
            if !owns_traveler_activity(pose.activity) {
                continue;
            }
            let [x, z] = pose.position.map(|value| value.round() as i32);
            if player.x.abs_diff(x) + player.y.abs_diff(z) > VIEW_METRES {
                continue;
            }
            let dx = pose.position[0] - origin.x as f32;
            let dz = pose.position[1] - origin.y as f32;
            let seat_pos = Vec3::new(
                dx,
                terrain_y(world, origin, dx, dz) + 0.027 + STEP_HEIGHT,
                dz,
            );
            let yaw_rad = traveler_forward_yaw(pose.forward);
            let mut traveler = old.remove(&line.id).unwrap_or_else(|| {
                Traveler::spawn(
                    &mut commands,
                    &server,
                    registry.as_deref(),
                    pose.id,
                    seat_pos,
                    yaw_rad,
                )
            });
            if traveler.identity != pose.id {
                traveler.despawn(&mut commands);
                traveler = Traveler::spawn(
                    &mut commands,
                    &server,
                    registry.as_deref(),
                    pose.id,
                    seat_pos,
                    yaw_rad,
                );
            }
            traveler.project(
                &mut commands,
                registry.as_deref(),
                &mut sim_actors,
                &mut transforms,
                world,
                line.id,
                origin,
                pose,
                dt,
                elapsed_s,
            );
            scene.0.insert(line.id, traveler);
        }
    }
    for traveler in old.into_values() {
        traveler.despawn(&mut commands);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airport_traveler_owns_only_aboard_riders_with_canonical_forward_yaw() {
        assert!(owns_traveler_activity(Activity::Aboard));
        assert!(!owns_traveler_activity(Activity::Walking));
        assert!(!owns_traveler_activity(Activity::Waiting));
        assert!(!owns_traveler_activity(Activity::Boarding));
        assert!(!owns_traveler_activity(Activity::Alighting));
        assert!(!owns_traveler_activity(Activity::Visiting));

        for fwd in [[0.0, 1.0], [1.0, 0.0], [0.0, -1.0], [-1.0, 0.0]] {
            let yaw = traveler_forward_yaw(fwd);
            let dir = Quat::from_rotation_y(yaw) * Vec3::Z;
            assert!((dir.x - fwd[0]).abs() < 1e-5);
            assert!((dir.z - fwd[1]).abs() < 1e-5);
        }
    }
}
