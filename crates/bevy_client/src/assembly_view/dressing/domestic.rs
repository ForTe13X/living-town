use super::*;

use worldgen::furnishing::domestic::{
    BedroomAccent, BedroomAccentRole, DomesticFixture, DomesticRole,
};

#[path = "domestic/bath.rs"]
mod bath;
#[path = "domestic/bedroom.rs"]
pub(in crate::assembly_view) mod bedroom;

use DomesticRole::*;

// The common lamp socket leaves the front of every measured deck clear for sundries.
const BEDSIDE_LAMP_SOCKET: Vec3 = Vec3::new(0.0, 0.543, 0.105);
const BEDSIDE_LAMP_SCALE: f32 = 0.56;

#[derive(Clone, Copy)]
enum Asset {
    Vanity,
    Toilet,
    Tub,
    Shower,
    Bed,
    NightstandLamp,
    NightstandBooks,
    Picture,
    Mirror,
}

pub(super) struct Models {
    fixtures: [Handle<WorldAsset>; 9],
    bath: Option<bath::Models>,
    bedroom: Option<bedroom::Models>,
    accents: Option<AccentModels>,
}

struct AccentModels {
    lamps: [Handle<WorldAsset>; 12],
    stands: [Handle<WorldAsset>; 12],
}

impl AccentModels {
    fn load(server: &AssetServer) -> Self {
        let load = |path: &'static str| {
            std::array::from_fn(|scene| server.load(GltfAssetLabel::Scene(scene).from_asset(path)))
        };
        Self {
            lamps: load("kits/models/bedroom136-floor-lamps.glb"),
            stands: load("kits/models/bedroom136-nightstands.glb"),
        }
    }

    fn scene(&self, accent: BedroomAccent) -> Handle<WorldAsset> {
        let family = match accent.role {
            BedroomAccentRole::FloorLamp => &self.lamps,
            BedroomAccentRole::Nightstand => &self.stands,
        };
        family[accent.scene_index()].clone()
    }

    fn bedside_lamp(&self, accent: BedroomAccent) -> Handle<WorldAsset> {
        self.lamps[accent.scene_index()].clone()
    }
}

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        Self {
            fixtures: [
                "domestic76-bath-vanity",
                "domestic76-bath-wc",
                "domestic76-bath-tub",
                "domestic76-bath-shower",
                "domestic76-bedroom-cot",
                "domestic76-bedroom-nightstand-lamp",
                "domestic76-bedroom-nightstand-books",
                "domestic76-bedroom-landscape",
                "domestic76-bedroom-mirror",
            ]
            .map(|asset| {
                server.load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/{asset}.glb")))
            }),
            bath: None,
            bedroom: None,
            accents: None,
        }
    }

    pub(super) fn prepare(
        &mut self,
        server: &AssetServer,
        plan: &BuildingPlan,
        level: i8,
        accents: &[BedroomAccent],
    ) {
        let rooms = plan.domestic_rooms(level);
        if rooms.iter().any(|room| room.bath.is_some()) {
            self.bath.get_or_insert_with(|| bath::Models::load(server));
        }
        if rooms.iter().any(|room| room.bedroom.is_some()) {
            self.bedroom
                .get_or_insert_with(|| bedroom::Models::load(server));
        }
        if !accents.is_empty() {
            self.accents
                .get_or_insert_with(|| AccentModels::load(server));
        }
    }
}

fn fixtures(plan: &BuildingPlan, level: i8) -> impl Iterator<Item = &DomesticFixture> {
    plan.domestic_rooms(level).iter().flat_map(|r| &r.fixtures)
}

pub(super) fn replaces(plan: &BuildingPlan, level: i8, slot: &worldgen::PropSlot) -> bool {
    fixtures(plan, level).any(|f| {
        f.reused
            && f.point == slot.point
            && matches!(
                (f.role, slot.role),
                (Bed, PropRole::Cot) | (Vanity, PropRole::Counter)
            )
    }) || bedroom::plans(plan, level).any(|room| room.storage.iter().any(|bay| bay.slot == *slot))
}

pub(super) fn covers_mark(plan: &BuildingPlan, level: i8, mark: &RoomDressing) -> bool {
    fixtures(plan, level).any(|f| {
        f.point == mark.anchor
            && match mark.mount {
                DressingMount::Wall => {
                    f.mount_height_dm.is_some() && mark.facing == (f.facing + 2) % 4
                }
                DressingMount::Furniture { .. } => f.role == Vanity && f.reused,
            }
    }) || bedroom::covers_mark(plan, level, mark)
}

pub(super) fn stock_trays(
    plan: &BuildingPlan,
    level: i8,
    trays: &mut Vec<(Point, inhabited::stock::FittedTop)>,
) {
    for fixture in fixtures(plan, level).filter(|f| f.role == Vanity && f.reused) {
        // The glazed rim beside the sink lies outside the basin and tap body.
        let top = (Vec3::new(0.347, 0.830, -0.036), Vec2::new(0.080, 0.143));
        trays.push((fixture.point, inhabited::stock::FittedTop::Furniture(top)));
    }
    for room in bedroom::plans(plan, level) {
        for (index, bay) in room.storage.iter().enumerate() {
            trays.push((
                bay.slot.point,
                inhabited::stock::FittedTop::BedroomStorage {
                    hanging: index != 0,
                },
            ));
        }
    }
}

pub(super) struct RoomView<'a> {
    pub root: Entity,
    pub section: inhabited::Section,
    pub floor: &'a FloorPlan,
    pub plan: &'a BuildingPlan,
    pub equipment: &'a FloorFixtures,
    pub accents: &'a [BedroomAccent],
    pub assets: &'a ViewAssets,
    pub meshes: &'a mut Assets<Mesh>,
    pub items: &'a mut Vec<(Point, Entity)>,
}

impl RoomView<'_> {
    pub fn place(&mut self, cmd: &mut Commands, models: &Models) {
        let base = |point| {
            self.section.base(
                StoreyPosition {
                    point,
                    level: self.floor.level,
                },
                self.plan.kind,
            )
        };
        let fittings = self
            .plan
            .domestic_rooms(self.floor.level)
            .iter()
            .flat_map(|room| {
                room.fixtures
                    .iter()
                    .map(move |fixture| (fixture, room.bedroom.as_ref()))
            });
        for (fixture, bedroom) in fittings {
            if fixture.footprint.iter().any(|p| {
                self.equipment.washing.iter().any(|s| s.side.at.point == *p)
                    || self.equipment.bed_at(*p).is_some()
            }) {
                continue;
            }
            let asset = match fixture.role {
                Vanity => Some(Asset::Vanity),
                Toilet => Some(Asset::Toilet),
                Tub => Some(Asset::Tub),
                Shower => Some(Asset::Shower),
                Bed => Some(Asset::Bed),
                Nightstand if fixture.variant.is_multiple_of(2) => Some(Asset::NightstandLamp),
                Nightstand => Some(Asset::NightstandBooks),
                BedroomPicture => Some(Asset::Picture),
                BedroomMirror => Some(Asset::Mirror),
                TowelRail | PaperHolder => None,
                // These parts share the signed mounting of their parent GLB.
                Mirror | ShowerScreen => continue,
            };
            let rotation = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(fixture.facing));
            let mut at = base(fixture.point);
            if let [a, b] = fixture.footprint.as_slice() {
                at = (base(*a) + base(*b)) * 0.5;
            }
            let mounted = fixture.mount_height_dm.is_some();
            if mounted {
                let (dx, dz) = SIDES[usize::from((fixture.facing + 2) % 4)];
                let wall = Point::new(fixture.point.x + dx, fixture.point.y + dz);
                let offset = if self.floor.edge_between(fixture.point, wall).is_some() {
                    0.419
                } else {
                    0.501
                };
                at += rotation * Vec3::Z * offset;
            }
            let parent = cmd
                .spawn((
                    Transform::from_translation(at).with_rotation(rotation),
                    Visibility::Hidden,
                    ChildOf(self.root),
                ))
                .id();
            let child = cmd
                .spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(parent)))
                .id();
            if mounted {
                cmd.entity(child)
                    .insert(ExteriorDetailFacing(rotation * Vec3::NEG_Z));
                let mut panel = Batch::default();
                support_panel(&mut panel, fixture.role);
                panel.spawn(cmd, self.meshes, self.assets, child);
            }
            if let Some(asset) = asset {
                let accent = (fixture.role == Nightstand)
                    .then(|| {
                        self.accents.iter().find(|accent| {
                            accent.role == BedroomAccentRole::Nightstand
                                && accent.point == fixture.point
                        })
                    })
                    .flatten();
                let mut spawn_bedside_glow = false;
                let asset = if let Some((&accent, models)) = accent.zip(models.accents.as_ref()) {
                    if fixture.variant.is_multiple_of(2) {
                        spawn_bedside_glow = true;
                        cmd.spawn((
                            WorldAssetRoot(models.bedside_lamp(accent)),
                            Transform::from_translation(BEDSIDE_LAMP_SOCKET)
                                .with_scale(Vec3::splat(BEDSIDE_LAMP_SCALE)),
                            Visibility::Inherited,
                            ChildOf(parent),
                        ));
                    }
                    models.scene(accent)
                } else if fixture.role == Bed
                    && let Some((models, room)) = models.bedroom.as_ref().zip(bedroom)
                {
                    models.cot(room.tier)
                } else {
                    if matches!(asset, Asset::NightstandLamp) {
                        spawn_bedside_glow = true;
                    }
                    models.fixtures[asset as usize].clone()
                };
                if spawn_bedside_glow {
                    cmd.spawn((
                        crate::lighting_cycle::NightWindowLamp {
                            base_intensity: 20_000.0,
                        },
                        PointLight {
                            color: Color::srgb(1.0, 0.83, 0.56),
                            intensity: 0.0,
                            radius: 0.14,
                            range: 5.6,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_translation(BEDSIDE_LAMP_SOCKET + Vec3::Y * 0.25),
                        Visibility::Inherited,
                        ChildOf(parent),
                    ));
                }
                cmd.entity(child).insert(WorldAssetRoot(asset));
            } else if let Some(height) = fixture.mount_height_dm {
                let mut detail = Batch::default();
                accessory(&mut detail, fixture.role, f32::from(height) * 0.1);
                detail.spawn(cmd, self.meshes, self.assets, child);
            }
            self.items.push((fixture.point, parent));
        }
        if let Some(models) = &models.accents {
            const FLOOR_LAMP_PEDESTAL_H: f32 = 0.882;
            for &accent in self
                .accents
                .iter()
                .filter(|a| a.role == BedroomAccentRole::FloorLamp)
            {
                // Authored `bedroom136-floor-lamps.glb` is 0.469 m (reused scaled at 0.56x on
                // nightstands). Elevate standalone floor lamps on a walnut & brushed-brass column
                // to ~1.35 m standing height without altering nightstand bedside lamp proportions.
                let parent = cmd
                    .spawn((
                        Transform::from_translation(base(accent.point)).with_rotation(
                            Quat::from_rotation_y(-FRAC_PI_2 * f32::from(accent.facing)),
                        ),
                        Visibility::Hidden,
                        ChildOf(self.root),
                    ))
                    .id();
                let mut stand = Batch::default();
                let walnut = color([0.33, 0.23, 0.16], 1.0);
                let brass = color([0.74, 0.61, 0.34], 1.0);
                stand.surface_box(
                    Vec3::new(0.0, 0.022, 0.0),
                    Vec3::new(0.28, 0.044, 0.28),
                    walnut,
                    Surface::Oak,
                );
                stand.surface_box(
                    Vec3::new(0.0, 0.056, 0.0),
                    Vec3::new(0.14, 0.024, 0.14),
                    brass,
                    Surface::Sheet,
                );
                stand.surface_box(
                    Vec3::new(0.0, 0.468, 0.0),
                    Vec3::new(0.048, 0.80, 0.048),
                    walnut,
                    Surface::Oak,
                );
                stand.surface_box(
                    Vec3::new(0.0, 0.870, 0.0),
                    Vec3::new(0.17, 0.024, 0.17),
                    brass,
                    Surface::Sheet,
                );
                stand.spawn(cmd, self.meshes, self.assets, parent);
                cmd.spawn((
                    WorldAssetRoot(models.scene(accent)),
                    Transform::from_translation(Vec3::Y * FLOOR_LAMP_PEDESTAL_H),
                    Visibility::Inherited,
                    ChildOf(parent),
                ));
                cmd.spawn((
                    crate::lighting_cycle::NightWindowLamp {
                        base_intensity: 28_000.0,
                    },
                    PointLight {
                        color: Color::srgb(1.0, 0.85, 0.60),
                        intensity: 0.0,
                        radius: 0.18,
                        range: 6.8,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_translation(Vec3::Y * (FLOOR_LAMP_PEDESTAL_H + 0.34)),
                    Visibility::Inherited,
                    ChildOf(parent),
                ));
                self.items.push((accent.point, parent));
            }
        }
        if let Some(models) = &models.bath {
            for room in self.plan.domestic_rooms(self.floor.level) {
                if let Some(plan) = &room.bath {
                    self.bath(cmd, models, plan);
                }
            }
        }
        if let Some(models) = &models.bedroom {
            for room in bedroom::plans(self.plan, self.floor.level) {
                self.bedroom(cmd, models, room);
            }
        }
    }
}

fn support_panel(mesh: &mut Batch, role: DomesticRole) {
    let bedroom = matches!(role, BedroomPicture | BedroomMirror);
    let finish = if bedroom {
        [0.73, 0.68, 0.55]
    } else {
        [0.74, 0.78, 0.73]
    };
    let trim = if bedroom {
        [0.49, 0.35, 0.22]
    } else {
        [0.44, 0.57, 0.52]
    };
    // Keep one bay of the actual supporting wall when the upper floor is cut away.
    // The mount and its backing share the same directional visibility.
    mesh.surface_box(
        Vec3::new(0., 1.044, 0.047),
        Vec3::new(1.0, 2.086, 0.089),
        color(finish, 1.0),
        Surface::Concrete,
    );
    mesh.surface_box(
        Vec3::new(0., 0.086, 0.002),
        Vec3::new(1.0, 0.112, 0.034),
        color(trim, 1.0),
        Surface::Concrete,
    );
    mesh.surface_box(
        Vec3::new(0., 2.055, 0.034),
        Vec3::new(1.0, 0.056, 0.113),
        color(trim, 0.92),
        Surface::Concrete,
    );
}

fn accessory(mesh: &mut Batch, role: DomesticRole, height: f32) {
    let brass = color([0.53, 0.43, 0.27], 1.0);
    for x in [-0.15, 0.15] {
        mesh.surface_box(
            Vec3::new(x, height, -0.027),
            Vec3::new(0.030, 0.042, 0.054),
            brass,
            Surface::Sheet,
        );
    }
    mesh.surface_box(
        Vec3::new(0., height, -0.065),
        Vec3::new(0.33, 0.017, 0.018),
        brass,
        Surface::Sheet,
    );
    if role == TowelRail {
        for (i, x) in [-0.098, -0.048, 0.002, 0.052, 0.102]
            .into_iter()
            .enumerate()
        {
            mesh.surface_box(
                Vec3::new(x, height - 0.106, -0.085 - (i % 2) as f32 * 0.009),
                Vec3::new(0.049, 0.234 - (i % 3) as f32 * 0.006, 0.023),
                color([0.69, 0.78, 0.71], 0.92 + (i % 2) as f32 * 0.08),
                Surface::Concrete,
            );
        }
    } else {
        mesh.surface_oriented_box(
            Vec3::new(0.0, height - 0.011, -0.086),
            Vec3::new(0.131, 0.098, 0.099),
            Quat::IDENTITY,
            color([0.94, 0.90, 0.80], 1.0),
            Surface::Concrete,
        );
        mesh.surface_box(
            Vec3::new(0.008, height - 0.061, -0.132),
            Vec3::new(0.12, 0.082, 0.004),
            color([0.91, 0.87, 0.77], 1.0),
            Surface::Concrete,
        );
    }
}
