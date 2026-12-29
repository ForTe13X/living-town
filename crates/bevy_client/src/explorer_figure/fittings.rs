//! Fitted contacts use the same metre-scale limb solver as the explorer.
//! A resident's scale applies to bones, never the surveyed room or the
//! root displacement from the actor's cell.
use super::{PlayerCc0Pose, operator, walk};
use crate::assembly_view::{body_contact_for, station_pose_for};
use bevy::prelude::*;
use sandbox_world::{Sandbox, agents::AgentId, site_cast_sim::ActorPosture};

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
