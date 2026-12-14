//! Native grocery handling poses in the signed worker root, facing local -Z.
use super::{Commands, Entity, Mesh, Mesh3d, MeshMaterial3d, Transform, ViewAssets, inhabited};
use bevy::prelude::{Assets, ChildOf, Component, Handle, Quat, Query, StandardMaterial, Vec3, Visibility};
use std::f32::consts::{PI, TAU};

const HANDLE_X: f32 = 0.209;
const HANDLE_Y: f32 = 0.115;
const PALM: Vec3 = Vec3::new(0., -0.247, 0.013);
const CYCLE_METRES: f32 = 0.60;
const UPPER_ARM: f32 = 0.244;
const UPPER_LEG: f32 = 0.346;
const LOWER_LEG: f32 = 0.374;
const HIP: Vec3 = Vec3::new(0., 0.72, 0.);
const LEAN: f32 = 0.46;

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
    body: Transform,
    lug: Option<Transform>,
    grip: f32,
}

impl ClerkMotion {
    pub(in crate::assembly_view) fn crate_pose(self) -> Option<Transform> {
        self.sample().lug
    }

    fn sample(self) -> Pose {
        let glide = (TAU * self.walk_metres / CYCLE_METRES).sin().abs();
        let bob = 0.007 * glide * self.stride.clamp(0., 1.);
        let hips = Vec3::new(0., 0.642 + bob, 0.031);
        let carry = Vec3::new(0., 0.819 + bob, -0.277);
        match self.load {
            ClerkLoad::Empty => pose(hips, 0., None, 0.),
            ClerkLoad::Carry => pose(hips, 0., Some(carry), 1.),
            ClerkLoad::Pickup {
                deck,
                reach,
                portion,
            } => contact(hips, carry, deck, reach, portion),
            ClerkLoad::Handoff {
                deck,
                reach,
                portion,
            } => contact(hips, carry, deck, reach, 1. - portion),
        }
    }
}

fn eased(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn pose(hips: Vec3, lean: f32, cargo: Option<Vec3>, grip: f32) -> Pose {
    let rotation = Quat::from_rotation_y(PI) * Quat::from_rotation_x(lean);
    Pose {
        body: Transform::from_translation(hips - rotation * HIP).with_rotation(rotation),
        lug: cargo.map(Transform::from_translation),
        grip,
    }
}

fn contact(hips: Vec3, carry: Vec3, deck: f32, reach: f32, portion: f32) -> Pose {
    // Leave the box on the support while the clerk gets a grip. Where the
    // crate crosses the front of the shelf, lift before withdrawing it.
    const GRASP: f32 = 0.30;
    const LIFT_POINT: f32 = 0.76;
    const RIM_CLEARANCE: f32 = 0.079;
    let slide = 1. - eased((portion - GRASP) / (1. - GRASP));
    let travel = eased(slide / LIFT_POINT);
    let settle = eased((slide - LIFT_POINT) / (1. - LIFT_POINT));
    let grip = eased(portion / GRASP);
    let lean = grip * travel;
    let lift = eased(travel / 0.52);
    let lug = Vec3::new(
        0.,
        carry.y + (deck + RIM_CLEARANCE - carry.y) * lift - RIM_CLEARANCE * settle,
        carry.z + (-reach - carry.z) * travel,
    );

    // Lean about the waist so the shoulders can reach past the bay's edge.
    // The standing feet retain their signed tile and stay planted through the exchange.
    let shoulder_height = 1.19 - HIP.y;
    // At a low sill, keep the knee above the boot while the arms extend downward.
    const MIN_STATION_HIP_HEIGHT: f32 = 0.46;
    let station_hips = Vec3::new(
        0.,
        (lug.y + HANDLE_Y + 0.125 - shoulder_height * LEAN.cos())
            .clamp(MIN_STATION_HIP_HEIGHT, 0.640),
        -(reach - 0.397 - shoulder_height * LEAN.sin()),
    );
    pose(hips.lerp(station_hips, lean), LEAN * lean, Some(lug), grip)
}

/// Marker placed on every legacy procedural `Clerk` torso root (`grocery_clerk::Clerk`) so
/// `CharacterCastPlugin` can hide it in `ArchVizPerspective` and seamlessly project a `v39`
/// Cycles-baked tailored-wardrobe rigged character at the exact live world transform.
#[derive(Component, Clone, Copy, Debug)]
pub struct LegacyClerkBody {
    pub appearance: u64,
    pub interior_use: worldgen::furnishing::InteriorUse,
}

pub(in crate::assembly_view) struct Clerk {
    body: Entity,
    arms: [[Entity; 2]; 2],
    legs: [[Entity; 2]; 2],
}

impl Clerk {
    pub(in crate::assembly_view) fn attach_pooled(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut inhabited::CharacterAssetPool,
        parent: Entity,
        appearance: u64,
    ) -> Self {
        Self::attach_for_pooled(
            commands,
            meshes,
            assets,
            pool,
            parent,
            appearance,
            worldgen::furnishing::InteriorUse::Woodworking,
        )
    }

    pub(in crate::assembly_view) fn attach_for_pooled(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut inhabited::CharacterAssetPool,
        parent: Entity,
        appearance: u64,
        use_: worldgen::furnishing::InteriorUse,
    ) -> Self {
        let handles = pool.get_or_build_porter_parts(appearance, use_, meshes);
        let clerk = Self::attach_with_handles(commands, assets, parent, handles);
        commands.entity(clerk.body).insert(LegacyClerkBody {
            appearance,
            interior_use: use_,
        });
        clerk
    }

    fn attach_with_handles(
        commands: &mut Commands,
        assets: &ViewAssets,
        parent: Entity,
        parts: inhabited::skin::PorterMeshHandles,
    ) -> Self {
        let cloth = assets
            .live
            .as_ref()
            .map_or(&assets.material, |live| &live.linen);
        let mut limb = |root, mesh: Handle<Mesh>, material: &Handle<StandardMaterial>| {
            commands
                .spawn((
                    ChildOf(root),
                    Mesh3d(mesh),
                    MeshMaterial3d(material.clone()),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                ))
                .id()
        };
        let body = limb(parent, parts.torso, cloth);
        limb(body, parts.trim, &assets.material);
        limb(body, parts.head, &assets.material);
        let arms = std::array::from_fn(|_| {
            [
                limb(body, parts.sleeve.clone(), cloth),
                limb(body, parts.forearm.clone(), &assets.material),
            ]
        });
        let legs = std::array::from_fn(|_| {
            [
                limb(body, parts.thigh.clone(), cloth),
                limb(body, parts.shin.clone(), &assets.material),
            ]
        });
        Self { body, arms, legs }
    }

    pub(in crate::assembly_view) fn apply_poses(
        &self,
        motion: ClerkMotion,
        commands: &mut Commands,
        transforms: &mut Query<&mut Transform>,
    ) {
        for (part, pose) in self.poses(motion) {
            if let Ok(mut transform) = transforms.get_mut(part) {
                *transform = pose;
            } else {
                commands.entity(part).insert(pose);
            }
        }
    }

    pub(in crate::assembly_view) fn apply_traveler_poses(
        &self,
        motion: ClerkMotion,
        rolling_grip: Vec3,
        seated: bool,
        commands: &mut Commands,
        transforms: &mut Query<&mut Transform>,
    ) {
        for (part, pose) in self.traveler_poses(motion, rolling_grip, seated) {
            if let Ok(mut transform) = transforms.get_mut(part) {
                *transform = pose;
            } else {
                commands.entity(part).insert(pose);
            }
        }
    }

    pub(in crate::assembly_view) fn poses(&self, motion: ClerkMotion) -> [(Entity, Transform); 9] {
        let pose = motion.sample();
        self.rig(
            pose,
            [arm(pose, -1.), arm(pose, 1.)],
            [
                leg(pose.body, motion, -1., 0.),
                leg(pose.body, motion, 1., 0.5),
            ],
        )
    }

    pub(in crate::assembly_view) fn traveler_poses(
        &self,
        motion: ClerkMotion,
        rolling_grip: Vec3,
        seated: bool,
    ) -> [(Entity, Transform); 9] {
        if seated {
            let pose = pose(Vec3::new(0., 0.56, 0.031), 0., None, 0.);
            let mut arms = [arm(pose, -1.), arm(pose, 1.)];
            for (side, lever) in [-1., 1.].into_iter().zip(&mut arms) {
                *lever = reach_arm(side, local(pose.body, Vec3::new(-0.17 * side, 0.62, -0.27)));
            }
            return self.rig(
                pose,
                arms,
                [
                    foot_pose(pose.body, -1., 0., -0.40),
                    foot_pose(pose.body, 1., 0., -0.40),
                ],
            );
        }
        let pose = motion.sample();
        self.rig(
            pose,
            [
                reach_arm(-1., local(pose.body, rolling_grip)),
                arm(pose, 1.),
            ],
            [
                leg(pose.body, motion, -1., 0.),
                leg(pose.body, motion, 1., 0.5),
            ],
        )
    }

    fn rig(
        &self,
        pose: Pose,
        [[ls, le], [rs, re]]: [[Transform; 2]; 2],
        [[lh, lk], [rh, rk]]: [[Transform; 2]; 2],
    ) -> [(Entity, Transform); 9] {
        let [left_arm, right_arm] = self.arms;
        let [left_leg, right_leg] = self.legs;
        [
            (self.body, pose.body),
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

fn joint(origin: Vec3, endpoint: Vec3, upper: f32, lower: f32, bend: Vec3) -> (Vec3, Vec3) {
    let delta = endpoint - origin;
    let direction = delta.normalize();
    let distance = delta
        .length()
        .clamp((upper - lower).abs() + 0.0001, upper + lower - 0.0001);
    let normal = (bend - direction * bend.dot(direction)).normalize();
    let along = (distance.powi(2) + upper.powi(2) - lower.powi(2)) / (2. * distance);
    let across = (upper.powi(2) - along.powi(2)).max(0.).sqrt();
    (
        origin + direction * along + normal * across,
        origin + direction * distance,
    )
}

fn local(root: Transform, point: Vec3) -> Vec3 {
    root.rotation.inverse() * (point - root.translation)
}

fn limb_pose(origin: Vec3, endpoint: Vec3) -> Transform {
    Transform::from_translation(origin).with_rotation(Quat::from_rotation_arc(
        Vec3::NEG_Y,
        (endpoint - origin).normalize(),
    ))
}

fn arm(pose: Pose, side: f32) -> [Transform; 2] {
    let neutral = Vec3::new(side * 0.241, 0.727, 0.026);
    let target = pose.lug.map_or(neutral, |lug| {
        let grip = lug.transform_point(Vec3::new(-side * HANDLE_X, HANDLE_Y, 0.));
        neutral.lerp(local(pose.body, grip), pose.grip)
    });
    reach_arm(side, target)
}

fn reach_arm(side: f32, target: Vec3) -> [Transform; 2] {
    let shoulder = Vec3::new(side * 0.211, 1.19, 0.);
    let (elbow, wrist) = joint(
        shoulder,
        target,
        UPPER_ARM,
        PALM.length(),
        Vec3::new(side * 0.56, -1., -0.10),
    );
    [
        limb_pose(shoulder, elbow),
        Transform::from_translation(elbow).with_rotation(Quat::from_rotation_arc(
            PALM.normalize(),
            (wrist - elbow).normalize(),
        )),
    ]
}

fn foot(motion: ClerkMotion, offset: f32) -> (f32, f32) {
    let phase = (motion.walk_metres / CYCLE_METRES + offset).rem_euclid(1.);
    let stride = motion.stride.clamp(0., 1.);
    let reach = CYCLE_METRES * 0.25;
    if phase < 0.5 {
        ((reach - phase * CYCLE_METRES) * stride, 0.)
    } else {
        let swing = (phase - 0.5) * TAU;
        (-reach * swing.cos() * stride, 0.065 * swing.sin() * stride)
    }
}

fn leg(body: Transform, motion: ClerkMotion, side: f32, offset: f32) -> [Transform; 2] {
    let (advance, lift) = foot(motion, offset);
    foot_pose(body, side, lift, -0.050 - advance)
}

fn foot_pose(body: Transform, side: f32, lift: f32, z: f32) -> [Transform; 2] {
    let hip = Vec3::new(side * 0.094, HIP.y, 0.);
    let mut goal = Vec3::new(-hip.x, lift, z);
    let bend = body.rotation.inverse() * Vec3::NEG_Z;
    for _ in 0..8 {
        let (knee, ankle) = joint(hip, local(body, goal), UPPER_LEG, LOWER_LEG, bend);
        let shin = limb_pose(knee, ankle);
        goal.y += lift - sole(body, shin);
    }
    let (knee, ankle) = joint(hip, local(body, goal), UPPER_LEG, LOWER_LEG, bend);
    [limb_pose(hip, knee), limb_pose(knee, ankle)]
}

fn sole(body: Transform, shin: Transform) -> f32 {
    const FOOT_RIMS: [(f32, f32, f32); 5] = [
        (-0.371, 0.028, 0.133),
        (-0.330, 0.028, 0.135),
        (-0.277, 0.028, 0.104),
        (-0.374, 0.037, 0.134),
        (-0.353, 0.037, 0.135),
    ];
    let knee = body.transform_point(shin.translation).y;
    let rotation = body.rotation * shin.rotation;
    let yy = (rotation * Vec3::Y).y;
    let yz = (rotation * Vec3::Z).y;
    FOOT_RIMS
        .into_iter()
        .map(|(y, z, radius)| knee + y * yy + z * yz - radius * yz.abs())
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
            panic!("missing grocery clerk mesh positions");
        };
        positions.iter().copied().map(Vec3::from_array)
    }

    fn matches_grade(shin: &Mesh, body: Transform, pose: Transform, lift: f32) {
        let lowest = vertices(shin)
            .map(|point| body.transform_point(pose.transform_point(point)).y)
            .fold(f32::INFINITY, f32::min);
        assert!(
            (lowest - lift).abs() < 0.001,
            "boot lowest at {lowest}, target {lift}"
        );
    }

    fn matches_grip(pose: Pose, forearm: Transform, side: f32) {
        let palm = pose.body.transform_point(forearm.transform_point(PALM));
        let socket = pose
            .lug
            .unwrap()
            .transform_point(Vec3::new(-side * HANDLE_X, HANDLE_Y, 0.));
        assert!(
            palm.distance(socket) < 0.00015,
            "palm {palm:?}, handle {socket:?}"
        );
    }

    #[test]
    fn carrying_and_neutral_stances_fit_a_one_metre_turn() {
        let parts = inhabited::PorterParts::fitted(7);
        for stride in [0., 0.25, 0.50, 0.75, 1.] {
            for sample in 0..32 {
                for load in [ClerkLoad::Empty, ClerkLoad::Carry] {
                    let motion = ClerkMotion {
                        walk_metres: CYCLE_METRES * sample as f32 / 32.,
                        stride,
                        load,
                    };
                    let pose = motion.sample();
                    let within = |point: Vec3| {
                        // Fits any yaw about the signed center, even during a turn.
                        assert!(
                            point.x.hypot(point.z) <= 0.5,
                            "{point:?} exceeds the signed hull"
                        );
                    };
                    for mesh in [&parts.torso, &parts.trim, &parts.head] {
                        vertices(mesh)
                            .map(|p| pose.body.transform_point(p))
                            .for_each(within);
                    }
                    if let Some(lug) = pose.lug {
                        for x in [-0.222, 0.222] {
                            for z in [-0.134, 0.134] {
                                within(lug.transform_point(Vec3::new(x, 0.174, z)));
                            }
                        }
                    }
                    for (side, offset) in [(-1., 0.), (1., 0.5)] {
                        let [sleeve, forearm] = arm(pose, side);
                        let [thigh, shin] = leg(pose.body, motion, side, offset);
                        if pose.lug.is_some() {
                            matches_grip(pose, forearm, side);
                        }
                        matches_grade(&parts.shin, pose.body, shin, foot(motion, offset).1);
                        for (mesh, transform) in [
                            (&parts.sleeve, sleeve),
                            (&parts.forearm, forearm),
                            (&parts.thigh, thigh),
                            (&parts.shin, shin),
                        ] {
                            vertices(mesh)
                                .map(|p| pose.body.transform_point(transform.transform_point(p)))
                                .for_each(within);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn handles_and_sole_contacts_follow_fixture_decks_and_van_sill() {
        let parts = inhabited::PorterParts::fitted(7);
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
                let pose = pickup.sample();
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
                for (side, offset) in [(-1., 0.), (1., 0.5)] {
                    let [_, forearm] = arm(pose, side);
                    if pose.grip == 1. {
                        matches_grip(pose, forearm, side);
                    }
                    let [_, shin] = leg(pose.body, pickup, side, offset);
                    matches_grade(&parts.shin, pose.body, shin, 0.);
                    for point in vertices(&parts.shin) {
                        let p = pose.body.transform_point(shin.transform_point(point));
                        assert!(p.x.abs() <= 0.5 && p.z.abs() <= 0.5, "boot at {p:?}");
                    }
                }
            }
            assert!(
                cleared_rim,
                "lug leaves before lifting clear of deck {deck}"
            );
        }
    }
}
