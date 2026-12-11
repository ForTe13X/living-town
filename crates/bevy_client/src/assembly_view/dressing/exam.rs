//! Project signed examination workstations, wall fittings and privacy panels.
use super::*;
use crate::scene_kit::{FixtureFamily, FixtureTier};
use inhabited::{Section, stock::FittedTop};
use std::sync::OnceLock;
use worldgen::regional::{
    MedicalExamFixture, MedicalExamFixtureKind as FixtureKind,
    MedicalExamWallFixtureKind as MountKind, MedicalExamWorkgroup,
};

pub(super) fn groups<'a>(world: &'a Sandbox, plan: &BuildingPlan) -> &'a [MedicalExamWorkgroup] {
    match world.worldgen() {
        WorldSource::Region(region) if plan.kind == BuildingKind::Hospital => {
            region.medical_exam_workgroups(plan.id)
        }
        _ => &[],
    }
}

fn turn(facing: u8) -> Quat {
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing))
}

fn joined_offset(group: &MedicalExamWorkgroup, fixture: &MedicalExamFixture) -> Vec3 {
    let Some(prep) = group.prep else {
        return Vec3::ZERO;
    };
    let direction = ground(prep.at.point) - ground(group.wash.at.point);
    match fixture.kind {
        FixtureKind::Wash => direction * 0.106,
        FixtureKind::SterilePrep => -direction * 0.106,
        _ => Vec3::ZERO,
    }
}

pub(super) fn stock(group: &MedicalExamWorkgroup, trays: &mut Vec<(Point, FittedTop)>) {
    for fixture in group.fixtures() {
        let (center, clear) = match fixture.kind {
            // The raised dry ledge keeps the real bandages out of the basin.
            FixtureKind::Wash => (Vec3::new(0., 1.200, 0.164), Vec2::new(0.610, 0.152)),
            FixtureKind::SterilePrep => stock_support(FixtureFamily::ExamPrep),
            FixtureKind::WashPrep => (Vec3::new(0.2485, 0.912, -0.0235), Vec2::new(0.207, 0.457)),
            FixtureKind::Records => stock_support(FixtureFamily::ExamRecords),
        };
        let local = turn(fixture.facing).inverse() * joined_offset(group, fixture);
        trays.push((
            fixture.at.point,
            FittedTop::Furniture((center + local, clear)),
        ));
    }
}

fn stock_support(family: FixtureFamily) -> (Vec3, Vec2) {
    let support = family.stock();
    (
        Vec3::from_array(support.center),
        Vec2::from_array(support.size),
    )
}

pub(super) struct Models {
    wash: Handle<WorldAsset>,
    prep: Handle<WorldAsset>,
    compact: Handle<WorldAsset>,
    records: Handle<WorldAsset>,
    ledge: Handle<WorldAsset>,
    cabinet: Handle<WorldAsset>,
    chart: Handle<WorldAsset>,
    server: AssetServer,
    privacy: OnceLock<Handle<WorldAsset>>,
    consultation: OnceLock<Handle<WorldAsset>>,
}

impl Models {
    pub(super) fn load(server: &AssetServer, tier: FixtureTier) -> Self {
        let load = |name| {
            server
                .load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/exam86-{name}.glb")))
        };
        let load_family = |family: FixtureFamily| {
            server.load(GltfAssetLabel::Scene(0).from_asset(family.model(tier)))
        };
        Self {
            wash: load("wash-cabinet"),
            prep: load_family(FixtureFamily::ExamPrep),
            compact: load("wash-compact"),
            records: load_family(FixtureFamily::ExamRecords),
            ledge: load("wash-ledge"),
            cabinet: load("wall-cabinet"),
            chart: load("chart"),
            server: server.clone(),
            privacy: OnceLock::new(),
            consultation: OnceLock::new(),
        }
    }

    pub(super) fn place(
        &self,
        commands: &mut Commands,
        (root, section): (Entity, Section),
        group: &MedicalExamWorkgroup,
        items: &mut Vec<(Point, Entity)>,
        room_mounts: &mut Vec<(Point, Entity)>,
    ) {
        for fixture in group.fixtures() {
            let base =
                section.base(fixture.at, BuildingKind::Hospital) + joined_offset(group, fixture);
            let pose = Transform::from_translation(base).with_rotation(turn(fixture.facing));
            let model = match fixture.kind {
                FixtureKind::Wash => &self.wash,
                FixtureKind::SterilePrep => &self.prep,
                FixtureKind::WashPrep => &self.compact,
                FixtureKind::Records => &self.records,
            };
            let element = spawn(commands, root, model, pose);
            if fixture.kind == FixtureKind::Wash {
                spawn(commands, element, &self.ledge, Transform::IDENTITY);
            }
            if fixture.kind == FixtureKind::Records && group.consultation.is_some() {
                let mount = room_mount(commands, element);
                let kit = self.consultation.get_or_init(|| {
                    self.server.load(
                        GltfAssetLabel::Scene(0).from_asset("kits/models/exam120-consult-kit.glb"),
                    )
                });
                // Keep the console behind the finite stock strip. Both cabinet
                // tiers have the same worktop and free support here.
                let worktop = FixtureFamily::ExamRecords.stock().center[1];
                spawn(
                    commands,
                    mount,
                    kit,
                    Transform::from_xyz(0.025, worktop, 0.177),
                );
                room_mounts.push((fixture.at.point, mount));
            }
            items.push((fixture.at.point, element));
        }
        if let Some(privacy) = &group.privacy {
            let mount = room_mount(commands, root);
            let panel = self.privacy.get_or_init(|| {
                self.server.load(
                    GltfAssetLabel::Scene(0).from_asset("kits/models/exam120-privacy-panel.glb"),
                )
            });
            for &[a, b] in &privacy.edges {
                let base_a = section.base(a, BuildingKind::Hospital);
                let base_b = section.base(b, BuildingKind::Hospital);
                let rotation = if a.point.x == b.point.x {
                    Quat::IDENTITY
                } else {
                    Quat::from_rotation_y(FRAC_PI_2)
                };
                let pose =
                    Transform::from_translation((base_a + base_b) * 0.5).with_rotation(rotation);
                spawn(commands, mount, panel, pose);
            }
            room_mounts.push((group.room.point, mount));
        }
        for mount in group.wall_fixtures() {
            let normal = ground(mount.inside.point) - ground(mount.wall.point);
            let height = f32::from(mount.mount_height_cm) * 0.01;
            let at = section.base(mount.wall, BuildingKind::Hospital)
                + normal * 0.504
                + Vec3::Y * height;
            let pose = Transform::from_translation(at).with_rotation(turn(mount.facing));
            let asset = match mount.kind {
                MountKind::Cabinet => &self.cabinet,
                MountKind::Chart => &self.chart,
            };
            let mounting_face = room_mount(commands, root);
            let element = spawn(commands, mounting_face, asset, pose);
            commands
                .entity(element)
                .insert(ExteriorDetailFacing(normal));
            room_mounts.push((mount.inside.point, mounting_face));
        }
    }
}

fn room_mount(commands: &mut Commands, parent: Entity) -> Entity {
    commands
        .spawn((Transform::IDENTITY, Visibility::Hidden, ChildOf(parent)))
        .id()
}

fn spawn(
    commands: &mut Commands,
    parent: Entity,
    model: &Handle<WorldAsset>,
    transform: Transform,
) -> Entity {
    commands
        .spawn((
            WorldAssetRoot(model.clone()),
            transform,
            Visibility::Inherited,
            ChildOf(parent),
        ))
        .id()
}
