//! Guest-room art is mounted on the registered suite's actual furniture, walls and floor.
use super::*;
use inhabited::stock::FittedTop;
use std::sync::OnceLock;
use worldgen::PropSlot;
use worldgen::furnishing::lodging::{
    GuestAccess, GuestAdornment, GuestBathKind, GuestFinishTier, GuestRoom, GuestRoomStyle,
    GuestTvSupport, GuestWall, guest_rooms,
};
use worldgen::regional::LODGING_PORCELAIN_REGION_GENERATOR_VERSION;

#[path = "lodging_decor.rs"]
mod lodging_decor;

pub(super) fn rooms(plan: &BuildingPlan, level: i8) -> &[GuestRoom] {
    guest_rooms(plan, level)
}

pub(super) fn replaces(room: &GuestRoom, slot: &PropSlot) -> bool {
    room.beds.iter().any(|b| {
        (slot.role == PropRole::Cot && b.head == slot.point)
            || (slot.role == PropRole::BedFoot && b.occupied().any(|p| p == slot.point))
    }) || [
        room.desk,
        room.wardrobe,
        room.bookshelf,
        room.chair,
        room.nightstand,
        room.television.map(|tv| tv.slot),
    ]
    .contains(&Some(*slot))
        || room.bath.iter().any(|f| f.slot == *slot)
        || room.counters.contains(slot)
}

pub(super) fn stock_trays(room: &GuestRoom, trays: &mut Vec<(Point, FittedTop)>) {
    let mut tray = |slot: Option<PropSlot>, center, size| {
        if let Some(slot) = slot {
            trays.push((slot.point, FittedTop::Furniture((center, size))));
        }
    };
    tray(
        room.wardrobe,
        Vec3::new(0.214, 0.719, -0.043),
        Vec2::new(0.313, 0.319),
    );
    tray(
        room.nightstand,
        Vec3::new(-0.041, 0.613, -0.177),
        Vec2::new(0.514, 0.145),
    );
    tray(
        room.desk,
        Vec3::new(-0.071, 0.779, -0.179),
        Vec2::new(0.655, 0.162),
    );
    for &counter in &room.counters {
        tray(
            Some(counter),
            Vec3::new(0., court::COUNTER_TOP, -0.189),
            Vec2::new(0.80, 0.168),
        );
    }
    for bath in &room.bath {
        if bath.kind == GuestBathKind::Sink {
            tray(
                Some(bath.slot),
                Vec3::new(0., 1.163, 0.289),
                Vec2::new(0.576, 0.155),
            );
        }
    }
    if let Some(tv) = room.television
        && tv.support == GuestTvSupport::LowStand
    {
        tray(
            Some(tv.slot),
            Vec3::new(0., 0.145, -0.06),
            Vec2::new(0.63, 0.32),
        );
    }
}

pub(super) type Asset = Handle<WorldAsset>;
pub(super) struct Models {
    server: AssetServer,
    frames: [Asset; 4],
    twins: Option<twin_rooms::Models>,
    covers: [[[Asset; 2]; 2]; 4],
    right_used: [[Asset; 2]; 2],
    floor: [Asset; 3],
    sage: OnceLock<Asset>,
    sand: OnceLock<Asset>,
    decor: OnceLock<lodging_decor::Models>,
    bath: [Asset; 4],
    case: Asset,
    wardrobe: Asset,
    desk: Asset,
    tv_case: Asset,
    water: Asset,
    lamp: Asset,
    mirror: Asset,
}

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let load = |name: &str, scene| {
            server.load(
                GltfAssetLabel::Scene(scene).from_asset(format!("kits/models/guest-{name}.glb")),
            )
        };
        let kinds = ["motel", "hotel", "motel-double", "hotel-double"];
        Self {
            server: server.clone(),
            frames: kinds.map(|s| load(&format!("{s}-bed"), 0)),
            twins: None,
            covers: kinds.map(|s| {
                ["made", "used"]
                    .map(|change| std::array::from_fn(|n| load(&format!("{s}-{change}"), n)))
            }),
            right_used: ["motel", "hotel"]
                .map(|s| std::array::from_fn(|n| load(&format!("{s}-double-used-right"), n))),
            floor: ["floor-laurel", "floor-claret", "floor-tile"].map(|s| load(s, 0)),
            sage: OnceLock::new(),
            sand: OnceLock::new(),
            decor: OnceLock::new(),
            bath: ["sink", "toilet", "tub", "shower"].map(|s| load(s, 0)),
            case: load("nightstand", 0),
            wardrobe: load("wardrobe", 0),
            desk: load("writing-desk", 0),
            tv_case: load("drawer-stand", 0),
            water: load("water-set", 0),
            mirror: load("mirror", 0),
            lamp: server
                .load(GltfAssetLabel::Scene(0).from_asset("kits/models/parlor-reading-lamp.glb")),
        }
    }
    pub(super) fn prepare_twins(&mut self, server: &AssetServer, rooms: &[GuestRoom]) {
        if self.twins.is_none()
            && rooms
                .iter()
                .any(|room| room.shared_twin_surface().is_some())
        {
            self.twins = Some(twin_rooms::Models::load(server));
        }
    }

    fn bathroom_floor(&self, version: u32, style: GuestRoomStyle) -> &Asset {
        let (handle, path) = match glazed_floor(version, style) {
            Some(Porcelain::Sage) => (&self.sage, "kits/models/guest-floor-porcelain-sage.glb"),
            Some(Porcelain::Sand) => (&self.sand, "kits/models/guest-floor-porcelain-sand.glb"),
            None => return &self.floor[2],
        };
        handle.get_or_init(|| self.server.load(GltfAssetLabel::Scene(0).from_asset(path)))
    }

    fn decor(&self) -> &lodging_decor::Models {
        self.decor
            .get_or_init(|| lodging_decor::Models::load(&self.server))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Porcelain {
    Sage,
    Sand,
}

fn glazed_floor(version: u32, style: GuestRoomStyle) -> Option<Porcelain> {
    if version < LODGING_PORCELAIN_REGION_GENERATOR_VERSION {
        return None;
    }
    use GuestRoomStyle::*;
    match style {
        MixedHotel => Some(Porcelain::Sage),
        DiningHotel => Some(Porcelain::Sand),
        // Roadside and motor-court programs use the original wet-room ceramic
        // alongside their existing trim, including the outdoor gallery tiers.
        MotorCourt | CompactRoadside | CompactTowerVariant | GalleryLampCourt
        | GalleryWritingCourt | GalleryPrintCourt => None,
    }
}

#[cfg(test)]
mod floor_tests {
    use super::*;

    #[test]
    fn glaze_applies_to_the_two_verified_wet_room_programs() {
        let version = LODGING_PORCELAIN_REGION_GENERATOR_VERSION;
        use GuestRoomStyle::*;
        assert_eq!(glazed_floor(version, MixedHotel), Some(Porcelain::Sage));
        assert_eq!(glazed_floor(version, DiningHotel), Some(Porcelain::Sand));
        for style in [MixedHotel, DiningHotel] {
            assert_eq!(glazed_floor(version - 1, style), None);
        }
        for style in [
            CompactRoadside,
            CompactTowerVariant,
            MotorCourt,
            GalleryLampCourt,
            GalleryWritingCourt,
            GalleryPrintCourt,
        ] {
            assert_eq!(glazed_floor(version, style), None);
        }
    }
}

fn model(cmd: &mut Commands, parent: Entity, handle: &Asset, at: Vec3) -> Entity {
    cmd.spawn((
        WorldAssetRoot(handle.clone()),
        Transform::from_translation(at),
        ChildOf(parent),
    ))
    .id()
}

enum Covers {
    SingleScene {
        parent: Entity,
        handles: [Asset; 2],
        center: Vec3,
        shown: Option<Entity>,
    },
    Preloaded([Entity; 2]),
}

pub(super) struct Bed {
    head: StoreyPosition,
    covers: Covers,
    used: Option<bool>,
}

impl Bed {
    pub(super) fn refresh(&mut self, cmd: &mut Commands, world: &Sandbox, plan: &BuildingPlan) {
        let used = world.lodging_bed_used(plan, self.head.level, self.head.point);
        if self.used == Some(used) {
            return;
        }
        match &mut self.covers {
            Covers::SingleScene {
                parent,
                handles,
                center,
                shown,
            } => {
                if let Some(old) = shown.take() {
                    cmd.entity(old).despawn();
                }
                *shown = Some(model(cmd, *parent, &handles[usize::from(used)], *center));
            }
            Covers::Preloaded(states) => {
                cmd.entity(states[usize::from(!used)])
                    .insert(Visibility::Hidden);
                cmd.entity(states[usize::from(used)])
                    .insert(Visibility::Inherited);
            }
        }
        self.used = Some(used);
    }
}

pub(super) struct Visitor<'a> {
    pub world: &'a Sandbox,
    pub plan: &'a BuildingPlan,
    pub floor: &'a FloorPlan,
    pub section: inhabited::Section,
    pub root: Entity,
    pub meshes: &'a mut Assets<Mesh>,
    pub assets: &'a ViewAssets,
    pub models: &'a Models,
    pub gallery: Option<&'a gallery::Models>,
    pub court: Option<&'a court::Models>,
    pub focal: &'a focal::Models,
    pub items: &'a mut Vec<(Point, Entity)>,
    pub beds: &'a mut Vec<Bed>,
    pub screens: &'a mut Vec<focal::Screen>,
}

impl Visitor<'_> {
    /// The public counter and print use the same rear wall the player looks toward. Follow its
    /// true doors and glazing; never reveal the neighboring private bay through the cutaway.
    pub(super) fn reception_backdrop(&mut self, cmd: &mut Commands, marks: &[RoomDressing]) {
        if self.plan.kind != BuildingKind::Motel || self.floor.level != 0 {
            return;
        }
        let WorldSource::Region(region) = self.world.worldgen() else {
            return;
        };
        let Some(site) = region.motel_building_at(self.plan.id).map(|m| m.site) else {
            return;
        };
        let Some(mark) = marks.iter().find(|m| {
            m.kind == DressingKind::Painting
                && site.space_at(self.world.seed(), m.anchor)
                    == Some(worldgen::motel::MotelSpace::Reception)
                && self.section.observes(self.world, self.position(m.anchor))
        }) else {
            return;
        };
        let cells = self.floor.room_region(mark.anchor, |p| {
            site.space_at(self.world.seed(), p) == Some(worldgen::motel::MotelSpace::Reception)
        });
        let parent = self.fixture(cmd, mark.anchor, 0);
        lodging_walls::line(self, cmd, parent, mark.anchor, &cells, 1);
    }
    fn position(&self, point: Point) -> StoreyPosition {
        StoreyPosition {
            point,
            level: self.floor.level,
        }
    }
    fn fixture(&mut self, cmd: &mut Commands, point: Point, facing: u8) -> Entity {
        let base = self.section.base(self.position(point), self.plan.kind);
        let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing));
        let e = cmd
            .spawn((
                Transform::from_translation(base).with_rotation(turn),
                Visibility::Hidden,
                ChildOf(self.root),
            ))
            .id();
        self.items.push((point, e));
        e
    }
    fn floor_finish(
        &mut self,
        cmd: &mut Commands,
        anchor: Point,
        floor: &Asset,
        wall_style: usize,
    ) {
        let cells = self.floor.room_region(anchor, |_| true);
        if cells.is_empty() {
            return;
        }
        let parent = self.fixture(cmd, anchor, 0);
        for point in &cells {
            let offset = Vec3::new(
                (point.x - anchor.x) as f32,
                0.024,
                (point.y - anchor.y) as f32,
            );
            model(cmd, parent, floor, offset);
        }
        lodging_walls::line(self, cmd, parent, anchor, &cells, wall_style);
    }
    fn wall(&mut self, cmd: &mut Commands, mark: GuestWall, mirror: bool, dye: u8) {
        let parent = self.fixture(cmd, mark.point, mark.facing);
        let normal = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(mark.facing)) * Vec3::NEG_Z;
        let mount = cmd
            .spawn((
                Transform::IDENTITY,
                Visibility::Inherited,
                ExteriorDetailFacing(normal),
                ChildOf(parent),
            ))
            .id();
        if mirror {
            model(cmd, mount, &self.models.mirror, Vec3::NEG_Z * 0.023);
        } else {
            painting::guest(
                cmd,
                self.meshes,
                self.assets,
                mount,
                dye,
                self.court.is_some(),
            );
        }
    }
    fn decorate(
        &mut self,
        cmd: &mut Commands,
        parent: Entity,
        room: &GuestRoom,
        slot: PropSlot,
        support: lodging_decor::Support,
    ) {
        if let Some(decor) = room
            .decorations()
            .iter()
            .find(|decor| decor.support == slot)
        {
            self.models
                .decor()
                .place(cmd, parent, decor.kind, support, self.meshes, self.assets);
        }
    }

    pub(super) fn spawn(&mut self, cmd: &mut Commands, room: &GuestRoom) {
        let Some(first) = room.beds.first() else {
            return;
        };
        if !self.section.observes(self.world, self.position(first.head))
            && !self
                .section
                .observes(self.world, self.position(room.bath_door))
        {
            return;
        }
        let family = usize::from(room.access == GuestAccess::Corridor);
        let dye =
            (room.entrance.x ^ room.entrance.y ^ i32::from(self.floor.level)).rem_euclid(8) as u8;
        let bedding_dye = match room.suite.as_ref().map(|suite| suite.tier) {
            Some(GuestFinishTier::Serviceable) => 1,
            Some(GuestFinishTier::Premium) => 0,
            Some(GuestFinishTier::Refined) | None => usize::from(dye % 2),
        };
        let carpet =
            (self.plan.id.x ^ self.plan.id.y ^ (self.world.seed() as i32)).rem_euclid(2) as usize;
        let models = self.models;
        let twins = room.shared_twin_surface().and(models.twins.as_ref());
        self.floor_finish(cmd, first.head, &models.floor[carpet], carpet);
        if let Some(bath) = room.bath.first() {
            let finish = models.bathroom_floor(self.world.generation_version(), room.style);
            self.floor_finish(cmd, bath.slot.point, finish, 2);
        }
        for bed in &room.beds {
            let parent = self.fixture(cmd, bed.head, bed.facing);
            let style = family + usize::from(bed.companion.is_some()) * 2;
            let lateral = bed.companion.map_or(0., |[other, _]| {
                let (dx, dz) = SIDES[usize::from(bed.facing)];
                ((other.x - bed.head.x) * -dz + (other.y - bed.head.y) * dx) as f32 * 0.5
            });
            let center = Vec3::new(lateral, 0., -0.5);
            let (frame, covers) = if let Some(set) = twins {
                (&set.frame[carpet], set.covers(carpet, bed))
            } else {
                let used = if lateral < -0.1 {
                    &self.models.right_used[style % 2][bedding_dye]
                } else {
                    &self.models.covers[style][1][bedding_dye]
                };
                (
                    &self.models.frames[style],
                    [
                        self.models.covers[style][0][bedding_dye].clone(),
                        used.clone(),
                    ],
                )
            };
            model(cmd, parent, frame, center);
            let covers = if twins.is_some() {
                // Both twins can turn down in the same tick. Keep their alternate coverlet
                // scenes instantiated so a change never exposes the unloaded mattress frame.
                Covers::Preloaded(covers.map(|handle| {
                    let entity = model(cmd, parent, &handle, center);
                    cmd.entity(entity).insert(Visibility::Hidden);
                    entity
                }))
            } else {
                Covers::SingleScene {
                    parent,
                    handles: covers,
                    center,
                    shown: None,
                }
            };
            self.beds.push(Bed {
                head: self.position(bed.head),
                covers,
                used: None,
            });
        }
        for (slot, handle) in [
            (
                room.nightstand,
                twins.map_or(&self.models.case, |set| &set.case[carpet]),
            ),
            (room.wardrobe, &self.models.wardrobe),
            (
                room.desk,
                twins.map_or(&self.models.desk, |set| &set.table[carpet]),
            ),
        ] {
            if let Some(slot) = slot {
                let parent = self.fixture(cmd, slot.point, slot.facing);
                model(cmd, parent, handle, Vec3::ZERO);
                if room.desk == Some(slot) {
                    self.decorate(cmd, parent, room, slot, lodging_decor::Support::Desk);
                } else if room.nightstand == Some(slot) {
                    self.decorate(cmd, parent, room, slot, lodging_decor::Support::Nightstand);
                }
                let desk_lamp = room.desk == Some(slot) && room.desk_lamp;
                if room.nightstand == Some(slot) && room.has_lamp || desk_lamp {
                    let h = if desk_lamp { 0.779 } else { 0.613 };
                    let (at, lamp) = if let Some(set) = twins {
                        (Vec3::new(0.0, h, 0.091), &set.lamp[carpet])
                    } else {
                        (Vec3::new(0.130, h, 0.079), &self.models.lamp)
                    };
                    model(cmd, parent, lamp, at);
                    cmd.spawn((
                        PointLight {
                            color: Color::srgb(1., 0.88, 0.71),
                            intensity: 16_000.,
                            radius: 0.15,
                            range: 3.6,
                            ..default()
                        },
                        Transform::from_translation(at + Vec3::Y * 0.345),
                        ChildOf(parent),
                    ));
                }
                if let Some((_, object)) = room.adornment.filter(|(support, _)| *support == slot) {
                    let at = if room.desk == Some(slot) {
                        Vec3::new(0.218, 0.779, 0.123)
                    } else {
                        Vec3::new(0.068, 0.613, 0.091)
                    };
                    match object {
                        GuestAdornment::WaterSet => {
                            model(cmd, parent, &self.models.water, at);
                        }
                        GuestAdornment::MiniatureTree | GuestAdornment::Pottery => {
                            if let Some(models) = self.gallery {
                                let handle = if object == GuestAdornment::MiniatureTree {
                                    &models.tree
                                } else {
                                    &models.pottery
                                };
                                model(cmd, parent, handle, at);
                                continue;
                            }
                            let kind = if object == GuestAdornment::MiniatureTree {
                                DressingKind::Bonsai
                            } else {
                                DressingKind::Earthenware
                            };
                            let mut detail = Batch::default();
                            objects::draw(&mut detail, at, Quat::IDENTITY, kind, dye);
                            detail.spawn(cmd, self.meshes, self.assets, parent);
                        }
                    }
                }
            }
        }
        if let Some(models) = self.court {
            let end = room.counter_dressing();
            for (i, slot) in room.counters.iter().enumerate() {
                let parent = self.fixture(cmd, slot.point, slot.facing);
                let dressing = end
                    .filter(|(support, _)| support == slot)
                    .map(|(_, kind)| kind);
                models.cabinet(cmd, parent, carpet, i == 0, dressing);
                self.decorate(cmd, parent, room, *slot, lodging_decor::Support::Counter);
            }
        }
        if let Some(slot) = room.bookshelf
            && room.decorations().iter().any(|decor| decor.support == slot)
        {
            let parent = self.fixture(cmd, slot.point, slot.facing);
            self.decorate(cmd, parent, room, slot, lodging_decor::Support::Bookcase);
        }
        if let Some(slot) = room.chair {
            let parent = self.fixture(cmd, slot.point, slot.facing);
            self.focal.spare_chair(cmd, parent);
        }
        if let Some(tv) = room.television {
            let parent = self.fixture(cmd, tv.slot.point, tv.slot.facing);
            match tv.support {
                GuestTvSupport::Drawers => {
                    model(cmd, parent, &self.models.tv_case, Vec3::ZERO);
                }
                GuestTvSupport::WritingTable => {
                    model(cmd, parent, &self.models.desk, Vec3::ZERO);
                }
                GuestTvSupport::LowStand | GuestTvSupport::FloorConsole => {}
            }
            self.screens.push(self.focal.guest_tv(
                cmd,
                parent,
                self.position(tv.slot.point),
                tv.support,
            ));
        }
        for f in &room.bath {
            let parent = self.fixture(cmd, f.slot.point, f.slot.facing);
            let n = match f.kind {
                GuestBathKind::Sink => 0,
                GuestBathKind::Toilet => 1,
                GuestBathKind::Tub => 2,
                GuestBathKind::Shower => 3,
            };
            model(cmd, parent, &self.models.bath[n], Vec3::ZERO);
        }
        if let Some(mark) = room.mirror {
            self.wall(cmd, mark, true, dye);
        }
        if let Some(mark) = room.painting {
            self.wall(cmd, mark, false, dye);
        }
    }
}

#[path = "lodging_walls.rs"]
mod lodging_walls;
