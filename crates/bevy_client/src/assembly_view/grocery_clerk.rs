//! Canonical CC0 v3 transit/clerk/porter helpers and produce-crate handling kinematics.
use crate::character_cast::{
    Cc0ActorSpawnSpec, Cc0BodyLod, Cc0PoseHint, CharacterAssetRegistry, SimCastActor,
    spawn_canonical_cc0_actor, update_canonical_cc0_actor,
};
use bevy::prelude::{Commands, Component, Entity, Quat, Transform, Vec3, Visibility};
use sandbox_world::{
    inhabitants::Temperament,
    resident_dna::ResidentDNA,
    site_cast_sim::{ActorHeldProp, ActorPosture},
};
use std::f32::consts::{FRAC_PI_2, TAU};
use worldgen::furnishing::InteriorUse;

const CYCLE_METRES: f32 = 0.60;

/// Default body LOD (`38`-joint `LOD1`) for transit cabin occupants, drivers, clerks, and porters
/// so cabin & worker casts stay well within the `<= 12` `LOD0` hero budget.
pub(in crate::assembly_view) const DEFAULT_TRANSIT_CC0_LOD: Cc0BodyLod = Cc0BodyLod::Lod1;

/// Canonical CC0 v3 forward yaw (`(sin(yaw), cos(yaw))` matches local `+Z` forward in
/// `character_cast.rs` and `crowd.rs`), mapping a world XZ forward direction `[fx, fz]`
/// cleanly to `fx.atan2(fz)`.
#[inline]
pub(in crate::assembly_view) fn forward_yaw_rad(forward: [f32; 2]) -> f32 {
    let [fx, fz] = forward;
    if fx * fx + fz * fz > 1e-8 {
        fx.atan2(fz)
    } else {
        0.0
    }
}

/// Canonical CC0 v3 forward yaw for a world-space `Vec3` forward direction.
#[inline]
pub(in crate::assembly_view) fn forward_vec_yaw_rad(forward: Vec3) -> f32 {
    forward_yaw_rad([forward.x, forward.z])
}

/// Canonical CC0 v3 forward yaw from a `-Z`-forward vehicle or cart transform
/// (ferry, railcar, bus, shuttle, coach, RV, aircraft, or handcart whose nose points along `-Z`).
#[inline]
pub(in crate::assembly_view) fn neg_z_vehicle_forward_yaw_rad(vehicle_pose: Transform) -> f32 {
    forward_vec_yaw_rad(vehicle_pose.rotation * Vec3::NEG_Z)
}

/// Canonical CC0 v3 forward yaw from a grid cardinal facing (`0 = -Z, 1 = +X, 2 = +Z, 3 = -X`),
/// matching `Quat::from_rotation_y(-FRAC_PI_2 * facing) * Vec3::NEG_Z` and `crowd.rs`.
#[inline]
pub(in crate::assembly_view) fn cardinal_facing_yaw_rad(facing: u8) -> f32 {
    let fwd = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing)) * Vec3::NEG_Z;
    forward_vec_yaw_rad(fwd)
}

/// Deterministic role-tagged `ResidentDNA` for transit crew, clerks, delivery workers, and porters.
pub(in crate::assembly_view) fn role_dna(
    actor_id: u64,
    occupation: &str,
    interior_use: InteriorUse,
) -> ResidentDNA {
    let birth_year = 1998_u16.saturating_sub((actor_id % 36) as u16);
    let culture = (actor_id % 12) as u8;
    ResidentDNA::from_resident(
        actor_id,
        birth_year,
        culture,
        occupation,
        interior_use,
        Temperament::Steady,
        actor_id,
    )
}

/// Spawn a canonical CC0 v3 actor through `CharacterAssetRegistry` using `DEFAULT_TRANSIT_CC0_LOD`.
#[allow(clippy::too_many_arguments)]
pub(in crate::assembly_view) fn spawn_transit_cc0_actor(
    commands: &mut Commands,
    registry: &CharacterAssetRegistry,
    name: impl Into<String>,
    actor_key: impl Into<String>,
    actor_id: u64,
    dna: ResidentDNA,
    world_pos: Vec3,
    yaw_rad: f32,
    posture: ActorPosture,
    pose_hint: Cc0PoseHint,
    held_prop: ActorHeldProp,
    working: bool,
    phase_offset_s: f32,
    move_speed_mps: f32,
    visibility: Visibility,
) -> Entity {
    let spec = Cc0ActorSpawnSpec::new(actor_key, dna, DEFAULT_TRANSIT_CC0_LOD, world_pos, yaw_rad)
        .with_name(name)
        .with_pickable_id(actor_id)
        .with_posture(posture)
        .with_pose_hint(pose_hint)
        .with_held_prop(held_prop)
        .with_working(working)
        .with_phase_offset_s(phase_offset_s)
        .with_move_speed_mps(move_speed_mps)
        .with_visibility(visibility);
    spawn_canonical_cc0_actor(commands, registry, spec)
}

/// Update an existing canonical CC0 v3 transit/clerk/porter actor with live `dt`, `elapsed_s`,
/// grounded `posture`, `pose_hint`, and `held_prop`.
#[allow(clippy::too_many_arguments)]
pub(in crate::assembly_view) fn update_transit_cc0_actor(
    actor: &mut SimCastActor,
    tf: &mut Transform,
    world_pos: Vec3,
    yaw_rad: f32,
    posture: ActorPosture,
    pose_hint: Cc0PoseHint,
    move_speed_mps: f32,
    held_prop: ActorHeldProp,
    dt: f32,
    elapsed_s: f32,
) {
    actor.pose_hint = pose_hint;
    update_canonical_cc0_actor(
        actor,
        tf,
        world_pos,
        yaw_rad,
        posture,
        move_speed_mps,
        held_prop,
        dt,
        elapsed_s,
    );
}

#[derive(Clone, Copy)]
pub(in crate::assembly_view) enum ClerkLoad {
    Empty,
    Carry,
    Pickup { deck: f32, reach: f32, portion: f32 },
    Handoff { deck: f32, reach: f32, portion: f32 },
}

#[derive(Clone, Copy)]
pub(in crate::assembly_view) struct ClerkMotion {
    pub(in crate::assembly_view) walk_metres: f32,
    pub(in crate::assembly_view) stride: f32,
    pub(in crate::assembly_view) load: ClerkLoad,
}

#[derive(Clone, Copy)]
struct Pose {
    lug: Option<Transform>,
}

impl ClerkMotion {
    pub(in crate::assembly_view) fn crate_pose(self) -> Option<Transform> {
        self.sample().lug
    }

    /// Resolve grounded canonical CC0 v3 `(posture, held_prop, move_speed_mps)` for a clerk or
    /// delivery worker. When `delivery_tote_when_empty` is true, empty-handed delivery walks carry
    /// a `WovenMarketTote` in `CarryBag`; physical crate transfers use `CarryBag` / `WorkTending`
    /// with `ActorHeldProp::None` so the prop does not clip the carried produce lug or carton.
    pub(in crate::assembly_view) fn cc0_pose(
        self,
        moving: bool,
        delivery_tote_when_empty: bool,
    ) -> (ActorPosture, ActorHeldProp, f32) {
        let speed = if moving { 1.12 } else { 0.0 };
        match self.load {
            ClerkLoad::Carry => (ActorPosture::CarryBag, ActorHeldProp::None, speed),
            ClerkLoad::Pickup { .. } | ClerkLoad::Handoff { .. } => {
                (ActorPosture::WorkTending, ActorHeldProp::None, 0.0)
            }
            ClerkLoad::Empty => {
                if moving {
                    if delivery_tote_when_empty {
                        (
                            ActorPosture::CarryBag,
                            ActorHeldProp::WovenMarketTote,
                            speed,
                        )
                    } else {
                        (ActorPosture::WalkNatural, ActorHeldProp::None, speed)
                    }
                } else {
                    (ActorPosture::WorkTending, ActorHeldProp::None, 0.0)
                }
            }
        }
    }

    fn sample(self) -> Pose {
        let glide = (TAU * self.walk_metres / CYCLE_METRES).sin().abs();
        let bob = 0.007 * glide * self.stride.clamp(0., 1.);
        let carry = Vec3::new(0., 0.819 + bob, -0.277);
        match self.load {
            ClerkLoad::Empty => Pose { lug: None },
            ClerkLoad::Carry => Pose {
                lug: Some(Transform::from_translation(carry)),
            },
            ClerkLoad::Pickup {
                deck,
                reach,
                portion,
            } => contact(carry, deck, reach, portion),
            ClerkLoad::Handoff {
                deck,
                reach,
                portion,
            } => contact(carry, deck, reach, 1. - portion),
        }
    }
}

fn eased(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn contact(carry: Vec3, deck: f32, reach: f32, portion: f32) -> Pose {
    // Leave the box on the support while the clerk gets a grip. Where the
    // crate crosses the front of the shelf, lift before withdrawing it.
    const GRASP: f32 = 0.30;
    const LIFT_POINT: f32 = 0.76;
    const RIM_CLEARANCE: f32 = 0.079;
    let slide = 1. - eased((portion - GRASP) / (1. - GRASP));
    let travel = eased(slide / LIFT_POINT);
    let settle = eased((slide - LIFT_POINT) / (1. - LIFT_POINT));
    let lift = eased(travel / 0.52);
    let lug = Vec3::new(
        0.,
        carry.y + (deck + RIM_CLEARANCE - carry.y) * lift - RIM_CLEARANCE * settle,
        carry.z + (-reach - carry.z) * travel,
    );
    Pose {
        lug: Some(Transform::from_translation(lug)),
    }
}

/// Retired legacy clerk marker retained solely for crate-level API compatibility
/// (`assembly_view::LegacyClerkBody`). Zero active code paths spawn `LegacyClerkBody`;
/// all transit riders, clerks, delivery workers, and porters spawn directly via
/// `CharacterAssetRegistry` + `spawn_canonical_cc0_actor`.
#[derive(Component, Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct LegacyClerkBody {
    pub appearance: u64,
    pub interior_use: InteriorUse,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_forward_yaw_matches_cc0_sin_cos_convention() {
        let cases: [([f32; 2], f32, f32); 5] = [
            ([0.0, 1.0], 0.0, 1.0),
            ([1.0, 0.0], 1.0, 0.0),
            ([0.0, -1.0], 0.0, -1.0),
            ([-1.0, 0.0], -1.0, 0.0),
            ([0.6, 0.8], 0.6, 0.8),
        ];
        for (fwd, ex, ez) in cases {
            let yaw = forward_yaw_rad(fwd);
            let rotated = Quat::from_rotation_y(yaw) * Vec3::Z;
            assert!(
                (rotated.x - ex).abs() < 1e-5 && (rotated.z - ez).abs() < 1e-5,
                "forward {fwd:?} -> yaw {yaw} rotated +Z to {rotated:?}, expected ({ex}, 0, {ez})"
            );
            assert!((yaw.sin() - ex).abs() < 1e-5);
            assert!((yaw.cos() - ez).abs() < 1e-5);
        }

        // Cardinal facings 0..=3 match `Quat::from_rotation_y(-FRAC_PI_2 * side) * Vec3::NEG_Z`.
        for side in 0..4_u8 {
            let yaw = cardinal_facing_yaw_rad(side);
            let expected = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(side)) * Vec3::NEG_Z;
            let got = Quat::from_rotation_y(yaw) * Vec3::Z;
            assert!(
                (got.x - expected.x).abs() < 1e-5 && (got.z - expected.z).abs() < 1e-5,
                "cardinal {side}: expected {expected:?}, got {got:?}"
            );
        }

        // `-Z`-forward vehicle transforms agree with `forward_yaw_rad`.
        for fwd in [
            [0.0_f32, -1.0],
            [1.0, 0.0],
            [0.0, 1.0],
            [-1.0, 0.0],
            [0.6, -0.8],
        ] {
            let vehicle_tf =
                Transform::from_rotation(Quat::from_rotation_y((-fwd[0]).atan2(-fwd[1])));
            let yaw_from_tf = neg_z_vehicle_forward_yaw_rad(vehicle_tf);
            let yaw_from_fwd = forward_yaw_rad(fwd);
            let a = Quat::from_rotation_y(yaw_from_tf) * Vec3::Z;
            let b = Quat::from_rotation_y(yaw_from_fwd) * Vec3::Z;
            assert!(a.distance(b) < 1e-5, "{a:?} vs {b:?} for {fwd:?}");
        }
    }

    #[test]
    fn default_transit_lod_protects_lod0_budget_and_maps_clerk_poses() {
        assert_eq!(DEFAULT_TRANSIT_CC0_LOD, Cc0BodyLod::Lod1);

        let carrying = ClerkMotion {
            walk_metres: 1.0,
            stride: 0.8,
            load: ClerkLoad::Carry,
        };
        assert_eq!(
            carrying.cc0_pose(true, true),
            (ActorPosture::CarryBag, ActorHeldProp::None, 1.12)
        );

        let empty_delivery_walk = ClerkMotion {
            walk_metres: 2.0,
            stride: 0.7,
            load: ClerkLoad::Empty,
        };
        assert_eq!(
            empty_delivery_walk.cc0_pose(true, true),
            (ActorPosture::CarryBag, ActorHeldProp::WovenMarketTote, 1.12)
        );
        assert_eq!(
            empty_delivery_walk.cc0_pose(false, true),
            (ActorPosture::WorkTending, ActorHeldProp::None, 0.0)
        );

        let pickup = ClerkMotion {
            walk_metres: 0.0,
            stride: 0.0,
            load: ClerkLoad::Pickup {
                deck: 0.85,
                reach: 0.86,
                portion: 0.5,
            },
        };
        assert_eq!(
            pickup.cc0_pose(false, false),
            (ActorPosture::WorkTending, ActorHeldProp::None, 0.0)
        );
    }

    #[test]
    fn crate_lug_clears_fixture_decks_and_van_sill() {
        let carry = ClerkMotion {
            walk_metres: 0.,
            stride: 0.,
            load: ClerkLoad::Carry,
        };
        for (deck, reach, lip) in [
            (0.525, 0.910, None),
            (0.850, 0.860, None),
            (0.794, 0.920, Some((-0.762, -0.728, 0.043))),
            (0.960, 0.945, Some((-0.810, -0.786, 0.0195))),
        ] {
            let mut cleared_rim = false;
            for sample in 0..=100 {
                let portion = sample as f32 / 100.;
                let pickup = ClerkMotion {
                    load: ClerkLoad::Pickup {
                        deck,
                        reach,
                        portion,
                    },
                    ..carry
                };
                let reverse = ClerkMotion {
                    load: ClerkLoad::Handoff {
                        deck,
                        reach,
                        portion: 1. - portion,
                    },
                    ..carry
                };
                let lug = pickup.crate_pose().unwrap().translation;
                assert!(lug.distance(reverse.crate_pose().unwrap().translation) < 0.0001);
                if sample == 0 {
                    assert!(lug.distance(Vec3::new(0., deck, -reach)) < 0.0001);
                }
                if sample == 100 {
                    assert_eq!(lug, carry.crate_pose().unwrap().translation);
                }
                if (lug.z + reach).abs() < 0.0001 && lug.y >= deck + 0.055 {
                    cleared_rim = true;
                }
                if let Some((inside, outside, height)) = lip
                    && lug.z + 0.134 > inside
                    && lug.z - 0.134 < outside
                {
                    assert!(lug.y >= deck + height, "lug clips shelf lip at {lug:?}");
                }
            }
            assert!(
                cleared_rim,
                "lug leaves before lifting clear of deck {deck}"
            );
        }
    }

    #[test]
    fn zero_legacy_clerk_body_or_porter_parts_spawns_in_active_transit_modules() {
        let active_sources: [(&str, &str); 14] = [
            ("ferry.rs", include_str!("ferry.rs")),
            ("airport.rs", include_str!("airport.rs")),
            ("airport_traveler.rs", include_str!("airport_traveler.rs")),
            ("parking.rs", include_str!("parking.rs")),
            ("transit.rs", include_str!("transit.rs")),
            ("surface_rail.rs", include_str!("surface_rail.rs")),
            ("airport_link.rs", include_str!("airport_link.rs")),
            ("compound_grocery.rs", include_str!("compound_grocery.rs")),
            ("grocery_delivery.rs", include_str!("grocery_delivery.rs")),
            ("grocery_clerk.rs", include_str!("grocery_clerk.rs")),
            ("preserves_market.rs", include_str!("preserves_market.rs")),
            ("market_receiving.rs", include_str!("market_receiving.rs")),
            ("market_porter.rs", include_str!("market_porter.rs")),
            ("work_block/cart.rs", include_str!("work_block/cart.rs")),
        ];
        for (name, src) in active_sources {
            let prod = src.split("#[cfg(test)]").next().unwrap_or(src);
            assert!(
                !prod.contains("Clerk::attach"),
                "{name} still calls Clerk::attach* in production code"
            );
            assert_eq!(
                prod.matches("LegacyClerkBody {").count(),
                prod.matches("pub struct LegacyClerkBody {").count(),
                "{name} still constructs/spawns LegacyClerkBody in production code"
            );
            assert!(
                !prod.contains("PorterParts::fitted"),
                "{name} still constructs raw PorterParts in production code"
            );
            assert!(
                !prod.contains("get_or_build_porter_parts"),
                "{name} still uses raw get_or_build_porter_parts in production code"
            );
            assert!(
                !prod.contains("spawn_crowd_cc0_actor"),
                "{name} still calls deprecated spawn_crowd_cc0_actor instead of spawn_canonical_cc0_actor"
            );
            assert!(
                !prod.contains("update_crowd_cc0_actor"),
                "{name} still calls deprecated update_crowd_cc0_actor (hardcoded 1/60 dt)"
            );
        }
    }
}
