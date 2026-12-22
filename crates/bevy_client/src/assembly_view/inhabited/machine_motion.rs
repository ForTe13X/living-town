//! Operated parts on the active shop floor. Machine address, size, facing and operator
//! square come from the same fit as the shell and the resident's work assignment.
use super::*;
use sandbox_world::inhabitants::{Activity, Resident};
use worldgen::regional::{FactoryMachine, FactoryMachineKind};

pub(super) struct Motion {
    pub(super) root: Entity,
    machine: FactoryMachine,
    parts: Vec<Entity>,
    active: bool,
    phase: f32,
}

impl Motion {
    pub(super) fn spawn(
        machine: FactoryMachine,
        base: Vec3,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
    ) -> Self {
        use FactoryMachineKind::*;
        let [dx, dz] = machine.forward;
        let root = commands
            .spawn((
                Transform::from_translation(base)
                    .with_rotation(Quat::from_rotation_y((dx as f32).atan2(dz as f32))),
                Visibility::Inherited,
            ))
            .id();
        if let Some(station) = metalworking::Station::for_kind(machine.kind) {
            let parts = if let Some(live) = assets.live.as_ref() {
                live.metalworking
                    .spawn(station, machine, root, commands, meshes, assets)
            } else {
                Vec::new()
            };
            return Self {
                root,
                machine,
                parts,
                active: false,
                phase: 0.,
            };
        }
        let wood = matches!(machine.kind, HeadSaw | Planer);
        if wood {
            if let Some(live) = assets.live.as_ref() {
                woodworks::attach(
                    commands,
                    meshes,
                    &assets.material,
                    root,
                    live.woodworks.shell(machine),
                    industry::machine_fallback(machine),
                );
            } else {
                let _ = industry::machine_fallback(machine).spawn(commands, meshes, assets, root);
            }
        }
        let mut parts = Vec::new();
        let count = match machine.kind {
            Kettle => 4,
            HeadSaw | Planer => 6,
            Winder | FillingLine => 2,
            _ => 1,
        };
        for i in 0..count {
            let id = if wood && i > 0 {
                let chip = woodworks::chip(i, machine.kind == Planer);
                commands
                    .spawn((
                        Mesh3d(meshes.add(chip.into_mesh())),
                        MeshMaterial3d(assets.material.clone()),
                        Visibility::Hidden,
                        part_pose(machine, i, 0.),
                        ChildOf(root),
                    ))
                    .id()
            } else if machine.kind == Kettle {
                let Some(live) = assets.live.as_ref() else {
                    continue;
                };
                commands
                    .spawn((
                        Mesh3d(live.steam_sprite.clone()),
                        MeshMaterial3d(live.steam.clone()),
                        Visibility::Hidden,
                        NotShadowCaster,
                        ChildOf(root),
                    ))
                    .id()
            } else {
                let mut mesh = Batch::default();
                let mut block = |xyz, dimensions, rgb| {
                    mesh.box_at(
                        Vec3::from_array(xyz),
                        Vec3::from_array(dimensions),
                        color(rgb, 1.),
                    )
                };
                match machine.kind {
                    Loom => {
                        // Hardwood shuttle and a yarn cop running on the cloth in front of the reed.
                        block([0., 0., 0.], [0.37, 0.085, 0.10], [0.53, 0.28, 0.12]);
                        block([0., 0.055, 0.], [0.19, 0.044, 0.085], [0.84, 0.72, 0.52]);
                    }
                    Winder => {
                        block([0., 0., 0.], [0.29, 0.034, 0.056], [0.87, 0.68, 0.36]);
                        block(
                            [-0.094, 0.027, 0.],
                            [0.037, 0.05, 0.044],
                            [0.23, 0.26, 0.23],
                        );
                    }
                    HeadSaw | Planer => {
                        block([0., 0., 0.], [0.34, 0.095, 1.08], [0.68, 0.46, 0.25]);
                        block(
                            [0.08, 0.049, 0.04],
                            [0.026, 0.005, 0.72],
                            [0.44, 0.31, 0.18],
                        );
                    }
                    FillingLine => {
                        block([0., 0., 0.], [0.18, 0.23, 0.17], [0.58, 0.38, 0.14]);
                        block([0., 0.125, 0.], [0.12, 0.025, 0.12], [0.78, 0.76, 0.63]);
                        block([0., 0.01, 0.088], [0.16, 0.12, 0.008], [0.86, 0.80, 0.61]);
                    }
                    Kettle | MetalCutoff | TurningCenter | InspectionBench => continue,
                }
                if wood {
                    let pivot = commands
                        .spawn((
                            part_pose(machine, i, 0.),
                            Visibility::Inherited,
                            ChildOf(root),
                        ))
                        .id();
                    if let Some(live) = assets.live.as_ref() {
                        woodworks::attach(
                            commands,
                            meshes,
                            &assets.material,
                            pivot,
                            live.woodworks.stock(machine),
                            mesh,
                        );
                    } else {
                        let _ = mesh.spawn(commands, meshes, assets, pivot);
                    }
                    pivot
                } else {
                    commands
                        .spawn((
                            Mesh3d(meshes.add(mesh.into_mesh())),
                            MeshMaterial3d(assets.material.clone()),
                            part_pose(machine, i, 0.),
                            ChildOf(root),
                        ))
                        .id()
                }
            };
            parts.push(id);
        }
        Self {
            root,
            machine,
            parts,
            active: false,
            phase: 0.,
        }
    }

    pub(super) fn observe(&mut self, people: &[Resident]) {
        let metal = metalworking::Station::for_kind(self.machine.kind);
        let active = people.iter().any(|r| {
            if let Some(station) = metal {
                return station.operator(self.machine, r);
            }
            r.activity == Activity::Working
                && r.at.level == 0
                && r.at.point == self.machine.operator
        });
        if active != self.active {
            debug!(target: "survival_lab::machine", "{:?} operator {:?} running={active}", self.machine.kind, self.machine.operator);
        }
        self.active = active;
    }

    pub(super) fn animate(
        &mut self,
        dt: f32,
        poses: &mut Query<&mut Transform>,
        visible: &mut Query<&mut Visibility>,
    ) {
        if self.active {
            self.phase = (self.phase + dt).rem_euclid(240.);
        }
        for (i, &entity) in self.parts.iter().enumerate() {
            let emission = (i == 1 && metalworking::Station::for_kind(self.machine.kind).is_some())
                || self.machine.kind == FactoryMachineKind::Kettle
                || (i > 0
                    && matches!(
                        self.machine.kind,
                        FactoryMachineKind::HeadSaw | FactoryMachineKind::Planer
                    ));
            if emission && let Ok(mut vis) = visible.get_mut(entity) {
                vis.set_if_neq(if self.active {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
            if self.active
                && let Ok(mut pose) = poses.get_mut(entity)
            {
                *pose = part_pose(self.machine, i, self.phase);
            }
        }
    }
}

fn part_pose(machine: FactoryMachine, index: usize, time: f32) -> Transform {
    use FactoryMachineKind::*;
    let i = index as f32;
    match machine.kind {
        Loom => Transform::from_xyz((time * 5.5).sin() * 0.84, 1.145, 0.79),
        Winder => Transform::from_xyz(-0.49 + i * 0.98, 1.38, 0.32)
            .with_rotation(Quat::from_rotation_y(time * 5.3 + i)),
        HeadSaw | Planer => woodworks::pose(machine, index, time),
        MetalCutoff | TurningCenter | InspectionBench => {
            metalworking::Station::for_kind(machine.kind)
                .map_or(Transform::IDENTITY, |station| station.pose(index, time))
        }
        FillingLine => Transform::from_xyz(
            -0.29 + 0.58 * i,
            0.93,
            0.14 + ((time * 0.44 + i * 0.5) % 1.) * 2.52,
        ),
        Kettle => {
            let life = (time * 0.78 + i * 0.25) % 1.;
            let opacity_envelope = (std::f32::consts::PI * life).sin().max(0.);
            let size = (0.18 + life * 0.72) * opacity_envelope;
            Transform::from_xyz(
                0.04 + (time * 1.6 + i).sin() * 0.05 + life * 0.20,
                2.06 + life * 1.1,
                1. + life * 0.16,
            )
            .with_scale(Vec3::splat(size))
            .with_rotation(Quat::from_rotation_y(i * 1.17 + 0.42))
        }
    }
}
