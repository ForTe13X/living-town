//! Signed bedroom furniture, decor supports and finishes.
use super::*;
use sandbox_world::stock::{ItemKind, StockContainer};
use std::collections::BTreeMap;
use surfaces::SurfaceBatches;
use worldgen::furnishing::domestic::{
    BedroomDecorKind, BedroomDecorMount, BedroomFinishTier, BedroomZoneKind, DomesticBedroomPlan,
    ResidentialSubroomKind,
};

pub(super) struct Models {
    storage: [[Handle<WorldAsset>; 3]; 2],
    cot: [Handle<WorldAsset>; 3],
    decor: [Handle<WorldAsset>; 4],
}

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let load = |name: &str, scene| {
            server.load(
                GltfAssetLabel::Scene(scene)
                    .from_asset(format!("kits/models/bedroom132-{name}.glb")),
            )
        };
        Self {
            storage: ["wardrobe", "hanging-bay"]
                .map(|name| std::array::from_fn(|index| load(name, index))),
            cot: std::array::from_fn(|tier| load("cot", tier)),
            decor: [
                "wall-botanical",
                "wall-textile",
                "top-reading",
                "top-ceramic",
            ]
            .map(|name| load(name, 0)),
        }
    }

    pub(super) fn cot(&self, tier: BedroomFinishTier) -> Handle<WorldAsset> {
        self.cot[tier_scene(tier)].clone()
    }
}

pub(in crate::assembly_view) fn plans(
    building: &BuildingPlan,
    level: i8,
) -> impl Iterator<Item = &DomesticBedroomPlan> {
    building
        .domestic_rooms(level)
        .iter()
        .filter_map(|room| room.bedroom.as_ref())
}

pub(in crate::assembly_view) fn grip(
    world: &Sandbox,
    before: &StockContainer,
    item: ItemKind,
) -> Option<Vec3> {
    let plan = world.active_building_plan()?;
    if before.role != PropRole::Shelf || before.room != RoomKind::Rest {
        return None;
    }
    use inhabited::stock::FittedTop;
    let top = if let sandbox_world::WorldSource::Region(r) = world.worldgen()
        && r.floor_fixtures(plan, before.at.level)
            .bed_at(before.at.point)
            .is_some_and(|bed| bed.overhead.is_some())
    {
        FittedTop::LinenBridge
    } else {
        let index = plans(plan, before.at.level).find_map(|room| {
            room.storage
                .iter()
                .position(|bay| bay.slot.point == before.at.point)
        })?;
        FittedTop::BedroomStorage {
            hanging: index != 0,
        }
    };
    let after = world
        .stock_within_reach()
        .into_iter()
        .find(|bin| bin.at == before.at)?;
    let units = |bin: &StockContainer| {
        bin.stacks
            .iter()
            .find(|stack| stack.item == item)
            .map_or(0, |stack| stack.quantity)
    };
    let source = if units(&after) < units(before) {
        before
    } else {
        &after
    };
    let contact = inhabited::stock::bedroom_storage_grip(top, &source.stacks, item)?;
    Some(ground(before.at.point) - ground(world.player()) + room_turn(before.facing) * contact)
}

pub(super) fn covers_mark(plan: &BuildingPlan, level: i8, mark: &RoomDressing) -> bool {
    plans(plan, level).any(|room| match mark.mount {
        DressingMount::Wall => room.decorations.iter().any(|decor| {
            matches!(decor.mount, BedroomDecorMount::Wall { inside, facing, .. }
                if inside == mark.anchor && mark.facing == (facing + 2) % 4)
        }),
        DressingMount::Furniture { .. } => {
            room.storage.iter().any(|bay| bay.slot.point == mark.anchor)
        }
    })
}

impl RoomView<'_> {
    pub(super) fn bedroom(
        &mut self,
        cmd: &mut Commands,
        models: &Models,
        bedroom: &DomesticBedroomPlan,
    ) {
        let base = |point| {
            self.section.base(
                StoreyPosition {
                    point,
                    level: self.floor.level,
                },
                self.plan.kind,
            )
        };
        let tier = tier_scene(bedroom.tier);
        for (index, bay) in bedroom.storage.iter().enumerate() {
            if self
                .equipment
                .bed_at(bay.slot.point)
                .is_some_and(|b| b.overhead.is_some())
            {
                continue;
            }
            let root = cmd
                .spawn((
                    Transform::from_translation(base(bay.slot.point))
                        .with_rotation(room_turn(bay.slot.facing)),
                    Visibility::Hidden,
                    ChildOf(self.root),
                    WorldAssetRoot(models.storage[index][tier].clone()),
                ))
                .id();
            self.items.push((bay.slot.point, root));
        }
        for decor in &bedroom.decorations {
            let (point, facing, offset, wall) = match decor.mount {
                BedroomDecorMount::Wall {
                    inside,
                    wall,
                    facing,
                    height_mm,
                } => {
                    let depth = if self.floor.edge_between(inside, wall).is_some() {
                        0.419
                    } else {
                        0.501
                    };
                    (
                        inside,
                        facing,
                        Vec3::new(0., f32::from(height_mm) * 0.001, depth),
                        true,
                    )
                }
                BedroomDecorMount::Surface {
                    support,
                    offset_mm,
                    height_mm,
                } => (
                    support.point,
                    support.facing,
                    Vec3::new(
                        f32::from(offset_mm[0]) * 0.001,
                        f32::from(height_mm) * 0.001,
                        f32::from(offset_mm[1]) * 0.001,
                    ),
                    false,
                ),
            };
            let asset = match decor.kind {
                BedroomDecorKind::BotanicalPrint => 0,
                BedroomDecorKind::TextilePrint => 1,
                BedroomDecorKind::ReadingSet => 2,
                BedroomDecorKind::CeramicSet => 3,
            };
            let turn = room_turn(facing);
            let root = cmd
                .spawn((
                    Transform::from_translation(base(point)).with_rotation(turn),
                    Visibility::Hidden,
                    ChildOf(self.root),
                ))
                .id();
            let model = cmd
                .spawn((
                    Transform::from_translation(offset).with_rotation(if wall {
                        Quat::from_rotation_y(std::f32::consts::PI)
                    } else {
                        Quat::IDENTITY
                    }),
                    Visibility::Inherited,
                    ChildOf(root),
                    WorldAssetRoot(models.decor[asset].clone()),
                ))
                .id();
            if wall {
                let normal = turn * Vec3::NEG_Z;
                cmd.entity(model).insert(ExteriorDetailFacing(normal));
                let backing = cmd
                    .spawn((
                        Transform::from_xyz(0., 0., offset.z),
                        Visibility::Inherited,
                        ExteriorDetailFacing(normal),
                        ChildOf(root),
                    ))
                    .id();
                let mut face = Batch::default();
                support_panel(&mut face, BedroomPicture);
                face.spawn(cmd, self.meshes, self.assets, backing);
            }
            self.items.push((point, root));
        }
    }
}

fn tier_scene(tier: BedroomFinishTier) -> usize {
    match tier {
        BedroomFinishTier::Serviceable => 0,
        BedroomFinishTier::Refined => 1,
        BedroomFinishTier::Premium => 2,
    }
}

fn room_turn(facing: u8) -> Quat {
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing))
}

#[derive(Clone, Copy)]
pub(in crate::assembly_view) struct FloorFinish {
    tier: BedroomFinishTier,
    mat_edges: Option<[bool; 4]>,
    subroom: Option<ResidentialSubroomKind>,
}

pub(in crate::assembly_view) fn finishes(
    building: &BuildingPlan,
    level: i8,
) -> BTreeMap<Point, FloorFinish> {
    let mut finishes = BTreeMap::new();
    for plan in plans(building, level) {
        for zone in &plan.zones {
            for &point in &zone.cells {
                finishes.insert(
                    point,
                    FloorFinish {
                        tier: plan.tier,
                        subroom: plan.subdivision.as_ref().and_then(|suite| {
                            suite
                                .rooms
                                .iter()
                                .find(|room| room.cells.binary_search(&point).is_ok())
                                .map(|room| room.kind)
                        }),
                        mat_edges: (zone.kind == BedroomZoneKind::Dressing).then(|| {
                            SIDES.map(|(dx, dy)| {
                                !zone.cells.contains(&Point::new(point.x + dx, point.y + dy))
                            })
                        }),
                    },
                );
            }
        }
    }
    finishes
}

pub(in crate::assembly_view) fn floor(out: &mut SurfaceBatches, at: Vec3, finish: FloorFinish) {
    let (surface, timber, weave) = match finish.tier {
        BedroomFinishTier::Serviceable => (Surface::Oak, [0.78, 0.68, 0.57], [0.28, 0.39, 0.37]),
        BedroomFinishTier::Refined => {
            (Surface::UpperBoards, [0.90, 0.85, 0.72], [0.40, 0.47, 0.43])
        }
        BedroomFinishTier::Premium => (
            Surface::LivingParquet,
            [0.87, 0.78, 0.65],
            [0.45, 0.28, 0.32],
        ),
    };
    let (surface, timber) = match finish.subroom {
        Some(ResidentialSubroomKind::Dressing) => (Surface::UpperBoards, [0.77, 0.68, 0.56]),
        Some(ResidentialSubroomKind::Flex) => (Surface::Oak, [0.73, 0.79, 0.70]),
        _ => (surface, timber),
    };
    out.with(surface)
        .horizontal(at, Vec2::ONE, color(timber, 1.));
    if let Some([north, east, south, west]) = finish.mat_edges {
        let fabric = out.with(Surface::BankCarpet);
        for (margin, y, tone) in [(0.09, 0.004, 0.73), (0.135, 0.005, 1.13)] {
            let edge = |exposed| if exposed { margin } else { 0. };
            let start = Vec2::new(edge(west), edge(north));
            let end = Vec2::new(edge(east), edge(south));
            let shift = (start - end) * 0.5;
            fabric.horizontal(
                at + Vec3::new(shift.x, y, shift.y),
                Vec2::ONE - start - end,
                color(weave, tone),
            );
        }
    }
}
