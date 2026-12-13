use super::*;
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use sandbox_world::{
    inhabitants::{Activity, Resident},
    stock::ItemKind,
};
use std::f32::consts::{PI, TAU};
use worldgen::furnishing::{InteriorUse, activity::ActivityKind};

#[path = "face.rs"]
mod face;
#[path = "skin.rs"]
pub(crate) mod skin;
#[path = "wardrobe.rs"]
mod wardrobe;
pub use skin::{CharacterAssetPool, MAX_CHARACTER_ARCHETYPES};
pub(crate) use skin::{CharacterPaletteMaterial, install_palette_material};
pub(super) use skin::{Fabrics, HeldItemMeshKey, inverse_binds};

const INDIGO: [u8; 3] = [54, 68, 75];
const BOOT: [u8; 3] = [68, 52, 42];

pub(crate) fn outfit_palette(
    appearance: u64,
    workplace: InteriorUse,
    patient: bool,
) -> ([u8; 3], [u8; 3], [u8; 3], [u8; 3], [u8; 3]) {
    let c = Clothes::fitted(appearance, workplace, patient);
    (c.skin, c.shirt, c.trousers, c.hair, c.accent)
}

#[derive(Clone)]
pub(super) struct Clothes {
    pub(super) patient: bool,
    pub(super) shirt: [u8; 3],
    pub(super) trousers: [u8; 3],
    pub(super) skin: [u8; 3],
    pub(super) hair: [u8; 3],
    pub(super) accent: [u8; 3],
}

impl Clothes {
    fn fitted(appearance: u64, workplace: InteriorUse, patient: bool) -> Self {
        let mut clothes = Self::new(appearance);
        if patient {
            clothes.patient = true;
            let colours = [
                [173, 199, 201],
                [202, 200, 175],
                [181, 193, 208],
                [178, 199, 184],
            ];
            clothes.shirt = colours[((appearance >> 8) & 3) as usize];
            clothes.trousers = [162, 174, 176];
            clothes.accent = [109, 143, 148];
            return clothes;
        }
        match workplace {
            InteriorUse::FoodProcessing => {
                clothes.shirt = [207, 210, 192];
                clothes.accent = [80, 113, 97];
            }
            InteriorUse::Metalworking => {
                clothes.shirt = [109, 136, 145];
                clothes.trousers = [59, 70, 74];
            }
            InteriorUse::Woodworking => {
                clothes.shirt = [128, 86, 57];
                clothes.trousers = [66, 85, 94];
            }
            InteriorUse::Weaving => {
                clothes.shirt = [94, 135, 128];
                clothes.accent = [112, 72, 57];
            }
            InteriorUse::Clinical => {
                clothes.shirt = [210, 218, 208];
                clothes.trousers = [66, 104, 109];
            }
            InteriorUse::Nursing => {
                clothes.shirt = [96, 151, 151];
                clothes.trousers = [65, 115, 116];
            }
            _ => {}
        }
        clothes
    }

    fn new(a: u64) -> Self {
        let choose =
            |swatches: &[[u8; 3]], shift: u8| swatches[((a >> shift) as usize) % swatches.len()];
        Self {
            patient: false,
            shirt: choose(
                &[
                    [60, 119, 118],
                    [171, 91, 64],
                    [88, 111, 153],
                    [185, 155, 101],
                    [112, 129, 87],
                    [133, 90, 114],
                ],
                0,
            ),
            trousers: choose(&[INDIGO, [87, 77, 65], [65, 81, 83], [81, 85, 65]], 12),
            skin: choose(
                &[
                    [202, 147, 109],
                    [154, 100, 73],
                    [116, 79, 61],
                    [222, 172, 133],
                    [174, 127, 91],
                ],
                24,
            ),
            hair: choose(
                &[
                    [65, 51, 42],
                    [106, 74, 52],
                    [159, 153, 140],
                    [49, 47, 43],
                    [133, 85, 57],
                ],
                32,
            ),
            accent: choose(&[[222, 193, 135], [143, 173, 161], [205, 153, 115]], 44),
        }
    }
}

fn block(m: &mut Batch, xyz: [f32; 3], size: [f32; 3], rgb: [u8; 3]) {
    m.box_at(Vec3::from_array(xyz), Vec3::from_array(size), ink(rgb));
}
fn form(m: &mut Batch, x: f32, z: f32, rings: &[[f32; 3]], rgb: [u8; 3]) {
    profile(m, Vec3::new(x, 0., z), rings, ink(rgb));
}

fn torso(c: &Clothes, use_: InteriorUse, appearance: u64) -> (Batch, Batch) {
    use worldgen::furnishing::InteriorUse::*;
    if c.patient {
        let mut gown = Batch::default();
        let mut trim = Batch::default();
        form(
            &mut gown,
            0.,
            0.,
            &[
                [0.51, 0.198, 0.150],
                [0.55, 0.202, 0.149],
                [0.76, 0.191, 0.140],
                [0.94, 0.173, 0.128],
                [1.16, 0.206, 0.150],
                [1.24, 0.201, 0.123],
                [1.286, 0.094, 0.084],
            ],
            c.shirt,
        );
        form(
            &mut gown,
            0.,
            0.,
            &[[0.52, 0.201, 0.152], [0.54, 0.204, 0.151]],
            c.accent,
        );
        form(
            &mut trim,
            0.,
            0.,
            &[[1.25, 0.073, 0.067], [1.365, 0.077, 0.077]],
            c.skin,
        );
        for side in [-1., 1.] {
            gown.oriented_box(
                Vec3::new(side * 0.045, 1.215, 0.112),
                Vec3::new(0.019, 0.146, 0.014),
                Quat::from_rotation_z(-side * 0.60),
                ink(c.accent),
            );
            gown.oriented_box(
                Vec3::new(side * 0.043, 0.90, -0.141),
                Vec3::new(0.101, 0.022, 0.014),
                Quat::from_rotation_z(side * 0.27),
                ink(c.accent),
            );
        }
        return (gown, trim);
    }
    let apron = matches!(use_, Catering | Weaving | FoodProcessing)
        || (use_ == Retail && appearance.is_multiple_of(2));
    let workwear = matches!(
        use_,
        Workshop | Service | General | Woodworking | Metalworking
    ) || (use_ == Retail && !apron);

    let mut m = Batch::default();
    let mut trim = Batch::default();
    form(
        &mut m,
        0.,
        0.,
        &[
            [0.69, 0.157, 0.114],
            [0.80, 0.177, 0.12],
            [0.89, 0.16, 0.12],
        ],
        c.trousers,
    );
    form(
        &mut m,
        0.,
        0.,
        &[
            [0.795, 0.177, 0.128],
            [0.895, 0.16, 0.117],
            [1.14, 0.197, 0.142],
            [1.24, 0.202, 0.12],
            [1.29, 0.097, 0.087],
        ],
        c.shirt,
    );
    form(
        &mut trim,
        0.,
        0.,
        &[[1.25, 0.073, 0.067], [1.365, 0.077, 0.077]],
        c.skin,
    );
    form(
        &mut m,
        0.,
        0.,
        &[
            [1.235, 0.114, 0.096],
            [1.278, 0.103, 0.081],
            [1.294, 0.077, 0.076],
        ],
        c.accent,
    );
    if apron {
        let apron = [216, 195, 151];
        form(
            &mut m,
            0.,
            0.025,
            &[[0.68, 0.162, 0.139], [0.875, 0.162, 0.135]],
            apron,
        );
        block(&mut m, [0., 1.012, 0.132], [0.204, 0.278, 0.026], apron);
        block(&mut trim, [0., 0.854, 0.139], [0.32, 0.038, 0.028], BOOT);
        block(
            &mut m,
            [0.052, 0.778, 0.163],
            [0.109, 0.092, 0.019],
            [168, 148, 115],
        );
        for x in [-0.072, 0.072] {
            m.oriented_box(
                Vec3::new(x, 1.195, 0.123),
                Vec3::new(0.027, 0.125, 0.019),
                Quat::from_rotation_x(-0.34),
                ink(apron),
            );
        }
    } else if workwear {
        for x in [-0.083, 0.083] {
            block(&mut m, [x, 1.095, 0.117], [0.113, 0.115, 0.047], c.trousers);
            block(&mut m, [x, 1.152, 0.127], [0.124, 0.031, 0.047], c.accent);
        }
        form(
            &mut m,
            0.,
            0.,
            &[[0.821, 0.179, 0.131], [0.856, 0.178, 0.131]],
            BOOT,
        );
    } else {
        for side in [-1., 1.] {
            m.oriented_box(
                Vec3::new(side * 0.042, 1.16, 0.129),
                Vec3::new(0.038, 0.207, 0.019),
                Quat::from_rotation_z(-side * 0.38),
                ink(c.accent),
            );
        }
        for y in [0.91, 0.99, 1.07] {
            block(&mut trim, [0., y, 0.131], [0.018, 0.018, 0.015], BOOT);
        }
    }
    // Broad shapes are readable at the game camera from either side of a worker.
    if matches!(use_, Clinical | Nursing | Reception) {
        block(
            &mut trim,
            [0.10, 1.15, 0.133],
            [0.072, 0.079, 0.012],
            [223, 224, 205],
        );
        block(
            &mut trim,
            [0.10, 1.17, 0.142],
            [0.054, 0.016, 0.008],
            [55, 105, 119],
        );
        block(&mut m, [-0.10, 0.95, 0.136], [0.09, 0.082, 0.016], c.shirt);
        for x in [-0.11, -0.085] {
            block(&mut trim, [x, 1.024, 0.139], [0.009, 0.067, 0.009], INDIGO);
        }
    } else if workwear {
        form(
            &mut m,
            0.,
            0.,
            &[
                [1.156, 0.198, 0.141],
                [1.218, 0.213, 0.136],
                [1.255, 0.165, 0.114],
            ],
            c.trousers,
        );
        for (x, y, size) in [(0.149, 0.796, 0.13), (-0.149, 0.805, 0.10)] {
            block(&mut trim, [x, y, -0.079], [size, 0.148, 0.102], BOOT);
            block(
                &mut trim,
                [x, y + 0.048, -0.083],
                [size + 0.013, 0.047, 0.112],
                c.accent,
            );
        }
    } else if matches!(use_, Reading | Meeting) {
        for z in [-0.133, 0.139] {
            trim.oriented_box(
                Vec3::new(0., 1.06, z),
                Vec3::new(0.045, 0.47, 0.018),
                Quat::from_rotation_z(-0.54),
                ink(BOOT),
            );
        }
        block(
            &mut trim,
            [-0.143, 0.81, -0.035],
            [0.153, 0.186, 0.182],
            BOOT,
        );
        block(
            &mut trim,
            [-0.158, 0.878, -0.04],
            [0.163, 0.066, 0.19],
            c.accent,
        );
    } else if apron {
        for sign in [-1., 1.] {
            m.oriented_box(
                Vec3::new(sign * 0.061, 1.064, -0.128),
                Vec3::new(0.033, 0.358, 0.023),
                Quat::from_rotation_z(sign * 0.46),
                ink([220, 201, 159]),
            );
        }
        form(
            &mut m,
            0.,
            0.,
            &[[0.852, 0.177, 0.144], [0.878, 0.175, 0.141]],
            [156, 116, 80],
        );
    }
    (m, trim)
}

const NECK_HEIGHT: f32 = 1.31;

fn head(c: &Clothes, use_: InteriorUse, appearance: u64) -> Batch {
    use InteriorUse::*;
    let mut m = Batch::default();
    form(
        &mut m,
        0.,
        0.002,
        &[
            [1.31, 0.067, 0.077],
            [1.355, 0.109, 0.105],
            [1.49, 0.124, 0.116],
            [1.564, 0.111, 0.107],
            [1.594, 0.079, 0.079],
        ],
        c.skin,
    );
    block(&mut m, [0., 1.427, 0.112], [0.039, 0.052, 0.037], c.skin);
    for x in [-0.05, 0.05] {
        block(&mut m, [x, 1.471, 0.107], [0.023, 0.015, 0.009], c.hair);
    }
    for x in [-0.12, 0.12] {
        form(
            &mut m,
            x,
            0.,
            &[[1.418, 0.014, 0.026], [1.47, 0.022, 0.027]],
            c.skin,
        );
    }
    form(
        &mut m,
        0.,
        -0.011,
        &[
            [1.505, 0.124, 0.112],
            [1.563, 0.124, 0.118],
            [1.612, 0.093, 0.094],
            [1.627, 0.047, 0.043],
        ],
        c.hair,
    );
    if matches!(use_, Catering | FoodProcessing) {
        let linen = [233, 224, 192];
        form(
            &mut m,
            0.,
            -0.006,
            &[[1.52, 0.130, 0.128], [1.572, 0.137, 0.136]],
            linen,
        );
        form(
            &mut m,
            -0.009,
            -0.01,
            &[
                [1.56, 0.141, 0.137],
                [1.615, 0.158, 0.144],
                [1.661, 0.122, 0.121],
                [1.675, 0.078, 0.070],
            ],
            linen,
        );
        form(
            &mut m,
            0.,
            -0.005,
            &[[1.535, 0.136, 0.134], [1.548, 0.138, 0.136]],
            [120, 148, 139],
        );
    } else if matches!(
        use_,
        Workshop | Service | General | Woodworking | Metalworking
    ) || (use_ == Retail && !appearance.is_multiple_of(2))
        || appearance.is_multiple_of(7)
    {
        form(
            &mut m,
            0.,
            -0.006,
            &[
                [1.527, 0.136, 0.132],
                [1.571, 0.141, 0.137],
                [1.617, 0.119, 0.116],
                [1.646, 0.086, 0.086],
            ],
            c.shirt,
        );
        form(
            &mut m,
            0.,
            0.105,
            &[[1.533, 0.115, 0.094], [1.552, 0.122, 0.096]],
            INDIGO,
        );
    } else if appearance & 2 != 0 {
        form(
            &mut m,
            0.,
            -0.098,
            &[
                [1.425, 0.066, 0.067],
                [1.486, 0.095, 0.095],
                [1.55, 0.064, 0.063],
            ],
            c.hair,
        );
    } else {
        form(
            &mut m,
            0.,
            -0.065,
            &[
                [1.397, 0.086, 0.062],
                [1.50, 0.123, 0.074],
                [1.55, 0.11, 0.067],
            ],
            c.hair,
        );
    }
    for q in &mut m.positions {
        q[1] -= NECK_HEIGHT;
    }
    m
}

fn sleeve(c: &Clothes) -> Batch {
    let mut m = Batch::default();
    form(
        &mut m,
        0.,
        0.,
        &[
            [-0.264, 0.060, 0.061],
            [-0.193, 0.073, 0.068],
            [-0.05, 0.085, 0.085],
            [0.025, 0.069, 0.067],
        ],
        c.shirt,
    );
    form(
        &mut m,
        0.,
        0.,
        &[[-0.26, 0.062, 0.064], [-0.22, 0.071, 0.069]],
        c.accent,
    );
    m
}
fn forearm(c: &Clothes) -> Batch {
    let mut m = Batch::default();
    form(
        &mut m,
        0.,
        0.,
        &[
            [-0.207, 0.043, 0.047],
            [-0.104, 0.053, 0.057],
            [0.015, 0.059, 0.057],
        ],
        c.skin,
    );
    form(
        &mut m,
        0.,
        0.013,
        &[
            [-0.273, 0.038, 0.040],
            [-0.247, 0.053, 0.049],
            [-0.175, 0.046, 0.048],
        ],
        c.skin,
    );
    m
}
fn thigh(c: &Clothes) -> Batch {
    let mut m = Batch::default();
    form(
        &mut m,
        0.,
        0.,
        &[
            [-0.365, 0.066, 0.073],
            [-0.23, 0.079, 0.084],
            [-0.05, 0.097, 0.102],
            [0.043, 0.088, 0.099],
        ],
        c.trousers,
    );
    m
}
fn shin(c: &Clothes) -> Batch {
    let mut m = Batch::default();
    let footwear = if c.patient { [157, 174, 174] } else { BOOT };
    let sole = if c.patient {
        [115, 136, 138]
    } else {
        [48, 46, 40]
    };
    form(
        &mut m,
        0.,
        0.,
        &[
            [-0.264, 0.063, 0.068],
            [-0.185, 0.068, 0.078],
            [0.018, 0.069, 0.073],
        ],
        c.trousers,
    );
    form(
        &mut m,
        0.,
        0.028,
        &[
            [-0.371, 0.081, 0.133],
            [-0.33, 0.082, 0.135],
            [-0.277, 0.068, 0.104],
            [-0.226, 0.062, 0.071],
        ],
        footwear,
    );
    form(
        &mut m,
        0.,
        0.037,
        &[[-0.374, 0.083, 0.134], [-0.353, 0.083, 0.135]],
        sole,
    );
    m
}

/// The yard shift wears the same clothes and uses the same shaped joints as the mill crew.
pub(crate) struct PorterParts {
    pub torso: Mesh,
    pub trim: Mesh,
    pub head: Mesh,
    pub sleeve: Mesh,
    pub forearm: Mesh,
    pub thigh: Mesh,
    pub shin: Mesh,
}

impl PorterParts {
    pub fn fitted(appearance: u64) -> Self {
        Self::fitted_for(appearance, InteriorUse::Woodworking)
    }

    pub fn fitted_for(appearance: u64, use_: InteriorUse) -> Self {
        let c = Clothes::fitted(appearance, use_, false);
        let (garment, trim) = torso(&c, use_, appearance);
        let mut face = head(&c, use_, appearance);
        for vertex in &mut face.positions {
            vertex[1] += NECK_HEIGHT;
        }
        Self {
            torso: linen_mesh(garment),
            trim: trim.into_mesh(),
            head: face.into_mesh(),
            sleeve: linen_mesh(sleeve(&c)),
            forearm: forearm(&c).into_mesh(),
            thigh: linen_mesh(thigh(&c)),
            shin: shin(&c).into_mesh(),
        }
    }
}

#[derive(Clone, Copy)]
struct HeldItem {
    kind: ItemKind,
    entity: Entity,
    jointed: bool,
    keeper_board: bool,
}

/// Fit the existing jointed resident to the original parlor cushion and grounded footwear.
#[derive(Clone, Copy)]
struct CushionPose {
    advance: f32,
    root_y: f32,
    hip: f32,
}

impl CushionPose {
    const SEAT_TOP: f32 = 0.443;
    const FRONT: f32 = 0.377;
    const THIGH: f32 = 0.346;
    const SOLE_BELOW_KNEE: f32 = 0.374;

    fn fitted(height: f32) -> Self {
        Self::on_seat(height, Self::SEAT_TOP, Self::FRONT)
    }
    fn on_seat(height: f32, top: f32, front: f32) -> Self {
        let hip_y = top + 0.074 * height;
        let knee_y = Self::SOLE_BELOW_KNEE * height + 0.012;
        let hip = -((hip_y - knee_y) / (Self::THIGH * height)).acos();
        // The deepest part of the trouser calf is 0.078 m behind its joint.
        let knee_forward = front + 0.085 * height + 0.025;
        Self {
            advance: knee_forward + hip.sin() * Self::THIGH * height,
            root_y: hip_y - 0.72 * height,
            hip,
        }
    }
}

pub(super) struct Person {
    pub(super) root: Entity,
    pub(super) at: Point,
    head: Entity,
    visual: Visual,
    workplace: InteriorUse,
    greeting: bool,
    raised_hand: f32,
    seated: bool,
    seat_blend: f32,
    home: Option<ActivityKind>,
    cushion: Option<CushionPose>,
    patient: bool,
    mattress: Option<bedside::Mattress>,
    reclining: bool,
    recline_blend: f32,
    arms: [Entity; 2],
    elbows: [Entity; 2],
    hips: [Entity; 2],
    knees: [Entity; 2],
    target: Vec3,
    position: Vec3,
    waypoints: std::collections::VecDeque<Vec3>,
    heading: f32,
    facing: f32,
    phase: f32,
    walk_blend: f32,
    clock: f32,
    height: f32,
    activity: Activity,
    carrying: Option<HeldItem>,
    throwing: bool,
}

enum Visual {
    Rigid { trim: Entity },
    Skinned(skin::Figure),
}

pub(super) struct SkinBinding<'a> {
    pub(super) transforms: &'a Handle<SkinnedMeshInverseBindposes>,
    pub(super) detailed_heads: bool,
}

impl Person {
    pub(super) fn is_skinned(&self) -> bool {
        matches!(self.visual, Visual::Skinned(_))
    }

    pub(super) fn recycle_to_pool(
        &mut self,
        commands: &mut Commands,
        visibilities: &mut Query<&mut Visibility>,
    ) {
        if let Some(held) = self.carrying.take() {
            commands.entity(held.entity).try_despawn();
        }
        if let Ok(mut vis) = visibilities.get_mut(self.root) {
            *vis = Visibility::Hidden;
        } else {
            commands.entity(self.root).try_insert(Visibility::Hidden);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rebind_from_pool(
        &mut self,
        r: &Resident,
        pos: Vec3,
        patient: bool,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut CharacterAssetPool,
        standard_materials: &Assets<StandardMaterial>,
        palette_materials: &mut Assets<CharacterPaletteMaterial>,
        transforms: &mut Query<&mut Transform>,
        visibilities: &mut Query<&mut Visibility>,
    ) {
        let height = 0.94 + ((r.appearance >> 20) & 15) as f32 * 0.006;
        let facing = PI - FRAC_PI_2 * f32::from(r.facing);
        let root_pose = Transform::from_translation(pos)
            .with_rotation(Quat::from_rotation_y(facing))
            .with_scale(Vec3::splat(height));
        if let Ok(mut t) = transforms.get_mut(self.root) {
            *t = root_pose;
        } else {
            commands.entity(self.root).insert(root_pose);
        }
        if let Ok(mut vis) = visibilities.get_mut(self.root) {
            *vis = Visibility::Inherited;
        } else {
            commands.entity(self.root).insert(Visibility::Inherited);
        }
        if patient {
            commands.entity(self.root).insert(PatientFigure(r.id));
        } else if self.patient {
            commands.entity(self.root).remove::<PatientFigure>();
        }
        self.at = r.at.point;
        self.workplace = r.interior_use;
        self.patient = patient;
        self.target = pos;
        self.position = pos;
        self.heading = facing;
        self.facing = facing;
        self.phase = 0.;
        self.walk_blend = 0.;
        self.clock = (r.appearance & 31) as f32 * 0.11;
        self.height = height;
        self.activity = r.activity;
        self.greeting = false;
        self.raised_hand = 0.;
        self.seated = false;
        self.seat_blend = 0.;
        self.home = None;
        self.cushion = None;
        self.mattress = None;
        self.reclining = false;
        self.recline_blend = 0.;
        self.throwing = false;
        self.waypoints.clear();
        if let Visual::Skinned(figure) = &mut self.visual {
            figure.dress(
                commands,
                meshes,
                assets,
                pool,
                standard_materials,
                palette_materials,
                r,
                patient,
            );
        }
    }

    pub(super) fn spawn(
        r: &Resident,
        pos: Vec3,
        patient: bool,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut CharacterAssetPool,
        standard_materials: &Assets<StandardMaterial>,
        palette_materials: &mut Assets<CharacterPaletteMaterial>,
        binding: Option<SkinBinding<'_>>,
    ) -> Self {
        let live = assets.live.as_ref().expect("inhabited materials installed");
        let legacy = binding
            .is_none()
            .then(|| Clothes::fitted(r.appearance, r.interior_use, patient));
        let height = 0.94 + ((r.appearance >> 20) & 15) as f32 * 0.006;
        let facing = PI - FRAC_PI_2 * f32::from(r.facing);
        let root = commands
            .spawn((
                Transform::from_translation(pos)
                    .with_rotation(Quat::from_rotation_y(facing))
                    .with_scale(Vec3::splat(height)),
                Visibility::Inherited,
            ))
            .id();
        if patient {
            commands.entity(root).insert(PatientFigure(r.id));
        }
        let head_joint = commands
            .spawn((
                Transform::from_xyz(0., NECK_HEIGHT, 0.),
                Visibility::Inherited,
                ChildOf(root),
            ))
            .id();
        let mut pair =
            |batch: Option<Batch>, parents: [Entity; 2], x: f32, y: f32, fabric: bool| {
                let visual = batch.map(|batch| {
                    if fabric {
                        (
                            Mesh3d(meshes.add(linen_mesh(batch))),
                            MeshMaterial3d(live.linen.clone()),
                        )
                    } else {
                        (
                            Mesh3d(meshes.add(batch.into_mesh())),
                            MeshMaterial3d(assets.material.clone()),
                        )
                    }
                });
                std::array::from_fn(|i| {
                    let mut joint = commands.spawn((
                        Transform::from_xyz(if i == 0 { -x } else { x }, y, 0.),
                        Visibility::Inherited,
                        ChildOf(parents[i]),
                    ));
                    if let Some(visual) = &visual {
                        joint.insert(visual.clone());
                    }
                    joint.id()
                })
            };
        let arms = pair(
            legacy.as_ref().map(sleeve),
            [root; 2],
            skin::SHOULDER_X,
            skin::SHOULDER_Y,
            true,
        );
        let elbows = pair(
            legacy.as_ref().map(forearm),
            arms,
            0.,
            -skin::ELBOW_DROP,
            false,
        );
        let hips = pair(
            legacy.as_ref().map(thigh),
            [root; 2],
            skin::HIP_X,
            skin::HIP_Y,
            true,
        );
        let knees = pair(legacy.as_ref().map(shin), hips, 0., -skin::KNEE_DROP, false);
        let visual = if let Some(binding) = binding {
            Visual::Skinned(skin::Figure::spawn(
                commands,
                meshes,
                assets,
                pool,
                standard_materials,
                palette_materials,
                r,
                patient,
                skin::Joints {
                    root,
                    head: head_joint,
                    arms,
                    elbows,
                    hips,
                    knees,
                },
                binding,
            ))
        } else {
            let clothes = legacy.expect("archived resident uses its rigid parts");
            let (garment, trim) = torso(&clothes, r.interior_use, r.appearance);
            commands.entity(root).insert((
                Mesh3d(meshes.add(linen_mesh(garment))),
                MeshMaterial3d(live.linen.clone()),
            ));
            commands.entity(head_joint).insert((
                Mesh3d(meshes.add(head(&clothes, r.interior_use, r.appearance).into_mesh())),
                MeshMaterial3d(assets.material.clone()),
            ));
            Visual::Rigid {
                trim: trim
                    .spawn(commands, meshes, assets, root)
                    .expect("body trim includes the neck"),
            }
        };
        Self {
            root,
            at: r.at.point,
            head: head_joint,
            visual,
            workplace: r.interior_use,
            greeting: false,
            raised_hand: 0.,
            seated: false,
            seat_blend: 0.,
            home: None,
            cushion: None,
            patient,
            mattress: None,
            reclining: false,
            recline_blend: 0.,
            arms,
            elbows,
            hips,
            knees,
            target: pos,
            position: pos,
            heading: facing,
            facing,
            phase: 0.,
            walk_blend: 0.,
            clock: (r.appearance & 31) as f32 * 0.11,
            height,
            activity: r.activity,
            carrying: None,
            throwing: false,
            waypoints: std::collections::VecDeque::new(),
        }
    }

    pub(super) fn update(
        &mut self,
        r: &Resident,
        pos: Vec3,
        world: &Sandbox,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut CharacterAssetPool,
        standard_materials: &Assets<StandardMaterial>,
        palette_materials: &mut Assets<CharacterPaletteMaterial>,
    ) {
        if self.target.distance_squared(pos) > 6.25 || (self.target.y - pos.y).abs() > 0.35 {
            self.position = pos;
            self.waypoints.clear();
        }
        if self.workplace != r.interior_use {
            self.workplace = r.interior_use;
            match &mut self.visual {
                Visual::Skinned(figure) => figure.dress(
                    commands,
                    meshes,
                    assets,
                    pool,
                    standard_materials,
                    palette_materials,
                    r,
                    self.patient,
                ),
                Visual::Rigid { trim: trim_entity } => {
                    let clothes = Clothes::fitted(r.appearance, r.interior_use, self.patient);
                    let (garment, trim) = torso(&clothes, r.interior_use, r.appearance);
                    commands
                        .entity(self.root)
                        .insert(Mesh3d(meshes.add(linen_mesh(garment))));
                    commands
                        .entity(*trim_entity)
                        .insert(Mesh3d(meshes.add(trim.into_mesh())));
                    commands.entity(self.head).insert(Mesh3d(
                        meshes.add(head(&clothes, r.interior_use, r.appearance).into_mesh()),
                    ));
                }
            }
        }
        self.throwing = r.occupation == "Potter"
            && world.pottery_workshop().is_some_and(|w| {
                w.wheels.iter().any(|m| {
                    m.stage == sandbox_world::pottery::PotteryStage::Forming
                        && m.operator
                            == Some(sandbox_world::pottery::PotteryOperator::Resident(r.id))
                })
            });
        self.seated = r.seated_at.is_some();
        self.home = r.home_activity;
        if let Some(at) = r.seated_at {
            self.cushion = (r.interior_use == InteriorUse::Domestic
                && world.generation_version()
                    >= worldgen::regional::HOUSEPLANT_REGION_GENERATOR_VERSION
                && world
                    .active_interior()
                    .and_then(|s| s.seating.get(&at.level))
                    .is_some_and(|groups| groups.iter().any(|g| g.seats.contains(&at.point))))
            .then(|| CushionPose::fitted(self.height));
            if matches!(self.home, Some(ActivityKind::Study | ActivityKind::Dining)) {
                self.cushion = Some(CushionPose::on_seat(self.height, 0.510, 0.244));
            }
        } else if self.seat_blend == 0. {
            self.cushion = None;
        }
        // Both feet stay in the operating square; the wheel rim is 0.39 m from its centre.
        let operating = super::metalworking::operating(world, r);
        let working_edge = if operating {
            let (dx, dz) = SIDES[usize::from(r.facing)];
            Vec3::new(dx as f32, 0., dz as f32) * 0.35
        } else if self.throwing {
            let (dx, dz) = SIDES[usize::from(r.facing)];
            Vec3::new(dx as f32, 0., dz as f32) * 0.36
        } else if self.home == Some(ActivityKind::Study) {
            let (dx, dz) = SIDES[usize::from(r.facing)];
            Vec3::new(dx as f32, 0., dz as f32) * 0.20
        } else if self.home == Some(ActivityKind::Music) {
            let (dx, dz) = SIDES[usize::from(r.facing)];
            // The operating cell is opposite the bass half. Stand in front of the centre octave.
            Vec3::new(dx as f32, 0., dz as f32) * 0.24 + Vec3::new(-dz as f32, 0., dx as f32) * 0.50
        } else {
            Vec3::ZERO
        };
        let next_target = pos + working_edge;
        let last_wp = self.waypoints.back().copied().unwrap_or(self.position);
        if next_target.distance_squared(last_wp) > 0.0004 {
            if self.waypoints.len() >= 8
                && let Some(old) = self.waypoints.pop_front()
            {
                self.position = old;
            }
            self.waypoints.push_back(next_target);
        }
        self.target = next_target;
        self.at = r.at.point;
        self.activity = r.activity;
        self.greeting = r.is_greeting(world.inhabitant_tick()) && r.carrying.is_none();
        self.facing = PI - FRAC_PI_2 * f32::from(r.facing);
        let hand_parcel = r.carrying.filter(|_| !operating);
        if self.carrying.map(|p| p.kind) != hand_parcel {
            if let Some(held) = self.carrying.take() {
                commands.entity(held.entity).try_despawn();
            }
            if let Some(kind) = hand_parcel {
                let keeper_board = kind == ItemKind::Board && r.warehouse_work.is_some();
                let bank_art = world.generation_version()
                    >= worldgen::regional::BANK_BRANCH_REGION_GENERATOR_VERSION;
                let ceramic = assets
                    .live
                    .as_ref()
                    .and_then(|v| v.pottery.get())
                    .and_then(|catalog| catalog.item(kind, 0));
                let id = if let Some(model) = ceramic {
                    commands
                        .spawn((
                            WorldAssetRoot(model.clone()),
                            Transform::IDENTITY,
                            ChildOf(self.root),
                        ))
                        .id()
                } else {
                    let mesh = pool.get_or_build_held_item_mesh(
                        HeldItemMeshKey {
                            kind,
                            bank_art,
                            keeper_board,
                        },
                        meshes,
                        || {
                            let mut m = Batch::default();
                            let size = if matches!(
                                kind,
                                ItemKind::Pencil
                                    | ItemKind::Wrench
                                    | ItemKind::Timber
                                    | ItemKind::SteelStock
                                    | ItemKind::Toothbrush
                            ) {
                                0.42
                            } else {
                                0.30
                            };
                            if keeper_board {
                                block(&mut m, [0., 0., 0.], [0.142, 0.73, 0.034], [183, 136, 91]);
                                for (x, length) in [(-0.047, 0.57), (-0.011, 0.67), (0.043, 0.54)] {
                                    for z in [-0.017, 0.017] {
                                        block(
                                            &mut m,
                                            [x, 0., z],
                                            [0.0015, length, 0.001],
                                            [162, 113, 72],
                                        );
                                    }
                                }
                            } else if bank_art {
                                stock::bank_item(&mut m, kind, Vec3::ZERO, size, 0);
                            } else {
                                stock::item(&mut m, kind, Vec3::ZERO, size, 0);
                            }
                            if kind == ItemKind::Cloth {
                                linen_mesh(m)
                            } else {
                                m.into_mesh()
                            }
                        },
                    );
                    let material = if kind == ItemKind::Cloth {
                        assets
                            .live
                            .as_ref()
                            .expect("inhabited materials installed")
                            .linen
                            .clone()
                    } else {
                        assets.material.clone()
                    };
                    commands
                        .spawn((
                            Mesh3d(mesh),
                            MeshMaterial3d(material),
                            Transform::IDENTITY,
                            ChildOf(self.root),
                        ))
                        .id()
                };
                // Small bank items follow a real palm. A parcel otherwise rests between the forearms.
                let grip = match kind {
                    ItemKind::DepositSlip if bank_art => Some((self.elbows[0], -0.047)),
                    ItemKind::CoinRoll if bank_art => Some((self.elbows[1], 0.047)),
                    ItemKind::Board if keeper_board => Some((self.elbows[0], -0.087)),
                    _ => None,
                };
                if let Some((joint, x)) = grip {
                    let grip = if keeper_board {
                        Transform::from_xyz(x, -0.225, 0.037)
                    } else {
                        Transform::from_xyz(x, -0.260, 0.056)
                            .with_rotation(Quat::from_rotation_x(1.2))
                    };
                    commands.entity(id).insert((ChildOf(joint), grip));
                }
                self.carrying = Some(HeldItem {
                    kind,
                    entity: id,
                    jointed: grip.is_some(),
                    keeper_board,
                });
            }
        }
    }

    pub(super) fn rest_on(&mut self, mattress: Option<bedside::Mattress>) {
        self.reclining = mattress.is_some();
        if mattress.is_some() {
            self.mattress = mattress;
        }
    }

    pub(super) fn animate(&mut self, dt: f32, transforms: &mut Query<&mut Transform>) {
        self.clock += dt;
        let dt = dt.clamp(0.0, 0.1);
        let speed = 2.0 * (1.0 + self.waypoints.len().saturating_sub(1) as f32 * 0.7);
        let mut budget = dt * speed;
        let mut step = 0.0_f32;
        let mut delta = Vec3::ZERO;
        while budget > 1e-5 {
            let Some(&wp) = self.waypoints.front() else {
                delta = self.target - self.position;
                let d = delta.length();
                let s = d.min(budget);
                self.position += delta.normalize_or_zero() * s;
                step += s;
                break;
            };
            delta = wp - self.position;
            let d = delta.length();
            if d <= 0.015 {
                self.position = wp;
                self.waypoints.pop_front();
                continue;
            }
            let s = d.min(budget);
            self.position += delta * (s / d);
            step += s;
            budget -= s;
            if d - s <= 0.015 {
                self.position = wp;
                self.waypoints.pop_front();
            }
        }
        let distance = self.target.distance(self.position).max(step);
        let stride_length = if self.carrying.is_some() { 0.72 } else { 0.84 };
        self.phase += step * TAU / stride_length;
        let walking = distance > 0.008;
        let walk_target = if walking { 1.0 } else { 0.0 };
        let damp = 1.0 - (-8.5 * dt).exp();
        self.walk_blend += (walk_target - self.walk_blend) * damp;
        let wanted = if walking && !self.seated && !self.reclining {
            delta.x.atan2(delta.z)
        } else {
            self.facing
        };
        let target_hand = if self.greeting && !walking && !self.reclining {
            1.
        } else {
            0.
        };
        self.raised_hand += (target_hand - self.raised_hand).clamp(-dt * 5., dt * 5.);
        let turn = (wanted - self.heading + PI).rem_euclid(TAU) - PI;
        self.heading += turn.clamp(-9.5 * dt, 9.5 * dt);
        let swing =
            self.phase.sin() * self.walk_blend * if self.carrying.is_some() { 0.41 } else { 0.53 };
        let gesture = (self.clock * 2.4).sin();
        let rest = self.activity == Activity::Resting && !walking;
        let reclining = if self.reclining && !walking { 1. } else { 0. };
        self.recline_blend += (reclining - self.recline_blend).clamp(-dt * 2.8, dt * 2.8);
        let seated = if self.seated && !walking { 1. } else { 0. };
        self.seat_blend += (seated - self.seat_blend).clamp(-dt * 3.0, dt * 3.0);
        let work = self.activity == Activity::Working && !walking;
        let carrying = self.carrying.is_some();
        let keeper_board = self.carrying.is_some_and(|load| load.keeper_board);
        let lean = if self.throwing && !walking {
            0.23 + 0.022 * gesture
        } else if carrying {
            0.055
        } else if work {
            0.14 + 0.045 * gesture
        } else if rest {
            -0.052 + 0.016 * (self.clock * 1.3).sin()
        } else {
            0.0
        };
        let (nod, look) = if walking {
            (-0.07 + swing.abs() * 0.12, -turn.clamp(-0.25, 0.25))
        } else if work {
            (0.16 + 0.10 * gesture, 0.10 * gesture)
        } else if self.activity == Activity::Eating {
            (0.09 - 0.18 * gesture, 0.04)
        } else {
            (
                0.015 * gesture,
                (self.clock * 0.87).sin() * if rest { 0.28 } else { 0.13 },
            )
        };
        if let Ok(mut joint) = transforms.get_mut(self.head) {
            joint.rotation = Quat::from_rotation_y(look)
                * Quat::from_rotation_x(
                    nod + self.raised_hand * (0.10 + 0.09 * (self.clock * 5.).sin()),
                );
        }
        if let Some(held) = self.carrying
            && !held.jointed
            && let Ok(mut load) = transforms.get_mut(held.entity)
        {
            load.translation = Vec3::new(0., 0.937 + 0.016 * swing.abs(), 0.32);
            load.rotation = Quat::from_rotation_z(swing * 0.039);
        }
        if let Ok(mut body) = transforms.get_mut(self.root) {
            let breath = if walking {
                0.0
            } else {
                (self.clock * 1.65).sin() * 0.0055
            };
            let seat_drop = if self.cushion.is_some() {
                -0.22 * self.seat_blend
            } else {
                0.0
            };
            let hip_bob = (1.0 - (2.0 * self.phase).cos()) * 0.5 * self.walk_blend * 0.028;
            let y = seat_drop + breath + if rest { -0.026 } else { hip_bob };
            body.translation = self.position + Vec3::Y * y * self.height;
            let yaw_counter = if rest { 0.0 } else { -swing * 0.065 };
            body.rotation = Quat::from_rotation_y(self.heading + yaw_counter)
                * Quat::from_rotation_x(lean + breath * 1.4)
                * Quat::from_rotation_z(if rest { 0.06 } else { swing * 0.032 });
            if let Some(cushion) = self.cushion {
                let facing = Quat::from_rotation_y(self.heading);
                let seated =
                    self.position + Vec3::Y * cushion.root_y + facing * Vec3::Z * cushion.advance;
                body.translation = body.translation.lerp(seated, self.seat_blend);
                // Leaning the whole skeleton from the floor would pull both knees into the apron.
                body.rotation = body.rotation.slerp(facing, self.seat_blend);
            }
            if self.recline_blend > 0.
                && let Some(mattress) = self.mattress
            {
                mattress.blend(&mut body, self.recline_blend);
            }
        }
        for i in 0..2 {
            let sign = if i == 0 { -1. } else { 1. };
            let stride = sign * swing;
            let (shoulder, elbow, spread) = if self.throwing && !walking {
                // Two palms approach the bat at different heights to shape the open wall.
                (
                    -0.54 - 0.08 * gesture - sign * 0.13,
                    -0.60 + sign * 0.17 + 0.10 * gesture,
                    -0.31,
                )
            } else if !walking
                && matches!(self.home, Some(ActivityKind::Study | ActivityKind::Music))
            {
                let playing = self.home == Some(ActivityKind::Music);
                let tap = (self.clock * (if playing { 4.8 } else { 6.0 }) + sign * 1.48).sin();
                (
                    -0.65 + tap * 0.047,
                    -0.83 + tap * 0.056,
                    -0.18 + if playing { 0.075 * gesture * sign } else { 0. },
                )
            } else if keeper_board && i == 0 {
                (-0.38 + stride * 0.09, -0.86, 0.09)
            } else if carrying && !keeper_board {
                (-0.43 + stride * 0.07, -1.01, -0.32)
            } else if walking {
                (stride * 0.78, -0.18 - stride.max(0.) * 0.30, 0.035)
            } else {
                match self.activity {
                    Activity::Working => match self.workplace {
                        InteriorUse::Weaving => (
                            -0.85 + sign * gesture * 0.39,
                            -0.94 - sign * gesture * 0.45,
                            -0.27,
                        ),
                        InteriorUse::Woodworking | InteriorUse::Metalworking => (
                            -0.77 - gesture * 0.36 + 0.06 * sign,
                            -0.74 + gesture * 0.40,
                            -0.31,
                        ),
                        InteriorUse::FoodProcessing if i == 1 => (
                            -0.79 + gesture * 0.26,
                            -0.90,
                            -0.30 + 0.24 * (self.clock * 2.4).cos(),
                        ),
                        InteriorUse::Nursing | InteriorUse::Clinical => {
                            if i == 0 {
                                (-0.48, -1.11, -0.31)
                            } else {
                                (-0.79 - gesture * 0.22, -0.73 + gesture * 0.19, -0.15)
                            }
                        }
                        InteriorUse::Workshop | InteriorUse::Service if i == 1 => {
                            (-0.78 - 0.48 * gesture, -0.91 + 0.57 * gesture, -0.18)
                        }
                        InteriorUse::Reading | InteriorUse::Meeting if i == 1 => {
                            (-0.59, -1.14 + 0.16 * gesture, -0.28 + 0.14 * gesture)
                        }
                        InteriorUse::Catering | InteriorUse::Domestic if i == 1 => (
                            -0.74 - 0.23 * gesture,
                            -0.83,
                            -0.19 + 0.24 * (self.clock * 2.4).cos(),
                        ),
                        _ => (
                            -0.50 - sign * 0.207 * gesture,
                            -0.75 + sign * 0.31 * gesture,
                            -0.23,
                        ),
                    },
                    Activity::Eating if i == 1 => {
                        (-0.68 - gesture * 0.15, -1.61 - gesture * 0.18, -0.30)
                    }
                    Activity::Resting if i == 0 => (-0.05, -1.02, -0.32),
                    Activity::Browsing if i == 1 => {
                        (-1.11 - 0.09 * gesture, -0.46 + 0.11 * gesture, -0.19)
                    }
                    Activity::Browsing => (-0.08, -0.31, 0.09),
                    Activity::Resting => (0.10, -0.26, 0.16),
                    _ => (-0.02, -0.16, 0.045),
                }
            };
            let wave = if i == 1 { self.raised_hand } else { 0. };
            let shoulder = shoulder + (-1.12 - shoulder) * wave;
            let elbow = elbow + (-1.18 - elbow) * wave;
            let spread = spread + (-0.57 + 0.14 * (self.clock * 9.).sin() - spread) * wave;
            let balance = (self.clock * 0.58).sin();
            let hip = if rest && i == 1 {
                -0.25 - 0.07 * balance
            } else {
                -stride
            };
            let seat_hip = self.cushion.map_or(-1.51, |p| p.hip);
            let hip = hip + (seat_hip - hip) * self.seat_blend;
            let knee = if rest && i == 1 {
                0.49 + 0.10 * balance
            } else {
                // The planted leg straightens as the heel of the swing leg lifts.
                stride.max(0.) * 0.94
            };
            let seat_knee = self.cushion.map_or(1.56, |p| -p.hip);
            let knee = knee + (seat_knee - knee) * self.seat_blend;
            let hip = hip + (-0.055 - hip) * self.recline_blend;
            let knee = knee + (0.11 - knee) * self.recline_blend;
            let joint_smooth = (1.0 - (-dt * 12.0).exp()).clamp(0.18, 1.0);
            for (id, rotation) in [
                (
                    self.arms[i],
                    Quat::from_rotation_x(shoulder) * Quat::from_rotation_z(sign * spread),
                ),
                (self.elbows[i], Quat::from_rotation_x(elbow)),
                (self.hips[i], Quat::from_rotation_x(hip)),
                (self.knees[i], Quat::from_rotation_x(knee)),
            ] {
                if let Ok(mut part) = transforms.get_mut(id) {
                    part.rotation = part.rotation.slerp(rotation, joint_smooth);
                }
            }
        }
    }
}

#[cfg(test)]
mod cushion_tests {
    use super::CushionPose;

    #[test]
    fn trousers_clear_the_apron_and_both_boots_meet_the_floor_at_every_resident_scale() {
        for step in 0..16 {
            let height = 0.94 + step as f32 * 0.006;
            let pose = CushionPose::fitted(height);
            let hip_y = pose.root_y + 0.72 * height;
            let knee_y = hip_y - pose.hip.cos() * CushionPose::THIGH * height;
            let knee_forward = pose.advance - pose.hip.sin() * CushionPose::THIGH * height;
            assert!((hip_y - CushionPose::SEAT_TOP - 0.074 * height).abs() < 0.001);
            assert!(knee_forward - 0.078 * height > CushionPose::FRONT + 0.02);
            assert!((knee_y - CushionPose::SOLE_BELOW_KNEE * height - 0.012).abs() < 0.001);
        }
    }

    #[test]
    fn seat_pose_and_walk_blend_remain_bounded_and_finite() {
        for height in [0.94_f32, 1.0, 1.04] {
            let pose = CushionPose::on_seat(height, CushionPose::SEAT_TOP, CushionPose::FRONT);
            assert!(pose.advance.is_finite() && pose.root_y.is_finite() && pose.hip.is_finite());
            assert!(pose.hip < -0.5 && pose.hip > -1.5);
        }
    }
}
