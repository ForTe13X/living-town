//! Canonical CC0 v3 market porter and handcart deck tilt kinematics.
use super::compound_grocery::grocery_clerk;
use crate::character_cast::{Cc0PoseHint, CharacterAssetRegistry, SimCastActor};
use bevy::prelude::{Commands, Entity, Quat, Transform, Vec3, Visibility};
use sandbox_world::site_cast_sim::{ActorHeldProp, ActorPosture};
use worldgen::furnishing::InteriorUse;

const AXLE: Vec3 = Vec3::new(0., 0.112, 0.149);
const GRIP: Vec3 = Vec3::new(0., 1.084, 0.190);
pub(super) const TRAVEL_PITCH: f32 = 0.20;

#[derive(Clone, Copy)]
pub(super) struct PorterMotion {
    pub(super) pitch: f32,
    pub(super) walk_metres: f32,
    pub(super) moving: bool,
}

impl PorterMotion {
    fn pitch(self) -> f32 {
        if self.moving {
            self.pitch.clamp(0., TRAVEL_PITCH)
        } else {
            0.
        }
    }

    fn extension(self) -> f32 {
        self.pitch() / TRAVEL_PITCH
    }

    /// The cart frame and its cargo share a pivot at the measured wheel axis.
    /// Translate the whole assembly forward as the worker leans into the handle.
    pub(super) fn deck(self) -> Transform {
        let rotation = Quat::from_rotation_x(self.pitch());
        let advance = 0.11 + 0.125 * self.extension();
        Transform::from_translation(AXLE - rotation * AXLE - Vec3::Z * advance)
            .with_rotation(rotation)
    }

    /// Grounded local offset behind the tilted handcart handle bar in the cart's `-Z`-forward frame.
    pub(super) fn worker_local_offset(self) -> Vec3 {
        let grip = self.deck().transform_point(GRIP);
        Vec3::new(0., 0., grip.z + 0.34)
    }

    /// Grounded CC0 v3 posture, cart-pushing pose hint, held prop, and gait speed.
    pub(super) fn cc0_pose(self) -> (ActorPosture, Cc0PoseHint, ActorHeldProp, f32) {
        let _ = self.walk_metres;
        if self.moving {
            (
                ActorPosture::WalkNatural,
                Cc0PoseHint::PushCart,
                ActorHeldProp::None,
                1.15,
            )
        } else {
            (
                ActorPosture::WorkTending,
                Cc0PoseHint::PushCart,
                ActorHeldProp::None,
                0.0,
            )
        }
    }
}

/// Canonical CC0 v3 market porter handle attached to a market receiving handcart.
/// Zero raw `PorterParts` capsule meshes are ever spawned; the actor spawns lazily through
/// `CharacterAssetRegistry` (`LOD1` `38j`) and renders cleanly in both ISO and ArchViz.
pub(super) struct Porter {
    pub(super) appearance: u64,
    pub(super) actor: Option<Entity>,
}

impl Porter {
    pub(super) fn new(appearance: u64) -> Self {
        Self {
            appearance,
            actor: None,
        }
    }

    pub(super) fn ensure_spawned(
        &mut self,
        commands: &mut Commands,
        registry: &CharacterAssetRegistry,
        world_pos: Vec3,
        yaw_rad: f32,
        motion: PorterMotion,
        visible: bool,
    ) -> Entity {
        if let Some(ent) = self.actor {
            return ent;
        }
        let (posture, pose_hint, held_prop, move_speed) = motion.cc0_pose();
        let dna = grocery_clerk::role_dna(self.appearance, "Market Porter", InteriorUse::Service);
        let ent = grocery_clerk::spawn_transit_cc0_actor(
            commands,
            registry,
            format!("MarketPorterCC0_{}", self.appearance),
            format!("market_porter_{}", self.appearance),
            self.appearance,
            dna,
            world_pos,
            yaw_rad,
            posture,
            pose_hint,
            held_prop,
            true,
            (self.appearance & 31) as f32 * 0.11,
            move_speed,
            if visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
        );
        self.actor = Some(ent);
        ent
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_actor(
        actor: &mut SimCastActor,
        tf: &mut Transform,
        world_pos: Vec3,
        yaw_rad: f32,
        motion: PorterMotion,
        dt: f32,
        elapsed_s: f32,
    ) {
        let (posture, pose_hint, held_prop, move_speed) = motion.cc0_pose();
        grocery_clerk::update_transit_cc0_actor(
            actor, tf, world_pos, yaw_rad, posture, pose_hint, move_speed, held_prop, dt, elapsed_s,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn handcart_deck_and_canonical_porter_pose_stay_grounded_inside_reserved_lane() {
        for frame in 0..=40 {
            let portion = frame as f32 / 40.;
            let limit = 0.5 + portion.min(1. - portion) + 0.0001;
            let motion = PorterMotion {
                pitch: TRAVEL_PITCH * (portion * PI).sin(),
                walk_metres: portion,
                moving: frame > 0 && frame < 40,
            };
            // The signed cart's unloaded frame bounds enclose both crate slots.
            for x in [-0.335, 0.335] {
                for y in [0., 1.112] {
                    for z in [-0.380, 0.261] {
                        let point = motion.deck().transform_point(Vec3::new(x, y, z));
                        assert!(
                            point.x.abs() <= 0.5 && point.z.abs() <= limit,
                            "{point:?} exceeds the row at {portion:.3} (limit {limit:.3})"
                        );
                    }
                }
            }
            let offset = motion.worker_local_offset();
            assert_eq!(offset.y, 0.0, "CC0 porter stands cleanly on grade y=0");
            assert!(
                offset.z > 0.2 && offset.z < 0.7,
                "CC0 porter stands behind handle bar, got {offset:?}"
            );
            let (posture, hint, prop, speed) = motion.cc0_pose();
            assert_eq!(hint, Cc0PoseHint::PushCart);
            assert_eq!(prop, ActorHeldProp::None);
            if motion.moving {
                assert_eq!(posture, ActorPosture::WalkNatural);
                assert!(speed > 0.5);
            } else {
                assert_eq!(posture, ActorPosture::WorkTending);
                assert_eq!(speed, 0.0);
            }
        }
    }
}
