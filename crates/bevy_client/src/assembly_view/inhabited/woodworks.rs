//! The working hall fits each imported machine to its actual generated depth.
use super::*;
use worldgen::regional::{FactoryMachine, FactoryMachineKind};

#[derive(Default)]
pub(super) struct Woodworks {
    saw: Handle<WorldAsset>,
    long_planer: Handle<WorldAsset>,
    short_planer: Handle<WorldAsset>,
    log: Handle<WorldAsset>,
    board: Handle<WorldAsset>,
}

impl Woodworks {
    pub(super) fn load(server: &AssetServer) -> Self {
        let scene = |name: &str| {
            server.load(
                GltfAssetLabel::Scene(0).from_asset(format!("kits/models/woodworks-{name}.glb")),
            )
        };
        Self {
            saw: scene("head-saw"),
            long_planer: scene("planer-3"),
            short_planer: scene("planer-2"),
            log: scene("saw-carriage"),
            board: scene("planer-board"),
        }
    }

    pub(super) fn shell(&self, machine: FactoryMachine) -> &Handle<WorldAsset> {
        match machine.kind {
            FactoryMachineKind::HeadSaw => &self.saw,
            FactoryMachineKind::Planer if machine.depth == 2 => &self.short_planer,
            FactoryMachineKind::Planer => &self.long_planer,
            _ => unreachable!("only a wood-products machine owns a lumber line"),
        }
    }

    pub(super) fn stock(&self, machine: FactoryMachine) -> &Handle<WorldAsset> {
        if machine.kind == FactoryMachineKind::HeadSaw {
            &self.log
        } else {
            &self.board
        }
    }
}

pub(super) fn attach(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: &Handle<StandardMaterial>,
    parent: Entity,
    model: &Handle<WorldAsset>,
    fallback: Batch,
) {
    let replacement = commands
        .spawn((
            Mesh3d(meshes.add(fallback.into_mesh())),
            MeshMaterial3d(material.clone()),
            ChildOf(parent),
        ))
        .id();
    commands
        .spawn((
            WorldAssetRoot(model.clone()),
            Transform::IDENTITY,
            ChildOf(parent),
        ))
        .observe(move |_: On<WorldInstanceReady>, mut commands: Commands| {
            commands.entity(replacement).try_insert(Visibility::Hidden);
        });
}

pub(super) fn chip(i: usize, planer: bool) -> Batch {
    let mut b = Batch::default();
    let shade = if i.is_multiple_of(2) {
        color([0.79, 0.61, 0.39], 1.)
    } else {
        color([0.65, 0.45, 0.28], 1.)
    };
    if planer {
        // A thin shaving with a turned edge catches the light as it falls.
        for segment in 0..4 {
            let a = segment as f32 * 0.79;
            let c = |turn: f32, x: f32| {
                Vec3::new(x + turn * 0.016, turn.sin() * 0.024, turn.cos() * 0.024)
            };
            b.face(
                [
                    c(a, -0.016),
                    c(a, 0.016),
                    c(a + 0.79, 0.016),
                    c(a + 0.79, -0.016),
                ],
                shade,
            );
            b.face(
                [
                    c(a, -0.016),
                    c(a + 0.79, -0.016),
                    c(a + 0.79, 0.016),
                    c(a, 0.016),
                ],
                shade,
            );
        }
    } else {
        b.tapered(Vec3::ZERO, Vec3::new(0.038, 0.068, 0.022), 0.32, shade);
    }
    b
}

pub(super) fn pose(machine: FactoryMachine, index: usize, time: f32) -> Transform {
    let planer = machine.kind == FactoryMachineKind::Planer;
    let mid = (machine.depth - 1) as f32 * 0.5;
    if index == 0 {
        if planer {
            let end = machine.depth as f32 - 1.;
            return Transform::from_xyz(
                0.,
                0.902,
                0.10 + (end - 0.20) * (0.5 - 0.5 * (time * 1.13).cos()),
            );
        }
        return Transform::from_xyz(-0.55, 1.01, mid + (time * 0.91).sin() * 1.02);
    }
    let i = index as f32;
    let life = (time * (if planer { 1.6 } else { 2.4 }) + i * 0.203).fract();
    let start = if planer {
        Vec3::new(0.20, 2.00, mid + 0.10)
    } else {
        Vec3::new(-0.03, 1.03, mid - 0.49)
    };
    let dir = Vec3::new(
        (i * 11.3).sin() * 0.24 + 0.40,
        0.,
        (i * 7.2).cos() * 0.2 + 0.18,
    );
    let rise = if planer { 0.62 } else { 0.96 };
    let offset = dir * life + Vec3::Y * (rise * life - (rise + 0.77) * life * life);
    Transform::from_translation(start + offset)
        .with_rotation(Quat::from_euler(
            EulerRot::XYZ,
            life * 7.0 + i,
            life * 5.0 + i * 0.7,
            life * 8.0,
        ))
        .with_scale(Vec3::splat((1. - life.powi(3)).clamp(0.08, 1.)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn animated_stock_stays_on_its_authoritative_machine_plate() {
        for (kind, depth, half_length) in [
            (FactoryMachineKind::HeadSaw, 5, 0.81),
            (FactoryMachineKind::Planer, 3, 0.58),
            (FactoryMachineKind::Planer, 2, 0.58),
        ] {
            let machine = FactoryMachine {
                kind,
                anchor: Point::new(0, 0),
                operator: Point::new(0, -1),
                forward: [0, 1],
                width: 3,
                depth,
            };
            let start = pose(machine, 0, 0.);
            assert_ne!(start, pose(machine, 0, 1.0));
            for n in 0..300 {
                let z = pose(machine, 0, n as f32 * 0.04).translation.z;
                assert!(z - half_length >= -0.5 && z + half_length <= depth as f32 - 0.5);
            }
        }
    }
}
