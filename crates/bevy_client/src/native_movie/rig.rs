//! Optional measurements from the propagated skeleton at readback request
//! time. These belong to the fixed movie ledger, never to the simulation.
use crate::{
    Expedition, ExplorerView,
    assembly_view::{HeldUnit, station_pose},
    character_cast::Cc0BoneRole,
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
    bones: Query<'w, 's, (&'static PlayerCc0BoneRest, &'static GlobalTransform)>,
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

#[derive(Serialize)]
pub(super) struct Sample {
    cell: [i32; 2],
    offset: Point,
    posture: String,
    eye: Option<Point>,
    root: Point,
    forward: Point,
    hips: Option<Point>,
    head: Option<Point>,
    head_forward: Option<Point>,
    targets: Option<Targets>,
    rail: Option<Rail>,
    carry: Option<Carry>,
    left: Side,
    right: Side,
}

impl Sampler<'_, '_> {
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
            cell: [at.x, at.y],
            offset: offset.to_array(),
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
                    let bind = bone.rest_world_rot.inverse();
                    [side.heel, side.ball] = crate::unified_motion::stride::Rocker::contact_marks()
                        .map(|mark| Some((tf.transform_point(bind * mark) - origin).to_array()));
                }
                LToe => sample.left.toe = joint(),
                RToe => sample.right.toe = joint(),
                _ => {}
            }
        }
        Some(Box::new(sample))
    }
}
