use super::{Joint, Quat, Transform, Vec3};
use sandbox_world::{Sandbox, agents::AgentId, stock::StockContainer};
use worldgen::storeys::StoreyPosition;

/// A hand goal on an ordinary display, in metres relative to the actor's
/// standing cell. The dominant side follows the item across the shelf.
#[derive(Clone, Copy)]
pub(crate) struct ShelfContact {
    pub grip: Vec3,
    pub arm: usize,
    pub phase: f32,
}

impl ShelfContact {
    pub const HOLD: std::ops::RangeInclusive<f32> = 0.38..=0.55;

    pub(crate) fn engagement(self) -> f32 {
        (self.phase / *Self::HOLD.start())
            .min((1. - self.phase) / (1. - *Self::HOLD.end()))
            .clamp(0., 1.)
    }

    pub(crate) fn pressing(self) -> bool {
        Self::HOLD.contains(&self.phase)
    }

    pub(super) fn at(grip: Vec3, toward: Vec3, phase: f32) -> Self {
        let across = grip.x * toward.z - grip.z * toward.x;
        Self {
            grip,
            arm: usize::from(across <= 0.),
            phase,
        }
    }
}

/// A transient reach toward the specific unit that changed custody.
pub(crate) struct ShelfReach {
    actor: AgentId,
    stand: StoreyPosition,
    tick: u64,
    phase: f32,
    grip: Vec3,
    roll: Option<Transform>,
    before: StockContainer,
    revision: u64,
    contact_ticks: Option<f32>,
    // Paid, close-view pickup runs in real play time even at 4x / 16x.
    // The stock and payment have already committed in the simulation.
    pickup_seconds: Option<f32>,
}

impl ShelfReach {
    const DISPLAY_TICKS: f32 = 0.87;
    pub(crate) const DURATION: f32 = sandbox_world::WORLD_TICK.as_secs_f32() * Self::DISPLAY_TICKS;

    pub(crate) fn new(world: &Sandbox, grip: Vec3, before: &StockContainer) -> Self {
        Self {
            actor: world.active_protagonist_id(),
            stand: StoreyPosition {
                point: world.player(),
                level: world.player_level(),
            },
            tick: world.inhabitant_tick(),
            phase: world.tick_fraction(),
            grip,
            roll: None,
            before: before.clone(),
            revision: world.stock_revision(),
            contact_ticks: None,
            pickup_seconds: None,
        }
    }

    pub(crate) fn purchase(
        world: &Sandbox,
        placement: Transform,
        before: &StockContainer,
        perspective: bool,
    ) -> Self {
        Self {
            pickup_seconds: perspective.then_some(0.),
            roll: perspective.then_some(placement),
            ..Self::new(world, placement.translation, before)
        }
    }

    pub(crate) fn finish_pickup(&mut self, world: &Sandbox, dt: f32) -> bool {
        let Some(t) = &mut self.pickup_seconds else {
            return false;
        };
        *t += dt.clamp(0., 0.25);
        self.presentation(world).is_none()
    }

    pub(crate) const PICKUP_DURATION: f32 = 1.20;
    pub(crate) const CONTACT: f32 = 0.44;
    /// Fraction of the reach at which the wrist releases the loaf.
    pub(crate) const RELEASE: f32 = 0.948;
    /// From just inside the lip to the bottom of the paper bag, in metres.
    pub(crate) const DROP: f32 = 0.193;

    pub(crate) fn pickup(&self, world: &Sandbox) -> Option<(Transform, f32)> {
        self.presentation(world).filter(|(_, t)| *t < 1.)
    }

    /// Keep the last settling motion interruptible. The player can take
    /// another action at the original deadline. Moving or changing level
    /// releases both hands immediately, including during that last motion.
    pub(crate) fn presentation(&self, world: &Sandbox) -> Option<(Transform, f32)> {
        let roll = self.roll?;
        let t = self.pickup_seconds? / Self::PICKUP_DURATION;
        if t >= 1.38
            || self.actor != world.active_protagonist_id()
            || self.stand.point != world.player()
            || self.stand.level != world.player_level()
        {
            return None;
        }
        // A change of display can invalidate a pending reach. Once lifted,
        // the paid unit belongs to the player, independently of the shelf.
        (t >= Self::CONTACT || self.revision == world.stock_revision()).then_some((roll, t))
    }

    pub(crate) fn mounted(
        world: &Sandbox,
        grip: Vec3,
        before: &StockContainer,
        contact_ticks: f32,
    ) -> Self {
        Self {
            contact_ticks: Some(contact_ticks),
            ..Self::new(world, grip, before)
        }
    }

    fn fraction(&self, world: &Sandbox) -> Option<f32> {
        if self.actor != world.active_protagonist_id()
            || self.stand.point != world.player()
            || self.stand.level != world.player_level()
        {
            return None;
        }
        if let Some(age) = self.pickup_seconds {
            return (age < Self::PICKUP_DURATION).then_some(age / Self::PICKUP_DURATION);
        }
        let ticks = world.inhabitant_tick().checked_sub(self.tick)?;
        let duration = self
            .contact_ticks
            .map_or(Self::DISPLAY_TICKS, |until| until + 0.36);
        if ticks > duration.ceil() as u64 {
            return None;
        }
        let t = (ticks as f32 + world.tick_fraction() - self.phase) / duration;
        (0.0..1.0).contains(&t).then_some(t)
    }

    /// Show the previous display until the hand reaches its grip. A second
    /// stock mutation or movement immediately releases the short presentation hold.
    pub(crate) fn before_contact(&self, world: &Sandbox) -> Option<&StockContainer> {
        (self.contact_ticks.is_none()
            && self.revision == world.stock_revision()
            && self.fraction(world)? < Self::CONTACT)
            .then_some(&self.before)
    }

    pub(crate) fn fixture(&self) -> StoreyPosition {
        self.before.at
    }

    pub(crate) fn contact(&self, world: &Sandbox) -> Option<ShelfContact> {
        // Wall work and close-view purchases have their own timings and grips.
        if self.contact_ticks.is_some()
            || self.pickup_seconds.is_some()
            || self.revision != world.stock_revision()
        {
            return None;
        }
        let q = self.before.at.point;
        let p = self.stand.point;
        Some(ShelfContact::at(
            self.grip,
            Vec3::new((q.x - p.x) as f32, 0., (q.y - p.y) as f32),
            self.fraction(world)?,
        ))
    }

    pub(super) fn pose(&self, world: &Sandbox) -> Option<Pose> {
        let t = self.fraction(world)?;
        if let Some(until) = self.contact_ticks {
            let contact = until / (until + 0.36);
            let amount = if t < contact {
                t / contact
            } else {
                (1. - t) / (1. - contact)
            };
            let blend = amount * amount * (3. - 2. * amount);
            return Some(Pose::mounted(self.grip, blend));
        }
        let blend = (t * std::f32::consts::PI).sin().powi(2);
        Some(Pose::at(self.grip, blend))
    }
}

pub(super) struct Pose {
    blend: f32,
    body: Quat,
    offset: Vec3,
    shoulder: Quat,
    elbow: Quat,
    lean: f32,
    crouch: f32,
    shrug: f32,
    heel: f32,
}

impl Pose {
    fn at(grip: Vec3, blend: f32) -> Self {
        let heading = Quat::from_rotation_y(grip.x.atan2(grip.z));
        let crouch = ((1.06 - grip.y) / 0.9).clamp(0., 1.);
        let lean = 0.23 + 0.45 * crouch;
        let body = heading * Quat::from_rotation_x(lean);
        let forward = (grip.x.hypot(grip.z) - 1.201 * lean.sin() - 0.34).clamp(0., 0.46);
        let offset = heading * Vec3::new(0., -0.46 * crouch, forward);
        let goal = body.inverse() * (grip - offset) - Vec3::new(0.204, 1.201, 0.);
        let (shoulder, elbow) = arm(goal);
        Self {
            blend,
            body,
            offset,
            shoulder,
            elbow,
            lean,
            crouch,
            shrug: 0.,
            heel: 0.,
        }
    }

    fn mounted(grip: Vec3, blend: f32) -> Self {
        let heading = Quat::from_rotation_y(grip.x.atan2(grip.z));
        let extension = ((grip.y - 1.48) / 0.28).clamp(0., 1.);
        let heel = extension * 0.35;
        let lift = 0.16 * heel.sin();
        let shrug = extension * 0.102;
        // Step beneath the projecting shelf, raising the right shoulder to the upper tier.
        let distance = grip.x.hypot(grip.z);
        let offset = heading * Vec3::new(-0.15, lift, (distance - 0.19).max(0.));
        let goal = heading.inverse() * (grip - offset) - Vec3::new(0.204, 1.201 + shrug, 0.);
        let (shoulder, elbow) = arm(goal);
        Self {
            blend,
            body: heading,
            offset,
            shoulder,
            elbow,
            lean: 0.,
            crouch: 0.,
            shrug,
            heel,
        }
    }

    pub(super) fn apply(&self, joint: &Joint, t: &mut Transform) {
        let rotation = match *joint {
            Joint::Body => {
                t.translation = t.translation.lerp(self.offset, self.blend);
                self.body
            }
            Joint::Shoulder(s) if s > 0. => {
                t.translation.y += self.shrug * self.blend;
                self.shoulder
            }
            Joint::Ankle(_) if self.heel > 0. => Quat::from_rotation_x(self.heel),
            Joint::Elbow(s) if s > 0. => self.elbow,
            Joint::Head => Quat::from_rotation_x(0.10 * self.crouch - 0.08),
            Joint::Hip(_) => Quat::from_rotation_x(-self.lean - 0.77 * self.crouch),
            Joint::Knee(_) => Quat::from_rotation_x(0.10 + 1.40 * self.crouch),
            _ => return,
        };
        t.rotation = t.rotation.slerp(rotation, self.blend);
    }
}

// Solve the actual explorer sleeve and forearm. Bias the elbow down and slightly
// outward and limit extension when a unit sits deep on a high shelf.
fn arm(goal: Vec3) -> (Quat, Quat) {
    arm_on_side(goal, 1.)
}

pub(super) fn arm_on_side(goal: Vec3, side: f32) -> (Quat, Quat) {
    let (upper, lower) = (0.247_f32, 0.223_f32);
    let axis = goal.normalize_or(Vec3::Z);
    let length = goal
        .length()
        .clamp(upper - lower + 0.003, upper + lower - 0.003);
    let along = (upper * upper - lower * lower + length * length) / (2. * length);
    let bend = Vec3::new(0.32 * side, -1., -0.12);
    let normal = (bend - axis * bend.dot(axis)).normalize_or(Vec3::X);
    let joint = along * axis + (upper * upper - along * along).max(0.).sqrt() * normal;
    let shoulder = Quat::from_rotation_arc(Vec3::NEG_Y, joint.normalize());
    let forearm = Quat::from_rotation_arc(Vec3::NEG_Y, (axis * length - joint).normalize());
    (shoulder, shoulder.inverse() * forearm)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upper_ledge_contact_raises_the_shoulder_and_keeps_the_toe_grounded() {
        for y in [1.08, 1.26, 1.77] {
            let grip = Vec3::new(0.14, y, 1.19);
            let pose = Pose::mounted(grip, 1.);
            let wrist = pose.offset
                + pose.body
                    * (Vec3::new(0.204, 1.201 + pose.shrug, 0.)
                        + pose.shoulder * Vec3::NEG_Y * 0.247
                        + (pose.shoulder * pose.elbow) * Vec3::NEG_Y * 0.223);
            assert!(wrist.distance(grip) < 0.001);
            assert!((pose.offset.y - 0.16 * pose.heel.sin()).abs() < 0.001);
        }
    }
    #[test]
    fn wrist_meets_reachable_grips_and_stops_at_full_extension() {
        for grip in [
            Vec3::new(-0.12, -0.24, 0.28),
            Vec3::new(0.05, 0.19, 0.31),
            Vec3::new(0., 0.04, 0.88),
        ] {
            let (shoulder, elbow) = arm(grip);
            let end = shoulder * (Vec3::NEG_Y * 0.247) + (shoulder * elbow) * (Vec3::NEG_Y * 0.223);
            assert!(end.distance(grip.clamp_length_max(0.467)) < 0.0001);
        }
    }
}
