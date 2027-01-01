//! Fitted contacts use the same metre-scale limb solver as the explorer.
//! A resident's scale applies to bones, never the surveyed room or the
//! root displacement from the actor's cell.
use super::{PlayerCc0Pose, operator, walk};
use crate::assembly_view::{body_contact_for, station_pose_for};
use bevy::prelude::*;
use sandbox_world::{Sandbox, agents::AgentId, site_cast_sim::ActorPosture};

/// A fitted interaction owns both hands from approach through release.
/// Sample once for the explorer and pass that decision on to the skin.
/// Generic gestures (for example shopping during a food collection)
/// would otherwise take over again halfway through the return stroke.
#[derive(Clone, Copy)]
pub(super) enum Interaction {
    Bed(crate::assembly_view::BedMotion),
    Station(crate::assembly_view::StationPose),
    Meal(crate::assembly_view::Eating),
    Stock(super::shelf_reach::ShelfContact),
}

impl Interaction {
    pub(super) fn routine(world: &Sandbox) -> Option<Self> {
        let id = world.active_protagonist_id();
        crate::assembly_view::bed_motion(world, id)
            .map(Self::Bed)
            .or_else(|| station_pose_for(world, id).map(Self::Station))
            .or_else(|| crate::assembly_view::eating_for(world, id).map(Self::Meal))
    }

    pub(super) fn player(expedition: &super::Expedition) -> Option<Self> {
        Self::routine(&expedition.world)
            .or_else(|| {
                crate::assembly_view::GettingUp::current(expedition)
                    .map(|exit| Self::Bed(exit.motion))
            })
            .or_else(|| {
                expedition
                    .shelf_reach
                    .as_ref()?
                    .contact(&expedition.world)
                    .map(Self::Stock)
            })
    }

    pub(super) fn station(self) -> Option<crate::assembly_view::StationPose> {
        match self {
            Self::Station(s) => Some(s),
            _ => None,
        }
    }

    pub(super) fn apply(self, pose: &mut PlayerCc0Pose) {
        match self {
            Self::Bed(bed) => operator::recline(pose, bed, 1.),
            Self::Station(s) => operator::operate(pose, s),
            Self::Meal(meal) => operator::dine(pose, meal, 1.),
            Self::Stock(hand) => operator::reach_unit(pose, hand),
        }
        pose.contact_driven = true;
    }
}

pub(crate) fn resident_pose(
    world: &Sandbox,
    id: AgentId,
    height: f32,
    facing: f32,
) -> Option<PlayerCc0Pose> {
    if let Some(job) = crate::assembly_view::bed_motion(world, id) {
        let mut pose = PlayerCc0Pose {
            root_yaw: facing,
            ..default()
        };
        operator::recline(&mut pose, job, height);
        return Some(pose);
    }
    if let Some(phase) = crate::assembly_view::sleep_phase(world, id)
        && world
            .agent_routine(id)
            .is_some_and(|s| s.claimed_affordance.is_none() && s.active_player_fixture.is_none())
    {
        let mut pose = PlayerCc0Pose {
            root_yaw: facing,
            ..default()
        };
        operator::compact(&mut pose, phase, height);
        return Some(pose);
    }
    if let Some(station) = station_pose_for(world, id) {
        let mut pose = PlayerCc0Pose {
            root_yaw: facing,
            ..default()
        };
        operator::operate_scaled(&mut pose, station, height);
        return Some(pose);
    }

    let seat = body_contact_for(world, id)?;
    if seat.sleep {
        return None;
    }
    let hips = seat.hips_y() / height;
    let (hip, knee, ankle) = crate::unified_motion::solve_seated_floor_contact_leg_ik(
        hips,
        0.,
        walk::CC0_ANKLE_Y,
        walk::CC0_THIGH_LEN,
        walk::CC0_SHIN_LEN,
        0.33,
    );
    let (head_yaw, head_pitch) = seat.watching().unwrap_or((0., 0.12));
    let mut pose = PlayerCc0Pose {
        root_offset: seat.horizontal(),
        root_yaw: seat.yaw,
        hips_delta_pos: Vec3::Y * (hips - walk::CC0_HIPS_REST_Y),
        torso_pitch: 0.065,
        legs: [[hip, knee, 0., 0., 0.08]; 2],
        world_ankle_dorsi: [ankle; 2],
        upper_arm_dir: [
            Vec3::new(0.11, -0.98, 0.15).normalize(),
            Vec3::new(-0.11, -0.98, 0.15).normalize(),
        ],
        forearm_dir: [
            Vec3::new(-0.33, -0.23, 0.92).normalize(),
            Vec3::new(0.33, -0.23, 0.92).normalize(),
        ],
        head_yaw,
        head_pitch,
        is_seated: true,
        sim_posture: if world
            .agent_fixture_use(id)
            .is_some_and(|s| s.service == sandbox_world::ai::affordances::AffordanceKind::Toilet)
        {
            ActorPosture::UseToilet
        } else {
            ActorPosture::SitTable
        },
        ..default()
    };
    if let Some(meal) = crate::assembly_view::eating_for(world, id) {
        operator::dine(&mut pose, meal, height);
    }
    Some(pose)
}
