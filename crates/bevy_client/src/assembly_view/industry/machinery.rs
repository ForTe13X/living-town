//! Machine parts belong to the streamed cell under their center. The same frame
//! therefore assembles across chunk boundaries without duplicate belts or tanks.
use super::{Batch, IndustrialShell, Lod, Tint, color, parcel_rotation};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};
use worldgen::{
    PropRole, PropSlot,
    regional::{FactoryMachine, FactoryMachineKind, FactorySector},
};

impl IndustrialShell {
    pub(in crate::assembly_view) fn draw_machine(
        self,
        batch: &mut Batch,
        slot: &PropSlot,
        base: Vec3,
        lod: Lod,
        live: bool,
    ) -> bool {
        if slot.role != PropRole::MachineFrame && FactorySector::from_control(slot.role).is_none() {
            return false;
        }
        for machine in self.site.machines() {
            let Some((u, v)) = machine.local_cell(slot.point) else {
                continue;
            };
            if live
                && matches!(
                    machine.kind,
                    FactoryMachineKind::HeadSaw
                        | FactoryMachineKind::Planer
                        | FactoryMachineKind::MetalCutoff
                        | FactoryMachineKind::TurningCenter
                        | FactoryMachineKind::InspectionBench
                )
            {
                // The active floor owns one full imported machine across chunk seams.
                return true;
            }
            let rotation = parcel_rotation(machine.forward);
            let mut model = MachineView {
                batch,
                rotation,
                origin: base - rotation * Vec3::new(u as f32, 0.0, v as f32),
                cell: (u, v),
                machine,
                lod,
            };
            match machine.kind {
                FactoryMachineKind::Loom => model.loom(),
                FactoryMachineKind::Winder => model.winder(),
                FactoryMachineKind::HeadSaw | FactoryMachineKind::Planer => model.lumber_line(),
                FactoryMachineKind::Kettle => model.kettle(),
                FactoryMachineKind::FillingLine => model.filler(),
                FactoryMachineKind::MetalCutoff
                | FactoryMachineKind::TurningCenter
                | FactoryMachineKind::InspectionBench => {
                    model.metal_station();
                    return true;
                }
            }
            model.control(self.skin.rib);
            return true;
        }
        false
    }
}

struct MachineView<'a> {
    batch: &'a mut Batch,
    rotation: Quat,
    origin: Vec3,
    cell: (i32, i32),
    machine: FactoryMachine,
    lod: Lod,
}
const IRON: [f32; 3] = [0.20, 0.25, 0.26];
const STEEL: [f32; 3] = [0.61, 0.67, 0.66];
const TIMBER: [f32; 3] = [0.58, 0.37, 0.22];
const TEAL: [f32; 3] = [0.24, 0.49, 0.45];
const LINEN: [f32; 3] = [0.88, 0.78, 0.61];
const COPPER: [f32; 3] = [0.70, 0.44, 0.27];

impl MachineView<'_> {
    fn owns(&self, x: f32, z: f32) -> bool {
        ((x + 0.5).floor() as i32, (z + 0.5).floor() as i32) == self.cell
    }

    fn beam(&mut self, at: [f32; 3], size: [f32; 3], rgb: [f32; 3]) {
        if self.owns(at[0], at[2]) {
            self.batch.oriented_box(
                self.origin + self.rotation * Vec3::from(at),
                size.into(),
                self.rotation,
                color(rgb, 1.0),
            );
        }
    }

    /// Ring pairs give yarn cones, drums, pipe collars and turned feed rollers
    /// their silhouette. Axes are rotated around local Z for cross-shafts.
    fn turned(&mut self, at: [f32; 3], profile: &[(f32, f32)], horizontal: bool, rgb: [f32; 3]) {
        if !self.owns(at[0], at[2]) {
            return;
        }
        let turn = self.rotation
            * if horizontal {
                Quat::from_rotation_z(FRAC_PI_2)
            } else {
                Quat::IDENTITY
            };
        let center = self.origin + self.rotation * Vec3::from(at);
        let sides = if self.lod == Lod::Near { 16 } else { 10 };
        let vertex = |layer: (f32, f32), index: usize| {
            let (sin, cos) = (TAU * index as f32 / sides as f32).sin_cos();
            center + turn * Vec3::new(layer.1 * cos, layer.0, layer.1 * sin)
        };
        for pair in profile.windows(2) {
            for i in 0..sides {
                let mut face = [
                    vertex(pair[0], i),
                    vertex(pair[1], i),
                    vertex(pair[1], i + 1),
                    vertex(pair[0], i + 1),
                ];
                // Batch derives a flat normal from the first triangle. A cap's
                // opposing two vertices coincide at the center of the spindle.
                if pair[1].1 == 0.0 {
                    face.rotate_right(1);
                }
                self.batch.face(face, color(rgb, 1.0));
            }
        }
    }

    fn control(&mut self, tint: Tint) {
        self.beam([0.0, 0.41, -0.30], [0.37, 0.80, 0.25], IRON);
        if self.cell == (0, 0) {
            self.batch.oriented_box(
                self.origin + self.rotation * Vec3::new(0.0, 0.81, -0.26),
                Vec3::new(0.85, 0.12, 0.44),
                self.rotation,
                tint,
            );
        }
        self.beam([0.26, 0.90, -0.39], [0.09, 0.08, 0.08], [0.65, 0.21, 0.16]);
    }

    fn loom(&mut self) {
        for x in [-1.18, 1.18] {
            for z in [0.14, 2.22] {
                self.beam([x, 0.72, z], [0.15, 1.44, 0.15], TIMBER);
            }
            self.beam([x, 0.45, 1.18], [0.16, 0.16, 2.35], TIMBER);
            self.beam([x, 1.32, 1.16], [0.12, 0.12, 2.28], TIMBER);
        }
        for z in [0.08, 2.20] {
            self.turned(
                [0.0, 0.99, z],
                &[(-1.22, 0.0), (-1.22, 0.15), (1.22, 0.15), (1.22, 0.0)],
                true,
                LINEN,
            );
        }
        self.beam([0.0, 1.06, 0.48], [2.14, 0.035, 0.87], [0.61, 0.35, 0.30]);
        self.beam([0.0, 1.08, 1.56], [2.14, 0.025, 1.24], LINEN);
        self.beam([0.0, 1.37, 1.03], [2.43, 0.09, 0.12], IRON);
        for i in -7..=7 {
            let x = i as f32 * 0.14;
            self.beam([x, 1.22, 1.03], [0.023, 0.28, 0.038], STEEL);
            self.beam([x, 1.103, 1.56], [0.027, 0.012, 1.24], [0.60, 0.45, 0.34]);
        }
        for z in [0.18, 0.26, 0.40] {
            self.beam([0.0, 1.085, z], [2.13, 0.009, 0.027], LINEN);
        }
    }

    fn winder(&mut self) {
        self.beam([0.0, 0.40, 0.65], [2.55, 0.72, 1.12], TEAL);
        self.beam([0.0, 0.80, 0.65], [2.73, 0.10, 1.36], STEEL);
        for i in -2..=2 {
            let x = i as f32 * 0.49;
            for (z, rgb) in [(0.32, LINEN), (0.94, [0.64, 0.38, 0.32])] {
                self.turned(
                    [x, 0.83, z],
                    &[
                        (0.0, 0.20),
                        (0.05, 0.20),
                        (0.05, 0.15),
                        (0.45, 0.085),
                        (0.45, 0.035),
                        (0.53, 0.035),
                        (0.53, 0.0),
                    ],
                    false,
                    rgb,
                );
            }
        }
    }

    fn metal_station(&mut self) {
        use FactoryMachineKind::*;
        match self.machine.kind {
            MetalCutoff => {
                self.beam([0.35, 0.30, 0.55], [1.0, 0.60, 1.10], IRON);
                self.beam([0.34, 0.97, 0.55], [0.20, 0.35, 1.15], COPPER);
                for x in [-1.14, -0.64] {
                    self.beam([x, 0.31, 0.365], [0.10, 0.62, 0.39], STEEL);
                }
            }
            TurningCenter => {
                self.beam([0., 0.44, 0.57], [1.92, 0.88, 1.23], IRON);
                self.beam([0., 1.29, 1.10], [1.89, 0.84, 0.09], STEEL);
                self.beam([0., 1.66, 0.80], [1.88, 0.08, 0.65], STEEL);
                for x in [-0.74, 0.72] {
                    self.beam([x, 1.25, 0.55], [0.38, 0.76, 1.05], STEEL);
                }
            }
            InspectionBench => {
                self.beam([-0.38, 0.80, 0.277], [0.94, 0.10, 0.64], [0.35, 0.34, 0.33]);
                for x in [-0.79, 0.03] {
                    for z in [0.01, 0.54] {
                        self.beam([x, 0.375, z], [0.067, 0.75, 0.067], IRON);
                    }
                }
                self.beam([-0.17, 1.07, 0.157], [0.05, 0.44, 0.05], STEEL);
            }
            _ => unreachable!("only metal shop equipment uses this fitting"),
        }
    }

    fn lumber_line(&mut self) {
        let end = self.machine.depth as f32 - 1.0;
        for x in [-0.90, 0.90] {
            self.beam([x, 0.58, end / 2.0], [0.12, 0.22, end + 0.70], TEAL);
            for z in [0.0, end] {
                self.beam([x, 0.32, z], [0.16, 0.64, 0.20], IRON);
            }
        }
        for i in 0..=(2 * self.machine.depth - 2) {
            let z = i as f32 * 0.5;
            self.turned(
                [0.0, 0.66, z],
                &[(-0.91, 0.0), (-0.91, 0.095), (0.91, 0.095), (0.91, 0.0)],
                true,
                STEEL,
            );
        }
        self.beam([-0.18, 0.83, end / 2.0], [0.40, 0.13, end + 0.68], TIMBER);
        let mid = end / 2.0;
        if self.machine.kind == FactoryMachineKind::HeadSaw {
            self.beam([0.80, 1.38, mid], [0.40, 1.55, 0.49], TEAL);
            self.turned(
                [0.0, 1.14, mid],
                &[(-0.075, 0.0), (-0.075, 0.51), (0.075, 0.51), (0.075, 0.0)],
                true,
                STEEL,
            );
            self.beam([0.26, 1.68, mid], [0.92, 0.47, 1.09], [0.77, 0.46, 0.22]);
        } else {
            for x in [-0.84, 0.84] {
                self.beam([x, 0.92, mid], [0.23, 0.77, 0.62], TEAL);
            }
            self.beam([0.0, 1.29, mid], [1.92, 0.44, 0.74], TEAL);
            for x in [-0.35, -0.15, 0.05, 0.25, 0.45] {
                self.beam([x, 1.519, mid], [0.04, 0.025, 0.31], IRON);
            }
        }
    }

    fn kettle(&mut self) {
        for x in [-0.68, 0.68] {
            for z in [0.36, 1.64] {
                self.beam([x, 0.29, z], [0.14, 0.58, 0.14], STEEL);
            }
        }
        self.turned(
            [0.0, 0.0, 1.0],
            &[
                (0.39, 0.42),
                (0.54, 0.93),
                (0.67, 1.06),
                (1.54, 1.06),
                (1.63, 1.0),
                (1.82, 0.34),
                (1.85, 0.0),
            ],
            false,
            COPPER,
        );
        for y in [0.64, 1.49] {
            self.turned([0.0, y, 1.0], &[(0.0, 1.075), (0.058, 1.075)], false, STEEL);
        }
        self.turned(
            [0.0, 1.82, 1.0],
            &[(0.0, 0.18), (0.21, 0.18), (0.21, 0.0)],
            false,
            IRON,
        );
        self.beam([0.96, 0.75, 0.33], [0.09, 0.72, 0.10], STEEL);
        self.beam([0.79, 0.38, 0.33], [0.45, 0.10, 0.10], STEEL);
    }

    fn filler(&mut self) {
        let end = self.machine.depth as f32 - 1.0;
        for x in [-0.74, 0.74] {
            for z in [0.0, end] {
                self.beam([x, 0.35, z], [0.13, 0.70, 0.13], STEEL);
            }
            self.beam([x, 0.82, end / 2.0], [0.10, 0.19, end + 0.62], STEEL);
        }
        self.beam([0.0, 0.72, end / 2.0], [1.45, 0.13, end + 0.62], TEAL);
        for z in [0.25, 0.78, 1.31, 1.84, 2.37, 2.90] {
            for x in [-0.29, 0.29] {
                self.turned(
                    [x, 0.79, z],
                    &[
                        (0.0, 0.12),
                        (0.21, 0.12),
                        (0.26, 0.085),
                        (0.28, 0.085),
                        (0.28, 0.0),
                    ],
                    false,
                    [0.74, 0.56, 0.30],
                );
            }
        }
        for x in [-0.81, 0.81] {
            self.beam([x, 1.15, 1.5], [0.11, 1.15, 0.17], STEEL);
        }
        self.beam([0.0, 1.75, 1.5], [1.84, 0.30, 0.61], TEAL);
        for x in [-0.29, 0.29] {
            self.turned(
                [x, 1.31, 1.5],
                &[(0.0, 0.04), (0.2, 0.07), (0.34, 0.07)],
                false,
                STEEL,
            );
        }
    }
}

pub(in crate::assembly_view) fn machine_fallback(machine: FactoryMachine) -> Batch {
    let mut batch = Batch::default();
    let half = machine.width / 2;
    for v in 0..machine.depth {
        for u in -half..machine.width - half {
            let mut view = MachineView {
                batch: &mut batch,
                rotation: Quat::IDENTITY,
                origin: Vec3::ZERO,
                cell: (u, v),
                machine,
                lod: Lod::Mid,
            };
            if matches!(
                machine.kind,
                FactoryMachineKind::HeadSaw | FactoryMachineKind::Planer
            ) {
                view.lumber_line();
                view.control(color(TEAL, 1.));
            } else {
                view.metal_station();
            }
        }
    }
    batch
}
