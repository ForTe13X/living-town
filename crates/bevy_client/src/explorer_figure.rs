//! The explorer's metre-scale rig and its movement and interaction poses.
//! The simulation position controls the walk. Restoring or rebasing a world adds no stride.
use super::{Expedition, ExplorerView, IndustryActor, explorer_position};
use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
use worldgen::regional::GROUNDED_NATURE_REGION_GENERATOR_VERSION;

#[path = "explorer_skin.rs"]
mod skin;
pub(super) use skin::sync as sync_skin;
pub use skin::{
    ROUTINE_PROP_EASE_DURATION_S, ROUTINE_PROP_MIN_SCALE, routine_prop_cubic_smoothstep_scale,
};
#[path = "explorer_walk.rs"]
mod walk;

type Rgb = [u8; 3];
const PARKA: Rgb = [190, 108, 52];
const SEAM: Rgb = [126, 68, 40];
const DENIM: Rgb = [57, 77, 80];
const BOOT: Rgb = [62, 46, 38];
const SOLE: Rgb = [43, 43, 40];
const CANVAS: Rgb = [92, 111, 90];
const TRIM: Rgb = [177, 157, 114];
const SKIN: Rgb = [182, 128, 92];
const HAIR: Rgb = [65, 47, 39];

#[derive(Default)]
struct Surface {
    pos: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
}

impl Surface {
    fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, color: Rgb) {
        let normal = (b - a).cross(c - a).normalize().to_array();
        let [r, g, b8] = color;
        let rgba = Color::srgb_u8(r, g, b8).to_linear().to_f32_array();
        self.pos.extend([a.to_array(), b.to_array(), c.to_array()]);
        self.normals.extend([normal; 3]);
        self.colors.extend([rgba; 3]);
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
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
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
            [0.84, 0.193, 0.146, 0.],
            [0.99, 0.172, 0.124, 0.],
            [1.16, 0.196, 0.143, 0.012],
            [1.245, 0.207, 0.115, 0.],
            [1.28, 0.112, 0.086, 0.],
        ],
        0.79,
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
            [-0.206, 0.05, 0.051, 0.],
            [-0.185, 0.059, 0.057, 0.],
            [-0.02, 0.062, 0.067, 0.],
            [0.018, 0.059, 0.064, 0.],
        ],
        0.76,
        PARKA,
    );
    s.form(
        0.,
        0.,
        &[
            [-0.23, 0.047, 0.045, 0.],
            [-0.202, 0.054, 0.053, 0.],
            [-0.184, 0.052, 0.053, 0.],
        ],
        0.77,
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

#[derive(Component, Clone, Copy)]
pub(crate) struct RoutineProp(pub(super) RoutinePropKind);

/// Deterministic `0.22 s` cubic smoothstep scale-in/out state (`0.001 -> 1.0`, `0` pop-in) for `Q-018`.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct RoutinePropEase {
    pub progress_01: f32,
    pub active: bool,
}

#[derive(Component, Clone, Copy)]
pub(super) struct PropAnchor {
    /// `-1.0` for left elbow, `1.0` for right elbow.
    side: f32,
    /// When `true`, cancels shoulder + elbow rotation so plates/mugs/pans stay gravity-level.
    level_world_up: bool,
    /// Local tilt applied after leveling (or directly when `level_world_up == false`).
    extra: Quat,
    /// Local offset along forearm toward palm.
    palm: Vec3,
    kind: RoutinePropKind,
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

pub(super) fn active_routine_props_with_variant(
    world: &sandbox_world::Sandbox,
    last_breakfast: Option<sandbox_world::routines::atomic::BreakfastVariant>,
) -> [Option<RoutinePropKind>; 4] {
    use sandbox_world::{
        agents::AgentId,
        ai::utility::LeisureActivity,
        routines::atomic::{AtomicKind, BreakfastVariant, MediaChannel},
    };
    let mut left = None;
    let mut right = None;
    let mut head = None;
    let mut fx = None;
    if let Some(r) = world.agent_routine(AgentId(0)) {
        match r.media.channel {
            MediaChannel::Reading(_) => right = Some(RoutinePropKind::OpenBook),
            MediaChannel::HandheldGame(_) => right = Some(RoutinePropKind::Handheld),
            MediaChannel::Headphones(_) => head = Some(RoutinePropKind::Headphones),
            MediaChannel::None | MediaChannel::Television(_) | MediaChannel::Radio(_) => {}
        }
        if let Some(active) = &r.active_atomic {
            match active.kind {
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
                AtomicKind::BrushTeeth => {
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
    // never during personal-care actions, while in sleepwear, or once back indoors at home.
    let routine = world.agent_routine(AgentId(0));
    let hide_bag = routine.is_some_and(|r| {
        r.clothing == sandbox_world::routines::atomic::ClothingState::Sleepwear
            || r.active_atomic.as_ref().is_some_and(|a| {
                matches!(
                    a.kind,
                    AtomicKind::Sleep
                        | AtomicKind::WakeUp
                        | AtomicKind::TakeShower
                        | AtomicKind::UseToilet
                        | AtomicKind::BrushTeeth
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
    let vapor_tex = skin_assets.map(|server| {
        let path = crate::assembly_view::weathering::prefer_ktx2(
            "kits/surfaces/kettle-vapour-Diffuse.ktx2",
            "kits/surfaces/kettle-vapour.png",
        );
        server.load::<Image>(path)
    });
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
            commands
                .spawn((
                    RoutineProp(kind),
                    RoutinePropEase::default(),
                    PropAnchor {
                        side,
                        level_world_up,
                        extra,
                        palm,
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
    commands
        .spawn((
            RoutineProp(RoutinePropKind::Headphones),
            RoutinePropEase::default(),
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
    commands
        .spawn((
            RoutineProp(RoutinePropKind::ShowerMist),
            RoutinePropEase::default(),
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
    let paint = materials.add(StandardMaterial {
        perceptual_roughness: 0.89,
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
    let mut joints = [trunk; skin::JOINT_COUNT];
    joints[1] = head;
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
            let ankle = commands
                .spawn((
                    boot.clone(),
                    Joint::Ankle(side),
                    Transform::from_xyz(0., -0.255, 0.),
                    ChildOf(knee),
                ))
                .id();
            let base = 2 + side_index * 5;
            joints[base..base + 5].copy_from_slice(&[shoulder, elbow, hip, knee, ankle]);
        }
    }
    if !industry {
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
    if let Some(server) = skin_assets.filter(|_| articulated_boots && !industry) {
        skin::spawn(commands, server, root, paint, joints);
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
    seat_heading: f32,
    seated: f32,
    sleep_blend: f32,
    toilet_blend: f32,
    activity_blend: f32,
    activity_phase: f32,
    last_activity_tag: Option<u8>,
    media_blend: f32,
    last_media: Option<sandbox_world::routines::atomic::MediaChannel>,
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
            return;
        }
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
            self.phase = (self.phase + distance * 4.1) % std::f32::consts::TAU;
            self.strength = (self.strength + distance * 2.1).min(1.);
        } else {
            self.strength = (self.strength - 6. * dt).max(0.);
        }
    }
}

#[path = "shelf_reach.rs"]
mod shelf_reach;
pub(crate) use shelf_reach::ShelfReach;

#[allow(clippy::type_complexity)]
pub(super) fn animate(
    expedition: Res<Expedition>,
    time: Res<Time>,
    assets: Res<super::ViewAssets>,
    motion_override: Option<Res<super::ExplorerMotionOverride>>,
    mut gait: Local<Gait>,
    root: Query<
        &Transform,
        (
            With<ExplorerView>,
            Without<Joint>,
            Without<PropAnchor>,
            Without<SteamWisp>,
        ),
    >,
    mut joints: Query<(&Joint, &mut Transform), (Without<PropAnchor>, Without<SteamWisp>)>,
    mut prop_anchors: Query<(&PropAnchor, &mut Transform), (Without<Joint>, Without<SteamWisp>)>,
    mut wisps: Query<(&SteamWisp, &mut Transform), (Without<Joint>, Without<PropAnchor>)>,
) {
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
        && let Ok(root_tf) = root.single()
    {
        root_tf.translation + crate::ground(expedition.render_origin)
    } else {
        explorer_position(&expedition.world)
    };
    let first_frame = gait.last.is_none();
    let elapsed = time.delta_secs().clamp(0.0, 0.1);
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
    let seat_heading = expedition
        .world
        .player_bed_rest()
        .map(|rest| {
            let player = expedition.world.player();
            ((rest.approach.x - player.x) as f32).atan2((rest.approach.y - player.y) as f32)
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
        .or_else(|| crate::vehicle_seat_heading(&expedition.world));
    if let Some(heading) = seat_heading {
        gait.seat_heading = heading;
        gait.strength = 0.;
        gait.seated = if first_frame {
            1.
        } else {
            (gait.seated + elapsed / 0.68).min(1.)
        };
    } else {
        gait.seated = (gait.seated - elapsed / 0.45).max(0.);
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
    let locomotion = root
        .single()
        .ok()
        .filter(|_| {
            expedition.world.generation_version() >= GROUNDED_NATURE_REGION_GENERATOR_VERSION
        })
        .and_then(|root| {
            let walking = plant.is_none()
                && pushing.is_none()
                && reach.is_none()
                && throwing.is_none()
                && working.is_none()
                && gait.seated == 0.
                && expedition.stair_motion.is_none()
                && escalator.is_none()
                && !settled_vehicle
                && expedition.world.held_stretcher().is_none()
                && root.rotation.dot(Quat::IDENTITY).abs() > 0.9999;
            gait.walk
                .advance(expedition.render_origin, root.translation, elapsed, walking);
            walking.then(|| gait.walk.pose(gait.heading))
        });
    let swing = gait.phase.sin() * gait.strength;
    let beat = time.elapsed_secs();
    let target_heading = if gait.seated > 0.05 && seat_heading.is_some() {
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

    let active_atomic_kind = expedition
        .world
        .agent_routine(sandbox_world::agents::AgentId(0))
        .and_then(|r| r.active_atomic.as_ref().map(|a| a.kind));
    let is_sleeping = gait.strength < 0.08
        && working.is_none()
        && matches!(
            active_atomic_kind,
            Some(sandbox_world::routines::atomic::AtomicKind::Sleep)
        );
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
                    .map(|f| furniture_heading(f.facing))
            })
            .unwrap_or(gait.visual_heading)
    } else {
        gait.visual_heading
    };

    let carries_carton = expedition.world.carried_corrugated_case().is_some()
        || expedition.world.carried_preserves_market().is_some();
    let carries_bag = !expedition.world.inventory().is_empty();
    let routine_opt = expedition
        .world
        .agent_routine(sandbox_world::agents::AgentId(0));
    let active_act_tag = if gait.strength < 0.08 && working.is_none() && !carries_carton {
        use sandbox_world::{ai::utility::LeisureActivity, routines::atomic::AtomicKind};
        active_atomic_kind.and_then(|k| match k {
            AtomicKind::WakeUp => Some(1),
            AtomicKind::ChangeClothes => Some(2),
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
            _ => None,
        })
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
        gait.activity_phase += elapsed;
        gait.activity_blend = (gait.activity_blend + elapsed / 0.32).min(1.0);
    } else {
        gait.activity_blend = (gait.activity_blend - elapsed / 0.24).max(0.0);
        if gait.activity_blend == 0.0 {
            gait.last_activity_tag = None;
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
        if let Some(rest) = expedition.world.player_bed_rest() {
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

    for (joint, mut t) in &mut joints {
        match *joint {
            Joint::Body => {
                t.rotation = Quat::from_rotation_y(gait.visual_heading + swing * 0.045)
                    * Quat::from_rotation_x(gait.strength * 0.055 + idle_breath * 0.008)
                    * Quat::from_rotation_z(swing * 0.030);
                t.translation = Vec3::Y
                    * (gait.strength * (1. - (gait.phase * 2.).cos()) * 0.014
                        + idle_breath * 0.005);
            }
            Joint::Ankle(_) => t.rotation = Quat::IDENTITY,
            Joint::Head => {
                let gaze =
                    near_npc_yaw.unwrap_or((beat * 0.65).sin() * 0.08 * (1.0 - gait.strength));
                t.rotation = Quat::from_rotation_y(gaze - swing * 0.035)
                    * Quat::from_rotation_x(idle_breath * 0.015)
                    * Quat::from_rotation_z(-0.018 * swing);
            }
            Joint::Shoulder(sign) => {
                t.translation.y = 1.201 + idle_breath * 0.004;
                t.rotation = Quat::from_rotation_z(sign * (0.095 + idle_breath * 0.012))
                    * Quat::from_rotation_x(-0.10 - sign * swing * 0.42);
            }
            Joint::Elbow(sign) => {
                t.rotation = Quat::from_rotation_x(
                    -0.22 - (0.45 + sign * swing * 0.55).max(0.0) * gait.strength * 0.32,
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
            t.rotation = match *joint {
                Joint::Body => {
                    t.translation.x = 0.0;
                    t.translation.z = 0.0;
                    t.translation.y = pose.chest_height + idle_breath * 0.004;
                    Quat::from_rotation_y(gait.visual_heading + sw * 0.048)
                        * Quat::from_rotation_x(spd * 0.052 + idle_breath * 0.008)
                        * Quat::from_rotation_z(sw * 0.028)
                }
                Joint::Head => {
                    let gaze = near_npc_yaw.unwrap_or(0.0) * (1.0 - spd);
                    Quat::from_rotation_y(gaze - sw * 0.036)
                        * Quat::from_rotation_x(idle_breath * 0.012)
                        * Quat::from_rotation_z(-0.020 * sw)
                }
                Joint::Shoulder(side) => {
                    Quat::from_rotation_z(side * (0.098 + idle_breath * 0.010))
                        * Quat::from_rotation_x(-0.10 - side * sw * 0.48)
                }
                Joint::Elbow(side) => Quat::from_rotation_x(-0.22 - 0.34 * (side * sw).max(0.0)),
                Joint::Hip(side) => Quat::from_rotation_x(pose.legs[usize::from(side > 0.)][0]),
                Joint::Knee(side) => Quat::from_rotation_x(pose.legs[usize::from(side > 0.)][1]),
                Joint::Ankle(side) => Quat::from_rotation_x(pose.legs[usize::from(side > 0.)][2]),
            };
        }
        if carries_bag && !carries_carton {
            let bag_sway = gait.strength * (gait.phase * std::f32::consts::TAU).sin() * 0.08;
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
            let sitting = match *joint {
                Joint::Body => {
                    // Lower the pelvis to the fitted cover as both knees bend.
                    t.translation.y = t.translation.y * (1. - blend) - 0.12 * blend;
                    Quat::from_rotation_y(gait.seat_heading)
                }
                Joint::Ankle(_) => Quat::IDENTITY,
                Joint::Head => Quat::from_rotation_x(0.06),
                Joint::Shoulder(sign) => {
                    Quat::from_rotation_z(sign * 0.12) * Quat::from_rotation_x(-0.51)
                }
                Joint::Elbow(_) => Quat::from_rotation_x(-0.76),
                Joint::Hip(_) => Quat::from_rotation_x(-1.32),
                Joint::Knee(_) => Quat::from_rotation_x(1.43),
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
                _ => None,
            });
            if ab > 0.0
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
            let rest_y = if on_bed { 0.34 } else { 0.16 } + sleep_breath * 0.006;
            let shift_z = if on_bed { 0.16 } else { 0.22 };
            let facing = Quat::from_rotation_y(sleep_yaw);
            let target = match *joint {
                Joint::Body => {
                    let centered = facing * Vec3::Z * (shift_z * b);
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

        match *joint {
            Joint::Body => body_rot = t.rotation,
            Joint::Shoulder(side) => shoulder_rot[usize::from(side > 0.0)] = t.rotation,
            Joint::Elbow(side) => elbow_rot[usize::from(side > 0.0)] = t.rotation,
            _ => {}
        }
    }

    // Counter-rotate gravity-leveled hand props (including torso lean/pitch/roll) so plates, skillets, mugs & moka pots stay upright!
    let pour_tilt = if matches!(
        active_atomic_kind,
        Some(sandbox_world::routines::atomic::AtomicKind::MakeCoffeeMokaPot)
    ) {
        let p = ((gait.activity_phase * 1.45).sin() * 0.5 + 0.5).powf(1.2);
        Quat::from_rotation_z(0.58 * p)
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
}
