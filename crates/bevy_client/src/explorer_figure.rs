//! The explorer's metre-scale rig and its movement and interaction poses.
//! The simulation position controls the walk. Restoring or rebasing a world adds no stride.
use super::{Expedition, ExplorerView, IndustryActor, explorer_position};
use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
use worldgen::regional::GROUNDED_NATURE_REGION_GENERATOR_VERSION;
mod fittings;
pub(crate) use fittings::resident_pose;
pub(crate) use skin::{PlayerCc0BoneRest, evaluate_player_cc0_bone_char_rot};

mod operator;
pub(crate) use operator::{CROWN, OCCIPUT, bite_offset, crown_offset};
#[path = "explorer_skin.rs"]
mod skin;
pub(super) use skin::sync as sync_skin;
pub use skin::{
    CC0_PLAYER_HEIGHT_SCALE, EXPLORER_DAYPACK_DIMS, EXPLORER_DAYPACK_Z_OFFSET, ExplorerCc0Player,
    MIN_DARK_GARMENT_ALBEDO_LINEAR, PlayerCc0Pose, ROUTINE_PROP_EASE_DURATION_S,
    ROUTINE_PROP_MIN_SCALE, build_chamfered_daypack_mesh, lift_dark_garment_albedo,
    player_height_m_for_view, player_is_outdoors, player_resident_dna,
    player_wardrobe_spec_for_clothing, routine_prop_cubic_smoothstep_scale,
    should_wear_explorer_daypack, solve_cc0_arm_deltas,
};
pub(crate) mod footing;
#[path = "explorer_walk.rs"]
mod walk;
pub use walk::CC0_PLAYER_HEIGHT_M;

/// Duration (`0.22 s`) of the embodied right/left hand door-handle reach transition.
pub const DOOR_REACH_DURATION_S: f32 = 0.22;

/// Non-blocking `0.22 s` procedural hand-to-door-handle reach triggered on door open/close/lock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorReachMotion {
    pub handle_world: Vec3,
    pub elapsed_s: f32,
    pub duration_s: f32,
}

impl DoorReachMotion {
    pub const fn new(handle_world: Vec3) -> Self {
        Self {
            handle_world,
            elapsed_s: 0.0,
            duration_s: DOOR_REACH_DURATION_S,
        }
    }

    pub fn advance(&mut self, dt: f32) -> bool {
        if dt.is_finite() && dt > 0.0 {
            self.elapsed_s += dt.min(0.25);
        }
        self.elapsed_s >= self.duration_s
    }

    pub fn blend(&self) -> f32 {
        if !self.duration_s.is_finite() || self.duration_s <= 0.0 {
            return 0.0;
        }
        let t = (self.elapsed_s / self.duration_s).clamp(0.0, 1.0);
        (t * std::f32::consts::PI).sin().powi(2)
    }
}

/// Compute physically grounded forward acceleration/sprint pitch lean and inward turn-banking roll
/// (radians) for the explorer's torso.
#[inline]
pub fn compute_torso_lean(
    accel_forward_mps2: f32,
    turn_rate_rad_s: f32,
    speed_mps: f32,
    sprint_01: f32,
) -> (f32, f32) {
    let accel_term = if accel_forward_mps2.is_finite() {
        (accel_forward_mps2 * 0.022).clamp(-0.14, 0.16)
    } else {
        0.0
    };
    let sprint_term = sprint_01.clamp(0.0, 1.0) * 0.13;
    let pitch_lean = (accel_term + sprint_term).clamp(-0.16, 0.26);
    let bank = if turn_rate_rad_s.is_finite() && speed_mps.is_finite() {
        (-turn_rate_rad_s * speed_mps.clamp(0.0, 12.0) * 0.024).clamp(-0.18, 0.18)
    } else {
        0.0
    };
    (pitch_lean, bank)
}

/// Solve 2-bone `(shoulder_rot, elbow_rot)` IK for both hands gripping a car/RV steering wheel
/// (`10-and-2` rim rotated by `steer_rad`) or bicycle handlebars.
pub fn solve_driver_steering_arms(steer_rad: f32, is_bicycle: bool) -> [(Quat, Quat); 2] {
    let steer = if steer_rad.is_finite() {
        steer_rad.clamp(-0.85, 0.85)
    } else {
        0.0
    };
    [-1.0_f32, 1.0].map(|side| {
        let wrist_torso = if is_bicycle {
            let bar_steer = steer.clamp(-0.55, 0.55);
            let stem = Vec3::new(0.0, 0.98, 0.36);
            let grip_off = Quat::from_rotation_y(-bar_steer) * Vec3::new(side * 0.22, 0.0, 0.02);
            stem + grip_off
        } else {
            // Inclined steering wheel centered in front of the seated driver torso.
            let wheel_center = Vec3::new(0.0, 0.95, 0.33);
            let wheel_tilt = Quat::from_rotation_x(-0.42);
            let rim_angle = side * 1.10 + steer;
            let rim_local = Vec3::new(rim_angle.sin() * 0.155, rim_angle.cos() * 0.155, 0.0);
            wheel_center + wheel_tilt * rim_local
        };
        let shoulder_anchor = Vec3::new(side * 0.204, 1.201, 0.0);
        shelf_reach::arm_on_side(wrist_torso - shoulder_anchor, side)
    })
}

type Rgb = [u8; 3];
const PARKA: Rgb = [190, 108, 52];
const SEAM: Rgb = [126, 68, 40];
const DENIM: Rgb = [68, 86, 96];
const BOOT: Rgb = [82, 68, 64];
const SOLE: Rgb = [68, 68, 66];
const CANVAS: Rgb = [92, 111, 90];
const TRIM: Rgb = [177, 157, 114];
const SKIN: Rgb = [182, 128, 92];
const HAIR: Rgb = [76, 64, 60];

#[derive(Default)]
struct Surface {
    pos: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
}

impl Surface {
    fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, color: Rgb) {
        let normal = (b - a).cross(c - a).normalize_or(Vec3::Y);
        let [r, g, b8] = color;
        let base_lin = Color::srgb_u8(r, g, b8).to_linear().to_f32_array();
        let is_skin = color == SKIN;
        for v in [a, b, c] {
            // Cylindrical / triplanar world-meter UV mapping so woven fabric PBR maps project cleanly.
            let uv = if normal.y.abs() > 0.75 {
                [v.x * 4.5 + 0.5, v.z * 4.5 + 0.5]
            } else {
                let az = v.z.atan2(v.x) / std::f32::consts::TAU + 0.5;
                [az * 3.0, v.y * 4.5]
            };
            // Subtle playable-distance seam/fold & facial/neck micro-shading tonal variation.
            let fold = 0.032 * (v.y * 34.0 + v.x * 22.0).sin() * (v.z * 19.0).cos();
            let hemi = 0.96 + 0.05 * normal.y.clamp(-1.0, 1.0);
            let neck_ao = if is_skin && (0.0..=0.085).contains(&v.y) {
                0.91
            } else {
                1.0
            };
            let k = ((1.0 + fold) * hemi * neck_ao).clamp(0.84, 1.07);
            self.pos.push(v.to_array());
            self.normals.push(normal.to_array());
            self.uvs.push(uv);
            self.colors.push([
                (base_lin[0] * k).clamp(0.048, 1.0),
                (base_lin[1] * k).clamp(0.048, 1.0),
                (base_lin[2] * k).clamp(0.048, 1.0),
                1.0,
            ]);
        }
    }

    /// Stack clipped elliptical cross-sections. Each row is height, half-width,
    /// half-depth and forward offset, allowing the toe, chin and visor to project.
    fn form(&mut self, x: f32, z: f32, rows: &[[f32; 4]], bevel: f32, color: Rgb) {
        let outline = [
            (0., 1.),
            (bevel, bevel),
            (1., 0.),
            (bevel, -bevel),
            (0., -1.),
            (-bevel, -bevel),
            (-1., 0.),
            (-bevel, bevel),
        ];
        let ring = |[y, w, d, shift]: [f32; 4]| {
            outline.map(|(u, v)| Vec3::new(x + u * w, y, z + shift + v * d))
        };
        let mut lower = ring(rows[0]);
        for i in 1..7 {
            self.tri(lower[0], lower[i + 1], lower[i], color);
        }
        for &row in &rows[1..] {
            let upper = ring(row);
            for i in 0..8 {
                let j = (i + 1) % 8;
                self.tri(lower[i], lower[j], upper[j], color);
                self.tri(lower[i], upper[j], upper[i], color);
            }
            lower = upper;
        }
        for i in 1..7 {
            self.tri(lower[0], lower[i], lower[i + 1], color);
        }
    }

    fn mesh(self) -> Mesh {
        let mut m = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        let _ = crate::character_cast::ensure_character_tangents(&mut m);
        m
    }
}

// The torso is in foot-local coordinates. Limbs below use their own joint-local pivots.
fn body() -> Surface {
    let mut s = Surface::default();
    s.form(
        0.,
        0.,
        &[
            [0.69, 0.16, 0.11, 0.],
            [0.78, 0.174, 0.12, 0.],
            [0.88, 0.166, 0.124, 0.],
        ],
        0.8,
        DENIM,
    );
    s.form(
        0.,
        0.,
        &[
            [0.78, 0.185, 0.14, 0.],
            [0.84, 0.190, 0.144, 0.],
            [0.915, 0.182, 0.135, 0.],
            [0.99, 0.175, 0.127, 0.],
            [1.16, 0.196, 0.143, 0.012],
            [1.245, 0.207, 0.115, 0.],
            [1.28, 0.112, 0.086, 0.],
        ],
        0.78,
        PARKA,
    );
    // Storm flap, the bellows pockets and the wool collar have distinct profiles.
    s.form(
        0.016,
        0.124,
        &[
            [0.84, 0.012, 0.018, 0.],
            [1.17, 0.014, 0.018, 0.016],
            [1.22, 0.014, 0.014, -0.005],
        ],
        0.84,
        SEAM,
    );
    for side in [-1., 1.] {
        s.form(
            side * 0.122,
            0.087,
            &[
                [0.856, 0.047, 0.04, 0.],
                [0.944, 0.053, 0.048, 0.],
                [0.966, 0.05, 0.045, 0.],
            ],
            0.86,
            SEAM,
        );
        s.form(
            side * 0.122,
            0.095,
            &[
                [0.937, 0.054, 0.044, 0.],
                [0.959, 0.054, 0.048, 0.],
                [0.973, 0.048, 0.038, 0.],
            ],
            0.88,
            PARKA,
        );
    }
    s.form(
        0.,
        0.,
        &[
            [1.235, 0.122, 0.091, 0.],
            [1.285, 0.115, 0.092, 0.],
            [1.31, 0.081, 0.081, 0.],
        ],
        0.77,
        [52, 76, 72],
    );
    // Day pack, contrasting flap and a rolled map in its side pocket.
    s.form(
        0.,
        -0.14,
        &[
            [0.887, 0.11, 0.058, 0.],
            [0.928, 0.145, 0.097, -0.011],
            [1.142, 0.143, 0.094, -0.018],
            [1.207, 0.114, 0.069, -0.009],
        ],
        0.83,
        CANVAS,
    );
    s.form(
        0.,
        -0.208,
        &[
            [1.083, 0.133, 0.029, 0.],
            [1.125, 0.146, 0.039, -0.003],
            [1.174, 0.134, 0.041, 0.009],
        ],
        0.84,
        [127, 139, 105],
    );
    s.form(
        -0.127,
        -0.161,
        &[
            [0.949, 0.027, 0.029, 0.],
            [1.157, 0.026, 0.026, 0.],
            [1.166, 0.022, 0.024, 0.],
        ],
        0.7,
        TRIM,
    );
    for side in [-1., 1.] {
        s.form(
            side * 0.113,
            0.089,
            &[
                [1.004, 0.018, 0.021, 0.01],
                [1.164, 0.022, 0.027, 0.036],
                [1.236, 0.023, 0.021, 0.],
                [1.266, 0.021, 0.014, -0.052],
            ],
            0.75,
            CANVAS,
        );
    }
    s
}

fn head() -> Surface {
    let mut s = Surface::default();
    s.form(
        0.,
        0.,
        &[[0., 0.066, 0.068, 0.], [0.08, 0.067, 0.063, 0.008]],
        0.72,
        SKIN,
    );
    s.form(
        0.,
        0.,
        &[
            [0.041, 0.059, 0.065, 0.028],
            [0.084, 0.088, 0.092, 0.022],
            [0.157, 0.106, 0.111, 0.007],
            [0.23, 0.099, 0.105, -0.001],
            [0.257, 0.076, 0.076, 0.],
        ],
        0.74,
        SKIN,
    );
    s.form(
        0.,
        0.108,
        &[
            [0.118, 0.022, 0.02, 0.],
            [0.146, 0.025, 0.041, 0.],
            [0.166, 0.019, 0.022, 0.],
        ],
        0.7,
        SKIN,
    );
    s.form(
        0.,
        -0.066,
        &[
            [0.082, 0.073, 0.041, 0.],
            [0.157, 0.101, 0.057, 0.],
            [0.216, 0.104, 0.061, 0.],
        ],
        0.77,
        HAIR,
    );
    for side in [-1., 1.] {
        s.form(
            side * 0.099,
            -0.002,
            &[
                [0.108, 0.015, 0.019, 0.],
                [0.152, 0.019, 0.023, 0.],
                [0.168, 0.015, 0.017, 0.],
            ],
            0.73,
            SKIN,
        );
    }
    s.form(
        0.,
        0.,
        &[
            [0.183, 0.115, 0.12, 0.],
            [0.204, 0.12, 0.124, 0.],
            [0.211, 0.117, 0.123, 0.],
        ],
        0.78,
        [74, 80, 66],
    );
    s.form(
        0.,
        0.095,
        &[
            [0.186, 0.112, 0.087, 0.],
            [0.201, 0.114, 0.099, 0.],
            [0.209, 0.105, 0.092, 0.],
        ],
        0.79,
        TRIM,
    );
    s.form(
        0.,
        0.,
        &[
            [0.2, 0.115, 0.121, 0.],
            [0.253, 0.109, 0.112, -0.008],
            [0.286, 0.077, 0.081, -0.008],
        ],
        0.74,
        [155, 151, 113],
    );
    s
}

fn sleeve() -> Surface {
    let mut s = Surface::default();
    s.form(
        0.,
        0.,
        &[
            [-0.256, 0.064, 0.069, 0.],
            [-0.145, 0.075, 0.073, 0.],
            [0., 0.079, 0.088, 0.],
            [0.041, 0.048, 0.053, 0.],
        ],
        0.77,
        PARKA,
    );
    s
}
fn forearm() -> Surface {
    let mut s = Surface::default();
    s.form(
        0.,
        0.,
        &[
            [-0.214, 0.049, 0.050, 0.],
            [-0.185, 0.057, 0.056, 0.],
            [-0.02, 0.062, 0.067, 0.],
            [0.018, 0.059, 0.064, 0.],
        ],
        0.75,
        PARKA,
    );
    s.form(
        0.,
        0.,
        &[
            [-0.228, 0.046, 0.046, 0.],
            [-0.208, 0.050, 0.050, 0.],
            [-0.188, 0.053, 0.053, 0.],
        ],
        0.74,
        SEAM,
    );
    s.form(
        0.,
        0.,
        &[
            [-0.315, 0.032, 0.034, 0.015],
            [-0.281, 0.043, 0.048, 0.01],
            [-0.223, 0.042, 0.043, 0.],
        ],
        0.72,
        SKIN,
    );
    s
}
fn thigh() -> Surface {
    let mut s = Surface::default();
    s.form(
        0.,
        0.,
        &[
            [-0.356, 0.071, 0.069, 0.],
            [-0.202, 0.083, 0.093, 0.],
            [-0.044, 0.095, 0.105, 0.],
            [0.023, 0.084, 0.089, 0.],
        ],
        0.78,
        DENIM,
    );
    s
}
fn shin(articulated_boots: bool) -> Surface {
    let mut s = Surface::default();
    s.form(
        0.,
        0.,
        &[
            [-0.26, 0.065, 0.064, 0.],
            [-0.113, 0.073, 0.082, -0.01],
            [0.016, 0.071, 0.075, 0.],
        ],
        0.76,
        DENIM,
    );
    if !articulated_boots {
        boot_geometry(&mut s);
    }
    s
}

fn boot_geometry(s: &mut Surface) {
    s.form(
        0.,
        0.,
        &[
            [-0.383, 0.081, 0.13, 0.038],
            [-0.334, 0.081, 0.137, 0.044],
            [-0.299, 0.071, 0.099, 0.02],
            [-0.218, 0.064, 0.078, 0.],
        ],
        0.81,
        BOOT,
    );
    s.form(
        0.,
        0.,
        &[
            [-0.39, 0.083, 0.139, 0.041],
            [-0.371, 0.086, 0.142, 0.041],
            [-0.354, 0.083, 0.138, 0.041],
        ],
        0.82,
        SOLE,
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum RoutinePropKind {
    CoffeeMug,
    CoffeeMugLeft,
    MokaPot,
    Skillet,
    PrepHam,
    PrepBacon,
    PrepGrilledToast,
    PrepOrangeJuice,
    PrepSimpleSalad,
    PrepFriedMushrooms,
    PrepSandwich,
    Spatula,
    BreakfastPlate,
    PlateHam,
    PlateBacon,
    PlateGrilledToast,
    PlateOrangeJuice,
    PlateSimpleSalad,
    PlateFriedMushrooms,
    PlateSandwich,
    Fork,
    OpenBook,
    Handheld,
    Toothbrush,
    Clipboard,
    Pen,
    GroceryBag,
    Microphone,
    Dumbbell,
    LeftDumbbell,
    Headphones,
    ShowerMist,
}

/// Target canonical CC0 v3 `LOD0` (`72j`) bone joint for each `RoutinePropKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Cc0PropSocketJoint {
    LHand,
    RHand,
    Head,
    Spine1,
}

/// Marker attached once a `RoutineProp` entity has been re-parented onto its canonical CC0 bone.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct Cc0PropResocketed;

/// Canonical CC0 bone socket metadata for non-hand `RoutineProp`s (`Headphones`, `ShowerMist`).
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct Cc0RoutinePropSocket {
    pub(crate) joint: Cc0PropSocketJoint,
    pub(crate) cc0_translation: Vec3,
    pub(crate) cc0_rotation: Quat,
}

/// Anatomical palm center offsets in CC0 `L_Hand` and `R_Hand` local coordinates
/// (`+Y` runs `0.105 m` from wrist to middle knuckle, `±X` runs inward into the palm).
const CC0_PALM_L: Vec3 = Vec3::new(0.018, 0.068, 0.006);
const CC0_PALM_R: Vec3 = Vec3::new(-0.018, 0.068, 0.006);

/// Resolve canonical CC0 `(socket_joint, local_palm_or_socket_pos, body_yaw_leveled_offset, local_rot)`
/// for every `RoutinePropKind` on the unified CC0 v3 `LOD0` (`72j`) player skeleton.
pub(crate) fn routine_prop_cc0_socket(
    kind: RoutinePropKind,
) -> (Cc0PropSocketJoint, Vec3, Vec3, Quat) {
    match kind {
        RoutinePropKind::CoffeeMug => (
            Cc0PropSocketJoint::RHand,
            CC0_PALM_R,
            Vec3::ZERO,
            Quat::IDENTITY,
        ),
        RoutinePropKind::CoffeeMugLeft => (
            Cc0PropSocketJoint::LHand,
            CC0_PALM_L,
            Vec3::ZERO,
            Quat::IDENTITY,
        ),
        RoutinePropKind::MokaPot => (
            Cc0PropSocketJoint::RHand,
            CC0_PALM_R,
            Vec3::new(0.0, 0.0, 0.10),
            Quat::from_rotation_y(std::f32::consts::PI),
        ),
        RoutinePropKind::Skillet
        | RoutinePropKind::PrepHam
        | RoutinePropKind::PrepBacon
        | RoutinePropKind::PrepGrilledToast
        | RoutinePropKind::PrepOrangeJuice
        | RoutinePropKind::PrepSimpleSalad
        | RoutinePropKind::PrepFriedMushrooms
        | RoutinePropKind::PrepSandwich => (
            Cc0PropSocketJoint::LHand,
            CC0_PALM_L,
            Vec3::new(-0.20, 0.0, 0.0),
            Quat::IDENTITY,
        ),
        RoutinePropKind::Spatula => (
            Cc0PropSocketJoint::RHand,
            CC0_PALM_R,
            Vec3::ZERO,
            Quat::from_rotation_y(0.45) * Quat::from_rotation_x(0.32),
        ),
        RoutinePropKind::BreakfastPlate
        | RoutinePropKind::PlateHam
        | RoutinePropKind::PlateBacon
        | RoutinePropKind::PlateGrilledToast
        | RoutinePropKind::PlateOrangeJuice
        | RoutinePropKind::PlateSimpleSalad
        | RoutinePropKind::PlateFriedMushrooms
        | RoutinePropKind::PlateSandwich => (
            Cc0PropSocketJoint::LHand,
            CC0_PALM_L,
            Vec3::new(-0.18, 0.0, 0.0),
            Quat::IDENTITY,
        ),
        RoutinePropKind::Fork => (
            Cc0PropSocketJoint::RHand,
            CC0_PALM_R,
            Vec3::ZERO,
            Quat::from_rotation_y(0.55) * Quat::from_rotation_x(0.12),
        ),
        RoutinePropKind::OpenBook => (
            Cc0PropSocketJoint::RHand,
            CC0_PALM_R,
            Vec3::new(0.22, 0.0, 0.0),
            Quat::from_rotation_x(-0.52),
        ),
        RoutinePropKind::Handheld => (
            Cc0PropSocketJoint::RHand,
            CC0_PALM_R,
            Vec3::new(0.21, 0.0, 0.0),
            Quat::from_rotation_x(-0.62),
        ),
        RoutinePropKind::Toothbrush => (
            Cc0PropSocketJoint::RHand,
            CC0_PALM_R,
            Vec3::ZERO,
            Quat::from_rotation_y(1.15),
        ),
        RoutinePropKind::Clipboard => (
            Cc0PropSocketJoint::LHand,
            CC0_PALM_L,
            Vec3::new(-0.14, 0.0, 0.0),
            Quat::from_rotation_x(-0.48) * Quat::from_rotation_y(-0.24),
        ),
        RoutinePropKind::Pen => (
            Cc0PropSocketJoint::RHand,
            CC0_PALM_R,
            Vec3::new(0.04, 0.0, 0.0),
            Quat::from_rotation_x(0.85) * Quat::from_rotation_z(-0.55),
        ),
        RoutinePropKind::GroceryBag => (
            Cc0PropSocketJoint::LHand,
            CC0_PALM_L,
            Vec3::new(0.08, 0.0, 0.0),
            Quat::IDENTITY,
        ),
        RoutinePropKind::Microphone => (
            Cc0PropSocketJoint::RHand,
            CC0_PALM_R,
            Vec3::ZERO,
            Quat::from_rotation_x(-0.55) * Quat::from_rotation_z(-0.28),
        ),
        RoutinePropKind::Dumbbell => (
            Cc0PropSocketJoint::RHand,
            CC0_PALM_R,
            Vec3::ZERO,
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
        ),
        RoutinePropKind::LeftDumbbell => (
            Cc0PropSocketJoint::LHand,
            CC0_PALM_L,
            Vec3::ZERO,
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
        ),
        RoutinePropKind::Headphones => (
            Cc0PropSocketJoint::Head,
            Vec3::new(0.0, 0.018, -0.012),
            Vec3::ZERO,
            Quat::IDENTITY,
        ),
        RoutinePropKind::ShowerMist => (
            Cc0PropSocketJoint::Spine1,
            Vec3::new(0.0, 0.05, 0.0),
            Vec3::ZERO,
            Quat::IDENTITY,
        ),
    }
}

/// Resolve articulated `(finger_curl, thumb_grip)` for a hand holding `prop` (`None` keeps relaxed
/// curled bare fingers so hands never flatten into starfish poses).
pub(crate) fn finger_grip_for_prop(prop: Option<RoutinePropKind>) -> (f32, f32) {
    match prop {
        None | Some(RoutinePropKind::Headphones | RoutinePropKind::ShowerMist) => (0.32, 0.45),
        Some(
            RoutinePropKind::CoffeeMug
            | RoutinePropKind::CoffeeMugLeft
            | RoutinePropKind::MokaPot
            | RoutinePropKind::Skillet
            | RoutinePropKind::PrepHam
            | RoutinePropKind::PrepBacon
            | RoutinePropKind::PrepGrilledToast
            | RoutinePropKind::PrepFriedMushrooms
            | RoutinePropKind::Spatula
            | RoutinePropKind::GroceryBag
            | RoutinePropKind::Microphone
            | RoutinePropKind::Dumbbell
            | RoutinePropKind::LeftDumbbell,
        ) => (0.84, 0.68),
        Some(RoutinePropKind::Fork | RoutinePropKind::Toothbrush | RoutinePropKind::Pen) => {
            (0.76, 0.64)
        }
        Some(
            RoutinePropKind::BreakfastPlate
            | RoutinePropKind::PlateHam
            | RoutinePropKind::PlateBacon
            | RoutinePropKind::PlateGrilledToast
            | RoutinePropKind::PlateOrangeJuice
            | RoutinePropKind::PlateSimpleSalad
            | RoutinePropKind::PlateFriedMushrooms
            | RoutinePropKind::PlateSandwich
            | RoutinePropKind::PrepOrangeJuice
            | RoutinePropKind::PrepSimpleSalad
            | RoutinePropKind::PrepSandwich
            | RoutinePropKind::OpenBook
            | RoutinePropKind::Handheld
            | RoutinePropKind::Clipboard,
        ) => (0.58, 0.55),
    }
}

#[derive(Component, Clone, Copy)]
pub(crate) struct RoutineProp(pub(super) RoutinePropKind);

/// Deterministic `0.22 s` cubic smoothstep scale-in/out state (`0.001 -> 1.0`, `0` pop-in) for `Q-018`.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct RoutinePropEase {
    pub progress_01: f32,
    pub active: bool,
}

#[derive(Component, Clone, Copy)]
pub(crate) struct PropAnchor {
    /// `-1.0` for left elbow, `1.0` for right elbow.
    pub(crate) side: f32,
    /// When `true`, cancels shoulder + elbow rotation so plates/mugs/pans stay gravity-level.
    pub(crate) level_world_up: bool,
    /// Local tilt applied after leveling (or directly when `level_world_up == false`).
    pub(crate) extra: Quat,
    /// Local offset along forearm toward palm (headless/legacy fallback).
    pub(crate) palm: Vec3,
    /// Canonical CC0 target joint (`LHand` or `RHand`).
    pub(crate) cc0_joint: Cc0PropSocketJoint,
    /// Anatomical palm center offset in CC0 `L_Hand`/`R_Hand` local space.
    pub(crate) cc0_palm: Vec3,
    /// World-leveled offset in `body_yaw` frame centering asymmetric props in front of torso.
    pub(crate) cc0_leveled_offset: Vec3,
    /// Local tilt on the CC0 socket.
    pub(crate) cc0_extra: Quat,
    pub(crate) kind: RoutinePropKind,
}

#[derive(Component, Clone, Copy)]
pub(super) struct SteamWisp {
    phase: f32,
    base: Vec3,
    rise: f32,
    radius: f32,
}

pub(super) fn prep_prop_for_breakfast_variant(
    v: sandbox_world::routines::atomic::BreakfastVariant,
) -> RoutinePropKind {
    use sandbox_world::routines::atomic::BreakfastVariant;
    match v {
        BreakfastVariant::Ham => RoutinePropKind::PrepHam,
        BreakfastVariant::Bacon => RoutinePropKind::PrepBacon,
        BreakfastVariant::GrilledToast => RoutinePropKind::PrepGrilledToast,
        BreakfastVariant::FriedEgg => RoutinePropKind::Skillet,
        BreakfastVariant::FreshOrangeJuice => RoutinePropKind::PrepOrangeJuice,
        BreakfastVariant::SimpleSalad => RoutinePropKind::PrepSimpleSalad,
        BreakfastVariant::FriedMushrooms => RoutinePropKind::PrepFriedMushrooms,
        BreakfastVariant::ConvenienceSandwich => RoutinePropKind::PrepSandwich,
    }
}

pub(super) fn plate_prop_for_breakfast_variant(
    v: sandbox_world::routines::atomic::BreakfastVariant,
) -> RoutinePropKind {
    use sandbox_world::routines::atomic::BreakfastVariant;
    match v {
        BreakfastVariant::Ham => RoutinePropKind::PlateHam,
        BreakfastVariant::Bacon => RoutinePropKind::PlateBacon,
        BreakfastVariant::GrilledToast => RoutinePropKind::PlateGrilledToast,
        BreakfastVariant::FriedEgg => RoutinePropKind::BreakfastPlate,
        BreakfastVariant::FreshOrangeJuice => RoutinePropKind::PlateOrangeJuice,
        BreakfastVariant::SimpleSalad => RoutinePropKind::PlateSimpleSalad,
        BreakfastVariant::FriedMushrooms => RoutinePropKind::PlateFriedMushrooms,
        BreakfastVariant::ConvenienceSandwich => RoutinePropKind::PlateSandwich,
    }
}

/// Wave 6 player fixture action animations (`ClinicTreatment`, `LaundryWash`, `BankPostal`,
/// `LibraryStudy`, `WardrobeChange`, `CleanRestroom`, `RepairUtility`) mapped directly from
/// `PlayerFixtureActionKind` & `agents::atomic_code` (`36..=49`) without adding `AtomicKind` variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Wave6PlayerFixturePose {
    ClinicTreatment,
    LaundryWash,
    BankPostal,
    LibraryStudy,
    WardrobeChange,
    CleanRestroom,
    RepairUtility,
}

/// Resolve an active Wave 6 player fixture animation pose from `AgentStore::current_atomic_of`
/// or `Sandbox::player_active_fixture_action()` using `world.active_protagonist_id()`.
pub(crate) fn resolve_player_wave6_fixture_pose(
    world: &sandbox_world::Sandbox,
) -> Option<Wave6PlayerFixturePose> {
    use sandbox_world::{PlayerFixtureActionKind, agents::atomic_code as ac};
    let protagonist_id = world.active_protagonist_id();
    let store_code = world.agent_store().current_atomic_of(protagonist_id);
    let from_code = match store_code {
        ac::SEEK_MEDICAL | ac::TREAT_PATIENT => Some(Wave6PlayerFixturePose::ClinicTreatment),
        ac::DO_LAUNDRY => Some(Wave6PlayerFixturePose::LaundryWash),
        ac::CIVIC_ERRAND => Some(Wave6PlayerFixturePose::BankPostal),
        ac::VISIT_LIBRARY | ac::ATTEND_SCHOOL => Some(Wave6PlayerFixturePose::LibraryStudy),
        ac::CLEAN_RESTROOM => Some(Wave6PlayerFixturePose::CleanRestroom),
        ac::REPAIR_UTILITY => Some(Wave6PlayerFixturePose::RepairUtility),
        _ => None,
    };
    if from_code.is_some() {
        return from_code;
    }
    match world.player_active_fixture_action()? {
        PlayerFixtureActionKind::ClinicTreatment => Some(Wave6PlayerFixturePose::ClinicTreatment),
        PlayerFixtureActionKind::LaundryWash => Some(Wave6PlayerFixturePose::LaundryWash),
        PlayerFixtureActionKind::HotelReception | PlayerFixtureActionKind::BankPostal => {
            Some(Wave6PlayerFixturePose::BankPostal)
        }
        PlayerFixtureActionKind::LibraryStudy => Some(Wave6PlayerFixturePose::LibraryStudy),
        PlayerFixtureActionKind::WardrobeChange => Some(Wave6PlayerFixturePose::WardrobeChange),
        PlayerFixtureActionKind::CleanRestroom => Some(Wave6PlayerFixturePose::CleanRestroom),
        PlayerFixtureActionKind::RepairUtility => Some(Wave6PlayerFixturePose::RepairUtility),
        _ => None,
    }
}

/// Pure, unit-testable summary `(ActorPosture, [left_prop, right_prop], hips_dy, torso_pitch)`
/// for each Wave 6 player fixture animation pose.
pub(crate) fn evaluate_wave6_player_fixture_pose(
    pose: Wave6PlayerFixturePose,
    phase_s: f32,
) -> (
    sandbox_world::site_cast_sim::ActorPosture,
    [Option<RoutinePropKind>; 2],
    f32,
    f32,
) {
    use sandbox_world::site_cast_sim::ActorPosture;
    match pose {
        Wave6PlayerFixturePose::ClinicTreatment => (
            ActorPosture::TreatPatient,
            [Some(RoutinePropKind::Clipboard), None],
            0.0,
            0.06,
        ),
        Wave6PlayerFixturePose::LaundryWash => (
            ActorPosture::WorkTending,
            [None, None],
            -0.02 + (phase_s * 4.4).sin() * 0.008,
            0.14,
        ),
        Wave6PlayerFixturePose::BankPostal => (
            ActorPosture::WorkTending,
            [Some(RoutinePropKind::Clipboard), Some(RoutinePropKind::Pen)],
            0.0,
            0.05,
        ),
        Wave6PlayerFixturePose::LibraryStudy => (
            ActorPosture::SitReading,
            [None, Some(RoutinePropKind::OpenBook)],
            0.0,
            0.08,
        ),
        Wave6PlayerFixturePose::WardrobeChange => {
            (ActorPosture::RestStretch, [None, None], 0.0, 0.03)
        }
        Wave6PlayerFixturePose::CleanRestroom => {
            (ActorPosture::CleanSweep, [None, None], -0.02, 0.15)
        }
        Wave6PlayerFixturePose::RepairUtility => {
            (ActorPosture::RepairUtility, [None, None], -0.22, 0.16)
        }
    }
}

/// Resolve the live player's active `(AtomicKind, is_wash_hands)` across `AgentStore::current_atomic`,
/// `agent_routine(active_protagonist_id)`, and `player_active_fixture_action()` so ordinary interactive
/// fixture play drives the exact same poses, `ShowerMist` VFX, and props as scripted showcases.
pub(crate) fn resolve_player_live_atomic_and_wash(
    world: &sandbox_world::Sandbox,
) -> (Option<sandbox_world::routines::atomic::AtomicKind>, bool) {
    use sandbox_world::{
        PlayerFixtureActionKind, agents::atomic_code as ac, ai::utility::LeisureActivity,
        routines::atomic::AtomicKind,
    };
    let protagonist_id = world.active_protagonist_id();
    let store_code = world.agent_store().current_atomic_of(protagonist_id);
    if store_code != ac::NONE {
        let is_wash = store_code == ac::WASH_HANDS;
        let w6_kind = match store_code {
            ac::SEEK_MEDICAL | ac::TREAT_PATIENT => Some(AtomicKind::TreatInjury),
            ac::SEEK_WARMTH => Some(AtomicKind::WarmUp),
            ac::RELIEVE_STRESS => Some(AtomicKind::RecreationBreak),
            ac::DO_LAUNDRY
            | ac::CIVIC_ERRAND
            | ac::CLEAN_RESTROOM
            | ac::REPAIR_UTILITY
            | ac::RESTOCK_SHELF
            | ac::DISPATCH_FREIGHT => Some(AtomicKind::WorkShift),
            ac::BUY_APPAREL => Some(AtomicKind::LeisureActivity(LeisureActivity::Shopping)),
            ac::ATTEND_SCHOOL | ac::VISIT_LIBRARY => {
                Some(AtomicKind::LeisureActivity(LeisureActivity::Reading))
            }
            ac::COOK_STOVE => Some(AtomicKind::PrepareBreakfast),
            _ => None,
        };
        return (
            w6_kind.or_else(|| crate::home_activity::atomic_code_to_kind(store_code)),
            is_wash,
        );
    }
    if let Some(kind) = world
        .agent_routine(protagonist_id)
        .and_then(|r| r.active_atomic.as_ref().map(|a| a.kind))
    {
        return (Some(kind), false);
    }
    if let Some(fixture_kind) = world.player_active_fixture_action() {
        let kind = match fixture_kind {
            PlayerFixtureActionKind::ClinicTreatment => AtomicKind::TreatInjury,
            PlayerFixtureActionKind::LaundryWash
            | PlayerFixtureActionKind::BankPostal
            | PlayerFixtureActionKind::CleanRestroom
            | PlayerFixtureActionKind::RepairUtility => AtomicKind::WorkShift,
            PlayerFixtureActionKind::LibraryStudy => {
                AtomicKind::LeisureActivity(LeisureActivity::Reading)
            }
            PlayerFixtureActionKind::WardrobeChange => AtomicKind::ChangeClothes,
            other => crate::home_activity::player_fixture_kind_to_atomic(other),
        };
        return (Some(kind), fixture_kind == PlayerFixtureActionKind::Vanity);
    }
    (None, false)
}

pub(super) fn active_routine_props_with_variant(
    world: &sandbox_world::Sandbox,
    last_breakfast: Option<sandbox_world::routines::atomic::BreakfastVariant>,
) -> [Option<RoutinePropKind>; 4] {
    use sandbox_world::{
        ai::utility::LeisureActivity,
        routines::atomic::{AtomicKind, BreakfastVariant, MediaChannel},
    };
    if crate::assembly_view::station_pose(world).is_some()
        || crate::assembly_view::eating_for(world, world.active_protagonist_id()).is_some()
    {
        return [None; 4];
    }
    let protagonist_id = world.active_protagonist_id();
    let mut left = None;
    let mut right = None;
    let mut head = None;
    let mut fx = None;
    if let Some(r) = world.agent_routine(protagonist_id) {
        match r.media.channel {
            MediaChannel::Reading(_) => right = Some(RoutinePropKind::OpenBook),
            MediaChannel::HandheldGame(_) => right = Some(RoutinePropKind::Handheld),
            MediaChannel::Headphones(_) => head = Some(RoutinePropKind::Headphones),
            MediaChannel::None | MediaChannel::Television(_) | MediaChannel::Radio(_) => {}
        }
    }
    let wave6_pose = resolve_player_wave6_fixture_pose(world);
    if let Some(w6) = wave6_pose {
        let (_, [wl, wr], _, _) = evaluate_wave6_player_fixture_pose(w6, 0.0);
        left = wl;
        right = wr;
    } else {
        let (live_atomic, is_wash_hands) = resolve_player_live_atomic_and_wash(world);
        if let Some(active_kind) = live_atomic {
            match active_kind {
                AtomicKind::MakeCoffeeElectric
                | AtomicKind::DrinkTea
                | AtomicKind::DrinkWater
                | AtomicKind::RecreationBreak => {
                    right = Some(RoutinePropKind::CoffeeMug);
                }
                AtomicKind::MakeCoffeeMokaPot => {
                    left = Some(RoutinePropKind::CoffeeMugLeft);
                    right = Some(RoutinePropKind::MokaPot);
                }
                AtomicKind::PrepareBreakfast => {
                    left = Some(RoutinePropKind::Skillet);
                    right = Some(RoutinePropKind::Spatula);
                }
                AtomicKind::PrepareBreakfastVariant(v) => {
                    left = Some(prep_prop_for_breakfast_variant(v));
                    right = matches!(
                        v,
                        BreakfastVariant::Ham
                            | BreakfastVariant::Bacon
                            | BreakfastVariant::GrilledToast
                            | BreakfastVariant::FriedEgg
                            | BreakfastVariant::FriedMushrooms
                    )
                    .then_some(RoutinePropKind::Spatula);
                }
                AtomicKind::EatMeal | AtomicKind::LunchBreak => {
                    left = Some(last_breakfast.map_or(
                        RoutinePropKind::BreakfastPlate,
                        plate_prop_for_breakfast_variant,
                    ));
                    right = Some(RoutinePropKind::Fork);
                }
                AtomicKind::BrushTeeth if !is_wash_hands => {
                    right = Some(RoutinePropKind::Toothbrush);
                }
                AtomicKind::TakeShower => {
                    fx = Some(RoutinePropKind::ShowerMist);
                }
                AtomicKind::ClockIn | AtomicKind::WorkShift | AtomicKind::ClockOut => {
                    left = Some(RoutinePropKind::Clipboard);
                    right = Some(RoutinePropKind::Pen);
                }
                AtomicKind::LeisureActivity(act) => match act {
                    LeisureActivity::Reading => right = Some(RoutinePropKind::OpenBook),
                    LeisureActivity::Gaming => right = Some(RoutinePropKind::Handheld),
                    LeisureActivity::Karaoke => right = Some(RoutinePropKind::Microphone),
                    LeisureActivity::Gyms | LeisureActivity::Sports => {
                        left = Some(RoutinePropKind::LeftDumbbell);
                        right = Some(RoutinePropKind::Dumbbell);
                    }
                    LeisureActivity::Restaurants => {
                        left = Some(RoutinePropKind::BreakfastPlate);
                        right = Some(RoutinePropKind::Fork);
                    }
                    // Shopping bags materialize strictly after a paid transaction places items in
                    // `world.inventory()` (see below), never ahead of checkout out of thin air.
                    LeisureActivity::Shopping => {}
                    LeisureActivity::Partying => {
                        right = Some(RoutinePropKind::CoffeeMug);
                    }
                },
                _ => {}
            }
        }
    }
    // Physically hold a kraft grocery bag only after purchasing/picking up inventory items,
    // never during personal-care/labor actions, while in sleepwear, or once back indoors at home.
    let routine = world.agent_routine(protagonist_id);
    let hide_bag = matches!(
        wave6_pose,
        Some(
            Wave6PlayerFixturePose::LaundryWash
                | Wave6PlayerFixturePose::WardrobeChange
                | Wave6PlayerFixturePose::CleanRestroom
                | Wave6PlayerFixturePose::RepairUtility
        )
    ) || routine.is_some_and(|r| {
        r.clothing == sandbox_world::routines::atomic::ClothingState::Sleepwear
            || r.active_atomic.as_ref().is_some_and(|a| {
                matches!(
                    a.kind,
                    AtomicKind::Sleep
                        | AtomicKind::WakeUp
                        | AtomicKind::TakeShower
                        | AtomicKind::UseToilet
                        | AtomicKind::BrushTeeth
                        | AtomicKind::WashHands
                        | AtomicKind::WashGarment
                        | AtomicKind::ChangeClothes
                        | AtomicKind::EatMeal
                        | AtomicKind::LunchBreak
                        | AtomicKind::PrepareBreakfast
                        | AtomicKind::PrepareBreakfastVariant(_)
                        | AtomicKind::MakeCoffeeMokaPot
                        | AtomicKind::DrinkTea
                )
            })
    }) || world.active_building_plan().is_some_and(|b| {
        matches!(
            b.kind,
            worldgen::BuildingKind::House | worldgen::BuildingKind::Apartment
        )
    }) || world.active_non_grid_building().is_some_and(|b| {
        matches!(
            b.role(),
            worldgen::regional::NonGridBuildingRole::ResidentialHouse
                | worldgen::regional::NonGridBuildingRole::ApartmentBlock
        )
    });
    if left.is_none() && !hide_bag && !world.inventory().is_empty() {
        left = Some(RoutinePropKind::GroceryBag);
    }
    [left, right, head, fx]
}

#[allow(dead_code)]
pub(super) fn active_routine_props(world: &sandbox_world::Sandbox) -> [Option<RoutinePropKind>; 4] {
    active_routine_props_with_variant(world, None)
}

fn spawn_steam_wisps(
    parent: &mut ChildSpawnerCommands,
    wisp_mesh: &Handle<Mesh>,
    wisp_mat: &Handle<StandardMaterial>,
    base: Vec3,
    count: usize,
    rise: f32,
    radius: f32,
) {
    for i in 0..count {
        let phase = i as f32 / count as f32;
        parent.spawn((
            SteamWisp {
                phase,
                base,
                rise,
                radius,
            },
            Mesh3d(wisp_mesh.clone()),
            MeshMaterial3d(wisp_mat.clone()),
            Transform::from_translation(base).with_scale(Vec3::splat(0.01)),
            bevy::light::NotShadowCaster,
        ));
    }
}

fn crossed_vapor_quad(half_size: f32) -> Mesh {
    use bevy::{
        asset::RenderAssetUsages,
        mesh::{Indices, PrimitiveTopology},
    };
    let mut pos = Vec::with_capacity(8);
    let mut nrm = Vec::with_capacity(8);
    let mut uv = Vec::with_capacity(8);
    let mut idx = Vec::with_capacity(12);
    for angle in [0.0_f32, std::f32::consts::FRAC_PI_2] {
        let s = angle.sin() * half_size;
        let c = angle.cos() * half_size;
        let base = pos.len() as u32;
        pos.extend([
            [-c, -half_size, -s],
            [c, -half_size, s],
            [c, half_size, s],
            [-c, half_size, -s],
        ]);
        nrm.extend([[0.0, 1.0, 0.0]; 4]);
        uv.extend([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
        idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(idx))
}

fn spawn_routine_props(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    skin_assets: Option<&AssetServer>,
    trunk: Entity,
    head: Entity,
    left_elbow: Entity,
    right_elbow: Entity,
) {
    let mat = |materials: &mut Assets<StandardMaterial>, rgb: [u8; 3], rough: f32, met: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb_u8(rgb[0], rgb[1], rgb[2]),
            perceptual_roughness: rough,
            metallic: met,
            ..default()
        })
    };
    let screen_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.28, 0.92, 0.96),
        emissive: LinearRgba::new(0.75, 2.5, 2.9, 1.0),
        perceptual_roughness: 0.22,
        ..default()
    });
    let vapor_tex =
        skin_assets.map(|server| server.load::<Image>("kits/surfaces/kettle-vapour-Diffuse.ktx2"));
    let steam_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.96, 0.98, 1.0, 0.16),
        base_color_texture: vapor_tex.clone(),
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        unlit: true,
        ..default()
    });
    let shower_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.86, 0.94, 0.99, 0.14),
        base_color_texture: vapor_tex,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        unlit: true,
        ..default()
    });
    // Crossed translucent vapor cards avoid hard opaque-looking white spheres.
    let wisp_m = meshes.add(crossed_vapor_quad(0.055));

    let glazed = |materials: &mut Assets<StandardMaterial>, rgb: [u8; 3], rough: f32, cc: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb_u8(rgb[0], rgb[1], rgb[2]),
            perceptual_roughness: rough,
            reflectance: 0.52,
            clearcoat: cc,
            clearcoat_perceptual_roughness: 0.14,
            ..default()
        })
    };
    let cream = glazed(materials, [238, 229, 210], 0.28, 0.65);
    let mug_rim = glazed(materials, [196, 152, 108], 0.32, 0.55);
    let coffee = glazed(materials, [56, 34, 20], 0.14, 0.75);
    let crema = mat(materials, [154, 108, 64], 0.25, 0.0);
    let alu = mat(materials, [206, 214, 222], 0.20, 0.88);
    let cast_iron = mat(materials, [42, 44, 48], 0.48, 0.58);
    let bakelite = glazed(materials, [32, 34, 38], 0.36, 0.35);
    let white = glazed(materials, [246, 244, 238], 0.24, 0.68);
    let rim_blue = glazed(materials, [96, 134, 158], 0.26, 0.62);
    let yolk_mat = glazed(materials, [248, 186, 36], 0.18, 0.55);
    let toast_mat = mat(materials, [204, 142, 70], 0.84, 0.0);
    let crust_mat = mat(materials, [138, 86, 42], 0.88, 0.0);
    let bacon_mat = glazed(materials, [168, 62, 48], 0.36, 0.32);
    let salad_mat = mat(materials, [92, 166, 72], 0.72, 0.0);
    let oj_mat = glazed(materials, [245, 162, 32], 0.15, 0.70);
    let wood = mat(materials, [168, 122, 76], 0.74, 0.0);
    let kraft = mat(materials, [186, 146, 98], 0.88, 0.0);
    let apple_red = glazed(materials, [202, 52, 46], 0.26, 0.62);
    let cover_mat = mat(materials, [48, 94, 118], 0.68, 0.0);
    let paper_mat = mat(materials, [242, 236, 220], 0.88, 0.0);
    let ink_mat = mat(materials, [72, 76, 84], 0.85, 0.0);
    let ribbon_mat = mat(materials, [196, 56, 52], 0.70, 0.0);
    let charcoal = mat(materials, [42, 46, 54], 0.42, 0.16);
    let btn_a = mat(materials, [232, 92, 78], 0.35, 0.0);
    let btn_b = mat(materials, [88, 206, 138], 0.35, 0.0);
    let mint = mat(materials, [72, 200, 172], 0.30, 0.0);
    let bristle_blue = mat(materials, [78, 154, 228], 0.65, 0.0);
    let navy = mat(materials, [42, 66, 126], 0.38, 0.1);
    let accent_hp = mat(materials, [228, 158, 60], 0.32, 0.48);

    let mut spawn_anchored =
        |kind: RoutinePropKind,
         parent_elbow: Entity,
         side: f32,
         palm: Vec3,
         level_world_up: bool,
         extra: Quat,
         build: &mut dyn FnMut(&mut ChildSpawnerCommands)| {
            let (cc0_joint, cc0_palm, cc0_leveled_offset, cc0_extra) =
                routine_prop_cc0_socket(kind);
            commands
                .spawn((
                    RoutineProp(kind),
                    RoutinePropEase::default(),
                    PropAnchor {
                        side,
                        level_world_up,
                        extra,
                        palm,
                        cc0_joint,
                        cc0_palm,
                        cc0_leveled_offset,
                        cc0_extra,
                        kind,
                    },
                    Transform::from_translation(palm)
                        .with_rotation(extra)
                        .with_scale(Vec3::splat(ROUTINE_PROP_MIN_SCALE)),
                    Visibility::Hidden,
                    ChildOf(parent_elbow),
                ))
                .with_children(build);
        };

    let mug_m = meshes.add(Cylinder::new(0.048, 0.105));
    let mug_rim_m = meshes.add(Cylinder::new(0.051, 0.012));
    let espresso_m = meshes.add(Cylinder::new(0.041, 0.010));
    let crema_m = meshes.add(Cylinder::new(0.031, 0.012));
    let mug_ear = meshes.add(Cuboid::new(0.014, 0.056, 0.028));
    let build_mug = |p: &mut ChildSpawnerCommands| {
        p.spawn((
            Mesh3d(mug_m.clone()),
            MeshMaterial3d(cream.clone()),
            Transform::from_xyz(0.0, 0.02, 0.0),
            bevy::light::NotShadowCaster,
        ));
        p.spawn((
            Mesh3d(mug_rim_m.clone()),
            MeshMaterial3d(mug_rim.clone()),
            Transform::from_xyz(0.0, 0.070, 0.0),
            bevy::light::NotShadowCaster,
        ));
        p.spawn((
            Mesh3d(espresso_m.clone()),
            MeshMaterial3d(coffee.clone()),
            Transform::from_xyz(0.0, 0.072, 0.0),
            bevy::light::NotShadowCaster,
        ));
        p.spawn((
            Mesh3d(crema_m.clone()),
            MeshMaterial3d(crema.clone()),
            Transform::from_xyz(0.0, 0.073, 0.0),
            bevy::light::NotShadowCaster,
        ));
        p.spawn((
            Mesh3d(mug_ear.clone()),
            MeshMaterial3d(cream.clone()),
            Transform::from_xyz(0.0, 0.022, -0.052),
            bevy::light::NotShadowCaster,
        ));
        spawn_steam_wisps(
            p,
            &wisp_m,
            &steam_mat,
            Vec3::new(0.0, 0.09, 0.0),
            3,
            0.18,
            0.020,
        );
    };
    let palm_r = Vec3::new(0.0, -0.258, 0.018);
    let palm_l = Vec3::new(0.0, -0.258, 0.018);

    // Coffee mugs (gravity-leveled so espresso & steam always point straight up!)
    spawn_anchored(
        RoutinePropKind::CoffeeMug,
        right_elbow,
        1.0,
        palm_r,
        true,
        Quat::IDENTITY,
        &mut |p| build_mug(p),
    );
    spawn_anchored(
        RoutinePropKind::CoffeeMugLeft,
        left_elbow,
        -1.0,
        palm_l,
        true,
        Quat::IDENTITY,
        &mut |p| build_mug(p),
    );

    // Classic Bialetti-style aluminum stovetop moka pot (right hand, gravity-leveled w/ pour tilt)
    let moka_base = meshes.add(Cylinder::new(0.062, 0.082));
    let moka_waist = meshes.add(Cylinder::new(0.044, 0.026));
    let moka_top = meshes.add(Cylinder::new(0.060, 0.092));
    let moka_lid = meshes.add(Cylinder::new(0.050, 0.022));
    let moka_knob = meshes.add(Cylinder::new(0.016, 0.024));
    let moka_spout = meshes.add(Cuboid::new(0.022, 0.036, 0.048));
    let moka_handle = meshes.add(Cuboid::new(0.022, 0.115, 0.056));
    spawn_anchored(
        RoutinePropKind::MokaPot,
        right_elbow,
        1.0,
        palm_r,
        true,
        Quat::IDENTITY,
        &mut |p| {
            p.spawn((
                Mesh3d(moka_base.clone()),
                MeshMaterial3d(alu.clone()),
                Transform::from_xyz(0.0, -0.02, 0.05),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(moka_waist.clone()),
                MeshMaterial3d(alu.clone()),
                Transform::from_xyz(0.0, 0.032, 0.05),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(moka_top.clone()),
                MeshMaterial3d(alu.clone()),
                Transform::from_xyz(0.0, 0.088, 0.05),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(moka_lid.clone()),
                MeshMaterial3d(alu.clone()),
                Transform::from_xyz(0.0, 0.142, 0.05),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(moka_knob.clone()),
                MeshMaterial3d(bakelite.clone()),
                Transform::from_xyz(0.0, 0.162, 0.05),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(moka_spout.clone()),
                MeshMaterial3d(alu.clone()),
                Transform::from_xyz(-0.045, 0.115, 0.05).with_rotation(Quat::from_rotation_z(0.55)),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(moka_handle.clone()),
                MeshMaterial3d(bakelite.clone()),
                Transform::from_xyz(0.056, 0.070, 0.05),
                bevy::light::NotShadowCaster,
            ));
            spawn_steam_wisps(
                p,
                &wisp_m,
                &steam_mat,
                Vec3::new(-0.04, 0.16, 0.05),
                3,
                0.22,
                0.024,
            );
        },
    );

    // Cast-iron skillet w/ sizzling egg, crispy bacon & rising steam (left hand, gravity-leveled!)
    let pan_m = meshes.add(Cylinder::new(0.145, 0.032));
    let pan_inner = meshes.add(Cylinder::new(0.130, 0.008));
    let pan_handle = meshes.add(Cuboid::new(0.028, 0.018, 0.175));
    let egg_w_m = meshes.add(Cylinder::new(0.052, 0.012));
    let yolk_m = meshes.add(Sphere::new(0.026));
    let bacon_m = meshes.add(Cuboid::new(0.105, 0.010, 0.026));
    spawn_anchored(
        RoutinePropKind::Skillet,
        left_elbow,
        -1.0,
        palm_l,
        true,
        Quat::IDENTITY,
        &mut |p| {
            p.spawn((
                Mesh3d(pan_m.clone()),
                MeshMaterial3d(cast_iron.clone()),
                Transform::from_xyz(0.11, 0.01, 0.13),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(pan_inner.clone()),
                MeshMaterial3d(bakelite.clone()),
                Transform::from_xyz(0.11, 0.024, 0.13),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(pan_handle.clone()),
                MeshMaterial3d(cast_iron.clone()),
                Transform::from_xyz(0.02, 0.018, 0.01).with_rotation(Quat::from_rotation_y(0.55)),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(egg_w_m.clone()),
                MeshMaterial3d(white.clone()),
                Transform::from_xyz(0.07, 0.032, 0.15),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(yolk_m.clone()),
                MeshMaterial3d(yolk_mat.clone()),
                Transform::from_xyz(0.07, 0.044, 0.15),
                bevy::light::NotShadowCaster,
            ));
            for (dz, rot_y) in [(-0.04, 0.25_f32), (-0.005, 0.18)] {
                p.spawn((
                    Mesh3d(bacon_m.clone()),
                    MeshMaterial3d(bacon_mat.clone()),
                    Transform::from_xyz(0.15, 0.033, 0.11 + dz)
                        .with_rotation(Quat::from_rotation_y(rot_y)),
                    bevy::light::NotShadowCaster,
                ));
            }
            spawn_steam_wisps(
                p,
                &wisp_m,
                &steam_mat,
                Vec3::new(0.11, 0.06, 0.13),
                4,
                0.26,
                0.032,
            );
        },
    );

    // Wooden cooking spatula (right hand, stirs above skillet)
    let spat_stick = meshes.add(Cuboid::new(0.018, 0.012, 0.19));
    let spat_blade = meshes.add(Cuboid::new(0.058, 0.008, 0.072));
    spawn_anchored(
        RoutinePropKind::Spatula,
        right_elbow,
        1.0,
        palm_r,
        true,
        Quat::from_rotation_y(-0.45) * Quat::from_rotation_x(0.32),
        &mut |p| {
            p.spawn((
                Mesh3d(spat_stick.clone()),
                MeshMaterial3d(wood.clone()),
                Transform::from_xyz(0.0, 0.01, 0.07),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(spat_blade.clone()),
                MeshMaterial3d(cast_iron.clone()),
                Transform::from_xyz(0.0, 0.004, 0.185),
                bevy::light::NotShadowCaster,
            ));
        },
    );

    // Porcelain breakfast/lunch plate (LEFT hand, strictly gravity-level so food faces upward!)
    let plate_m = meshes.add(Cylinder::new(0.155, 0.016));
    let plate_rim_m = meshes.add(Cylinder::new(0.162, 0.008));
    let toast_m = meshes.add(Cuboid::new(0.092, 0.020, 0.086));
    let crust_m = meshes.add(Cuboid::new(0.098, 0.016, 0.092));
    let salad_m = meshes.add(Sphere::new(0.042));
    let oj_glass = meshes.add(Cylinder::new(0.028, 0.078));
    let ham_mat = mat(materials, [212, 118, 120], 0.42, 0.0);
    let mushroom_mat = mat(materials, [142, 108, 78], 0.72, 0.0);
    let butter_mat = mat(materials, [246, 224, 112], 0.36, 0.0);
    let glass_mat = mat(materials, [216, 236, 244], 0.14, 0.05);
    let ham_slab = meshes.add(Cylinder::new(0.076, 0.022));
    let mush_cap = meshes.add(Sphere::new(0.024));
    let pitcher_m = meshes.add(Cylinder::new(0.055, 0.145));
    let citrus_dome = meshes.add(Sphere::new(0.042));
    let bowl_m = meshes.add(Cylinder::new(0.115, 0.068));
    let board_m = meshes.add(Cuboid::new(0.21, 0.016, 0.16));
    let sandwich_bread = meshes.add(Cuboid::new(0.088, 0.016, 0.086));
    let sandwich_fill = meshes.add(Cuboid::new(0.082, 0.014, 0.080));
    let tomato_m = meshes.add(Sphere::new(0.018));

    // Additional 7 BreakfastVariant prep vessels (FriedEgg uses Skillet below)
    for (kind, idx) in [
        (RoutinePropKind::PrepHam, 0usize),
        (RoutinePropKind::PrepBacon, 1),
        (RoutinePropKind::PrepGrilledToast, 2),
        (RoutinePropKind::PrepFriedMushrooms, 3),
    ] {
        spawn_anchored(
            kind,
            left_elbow,
            -1.0,
            palm_l,
            true,
            Quat::IDENTITY,
            &mut |p| {
                p.spawn((
                    Mesh3d(pan_m.clone()),
                    MeshMaterial3d(cast_iron.clone()),
                    Transform::from_xyz(0.11, 0.01, 0.13),
                    bevy::light::NotShadowCaster,
                ));
                p.spawn((
                    Mesh3d(pan_inner.clone()),
                    MeshMaterial3d(bakelite.clone()),
                    Transform::from_xyz(0.11, 0.024, 0.13),
                    bevy::light::NotShadowCaster,
                ));
                p.spawn((
                    Mesh3d(pan_handle.clone()),
                    MeshMaterial3d(cast_iron.clone()),
                    Transform::from_xyz(0.02, 0.018, 0.01)
                        .with_rotation(Quat::from_rotation_y(0.55)),
                    bevy::light::NotShadowCaster,
                ));
                match idx {
                    0 => {
                        p.spawn((
                            Mesh3d(ham_slab.clone()),
                            MeshMaterial3d(ham_mat.clone()),
                            Transform::from_xyz(0.11, 0.036, 0.13),
                            bevy::light::NotShadowCaster,
                        ));
                    }
                    1 => {
                        for dz in [-0.045_f32, 0.0, 0.045] {
                            p.spawn((
                                Mesh3d(bacon_m.clone()),
                                MeshMaterial3d(bacon_mat.clone()),
                                Transform::from_xyz(0.11, 0.033, 0.13 + dz)
                                    .with_rotation(Quat::from_rotation_y(0.22)),
                                bevy::light::NotShadowCaster,
                            ));
                        }
                    }
                    2 => {
                        for dx in [-0.042_f32, 0.042] {
                            p.spawn((
                                Mesh3d(crust_m.clone()),
                                MeshMaterial3d(crust_mat.clone()),
                                Transform::from_xyz(0.11 + dx, 0.034, 0.13),
                                bevy::light::NotShadowCaster,
                            ));
                            p.spawn((
                                Mesh3d(toast_m.clone()),
                                MeshMaterial3d(toast_mat.clone()),
                                Transform::from_xyz(0.11 + dx, 0.039, 0.13),
                                bevy::light::NotShadowCaster,
                            ));
                        }
                        p.spawn((
                            Mesh3d(sandwich_fill.clone()),
                            MeshMaterial3d(butter_mat.clone()),
                            Transform::from_xyz(0.07, 0.048, 0.13).with_scale(Vec3::splat(0.32)),
                            bevy::light::NotShadowCaster,
                        ));
                    }
                    _ => {
                        for (dx, dz) in [
                            (-0.04, -0.03),
                            (0.04, -0.02),
                            (-0.02, 0.04),
                            (0.04, 0.04),
                            (0.0, 0.0),
                        ] {
                            p.spawn((
                                Mesh3d(mush_cap.clone()),
                                MeshMaterial3d(mushroom_mat.clone()),
                                Transform::from_xyz(0.11 + dx, 0.036, 0.13 + dz)
                                    .with_scale(Vec3::new(1.1, 0.7, 1.1)),
                                bevy::light::NotShadowCaster,
                            ));
                        }
                    }
                }
                spawn_steam_wisps(
                    p,
                    &wisp_m,
                    &steam_mat,
                    Vec3::new(0.11, 0.06, 0.13),
                    3,
                    0.24,
                    0.028,
                );
            },
        );
    }
    spawn_anchored(
        RoutinePropKind::PrepOrangeJuice,
        left_elbow,
        -1.0,
        palm_l,
        true,
        Quat::IDENTITY,
        &mut |p| {
            p.spawn((
                Mesh3d(pitcher_m.clone()),
                MeshMaterial3d(glass_mat.clone()),
                Transform::from_xyz(0.10, 0.07, 0.11),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(oj_glass.clone()),
                MeshMaterial3d(oj_mat.clone()),
                Transform::from_xyz(0.10, 0.055, 0.11).with_scale(Vec3::new(1.6, 1.1, 1.6)),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(citrus_dome.clone()),
                MeshMaterial3d(oj_mat.clone()),
                Transform::from_xyz(0.10, 0.15, 0.11),
                bevy::light::NotShadowCaster,
            ));
        },
    );
    spawn_anchored(
        RoutinePropKind::PrepSimpleSalad,
        left_elbow,
        -1.0,
        palm_l,
        true,
        Quat::IDENTITY,
        &mut |p| {
            p.spawn((
                Mesh3d(bowl_m.clone()),
                MeshMaterial3d(wood.clone()),
                Transform::from_xyz(0.10, 0.035, 0.11),
                bevy::light::NotShadowCaster,
            ));
            for (dx, dz, mat_h) in [
                (-0.03, -0.02, salad_mat.clone()),
                (0.03, 0.02, salad_mat.clone()),
                (0.0, -0.03, apple_red.clone()),
                (-0.02, 0.03, apple_red.clone()),
            ] {
                p.spawn((
                    Mesh3d(salad_m.clone()),
                    MeshMaterial3d(mat_h),
                    Transform::from_xyz(0.10 + dx, 0.068, 0.11 + dz)
                        .with_scale(Vec3::new(1.0, 0.65, 1.0)),
                    bevy::light::NotShadowCaster,
                ));
            }
        },
    );
    spawn_anchored(
        RoutinePropKind::PrepSandwich,
        left_elbow,
        -1.0,
        palm_l,
        true,
        Quat::IDENTITY,
        &mut |p| {
            p.spawn((
                Mesh3d(board_m.clone()),
                MeshMaterial3d(wood.clone()),
                Transform::from_xyz(0.10, 0.012, 0.11),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(sandwich_bread.clone()),
                MeshMaterial3d(toast_mat.clone()),
                Transform::from_xyz(0.10, 0.028, 0.11),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(sandwich_fill.clone()),
                MeshMaterial3d(salad_mat.clone()),
                Transform::from_xyz(0.10, 0.042, 0.11),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(sandwich_fill.clone()),
                MeshMaterial3d(ham_mat.clone()),
                Transform::from_xyz(0.10, 0.055, 0.11),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(sandwich_bread.clone()),
                MeshMaterial3d(toast_mat.clone()),
                Transform::from_xyz(0.10, 0.069, 0.11),
                bevy::light::NotShadowCaster,
            ));
        },
    );

    // Plated variants for the other 7 BreakfastVariants (FriedEgg uses BreakfastPlate below)
    for (kind, idx) in [
        (RoutinePropKind::PlateHam, 0usize),
        (RoutinePropKind::PlateBacon, 1),
        (RoutinePropKind::PlateGrilledToast, 2),
        (RoutinePropKind::PlateOrangeJuice, 3),
        (RoutinePropKind::PlateSimpleSalad, 4),
        (RoutinePropKind::PlateFriedMushrooms, 5),
        (RoutinePropKind::PlateSandwich, 6),
    ] {
        spawn_anchored(
            kind,
            left_elbow,
            -1.0,
            palm_l,
            true,
            Quat::IDENTITY,
            &mut |p| {
                let cx = 0.10;
                let cz = 0.10;
                p.spawn((
                    Mesh3d(plate_rim_m.clone()),
                    MeshMaterial3d(rim_blue.clone()),
                    Transform::from_xyz(cx, 0.008, cz),
                    bevy::light::NotShadowCaster,
                ));
                p.spawn((
                    Mesh3d(plate_m.clone()),
                    MeshMaterial3d(white.clone()),
                    Transform::from_xyz(cx, 0.012, cz),
                    bevy::light::NotShadowCaster,
                ));
                match idx {
                    0 => {
                        p.spawn((
                            Mesh3d(ham_slab.clone()),
                            MeshMaterial3d(ham_mat.clone()),
                            Transform::from_xyz(cx, 0.030, cz),
                            bevy::light::NotShadowCaster,
                        ));
                    }
                    1 => {
                        for dz in [-0.04_f32, 0.0, 0.04] {
                            p.spawn((
                                Mesh3d(bacon_m.clone()),
                                MeshMaterial3d(bacon_mat.clone()),
                                Transform::from_xyz(cx, 0.026, cz + dz),
                                bevy::light::NotShadowCaster,
                            ));
                        }
                    }
                    2 => {
                        p.spawn((
                            Mesh3d(crust_m.clone()),
                            MeshMaterial3d(crust_mat.clone()),
                            Transform::from_xyz(cx, 0.025, cz),
                            bevy::light::NotShadowCaster,
                        ));
                        p.spawn((
                            Mesh3d(toast_m.clone()),
                            MeshMaterial3d(toast_mat.clone()),
                            Transform::from_xyz(cx, 0.030, cz),
                            bevy::light::NotShadowCaster,
                        ));
                    }
                    3 => {
                        p.spawn((
                            Mesh3d(oj_glass.clone()),
                            MeshMaterial3d(oj_mat.clone()),
                            Transform::from_xyz(cx, 0.056, cz),
                            bevy::light::NotShadowCaster,
                        ));
                    }
                    4 => {
                        p.spawn((
                            Mesh3d(salad_m.clone()),
                            MeshMaterial3d(salad_mat.clone()),
                            Transform::from_xyz(cx, 0.034, cz).with_scale(Vec3::new(1.4, 0.7, 1.4)),
                            bevy::light::NotShadowCaster,
                        ));
                        p.spawn((
                            Mesh3d(tomato_m.clone()),
                            MeshMaterial3d(apple_red.clone()),
                            Transform::from_xyz(cx + 0.03, 0.048, cz - 0.02),
                            bevy::light::NotShadowCaster,
                        ));
                    }
                    5 => {
                        for (dx, dz) in [(-0.04, -0.03), (0.04, -0.02), (0.0, 0.04)] {
                            p.spawn((
                                Mesh3d(mush_cap.clone()),
                                MeshMaterial3d(mushroom_mat.clone()),
                                Transform::from_xyz(cx + dx, 0.030, cz + dz),
                                bevy::light::NotShadowCaster,
                            ));
                        }
                    }
                    _ => {
                        p.spawn((
                            Mesh3d(sandwich_bread.clone()),
                            MeshMaterial3d(toast_mat.clone()),
                            Transform::from_xyz(cx, 0.026, cz),
                            bevy::light::NotShadowCaster,
                        ));
                        p.spawn((
                            Mesh3d(sandwich_fill.clone()),
                            MeshMaterial3d(ham_mat.clone()),
                            Transform::from_xyz(cx, 0.039, cz),
                            bevy::light::NotShadowCaster,
                        ));
                        p.spawn((
                            Mesh3d(sandwich_bread.clone()),
                            MeshMaterial3d(toast_mat.clone()),
                            Transform::from_xyz(cx, 0.052, cz),
                            bevy::light::NotShadowCaster,
                        ));
                    }
                }
            },
        );
    }
    spawn_anchored(
        RoutinePropKind::BreakfastPlate,
        left_elbow,
        -1.0,
        palm_l,
        true,
        Quat::IDENTITY,
        &mut |p| {
            let cx = 0.10;
            let cz = 0.10;
            p.spawn((
                Mesh3d(plate_rim_m.clone()),
                MeshMaterial3d(rim_blue.clone()),
                Transform::from_xyz(cx, 0.008, cz),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(plate_m.clone()),
                MeshMaterial3d(white.clone()),
                Transform::from_xyz(cx, 0.012, cz),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(egg_w_m.clone()),
                MeshMaterial3d(white.clone()),
                Transform::from_xyz(cx - 0.045, 0.024, cz + 0.03),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(yolk_m.clone()),
                MeshMaterial3d(yolk_mat.clone()),
                Transform::from_xyz(cx - 0.045, 0.036, cz + 0.03),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(crust_m.clone()),
                MeshMaterial3d(crust_mat.clone()),
                Transform::from_xyz(cx + 0.048, 0.025, cz - 0.03)
                    .with_rotation(Quat::from_rotation_y(0.42)),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(toast_m.clone()),
                MeshMaterial3d(toast_mat.clone()),
                Transform::from_xyz(cx + 0.048, 0.029, cz - 0.03)
                    .with_rotation(Quat::from_rotation_y(0.42)),
                bevy::light::NotShadowCaster,
            ));
            for dz in [0.068_f32, 0.034] {
                p.spawn((
                    Mesh3d(bacon_m.clone()),
                    MeshMaterial3d(bacon_mat.clone()),
                    Transform::from_xyz(cx + 0.028, 0.026, cz + dz)
                        .with_rotation(Quat::from_rotation_y(-0.26)),
                    bevy::light::NotShadowCaster,
                ));
            }
            p.spawn((
                Mesh3d(salad_m.clone()),
                MeshMaterial3d(salad_mat.clone()),
                Transform::from_xyz(cx - 0.058, 0.028, cz - 0.052)
                    .with_scale(Vec3::new(1.15, 0.55, 0.95)),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(oj_glass.clone()),
                MeshMaterial3d(oj_mat.clone()),
                Transform::from_xyz(cx + 0.092, 0.056, cz + 0.02),
                bevy::light::NotShadowCaster,
            ));
            spawn_steam_wisps(
                p,
                &wisp_m,
                &steam_mat,
                Vec3::new(cx, 0.06, cz),
                2,
                0.15,
                0.018,
            );
        },
    );

    // Brushed steel fork with tiny bite (RIGHT hand for multi-phase eating animation!)
    let fork_handle = meshes.add(Cuboid::new(0.012, 0.008, 0.145));
    let fork_head = meshes.add(Cuboid::new(0.028, 0.008, 0.042));
    let bite_m = meshes.add(Sphere::new(0.016));
    spawn_anchored(
        RoutinePropKind::Fork,
        right_elbow,
        1.0,
        palm_r,
        true,
        Quat::from_rotation_y(-0.55) * Quat::from_rotation_x(0.12),
        &mut |p| {
            p.spawn((
                Mesh3d(fork_handle.clone()),
                MeshMaterial3d(alu.clone()),
                Transform::from_xyz(0.0, 0.006, 0.055),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(fork_head.clone()),
                MeshMaterial3d(alu.clone()),
                Transform::from_xyz(0.0, 0.008, 0.140),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(bite_m.clone()),
                MeshMaterial3d(yolk_mat.clone()),
                Transform::from_xyz(0.0, 0.018, 0.145),
                bevy::light::NotShadowCaster,
            ));
        },
    );

    // Open book with angled splayed ivory pages, cover, ruled lines & red bookmark
    let page_m = meshes.add(Cuboid::new(0.135, 0.016, 0.19));
    let cover_half = meshes.add(Cuboid::new(0.144, 0.008, 0.202));
    let line_m = meshes.add(Cuboid::new(0.095, 0.004, 0.010));
    let ribbon_m = meshes.add(Cuboid::new(0.010, 0.006, 0.215));
    spawn_anchored(
        RoutinePropKind::OpenBook,
        right_elbow,
        1.0,
        palm_r,
        true,
        Quat::from_rotation_x(-0.52),
        &mut |p| {
            let cx = -0.11;
            for side in [-1.0_f32, 1.0] {
                let tilt = Quat::from_rotation_z(-side * 0.28);
                p.spawn((
                    Mesh3d(cover_half.clone()),
                    MeshMaterial3d(cover_mat.clone()),
                    Transform::from_xyz(cx + side * 0.068, 0.004, 0.06).with_rotation(tilt),
                    bevy::light::NotShadowCaster,
                ));
                p.spawn((
                    Mesh3d(page_m.clone()),
                    MeshMaterial3d(paper_mat.clone()),
                    Transform::from_xyz(cx + side * 0.064, 0.015, 0.06).with_rotation(tilt),
                    bevy::light::NotShadowCaster,
                ));
                for row in [-0.05_f32, 0.0, 0.05] {
                    p.spawn((
                        Mesh3d(line_m.clone()),
                        MeshMaterial3d(ink_mat.clone()),
                        Transform::from_xyz(cx + side * 0.064, 0.024, 0.06 + row)
                            .with_rotation(tilt),
                        bevy::light::NotShadowCaster,
                    ));
                }
            }
            p.spawn((
                Mesh3d(ribbon_m.clone()),
                MeshMaterial3d(ribbon_mat.clone()),
                Transform::from_xyz(cx, 0.012, 0.075),
                bevy::light::NotShadowCaster,
            ));
        },
    );

    // Ergonomic gaming handheld w/ grips, D-pad, ABXY buttons & glowing cyan screen
    let hh_body = meshes.add(Cuboid::new(0.24, 0.026, 0.112));
    let hh_scr = meshes.add(Cuboid::new(0.145, 0.008, 0.084));
    let hh_btn = meshes.add(Cylinder::new(0.010, 0.010));
    spawn_anchored(
        RoutinePropKind::Handheld,
        right_elbow,
        1.0,
        palm_r,
        true,
        Quat::from_rotation_x(-0.62),
        &mut |p| {
            let cx = -0.105;
            p.spawn((
                Mesh3d(hh_body.clone()),
                MeshMaterial3d(charcoal.clone()),
                Transform::from_xyz(cx, 0.01, 0.07),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(hh_scr.clone()),
                MeshMaterial3d(screen_mat.clone()),
                Transform::from_xyz(cx, 0.025, 0.07),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(hh_btn.clone()),
                MeshMaterial3d(btn_a.clone()),
                Transform::from_xyz(cx + 0.095, 0.026, 0.058),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(hh_btn.clone()),
                MeshMaterial3d(btn_b.clone()),
                Transform::from_xyz(cx + 0.084, 0.026, 0.082),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(hh_btn.clone()),
                MeshMaterial3d(alu.clone()),
                Transform::from_xyz(cx - 0.092, 0.026, 0.070),
                bevy::light::NotShadowCaster,
            ));
        },
    );

    // Mint toothbrush w/ white & blue bristles
    let tb_stick = meshes.add(Cuboid::new(0.014, 0.014, 0.185));
    let tb_head = meshes.add(Cuboid::new(0.018, 0.022, 0.032));
    let tb_tip = meshes.add(Cuboid::new(0.018, 0.010, 0.016));
    spawn_anchored(
        RoutinePropKind::Toothbrush,
        right_elbow,
        1.0,
        palm_r,
        true,
        Quat::from_rotation_y(-1.15),
        &mut |p| {
            p.spawn((
                Mesh3d(tb_stick.clone()),
                MeshMaterial3d(mint.clone()),
                Transform::from_xyz(0.0, 0.01, 0.06),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(tb_head.clone()),
                MeshMaterial3d(white.clone()),
                Transform::from_xyz(0.0, 0.022, 0.138),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(tb_tip.clone()),
                MeshMaterial3d(bristle_blue.clone()),
                Transform::from_xyz(0.0, 0.028, 0.146),
                bevy::light::NotShadowCaster,
            ));
        },
    );

    // Oak work clipboard w/ chrome clip & ruled checklist (LEFT hand) + Pen (RIGHT hand)
    let board_m = meshes.add(Cuboid::new(0.20, 0.014, 0.27));
    let sheet_m = meshes.add(Cuboid::new(0.165, 0.008, 0.22));
    let clip_m = meshes.add(Cuboid::new(0.085, 0.018, 0.028));
    spawn_anchored(
        RoutinePropKind::Clipboard,
        left_elbow,
        -1.0,
        palm_l,
        true,
        Quat::from_rotation_x(-0.48) * Quat::from_rotation_y(0.24),
        &mut |p| {
            p.spawn((
                Mesh3d(board_m.clone()),
                MeshMaterial3d(wood.clone()),
                Transform::from_xyz(0.07, 0.01, 0.08),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(sheet_m.clone()),
                MeshMaterial3d(paper_mat.clone()),
                Transform::from_xyz(0.07, 0.019, 0.075),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(clip_m.clone()),
                MeshMaterial3d(alu.clone()),
                Transform::from_xyz(0.07, 0.024, 0.195),
                bevy::light::NotShadowCaster,
            ));
        },
    );
    let pen_m = meshes.add(Cylinder::new(0.008, 0.145));
    spawn_anchored(
        RoutinePropKind::Pen,
        right_elbow,
        1.0,
        palm_r,
        true,
        Quat::from_rotation_x(0.85) * Quat::from_rotation_z(0.55),
        &mut |p| {
            p.spawn((
                Mesh3d(pen_m.clone()),
                MeshMaterial3d(navy.clone()),
                Transform::from_xyz(-0.02, 0.01, 0.04),
                bevy::light::NotShadowCaster,
            ));
        },
    );

    // Kraft grocery bag w/ baguette, red apple & leafy greens (carried when holding items!)
    let bag_m = meshes.add(Cuboid::new(0.16, 0.26, 0.12));
    let baguette_m = meshes.add(Cylinder::new(0.024, 0.16));
    let apple_m = meshes.add(Sphere::new(0.032));
    spawn_anchored(
        RoutinePropKind::GroceryBag,
        left_elbow,
        -1.0,
        palm_l,
        true,
        Quat::IDENTITY,
        &mut |p| {
            p.spawn((
                Mesh3d(bag_m.clone()),
                MeshMaterial3d(kraft.clone()),
                Transform::from_xyz(-0.04, -0.10, 0.04),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(baguette_m.clone()),
                MeshMaterial3d(toast_mat.clone()),
                Transform::from_xyz(-0.01, 0.07, 0.03).with_rotation(Quat::from_rotation_z(-0.22)),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(apple_m.clone()),
                MeshMaterial3d(apple_red.clone()),
                Transform::from_xyz(-0.07, 0.045, 0.05),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(salad_m.clone()),
                MeshMaterial3d(salad_mat.clone()),
                Transform::from_xyz(-0.04, 0.055, 0.01),
                bevy::light::NotShadowCaster,
            ));
        },
    );

    // Stage karaoke microphone
    let mic_shaft = meshes.add(Cylinder::new(0.016, 0.165));
    let mic_ring = meshes.add(Cylinder::new(0.020, 0.014));
    let mic_ball = meshes.add(Sphere::new(0.034));
    spawn_anchored(
        RoutinePropKind::Microphone,
        right_elbow,
        1.0,
        palm_r,
        true,
        Quat::from_rotation_x(-0.55) * Quat::from_rotation_z(0.28),
        &mut |p| {
            p.spawn((
                Mesh3d(mic_shaft.clone()),
                MeshMaterial3d(charcoal.clone()),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(mic_ring.clone()),
                MeshMaterial3d(ribbon_mat.clone()),
                Transform::from_xyz(0.0, 0.068, 0.0),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(mic_ball.clone()),
                MeshMaterial3d(alu.clone()),
                Transform::from_xyz(0.0, 0.098, 0.0),
                bevy::light::NotShadowCaster,
            ));
        },
    );

    // Matched pair of gym dumbbells (left + right hands!)
    let db_bar = meshes.add(Cylinder::new(0.016, 0.25));
    let db_wt = meshes.add(Cylinder::new(0.058, 0.044));
    let build_db = |p: &mut ChildSpawnerCommands| {
        let rot = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        p.spawn((
            Mesh3d(db_bar.clone()),
            MeshMaterial3d(alu.clone()),
            Transform::from_rotation(rot),
            bevy::light::NotShadowCaster,
        ));
        for sx in [-0.105, 0.105] {
            p.spawn((
                Mesh3d(db_wt.clone()),
                MeshMaterial3d(charcoal.clone()),
                Transform::from_xyz(sx, 0.0, 0.0).with_rotation(rot),
                bevy::light::NotShadowCaster,
            ));
        }
    };
    spawn_anchored(
        RoutinePropKind::Dumbbell,
        right_elbow,
        1.0,
        palm_r,
        false,
        Quat::IDENTITY,
        &mut |p| build_db(p),
    );
    spawn_anchored(
        RoutinePropKind::LeftDumbbell,
        left_elbow,
        -1.0,
        palm_l,
        false,
        Quat::IDENTITY,
        &mut |p| build_db(p),
    );

    // Over-ear cushioned headphones snug over ears & crown
    let band_top = meshes.add(Cuboid::new(0.215, 0.022, 0.036));
    let band_arm = meshes.add(Cuboid::new(0.020, 0.135, 0.028));
    let cup_m = meshes.add(Cylinder::new(0.052, 0.032));
    let pad_m = meshes.add(Cylinder::new(0.056, 0.016));
    let (hp_joint, hp_pos, _, hp_rot) = routine_prop_cc0_socket(RoutinePropKind::Headphones);
    commands
        .spawn((
            RoutineProp(RoutinePropKind::Headphones),
            RoutinePropEase::default(),
            Cc0RoutinePropSocket {
                joint: hp_joint,
                cc0_translation: hp_pos,
                cc0_rotation: hp_rot,
            },
            Transform::from_xyz(0.0, 0.148, 0.0).with_scale(Vec3::splat(ROUTINE_PROP_MIN_SCALE)),
            Visibility::Hidden,
            ChildOf(head),
        ))
        .with_children(|p| {
            p.spawn((
                Mesh3d(band_top),
                MeshMaterial3d(charcoal.clone()),
                Transform::from_xyz(0.0, 0.145, 0.0),
                bevy::light::NotShadowCaster,
            ));
            for sx in [-1.0_f32, 1.0] {
                p.spawn((
                    Mesh3d(band_arm.clone()),
                    MeshMaterial3d(charcoal.clone()),
                    Transform::from_xyz(sx * 0.114, 0.078, 0.0)
                        .with_rotation(Quat::from_rotation_z(sx * 0.12)),
                    bevy::light::NotShadowCaster,
                ));
                p.spawn((
                    Mesh3d(pad_m.clone()),
                    MeshMaterial3d(charcoal.clone()),
                    Transform::from_xyz(sx * 0.108, 0.008, 0.0)
                        .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                    bevy::light::NotShadowCaster,
                ));
                p.spawn((
                    Mesh3d(cup_m.clone()),
                    MeshMaterial3d(accent_hp.clone()),
                    Transform::from_xyz(sx * 0.128, 0.008, 0.0)
                        .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                    bevy::light::NotShadowCaster,
                ));
            }
        });

    // Warm translucent shower steam / water mist rising around torso during TakeShower
    let (sm_joint, sm_pos, _, sm_rot) = routine_prop_cc0_socket(RoutinePropKind::ShowerMist);
    commands
        .spawn((
            RoutineProp(RoutinePropKind::ShowerMist),
            RoutinePropEase::default(),
            Cc0RoutinePropSocket {
                joint: sm_joint,
                cc0_translation: sm_pos,
                cc0_rotation: sm_rot,
            },
            Transform::from_xyz(0.0, 1.05, 0.0).with_scale(Vec3::splat(ROUTINE_PROP_MIN_SCALE)),
            Visibility::Hidden,
            ChildOf(trunk),
        ))
        .with_children(|p| {
            for (i, (ox, oz)) in [
                (-0.22, 0.16),
                (0.22, 0.14),
                (-0.18, -0.18),
                (0.20, -0.16),
                (0.0, 0.24),
            ]
            .into_iter()
            .enumerate()
            {
                p.spawn((
                    SteamWisp {
                        phase: i as f32 * 0.2,
                        base: Vec3::new(ox, 0.0, oz),
                        rise: 0.62,
                        radius: 0.068,
                    },
                    Mesh3d(wisp_m.clone()),
                    MeshMaterial3d(shower_mat.clone()),
                    Transform::from_xyz(ox, 0.0, oz),
                    bevy::light::NotShadowCaster,
                ));
            }
        });
}

#[derive(Component, Clone, Copy)]
pub(super) enum Joint {
    Body,
    Head,
    Shoulder(f32),
    Elbow(f32),
    Hip(f32),
    Knee(f32),
    Ankle(f32),
}

pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    root: Entity,
    industry: bool,
    articulated_boots: bool,
    skin_assets: Option<&AssetServer>,
) {
    let fabric_nrm = skin_assets.map(|server| {
        server
            .load_builder()
            .with_settings(|s: &mut bevy::image::ImageLoaderSettings| {
                s.is_srgb = false;
                s.sampler =
                    bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
                        address_mode_u: bevy::image::ImageAddressMode::Repeat,
                        address_mode_v: bevy::image::ImageAddressMode::Repeat,
                        anisotropy_clamp: 8,
                        ..bevy::image::ImageSamplerDescriptor::linear()
                    });
            })
            .load("kits/characters/textures/wardrobe_fabrics-nor_gl.ktx2")
    });
    let fabric_arm = skin_assets.map(|server| {
        server
            .load_builder()
            .with_settings(|s: &mut bevy::image::ImageLoaderSettings| {
                s.is_srgb = false;
                s.sampler =
                    bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
                        address_mode_u: bevy::image::ImageAddressMode::Repeat,
                        address_mode_v: bevy::image::ImageAddressMode::Repeat,
                        anisotropy_clamp: 8,
                        ..bevy::image::ImageSamplerDescriptor::linear()
                    });
            })
            .load("kits/characters/textures/wardrobe_fabrics-arm.ktx2")
    });
    let paint = materials.add(StandardMaterial {
        normal_map_texture: fabric_nrm,
        metallic_roughness_texture: fabric_arm.clone(),
        occlusion_texture: fabric_arm,
        perceptual_roughness: 0.92,
        reflectance: 0.26,
        clearcoat: 0.06,
        clearcoat_perceptual_roughness: 0.82,
        ..default()
    });
    let mut mesh = |surface: Surface| {
        (
            Mesh3d(meshes.add(surface.mesh())),
            MeshMaterial3d(paint.clone()),
        )
    };
    let trunk = commands
        .spawn((
            mesh(body()),
            Joint::Body,
            Transform::IDENTITY,
            ChildOf(root),
        ))
        .id();
    if industry {
        commands.entity(trunk).insert(IndustryActor::Worker);
    }
    let head = commands
        .spawn((
            mesh(head()),
            Joint::Head,
            Transform::from_xyz(0., 1.264, 0.),
            ChildOf(trunk),
        ))
        .id();
    let (sleeve, forearm, thigh, shin) = (
        mesh(sleeve()),
        mesh(forearm()),
        mesh(thigh()),
        mesh(shin(articulated_boots)),
    );
    let boot = articulated_boots.then(|| {
        let mut s = Surface::default();
        boot_geometry(&mut s);
        for vertex in &mut s.pos {
            vertex[1] += 0.255;
        }
        mesh(s)
    });
    let mut elbows = [trunk; 2];
    for (side_index, side) in [-1., 1.].into_iter().enumerate() {
        let shoulder = commands
            .spawn((
                sleeve.clone(),
                Joint::Shoulder(side),
                Transform::from_xyz(side * 0.204, 1.201, 0.),
                ChildOf(trunk),
            ))
            .id();
        let elbow = commands
            .spawn((
                forearm.clone(),
                Joint::Elbow(side),
                Transform::from_xyz(0., -0.247, 0.),
                ChildOf(shoulder),
            ))
            .id();
        elbows[side_index] = elbow;
        let hip = commands
            .spawn((
                thigh.clone(),
                Joint::Hip(side),
                Transform::from_xyz(side * 0.095, 0.735, 0.),
                ChildOf(trunk),
            ))
            .id();
        let knee = commands
            .spawn((
                shin.clone(),
                Joint::Knee(side),
                Transform::from_xyz(0., -0.345, 0.),
                ChildOf(hip),
            ))
            .id();
        if let Some(boot) = &boot {
            commands.spawn((
                boot.clone(),
                Joint::Ankle(side),
                Transform::from_xyz(0., -0.255, 0.),
                ChildOf(knee),
            ));
        }
    }
    if !industry {
        commands.entity(root).insert(PlayerCc0Pose::default());
        let shadow_mesh = meshes
            .add(crate::assembly_view::inhabited::skin::build_contact_shadow_disc(0.38, 0.32));
        let shadow_mat = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            ..default()
        });
        commands.spawn((
            Mesh3d(shadow_mesh),
            MeshMaterial3d(shadow_mat),
            bevy::light::NotShadowCaster,
            Transform::from_xyz(0.0, 0.014, 0.0),
            ChildOf(root),
        ));
        spawn_routine_props(
            commands,
            meshes,
            materials,
            skin_assets,
            trunk,
            head,
            elbows[0],
            elbows[1],
        );
    }
}

#[derive(Default)]
pub(super) struct Gait {
    last: Option<Vec3>,
    phase: f32,
    strength: f32,
    heading: f32,
    visual_heading: f32,
    visual_heading_init: bool,
    speed_mps: f32,
    accel_forward_mps2: f32,
    turn_rate_rad_s: f32,
    pitch_lean: f32,
    roll_bank: f32,
    sprint_01: f32,
    driver_steer_rad: f32,
    prev_vehicle_heading: Option<f32>,
    seat_heading: f32,
    body_contact: Option<crate::assembly_view::BodyContact>,
    seated: f32,
    sleep_blend: f32,
    toilet_blend: f32,
    activity_blend: f32,
    activity_phase: f32,
    last_activity_tag: Option<u8>,
    last_wave6_pose: Option<Wave6PlayerFixturePose>,
    media_blend: f32,
    last_media: Option<sandbox_world::routines::atomic::MediaChannel>,
    fixture_event_atomic: Option<sandbox_world::routines::atomic::AtomicKind>,
    fixture_event_remaining_s: f32,
    fixture_event_facing: Option<f32>,
    walk: walk::WalkCycle,
}

fn lerp_angle(current: f32, target: f32, factor: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let pi = std::f32::consts::PI;
    let delta = (target - current + pi).rem_euclid(tau) - pi;
    current + delta * factor.clamp(0.0, 1.0)
}

/// Choose a sleep heading aligned along the clearest passable corridor around `player`
/// so the reclined body stays centered on open floor without clipping into tables or walls.
fn safest_sleep_heading(world: &sandbox_world::Sandbox, fallback: f32) -> f32 {
    let p = world.player();
    let candidates = [
        ((0, 1), 0.0_f32),
        ((0, -1), std::f32::consts::PI),
        ((1, 0), std::f32::consts::FRAC_PI_2),
        ((-1, 0), -std::f32::consts::FRAC_PI_2),
    ];
    let mut best = (0_u8, f32::INFINITY, fallback);
    for ((dx, dy), yaw) in candidates {
        let back = worldgen::Point::new(p.x - dx, p.y - dy);
        let front = worldgen::Point::new(p.x + dx, p.y + dy);
        let score = u8::from(world.can_step_between(p, back)) * 2
            + u8::from(world.can_step_between(p, front));
        let ang_dist = ((yaw - fallback + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI)
            .abs();
        if score > best.0 || (score == best.0 && ang_dist < best.1) {
            best = (score, ang_dist, yaw);
        }
    }
    best.2
}

impl Gait {
    fn update(&mut self, position: Vec3, dt: f32) {
        let Some(last) = self.last.replace(position) else {
            return;
        };
        let travel = position - last;
        let horizontal = Vec2::new(travel.x, travel.z);
        let distance = horizontal.length();
        if distance > 2.6 || travel.y.abs() > 1.8 {
            self.strength = 0.;
            self.speed_mps = 0.;
            self.accel_forward_mps2 = 0.;
            self.turn_rate_rad_s = 0.;
            self.pitch_lean = 0.;
            self.roll_bank = 0.;
            return;
        }
        let safe_dt = dt.max(1.0 / 240.0);
        let raw_speed = (distance / safe_dt).min(14.0);
        let prev_speed = self.speed_mps;
        let speed_alpha = 1.0 - (-dt * 12.0).exp();
        self.speed_mps += (raw_speed - self.speed_mps) * speed_alpha;
        let raw_accel = ((self.speed_mps - prev_speed) / safe_dt).clamp(-12.0, 12.0);
        self.accel_forward_mps2 += (raw_accel - self.accel_forward_mps2) * speed_alpha;

        let prev_heading = self.heading;
        if distance > 0.004 {
            let target_heading = horizontal.x.atan2(horizontal.y);
            self.heading = if self.strength < 0.01 || distance >= 0.08 {
                target_heading
            } else {
                lerp_angle(
                    self.heading,
                    target_heading,
                    (distance * 14.0).clamp(0.18, 1.0),
                )
            };
            let pi = std::f32::consts::PI;
            let tau = std::f32::consts::TAU;
            let d_yaw = (self.heading - prev_heading + pi).rem_euclid(tau) - pi;
            let raw_turn_rate = (d_yaw / safe_dt).clamp(-8.0, 8.0);
            self.turn_rate_rad_s += (raw_turn_rate - self.turn_rate_rad_s) * speed_alpha;
            // M3 unified stride lock: exact `TAU / effective_stride` with athletic run cadence cap!
            let stride = 1.30 + (1.96 - 1.30) * self.sprint_01.clamp(0.0, 1.0);
            let raw_dphase = (distance / stride) * std::f32::consts::TAU;
            let max_dphase = 1.625 * std::f32::consts::TAU * safe_dt;
            let dphase = if raw_speed > 3.6 {
                raw_dphase.min(max_dphase)
            } else {
                raw_dphase
            };
            self.phase = (self.phase + dphase) % std::f32::consts::TAU;
            self.strength = (self.strength + distance * 2.1).min(1.);
        } else {
            self.strength = (self.strength - 6. * dt).max(0.);
            self.turn_rate_rad_s *= (-dt * 10.0).exp();
        }
        let (target_pitch, target_bank) = compute_torso_lean(
            self.accel_forward_mps2,
            self.turn_rate_rad_s,
            self.speed_mps,
            self.sprint_01 * self.strength,
        );
        let lean_alpha = 1.0 - (-dt * 10.5).exp();
        self.pitch_lean += (target_pitch - self.pitch_lean) * lean_alpha;
        self.roll_bank += (target_bank - self.roll_bank) * lean_alpha;
    }
}

#[path = "shelf_reach.rs"]
mod shelf_reach;
pub(crate) use shelf_reach::ShelfReach;

/// Solve CC0 torso-space `(arm_idx, upper_arm_dir, forearm_dir)` for a world-relative door handle
/// `local` (`+X` = character left, `+Y` = up, `+Z` = forward).
fn solve_cc0_door_reach_arm(local: Vec3) -> (usize, Vec3, Vec3) {
    let is_left = local.x > 0.08;
    let arm_idx = usize::from(!is_left);
    let side_sign = if is_left { 1.0_f32 } else { -1.0_f32 };
    let shoulder = Vec3::new(side_sign * 0.1756, 1.3679, 0.0062);
    let goal = Vec3::new(
        local.x.clamp(-0.42, 0.42),
        local.y.clamp(0.82, 1.56),
        local.z.clamp(0.24, 0.56),
    );
    let span = goal - shoulder;
    let (upper, lower) = (0.2497_f32, 0.2425_f32);
    let axis = span.normalize_or(Vec3::Z);
    let dist = span
        .length()
        .clamp((upper - lower).abs() + 0.005, upper + lower - 0.004);
    let along = (upper * upper - lower * lower + dist * dist) / (2.0 * dist);
    let pole = Vec3::new(side_sign * 0.34, -1.0, -0.12);
    let normal = (pole - axis * pole.dot(axis)).normalize_or(Vec3::NEG_Y);
    let elbow = along * axis + (upper * upper - along * along).max(0.0).sqrt() * normal;
    let u_dir = elbow.normalize_or(Vec3::NEG_Y);
    let f_dir = (axis * dist - elbow).normalize_or(u_dir);
    (arm_idx, u_dir, f_dir)
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct CoatSeamFixer<'w, 's> {
    meshes: ResMut<'w, Assets<Mesh>>,
    garments: Query<
        'w,
        's,
        (&'static Name, &'static Mesh3d),
        With<crate::character_cast::WardrobeAttachedGarment>,
    >,
    smoothed: Local<'s, std::collections::HashSet<bevy::asset::AssetId<Mesh>>>,
}

/// Closest point on the CC0 bind-pose upper-arm/forearm centerline (`|x| >= 0.22`) for `p`.
#[inline]
fn cc0_arm_axis_closest(p: Vec3) -> Vec3 {
    let side = if p.x >= 0.0 { 1.0_f32 } else { -1.0_f32 };
    let a = Vec3::new(side * 0.18, 1.38, -0.02);
    let b = Vec3::new(side * 0.49, 1.07, 0.01);
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.15);
    a + ab * t
}

/// Smooth inverted-normal torso/sleeve shells, detached protruding wrist cuff bars, and sharp
/// horizontal waist skirt steps on CC0 outer coat meshes (`WardrobeOuterLayer` / `_Ogc`) in-place.
/// Preserves vertex count, indices, UVs, and skinning attributes for full OGC cloth compatibility
/// with `0` heap mesh/material allocations (`G5`/`G6`).
pub(crate) fn smooth_cc0_outer_coat_mesh(mesh: &mut Mesh) -> usize {
    use bevy::mesh::VertexAttributeValues;

    let Some(VertexAttributeValues::Float32x3(pos_ref)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return 0;
    };
    let Some(VertexAttributeValues::Float32x3(nrm_ref)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        return 0;
    };
    let n_verts = pos_ref.len();
    if n_verts < 32 || nrm_ref.len() != n_verts {
        return 0;
    }

    let mut pos: Vec<[f32; 3]> = pos_ref.clone();
    let mut nrm: Vec<[f32; 3]> = nrm_ref.clone();
    const TORSO_CENTER_Z: f32 = 0.015;
    const OUTER_INFLATE_UNDO: f32 = 0.024; // Reverses -12 mm inward shrink -> +12 mm outward shell.

    let outward_dir = |p: Vec3| -> Vec3 {
        if p.x.abs() < 0.235 {
            Vec3::new(p.x, 0.0, p.z - TORSO_CENTER_Z).normalize_or(Vec3::Z)
        } else {
            let axis = cc0_arm_axis_closest(p);
            (p - axis).normalize_or(Vec3::Y)
        }
    };

    // Detect inverted upper-torso/sleeve normal orientation (e.g. `garment_30_rain_slicker`
    // and `garment_31_alpine_parka` where `prepare_clean_wardrobe_mesh_ext` shrank inverted
    // upper shells inward while expanding outward-facing skirts & wrist cuff panels).
    let mut hi_total = 0usize;
    let mut hi_inverted = 0usize;
    for (&p_arr, &n_arr) in pos.iter().zip(nrm.iter()) {
        if p_arr[1] > 1.015 && p_arr[0].abs() < 0.22 {
            hi_total += 1;
            let radial = Vec2::new(p_arr[0], p_arr[2] - TORSO_CENTER_Z);
            if radial.x * n_arr[0] + radial.y * n_arr[2] < 0.0 {
                hi_inverted += 1;
            }
        }
    }

    let mut touched = 0usize;
    if hi_total >= 12 && hi_inverted * 2 > hi_total {
        let (y_bot, y_top, fade_band) = (0.38_f32, 1.52_f32, 0.08_f32);
        for (p_arr, n_arr) in pos.iter_mut().zip(nrm.iter_mut()) {
            let p = Vec3::from_array(*p_arr);
            let n = Vec3::from_array(*n_arr);
            let out = outward_dir(p);
            if n.dot(out) < -0.12 {
                let fixed_n = (-n).normalize_or(out);
                *n_arr = fixed_n.to_array();
                let y = p.y;
                if (y_bot..=y_top).contains(&y) {
                    let fade_top = ((y_top - y) / fade_band).clamp(0.0, 1.0);
                    let fade_bot = ((y - y_bot) / fade_band).clamp(0.0, 1.0);
                    let fade = fade_top.min(fade_bot);
                    if p.x.abs() >= 0.235 {
                        // Sleeves: re-inflate radially around the arm axis so top/bottom/sides
                        // all restore full clearance cleanly to meet the wrist cuff.
                        let d = out * (OUTER_INFLATE_UNDO * 0.92 * fade);
                        p_arr[0] += d.x;
                        p_arr[1] += d.y;
                        p_arr[2] += d.z;
                    } else if y >= 1.34 {
                        let d = fixed_n * (OUTER_INFLATE_UNDO * fade);
                        p_arr[0] += d.x;
                        p_arr[1] += d.y;
                        p_arr[2] += d.z;
                    } else if fixed_n.y.abs() < 0.78 {
                        let h = Vec2::new(fixed_n.x, fixed_n.z).normalize_or_zero();
                        let d = h * (OUTER_INFLATE_UNDO * fade);
                        p_arr[0] += d.x;
                        p_arr[2] += d.y;
                    }
                }
                touched += 1;
            }
        }
        // Flip triangle winding for every inward-facing triangle so repaired upper torso & sleeve
        // shells render as true front-faces (`is_front == true`) instead of back-faces whose
        // normals get negated by `double_sided: true` (`prepare_world_normal`)!
        if let Some(indices) = mesh.indices_mut() {
            match indices {
                bevy::mesh::Indices::U32(idx) => {
                    for tri in idx.chunks_exact_mut(3) {
                        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                        if i0 < n_verts && i1 < n_verts && i2 < n_verts {
                            let a = Vec3::from_array(pos[i0]);
                            let b = Vec3::from_array(pos[i1]);
                            let c = Vec3::from_array(pos[i2]);
                            let avg_n = Vec3::from_array(nrm[i0])
                                + Vec3::from_array(nrm[i1])
                                + Vec3::from_array(nrm[i2]);
                            let face_n = (b - a).cross(c - a);
                            if face_n.dot(avg_n) < 0.0 {
                                tri.swap(1, 2);
                                touched += 1;
                            }
                        }
                    }
                }
                bevy::mesh::Indices::U16(idx) => {
                    for tri in idx.chunks_exact_mut(3) {
                        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                        if i0 < n_verts && i1 < n_verts && i2 < n_verts {
                            let a = Vec3::from_array(pos[i0]);
                            let b = Vec3::from_array(pos[i1]);
                            let c = Vec3::from_array(pos[i2]);
                            let avg_n = Vec3::from_array(nrm[i0])
                                + Vec3::from_array(nrm[i1])
                                + Vec3::from_array(nrm[i2]);
                            let face_n = (b - a).cross(c - a);
                            if face_n.dot(avg_n) < 0.0 {
                                tri.swap(1, 2);
                                touched += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    // Smooth protruding rectangular wrist cuff bars (`|x| >= 0.415, y ∈ [1.00, 1.22]`) so cuffs
    // taper organically onto the forearm sleeve instead of jutting out as detached blocks.
    let mut sleeve_r_sum = [0.0_f32; 2];
    let mut sleeve_r_cnt = [0_u32; 2];
    for &p_arr in &pos {
        let ax = p_arr[0].abs();
        if (0.36..0.425).contains(&ax) && (1.03..=1.26).contains(&p_arr[1]) {
            let side = usize::from(p_arr[0] >= 0.0);
            let p = Vec3::from_array(p_arr);
            let r = (p - cc0_arm_axis_closest(p)).length();
            sleeve_r_sum[side] += r;
            sleeve_r_cnt[side] += 1;
        }
    }
    for side in 0..2 {
        if sleeve_r_cnt[side] == 0 {
            continue;
        }
        let target_max_r = (sleeve_r_sum[side] / sleeve_r_cnt[side] as f32) + 0.0045;
        let sign_ok = |x: f32| if side == 1 { x > 0.0 } else { x < 0.0 };
        for (p_arr, n_arr) in pos.iter_mut().zip(nrm.iter_mut()) {
            let ax = p_arr[0].abs();
            if sign_ok(p_arr[0]) && ax >= 0.415 && (1.00..=1.22).contains(&p_arr[1]) {
                let p = Vec3::from_array(*p_arr);
                let axis = cc0_arm_axis_closest(p);
                let radial = p - axis;
                let r = radial.length();
                if r > target_max_r && r > 1e-4 {
                    let dir = radial / r;
                    let blend = ((ax - 0.415) / 0.025).clamp(0.35, 1.0);
                    let new_r = r + (target_max_r - r) * (0.85 * blend);
                    let np = axis + dir * new_r;
                    *p_arr = np.to_array();
                    let cur_n = Vec3::from_array(*n_arr);
                    let smooth_n = (cur_n * 0.45 + dir * 0.55).normalize_or(dir);
                    *n_arr = smooth_n.to_array();
                    touched += 1;
                }
            }
        }
    }

    // Eliminate sharp horizontal waist skirt step (`y ∈ [0.93, 1.06], |x| < 0.24`) by matching
    // upper torso and lower skirt radial profiles across 16 azimuth bins and blending seam normals.
    const BINS: usize = 16;
    let mut hi_r_sum = [0.0_f32; BINS];
    let mut hi_r_cnt = [0_u32; BINS];
    let mut lo_r_sum = [0.0_f32; BINS];
    let mut lo_r_cnt = [0_u32; BINS];
    let bin_of = |x: f32, z: f32| -> usize {
        let a = (z - TORSO_CENTER_Z)
            .atan2(x)
            .rem_euclid(std::f32::consts::TAU);
        ((a / std::f32::consts::TAU) * BINS as f32).floor() as usize % BINS
    };
    for &p_arr in &pos {
        if p_arr[0].abs() >= 0.235 {
            continue;
        }
        let r = p_arr[0].hypot(p_arr[2] - TORSO_CENTER_Z);
        let b = bin_of(p_arr[0], p_arr[2]);
        if (1.012..=1.060).contains(&p_arr[1]) {
            hi_r_sum[b] += r;
            hi_r_cnt[b] += 1;
        } else if (0.955..=1.009).contains(&p_arr[1]) {
            lo_r_sum[b] += r;
            lo_r_cnt[b] += 1;
        }
    }
    let mut target_waist_r = [0.0_f32; BINS];
    let mut has_waist_seam = false;
    for b in 0..BINS {
        let hi_r = if hi_r_cnt[b] > 0 {
            Some(hi_r_sum[b] / hi_r_cnt[b] as f32)
        } else {
            None
        };
        let lo_r = if lo_r_cnt[b] > 0 {
            Some(lo_r_sum[b] / lo_r_cnt[b] as f32)
        } else {
            None
        };
        if let (Some(hr), Some(lr)) = (hi_r, lo_r) {
            target_waist_r[b] = hr.max(lr * 0.96) * 0.55 + lr * 0.45;
            if (lr - hr).abs() > 0.005 {
                has_waist_seam = true;
            }
        }
    }
    if has_waist_seam {
        for (p_arr, n_arr) in pos.iter_mut().zip(nrm.iter_mut()) {
            if p_arr[0].abs() >= 0.235 {
                continue;
            }
            let y = p_arr[1];
            if !(0.925..=1.065).contains(&y) {
                continue;
            }
            let b = bin_of(p_arr[0], p_arr[2]);
            let tr = target_waist_r[b];
            if tr <= 0.05 {
                continue;
            }
            let rx = p_arr[0];
            let rz = p_arr[2] - TORSO_CENTER_Z;
            let r = rx.hypot(rz);
            if r < 1e-4 {
                continue;
            }
            let dist_y = (y - 1.006).abs();
            let weight = (1.0 - (dist_y / 0.065)).clamp(0.0, 1.0);
            let s = weight * weight * (3.0 - 2.0 * weight);
            let new_r = r + (tr - r) * (0.78 * s);
            let scale = new_r / r;
            p_arr[0] = rx * scale;
            p_arr[2] = TORSO_CENTER_Z + rz * scale;
            // Blend horizontal normal smoothly outward across the waist join.
            let radial_n = Vec3::new(rx / r, 0.0, rz / r);
            let cur_n = Vec3::from_array(*n_arr);
            let merged_n =
                (cur_n * (1.0 - 0.45 * s) + radial_n * (0.45 * s)).normalize_or(radial_n);
            *n_arr = merged_n.to_array();
            touched += 1;
        }
    }

    if touched > 0 {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
        if mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_some() {
            let _ = mesh.generate_tangents();
        }
    }
    touched
}

fn smooth_loaded_cc0_outer_coats(fixer: &mut CoatSeamFixer) {
    for (name, mesh3d) in fixer.garments.iter() {
        let label = name.as_str();
        if !label.starts_with("WardrobeOuterLayer") {
            continue;
        }
        let id = mesh3d.0.id();
        if fixer.smoothed.contains(&id) {
            continue;
        }
        if let Some(mut mesh) = fixer.meshes.get_mut(&mesh3d.0) {
            smooth_cc0_outer_coat_mesh(&mut mesh);
            fixer.smoothed.insert(id);
        }
    }
}

#[allow(clippy::type_complexity)]
pub(super) fn animate(
    expedition: Res<Expedition>,
    time: Res<Time>,
    assets: Res<super::ViewAssets>,
    motion_override: Option<Res<super::ExplorerMotionOverride>>,
    loco_res: Option<Res<super::ExplorerLocomotion>>,
    horizon_nav: Option<Res<super::HorizonNavState>>,
    fixture_events: Option<Res<Messages<crate::home_activity::PlayerFixtureAnimEvent>>>,
    mut fixture_cursor: Local<
        bevy::ecs::message::MessageCursor<crate::home_activity::PlayerFixtureAnimEvent>,
    >,
    mut gait: Local<Gait>,
    mut coat_fixer: CoatSeamFixer,
    mut root: Query<
        (&Transform, Option<&mut PlayerCc0Pose>),
        (
            With<ExplorerView>,
            Without<Joint>,
            Without<PropAnchor>,
            Without<SteamWisp>,
        ),
    >,
    mut joints: Query<(&Joint, &mut Transform), (Without<PropAnchor>, Without<SteamWisp>)>,
    mut prop_anchors: Query<
        (&PropAnchor, &mut Transform),
        (
            Without<Joint>,
            Without<SteamWisp>,
            Without<Cc0PropResocketed>,
        ),
    >,
    mut wisps: Query<(&SteamWisp, &mut Transform), (Without<Joint>, Without<PropAnchor>)>,
) {
    smooth_loaded_cc0_outer_coats(&mut coat_fixer);
    if joints.is_empty() {
        return;
    }
    let position = if let Some(transfer) = &expedition.door_transfer {
        transfer.position()
    } else if let Some(motion) = &expedition.stair_motion {
        motion.position()
    } else if motion_override
        .as_deref()
        .is_some_and(|m| m.smooth_walk_mps.is_some())
        && let Ok((root_tf, _)) = root.single()
    {
        root_tf.translation + crate::ground(expedition.render_origin)
    } else {
        explorer_position(&expedition.world)
    };
    let first_frame = gait.last.is_none();
    let elapsed = time.delta_secs().clamp(0.0, 0.1);
    let target_sprint = loco_res
        .as_deref()
        .map_or(0.0, |l| l.sprint_blend)
        .max(((gait.speed_mps - 11.5) / 5.5).clamp(0.0, 1.0));
    let sprint_alpha = 1.0 - (-elapsed * 10.0).exp();
    gait.sprint_01 += (target_sprint - gait.sprint_01) * sprint_alpha;
    gait.update(position, elapsed);
    let settled_vehicle = (expedition.world.riding_train().is_some()
        || crate::vehicle_rider_position(&expedition.world, worldgen::Point::new(0, 0)).is_some())
        && expedition.door_transfer.is_none();
    if settled_vehicle {
        gait.strength = 0.;
    }
    let escalator = expedition.world.hotel_escalator_motion();
    if let Some(ride) = escalator {
        let inward = ride.layout.inward;
        gait.heading = (inward.x as f32).atan2(inward.y as f32);
        gait.strength = 0.;
    }
    use worldgen::furnishing::activity::ActivityKind;
    let working = expedition.world.player_home_activity();
    let veh_heading = crate::vehicle_seat_heading(&expedition.world);
    if let Some(vh) = veh_heading {
        let prev_vh = gait.prev_vehicle_heading.replace(vh).unwrap_or(vh);
        let pi = std::f32::consts::PI;
        let tau = std::f32::consts::TAU;
        let dyaw = (vh - prev_vh + pi).rem_euclid(tau) - pi;
        let turn_steer = (dyaw / elapsed.max(1.0 / 120.0) * 0.28).clamp(-0.78, 0.78);
        let input_steer = loco_res.as_deref().map_or(0.0, |l| l.vehicle_steer_rad);
        let desired_steer = if input_steer.abs() > turn_steer.abs() {
            input_steer
        } else {
            turn_steer
        };
        gait.driver_steer_rad +=
            (desired_steer - gait.driver_steer_rad) * (1.0 - (-elapsed * 12.0).exp());
    } else {
        gait.prev_vehicle_heading = None;
        gait.driver_steer_rad *= (-elapsed * 10.0).exp();
    }
    let active_contact = crate::assembly_view::body_contact(&expedition.world);
    let reclining = crate::assembly_view::bed_motion(
        &expedition.world,
        expedition.world.active_protagonist_id(),
    );
    let station = crate::assembly_view::station_pose(&expedition.world);
    // Keep the old support only during stand-up, never across a floor change.
    gait.body_contact = active_contact.or_else(|| {
        gait.body_contact.filter(|p| {
            p.current_floor(&expedition.world)
                && if p.sleep {
                    gait.sleep_blend > 0.
                } else {
                    gait.seated > 0.
                }
        })
    });
    let fitted_bed = gait.body_contact.filter(|p| p.sleep);
    let fitted_seat = gait.body_contact.filter(|p| !p.sleep);
    let seat_heading = active_contact
        .map(|p| p.yaw)
        .or_else(|| {
            expedition.world.player_bed_rest().map(|rest| {
                let player = expedition.world.player();
                ((rest.approach.x - player.x) as f32).atan2((rest.approach.y - player.y) as f32)
            })
        })
        .or_else(|| {
            working
                .filter(|s| s.kind != ActivityKind::Music)
                .map(|s| furniture_heading(s.facing))
        })
        .or_else(|| {
            motion_override
                .as_deref()
                .and_then(|m| m.seated_pose.map(|(yaw, _)| yaw))
        })
        .or(veh_heading);
    if let Some(heading) = seat_heading {
        gait.seat_heading = heading;
        gait.strength = 0.;
        gait.seated = if first_frame {
            1.
        } else {
            (gait.seated + elapsed / 0.38).min(1.)
        };
    } else {
        gait.seated = (gait.seated - elapsed / 0.34).max(0.);
    }
    let throwing = super::pottery::throwing_pose(&expedition.world);
    let reach = expedition
        .shelf_reach
        .as_ref()
        .and_then(|r| r.pose(&expedition.world));
    let grip = super::houseplants::grip(&expedition, &assets, gait.heading);
    let plant = grip.as_ref().map(|g| {
        gait.heading = g.heading;
        PlantPose::new(g)
    });
    // The player and the gurney settle on different render curves. Apply the
    // grip only after the 0.34 s gurney motion in the 0.395 s step cooldown.
    let pushing = (expedition.step_cooldown <= 0.04)
        .then(|| StretcherPush::for_world(&expedition.world, position.y))
        .flatten();
    let (locomotion, cc0_locomotion) = match root
        .single()
        .ok()
        .filter(|_| {
            expedition.world.generation_version() >= GROUNDED_NATURE_REGION_GENERATOR_VERSION
        })
        .and_then(|(root_tf, _)| {
            let on_stairs = expedition.stair_motion.is_some();
            let walking = plant.is_none()
                && pushing.is_none()
                && reach.is_none()
                && throwing.is_none()
                && working.is_none()
                && gait.seated == 0.
                && escalator.is_none()
                && !settled_vehicle
                && expedition.world.held_stretcher().is_none()
                && root_tf.rotation.dot(Quat::IDENTITY).abs() > 0.9999;
            let foot_ground_dy = if !walking {
                [0.0, 0.0]
            } else if let Some(stair) = &expedition.stair_motion {
                let climb_sign = (stair.end.y - stair.start.y).signum();
                let fwd_offs = gait.walk.foot_forward_offsets();
                if let Some(flight) = &stair.town_flight {
                    let along = if climb_sign > 0. {
                        stair.progress
                    } else {
                        1. - stair.progress
                    };
                    flight.foot_lifts(along, climb_sign, fwd_offs)
                } else {
                    let riser_scale = 0.24 * climb_sign;
                    [
                        (fwd_offs[0] * riser_scale).clamp(-0.22, 0.26),
                        (fwd_offs[1] * riser_scale).clamp(-0.22, 0.26),
                    ]
                }
            } else if expedition.world.player_level() == 0
                && !expedition.world.is_indoors()
                && crate::terrain_active(
                    &expedition.world,
                    crate::render_cell(expedition.render_origin, root_tf.translation),
                )
            {
                let h = gait.visual_heading;
                let fwd = Vec2::new(h.sin(), h.cos());
                // M5 fix: In right-handed Bevy Y-up, `up × fwd = (cos h, -sin h)` is LEFT (+X),
                // so `idx = 0` (Left foot) samples `+left * 0.095` and `idx = 1` (Right foot) `-left * 0.095`!
                let left = Vec2::new(h.cos(), -h.sin());
                let fwd_offs = gait.walk.foot_forward_offsets();
                [1.0_f32, -1.0].map(|left_sign| {
                    let idx = usize::from(left_sign < 0.0);
                    let foot_xz =
                        root_tf.translation.xz() + left * (left_sign * 0.095) + fwd * fwd_offs[idx];
                    let ty = crate::rendered_walkable_surface_y(
                        &expedition.world,
                        expedition.render_origin,
                        foot_xz.x,
                        foot_xz.y,
                    );
                    (ty - root_tf.translation.y).clamp(-0.24, 0.28)
                })
            } else {
                [0.0, 0.0]
            };
            let sprint_01 = gait.sprint_01;
            gait.walk
                .set_gait_and_terrain(sprint_01, foot_ground_dy, on_stairs);
            gait.walk.advance(
                expedition.render_origin,
                root_tf.translation,
                elapsed,
                walking,
            );
            walking.then(|| (gait.walk.pose(gait.heading), gait.walk.pose_cc0()))
        }) {
        Some((leg_pose, cc0_pose)) => (Some(leg_pose), Some(cc0_pose)),
        None => (None, None),
    };
    let swing = gait.phase.sin() * gait.strength;
    let beat = time.elapsed_secs();
    let target_heading = if let Some(panel) = station {
        panel.yaw
    } else if gait.seated > 0.05 && seat_heading.is_some() {
        gait.seat_heading
    } else if gait.strength < 0.08
        && let Some(face_yaw) = motion_override.as_deref().and_then(|m| m.standing_facing)
    {
        face_yaw
    } else {
        locomotion.as_ref().map_or(gait.heading, |p| p.heading)
    };
    if !gait.visual_heading_init {
        gait.visual_heading = target_heading;
        gait.visual_heading_init = true;
    } else {
        let turn_t = 1.0 - (-elapsed * 11.5).exp();
        gait.visual_heading = lerp_angle(gait.visual_heading, target_heading, turn_t);
    }

    if let Some(events) = fixture_events.as_deref() {
        for ev in fixture_cursor.read(events) {
            gait.fixture_event_atomic = Some(ev.atomic);
            gait.fixture_event_remaining_s = ev.duration_secs.clamp(0.4, 12.0);
            gait.fixture_event_facing = ev.facing_yaw;
        }
    }
    if gait.fixture_event_remaining_s > 0.0 {
        gait.fixture_event_remaining_s = (gait.fixture_event_remaining_s - elapsed).max(0.0);
        if gait.fixture_event_remaining_s == 0.0 || gait.strength >= 0.08 {
            gait.fixture_event_atomic = None;
            gait.fixture_event_facing = None;
        }
    }

    let (sim_atomic_kind, is_wash_hands) = resolve_player_live_atomic_and_wash(&expedition.world);
    let live_wave6_pose = resolve_player_wave6_fixture_pose(&expedition.world);
    let active_atomic_kind = sim_atomic_kind.or(gait.fixture_event_atomic);
    let is_sleeping = reclining.is_none()
        && gait.strength < 0.08
        && working.is_none()
        && (expedition.world.player_bed_rest().is_some()
            || matches!(
                active_atomic_kind,
                Some(sandbox_world::routines::atomic::AtomicKind::Sleep)
            ));
    let is_toilet = gait.strength < 0.08
        && working.is_none()
        && matches!(
            active_atomic_kind,
            Some(sandbox_world::routines::atomic::AtomicKind::UseToilet)
        );
    if is_sleeping {
        gait.sleep_blend = (gait.sleep_blend + elapsed / 0.85).min(1.0);
    } else {
        gait.sleep_blend = (gait.sleep_blend - elapsed / 0.45).max(0.0);
    }
    if is_toilet {
        gait.toilet_blend = (gait.toilet_blend + elapsed / 0.55).min(1.0);
    } else {
        gait.toilet_blend = (gait.toilet_blend - elapsed / 0.35).max(0.0);
    }
    let toilet_yaw = if is_toilet || gait.toilet_blend > 0.0 {
        if let Some(ev_yaw) = gait.fixture_event_facing {
            ev_yaw
        } else {
            let p = expedition.world.player();
            let lvl = expedition.world.player_level();
            expedition
                .world
                .active_interior()
                .and_then(|s| {
                    s.domestic_rooms(lvl)
                        .iter()
                        .flat_map(|r| r.fixtures.iter())
                        .filter(|f| f.role == worldgen::furnishing::domestic::DomesticRole::Toilet)
                        .min_by_key(|f| f.point.x.abs_diff(p.x) + f.point.y.abs_diff(p.y))
                        .filter(|f| f.point.x.abs_diff(p.x) + f.point.y.abs_diff(p.y) <= 1)
                        .map(|f| furniture_heading(f.facing % 4))
                })
                .or_else(|| {
                    let fixtures = expedition.world.active_non_grid_fixtures()?;
                    fixtures
                        .toilets
                        .iter()
                        .filter(|f| {
                            f.level == lvl
                                && (f.point == p || fixtures.allows_step(lvl, p, f.point))
                        })
                        .min_by_key(|f| f.point.x.abs_diff(p.x) + f.point.y.abs_diff(p.y))
                        .map(|f| furniture_heading(f.facing % 4))
                })
                .unwrap_or(gait.visual_heading)
        }
    } else {
        gait.visual_heading
    };

    let carries_carton = expedition.world.carried_corrugated_case().is_some()
        || expedition.world.carried_preserves_market().is_some();
    let quiet_seat = fitted_seat.is_some()
        && matches!(
            active_atomic_kind,
            Some(
                sandbox_world::routines::atomic::AtomicKind::WatchShow
                    | sandbox_world::routines::atomic::AtomicKind::SitQuietly
            )
        );
    let live_props = active_routine_props_with_variant(&expedition.world, None);
    // M6/M10 fix: only brace left arm when a visible bag/tote prop is actually held in hand
    // (never freezing left arm whenever pockets hold coins/tickets!).
    let carries_bag = live_props[0] == Some(RoutinePropKind::GroceryBag);
    let protagonist_id = expedition.world.active_protagonist_id();
    let routine_opt = expedition.world.agent_routine(protagonist_id);
    let active_act_tag = if gait.strength < 0.08 && working.is_none() && !carries_carton {
        use sandbox_world::{ai::utility::LeisureActivity, routines::atomic::AtomicKind};
        if let Some(w6) = live_wave6_pose {
            match w6 {
                Wave6PlayerFixturePose::WardrobeChange => Some(2),
                Wave6PlayerFixturePose::ClinicTreatment => Some(15),
                Wave6PlayerFixturePose::LaundryWash => Some(16),
                Wave6PlayerFixturePose::BankPostal => Some(17),
                Wave6PlayerFixturePose::LibraryStudy => Some(18),
                Wave6PlayerFixturePose::CleanRestroom => Some(19),
                Wave6PlayerFixturePose::RepairUtility => Some(20),
            }
        } else {
            active_atomic_kind.and_then(|k| match k {
                AtomicKind::WakeUp => Some(1),
                AtomicKind::ChangeClothes => Some(2),
                AtomicKind::WashHands | AtomicKind::WashGarment => Some(13),
                AtomicKind::BrushTeeth if is_wash_hands => Some(13),
                AtomicKind::BrushTeeth => Some(3),
                AtomicKind::MakeCoffeeMokaPot => Some(4),
                AtomicKind::PrepareBreakfast | AtomicKind::PrepareBreakfastVariant(_) => Some(5),
                AtomicKind::EatMeal
                | AtomicKind::LunchBreak
                | AtomicKind::LeisureActivity(LeisureActivity::Restaurants) => Some(6),
                AtomicKind::MakeCoffeeElectric
                | AtomicKind::DrinkTea
                | AtomicKind::DrinkWater
                | AtomicKind::RecreationBreak => Some(7),
                AtomicKind::WorkShift | AtomicKind::ClockIn | AtomicKind::ClockOut => Some(8),
                AtomicKind::LeisureActivity(LeisureActivity::Karaoke) => Some(9),
                AtomicKind::LeisureActivity(LeisureActivity::Gyms | LeisureActivity::Sports) => {
                    Some(10)
                }
                AtomicKind::LeisureActivity(LeisureActivity::Partying) => Some(11),
                AtomicKind::TakeShower => Some(12),
                AtomicKind::LeisureActivity(LeisureActivity::Shopping) => Some(14),
                _ => None,
            })
        }
    } else {
        None
    };
    if let Some(tag) = active_act_tag {
        if gait.last_activity_tag != Some(tag) {
            // Softly re-ramp activity_blend on activity switch so transitions crossfade cleanly.
            gait.activity_blend = (gait.activity_blend * 0.35).min(0.35);
            if gait.activity_blend < 0.08 {
                gait.activity_phase = 0.0;
            }
            gait.last_activity_tag = Some(tag);
        }
        gait.last_wave6_pose = live_wave6_pose;
        gait.activity_phase += elapsed;
        gait.activity_blend = (gait.activity_blend + elapsed / 0.32).min(1.0);
    } else {
        gait.activity_blend = (gait.activity_blend - elapsed / 0.24).max(0.0);
        if gait.activity_blend == 0.0 {
            gait.last_activity_tag = None;
            gait.last_wave6_pose = None;
        }
    }

    let active_media = if gait.strength < 0.08 && working.is_none() && !carries_carton {
        use sandbox_world::routines::atomic::MediaChannel;
        routine_opt.as_ref().and_then(|r| match r.media.channel {
            MediaChannel::Reading(_)
            | MediaChannel::HandheldGame(_)
            | MediaChannel::Headphones(_) => Some(r.media.channel),
            _ => None,
        })
    } else {
        None
    };
    if let Some(ch) = active_media {
        gait.last_media = Some(ch);
        gait.media_blend = (gait.media_blend + elapsed / 0.26).min(1.0);
    } else {
        gait.media_blend = (gait.media_blend - elapsed / 0.22).max(0.0);
        if gait.media_blend == 0.0 {
            gait.last_media = None;
        }
    }

    // Subtle social gaze toward nearest same-floor resident within 4.5 m while standing/conversing.
    let near_npc_yaw = if gait.strength < 0.12 && !is_sleeping {
        let p = expedition.world.player();
        let lvl = expedition.world.player_level();
        expedition
            .world
            .inhabitants()
            .into_iter()
            .filter(|r| r.at.level == lvl)
            .map(|r| {
                let dx = (r.at.point.x - p.x) as f32;
                let dy = (r.at.point.y - p.y) as f32;
                (dx * dx + dy * dy, dx.atan2(dy))
            })
            .filter(|&(d2, _)| d2 > 0.01 && d2 <= 20.25)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, world_yaw)| {
                let pi = std::f32::consts::PI;
                let tau = std::f32::consts::TAU;
                ((world_yaw - gait.visual_heading + pi).rem_euclid(tau) - pi).clamp(-0.62, 0.62)
            })
    } else {
        None
    };

    let breath = (beat * 1.75).sin();
    let idle_breath = (1.0 - gait.strength).max(0.0) * breath;
    let mut body_rot = Quat::from_rotation_y(gait.visual_heading);
    let mut shoulder_rot = [Quat::IDENTITY; 2];
    let mut elbow_rot = [Quat::IDENTITY; 2];
    let on_bed = expedition.world.player_bed_rest().is_some();
    let sleep_yaw = if gait.sleep_blend > 0.0 {
        if let Some(bed) = fitted_bed {
            bed.yaw
        } else if let Some(rest) = expedition.world.player_bed_rest() {
            let bed_facing = expedition.world.active_interior().and_then(|s| {
                s.domestic_rooms(rest.head.level)
                    .iter()
                    .flat_map(|r| r.fixtures.iter())
                    .find(|f| {
                        f.role == worldgen::furnishing::domestic::DomesticRole::Bed
                            && f.point == rest.head.point
                    })
                    .map(|f| furniture_heading(f.facing))
            });
            bed_facing.unwrap_or_else(|| {
                let d = (
                    rest.approach.x - rest.head.point.x,
                    rest.approach.y - rest.head.point.y,
                );
                (d.0 as f32).atan2(d.1 as f32)
            })
        } else {
            safest_sleep_heading(&expedition.world, gait.visual_heading)
        }
    } else {
        gait.visual_heading
    };

    let door_reach_pose = horizon_nav
        .as_deref()
        .and_then(|nav| nav.door_reach)
        .and_then(|dr| {
            let blend = dr.blend();
            (blend > 0.005).then(|| {
                let root_world = root.single().ok().map_or(position, |(rt, _)| {
                    rt.translation + crate::ground(expedition.render_origin)
                });
                let rel_world = dr.handle_world - root_world;
                let local = Quat::from_rotation_y(-gait.visual_heading) * rel_world;
                let side = if local.x < -0.08 { -1.0_f32 } else { 1.0_f32 };
                let wrist_goal = Vec3::new(
                    local.x.clamp(-0.34, 0.34),
                    (local.y - 1.201).clamp(-0.32, 0.24),
                    local.z.clamp(0.22, 0.45),
                ) - Vec3::new(side * 0.204, 0.0, 0.0);
                let (sh, el) = shelf_reach::arm_on_side(wrist_goal, side);
                let yaw_nudge = local.x.atan2(local.z.max(0.15)).clamp(-0.35, 0.35);
                (blend, side, sh, el, yaw_nudge, local)
            })
        });
    let driver_arms = expedition.world.driven_vehicle().map(|dv| {
        let is_bike = dv.kind == sandbox_world::nav::VehicleKind::Bicycle;
        solve_driver_steering_arms(gait.driver_steer_rad, is_bike)
    });

    for (joint, mut t) in &mut joints {
        match *joint {
            Joint::Body => {
                t.rotation = Quat::from_rotation_y(gait.visual_heading + swing * 0.045)
                    * Quat::from_rotation_x(
                        gait.strength * 0.055 + gait.pitch_lean + idle_breath * 0.008,
                    )
                    * Quat::from_rotation_z(swing * 0.030 + gait.roll_bank);
                t.translation = Vec3::Y
                    * (gait.strength * (1. - (gait.phase * 2.).cos()) * 0.014
                        + idle_breath * 0.005);
            }
            Joint::Ankle(_) => t.rotation = Quat::IDENTITY,
            Joint::Head => {
                let gaze =
                    near_npc_yaw.unwrap_or((beat * 0.65).sin() * 0.08 * (1.0 - gait.strength));
                t.rotation = Quat::from_rotation_y(gaze - swing * 0.035)
                    * Quat::from_rotation_x(idle_breath * 0.015 - gait.pitch_lean * 0.35)
                    * Quat::from_rotation_z(-0.018 * swing - gait.roll_bank * 0.55);
            }
            Joint::Shoulder(sign) => {
                t.translation.y = 1.201 + idle_breath * 0.004;
                let sprint_pump = 0.42 + 0.34 * gait.sprint_01;
                t.rotation = Quat::from_rotation_z(sign * (0.095 + idle_breath * 0.012))
                    * Quat::from_rotation_x(-0.10 - sign * swing * sprint_pump);
            }
            Joint::Elbow(sign) => {
                let sprint_bend = gait.sprint_01 * gait.strength * 0.72;
                t.rotation = Quat::from_rotation_x(
                    -0.22
                        - sprint_bend
                        - (0.45 + sign * swing * 0.55).max(0.0) * gait.strength * 0.32,
                );
            }
            Joint::Hip(sign) => t.rotation = Quat::from_rotation_x(sign * swing * 0.50),
            Joint::Knee(sign) => {
                t.rotation = Quat::from_rotation_x((sign * swing).min(0.).abs() * 0.67)
            }
        }
        if let Some(pose) = &locomotion {
            let sw = pose.arm_swing;
            let spd = sw.abs().min(1.0);
            let sp01 = pose.sprint_01;
            t.rotation = match *joint {
                Joint::Body => {
                    t.translation.x = 0.0;
                    t.translation.z = 0.0;
                    t.translation.y = pose.chest_height + idle_breath * 0.004;
                    Quat::from_rotation_y(gait.visual_heading + sw * (0.048 + 0.022 * sp01))
                        * Quat::from_rotation_x(spd * 0.052 + gait.pitch_lean + idle_breath * 0.008)
                        * Quat::from_rotation_z(sw * 0.028 + gait.roll_bank)
                }
                Joint::Head => {
                    let gaze = near_npc_yaw.unwrap_or(0.0) * (1.0 - spd);
                    Quat::from_rotation_y(gaze - sw * 0.036)
                        * Quat::from_rotation_x(idle_breath * 0.012 - gait.pitch_lean * 0.38)
                        * Quat::from_rotation_z(-0.020 * sw - gait.roll_bank * 0.55)
                }
                Joint::Shoulder(side) => {
                    Quat::from_rotation_z(side * (0.098 + 0.03 * sp01 + idle_breath * 0.010))
                        * Quat::from_rotation_x(
                            -0.10 - 0.14 * sp01 - side * sw * (0.48 + 0.24 * sp01),
                        )
                }
                Joint::Elbow(side) => Quat::from_rotation_x(
                    -0.22 - 0.78 * sp01 - (0.34 + 0.22 * sp01) * (side * sw).max(0.0),
                ),
                Joint::Hip(side) => Quat::from_rotation_x(pose.legs[usize::from(side > 0.)][0]),
                Joint::Knee(side) => Quat::from_rotation_x(pose.legs[usize::from(side > 0.)][1]),
                Joint::Ankle(side) => Quat::from_rotation_x(pose.legs[usize::from(side > 0.)][2]),
            };
        }
        if let Some((dr_blend, dr_side, dr_sh, dr_el, yaw_nudge, _)) = door_reach_pose {
            match *joint {
                Joint::Body => {
                    let reach_torso =
                        Quat::from_rotation_y(yaw_nudge * 0.45) * Quat::from_rotation_x(0.08);
                    t.rotation = t.rotation.slerp(t.rotation * reach_torso, dr_blend);
                }
                Joint::Shoulder(side) if (side - dr_side).abs() < 0.1 => {
                    t.rotation = t.rotation.slerp(dr_sh, dr_blend);
                }
                Joint::Elbow(side) if (side - dr_side).abs() < 0.1 => {
                    t.rotation = t.rotation.slerp(dr_el, dr_blend);
                }
                _ => {}
            }
        }
        if carries_bag && !carries_carton {
            // M10 fix: `gait.phase` is already in radians (removing `* TAU` stops the 6.28× tremor!).
            let bag_sway = gait.strength * gait.phase.sin() * 0.08;
            match *joint {
                Joint::Shoulder(side) if side < 0.0 => {
                    let tgt =
                        Quat::from_rotation_z(-0.14) * Quat::from_rotation_x(-0.18 + bag_sway);
                    t.rotation = t.rotation.slerp(tgt, 0.85);
                }
                Joint::Elbow(side) if side < 0.0 => {
                    let tgt = Quat::from_rotation_x(-0.28 - bag_sway * 0.5);
                    t.rotation = t.rotation.slerp(tgt, 0.85);
                }
                _ => {}
            }
        }
        if let Some(pose) = &plant {
            pose.apply(joint, &mut t);
            continue;
        }
        if let Some(pose) = &pushing {
            pose.apply(joint, &mut t);
            continue;
        }
        if let Some(pose) = &reach {
            pose.apply(joint, &mut t);
            continue;
        }
        if let Some((heading, turn)) = throwing {
            t.rotation = match *joint {
                Joint::Body => {
                    let facing = Quat::from_rotation_y(heading);
                    t.translation = facing * Vec3::Z * 0.36;
                    facing * Quat::from_rotation_x(0.23 + 0.022 * turn)
                }
                Joint::Ankle(_) => Quat::IDENTITY,
                Joint::Head => Quat::from_rotation_x(0.20),
                Joint::Shoulder(side) => {
                    Quat::from_rotation_z(-0.31 * side)
                        * Quat::from_rotation_x(-0.54 - 0.08 * turn - 0.13 * side)
                }
                Joint::Elbow(side) => Quat::from_rotation_x(-0.60 + 0.17 * side + 0.10 * turn),
                Joint::Hip(_) => Quat::from_rotation_x(-0.20),
                Joint::Knee(_) => Quat::from_rotation_x(0.28),
            };
            continue;
        }
        if gait.seated > 0. {
            let blend = gait.seated * gait.seated * (3. - 2. * gait.seated);
            // Mid-transition sit/stand weight transfer leans torso forward over knees (`sin(PI*u)`).
            let sit_stand_lean = (gait.seated * std::f32::consts::PI).sin() * 0.24;
            let sitting = match *joint {
                Joint::Body => {
                    // Lower the pelvis to the fitted cover as both knees bend.
                    if let Some(seat) = fitted_seat {
                        t.translation += seat.horizontal() * blend;
                    }
                    let sitting_y = fitted_seat.map_or(-0.12, |seat| seat.hips_y() - 0.735);
                    t.translation.y = t.translation.y * (1. - blend) + sitting_y * blend;
                    t.translation.z += sit_stand_lean * 0.12;
                    Quat::from_rotation_y(gait.seat_heading) * Quat::from_rotation_x(sit_stand_lean)
                }
                Joint::Ankle(_) => Quat::from_rotation_x(-sit_stand_lean * 0.35),
                Joint::Head => {
                    let steer_gaze = if driver_arms.is_some() {
                        gait.driver_steer_rad * 0.22
                    } else {
                        0.0
                    };
                    let (gaze, tilt) = fitted_seat
                        .and_then(|s| s.watching())
                        .unwrap_or((steer_gaze, 0.06));
                    Quat::from_rotation_y(gaze) * Quat::from_rotation_x(tilt - sit_stand_lean * 0.5)
                }
                Joint::Shoulder(sign) => {
                    if let Some(arms) = driver_arms {
                        arms[usize::from(sign > 0.0)].0
                    } else if quiet_seat {
                        Quat::from_rotation_z(sign * 0.075) * Quat::from_rotation_x(-0.14)
                    } else {
                        Quat::from_rotation_z(sign * 0.12) * Quat::from_rotation_x(-0.51)
                    }
                }
                Joint::Elbow(sign) => {
                    if let Some(arms) = driver_arms {
                        arms[usize::from(sign > 0.0)].1
                    } else if quiet_seat {
                        // Bend the elbows towards the lap and leave the armrests clear.
                        Quat::from_rotation_z(-sign * 0.48) * Quat::from_rotation_x(-1.00)
                    } else {
                        Quat::from_rotation_x(-0.76)
                    }
                }
                Joint::Hip(_) => Quat::from_rotation_x(-1.32 - sit_stand_lean * 0.25),
                Joint::Knee(_) => Quat::from_rotation_x(1.43 + sit_stand_lean * 0.20),
            };
            t.rotation = t.rotation.slerp(sitting, blend);
        }
        if let Some(task) = working {
            let rotation = match (*joint, task.kind) {
                (Joint::Body, ActivityKind::Music) => {
                    Quat::from_rotation_y(furniture_heading(task.facing))
                }
                (Joint::Shoulder(side), ActivityKind::Music | ActivityKind::Study) => {
                    let stroke = (beat * 7. + side * 1.9).sin();
                    Quat::from_rotation_z(side * (0.08 + 0.045 * stroke))
                        * Quat::from_rotation_x(-0.65 - 0.075 * stroke)
                }
                (Joint::Elbow(side), ActivityKind::Music | ActivityKind::Study) => {
                    Quat::from_rotation_x(-0.83 + 0.10 * (beat * 7. + side * 1.9).sin())
                }
                (Joint::Head, ActivityKind::Music | ActivityKind::Study) => {
                    Quat::from_rotation_x(0.08)
                }
                (Joint::Elbow(side), ActivityKind::Dining) if side > 0. => {
                    let lift = (beat * 2.3).cos() * 0.5 + 0.5;
                    Quat::from_rotation_x(-0.84 - 0.92 * lift)
                }
                _ => continue,
            };
            let blend = if task.kind == ActivityKind::Music {
                1.
            } else {
                gait.seated
            };
            t.rotation = t.rotation.slerp(rotation, blend);
        }
        if carries_carton {
            match *joint {
                Joint::Shoulder(side) => {
                    t.rotation = Quat::from_rotation_z(side * 0.072) * Quat::from_rotation_x(-0.36);
                }
                Joint::Elbow(_) => t.rotation = Quat::from_rotation_x(-1.14),
                _ => {}
            }
        } else if gait.activity_blend > 0.0 || gait.media_blend > 0.0 {
            use sandbox_world::{
                ai::utility::LeisureActivity,
                routines::atomic::{AtomicKind, MediaChannel},
            };
            let act_beat = gait.activity_phase;
            let ab = gait.activity_blend * gait.activity_blend * (3.0 - 2.0 * gait.activity_blend);
            let active_for_pose = active_atomic_kind.or_else(|| match gait.last_activity_tag {
                Some(1) => Some(AtomicKind::WakeUp),
                Some(2) => Some(AtomicKind::ChangeClothes),
                Some(3) => Some(AtomicKind::BrushTeeth),
                Some(4) => Some(AtomicKind::MakeCoffeeMokaPot),
                Some(5) => Some(AtomicKind::PrepareBreakfast),
                Some(6) => Some(AtomicKind::EatMeal),
                Some(7) => Some(AtomicKind::DrinkTea),
                Some(8) => Some(AtomicKind::WorkShift),
                Some(9) => Some(AtomicKind::LeisureActivity(LeisureActivity::Karaoke)),
                Some(10) => Some(AtomicKind::LeisureActivity(LeisureActivity::Gyms)),
                Some(11) => Some(AtomicKind::LeisureActivity(LeisureActivity::Partying)),
                Some(12) => Some(AtomicKind::TakeShower),
                Some(13) => Some(AtomicKind::WashHands),
                Some(14) => Some(AtomicKind::LeisureActivity(LeisureActivity::Shopping)),
                _ => None,
            });
            let washing_hands_pose = is_wash_hands || gait.last_activity_tag == Some(13);
            let active_w6_pose = live_wave6_pose.or(gait.last_wave6_pose);
            if ab > 0.0
                && let Some(w6_pose) = active_w6_pose
                && w6_pose != Wave6PlayerFixturePose::WardrobeChange
            {
                let mut act_rot: Option<Quat> = None;
                let mut act_dy: Option<f32> = None;
                match w6_pose {
                    Wave6PlayerFixturePose::ClinicTreatment => {
                        let check = (act_beat * 1.9).sin() * 0.5 + 0.5;
                        match *joint {
                            Joint::Body => {
                                act_rot = Some(
                                    Quat::from_rotation_y(gait.visual_heading)
                                        * Quat::from_rotation_x(0.06),
                                );
                            }
                            Joint::Shoulder(side) if side < 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(0.18) * Quat::from_rotation_x(-0.56),
                                );
                            }
                            Joint::Elbow(side) if side < 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-1.12));
                            }
                            Joint::Shoulder(side) if side > 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(-0.20)
                                        * Quat::from_rotation_x(-0.46 - 0.24 * check),
                                );
                            }
                            Joint::Elbow(side) if side > 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-0.88 + 0.14 * check));
                            }
                            Joint::Head => {
                                act_rot = Some(
                                    Quat::from_rotation_x(0.20)
                                        * Quat::from_rotation_y((act_beat * 1.1).sin() * 0.08),
                                );
                            }
                            _ => {}
                        }
                    }
                    Wave6PlayerFixturePose::LaundryWash => {
                        let agitate = (act_beat * 4.4).sin();
                        match *joint {
                            Joint::Body => {
                                act_dy = Some(-0.02 + agitate * 0.008);
                                act_rot = Some(
                                    Quat::from_rotation_y(gait.visual_heading + agitate * 0.05)
                                        * Quat::from_rotation_x(0.14),
                                );
                            }
                            Joint::Shoulder(side) => {
                                act_rot = Some(
                                    Quat::from_rotation_z(-side * 0.16)
                                        * Quat::from_rotation_x(-0.62 - side * agitate * 0.18),
                                );
                            }
                            Joint::Elbow(side) => {
                                act_rot =
                                    Some(Quat::from_rotation_x(-0.98 + side * agitate * 0.20));
                            }
                            Joint::Head => {
                                act_rot = Some(
                                    Quat::from_rotation_x(0.24)
                                        * Quat::from_rotation_y(agitate * 0.05),
                                );
                            }
                            _ => {}
                        }
                    }
                    Wave6PlayerFixturePose::BankPostal => {
                        let sign = (act_beat * 5.0).sin();
                        match *joint {
                            Joint::Body => {
                                act_rot = Some(
                                    Quat::from_rotation_y(gait.visual_heading)
                                        * Quat::from_rotation_x(0.05),
                                );
                            }
                            Joint::Shoulder(side) if side < 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(0.18) * Quat::from_rotation_x(-0.58),
                                );
                            }
                            Joint::Elbow(side) if side < 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-1.08));
                            }
                            Joint::Shoulder(side) if side > 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(-0.22 + 0.07 * sign)
                                        * Quat::from_rotation_x(-0.64 - 0.08 * sign),
                                );
                            }
                            Joint::Elbow(side) if side > 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-1.12 + 0.10 * sign));
                            }
                            Joint::Head => {
                                act_rot = Some(
                                    Quat::from_rotation_x(0.18)
                                        * Quat::from_rotation_y((act_beat * 1.4).sin() * 0.10),
                                );
                            }
                            _ => {}
                        }
                    }
                    Wave6PlayerFixturePose::LibraryStudy => {
                        let page = if (act_beat * 0.35).fract() > 0.85 {
                            1.0_f32
                        } else {
                            0.0
                        };
                        match *joint {
                            Joint::Body => {
                                act_rot = Some(
                                    Quat::from_rotation_y(gait.visual_heading)
                                        * Quat::from_rotation_x(0.08),
                                );
                            }
                            Joint::Shoulder(side) => {
                                let turn = if side > 0.0 { page * 0.16 } else { 0.0 };
                                act_rot = Some(
                                    Quat::from_rotation_z(-side * 0.22)
                                        * Quat::from_rotation_x(-0.62 - turn),
                                );
                            }
                            Joint::Elbow(side) => {
                                let turn = if side > 0.0 { page * 0.20 } else { 0.0 };
                                act_rot = Some(Quat::from_rotation_x(-1.06 - turn));
                            }
                            Joint::Head => {
                                act_rot = Some(
                                    Quat::from_rotation_x(0.26)
                                        * Quat::from_rotation_y((act_beat * 1.2).sin() * 0.09),
                                );
                            }
                            _ => {}
                        }
                    }
                    Wave6PlayerFixturePose::CleanRestroom => {
                        let sweep = (act_beat * 3.4).sin();
                        match *joint {
                            Joint::Body => {
                                act_dy = Some(-0.02);
                                act_rot = Some(
                                    Quat::from_rotation_y(gait.visual_heading + sweep * 0.22)
                                        * Quat::from_rotation_x(0.15)
                                        * Quat::from_rotation_z(-sweep * 0.04),
                                );
                            }
                            Joint::Shoulder(side) if side < 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(0.16 + sweep * 0.12)
                                        * Quat::from_rotation_x(-0.68 - sweep * 0.14),
                                );
                            }
                            Joint::Elbow(side) if side < 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-1.02 + sweep * 0.10));
                            }
                            Joint::Shoulder(side) if side > 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(-0.20 + sweep * 0.14)
                                        * Quat::from_rotation_x(-0.42 + sweep * 0.16),
                                );
                            }
                            Joint::Elbow(side) if side > 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-0.86 - sweep * 0.10));
                            }
                            Joint::Head => {
                                act_rot = Some(
                                    Quat::from_rotation_x(0.26)
                                        * Quat::from_rotation_y(sweep * 0.10),
                                );
                            }
                            _ => {}
                        }
                    }
                    Wave6PlayerFixturePose::RepairUtility => {
                        let ratchet = (act_beat * 6.5).sin();
                        match *joint {
                            Joint::Body => {
                                act_dy = Some(-0.22);
                                act_rot = Some(
                                    Quat::from_rotation_y(gait.visual_heading + ratchet * 0.03)
                                        * Quat::from_rotation_x(0.16),
                                );
                            }
                            Joint::Hip(_) => act_rot = Some(Quat::from_rotation_x(-0.52)),
                            Joint::Knee(_) => act_rot = Some(Quat::from_rotation_x(0.95)),
                            Joint::Shoulder(side) if side < 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(0.18) * Quat::from_rotation_x(-0.64),
                                );
                            }
                            Joint::Elbow(side) if side < 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-0.92));
                            }
                            Joint::Shoulder(side) if side > 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(-0.18)
                                        * Quat::from_rotation_x(-0.68 - ratchet * 0.10),
                                );
                            }
                            Joint::Elbow(side) if side > 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-0.98 - ratchet * 0.18));
                            }
                            Joint::Head => act_rot = Some(Quat::from_rotation_x(0.18)),
                            _ => {}
                        }
                    }
                    Wave6PlayerFixturePose::WardrobeChange => {}
                }
                if let Some(dy) = act_dy {
                    t.translation.y = t.translation.y * (1.0 - ab) + dy * ab;
                }
                if let Some(rot) = act_rot {
                    t.rotation = t.rotation.slerp(rot, ab);
                }
            } else if ab > 0.0
                && let Some(kind) = active_for_pose
            {
                let mut act_rot: Option<Quat> = None;
                let mut act_dy: Option<f32> = None;
                match kind {
                    AtomicKind::WakeUp => {
                        let reach_up = ((act_beat * 1.65).sin() * 0.5 + 0.5).powf(0.8);
                        match *joint {
                            Joint::Body => {
                                act_rot = Some(
                                    Quat::from_rotation_y(gait.visual_heading)
                                        * Quat::from_rotation_x(-0.10 * reach_up),
                                );
                                act_dy = Some(0.02 * reach_up);
                            }
                            Joint::Shoulder(side) => {
                                act_rot = Some(
                                    Quat::from_rotation_z(side * (0.28 + 0.34 * reach_up))
                                        * Quat::from_rotation_x(-0.95 - 1.25 * reach_up),
                                );
                            }
                            Joint::Elbow(_) => {
                                act_rot = Some(Quat::from_rotation_x(-0.42 + 0.24 * reach_up));
                            }
                            Joint::Head => {
                                act_rot = Some(
                                    Quat::from_rotation_x(-0.22 * reach_up)
                                        * Quat::from_rotation_z((act_beat * 0.9).sin() * 0.10),
                                );
                            }
                            _ => {}
                        }
                    }
                    AtomicKind::ChangeClothes => {
                        let adjust = (act_beat * 4.4).sin();
                        match *joint {
                            Joint::Body => {
                                act_rot = Some(
                                    Quat::from_rotation_y(gait.visual_heading + adjust * 0.32)
                                        * Quat::from_rotation_z(adjust * 0.05),
                                );
                            }
                            Joint::Shoulder(side) => {
                                act_rot = Some(
                                    Quat::from_rotation_z(side * (0.34 + 0.18 * adjust))
                                        * Quat::from_rotation_x(-0.55 - 0.18 * side * adjust),
                                );
                            }
                            Joint::Elbow(_) => act_rot = Some(Quat::from_rotation_x(-0.92)),
                            Joint::Head => act_rot = Some(Quat::from_rotation_x(0.16)),
                            _ => {}
                        }
                    }
                    AtomicKind::WashHands | AtomicKind::BrushTeeth if washing_hands_pose => {
                        let lather = (act_beat * 7.4).sin();
                        let rinse = (act_beat * 7.4).cos();
                        match *joint {
                            Joint::Body => {
                                act_rot = Some(
                                    Quat::from_rotation_y(gait.visual_heading)
                                        * Quat::from_rotation_x(0.11),
                                );
                            }
                            Joint::Shoulder(side) => {
                                act_rot = Some(
                                    Quat::from_rotation_z(-side * 0.24)
                                        * Quat::from_rotation_x(-0.62 + side * lather * 0.08),
                                );
                            }
                            Joint::Elbow(side) => {
                                act_rot = Some(
                                    Quat::from_rotation_x(-1.14 + side * rinse * 0.14)
                                        * Quat::from_rotation_z(-side * 0.28),
                                );
                            }
                            Joint::Head => {
                                act_rot = Some(
                                    Quat::from_rotation_x(0.24)
                                        * Quat::from_rotation_y(lather * 0.06),
                                );
                            }
                            _ => {}
                        }
                    }
                    AtomicKind::BrushTeeth => match *joint {
                        Joint::Body => {
                            act_rot = Some(
                                Quat::from_rotation_y(gait.visual_heading)
                                    * Quat::from_rotation_x(0.09),
                            );
                        }
                        Joint::Shoulder(side) if side > 0.0 => {
                            act_rot = Some(
                                Quat::from_rotation_z(-0.26)
                                    * Quat::from_rotation_x(-1.08 + (act_beat * 14.0).cos() * 0.04),
                            );
                        }
                        Joint::Elbow(side) if side > 0.0 => {
                            act_rot = Some(
                                Quat::from_rotation_x(-1.42)
                                    * Quat::from_rotation_z((act_beat * 14.0).sin() * 0.22),
                            );
                        }
                        Joint::Head => {
                            act_rot = Some(
                                Quat::from_rotation_y((act_beat * 1.8).sin() * 0.18)
                                    * Quat::from_rotation_x(0.06),
                            );
                        }
                        _ => {}
                    },
                    AtomicKind::MakeCoffeeMokaPot => {
                        let pour = ((act_beat * 1.45).sin() * 0.5 + 0.5).powf(1.2);
                        match *joint {
                            Joint::Body => {
                                act_rot = Some(
                                    Quat::from_rotation_y(gait.visual_heading)
                                        * Quat::from_rotation_x(0.08),
                                );
                            }
                            Joint::Shoulder(side) if side < 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(0.18) * Quat::from_rotation_x(-0.52),
                                );
                            }
                            Joint::Elbow(side) if side < 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-1.02));
                            }
                            Joint::Shoulder(side) if side > 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(-0.22 - 0.10 * pour)
                                        * Quat::from_rotation_x(-0.68 - 0.26 * pour),
                                );
                            }
                            Joint::Elbow(side) if side > 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-0.98 - 0.20 * pour));
                            }
                            Joint::Head => act_rot = Some(Quat::from_rotation_x(0.22)),
                            _ => {}
                        }
                    }
                    AtomicKind::PrepareBreakfast | AtomicKind::PrepareBreakfastVariant(_) => {
                        let angle = act_beat * 3.8;
                        let stir_x = angle.cos();
                        let stir_z = angle.sin();
                        match *joint {
                            Joint::Body => {
                                act_rot = Some(
                                    Quat::from_rotation_y(gait.visual_heading + stir_x * 0.04)
                                        * Quat::from_rotation_x(0.11),
                                );
                            }
                            Joint::Shoulder(side) if side < 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(0.16) * Quat::from_rotation_x(-0.56),
                                );
                            }
                            Joint::Elbow(side) if side < 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-0.98));
                            }
                            Joint::Shoulder(side) if side > 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(-0.22 + 0.14 * stir_x)
                                        * Quat::from_rotation_x(-0.68 - 0.14 * stir_z),
                                );
                            }
                            Joint::Elbow(side) if side > 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-1.02 + 0.12 * stir_z));
                            }
                            Joint::Head => act_rot = Some(Quat::from_rotation_x(0.24)),
                            _ => {}
                        }
                    }
                    AtomicKind::EatMeal
                    | AtomicKind::LunchBreak
                    | AtomicKind::LeisureActivity(LeisureActivity::Restaurants) => {
                        let cyc = (act_beat * 0.42).fract();
                        let (lift, chew) = if cyc < 0.22 {
                            (0.0, 0.0)
                        } else if cyc < 0.44 {
                            let u = (cyc - 0.22) / 0.22;
                            (u * u * (3.0 - 2.0 * u), 0.0)
                        } else if cyc < 0.64 {
                            (1.0, ((cyc - 0.44) * 30.0).sin())
                        } else if cyc < 0.84 {
                            let u = 1.0 - (cyc - 0.64) / 0.20;
                            (u * u * (3.0 - 2.0 * u), ((cyc - 0.64) * 26.0).sin() * 0.7)
                        } else {
                            (0.0, ((cyc - 0.84) * 24.0).sin() * 0.4)
                        };
                        let scoop = if cyc < 0.22 {
                            (cyc / 0.22 * std::f32::consts::TAU).sin() * 0.10
                        } else {
                            0.0
                        };
                        match *joint {
                            Joint::Body => {
                                act_rot = Some(
                                    Quat::from_rotation_y(gait.visual_heading)
                                        * Quat::from_rotation_x(0.05 + 0.04 * lift),
                                );
                            }
                            Joint::Shoulder(side) if side < 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(0.18) * Quat::from_rotation_x(-0.54),
                                );
                            }
                            Joint::Elbow(side) if side < 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-1.02));
                            }
                            Joint::Shoulder(side) if side > 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(-0.24 - 0.08 * lift + scoop)
                                        * Quat::from_rotation_x(-0.56 - 0.48 * lift),
                                );
                            }
                            Joint::Elbow(side) if side > 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-0.92 - 0.76 * lift));
                            }
                            Joint::Head => {
                                let gaze = near_npc_yaw.unwrap_or(0.0) * (1.0 - lift * 0.6);
                                act_rot = Some(
                                    Quat::from_rotation_y(gaze)
                                        * Quat::from_rotation_x(0.14 - 0.08 * lift + 0.035 * chew),
                                );
                            }
                            _ => {}
                        }
                    }
                    AtomicKind::MakeCoffeeElectric
                    | AtomicKind::DrinkTea
                    | AtomicKind::DrinkWater
                    | AtomicKind::RecreationBreak => {
                        let cyc = (act_beat * 0.36).fract();
                        let sip = if cyc < 0.30 {
                            let u = cyc / 0.30;
                            u * u * (3.0 - 2.0 * u)
                        } else if cyc < 0.52 {
                            1.0
                        } else if cyc < 0.80 {
                            let u = 1.0 - (cyc - 0.52) / 0.28;
                            u * u * (3.0 - 2.0 * u)
                        } else {
                            0.0
                        };
                        match *joint {
                            Joint::Shoulder(side) if side > 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(-0.24)
                                        * Quat::from_rotation_x(-0.58 - 0.44 * sip),
                                );
                            }
                            Joint::Elbow(side) if side > 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-0.94 - 0.64 * sip));
                            }
                            Joint::Head => {
                                let gaze = near_npc_yaw.unwrap_or(0.0);
                                act_rot = Some(
                                    Quat::from_rotation_y(gaze)
                                        * Quat::from_rotation_x(0.06 - 0.14 * sip),
                                );
                            }
                            _ => {}
                        }
                    }
                    AtomicKind::WorkShift | AtomicKind::ClockIn | AtomicKind::ClockOut => {
                        let talking = near_npc_yaw.is_some();
                        let check = (act_beat * 4.2).sin();
                        match *joint {
                            Joint::Shoulder(side) if side < 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(0.16) * Quat::from_rotation_x(-0.56),
                                );
                            }
                            Joint::Elbow(side) if side < 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-1.02));
                            }
                            Joint::Shoulder(side) if side > 0.0 => {
                                let talk_wave = if talking {
                                    (act_beat * 3.1).sin() * 0.22
                                } else {
                                    0.0
                                };
                                act_rot = Some(
                                    Quat::from_rotation_z(-0.22 + 0.08 * check)
                                        * Quat::from_rotation_x(-0.62 - 0.10 * check - talk_wave),
                                );
                            }
                            Joint::Elbow(side) if side > 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-1.08 + 0.12 * check));
                            }
                            Joint::Head => {
                                if let Some(gaze) = near_npc_yaw {
                                    act_rot = Some(
                                        Quat::from_rotation_y(gaze)
                                            * Quat::from_rotation_x(
                                                0.06 + 0.06 * (act_beat * 2.8).sin(),
                                            ),
                                    );
                                } else {
                                    act_rot = Some(
                                        Quat::from_rotation_x(0.19)
                                            * Quat::from_rotation_y((act_beat * 1.1).sin() * 0.12),
                                    );
                                }
                            }
                            _ => {}
                        }
                    }
                    AtomicKind::LeisureActivity(LeisureActivity::Karaoke) => match *joint {
                        Joint::Body => {
                            let sway = (act_beat * 2.6).sin();
                            act_rot = Some(
                                Quat::from_rotation_y(gait.visual_heading + sway * 0.14)
                                    * Quat::from_rotation_z(sway * 0.05)
                                    * Quat::from_rotation_x(-0.04),
                            );
                        }
                        Joint::Shoulder(side) if side > 0.0 => {
                            act_rot = Some(
                                Quat::from_rotation_z(-0.26)
                                    * Quat::from_rotation_x(-1.02 - 0.10 * (act_beat * 4.2).sin()),
                            );
                        }
                        Joint::Elbow(side) if side > 0.0 => {
                            act_rot = Some(Quat::from_rotation_x(-1.38));
                        }
                        Joint::Shoulder(side) if side < 0.0 => {
                            let express = (act_beat * 2.6).cos();
                            act_rot = Some(
                                Quat::from_rotation_z(-0.34 - 0.22 * express)
                                    * Quat::from_rotation_x(-0.55 - 0.30 * express),
                            );
                        }
                        Joint::Elbow(side) if side < 0.0 => {
                            act_rot = Some(Quat::from_rotation_x(-0.72));
                        }
                        Joint::Head => {
                            act_rot = Some(
                                Quat::from_rotation_y((act_beat * 2.6).sin() * 0.26)
                                    * Quat::from_rotation_x(-0.08 + 0.07 * (act_beat * 5.2).sin()),
                            );
                        }
                        _ => {}
                    },
                    AtomicKind::LeisureActivity(
                        LeisureActivity::Gyms | LeisureActivity::Sports,
                    ) => {
                        let curl_r = (act_beat * 3.4).sin() * 0.5 + 0.5;
                        let curl_l = (act_beat * 3.4 + std::f32::consts::PI).sin() * 0.5 + 0.5;
                        let dip = (act_beat * 6.8).sin() * 0.5 + 0.5;
                        match *joint {
                            Joint::Body => {
                                act_dy = Some(-0.025 * dip);
                                act_rot = Some(
                                    Quat::from_rotation_y(
                                        gait.visual_heading + (curl_r - curl_l) * 0.07,
                                    ) * Quat::from_rotation_x(0.06),
                                );
                            }
                            Joint::Shoulder(side) => {
                                let c = if side > 0.0 { curl_r } else { curl_l };
                                act_rot = Some(
                                    Quat::from_rotation_z(side * 0.16)
                                        * Quat::from_rotation_x(-0.18 - 0.16 * c),
                                );
                            }
                            Joint::Elbow(side) => {
                                let c = if side > 0.0 { curl_r } else { curl_l };
                                act_rot = Some(Quat::from_rotation_x(-0.24 - 1.62 * c));
                            }
                            Joint::Hip(_) => act_rot = Some(Quat::from_rotation_x(-0.12 * dip)),
                            Joint::Knee(_) => act_rot = Some(Quat::from_rotation_x(0.24 * dip)),
                            _ => {}
                        }
                    }
                    AtomicKind::LeisureActivity(LeisureActivity::Partying) => {
                        let groove = (act_beat * 5.0).sin();
                        match *joint {
                            Joint::Body => {
                                act_dy = Some(groove.abs() * 0.032);
                                act_rot = Some(
                                    Quat::from_rotation_y(gait.visual_heading + groove * 0.16)
                                        * Quat::from_rotation_z(groove * 0.06),
                                );
                            }
                            Joint::Shoulder(side) => {
                                let b = (act_beat * 5.0 + side * 1.4).sin();
                                act_rot = Some(
                                    Quat::from_rotation_z(side * (0.28 + 0.22 * b))
                                        * Quat::from_rotation_x(-0.82 - 0.34 * b),
                                );
                            }
                            Joint::Elbow(_) => act_rot = Some(Quat::from_rotation_x(-0.96)),
                            Joint::Head => {
                                act_rot = Some(
                                    Quat::from_rotation_z(groove * 0.12)
                                        * Quat::from_rotation_x((act_beat * 10.0).sin() * 0.05),
                                );
                            }
                            _ => {}
                        }
                    }
                    AtomicKind::LeisureActivity(LeisureActivity::Shopping) => {
                        let reach = (((act_beat * 0.85).sin() - 0.10).max(0.0) / 0.90).powf(1.2);
                        match *joint {
                            Joint::Body => {
                                act_rot = Some(
                                    Quat::from_rotation_y(
                                        gait.visual_heading + (act_beat * 0.7).sin() * 0.12,
                                    ) * Quat::from_rotation_x(0.04 * reach),
                                );
                            }
                            Joint::Shoulder(side) if side > 0.0 => {
                                act_rot = Some(
                                    Quat::from_rotation_z(-0.18)
                                        * Quat::from_rotation_x(-0.24 - 0.72 * reach),
                                );
                            }
                            Joint::Elbow(side) if side > 0.0 => {
                                act_rot = Some(Quat::from_rotation_x(-0.34 - 0.68 * reach));
                            }
                            Joint::Head => {
                                act_rot = Some(
                                    Quat::from_rotation_y((act_beat * 0.9).sin() * 0.26)
                                        * Quat::from_rotation_x(0.08 - 0.14 * reach),
                                );
                            }
                            _ => {}
                        }
                    }
                    AtomicKind::TakeShower => match *joint {
                        Joint::Body => {
                            act_rot = Some(
                                Quat::from_rotation_y(
                                    gait.visual_heading + (act_beat * 1.4).sin() * 0.12,
                                ) * Quat::from_rotation_x(-0.04),
                            );
                        }
                        Joint::Shoulder(side) => {
                            let scrub = (act_beat * 4.8 + side * 1.6).sin();
                            act_rot = Some(
                                Quat::from_rotation_z(side * (0.28 + 0.12 * scrub))
                                    * Quat::from_rotation_x(-1.25 - 0.28 * scrub),
                            );
                        }
                        Joint::Elbow(side) => {
                            let scrub = (act_beat * 4.8 + side * 1.6).cos();
                            act_rot = Some(Quat::from_rotation_x(-1.42 - 0.22 * scrub));
                        }
                        Joint::Head => {
                            act_rot =
                                Some(Quat::from_rotation_x(-0.14 + (act_beat * 2.4).sin() * 0.08));
                        }
                        _ => {}
                    },
                    _ => {}
                }
                if let Some(dy) = act_dy {
                    t.translation.y = t.translation.y * (1.0 - ab) + dy * ab;
                }
                if let Some(rot) = act_rot {
                    t.rotation = t.rotation.slerp(rot, ab);
                }
            }
            let mb = gait.media_blend * gait.media_blend * (3.0 - 2.0 * gait.media_blend);
            let media_ch = routine_opt
                .as_ref()
                .map(|r| r.media.channel)
                .filter(|c| !matches!(c, MediaChannel::None))
                .or(gait.last_media);
            if mb > 0.0
                && let Some(ch) = media_ch
            {
                let med_rot = match ch {
                    MediaChannel::Reading(_) => {
                        let pt_frac = (beat * 0.28).fract();
                        let page_turn = if pt_frac > 0.86 {
                            ((pt_frac - 0.86) / 0.14 * std::f32::consts::PI).sin()
                        } else {
                            0.0
                        };
                        match *joint {
                            Joint::Shoulder(side) => {
                                let extra = if side > 0.0 { page_turn * 0.18 } else { 0.0 };
                                Some(
                                    Quat::from_rotation_z(-side * 0.22)
                                        * Quat::from_rotation_x(-0.62 - extra),
                                )
                            }
                            Joint::Elbow(side) => {
                                let extra = if side > 0.0 { page_turn * 0.24 } else { 0.0 };
                                Some(Quat::from_rotation_x(-1.04 - extra))
                            }
                            Joint::Head => Some(
                                Quat::from_rotation_x(0.26)
                                    * Quat::from_rotation_y((beat * 1.3).sin() * 0.09),
                            ),
                            _ => None,
                        }
                    }
                    MediaChannel::HandheldGame(_) => {
                        let twitch = (beat * 8.5).sin() * 0.03;
                        match *joint {
                            Joint::Shoulder(side) => Some(
                                Quat::from_rotation_z(-side * 0.24)
                                    * Quat::from_rotation_x(-0.64 + side * twitch),
                            ),
                            Joint::Elbow(_) => Some(Quat::from_rotation_x(-1.08)),
                            Joint::Head => Some(
                                Quat::from_rotation_x(0.28)
                                    * Quat::from_rotation_z((beat * 2.2).sin() * 0.06),
                            ),
                            _ => None,
                        }
                    }
                    MediaChannel::Headphones(_) => match *joint {
                        Joint::Body => {
                            Some(t.rotation * Quat::from_rotation_z((beat * 2.7).sin() * 0.03))
                        }
                        Joint::Head => Some(
                            Quat::from_rotation_x(0.11 * (beat * 5.4).sin())
                                * Quat::from_rotation_z(0.07 * (beat * 2.7).sin()),
                        ),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(rot) = med_rot {
                    t.rotation = t.rotation.slerp(rot, mb);
                }
            }
        }

        // Subtle standing lower-body weight shift during stationary routines so legs look alive.
        if gait.activity_blend > 0.05
            && gait.strength < 0.08
            && gait.seated < 0.05
            && gait.sleep_blend < 0.05
            && gait.toilet_blend < 0.05
        {
            let shift = (beat * 0.95).sin() * gait.activity_blend;
            match *joint {
                Joint::Hip(side) => {
                    let flex = (-0.045 - side * shift * 0.04).clamp(-0.10, 0.02);
                    t.rotation *= Quat::from_rotation_x(flex);
                }
                Joint::Knee(side) => {
                    let bend = (0.07 + side * shift * 0.06).max(0.0);
                    t.rotation *= Quat::from_rotation_x(bend);
                }
                Joint::Ankle(side) => {
                    let comp = (-0.025 - side * shift * 0.02).clamp(-0.06, 0.01);
                    t.rotation *= Quat::from_rotation_x(comp);
                }
                _ => {}
            }
        }

        // Smoothly blended seated toilet pose aligned outward along the fixture facing.
        if gait.toilet_blend > 0.0 {
            let b = gait.toilet_blend * gait.toilet_blend * (3.0 - 2.0 * gait.toilet_blend);
            let target = match *joint {
                Joint::Body => {
                    t.translation.y = t.translation.y * (1.0 - b) - 0.14 * b;
                    Quat::from_rotation_y(toilet_yaw) * Quat::from_rotation_x(0.14)
                }
                Joint::Head => Quat::from_rotation_x(0.16),
                Joint::Shoulder(side) => {
                    Quat::from_rotation_z(side * 0.12) * Quat::from_rotation_x(-0.56)
                }
                Joint::Elbow(_) => Quat::from_rotation_x(-0.88),
                Joint::Hip(_) => Quat::from_rotation_x(-1.28),
                Joint::Knee(_) => Quat::from_rotation_x(1.38),
                Joint::Ankle(_) => Quat::IDENTITY,
            };
            t.rotation = t.rotation.slerp(target, b);
        }

        // Smoothly blended, centered, non-clipping Sleep pose with slow deep breathing.
        if gait.sleep_blend > 0.0 {
            let b = gait.sleep_blend * gait.sleep_blend * (3.0 - 2.0 * gait.sleep_blend);
            let sleep_breath = (beat * 1.25).sin();
            let rest_y = fitted_bed.map_or(if on_bed { 0.34 } else { 0.16 }, |bed| bed.hips_y())
                + sleep_breath * 0.006;
            let shift_z = if on_bed { 0.16 } else { 0.22 };
            let facing = Quat::from_rotation_y(sleep_yaw);
            let target = match *joint {
                Joint::Body => {
                    let centered =
                        fitted_bed.map_or(facing * Vec3::Z * shift_z, |bed| bed.horizontal()) * b;
                    t.translation.x = t.translation.x * (1.0 - b) + centered.x;
                    t.translation.z = t.translation.z * (1.0 - b) + centered.z;
                    t.translation.y = t.translation.y * (1.0 - b) + rest_y * b;
                    facing * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
                }
                Joint::Head => {
                    Quat::from_rotation_y(0.22) * Quat::from_rotation_x(0.06 + sleep_breath * 0.02)
                }
                Joint::Shoulder(side) => {
                    Quat::from_rotation_z(-side * 0.14)
                        * Quat::from_rotation_x(-0.18 - sleep_breath * 0.03)
                }
                Joint::Elbow(_) => Quat::from_rotation_x(-0.78),
                Joint::Hip(side) => {
                    Quat::from_rotation_x(-0.16 - if side > 0.0 { 0.08 } else { 0.0 })
                }
                Joint::Knee(side) => {
                    Quat::from_rotation_x(0.28 + if side > 0.0 { 0.14 } else { 0.0 })
                }
                Joint::Ankle(_) => Quat::from_rotation_x(0.18),
            };
            t.rotation = t.rotation.slerp(target, b);
        }
    }

    // Sample all 12 final logical joint transforms (capturing early-continue poses such as
    // `plant`, `pushing`, `reach`, `throwing`, and `working`) for legacy prop leveling & CC0 72j mapping.
    let mut body_trans = Vec3::ZERO;
    let mut head_rot = Quat::IDENTITY;
    let mut shoulder_trans_y = [1.201_f32; 2];
    let mut hip_rot = [Quat::IDENTITY; 2];
    let mut knee_rot = [Quat::IDENTITY; 2];
    let mut ankle_rot = [Quat::IDENTITY; 2];
    for (joint, t) in &joints {
        match *joint {
            Joint::Body => {
                body_trans = t.translation;
                body_rot = t.rotation;
            }
            Joint::Head => head_rot = t.rotation,
            Joint::Shoulder(side) => {
                let idx = usize::from(side > 0.0);
                shoulder_rot[idx] = t.rotation;
                shoulder_trans_y[idx] = t.translation.y;
            }
            Joint::Elbow(side) => elbow_rot[usize::from(side > 0.0)] = t.rotation,
            Joint::Hip(side) => hip_rot[usize::from(side > 0.0)] = t.rotation,
            Joint::Knee(side) => knee_rot[usize::from(side > 0.0)] = t.rotation,
            Joint::Ankle(side) => ankle_rot[usize::from(side > 0.0)] = t.rotation,
        }
    }

    // Counter-rotate gravity-leveled hand props (headless/legacy fallback before CC0 re-socketing).
    let moka_pour_01 = if matches!(
        active_atomic_kind,
        Some(sandbox_world::routines::atomic::AtomicKind::MakeCoffeeMokaPot)
    ) {
        ((gait.activity_phase * 1.45).sin() * 0.5 + 0.5).powf(1.2)
    } else {
        0.0
    };
    let pour_tilt = if moka_pour_01 > 0.0 {
        Quat::from_rotation_z(0.58 * moka_pour_01)
    } else {
        Quat::IDENTITY
    };
    let fwd_xz = (body_rot * Vec3::Z).xz();
    let body_yaw = if fwd_xz.length_squared() > 1e-5 {
        Quat::from_rotation_y(fwd_xz.x.atan2(fwd_xz.y))
    } else {
        Quat::from_rotation_y(gait.visual_heading)
    };
    for (anchor, mut pt) in &mut prop_anchors {
        pt.translation = anchor.palm;
        let idx = usize::from(anchor.side > 0.0);
        if anchor.level_world_up {
            let extra = if anchor.kind == RoutinePropKind::MokaPot {
                anchor.extra * pour_tilt
            } else {
                anchor.extra
            };
            pt.rotation =
                (body_rot * shoulder_rot[idx] * elbow_rot[idx]).inverse() * body_yaw * extra;
        } else {
            pt.rotation = anchor.extra;
        }
    }

    // Publish complete 72-joint CC0 v3 `LOD0` anatomical pose onto `ExplorerView` for `explorer_skin::sync`.
    if let Ok((_, Some(mut cc0_pose))) = root.single_mut() {
        use sandbox_world::{
            ai::utility::LeisureActivity,
            routines::atomic::{AtomicKind, MediaChannel},
            site_cast_sim::ActorPosture,
        };
        let (body_yaw_e, body_pitch_e, body_roll_e) = body_rot.to_euler(EulerRot::YXZ);
        let (head_yaw, head_pitch, head_roll) = head_rot.to_euler(EulerRot::YXZ);

        let (
            root_yaw,
            root_offset,
            hips_delta_pos,
            hips_delta_rot,
            torso_pitch,
            torso_yaw,
            torso_roll,
            chest_breath,
            legs,
            world_ankle_dorsi,
        ) = if gait.sleep_blend > 0.0 {
            let b = gait.sleep_blend * gait.sleep_blend * (3.0 - 2.0 * gait.sleep_blend);
            let sleep_breath = (beat * 1.25).sin();
            (
                lerp_angle(gait.visual_heading, sleep_yaw, b),
                fitted_bed.map_or(Vec3::ZERO, |bed| bed.horizontal() * b),
                Vec3::new(
                    0.0,
                    (fitted_bed.map_or(if on_bed { -0.48 } else { -0.72 }, |bed| {
                        bed.hips_y() - walk::CC0_HIPS_REST_Y
                    }) + sleep_breath * 0.006)
                        * b,
                    fitted_bed.map_or(if on_bed { 0.16 } else { 0.22 }, |_| 0.) * b,
                ),
                Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2 * b),
                0.02 * b,
                0.0,
                0.0,
                sleep_breath * 0.032,
                [
                    [0.16 * b, 0.28 * b, -0.16 * b, 0.0, 0.04 * b],
                    [0.24 * b, 0.42 * b, -0.16 * b, 0.0, 0.04 * b],
                ],
                [-0.16 * b, -0.16 * b],
            )
        } else if let Some(cc0_walk) = cc0_locomotion
            && plant.is_none()
            && pushing.is_none()
            && reach.is_none()
            && throwing.is_none()
            && gait.seated == 0.0
            && gait.toilet_blend == 0.0
        {
            // M4 contrapposto idle blends seamlessly when `walk.blend() < 1.0`.
            let w_idle = (1.0 - gait.walk.blend()).clamp(0.0, 1.0);
            let contrapposto_side = (beat * 0.35).sin().clamp(-1.0, 1.0);
            let idle_sway_x = contrapposto_side * 0.018 * w_idle;
            let idle_hip_roll = contrapposto_side * 0.048 * w_idle;
            let idle_spine_roll = -contrapposto_side * 0.040 * w_idle;
            let left_unloaded = (-contrapposto_side).max(0.0);
            let right_unloaded = contrapposto_side.max(0.0);
            let splay_l = (-0.055 + 0.028 * left_unloaded) * w_idle;
            let splay_r = (-0.055 + 0.028 * right_unloaded) * w_idle;
            let knee_idle_l = (0.042 + 0.125 * left_unloaded) * w_idle;
            let knee_idle_r = (0.042 + 0.125 * right_unloaded) * w_idle;
            (
                gait.visual_heading,
                Vec3::ZERO,
                Vec3::new(
                    cc0_walk.pelvis_sway_x + idle_sway_x,
                    cc0_walk.pelvis_dy + cc0_walk.pelvis_vault_dy * 0.45 + idle_breath * 0.004,
                    0.0,
                ),
                (Quat::from_rotation_y(cc0_walk.pelvis_yaw) * Quat::from_rotation_z(idle_hip_roll))
                    .normalize(),
                body_pitch_e,
                // M6 correct-sign counter-twist: `-pelvis_yaw` = `+cos(tau)`, matching arm swing!
                -cc0_walk.pelvis_yaw * 1.18,
                body_roll_e + idle_spine_roll,
                idle_breath * 0.026,
                [
                    [
                        cc0_walk.legs[0][0] + knee_idle_l * 0.48,
                        cc0_walk.legs[0][1].max(knee_idle_l),
                        cc0_walk.legs[0][2],
                        cc0_walk.legs[0][3],
                        splay_l,
                    ],
                    [
                        cc0_walk.legs[1][0] + knee_idle_r * 0.48,
                        cc0_walk.legs[1][1].max(knee_idle_r),
                        cc0_walk.legs[1][2],
                        cc0_walk.legs[1][3],
                        splay_r,
                    ],
                ],
                cc0_walk.world_ankle_rocker,
            )
        } else if gait.seated > 0.0 || gait.toilet_blend > 0.0 {
            let seat_b = gait.seated * gait.seated * (3.0 - 2.0 * gait.seated);
            let toilet_b = gait.toilet_blend * gait.toilet_blend * (3.0 - 2.0 * gait.toilet_blend);
            let sit_w = seat_b.max(toilet_b);
            let sit_stand_lean = (gait.seated * std::f32::consts::PI).sin() * 0.24;
            let ry = if toilet_b > 0.01 {
                lerp_angle(body_yaw_e, toilet_yaw, toilet_b)
            } else if let Some(seat) = fitted_seat {
                lerp_angle(body_yaw_e, seat.yaw, seat_b)
            } else {
                body_yaw_e
            };
            // M5 floor-contact seated IK: sit ON cushion (`seat_y + 0.095`) and plant feet flush (`0 mm` toe clip!).
            let drop = if toilet_b > seat_b {
                -0.38 * toilet_b
            } else {
                fitted_seat.map_or(-0.34, |seat| seat.hips_y() - walk::CC0_HIPS_REST_Y) * seat_b
            };
            let hips_y_seated = (walk::CC0_HIPS_REST_Y + drop).max(0.46);
            let (ik_hip, ik_knee, ik_ankle_w) =
                crate::unified_motion::solve_seated_floor_contact_leg_ik(
                    hips_y_seated,
                    0.0,
                    walk::CC0_ANKLE_Y,
                    walk::CC0_THIGH_LEN,
                    walk::CC0_SHIN_LEN,
                    0.33,
                );
            let sit_legs = [
                [
                    ik_hip * sit_w,
                    ik_knee * sit_w,
                    0.0,
                    0.0,
                    0.08 * sit_w, // Outward-positive M5 thigh splay!
                ],
                [ik_hip * sit_w, ik_knee * sit_w, 0.0, 0.0, 0.08 * sit_w],
            ];
            (
                ry,
                fitted_seat.map_or(Vec3::ZERO, |seat| seat.horizontal() * seat_b),
                Vec3::new(
                    0.0,
                    drop,
                    fitted_seat.map_or(0.03, |_| 0.) * sit_w + sit_stand_lean * 0.10,
                ),
                Quat::IDENTITY,
                body_pitch_e,
                0.0,
                body_roll_e,
                idle_breath * 0.024,
                sit_legs,
                [ik_ankle_w, ik_ankle_w],
            )
        } else {
            let legacy_pelvis = body_trans + body_rot * Vec3::new(0.0, 0.735, 0.0);
            let local_pelvis = Quat::from_rotation_y(-body_yaw_e) * legacy_pelvis;
            let cc0_pelvis_y = (local_pelvis.y * (walk::CC0_HIP_Y / 0.735)).clamp(0.28, 1.08);
            let hip_compensates_lean = plant.is_some() || pushing.is_some() || reach.is_some();
            let pose_legs = std::array::from_fn(|i| {
                let hx = hip_rot[i].to_euler(EulerRot::YXZ).1;
                let kx = knee_rot[i].to_euler(EulerRot::YXZ).1;
                let ax = ankle_rot[i].to_euler(EulerRot::YXZ).1;
                let thigh_fwd = if hip_compensates_lean {
                    -(body_pitch_e + hx)
                } else {
                    -hx
                };
                [thigh_fwd, kx.max(0.0), -ax, 0.0, 0.0]
            });
            (
                body_yaw_e,
                Quat::from_rotation_y(body_yaw_e)
                    * Vec3::new(local_pelvis.x, 0.0, local_pelvis.z * 1.05),
                Vec3::new(0.0, cc0_pelvis_y - walk::CC0_HIPS_REST_Y, 0.0),
                Quat::IDENTITY,
                body_pitch_e,
                0.0,
                body_roll_e,
                idle_breath * 0.026,
                pose_legs,
                [0.0, 0.0],
            )
        };

        let mut upper_arm_dir = [Vec3::NEG_Y; 2];
        let mut forearm_dir = [Vec3::NEG_Y; 2];
        let mut clavicle_lift = [0.0_f32; 2];
        let standing_idle_relaxed = gait.strength < 0.08
            && gait.seated < 0.05
            && gait.sleep_blend < 0.05
            && gait.toilet_blend < 0.05
            && working.is_none()
            && plant.is_none()
            && pushing.is_none()
            && reach.is_none()
            && throwing.is_none()
            && active_act_tag.is_none()
            && driver_arms.is_none()
            && !carries_carton
            && !carries_bag;
        let breath_clav = (0.016 + idle_breath * 0.026).max(0.0);
        for i in 0..2 {
            let u_leg = shoulder_rot[i] * Vec3::NEG_Y;
            let f_leg = (shoulder_rot[i] * elbow_rot[i]) * Vec3::NEG_Y;
            let mut u_c = Vec3::new(-u_leg.x, u_leg.y, u_leg.z).normalize_or(Vec3::NEG_Y);
            let mut f_c = Vec3::new(-f_leg.x, f_leg.y, f_leg.z).normalize_or(u_c);
            if standing_idle_relaxed {
                // M4 relaxed natural hang clearing A-pose flare (`~5.7°` from vertical, gentle asymmetry).
                let out_s = if i == 0 { 1.0_f32 } else { -1.0_f32 };
                let asym_z = if i == 0 { 0.035 } else { 0.055 };
                let asym_f = if i == 0 { 0.255 } else { 0.295 };
                u_c = Vec3::new(out_s * 0.098, -0.993, asym_z).normalize();
                f_c = Vec3::new(out_s * 0.068, -0.955, asym_f).normalize();
            } else if let Some(cc0_walk) = cc0_locomotion {
                // M6 lagged forearm pendulum during walking (`35°` phase lag!).
                let lag = cc0_walk.forearm_lag_flex[i];
                if lag > 0.01 {
                    f_c = (Quat::from_rotation_x(-lag) * f_c).normalize_or(f_c);
                }
            }
            upper_arm_dir[i] = u_c;
            forearm_dir[i] = f_c;
            let arm_elev = (upper_arm_dir[i].y + 0.30).max(0.0);
            let shrug = (shoulder_trans_y[i] - 1.201).max(0.0) * 1.8;
            clavicle_lift[i] = (arm_elev * 0.22 + shrug + breath_clav).clamp(0.0, 0.24);
        }
        if let Some((dr_blend, _, _, _, _, dr_local)) = door_reach_pose {
            let (arm_idx, dr_u, dr_f) = solve_cc0_door_reach_arm(dr_local);
            upper_arm_dir[arm_idx] = upper_arm_dir[arm_idx]
                .lerp(dr_u, dr_blend)
                .normalize_or(dr_u);
            forearm_dir[arm_idx] = forearm_dir[arm_idx].lerp(dr_f, dr_blend).normalize_or(dr_f);
        }

        // Articulated hand posture: relaxed finger curl when bare, firm anatomical wrap when holding
        // a `RoutinePropKind`, steering wheel, stretcher, door handle, shelf item, or carried cargo.
        let (mut curl_l, mut thumb_l) = finger_grip_for_prop(live_props[0]);
        let (mut curl_r, mut thumb_r) = finger_grip_for_prop(live_props[1]);
        if driver_arms.is_some() {
            curl_l = curl_l.max(0.82);
            curl_r = curl_r.max(0.82);
            thumb_l = thumb_l.max(0.66);
            thumb_r = thumb_r.max(0.66);
        } else if pushing.is_some() {
            curl_l = curl_l.max(0.84);
            curl_r = curl_r.max(0.84);
            thumb_l = thumb_l.max(0.68);
            thumb_r = thumb_r.max(0.68);
        } else if plant.is_some()
            || carries_carton
            || expedition.world.carried_laundry_load().is_some()
            || expedition.world.carried_postal_parcel().is_some()
        {
            curl_l = curl_l.max(0.68);
            curl_r = curl_r.max(0.68);
            thumb_l = thumb_l.max(0.60);
            thumb_r = thumb_r.max(0.60);
        }
        if reach.is_some() {
            curl_r = curl_r.max(0.72);
            thumb_r = thumb_r.max(0.62);
        }
        if let Some((dr_blend, _, _, _, _, dr_local)) = door_reach_pose {
            let (arm_idx, _, _) = solve_cc0_door_reach_arm(dr_local);
            let grip = 0.32 + 0.44 * dr_blend;
            let tg = 0.45 + 0.19 * dr_blend;
            if arm_idx == 0 {
                curl_l = curl_l.max(grip);
                thumb_l = thumb_l.max(tg);
            } else {
                curl_r = curl_r.max(grip);
                thumb_r = thumb_r.max(tg);
            }
        }
        if matches!(active_atomic_kind, Some(AtomicKind::TakeShower)) || is_wash_hands {
            curl_l = curl_l.max(0.42);
            curl_r = curl_r.max(0.42);
        }

        let is_working = matches!(
            live_wave6_pose,
            Some(
                Wave6PlayerFixturePose::ClinicTreatment
                    | Wave6PlayerFixturePose::LaundryWash
                    | Wave6PlayerFixturePose::BankPostal
                    | Wave6PlayerFixturePose::CleanRestroom
                    | Wave6PlayerFixturePose::RepairUtility
            )
        ) || matches!(
            active_atomic_kind,
            Some(AtomicKind::WorkShift | AtomicKind::ClockIn | AtomicKind::ClockOut)
        );
        let sim_posture = if gait.sleep_blend > 0.35 {
            ActorPosture::SupineBed
        } else if gait.toilet_blend > 0.35 {
            ActorPosture::UseToilet
        } else if let Some(w6) = live_wave6_pose
            && gait.activity_blend > 0.2
        {
            evaluate_wave6_player_fixture_pose(w6, gait.activity_phase).0
        } else if matches!(active_atomic_kind, Some(AtomicKind::TakeShower))
            && gait.activity_blend > 0.2
        {
            ActorPosture::TakeShower
        } else if is_wash_hands && gait.activity_blend > 0.2 {
            ActorPosture::WashHands
        } else if gait.seated > 0.35 {
            if matches!(active_media, Some(MediaChannel::Reading(_))) {
                ActorPosture::SitReading
            } else {
                ActorPosture::SitTable
            }
        } else if expedition.stair_motion.is_some() {
            ActorPosture::ClimbStairs
        } else if gait.strength > 0.15
            || cc0_locomotion
                .as_ref()
                .is_some_and(|p| p.arm_swing.abs() > 0.08)
        {
            if gait.sprint_01 > 0.45 {
                ActorPosture::StrutBrisk
            } else if carries_bag {
                ActorPosture::CarryBag
            } else {
                ActorPosture::WalkNatural
            }
        } else if is_working {
            ActorPosture::OperateMachine
        } else if matches!(
            active_atomic_kind,
            Some(AtomicKind::LeisureActivity(
                LeisureActivity::Partying
                    | LeisureActivity::Karaoke
                    | LeisureActivity::Gyms
                    | LeisureActivity::Sports
            ))
        ) {
            ActorPosture::EntertainCheer
        } else if matches!(
            active_atomic_kind,
            Some(AtomicKind::LeisureActivity(LeisureActivity::Shopping))
        ) {
            ActorPosture::ShopBrowse
        } else {
            ActorPosture::IdleRelaxed
        };

        let w6_wrist_roll = match live_wave6_pose {
            Some(Wave6PlayerFixturePose::RepairUtility) if gait.activity_blend > 0.2 => {
                [0.0, (gait.activity_phase * 6.5).sin() * 0.55]
            }
            Some(Wave6PlayerFixturePose::CleanRestroom) if gait.activity_blend > 0.2 => {
                let sw = (gait.activity_phase * 3.4).sin();
                [sw * 0.16, sw * 0.22]
            }
            // M4 subtle natural `+10°` forearm pronation on relaxed idle/walk hands!
            _ => [0.16, -0.16],
        };
        let idle_wrist_flex = if standing_idle_relaxed {
            [0.05, 0.05]
        } else {
            [0.0; 2]
        };

        *cc0_pose = PlayerCc0Pose {
            root_yaw,
            root_offset,
            hips_delta_pos,
            hips_delta_rot,
            torso_pitch,
            torso_yaw,
            torso_roll,
            chest_breath,
            head_yaw,
            head_pitch,
            head_roll,
            legs,
            world_ankle_dorsi,
            upper_arm_dir,
            forearm_dir,
            clavicle_lift,
            wrist_flex: idle_wrist_flex,
            wrist_roll: w6_wrist_roll,
            finger_curl: [curl_l, curl_r],
            finger_splay: [1.0, 1.0],
            thumb_grip: [thumb_l, thumb_r],
            move_speed_mps: gait.speed_mps,
            yaw_vel_rad_s: gait.turn_rate_rad_s,
            moka_pour_01,
            is_seated: gait.seated > 0.35 || gait.toilet_blend > 0.35,
            is_driving: driver_arms.is_some(),
            is_supine: gait.sleep_blend > 0.35,
            is_working,
            sim_posture,
        };
        if let Some(bed) = reclining {
            operator::recline(&mut cc0_pose, bed, 1.);
        } else if let Some(panel) = station {
            operator::operate(&mut cc0_pose, panel);
        } else if let Some(meal) =
            crate::assembly_view::eating_for(&expedition.world, protagonist_id)
        {
            operator::dine(&mut cc0_pose, meal, 1.);
        } else if let Some(hand) = expedition
            .shelf_reach
            .as_ref()
            .and_then(|r| r.contact(&expedition.world))
        {
            operator::reach_unit(&mut cc0_pose, hand);
        }
    }

    // Gently lift and fade/scale warm steam wisps above mugs, moka pots, skillets & shower.
    for (wisp, mut wt) in &mut wisps {
        let u = (beat * 0.55 + wisp.phase).fract();
        let curl_x = (u * std::f32::consts::TAU + wisp.phase * 6.0).sin() * 0.022;
        let curl_z = (u * std::f32::consts::TAU + wisp.phase * 4.0).cos() * 0.018;
        wt.translation = wisp.base + Vec3::new(curl_x, u * wisp.rise, curl_z);
        let s = ((u * std::f32::consts::PI).sin() * (0.65 + 0.75 * u)) * (wisp.radius / 0.032);
        wt.scale = Vec3::splat(s.max(0.01));
    }
}

fn furniture_heading(facing: u8) -> f32 {
    [
        std::f32::consts::PI,
        std::f32::consts::FRAC_PI_2,
        0.,
        -std::f32::consts::FRAC_PI_2,
    ][usize::from(facing)]
}

/// Hand and foot targets for the axial contact behind the empty gurney.
struct StretcherPush {
    torso: Quat,
    offset: Vec3,
    arms: [(Quat, Quat); 2],
    legs: [(f32, f32); 2],
}

impl StretcherPush {
    const LEAN: f32 = 0.44;
    const PALM: Vec3 = Vec3::new(0., -0.281, 0.010);
    const FOOT_BAR: Vec3 = Vec3::new(0., 0.850, 2.0 - 0.958);

    fn for_world(world: &sandbox_world::Sandbox, explorer_y: f32) -> Option<Self> {
        use worldgen::{Feature, Point, Terrain, storeys::StoreyPosition};
        let pose = world.stretcher_pose(world.held_stretcher()?)?;
        let player = world.player();
        let forward = [[0, -2], [2, 0], [0, 2], [-2, 0]][usize::from(pose.heading)];
        if world.player_level() != 0 || [pose.at.x - player.x, pose.at.y - player.y] != forward {
            return None;
        }
        let ahead = Point::new(player.x + forward[0] / 2, player.y + forward[1] / 2);
        // A shut intervening door hides the opportunity to reach the bar.
        if world.tile(ahead).feature == Some(Feature::Door)
            && !world.door_open_at(StoreyPosition {
                point: ahead,
                level: 0,
            })
        {
            return None;
        }
        // Wheel and boot contact use the same exposed ground levels as the gurney view.
        let floor = |terrain| match terrain {
            Terrain::Floor => super::assembly_view::FLOOR,
            Terrain::Pavement => 0.065,
            _ => 0.,
        };
        let wheel_y = match world.tile(pose.at).terrain {
            Terrain::Road => 0.065,
            terrain => floor(terrain),
        };
        Some(Self::new(
            furniture_heading(pose.heading),
            wheel_y - explorer_y,
            floor(world.tile(player).terrain) - explorer_y,
        ))
    }

    fn new(heading: f32, wheel_y: f32, foot_y: f32) -> Self {
        let facing = Quat::from_rotation_y(heading);
        let lean = Quat::from_rotation_x(Self::LEAN);
        let (hip_height, advance) = (0.600, 0.386);
        let offset = Vec3::new(0., foot_y + hip_height, advance) - lean * Vec3::Y * 0.735;
        let arms = [-1., 1.].map(|side| {
            let target = Self::FOOT_BAR + Vec3::new(side * 0.085, wheel_y + 0.016, 0.);
            let palm = lean.inverse() * (target - offset) - Vec3::new(side * 0.204, 1.201, 0.);
            let mut wrist = palm - 0.055 * palm.normalize();
            // The reach solver targets the wrist. Let the visible mitten overlap
            // the rubber bar while keeping both existing sleeve lengths unchanged.
            for _ in 0..4 {
                let joints = shelf_reach::arm_on_side(wrist, side);
                wrist += palm - Self::palm(joints);
            }
            shelf_reach::arm_on_side(wrist, side)
        });
        let legs = [-1., 1.]
            .map(|side| planted_leg(hip_height, advance - (0.164 + side * 0.060), Self::LEAN));
        Self {
            torso: facing * lean,
            offset: facing * offset,
            arms,
            legs,
        }
    }

    fn palm((sleeve, forearm): (Quat, Quat)) -> Vec3 {
        sleeve * Vec3::NEG_Y * 0.247 + (sleeve * forearm) * Self::PALM
    }

    fn apply(&self, joint: &Joint, transform: &mut Transform) {
        transform.rotation = match *joint {
            Joint::Body => {
                transform.translation = self.offset;
                self.torso
            }
            Joint::Head => Quat::from_rotation_x(-Self::LEAN + 0.10),
            Joint::Shoulder(side) => self.arms[usize::from(side > 0.)].0,
            Joint::Elbow(side) => self.arms[usize::from(side > 0.)].1,
            Joint::Hip(side) => Quat::from_rotation_x(self.legs[usize::from(side > 0.)].0),
            Joint::Knee(side) => Quat::from_rotation_x(self.legs[usize::from(side > 0.)].1),
            Joint::Ankle(_) => return,
        };
    }
}

struct PlantPose {
    torso: Quat,
    offset: Vec3,
    grip_local: Vec3,
    hip_angle: f32,
    knee_angle: f32,
    ankle_angle: f32,
    arms: f32,
    width: f32,
    bend: f32,
}

impl PlantPose {
    fn new(g: &super::houseplants::Grip) -> Self {
        let tall = g.specimen.plant.species.floor_standing();
        let width = if tall { 0.139 } else { 0.092 };
        let wrist = g.base + Vec3::Y * if tall { 0.15 } else { 0.078 };
        let bend = ((1.04 - wrist.y) / 0.9).clamp(0., 1.) * g.bend;
        let lean = 0.87 * bend + 0.18 * g.bend;
        let heading = Quat::from_rotation_y(g.heading);
        let torso = heading * Quat::from_rotation_x(lean);
        let hip_height = 0.735 - 0.51 * bend;
        let advance =
            (wrist.x.hypot(wrist.z) - (1.201 - 0.735) * lean.sin() - 0.27).clamp(0., 0.59) * g.bend;
        let advance = advance.min(
            (0.60_f32.powi(2) - (hip_height - 0.135).powi(2))
                .max(0.)
                .sqrt(),
        );
        let pelvis = heading * Vec3::new(0., hip_height, advance);
        let offset = pelvis - torso * Vec3::Y * 0.735;
        let (hip_angle, knee_angle) = planted_leg(hip_height, advance, lean);
        Self {
            torso,
            offset,
            grip_local: torso.inverse() * (wrist - offset),
            hip_angle,
            knee_angle,
            ankle_angle: -(lean + hip_angle + knee_angle),
            arms: g.arms,
            width,
            bend,
        }
    }

    fn apply(&self, joint: &Joint, t: &mut Transform) {
        let rotation = match *joint {
            Joint::Body => {
                t.translation = t.translation.lerp(self.offset, self.arms);
                self.torso
            }
            Joint::Shoulder(side) | Joint::Elbow(side) => {
                let goal = self.grip_local + Vec3::new(side * (self.width - 0.204), -1.201, 0.);
                let (upper, lower) = shelf_reach::arm_on_side(goal, side);
                if matches!(joint, Joint::Shoulder(_)) {
                    upper
                } else {
                    lower
                }
            }
            Joint::Head => Quat::from_rotation_x(0.22 * self.bend),
            Joint::Ankle(_) if self.bend > 0. => Quat::from_rotation_x(self.ankle_angle),
            Joint::Hip(_) if self.bend > 0. => Quat::from_rotation_x(self.hip_angle),
            Joint::Knee(_) if self.bend > 0. => Quat::from_rotation_x(self.knee_angle),
            _ => return,
        };
        t.rotation = t.rotation.slerp(rotation, self.arms);
    }
}

/// Bend the thigh forward and the shin back while keeping the end of the boot at floor height.
fn planted_leg(hip_height: f32, advance: f32, torso_pitch: f32) -> (f32, f32) {
    let (thigh, shin) = (0.345_f32, 0.255_f32);
    let down = hip_height - 0.135;
    let d = down
        .hypot(advance)
        .clamp((shin - thigh).abs() + 0.001, thigh + shin);
    let axis = advance.atan2(down);
    let thigh_pitch = axis
        - ((d * d + thigh * thigh - shin * shin) / (2. * d * thigh))
            .clamp(-1., 1.)
            .acos();
    let shin_pitch = axis
        + ((d * d + shin * shin - thigh * thigh) / (2. * d * shin))
            .clamp(-1., 1.)
            .acos();
    (thigh_pitch - torso_pitch, shin_pitch - thigh_pitch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_boots_stay_on_the_floor_through_a_planter_squat() {
        for (height, advance, lean) in [(0.735, 0., 0.), (0.48, 0.25, 0.55), (0.225, 0.59, 1.05)] {
            let (hip, knee) = planted_leg(height, advance, lean);
            let foot = Vec3::new(0., height, advance)
                + Quat::from_rotation_x(lean + hip) * Vec3::NEG_Y * 0.345
                + Quat::from_rotation_x(lean + hip + knee) * Vec3::NEG_Y * 0.255
                + Vec3::NEG_Y * 0.135;
            assert!(foot.length() < 0.001);
        }
    }

    #[test]
    fn stretcher_push_reaches_both_grips_with_boots_in_the_operator_cell() {
        let mut boot = Surface::default();
        boot_geometry(&mut boot);
        for facing in 0..4 {
            let heading = furniture_heading(facing);
            let turn = Quat::from_rotation_y(heading);
            for (wheel, foot) in [
                (0.045, 0.045),
                (0.065, 0.065),
                (0.045, 0.065),
                (0.065, 0.045),
                (0.065, 0.0),
            ] {
                let pose = StretcherPush::new(heading, wheel, foot);
                for (i, side) in [-1., 1.].into_iter().enumerate() {
                    let shoulder = Vec3::new(side * 0.204, 1.201, 0.);
                    let palm =
                        pose.offset + pose.torso * (shoulder + StretcherPush::palm(pose.arms[i]));
                    let target = turn
                        * (StretcherPush::FOOT_BAR + Vec3::new(side * 0.085, wheel + 0.016, 0.));
                    assert!(palm.distance(target) < 0.004);

                    let (hip, knee) = pose.legs[i];
                    let thigh = pose.torso * Quat::from_rotation_x(hip);
                    let shin = thigh * Quat::from_rotation_x(knee);
                    let ankle = pose.offset + pose.torso * Vec3::new(side * 0.095, 0.735, 0.)
                        - thigh * Vec3::Y * 0.345
                        - shin * Vec3::Y * 0.255;
                    assert!((ankle.y - foot - 0.135).abs() < 0.001);
                    for vertex in &boot.pos {
                        let point = ankle + turn * (Vec3::from(*vertex) + Vec3::Y * 0.255);
                        assert!(point.x.abs().max(point.z.abs()) < 0.5);
                    }
                }
                for vertex in body().pos {
                    let point = turn.inverse() * (pose.offset + pose.torso * Vec3::from(vertex));
                    assert!(point.x.abs() < 0.5 && point.z < 0.82);
                }
            }
        }
    }

    #[test]
    fn gait_turns_with_motion_and_resets_at_a_discontinuous_position() {
        let mut g = Gait::default();
        g.update(Vec3::ZERO, 0.1);
        g.update(Vec3::X, 0.1);
        assert_eq!(g.heading, std::f32::consts::FRAC_PI_2);
        let moving = g.phase;
        g.update(Vec3::X, 1.);
        assert_eq!((g.phase, g.strength), (moving, 0.));
        g.update(Vec3::splat(128.), 0.1);
        assert_eq!((g.phase, g.strength), (moving, 0.));
    }

    #[test]
    fn all_eight_breakfast_variants_map_to_distinct_3d_prep_and_plate_props() {
        use sandbox_world::routines::atomic::BreakfastVariant;
        let mut preps = std::collections::HashSet::new();
        let mut plates = std::collections::HashSet::new();
        for variant in BreakfastVariant::ALL {
            preps.insert(prep_prop_for_breakfast_variant(variant));
            plates.insert(plate_prop_for_breakfast_variant(variant));
        }
        assert_eq!(preps.len(), 8);
        assert_eq!(plates.len(), 8);
    }

    #[test]
    fn gait_filters_micro_jitter_and_prop_leveling_cancels_torso_pitch() {
        let mut g = Gait::default();
        g.update(Vec3::ZERO, 0.05);
        // Micro-jitter <= 0.004 m must not flip heading or energize walk strength.
        g.update(Vec3::new(0.002, 0.0, 0.001), 0.05);
        assert_eq!(g.heading, 0.0);
        assert_eq!(g.strength, 0.0);

        let body_rot = Quat::from_rotation_y(0.75) * Quat::from_rotation_x(0.45);
        let shoulder = Quat::from_rotation_x(-0.62);
        let elbow = Quat::from_rotation_x(-1.02);
        let fwd_xz = (body_rot * Vec3::Z).xz();
        let body_yaw = Quat::from_rotation_y(fwd_xz.x.atan2(fwd_xz.y));
        let prop_local = (body_rot * shoulder * elbow).inverse() * body_yaw;
        let world_up = (body_rot * shoulder * elbow * prop_local) * Vec3::Y;
        assert!(world_up.distance(Vec3::Y) < 1e-4, "world_up={world_up:?}");
    }

    #[test]
    fn torso_lean_door_reach_and_driver_steering_ik_behave_physically() {
        let (sprint_pitch, right_turn_bank) = compute_torso_lean(3.5, 1.8, 6.0, 1.0);
        assert!(
            sprint_pitch > 0.15,
            "accelerating sprint must pitch torso forward"
        );
        assert!(
            right_turn_bank < -0.10,
            "turning right must bank torso inward"
        );
        let (brake_pitch, _) = compute_torso_lean(-4.5, 0.0, 3.0, 0.0);
        assert!(
            brake_pitch < -0.05,
            "hard braking must pitch torso backward"
        );

        let mut dr = DoorReachMotion::new(Vec3::new(0.1, 1.02, 0.6));
        assert!((dr.duration_s - 0.22).abs() < 1e-6);
        assert_eq!(dr.blend(), 0.0);
        assert!(!dr.advance(0.11));
        assert!((dr.blend() - 1.0).abs() < 1e-4);
        assert!(dr.advance(0.11));
        assert!(dr.blend() < 1e-4);

        // Steering wheel IK moves left & right wrists oppositely in Y as wheel rotates.
        let neutral = solve_driver_steering_arms(0.0, false);
        let right_turn = solve_driver_steering_arms(0.45, false);
        let wrist_pos = |(sh, el): (Quat, Quat), side: f32| {
            Vec3::new(side * 0.204, 1.201, 0.0)
                + sh * (Vec3::NEG_Y * 0.247)
                + (sh * el) * (Vec3::NEG_Y * 0.223)
        };
        let l0 = wrist_pos(neutral[0], -1.0);
        let r0 = wrist_pos(neutral[1], 1.0);
        let l1 = wrist_pos(right_turn[0], -1.0);
        let r1 = wrist_pos(right_turn[1], 1.0);
        assert!((l0.y - r0.y).abs() < 0.01);
        assert!(
            l1.y > l0.y + 0.03 && r1.y < r0.y - 0.03,
            "turning wheel clockwise must raise left hand ({:.3}->{:.3}) and lower right hand ({:.3}->{:.3})",
            l0.y,
            l1.y,
            r0.y,
            r1.y
        );
    }

    #[test]
    fn wave5_player_live_atomic_code_activates_shower_mist_wash_hands_and_dining_props() {
        use sandbox_world::{
            agents::{AgentId, atomic_code as ac},
            routines::atomic::AtomicKind,
        };

        let mut world = sandbox_world::Sandbox::new(42);
        let player_id = world.ensure_player_agent();
        assert_eq!(player_id, AgentId(0));
        // Shower atomic activates ShowerMist VFX during ordinary interactive play.
        world.agents.set_current_atomic(player_id, ac::TAKE_SHOWER);
        let (kind, wash) = resolve_player_live_atomic_and_wash(&world);
        assert_eq!(kind, Some(AtomicKind::TakeShower));
        assert!(!wash);
        let props = active_routine_props_with_variant(&world, None);
        assert_eq!(props[3], Some(RoutinePropKind::ShowerMist));

        // WashHands resolves to wash pose WITHOUT a toothbrush in hand.
        world.agents.set_current_atomic(AgentId(0), ac::WASH_HANDS);
        let (kind, wash) = resolve_player_live_atomic_and_wash(&world);
        assert_eq!(kind, Some(AtomicKind::WashHands));
        assert!(wash);
        let wash_props = active_routine_props_with_variant(&world, None);
        assert_eq!(wash_props[1], None);

        // BrushTeeth equips Toothbrush.
        world.agents.set_current_atomic(AgentId(0), ac::BRUSH_TEETH);
        let (_, wash) = resolve_player_live_atomic_and_wash(&world);
        assert!(!wash);
        assert_eq!(
            active_routine_props_with_variant(&world, None)[1],
            Some(RoutinePropKind::Toothbrush)
        );

        // EatMeal / WorkShift equip dining plate+fork and clipboard+pen.
        world.agents.set_current_atomic(AgentId(0), ac::EAT_MEAL);
        let eat_props = active_routine_props_with_variant(&world, None);
        assert_eq!(eat_props[1], Some(RoutinePropKind::Fork));

        world.agents.set_current_atomic(AgentId(0), ac::WORK_SHIFT);
        let work_props = active_routine_props_with_variant(&world, None);
        assert_eq!(work_props[0], Some(RoutinePropKind::Clipboard));
        assert_eq!(work_props[1], Some(RoutinePropKind::Pen));
    }

    #[test]
    fn all_32_routine_props_attach_to_canonical_cc0_sockets_with_anatomical_grip_curl() {
        const ALL_PROPS: [RoutinePropKind; 32] = [
            RoutinePropKind::CoffeeMug,
            RoutinePropKind::CoffeeMugLeft,
            RoutinePropKind::MokaPot,
            RoutinePropKind::Skillet,
            RoutinePropKind::PrepHam,
            RoutinePropKind::PrepBacon,
            RoutinePropKind::PrepGrilledToast,
            RoutinePropKind::PrepOrangeJuice,
            RoutinePropKind::PrepSimpleSalad,
            RoutinePropKind::PrepFriedMushrooms,
            RoutinePropKind::PrepSandwich,
            RoutinePropKind::Spatula,
            RoutinePropKind::BreakfastPlate,
            RoutinePropKind::PlateHam,
            RoutinePropKind::PlateBacon,
            RoutinePropKind::PlateGrilledToast,
            RoutinePropKind::PlateOrangeJuice,
            RoutinePropKind::PlateSimpleSalad,
            RoutinePropKind::PlateFriedMushrooms,
            RoutinePropKind::PlateSandwich,
            RoutinePropKind::Fork,
            RoutinePropKind::OpenBook,
            RoutinePropKind::Handheld,
            RoutinePropKind::Toothbrush,
            RoutinePropKind::Clipboard,
            RoutinePropKind::Pen,
            RoutinePropKind::GroceryBag,
            RoutinePropKind::Microphone,
            RoutinePropKind::Dumbbell,
            RoutinePropKind::LeftDumbbell,
            RoutinePropKind::Headphones,
            RoutinePropKind::ShowerMist,
        ];
        assert_eq!(ALL_PROPS.len(), 32);
        let (bare_curl, bare_thumb) = finger_grip_for_prop(None);
        assert!(
            (0.28..=0.40).contains(&bare_curl),
            "bare hand must hold relaxed curl (zero starfish), got {bare_curl}"
        );
        let mut used_joints = std::collections::HashSet::new();
        for kind in ALL_PROPS {
            let (joint, local_pos, leveled_off, rot) = routine_prop_cc0_socket(kind);
            used_joints.insert(joint);
            assert!(local_pos.is_finite(), "{kind:?} local_pos not finite");
            assert!(leveled_off.is_finite(), "{kind:?} leveled_off not finite");
            assert!(rot.is_normalized(), "{kind:?} rot not normalized");
            let (curl, thumb) = finger_grip_for_prop(Some(kind));
            match joint {
                Cc0PropSocketJoint::LHand | Cc0PropSocketJoint::RHand => {
                    assert!(
                        (0.04..0.09).contains(&local_pos.y),
                        "{kind:?} palm Y offset must lie inside CC0 palm, got {:?}",
                        local_pos
                    );
                    assert!(
                        curl > bare_curl + 0.20 && thumb > bare_thumb,
                        "{kind:?} must tighten gripping finger wrap ({curl},{thumb}) over bare ({bare_curl},{bare_thumb})"
                    );
                }
                Cc0PropSocketJoint::Head => {
                    assert_eq!(kind, RoutinePropKind::Headphones);
                    assert_eq!((curl, thumb), (bare_curl, bare_thumb));
                }
                Cc0PropSocketJoint::Spine1 => {
                    assert_eq!(kind, RoutinePropKind::ShowerMist);
                    assert_eq!((curl, thumb), (bare_curl, bare_thumb));
                }
            }
        }
        assert_eq!(
            used_joints.len(),
            4,
            "all 4 canonical CC0 socket joints (L_Hand, R_Hand, Head, Spine1) must be covered"
        );
    }

    #[test]
    fn cc0_door_reach_selects_anatomical_left_or_right_hand_in_world_space() {
        // In CC0 character space (+X = left, -X = right, +Z = forward):
        let (left_idx, lu, lf) = solve_cc0_door_reach_arm(Vec3::new(0.24, 1.05, 0.42));
        let (right_idx, ru, rf) = solve_cc0_door_reach_arm(Vec3::new(-0.24, 1.05, 0.42));
        assert_eq!(left_idx, 0, "+X door handle must reach with CC0 Left arm");
        assert_eq!(right_idx, 1, "-X door handle must reach with CC0 Right arm");
        assert!(lu.is_normalized() && lf.is_normalized() && lf.z > 0.4);
        assert!(ru.is_normalized() && rf.is_normalized() && rf.z > 0.4);
    }

    #[test]
    fn wave6_player_fixture_animations_map_all_new_service_and_labor_actions() {
        use sandbox_world::{
            agents::{AgentId, atomic_code as ac},
            site_cast_sim::ActorPosture,
        };

        let mut world = sandbox_world::Sandbox::new(42);
        let player_id = world.ensure_player_agent();
        assert_eq!(player_id, AgentId(0));

        let cases = [
            (
                ac::SEEK_MEDICAL,
                Wave6PlayerFixturePose::ClinicTreatment,
                ActorPosture::TreatPatient,
                [Some(RoutinePropKind::Clipboard), None],
            ),
            (
                ac::DO_LAUNDRY,
                Wave6PlayerFixturePose::LaundryWash,
                ActorPosture::WorkTending,
                [None, None],
            ),
            (
                ac::CIVIC_ERRAND,
                Wave6PlayerFixturePose::BankPostal,
                ActorPosture::WorkTending,
                [Some(RoutinePropKind::Clipboard), Some(RoutinePropKind::Pen)],
            ),
            (
                ac::VISIT_LIBRARY,
                Wave6PlayerFixturePose::LibraryStudy,
                ActorPosture::SitReading,
                [None, Some(RoutinePropKind::OpenBook)],
            ),
            (
                ac::CLEAN_RESTROOM,
                Wave6PlayerFixturePose::CleanRestroom,
                ActorPosture::CleanSweep,
                [None, None],
            ),
            (
                ac::REPAIR_UTILITY,
                Wave6PlayerFixturePose::RepairUtility,
                ActorPosture::RepairUtility,
                [None, None],
            ),
        ];

        for (code, expected_pose, expected_posture, expected_hands) in cases {
            world.agents.set_current_atomic(player_id, code);
            let resolved = resolve_player_wave6_fixture_pose(&world);
            assert_eq!(resolved, Some(expected_pose), "atomic code {code}");
            let (posture, hands, hips_dy, pitch) =
                evaluate_wave6_player_fixture_pose(expected_pose, 0.5);
            assert_eq!(posture, expected_posture);
            assert_eq!(hands, expected_hands);
            assert!(pitch > 0.0);
            if expected_pose == Wave6PlayerFixturePose::RepairUtility {
                assert!(hips_dy <= -0.20, "utility repair must crouch");
            }
            let props = active_routine_props_with_variant(&world, None);
            assert_eq!([props[0], props[1]], expected_hands);
        }
    }

    #[test]
    fn smooth_cc0_outer_coat_mesh_fixes_inverted_torso_waist_step_and_cuff_bars() {
        use bevy::mesh::VertexAttributeValues;

        let mut pos = Vec::new();
        let mut nrm = Vec::new();
        // Inverted-normal shrunk upper torso rings (`y = 1.02..1.30`, `r = 0.140`).
        for yi in 0..4 {
            let y = 1.02 + yi as f32 * 0.08;
            for ai in 0..16 {
                let a = ai as f32 * std::f32::consts::TAU / 16.0;
                let (s, c) = a.sin_cos();
                pos.push([c * 0.140, y, 0.015 + s * 0.140]);
                nrm.push([-c, 0.0, -s]);
            }
        }
        // Outward-normal wider skirt rings (`y = 0.96..1.00`, `r = 0.168`).
        for yi in 0..2 {
            let y = 0.96 + yi as f32 * 0.04;
            for ai in 0..16 {
                let a = ai as f32 * std::f32::consts::TAU / 16.0;
                let (s, c) = a.sin_cos();
                pos.push([c * 0.168, y, 0.015 + s * 0.168]);
                nrm.push([c, 0.0, s]);
            }
        }
        // Proximal sleeve (`x = 0.39`, `r = 0.052`, inverted normals) + protruding cuff bar (`x = 0.45`, `r = 0.080`).
        let s_axis = cc0_arm_axis_closest(Vec3::new(0.39, 1.17, 0.0));
        let c_axis = cc0_arm_axis_closest(Vec3::new(0.45, 1.11, 0.0));
        for ai in 0..8 {
            let a = ai as f32 * std::f32::consts::TAU / 8.0;
            let dir = Vec3::new(0.0, a.cos(), a.sin());
            pos.push((s_axis + dir * 0.052).to_array());
            nrm.push((-dir).to_array());
            pos.push((c_axis + dir * 0.080).to_array());
            nrm.push(dir.to_array());
        }
        let vert_count = pos.len();
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);

        let touched = smooth_cc0_outer_coat_mesh(&mut mesh);
        assert!(
            touched > 40,
            "expected inverted torso/cuff/waist vertices smoothed, got {touched}"
        );
        assert_eq!(
            mesh.count_vertices(),
            vert_count,
            "OGC vertex count must be preserved"
        );

        let Some(VertexAttributeValues::Float32x3(out_pos)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing positions");
        };
        let Some(VertexAttributeValues::Float32x3(out_nrm)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("missing normals");
        };
        // Every upper-torso normal now faces strictly outward.
        let mut hi_r_sum = 0.0_f32;
        let mut lo_r_sum = 0.0_f32;
        for i in 0..16 {
            let p = out_pos[i];
            let n = out_nrm[i];
            assert!(
                p[0] * n[0] + (p[2] - 0.015) * n[2] > 0.05,
                "torso vertex {i} normal must face outward after smoothing: p={p:?} n={n:?}"
            );
            hi_r_sum += p[0].hypot(p[2] - 0.015);
        }
        for &p in out_pos.iter().take(96).skip(80) {
            lo_r_sum += p[0].hypot(p[2] - 0.015);
        }
        let waist_step = ((lo_r_sum - hi_r_sum) / 16.0).abs();
        assert!(
            waist_step < 0.008,
            "waist step must be smoothed < 8 mm, got {:.4} m",
            waist_step
        );
        // Protruding wrist cuff bar retracted cleanly onto the sleeve.
        for i in 0..8 {
            let s_p = Vec3::from_array(out_pos[96 + i * 2]);
            let c_p = Vec3::from_array(out_pos[96 + i * 2 + 1]);
            let s_r = (s_p - cc0_arm_axis_closest(s_p)).length();
            let c_r = (c_p - cc0_arm_axis_closest(c_p)).length();
            assert!(
                c_r <= s_r + 0.009,
                "cuff radius ({c_r:.4}) must integrate cleanly with sleeve ({s_r:.4})"
            );
        }
    }

    #[test]
    fn procedural_explorer_surface_meshes_emit_uvs_tangents_and_non_flat_garment_shading() {
        use bevy::mesh::VertexAttributeValues;

        let torso = body().mesh();
        assert!(
            torso.attribute(Mesh::ATTRIBUTE_UV_0).is_some(),
            "explorer body surface must emit UV_0 for woven fabric normal/ARM binding"
        );
        let Some(VertexAttributeValues::Float32x4(cols)) = torso.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("missing vertex colors on explorer body");
        };
        let min_r = cols.iter().map(|c| c[0]).fold(f32::INFINITY, f32::min);
        let max_r = cols.iter().map(|c| c[0]).fold(f32::NEG_INFINITY, f32::max);
        assert!(
            min_r >= 0.048 - 1e-4,
            "explorer garment linear vertex albedo must stay >= 0.048 floor, got {min_r:.4}"
        );
        assert!(
            max_r - min_r > 0.10,
            "explorer parka/denim torso must carry rich non-flat tonal variation"
        );
    }
}
