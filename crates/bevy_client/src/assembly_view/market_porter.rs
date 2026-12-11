//! Hands and feet of the market porter in the signed handcart's local frame.
use super::{Commands, Entity, Mesh, Mesh3d, MeshMaterial3d, Transform, ViewAssets, inhabited};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::{Assets, ChildOf, Handle, Quat, StandardMaterial, Vec3, Visibility};
use std::f32::consts::PI;

const AXLE: Vec3 = Vec3::new(0., 0.112, 0.149);
const GRIP: Vec3 = Vec3::new(0., 1.084, 0.190);
const PALM: Vec3 = Vec3::new(0., -0.247, 0.013);
const UPPER_ARM: f32 = 0.244;
const UPPER_LEG: f32 = 0.346;
const LOWER_LEG: f32 = 0.374;
const CYCLE_METRES: f32 = 0.56;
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

    fn body(self) -> Transform {
        let grip = self.deck().transform_point(GRIP);
        Transform::from_xyz(0., -0.06, grip.z + 0.275).with_rotation(Quat::from_rotation_y(PI))
    }

    fn local_grip(self, side: f32) -> Vec3 {
        let point = self.deck().transform_point(GRIP + Vec3::X * side * 0.105);
        let body = self.body();
        body.rotation.inverse() * (point - body.translation)
    }
}

pub(super) struct Porter {
    body: Entity,
    arms: [[Entity; 2]; 2],
    legs: [[Entity; 2]; 2],
}

impl Porter {
    pub(super) fn attach(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        parent: Entity,
        appearance: u64,
    ) -> Self {
        let parts = inhabited::PorterParts::fitted(appearance);
        let cloth = assets
            .live
            .as_ref()
            .map_or(&assets.material, |live| &live.linen);
        let mut limb = |parent, mesh: Handle<Mesh>, material: &Handle<StandardMaterial>| {
            commands
                .spawn((
                    ChildOf(parent),
                    Mesh3d(mesh),
                    MeshMaterial3d(material.clone()),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                ))
                .id()
        };
        let mut add_rw = |mut mesh: Mesh| {
            mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
            meshes.add(mesh)
        };
        let body = limb(parent, add_rw(parts.torso), cloth);
        limb(body, add_rw(parts.trim), &assets.material);
        limb(body, add_rw(parts.head), &assets.material);
        let sleeve = add_rw(parts.sleeve);
        let forearm = add_rw(parts.forearm);
        let thigh = add_rw(parts.thigh);
        let shin = add_rw(parts.shin);
        let arms = std::array::from_fn(|_| {
            [
                limb(body, sleeve.clone(), cloth),
                limb(body, forearm.clone(), &assets.material),
            ]
        });
        let legs = std::array::from_fn(|_| {
            [
                limb(body, thigh.clone(), cloth),
                limb(body, shin.clone(), &assets.material),
            ]
        });
        Self { body, arms, legs }
    }

    pub(super) fn poses(&self, motion: PorterMotion) -> [(Entity, Transform); 9] {
        let [left_arm, right_arm] = self.arms;
        let [left_leg, right_leg] = self.legs;
        let [ls, le] = arm(motion, -1.);
        let [rs, re] = arm(motion, 1.);
        let [lh, lk] = leg(motion, -1., 0.);
        let [rh, rk] = leg(motion, 1., 0.5);
        [
            (self.body, motion.body()),
            (left_arm[0], ls),
            (left_arm[1], le),
            (right_arm[0], rs),
            (right_arm[1], re),
            (left_leg[0], lh),
            (left_leg[1], lk),
            (right_leg[0], rh),
            (right_leg[1], rk),
        ]
    }
}

fn joint(root: Vec3, target: Vec3, upper: f32, lower: f32, bend: Vec3) -> Vec3 {
    let delta = target - root;
    let distance = delta.length();
    let direction = delta / distance;
    let bend = (bend - direction * bend.dot(direction)).normalize();
    let along = (distance.powi(2) + upper.powi(2) - lower.powi(2)) / (2. * distance);
    let sideways = (upper.powi(2) - along.powi(2)).max(0.).sqrt();
    root + direction * along + bend * sideways
}

fn arm(motion: PorterMotion, side: f32) -> [Transform; 2] {
    let shoulder = Vec3::new(side * 0.211, 1.19, 0.);
    let grip = motion.local_grip(-side);
    let elbow = joint(
        shoulder,
        grip,
        UPPER_ARM,
        PALM.length(),
        Vec3::new(side * 0.28, -1., 0.),
    );
    [
        limb_pose(shoulder, elbow),
        Transform::from_translation(elbow).with_rotation(Quat::from_rotation_arc(
            PALM.normalize(),
            (grip - elbow).normalize(),
        )),
    ]
}

fn limb_pose(root: Vec3, end: Vec3) -> Transform {
    Transform::from_translation(root).with_rotation(Quat::from_rotation_arc(
        Vec3::NEG_Y,
        (end - root).normalize(),
    ))
}

fn foot(motion: PorterMotion, offset: f32) -> (f32, f32) {
    let phase = (motion.walk_metres / CYCLE_METRES + offset).rem_euclid(1.);
    let extension = motion.extension();
    let reach = CYCLE_METRES * 0.25;
    if phase < 0.5 {
        ((reach - phase * CYCLE_METRES) * extension, 0.)
    } else {
        let swing = (phase - 0.5) * 2. * PI;
        (
            -reach * swing.cos() * extension,
            0.067 * swing.sin() * extension,
        )
    }
}

fn leg(motion: PorterMotion, side: f32, offset: f32) -> [Transform; 2] {
    let hip = Vec3::new(side * 0.094, 0.72, 0.);
    let (advance, lift) = foot(motion, offset);
    let level = lift - motion.body().translation.y;
    let mut target = Vec3::new(hip.x, level, advance);
    // The lower mesh includes footwear. Fit its lowest transformed boot rim
    // to the floor (or raised swing target) instead of solving a point ankle.
    for _ in 0..6 {
        let knee = joint(hip, target, UPPER_LEG, LOWER_LEG, Vec3::Z);
        let shin = limb_pose(knee, target);
        target.y += level - sole(shin);
    }
    let knee = joint(hip, target, UPPER_LEG, LOWER_LEG, Vec3::Z);
    [limb_pose(hip, knee), limb_pose(knee, target)]
}

fn sole(shin: Transform) -> f32 {
    // The vertices nearest grade are the existing ball, heel and sole rings.
    const FOOT_RIMS: [(f32, f32, f32); 5] = [
        (-0.371, 0.028, 0.133),
        (-0.330, 0.028, 0.135),
        (-0.277, 0.028, 0.104),
        (-0.374, 0.037, 0.134),
        (-0.353, 0.037, 0.135),
    ];
    let yy = (shin.rotation * Vec3::Y).y;
    let yz = (shin.rotation * Vec3::Z).y;
    FOOT_RIMS
        .into_iter()
        .map(|(y, z, rz)| shin.translation.y + y * yy + z * yz - rz * yz.abs())
        .fold(f32::INFINITY, f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    fn vertices(mesh: &Mesh) -> impl Iterator<Item = Vec3> + '_ {
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("porter mesh missing positions");
        };
        positions.iter().copied().map(Vec3::from_array)
    }

    #[test]
    fn palms_follow_the_handle_and_boot_soles_follow_grade() {
        let parts = inhabited::PorterParts::fitted(4);
        for extension in [0., 0.25, 0.5, 0.75, 1.] {
            for step in 0..32 {
                let motion = PorterMotion {
                    pitch: TRAVEL_PITCH * extension,
                    walk_metres: CYCLE_METRES * step as f32 / 32.,
                    moving: extension > 0.,
                };
                let body = motion.body();
                let deck = motion.deck();
                for (side, offset) in [(-1., 0.), (1., 0.5)] {
                    let [_, forearm] = arm(motion, side);
                    let palm = body.transform_point(forearm.transform_point(PALM));
                    let handle = deck.transform_point(GRIP - Vec3::X * side * 0.105);
                    assert!(palm.distance(handle) < 0.0001, "{palm:?} {handle:?}");

                    let [_, shin] = leg(motion, side, offset);
                    let lowest = vertices(&parts.shin)
                        .map(|vertex| body.transform_point(shin.transform_point(vertex)).y)
                        .fold(f32::INFINITY, f32::min);
                    let (_, lift) = foot(motion, offset);
                    assert!((lowest - lift).abs() < 0.001, "{lowest:.4} {lift:.4}");
                }
            }
        }
    }

    #[test]
    fn assembled_cart_and_porter_keep_to_the_reserved_cells() {
        let parts = inhabited::PorterParts::fitted(4);
        for frame in 0..=40 {
            let portion = frame as f32 / 40.;
            let limit = 0.5 + portion.min(1. - portion) + 0.0001;
            for step in 0..16 {
                let motion = PorterMotion {
                    pitch: TRAVEL_PITCH * (portion * PI).sin(),
                    walk_metres: CYCLE_METRES * step as f32 / 16.,
                    moving: frame > 0 && frame < 40,
                };
                let body = motion.body();
                let check = |point: Vec3| {
                    assert!(
                        point.x.abs() <= 0.5 && point.z.abs() <= limit,
                        "{point:?} exceeds the row at {portion:.3} (limit {limit:.3})"
                    );
                };

                // The signed cart's unloaded frame bounds enclose both crate slots.
                for x in [-0.335, 0.335] {
                    for y in [0., 1.112] {
                        for z in [-0.380, 0.261] {
                            check(motion.deck().transform_point(Vec3::new(x, y, z)));
                        }
                    }
                }
                for mesh in [&parts.torso, &parts.trim, &parts.head] {
                    vertices(mesh)
                        .map(|vertex| body.transform_point(vertex))
                        .for_each(check);
                }
                for (side, offset) in [(-1., 0.), (1., 0.5)] {
                    let [sleeve, forearm] = arm(motion, side);
                    let [thigh, shin] = leg(motion, side, offset);
                    for (mesh, pose) in [
                        (&parts.sleeve, sleeve),
                        (&parts.forearm, forearm),
                        (&parts.thigh, thigh),
                        (&parts.shin, shin),
                    ] {
                        vertices(mesh)
                            .map(|vertex| body.transform_point(pose.transform_point(vertex)))
                            .for_each(check);
                    }
                }
            }
        }
    }
}
