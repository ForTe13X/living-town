//! Fitted contacts use the same metre-scale limb solver as the explorer.
//! A resident's scale applies to bones, never the surveyed room or the
//! root displacement from the actor's cell.
use super::{PlayerCc0Pose, operator};
use crate::assembly_view::station_pose_for;
use bevy::prelude::*;
use sandbox_world::{Sandbox, agents::AgentId};

/// A fitted interaction owns both hands from approach through release.
/// Sample once for the explorer and pass that decision on to the skin.
/// Generic gestures (for example shopping during a food collection)
/// would otherwise take over again halfway through the return stroke.
#[derive(Clone, Copy)]
pub(super) enum Interaction {
    Bed(crate::assembly_view::BedMotion),
    Station(crate::assembly_view::StationPose),
    Seat(operator::Seating),
    Stock(super::shelf_reach::ShelfContact),
}

impl Interaction {
    pub(super) fn routine(world: &Sandbox) -> Option<Self> {
        let id = world.active_protagonist_id();
        crate::assembly_view::bed_motion(world, id)
            .map(Self::Bed)
            .or_else(|| station_pose_for(world, id).map(Self::Station))
            .or_else(|| operator::Seating::at(world, id).map(Self::Seat))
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

    pub(super) fn controls_hands(self) -> bool {
        !matches!(self, Self::Seat(seat) if seat.media)
    }

    pub(super) fn apply(self, pose: &mut PlayerCc0Pose) {
        match self {
            Self::Bed(bed) => operator::recline(pose, bed, 1.),
            Self::Station(s) => operator::operate(pose, s),
            Self::Seat(seat) => seat.apply(pose, 1.),
            Self::Stock(hand) => operator::reach_unit(pose, hand),
        }
        pose.contact_driven = self.controls_hands();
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

    let seat = operator::Seating::at(world, id)?;
    let mut pose = PlayerCc0Pose {
        root_yaw: facing,
        ..default()
    };
    seat.apply(&mut pose, height);
    Some(pose)
}
