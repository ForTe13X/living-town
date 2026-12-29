//! Use the fitted dry and wet zones for tilework and physically supported details.
use super::*;
use crate::assembly_view::room_floors::bath_colors;
use worldgen::furnishing::domestic::{
    BathDecorationKind, BathDecorationSupport, BathFinishTier, BathZoneKind, DomesticBathPlan,
};

pub(super) struct Models {
    accessories: [Handle<WorldAsset>; 4],
    porcelain: [Handle<WorldAsset>; 2],
}

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let load = |prefix, name| {
            server.load(
                GltfAssetLabel::Scene(0).from_asset(format!("kits/models/{prefix}-{name}.glb")),
            )
        };
        Self {
            accessories: ["soap-rim", "soap-wall", "towel-rack", "toiletry-ledge"]
                .map(|name| load("bath124", name)),
            porcelain: ["sage", "sand"].map(|name| load("guest-floor-porcelain", name)),
        }
    }

    fn floor(&self, tier: BathFinishTier, zone: BathZoneKind) -> Option<&Handle<WorldAsset>> {
        match (tier, zone) {
            (BathFinishTier::Refined, BathZoneKind::Wet) => Some(&self.porcelain[0]),
            (BathFinishTier::Premium, BathZoneKind::Circulation | BathZoneKind::Vanity) => {
                Some(&self.porcelain[1])
            }
            _ => None,
        }
    }
}

impl RoomView<'_> {
    pub(super) fn bath(&mut self, cmd: &mut Commands, models: &Models, plan: &DomesticBathPlan) {
        let base = |point| {
            self.section.base(
                StoreyPosition {
                    point,
                    level: self.floor.level,
                },
                self.plan.kind,
            )
        };
        for zone in &plan.zones {
            let Some(porcelain) = models.floor(plan.tier, zone.kind) else {
                continue;
            };
            for &point in &zone.cells {
                let entity = cmd
                    .spawn((
                        Transform::from_translation(base(point) + Vec3::Y * 0.024),
                        Visibility::Hidden,
                        ChildOf(self.root),
                        WorldAssetRoot(porcelain.clone()),
                    ))
                    .id();
                self.items.push((point, entity));
            }
        }
        for detail in &plan.decorations {
            let (point, facing, offset, wall, asset) = match detail.support {
                BathDecorationSupport::VanityRim {
                    anchor,
                    facing,
                    offset_mm,
                    ..
                } => (
                    anchor,
                    facing,
                    Vec3::from_array(offset_mm.map(|mm| f32::from(mm) * 0.001)),
                    false,
                    0,
                ),
                BathDecorationSupport::Wall {
                    bay,
                    facing,
                    height_mm,
                    ..
                } => {
                    let (dx, dz) = SIDES[usize::from((facing + 2) % 4)];
                    let wall = Point::new(bay.x + dx, bay.y + dz);
                    let surface = if self.floor.edge_between(bay, wall).is_some() {
                        0.419
                    } else {
                        0.501
                    };
                    let asset = match detail.kind {
                        BathDecorationKind::SoapDish => 1,
                        BathDecorationKind::TowelRack => 2,
                        BathDecorationKind::ToiletryLedge => 3,
                    };
                    (
                        bay,
                        facing,
                        Vec3::new(0., f32::from(height_mm) * 0.001, surface),
                        true,
                        asset,
                    )
                }
            };
            if self
                .equipment
                .washing
                .iter()
                .any(|s| s.side.at.point == point && (!wall || s.side.facing == facing))
            {
                continue;
            }
            let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing));
            let parent = cmd
                .spawn((
                    Transform::from_translation(base(point)).with_rotation(turn),
                    Visibility::Hidden,
                    ChildOf(self.root),
                ))
                .id();
            let mount = cmd
                .spawn((
                    Transform::from_translation(offset),
                    Visibility::Inherited,
                    ChildOf(parent),
                    WorldAssetRoot(models.accessories[asset].clone()),
                ))
                .id();
            if wall {
                cmd.entity(mount)
                    .insert(ExteriorDetailFacing(turn * Vec3::NEG_Z));
                let backing = cmd
                    .spawn((
                        Transform::from_translation(Vec3::Z * offset.z),
                        Visibility::Inherited,
                        ChildOf(parent),
                        ExteriorDetailFacing(turn * Vec3::NEG_Z),
                    ))
                    .id();
                let mut panel = Batch::default();
                let (dry, wet) = bath_colors(plan.tier);
                panel.box_at(
                    Vec3::new(0., 0.72, 0.047),
                    Vec3::new(1., 1.44, 0.089),
                    color(dry, 1.02),
                );
                panel.box_at(
                    Vec3::new(0., 1.435, 0.024),
                    Vec3::new(1., 0.028, 0.065),
                    color(wet, 0.95),
                );
                panel.spawn(cmd, self.meshes, self.assets, backing);
            }
            self.items.push((point, parent));
        }
    }
}
