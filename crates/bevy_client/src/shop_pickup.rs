//! Fit the ordinary player's existing HM08 skeleton to the actual display.
//! The mesh changes hands once. No camera, inventory or clock lives here.
use super::{ArmGoal, ArmLayer, Limb, Stage, elbow_pose, palm_basis, reach_pose, smooth, window};
use crate::{Expedition, explorer_figure::ShelfReach, shop_encounter::Shot};
use bevy::{mesh::morph::MeshMorphWeights, prelude::*, transform::helper::TransformHelper};

#[derive(Component)]
pub(in crate::character_cast) struct Waistband(pub(in crate::character_cast) Entity);

impl Waistband {
    fn amount(&self, solved: Option<Pickup>) -> f32 {
        let Some(p) = solved.filter(|p| p.player == self.0) else {
            return 0.;
        };
        // The front knee is still high after the spine starts to unfold.
        // Let the cloth relax more slowly through the middle of the bend.
        let bend = p.torso();
        bend * (1. + 0.60 * (1. - bend)) * (0.33 + 0.67 * p.low())
    }
}

#[derive(Clone, Copy)]
pub(super) struct Pickup {
    pub player: Entity,
    pub t: f32,
    pub dir: Vec3,
    pub foot: Vec3,
    pub target: Vec3,
    pub roll: Transform,
    bag: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Load {
    pub wrist: Entity,
    pub open: f32,
    pub paper: Option<Transform>,
}

impl Pickup {
    pub fn sample(e: &Expedition, player: Entity) -> Option<Self> {
        if !e.ordinary_play || !e.is_archviz() || e.proc_interior.is_some() {
            return None;
        }
        let (roll, t) = e.shelf_reach.as_ref()?.presentation(&e.world)?;
        let bag = super::bag::carrying(e);
        if !bag && t >= 1. {
            return None;
        }
        let grip = roll.translation;
        let horizontal = grip.with_y(0.);
        if !grip.is_finite()
            || !(0.44..=1.24).contains(&horizontal.length())
            || !(0.25..=1.47).contains(&grip.y)
        {
            return None;
        }
        let foot = crate::explorer_position(&e.world) - crate::ground(e.render_origin);
        Some(Self {
            player,
            t,
            dir: horizontal.normalize(),
            foot,
            // Fixed shelf stock is still measured from the structural slab.
            target: foot
                + grip
                + Vec3::Y * (crate::assembly_view::FLOOR - crate::assembly_view::FINISHED_FLOOR),
            bag,
            roll,
        })
    }

    pub fn frame(self, exp: &Expedition) -> Option<Shot> {
        // The end of the aisle is sometimes a wall. Only cut in if there is
        // a clear adjacent square, with the lens on the customer's side.
        let home = exp.world.player();
        let axis = if self.dir.x.abs() > self.dir.z.abs() {
            Vec3::X * self.dir.x.signum()
        } else {
            Vec3::Z * self.dir.z.signum()
        };
        let right = axis.cross(Vec3::Y);
        let side = [right, -right].into_iter().find(|v| {
            let next = worldgen::Point::new(home.x + v.x as i32, home.y + v.z as i32);
            exp.world.can_step_between(home, next) && exp.world.is_walkable(next)
        })?;
        let focus = self.target.lerp(self.foot + Vec3::Y * 1.14, 0.28);
        let look = focus.lerp(self.foot + Vec3::Y * 1.38, 0.31);
        let eye = self.foot
            + side * (1.27 - 0.055 * smooth(self.t, 0., 0.85))
            + Vec3::Y * (1.29 + 0.24 * (self.target.y - self.foot.y - 0.72))
            - axis * 0.16;
        // Follow the loaf back over the paper. The lens remains on
        // the same side and within the checked square beside the buyer.
        let turn = if self.bag {
            smooth(self.t, 0.50, 0.947)
        } else {
            0.
        };
        // When the head leaves the composition commit to a close view
        // of both hands, then follow the weight as the bag drops.
        let settle = smooth(self.t, 1.095, 1.367);
        let tight = if self.bag {
            smooth(self.t, 0.57, 0.90)
        } else {
            0.
        };
        let pack = self.lip() - Vec3::Y * (0.313 * settle);
        Some(Shot {
            eye: eye.lerp(
                self.foot + side * 1.055 + axis * 0.455 + Vec3::Y * (1.687 - 0.195 * settle),
                turn,
            ),
            look: look.lerp(pack + Vec3::Y * 0.013, turn),
            focus: focus.lerp(pack, turn),
            fov: (54.0 - tight * (15. - 4. * settle)).to_radians(),
            aperture: 5.6 - 1.15 * tight,
        })
    }

    // Keep the outer edge of the hand on the same side of the crust
    // through the turn. Inside a paper bag the long axis runs fore-aft.
    fn across(self) -> Vec3 {
        let short = self.roll.rotation * Vec3::X;
        let front = short.dot(self.dir);
        let left = Vec3::Y.cross(self.dir);
        if front < -0.001 || (front.abs() <= 0.001 && short.dot(left) < 0.) {
            -short
        } else {
            short
        }
    }

    fn turn(self) -> Quat {
        if !self.bag {
            return Quat::from_rotation_y(-0.29 * smooth(self.t, ShelfReach::CONTACT, 0.84));
        }
        let short = self.across();
        let left = Vec3::Y.cross(self.dir);
        let angle = short.cross(left).y.atan2(short.dot(left));
        Quat::from_rotation_y(angle * smooth(self.t, 0.506, 0.814))
    }

    pub fn in_hand(self, support: Vec3) -> Transform {
        Transform {
            translation: support,
            rotation: self.turn() * self.roll.rotation,
            scale: self.roll.scale,
        }
    }

    pub(super) fn open(self) -> f32 {
        if self.bag {
            window(self.t, 0.680, 0.845, 1.116, 1.323)
        } else {
            0.
        }
    }

    fn bag_turn(self) -> Quat {
        Quat::from_rotation_y(self.dir.x.atan2(self.dir.z))
    }

    fn lip(self) -> Vec3 {
        self.foot + self.bag_turn() * Vec3::new(0.006, 1.108, 0.311)
    }

    fn left(self) -> ArmGoal {
        // The hand on the handle travels up with the chest. Keep the
        // opening well in front of the legs and let it settle after release.
        let facing = self.bag_turn();
        let palm =
            facing * Quat::from_rotation_x(-1.32) * Quat::from_rotation_z(std::f32::consts::PI);
        ArmGoal {
            wrist: self.lip() - facing * super::bag::MOUTH - palm * super::bag::GRIP,
            pole: facing * Vec3::new(0.68, -1., -0.22),
            palm,
            strength: window(self.t, 0.341, 0.415, 1.108, 1.38),
            fingers: super::Digits::handle(),
        }
    }

    // Blend the *handle*, in world space. Blending all three local
    // joint rotations during the deep squat made the elbow flip when
    // the palm passed over the shoulder. Swing beside the bent knee
    // before opening the bag in front of the body.
    fn guide(
        self,
        goal: &mut ArmGoal,
        shoulder: Vec3,
        elbow: Vec3,
        hand: GlobalTransform,
    ) -> Option<()> {
        let r = smooth(self.t, 0.382, 0.842);
        if r >= 1. {
            return Some(());
        }
        let axis = (hand.translation() - shoulder).try_normalize()?;
        let upper = elbow - shoulder;
        let rest = (upper - axis * axis.dot(upper))
            .try_normalize()
            .unwrap_or(goal.pole);
        let anchor = super::bag::GRIP;
        let from = hand.transform_point(anchor);
        let to = goal.wrist + goal.palm * anchor;
        let arc = self.bag_turn() * Vec3::new(0.240, -0.092, 0.205);
        let handle = from.lerp(to, r) + arc * (4. * r * (1. - r));
        goal.palm = hand.rotation().slerp(goal.palm, r).normalize();
        goal.pole = rest.lerp(goal.pole, r);
        goal.wrist = handle - goal.palm * anchor;
        Some(())
    }

    const RELEASE: f32 = ShelfReach::RELEASE;

    // Bring the palm above the scored surface. A straight interpolation
    // of the arm from rest enters the tray from below before the grasp.
    fn approach(self) -> Vec3 {
        // At waist height a raised lip cuts across the path of a
        // hanging hand. Lift while it is still on the aisle side.
        // Keep the lower reach shallow under the shelf above it.
        let high = smooth(self.target.y - self.foot.y, 0.55, 0.75);
        let rail = high * window(self.t, 0.08, 0.195, 0.244, 0.324);
        (Vec3::Y * 0.14 - self.dir * 0.076) * window(self.t, 0.085, 0.235, 0.297, 0.435)
            + (Vec3::Y * 0.17 - self.dir * 0.092) * rail
    }

    // Keep the first lift low. Draw across the front edge before lifting
    // past a possible deck (and its price rail) above the selected unit.
    fn draw(self, across: Vec3, by: f32) -> Vec3 {
        let pull = smooth(self.t, ShelfReach::CONTACT, by);
        let step = self.target.y + 0.099;
        let lift = 0.099 * smooth(self.t, ShelfReach::CONTACT, 0.530);
        let rise = (across.y - step) * smooth(self.t, 0.571, by + 0.013);
        self.target
            .lerp(across, pull)
            .with_y(self.target.y + lift + rise)
    }

    fn into_bag(self) -> Vec3 {
        let across = self.lip() + Vec3::Y * 0.139;
        let take = self.draw(across, 0.802);
        let seat = self.lip() + Vec3::Y * 0.009;
        let stowed = take.lerp(seat, smooth(self.t, 0.78, Self::RELEASE));
        let withdraw = smooth(self.t, Self::RELEASE, 1.183);
        stowed + self.bag_turn() * Vec3::new(-0.131, 0.088, -0.070) * withdraw
    }

    pub(super) fn carried(
        self,
        wrist: GlobalTransform,
        paper: Option<Transform>,
    ) -> Option<Transform> {
        if self.t < ShelfReach::CONTACT {
            return None;
        }
        if self.bag && self.t >= Self::RELEASE {
            // Fall from the released hand into the real opening, with the
            // paper held steady until the entire crust is below the rim.
            let seconds = (self.t - Self::RELEASE) * ShelfReach::PICKUP_DURATION;
            let fall = 4.905 * seconds * seconds;
            let seat = 0.009 - fall;
            if fall > ShelfReach::DROP {
                return None;
            }
            let center = paper?.transform_point(super::bag::MOUTH + Vec3::Y * seat);
            return Some(self.in_hand(center));
        }
        if !self.bag && self.t >= 0.845 {
            return None;
        }
        Some(self.in_hand(wrist.transform_point(self.support())))
    }

    pub(super) fn attention(self) -> Vec3 {
        // Shift the gaze to the far lip just before the fingers let go.
        let item = if self.bag {
            self.into_bag()
        } else {
            self.target
        };
        let crown = item + self.dir * 0.012 + Vec3::Y * 0.014;
        if self.bag {
            crown.lerp(self.lip() + self.dir * 0.124, smooth(self.t, 0.72, 0.846))
        } else {
            crown
        }
    }

    pub(super) fn watching(self, eyes: bool) -> f32 {
        #[allow(clippy::approx_constant)]
        let enter = if eyes { 0.228 } else { 0.318 };
        if self.bag {
            window(self.t, 0., enter, 1.060, 1.38)
        } else {
            window(self.t, 0., enter, 0.46, 0.88)
        }
    }

    pub(super) fn turn_fraction(self, dt: f32) -> f32 {
        // Apply the fraction of *remaining* yaw covered by this timestep.
        // Reapplying cumulative progress every frame made fast machines
        // pivot earlier and faster than slow ones.
        let end = 0.327;
        if self.t >= end {
            return 1.;
        }
        let before = self.t - dt.clamp(0., 0.25) / ShelfReach::PICKUP_DURATION;
        let previous = smooth(before, 0., end);
        let left = 1. - previous;
        if left <= f32::EPSILON {
            return 1.;
        }
        ((smooth(self.t, 0., end) - previous) / left).clamp(0., 1.)
    }

    fn low(self) -> f32 {
        ((1.04 - (self.target.y - self.foot.y)) / 0.61).clamp(0., 1.)
    }

    fn torso(self) -> f32 {
        window(self.t, 0.06, 0.407, 0.51, 0.91)
    }

    fn goal(self) -> Option<ArmGoal> {
        let out = self.dir.cross(Vec3::Y);
        let (carried, strength) = if self.bag {
            (self.into_bag(), window(self.t, 0.063, 0.355, 1.083, 1.37))
        } else {
            let hip = self.foot + self.dir * 0.16 + Vec3::Y * 0.88 + out * 0.285;
            (
                self.draw(hip, 0.857),
                window(self.t, 0.063, 0.355, 0.805, 0.994),
            )
        };
        let palm = palm_basis(Vec3::Y, self.turn() * self.across())?;
        Some(ArmGoal {
            wrist: carried + self.approach() - palm * self.support(),
            pole: out * 0.74 - Vec3::Y,
            palm,
            strength,
            fingers: super::Digits::pinch(self.span()),
        })
    }

    fn grasp(self) -> f32 {
        // The thumb returns through the palm on the walk cycle. Let
        // the loaf fall clear before blending that pose back in.
        if self.bag {
            window(self.t, 0.13, 0.39, Self::RELEASE + 0.06, 1.188)
        } else {
            window(self.t, 0.13, 0.39, 0.83, 0.95)
        }
    }

    fn span(self) -> f32 {
        ((self.roll.scale.y - 0.64) / 0.36).clamp(0., 1.)
    }

    pub(super) fn support(self) -> Vec3 {
        // Crown at +72 mm, plus the thickness of the palm pad.
        Vec3::new(
            -0.026 - 0.072 * self.roll.scale.y - 0.0022 * self.span(),
            0.119 + 0.0116 * self.span(),
            0.,
        )
    }
}

struct Body {
    head: Option<Entity>,
    hips: Entity,
    trunk: Entity,
    legs: [[Entity; 3]; 2],
    arm: Limb,
    left: Limb,
}

fn bind(p: Pickup, children: &Query<&Children>, names: &Query<&Name>) -> Option<Body> {
    let mut arm = Limb::default();
    let mut left = Limb::default();
    let mut hips = None;
    let mut head = None;
    let mut trunk = None;
    let mut feet = [[None; 3]; 2];
    for entity in children.iter_descendants(p.player).take(256) {
        let Ok(name) = names.get(entity) else {
            continue;
        };
        match name.as_str() {
            "Hips" => hips = Some(entity),
            "Head" => head = Some(entity),
            "Spine" => trunk = Some(entity),
            "L_Thigh" => feet[0][0] = Some(entity),
            "L_Shin" => feet[0][1] = Some(entity),
            "L_Foot" => feet[0][2] = Some(entity),
            "R_Thigh" => feet[1][0] = Some(entity),
            "R_Shin" => feet[1][1] = Some(entity),
            "R_Foot" => feet[1][2] = Some(entity),
            label => {
                if let Some(part) = label.strip_prefix("R_") {
                    arm.bind(part, entity);
                } else if let Some(part) = label.strip_prefix("L_") {
                    left.bind(part, entity);
                }
            }
        }
    }
    let [[Some(a), Some(b), Some(c)], [Some(x), Some(y), Some(z)]] = feet else {
        return None;
    };
    arm.chain()?;
    if p.bag {
        left.chain()?;
    }
    Some(Body {
        head,
        left,
        hips: hips?,
        trunk: trunk?,
        legs: [[a, b, c], [x, y, z]],
        arm,
    })
}

// Solve the supporting legs in world space before touching the arm. Use
// rotation arcs from the animated segments to keep their roll and sole angle.
fn plant(leg: [GlobalTransform; 3], shift: Vec3, parent: Quat, forward: Vec3) -> Option<[Quat; 3]> {
    let [hip, knee, foot] = leg.map(|t| t.translation());
    let start = hip + shift;
    let (bent, ankle) = elbow_pose(
        start,
        foot,
        forward,
        hip.distance(knee),
        knee.distance(foot),
    )?;
    if ankle.distance(foot) > 0.006 {
        return None;
    }
    let thigh = Quat::from_rotation_arc(
        (knee - hip).try_normalize()?,
        (bent - start).try_normalize()?,
    ) * leg[0].rotation();
    let shin = Quat::from_rotation_arc(
        (foot - knee).try_normalize()?,
        (ankle - bent).try_normalize()?,
    ) * leg[1].rotation();
    Some([
        parent.inverse() * thigh,
        thigh.inverse() * shin,
        shin.inverse() * leg[2].rotation(),
    ])
}

// The loaded arm and the neck share the same bent spine. Resolve the
// nod in the new head frame and distribute it down the cervical chain.
// The scarf already follows the neck and turns with the chin.
fn incline(head: Quat, offset: Vec3, weight: f32) -> Option<(Quat, Quat)> {
    let dir = head.inverse() * offset.try_normalize()?;
    let yaw = (0.77 * dir.x.atan2(dir.z)).clamp(-0.51, 0.51) * weight;
    let tilt = (0.77 * dir.y.atan2(dir.x.hypot(dir.z))).clamp(-0.573, 0.16) * weight;
    let turn = |x: f32, y: f32| Quat::from_rotation_y(x) * Quat::from_rotation_x(-y);
    let arc = head * turn(0.46 * yaw, 0.86 * tilt) * head.inverse();
    Some((arc, head * turn(yaw, tilt)))
}

fn bow(
    p: Pickup,
    rig: &Body,
    helper: &TransformHelper,
    parents: &Query<&ChildOf>,
) -> Option<[(Entity, Quat); 2]> {
    let head = rig.head?;
    let neck = parents.get(head).ok()?.parent();
    let base = parents.get(neck).ok()?.parent();
    let sample = |id| helper.compute_global_transform(id).ok();
    let h = sample(head)?;
    let (arc, end) = incline(
        h.rotation(),
        p.attention() - h.translation(),
        p.watching(false),
    )?;
    let tilted = arc * sample(neck)?.rotation();
    Some([
        (neck, sample(base)?.rotation().inverse() * tilted),
        (head, tilted.inverse() * end),
    ])
}

struct Lean {
    hips_delta: Vec3,
    rotations: [(Entity, Quat); 7],
}

fn lean(
    p: Pickup,
    rig: &Body,
    goal: &ArmGoal,
    helper: &TransformHelper,
    parents: &Query<&ChildOf>,
) -> Option<Lean> {
    let get = |id| helper.compute_global_transform(id).ok();
    let leg = |[a, b, c]: [Entity; 3]| Some([get(a)?, get(b)?, get(c)?]);
    let legs = [leg(rig.legs[0])?, leg(rig.legs[1])?];
    let hip_base = get(parents.get(rig.hips).ok()?.parent())?;
    let hips = get(rig.hips)?.rotation();
    let trunk = get(rig.trunk)?;
    if parents.get(rig.trunk).ok()?.parent() != rig.hips {
        return None;
    }
    let spine = trunk.translation();
    let [u, l, h] = rig.arm.chain()?;
    let shoulder = get(u)?.translation();
    let elbow = get(l)?.translation();
    let reach = shoulder.distance(elbow) + elbow.distance(get(h)?.translation()) - 0.021;
    let out = p.dir.cross(Vec3::Y);
    let amount = p.torso();
    let low = p.low();
    let bend = Quat::from_axis_angle(-out, (0.67 + 0.29 * low) * amount)
        * Quat::from_rotation_y(0.38 * amount);
    let mut shift = (p.dir * 0.168 - out * 0.078 - Vec3::Y * (0.06 + 0.36 * low)) * amount;
    let to_wrist = goal.wrist - p.approach() - (spine + bend * (shoulder - spine) + shift);
    shift += to_wrist.normalize_or_zero() * (to_wrist.length() - reach).clamp(0., 0.236) * amount;
    // Lower the hips enough for both sampled ankles to be reachable.
    for leg in legs {
        let [thigh, knee, foot] = leg.map(|t| t.translation());
        let max_len = thigh.distance(knee) + knee.distance(foot) - 0.004;
        let horizontal = (thigh + shift - foot).with_y(0.).length_squared();
        let room = max_len * max_len - horizontal;
        if room <= 0. {
            return None;
        }
        shift.y = shift.y.min(foot.y + room.sqrt() - thigh.y);
    }
    let hips_delta = hip_base.affine().inverse().transform_vector3(shift);
    let a = plant(legs[0], shift, hips, p.dir - out * 0.17)?;
    let b = plant(legs[1], shift, hips, p.dir + out * 0.17)?;
    let angles = [a, b];
    let rotations = std::array::from_fn(|i| {
        if i == 6 {
            (rig.trunk, hips.inverse() * bend * trunk.rotation())
        } else {
            (rig.legs[i / 3][i % 3], angles[i / 3][i % 3])
        }
    });
    Some(Lean {
        hips_delta,
        rotations,
    })
}

#[allow(clippy::type_complexity)]
pub(in crate::character_cast) fn pose(
    stage: Res<Stage>,
    mut layer: ResMut<ArmLayer>,
    parents: Query<&ChildOf>,
    names: Query<&Name>,
    children: Query<&Children>,
    mut set: ParamSet<(TransformHelper, Query<&mut Transform>)>,
    mut waist: Query<(&Waistband, &mut MeshMorphWeights)>,
) {
    let sample = stage.pickup.and_then(|p| {
        let rig = bind(p, &children, &names)?;
        let goal = p.goal()?;
        let lean = lean(p, &rig, &goal, &set.p0(), &parents)?;
        Some((p, rig, goal, lean))
    });
    // Cancel and reload must release the fold even if the rig disappeared.
    for (owner, mut shape) in &mut waist {
        let amount = owner.amount(sample.as_ref().map(|s| s.0));
        if matches!(&*shape,MeshMorphWeights::Value{weights} if weights.len()==1 && weights[0]!=amount)
            && let MeshMorphWeights::Value { weights } = &mut *shape
        {
            weights[0] = amount;
        }
    }
    let Some((p, rig, goal, lean)) = sample else {
        return;
    };
    {
        let mut transforms = set.p1();
        let Ok(mut tf) = transforms.get_mut(rig.hips) else {
            return;
        };
        let original = tf.translation;
        tf.translation += lean.hips_delta;
        layer.pelvis = Some((rig.hips, original, tf.translation));
        for (e, r) in lean.rotations {
            layer.overlay(e, r, 1., &mut transforms);
        }
    }
    let Some(rotations) = reach_pose(&rig.arm, &goal, &set.p0(), &parents) else {
        return;
    };
    let Some(bones) = rig.arm.chain() else { return };
    let lift = if p.bag {
        let mut hand = p.left();
        let Some(wrist) = rig.left.chain() else {
            return;
        };
        if p.t < 0.842 {
            let helper = set.p0();
            let get = |i: usize| helper.compute_global_transform(wrist[i]).ok();
            let mut follow = || {
                p.guide(
                    &mut hand,
                    get(0)?.translation(),
                    get(1)?.translation(),
                    get(2)?,
                )
            };
            if follow().is_none() {
                return;
            }
        }
        let Some(turned) = reach_pose(&rig.left, &hand, &set.p0(), &parents) else {
            return;
        };
        Some((wrist, turned, hand.strength))
    } else {
        None
    };
    let nod = bow(p, &rig, &set.p0(), &parents);
    let mut transforms = set.p1();
    if let Some(joints) = nod {
        for (e, r) in joints {
            layer.overlay(e, r, 1., &mut transforms)
        }
    }
    if let Some((wrist, turned, amount)) = lift {
        for (e, q) in wrist.into_iter().zip(turned) {
            layer.overlay(e, q, amount, &mut transforms);
        }
    }
    for (e, q) in bones.into_iter().zip(rotations) {
        layer.overlay(e, q, goal.strength, &mut transforms);
    }
    goal.fingers
        .apply(&rig.arm, p.grasp(), &mut layer, &mut transforms);
    layer.pickup = Some(Load {
        wrist: bones[2],
        open: p.open(),
        paper: None,
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn waistband_follows_only_its_own_solved_lean() {
        let me = Entity::PLACEHOLDER;
        let fold = Waistband(me);
        let mut p = Pickup {
            player: me,
            foot: Vec3::ZERO,
            dir: Vec3::X,
            t: ShelfReach::CONTACT,
            target: Vec3::new(1., 0.37, 0.),
            roll: Transform::IDENTITY,
            bag: true,
        };
        assert_eq!(fold.amount(Some(p)), 1.);
        p.target.y = 0.75;
        assert!((0.60..0.70).contains(&fold.amount(Some(p))));
        assert_eq!(
            Waistband(Entity::from_raw_u32(12).unwrap()).amount(Some(p)),
            0.
        );
        p.t = 0.96;
        assert_eq!(fold.amount(Some(p)), 0.);
        assert_eq!(fold.amount(None), 0.);
    }

    #[test]
    fn equal_turns_at_different_frame_rates_and_no_penetration_from_below() {
        for hz in [24, 30, 60, 120] {
            let delta = 1. / hz as f32;
            let mut yaw = 0.;
            let mut p = Pickup {
                player: Entity::PLACEHOLDER,
                t: 0.,
                foot: Vec3::ZERO,
                dir: Vec3::Z,
                target: Vec3::new(0., 0.47, 1.),
                roll: Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
                bag: true,
            };
            for f in 1..=hz {
                p.t = f as f32 * delta / ShelfReach::PICKUP_DURATION;
                yaw += (1. - yaw) * p.turn_fraction(delta);
                assert!((yaw - smooth(p.t, 0., 0.327)).abs() < 1e-5);
                if (ShelfReach::CONTACT..=Pickup::RELEASE + 0.059).contains(&p.t) {
                    assert_eq!(p.grasp(), 1.);
                }
                let hand = p.goal().unwrap();
                let at = hand.wrist + hand.palm * p.support();
                if (0.25..=0.34).contains(&p.t) {
                    assert!(at.y > p.target.y + 0.084);
                }
                if p.t >= ShelfReach::CONTACT && at.z > 0.61 {
                    assert!(at.y >= p.target.y - 1e-6 && at.y < 0.719);
                }
                if p.t > 0.802 {
                    assert!(p.attention().z > 0.37);
                }
            }
            assert_eq!(yaw, 1.);
        }
    }

    #[test]
    fn share_a_bounded_nod_with_the_neck_regardless_of_the_aisle() {
        for turn in [-2.27, -1., 0., 0.55, 3.09] {
            let head = Quat::from_rotation_y(turn) * Quat::from_rotation_x(0.2);
            let (neck, final_head) =
                incline(head, head * Vec3::new(-0.104, -0.45, 0.48), 1.).unwrap();
            let next = head.inverse() * final_head * Vec3::Z;
            assert!(next.x < -0.05 && next.y < -0.48);
            assert!(neck.angle_between(Quat::IDENTITY) < 0.52);
            assert!(final_head.angle_between(neck * head) < 0.145);
            let (none, rest) = incline(head, Vec3::Y, 0.).unwrap();
            assert!(head.angle_between(rest) < 0.001 && none.angle_between(Quat::IDENTITY) < 0.001);
            assert!(incline(head, Vec3::ZERO, 1.).is_none());
        }
    }

    #[test]
    fn handle_arcs_around_the_knee_and_reaches_the_lip_from_a_crouch() {
        for angle in [-2.4, 0., 1.57, 2.82] {
            let turn = Quat::from_rotation_y(angle);
            let foot = Vec3::new(-3., -0.1, 5.);
            let local = |v| foot + turn * v;
            let start = Transform::from_translation(local(Vec3::new(0.396, 0.550, -0.040)))
                .with_rotation(turn * Quat::from_xyzw(0.033, 0.162, -0.984, 0.060).normalize());
            let mut p = Pickup {
                player: Entity::PLACEHOLDER,
                foot,
                dir: turn * Vec3::Z,
                target: local(Vec3::new(0., 0.45, 0.75)),
                t: 0.,
                bag: true,
                roll: Transform::IDENTITY,
            };
            let grip = super::super::bag::GRIP;
            let mut last = start.rotation;
            for i in 0..=27 {
                p.t = i as f32 / 28.8;
                let mut arm = p.left();
                p.guide(
                    &mut arm,
                    local(Vec3::new(0.269, 0.906, 0.298)),
                    local(Vec3::new(0.324, 0.783, 0.074)),
                    start.into(),
                )
                .unwrap();
                let point = arm.wrist + arm.palm * grip;
                assert!(last.angle_between(arm.palm) < 0.236);
                last = arm.palm;
                if i <= 10 {
                    assert!(point.distance(start.transform_point(grip)) < 1e-5);
                } else if (16..=18).contains(&i) {
                    let lateral = (turn.inverse() * (point - foot)).x;
                    assert!((0.42..0.60).contains(&lateral));
                } else if i >= 25 {
                    assert_eq!(p.open(), 1.);
                    assert!((point + turn * super::super::bag::MOUTH).distance(p.lip()) < 1e-5);
                }
            }
        }
    }

    #[test]
    fn pack_the_full_loaf_across_the_aisle_without_a_jump_at_release() {
        for facing in [0., 0.26, 1.57, 2.94, 4.71, 5.92] {
            for scale in [0.64, 1.] {
                let dir = Quat::from_rotation_y(facing) * Vec3::Z;
                let p = Pickup {
                    player: Entity::PLACEHOLDER,
                    foot: Vec3::new(1., 0.02, 3.),
                    dir,
                    target: dir + Vec3::Y * 0.47,
                    t: Pickup::RELEASE,
                    roll: Transform::from_scale(Vec3::splat(scale)),
                    bag: true,
                };
                let left = p.left();
                let paper =
                    Transform::from_translation(left.wrist + left.palm * super::super::bag::GRIP)
                        .with_rotation(p.bag_turn());
                let arm = p.goal().unwrap();
                let grip = arm.wrist + arm.palm * p.support();
                let before = p.in_hand(grip);
                let first = p.carried(GlobalTransform::default(), Some(paper)).unwrap();
                assert!(before.translation.distance(first.translation) < 0.0001);
                assert_eq!(before.scale, first.scale);
                assert!(before.rotation.angle_between(first.rotation) < 0.001);
                assert!((first.rotation * Vec3::Z).dot(dir).abs() > 0.9999);
                assert_eq!(p.open(), 1.);
                let mut prev = first.translation;
                for i in 1..=12 {
                    let s = Pickup {
                        t: p.t + 0.013 * i as f32,
                        ..p
                    };
                    let item = s.carried(GlobalTransform::default(), Some(paper)).unwrap();
                    let local = paper.rotation.inverse() * (item.translation - p.lip());
                    assert!(
                        local.x.abs() + 0.086 * scale < 0.125
                            && local.z.abs() + 0.153 * scale < 0.168
                    );
                    assert!(local.y > -0.20 && item.translation.y < prev.y);
                    prev = item.translation;
                }
                assert!(prev.y + scale * 0.073 < p.lip().y);
                assert!(
                    (Pickup { t: 1.12, ..p })
                        .carried(GlobalTransform::default(), Some(paper))
                        .is_none()
                );
            }
        }
    }

    #[test]
    fn both_ankles_and_soles_survive_the_lean() {
        for x in [-0.11, 0.11] {
            let hip = Vec3::new(x, 1., -0.056);
            let knee = Vec3::new(x, 0.55, 0.074);
            let foot = Vec3::new(x, 0.081, 0.);
            let bones = [hip, knee, foot].map(GlobalTransform::from_translation);
            for shift in [Vec3::new(0., -0.08, 0.21), Vec3::new(-0.07, -0.35, 0.20)] {
                let [a, b, c] = plant(bones, shift, Quat::IDENTITY, Vec3::Z)
                    .expect("standing leg reaches the marked step");
                let solved = hip + shift + a * (knee - hip) + (a * b) * (foot - knee);
                assert!(solved.distance(foot) < 0.0005);
                assert!((a * b * c).angle_between(Quat::IDENTITY) < 0.002);
            }
        }
    }

    #[test]
    fn paid_loaf_reaches_the_world_grip_on_the_shelf_disappearance_frame() {
        for dir in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            for h in [0.47, 1.05] {
                let p = Pickup {
                    player: Entity::PLACEHOLDER,
                    foot: Vec3::ZERO,
                    dir,
                    t: ShelfReach::CONTACT,
                    target: dir + Vec3::Y * h,
                    roll: crate::shop_bread::on_tray(dir, Vec2::new(0.2, 0.2)),
                    bag: true,
                };
                let arm = p.goal().expect("fitted tray is within reach");
                assert_eq!(arm.strength, 1.);
                assert_eq!(p.in_hand(p.target).scale, p.roll.scale);
                assert_eq!(p.in_hand(p.target).rotation, p.roll.rotation);
                assert!((arm.wrist + arm.palm * p.support()).distance(p.target) < 0.0001);
                let lift = Pickup { t: 0.54, ..p }
                    .goal()
                    .expect("fitted tray is within reach");
                assert!((lift.wrist + lift.palm * p.support()).y > h);
            }
        }
    }
}
