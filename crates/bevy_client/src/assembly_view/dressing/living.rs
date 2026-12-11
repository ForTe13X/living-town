//! Finishes and original decor on the signed domestic living-room supports.
use super::*;
use std::collections::BTreeMap;
use surfaces::SurfaceBatches;
use worldgen::furnishing::living::{
    LivingDecorKind, LivingDecorMount, LivingFinishTier, LivingRoomPlan,
};

pub(super) struct Models([Handle<WorldAsset>; 6]);

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        Self(
            [
                "wall-botanical",
                "wall-landscape",
                "wall-ledge",
                "top-stoneware",
                "top-reading",
                "top-greenery",
            ]
            .map(|name| {
                server.load(
                    GltfAssetLabel::Scene(0)
                        .from_asset(format!("kits/models/living128-{name}.glb")),
                )
            }),
        )
    }

    fn scene(&self, server: &AssetServer, kind: LivingDecorKind) -> Handle<WorldAsset> {
        use LivingDecorKind::*;
        self.0[match kind {
            Botanical => 0,
            Landscape => 1,
            Ledge => 2,
            Ceramics => 3,
            ReadingSet => 4,
            Bonsai => 5,
            Composition(composition) => {
                return server.load(
                    GltfAssetLabel::Scene(composition.scene_index())
                        .from_asset("kits/models/living137-cabinet-compositions.glb"),
                );
            }
        }]
        .clone()
    }
}

pub(super) struct View<'a> {
    pub root: Entity,
    pub section: inhabited::Section,
    pub floor: &'a FloorPlan,
    pub building: BuildingKind,
    pub items: &'a mut Vec<(Point, Entity)>,
    pub cabinet_decor: &'a mut Vec<(Point, Entity)>,
    pub assets: &'a ViewAssets,
    pub meshes: &'a mut Assets<Mesh>,
}

impl View<'_> {
    pub(super) fn place(
        &mut self,
        cmd: &mut Commands,
        server: &AssetServer,
        models: &Models,
        rooms: &[LivingRoomPlan],
    ) {
        for (tier, decor) in rooms
            .iter()
            .flat_map(|room| room.decorations.iter().map(move |decor| (room.tier, decor)))
        {
            let (point, offset, facing, wall) = match decor.mount {
                LivingDecorMount::Wall {
                    inside,
                    wall,
                    facing,
                    height_mm,
                } => {
                    let depth = if self.floor.edge_between(inside, wall).is_some() {
                        0.407
                    } else {
                        0.466
                    };
                    (
                        inside,
                        Vec3::new(0., f32::from(height_mm) * 0.001, depth),
                        facing,
                        true,
                    )
                }
                LivingDecorMount::Surface { support, offset_mm } => (
                    support.point,
                    Vec3::new(
                        f32::from(offset_mm[0]) * 0.001,
                        lounge::CABINET_TOP,
                        f32::from(offset_mm[1]) * 0.001,
                    ),
                    support.facing,
                    false,
                ),
            };
            let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing));
            let base = self.section.base(
                StoreyPosition {
                    point,
                    level: self.floor.level,
                },
                self.building,
            );
            let root = cmd
                .spawn((
                    Transform::from_translation(base),
                    Visibility::Hidden,
                    ChildOf(self.root),
                ))
                .id();
            let model = cmd
                .spawn((
                    Transform::from_translation(turn * offset)
                        .with_rotation(turn * Quat::from_rotation_y(std::f32::consts::PI)),
                    ChildOf(root),
                    WorldAssetRoot(models.scene(server, decor.kind)),
                ))
                .id();
            if wall {
                cmd.entity(model)
                    .insert(ExteriorDetailFacing(turn * Vec3::NEG_Z));
                self.wall_bay(cmd, root, turn, offset.z, tier);
            } else {
                self.cabinet_decor.push((point, model));
            }
            self.items.push((point, root));
        }
    }

    fn wall_bay(
        &mut self,
        cmd: &mut Commands,
        root: Entity,
        turn: Quat,
        depth: f32,
        tier: LivingFinishTier,
    ) {
        // The ordinary cutaway lowers some signed partitions. Retain the mounted bay's
        // room-facing lining and trim with the same facing mask as the art it supports.
        let support = cmd
            .spawn((
                Transform::from_rotation(turn),
                ExteriorDetailFacing(turn * Vec3::NEG_Z),
                ChildOf(root),
            ))
            .id();
        let (paint, trim) = match tier {
            LivingFinishTier::Serviceable => ([0.800, 0.771, 0.680], [0.51, 0.421, 0.324]),
            LivingFinishTier::Refined => ([0.736, 0.771, 0.695], [0.40, 0.484, 0.419]),
            LivingFinishTier::Premium => ([0.825, 0.779, 0.689], [0.386, 0.277, 0.195]),
        };
        let mut face = Batch::default();
        face.box_at(
            Vec3::new(0., 1.175, depth + 0.023),
            Vec3::new(0.994, 2.35, 0.044),
            color(paint, 1.),
        );
        face.box_at(
            Vec3::new(0., 0.105, depth - 0.006),
            Vec3::new(0.994, 0.165, 0.025),
            color(trim, 1.),
        );
        face.box_at(
            Vec3::new(0., 2.313, depth - 0.006),
            Vec3::new(0.994, 0.061, 0.022),
            color(trim, 1.11),
        );
        face.spawn(cmd, self.meshes, self.assets, support);
    }
}

pub(in crate::assembly_view) fn floor(out: &mut SurfaceBatches, at: Vec3, tier: LivingFinishTier) {
    let (surface, tone) = match tier {
        LivingFinishTier::Serviceable => (Surface::Oak, [0.81, 0.72, 0.62]),
        LivingFinishTier::Refined => (Surface::UpperBoards, [0.93, 0.87, 0.75]),
        LivingFinishTier::Premium => (Surface::LivingParquet, [0.96, 0.89, 0.78]),
    };
    out.with(surface).horizontal(at, Vec2::ONE, color(tone, 1.));
}

pub(in crate::assembly_view) fn floor_tiers(
    binding: Option<Binding<'_>>,
) -> BTreeMap<Point, LivingFinishTier> {
    binding
        .map(Binding::living_rooms)
        .iter()
        .flat_map(|rooms| rooms.iter())
        .flat_map(|room| {
            room.zones
                .iter()
                .flat_map(|zone| zone.cells.iter().map(|&p| (p, room.tier)))
        })
        .collect()
}

pub(super) fn upholstery(tier: LivingFinishTier) -> u8 {
    match tier {
        LivingFinishTier::Serviceable => 1,
        LivingFinishTier::Refined => 3,
        LivingFinishTier::Premium => 0,
    }
}
