//! Optional measurements from the propagated skeleton at readback request
//! time. These belong to the fixed movie ledger, never to the simulation.
use crate::{
    Expedition, ExplorerView,
    assembly_view::{ChairPart, HeldUnit, SeatTransfer, body_contact, station_pose},
    character_cast::{Cc0BoneRole, WardrobeAttachedGarment},
    explorer_figure::{ExplorerCc0Player, PlayerCc0BoneRest, PlayerCc0Pose},
};
use bevy::{camera::primitives::Aabb, ecs::system::SystemParam, prelude::*};
use serde::Serialize;

#[derive(Resource)]
pub(super) struct Record;

#[derive(SystemParam)]
pub(crate) struct Sampler<'w, 's> {
    enabled: Option<Res<'w, Record>>,
    actor: Query<'w, 's, (Entity, &'static GlobalTransform), With<ExplorerCc0Player>>,
    explorer: Query<'w, 's, (&'static GlobalTransform, &'static PlayerCc0Pose), With<ExplorerView>>,
    hierarchy: Query<'w, 's, &'static Children>,
    layers: Query<'w, 's, (&'static WardrobeAttachedGarment, &'static Visibility)>,
    bones: Query<'w, 's, (&'static PlayerCc0BoneRest, &'static GlobalTransform)>,
    chairs: Query<'w, 's, (&'static ChairPart, &'static GlobalTransform)>,
    articles: Query<
        'w,
        's,
        (
            &'static HeldUnit,
            &'static GlobalTransform,
            Option<&'static Aabb>,
        ),
    >,
    camera: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>,
}

type Point = [f32; 3];

// A missing bone (loading or a simpler rig) cannot count as contact.
#[derive(Default, Serialize)]
struct Side {
    shoulder: Option<Point>,
    elbow: Option<Point>,
    wrist: Option<Point>,
    palm: Option<Point>,
    index: Option<Point>,
    thumb: Option<Point>,
    knee: Option<Point>,
    ankle: Option<Point>,
    toe: Option<Point>,
    heel: Option<Point>,
    ball: Option<Point>,
}

#[derive(Serialize)]
struct Targets {
    task: String,
    elapsed: f32,
    remaining: f32,
    pressing: [bool; 2],
    hands: [Point; 2],
}

/// Keep absent mounts and duplicate chairs unmeasured. The contact is
/// read from the propagated mesh independently of the arm solver.
#[derive(Serialize)]
struct SeatGrip {
    hand: usize,
    center: Option<Point>,
}

#[derive(Serialize)]
struct Seat {
    at: [i32; 3],
    phase: f32,
    grip: Option<SeatGrip>,
}

/// Where a free hand could meet the installed rail. Compare to
/// the propagated palm rather than assuming a grip was achieved.
#[derive(Serialize)]
struct Rail {
    hand: usize,
    weight: f32,
    center: Point,
}

/// Requested hand and actual grip on the propagated mesh. A missing or
/// duplicate model never supplies a successful measurement.
#[derive(Serialize)]
struct Carry {
    hand: usize,
    item: String,
    taking: bool,
    grip: Option<Point>,
    pinch: bool,
    thumb: Option<Point>,
    frame_extent: Option<f32>,
}

// Project the propagated mesh bounds, independently of any automatic aim.
// 1.0 reaches an edge of the image. This says nothing about occlusion.
fn frame_extent(
    (camera, eye): (&Camera, &GlobalTransform),
    model: &GlobalTransform,
    bounds: &Aabb,
) -> Option<f32> {
    let center = Vec3::from(bounds.center);
    let half = Vec3::from(bounds.half_extents);
    let mut edge = 0.0_f32;
    for x in [-half.x, half.x] {
        for y in [-half.y, half.y] {
            for z in [-half.z, half.z] {
                let corner = model.transform_point(center + Vec3::new(x, y, z));
                let ndc = camera.world_to_ndc(eye, corner)?;
                if !ndc.is_finite() || !(0.0..=1.0).contains(&ndc.z) {
                    return None;
                }
                edge = edge.max(ndc.xy().abs().max_element());
            }
        }
    }
    Some(edge)
}

/// Local layer visibility on the controlled skeleton. A missing outfit
/// during a rebind cannot establish that a privacy swap succeeded.
#[derive(Default, Serialize)]
struct Outfit {
    hair_mesh: Option<usize>,
    clothed: bool,
    wrap: bool,
    expected_wrap: bool,
}

#[derive(Serialize)]
pub(super) struct Sample {
    cell: [i32; 2],
    offset: Point,
    posture: String,
    outfit: Option<Outfit>,
    eye: Option<Point>,
    root: Point,
    forward: Point,
    hips: Option<Point>,
    head: Option<Point>,
    head_forward: Option<Point>,
    targets: Option<Targets>,
    rail: Option<Rail>,
    carry: Option<Carry>,
    seat: Option<Seat>,
    left: Side,
    right: Side,
}

impl Sampler<'_, '_> {
    fn seat(&self, world: &sandbox_world::Sandbox, origin: Vec3) -> Option<Seat> {
        let user = world.agent_fixture_use(world.active_protagonist_id())?;
        let seat = body_contact(world).filter(|s| !s.sleep)?;
        let phase = SeatTransfer::phase(user);
        let grip = if seat.backrest.is_some()
            && (SeatTransfer::GRASP..=SeatTransfer::RELEASE).contains(&phase)
        {
            let hand = usize::from(seat.seat_side(world, user) > 0.);
            let mut matches = self.chairs.iter().filter_map(|(part, tf)| {
                let socket = part.grip(user, hand)?;
                Some((tf.transform_point(socket) - origin).to_array())
            });
            let center = matches.next().filter(|_| matches.next().is_none());
            Some(SeatGrip { hand, center })
        } else {
            None
        };
        Some(Seat {
            at: [user.at.point.x, i32::from(user.at.level), user.at.point.y],
            phase,
            grip,
        })
    }

    fn outfit(&self, actor: Entity, world: &sandbox_world::Sandbox) -> Option<Outfit> {
        let mut outfit = Outfit::default();
        let mut bound = false;
        for entity in self.hierarchy.iter_descendants(actor) {
            let Ok((piece, visibility)) = self.layers.get(entity) else {
                continue;
            };
            bound = true;
            if *visibility == Visibility::Hidden {
                continue;
            }
            match *piece {
                WardrobeAttachedGarment::Hair(index) => outfit.hair_mesh = Some(index),
                WardrobeAttachedGarment::BathWrap => outfit.wrap = true,
                WardrobeAttachedGarment::Street | WardrobeAttachedGarment::Footwear => {
                    outfit.clothed = true
                }
            }
        }
        outfit.expected_wrap = world
            .agent_shower_phase(world.active_protagonist_id())
            .is_some_and(|phase| phase.wearing_wrap());
        bound.then_some(outfit)
    }

    pub(super) fn sample(&self, expedition: Option<&Expedition>) -> Option<Box<Sample>> {
        self.enabled.as_ref()?;
        let expedition = expedition?;
        let (actor, root) = self.actor.single().ok()?;
        let (base, pose) = self.explorer.single().ok()?;
        let at = expedition.world.player();
        // Keep metre offsets in world axes, local to the interpolating
        // explorer. Store the signed cell separately for long walks.
        let origin = base.translation();
        let offset = origin - crate::ground_rel(at, expedition.render_origin);
        let mut sample = Sample {
            outfit: self.outfit(actor, &expedition.world),
            cell: [at.x, at.y],
            offset: offset.to_array(),
            seat: self.seat(&expedition.world, origin),
            eye: self
                .camera
                .single()
                .ok()
                .map(|(_, cam)| (cam.translation() - origin).to_array()),
            posture: format!("{:?}", pose.sim_posture),
            root: (root.translation() - origin).to_array(),
            forward: (root.rotation() * Vec3::Z).to_array(),
            hips: None,
            head: None,
            head_forward: None,
            carry: expedition.shelf_reach.as_ref().and_then(|reach| {
                let (unit, hand, _) = reach.carried(&expedition.world)?;
                let held = self.articles.single().ok().filter(|(held, ..)| {
                    held.hand == hand && held.kind == unit.kind && held.taking == unit.taking
                });
                let contact =
                    |p: Vec3, tf: &GlobalTransform| (tf.transform_point(p) - origin).to_array();
                Some(Carry {
                    hand,
                    item: format!("{:?}", unit.kind),
                    taking: unit.taking,
                    grip: held.map(|(h, p, _)| contact(h.grip, p)),
                    pinch: unit.opposition().is_some(),
                    thumb: held.and_then(|(h, p, _)| h.thumb.map(|q| contact(q, p))),
                    frame_extent: held.and_then(|(_, p, aabb)| {
                        frame_extent(self.camera.single().ok()?, p, aabb?)
                    }),
                })
            }),
            rail: expedition
                .stair_motion
                .as_ref()
                .and_then(|m| m.handrail(pose.root_yaw, [true; 2]))
                .map(|h| Rail {
                    hand: h.hand,
                    weight: h.weight,
                    center: h.point.to_array(),
                }),
            targets: station_pose(&expedition.world)
                .map(|s| Targets {
                    task: format!("{:?}", s.task),
                    elapsed: s.elapsed,
                    remaining: s.remaining,
                    pressing: [s.pressing(0), s.pressing(1)],
                    hands: s.hands.map(|h| h.to_array()),
                })
                .or_else(|| {
                    let hand = expedition
                        .shelf_reach
                        .as_ref()?
                        .contact(&expedition.world)?;
                    let span = crate::explorer_figure::ShelfReach::DURATION;
                    Some(Targets {
                        task: "Display".into(),
                        elapsed: span * hand.phase,
                        remaining: span * (1. - hand.phase),
                        pressing: [0, 1].map(|i| i == hand.arm && hand.pressing()),
                        hands: [hand.grip.to_array(); 2],
                    })
                }),
            left: Side::default(),
            right: Side::default(),
        };
        for (bone, tf) in &self.bones {
            if bone.actor_ent != actor {
                continue;
            }
            use Cc0BoneRole::*;
            let joint = || Some((tf.translation() - origin).to_array());
            let pad = || Some((tf.transform_point(Vec3::Y * 0.018) - origin).to_array());
            match bone.role {
                Hips => sample.hips = joint(),
                Head => {
                    sample.head = joint();
                    // Remove the exporter's head tilt. Record the facing
                    // direction after both the neck and gaze layers.
                    let forward = tf.rotation() * (bone.rest_world_rot.inverse() * Vec3::Z);
                    sample.head_forward = Some(forward.to_array());
                }
                LUpperArm => sample.left.shoulder = joint(),
                RUpperArm => sample.right.shoulder = joint(),
                LForearm => sample.left.elbow = joint(),
                RForearm => sample.right.elbow = joint(),
                LHand | RHand => {
                    let right = matches!(bone.role, RHand);
                    let side = if right {
                        &mut sample.right
                    } else {
                        &mut sample.left
                    };
                    side.wrist = joint();
                    let mark = crate::explorer_figure::grip_center(right);
                    side.palm = Some((tf.transform_point(mark) - origin).to_array());
                }
                LFinger {
                    digit: 0,
                    phalanx: 3,
                }
                | RFinger {
                    digit: 0,
                    phalanx: 3,
                } => {
                    let side = if matches!(bone.role, RFinger { .. }) {
                        &mut sample.right
                    } else {
                        &mut sample.left
                    };
                    side.thumb = Some(
                        (tf.transform_point(Vec3::new(0., 0.020, -0.002)) - origin).to_array(),
                    );
                }
                LFinger {
                    digit: 1,
                    phalanx: 3,
                } => sample.left.index = pad(),
                RFinger {
                    digit: 1,
                    phalanx: 3,
                } => sample.right.index = pad(),
                LShin => sample.left.knee = joint(),
                RShin => sample.right.knee = joint(),
                LFoot | RFoot => {
                    let side = if matches!(bone.role, LFoot) {
                        &mut sample.left
                    } else {
                        &mut sample.right
                    };
                    side.ankle = joint();
                    [side.heel, side.ball] = bone.sole(tf).map(|p| Some((p - origin).to_array()));
                }
                LToe => sample.left.toe = joint(),
                RToe => sample.right.toe = joint(),
                _ => {}
            }
        }
        Some(Box::new(sample))
    }
}
