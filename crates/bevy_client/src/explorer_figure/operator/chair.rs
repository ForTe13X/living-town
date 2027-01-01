//! Work from the installed cushion and the two shoes on the floor.
//! The fixture clock runs the same path backwards on release. Neither
//! a delayed frame nor a resumed lease needs an extra stand-up blend.
use super::*;
use crate::assembly_view::{BodyContact, Eating, SeatTransfer, body_contact_for};
use sandbox_world::{
    Sandbox, agents::AgentId, ai::affordances::AffordanceKind, routines::atomic::MediaChannel,
};

#[derive(Clone, Copy)]
pub(in crate::explorer_figure) struct Seating {
    pub contact: BodyContact,
    pub phase: f32,
    pub(super) side: f32,
    pub(super) posture: ActorPosture,
    pub(super) meal: Option<Eating>,
    pub media: bool,
}

impl Seating {
    pub fn at(world: &Sandbox, actor: AgentId) -> Option<Self> {
        let user = world.agent_fixture_use(actor)?;
        let contact = body_contact_for(world, actor).filter(|p| !p.sleep)?;
        let meal = crate::assembly_view::eating_for(world, actor);
        let phase = SeatTransfer::phase(user);
        let side = if contact.backrest.is_some() {
            let from = world.agent_position(actor).point;
            let across = Quat::from_rotation_y(contact.yaw) * Vec3::X;
            let offset = -contact.horizontal().dot(across);
            // Use the side already in the aisle. From directly behind,
            // choose the side with more passage along the installed seat.
            if offset.abs() > 0.18 {
                offset.signum()
            } else {
                let clearance = |sign: f32| {
                    let delta = across * sign;
                    let dx = delta.x.round() as i32;
                    let dy = delta.z.round() as i32;
                    [from, user.at.point]
                        .into_iter()
                        .filter(|&p| {
                            let next = worldgen::Point::new(p.x + dx, p.y + dy);
                            match world.active_non_grid_fixtures() {
                                Some(floor) => floor.allows_step(user.at.level, p, next),
                                None => world.actor_step_cost(actor, p, next, next).is_some(),
                            }
                        })
                        .count()
                };
                if clearance(-1.) > clearance(1.) {
                    -1.
                } else {
                    1.
                }
            }
        } else {
            1.
        };
        let channel = world.agent_routine(actor)?.media.channel;
        let toilet = user.service == AffordanceKind::Toilet;
        let media = meal.is_none()
            && !toilet
            && matches!(
                channel,
                MediaChannel::Reading(_)
                    | MediaChannel::HandheldGame(_)
                    | MediaChannel::Headphones(_)
            );
        let posture = if toilet {
            ActorPosture::UseToilet
        } else if media && matches!(channel, MediaChannel::Reading(_)) {
            ActorPosture::SitReading
        } else {
            ActorPosture::SitTable
        };
        Some(Self {
            contact,
            phase,
            side,
            posture,
            meal,
            media,
        })
    }

    pub fn apply(self, pose: &mut PlayerCc0Pose, height: f32) {
        let seat = self.contact;
        let forward = Quat::from_rotation_y(seat.yaw) * Vec3::Z;
        // Walk up to the place where the heels will stay. Only then
        // send the pelvis back, with a forward counterlean at seat-off.
        let back = 0.34;
        let landing = BodyContact::SEAT_LANDING;
        let stop = if seat.backrest.is_some() {
            SeatTransfer::SLIDE
        } else {
            1.
        };
        let sit = ease((self.phase - landing) / (stop - landing));
        let lean = 4. * sit * (1. - sit);
        pose.hips_delta_rot = Quat::IDENTITY;
        pose.hips_delta_pos = Vec3::Y * (seat.hips_y() / height - SPINE[0].y) * sit;
        let mut stand = seat.horizontal() / height + forward * back;
        let mut grasp = 0.;
        let mut grip_in_stance = Vec3::ZERO;
        let mut home = 0.;
        let mut slide = 0.;
        let mut boots = if let Some(rail) = seat.backrest {
            let pull = rail.pull / height;
            let side = Quat::from_rotation_y(seat.yaw) * Vec3::X * self.side;
            // Stand beside the accessible grip, with the pull running
            // across the operator's reach. A shallow seat moves this
            // stance along with its actual backrest.
            let grip = rail.grips[usize::from(self.side < 0.)];
            let via = (grip.with_y(0.) + side * 0.35 - forward * (rail.pull * 0.25)) / height;
            let face = seat.yaw - self.side * std::f32::consts::FRAC_PI_2;
            let grip_shift = rail.pull * SeatTransfer::extension(self.phase);
            // Approach and release use the same arm pose as the ends
            // of the pull. The wrist follows the turning body once the
            // hand has released its contact with the backrest.
            grip_in_stance =
                Quat::from_rotation_y(-face) * ((grip - forward * grip_shift) / height - via);
            stand -= forward * pull;
            grasp = ease((self.phase - 0.10) / (SeatTransfer::GRASP - 0.10))
                * ease((0.55 - self.phase) / (0.55 - SeatTransfer::RELEASE));
            // Bend enough to reach even for a tall operator, then free
            // the backrest before turning into the opening.
            pose.hips_delta_pos.y -= grasp * (1.37 - rail.grips[0].y / height - 0.43).max(0.);
            if self.phase < SeatTransfer::RELEASE {
                entry::approach_seat(pose, face, via, (self.phase / SeatTransfer::GRASP).min(1.))
            } else {
                pose.root_yaw = face;
                let step = ((self.phase - SeatTransfer::RELEASE)
                    / (landing - SeatTransfer::RELEASE))
                    .min(1.);
                let boots = entry::step_from(pose, seat.yaw, stand - via, step);
                pose.root_offset += via;
                slide = ((self.phase - stop) / (1. - stop)).max(0.);
                home = pull - grip_shift / height;
                boots
            }
        } else {
            entry::approach_seat(pose, seat.yaw, stand, (self.phase / landing).min(1.))
        };
        pose.root_offset = (pose.root_offset + forward * (home - back * sit)) * height;
        for (i, boot) in boots.iter_mut().enumerate() {
            boot.z += back * sit;
            if let Some(rail) = seat.backrest
                && slide > 0.
            {
                // Take two short steps under the table while sliding in.
                // The planted shoe remains fixed relative to the floor.
                let lead = (i == 0) == (self.side > 0.);
                let t = ease(2. * slide - if lead { 0. } else { 1. });
                // Stagger the final footprints so the leading leg can
                // reach its landing without pulling the hips off the seat.
                let advance = rail.pull / height - if lead { 0.036 } else { 0. };
                boot.z += advance * t - home;
                boot.y += 0.022 * 4. * t * (1. - t);
            }
        }
        support(pose, boots);
        pose.torso_pitch = 0.078 * sit + 0.37 * lean + 0.36 * grasp;
        pose.torso_yaw = 0.;
        pose.torso_roll = 0.;
        pose.chest_breath *= 1. - 0.70 * sit;
        pose.is_seated = sit > 0.65;
        pose.sim_posture = if pose.is_seated {
            self.posture
        } else {
            ActorPosture::IdleRelaxed
        };

        // Leave a held book or console with the media animation.
        if !self.media {
            let (yaw, pitch) = seat.watching().unwrap_or((0., 0.13));
            pose.head_yaw = yaw * sit;
            pose.head_pitch = pitch * sit - 0.12 * lean;
            pose.head_roll = 0.;
            lap(pose, sit, lean);
        }
        if grasp > 0. {
            let hand = usize::from(self.side > 0.);
            let local = grip_in_stance;
            let (base, axes) = chest(pose);
            let span = axes.inverse() * (local - base) - shoulder(-self.side);
            pose.head_pitch += 0.35 * grasp;
            pose.head_yaw += local.x.atan2(local.z) * 0.52 * grasp;
            pose.wrist_roll[hand] -= self.side * 0.9 * grasp;
            pose.wrist_flex[hand] -= 0.25 * grasp;
            pose.finger_curl[hand] += 0.39 * grasp;
            pose.thumb_grip[hand] += 0.44 * grasp;
            aim_pad(pose, hand, span, grasp);
        }
        if let Some(meal) = self.meal {
            dine(pose, meal, height);
        }
    }
}

/// Follow the rising knees with relaxed fingers. Measure both legs
/// after solving the stance, including the hip socket and shoe plane.
fn lap(pose: &mut PlayerCc0Pose, sit: f32, lean: f32) {
    let (base, axes) = chest(pose);
    for (i, sign) in [1., -1.].into_iter().enumerate() {
        pose.upper_arm_dir[i] = Vec3::new(sign * 0.14, -0.98, -0.08).normalize();
        pose.forearm_dir[i] = Vec3::new(-sign * 0.04, -0.94, 0.31).normalize();
        pose.clavicle_lift[i] = 0.;
        pose.wrist_flex[i] = -0.08 * sit;
        pose.wrist_roll[i] = sign * (0.16 + 0.62 * sit);
        pose.wrist_deviation[i] = 0.04;
        pose.finger_curl[i] = 0.28 - 0.08 * sit;
        pose.thumb_grip[i] = 0.20;
        if sit > 0. {
            let [pitch, _, _, _, splay] = pose.legs[i];
            let knee = super::super::footing::knee(
                pose.hips_delta_pos,
                pose.hips_delta_rot,
                pitch,
                splay,
                sign,
            );
            let pad = knee + Vec3::new(-sign * 0.025, 0.077 + 0.11 * lean, -0.030);
            let span = axes.inverse() * (pad - base) - shoulder(sign);
            aim_pad(pose, i, span, ease(sit / 0.85));
        }
    }
}
