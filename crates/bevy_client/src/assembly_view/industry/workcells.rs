//! Workstation fittings and finishes resolve the generated machine and handoff contacts.

use super::{parcel_coords, parcel_rotation};
use crate::assembly_view::{
    Batch, BuildingGeometry, ChunkCoord, FLOOR, FloorCellKind, FloorPlan, ImportedFixture, Lod,
    Point, PropRole, SIDES, Surface, color, ground, unit, visual_sample,
};
use bevy::prelude::*;
use std::f32::consts::FRAC_PI_2;
use worldgen::{
    IndustrialSite, PropSlot,
    regional::{
        FactoryDepartment, FactorySector, FactorySupport, FactorySupportKind, FactoryWorkcell,
    },
};

const FINISH: f32 = 0.024;
const MARKING: f32 = 0.029;

pub(in crate::assembly_view) struct Fit {
    site: IndustrialSite,
    sector: FactorySector,
    cells: Vec<FactoryWorkcell>,
}

impl Fit {
    pub(in crate::assembly_view) fn new(site: IndustrialSite) -> Option<Self> {
        let sector = site.factory?;
        let cells: Vec<_> = site.workcells().collect();
        (!cells.is_empty()).then_some(Self {
            site,
            sector,
            cells,
        })
    }

    pub(in crate::assembly_view) fn placement(
        &self,
        prop: &PropSlot,
        origin: Vec3,
    ) -> Option<ImportedFixture> {
        if prop.role != PropRole::MachineFrame {
            return None;
        }
        let support = self
            .cells
            .iter()
            .flat_map(|cell| cell.supports.iter().flatten())
            .find(|support| support.point == prop.point)?;
        let at = ground(support.point) - origin + Vec3::Y * (FLOOR + FINISH);
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(support.facing));
        Some(ImportedFixture {
            path: match self.sector {
                FactorySector::WoodProducts => "kits/models/factory122-board-transfer.glb",
                FactorySector::TextileMill => "kits/models/factory122-spool-transfer.glb",
                FactorySector::FoodProcessing => "kits/models/factory122-pan-transfer.glb",
                FactorySector::Metalworking => "kits/models/metal168-transfer.glb",
            },
            pose: Transform::from_translation(at).with_rotation(rotation),
        })
    }

    pub(in crate::assembly_view) fn floor(
        &self,
        out: &mut BuildingGeometry,
        floor: &FloorPlan,
        coord: ChunkCoord,
        lod: Lod,
        textured: bool,
    ) {
        let origin = ground(coord.origin());
        let at = |p| ground(p) - origin + Vec3::Y * FLOOR;
        for cell in floor.cells.iter().filter(|cell| {
            cell.point.chunk() == coord && matches!(cell.kind, FloorCellKind::Room(_))
        }) {
            let Some(department) = self.site.department_at(cell.point) else {
                continue;
            };
            if department == FactoryDepartment::Staff {
                continue;
            }
            let (surface, rgb) = finish(self.sector, department);
            let patch = at(cell.point) + Vec3::Y * FINISH;
            let noise = visual_sample(0x173a_7f65, cell.point);
            let tone = 0.97 + 0.06 * unit(noise);
            let batch = if textured {
                out.room_faces.with(surface)
            } else {
                &mut out.interior
            };
            batch.horizontal(patch, Vec2::ONE, color(rgb, tone));
            if lod != Lod::Far && surface == Surface::ClinicalSheet {
                // Long welded seams read as sheet flooring in the wet process bay.
                let (across, _) = parcel_coords(cell.point, self.site.id, self.site.forward);
                if across.rem_euclid(3) == 0 {
                    let [fx, fy] = self.site.forward;
                    let across = Vec3::new(fy as f32, 0., -fx as f32);
                    let dims = if fx == 0 {
                        Vec2::new(0.018, 1.)
                    } else {
                        Vec2::new(1., 0.018)
                    };
                    out.interior.horizontal(
                        patch - across * 0.484 + Vec3::Y * 0.002,
                        dims,
                        color([0.52, 0.58, 0.54], tone),
                    );
                }
            }
        }
        if lod == Lod::Far {
            return;
        }
        for cell in &self.cells {
            machine_margin(&mut out.interior, cell, coord, at);
            for support in cell.supports.iter().flatten() {
                if support.contact.chunk() == coord && support.contact != cell.machine.operator {
                    contact(&mut out.interior, support, at(support.contact));
                }
            }
        }
    }
}

fn finish(sector: FactorySector, department: FactoryDepartment) -> (Surface, [f32; 3]) {
    use FactoryDepartment::*;
    use FactorySector::*;
    use Surface::*;
    match (sector, department) {
        (_, Receiving) => (ShopConcrete, [0.57, 0.56, 0.52]),
        (_, FinishedGoods) => (ShopConcrete, [0.53, 0.55, 0.54]),
        (WoodProducts, Production) => (ShopConcrete, [0.60, 0.56, 0.50]),
        (WoodProducts, _) => (ShopConcrete, [0.66, 0.62, 0.54]),
        (TextileMill, Production) => (Concrete, [0.66, 0.66, 0.60]),
        (TextileMill, _) => (Concrete, [0.59, 0.64, 0.63]),
        (Metalworking, Finishing) => (ShopConcrete, [0.64, 0.65, 0.62]),
        (Metalworking, _) => (ShopConcrete, [0.53, 0.55, 0.54]),
        (FoodProcessing, Production) => (ClinicalSheet, [0.69, 0.78, 0.74]),
        (FoodProcessing, _) => (ClinicalSheet, [0.72, 0.78, 0.72]),
    }
}

fn machine_margin(
    batch: &mut Batch,
    workcell: &FactoryWorkcell,
    coord: ChunkCoord,
    base: impl Fn(Point) -> Vec3,
) {
    let machine = workcell.machine;
    let [fx, fy] = machine.forward;
    let rotation = parcel_rotation(machine.forward);
    let left = -(machine.width / 2);
    let point = |u, v| {
        Point::new(
            machine.anchor.x + u * fy + v * fx,
            machine.anchor.y - u * fx + v * fy,
        )
    };
    let mut paint = |u, v, offset: Vec3, shape: Vec3| {
        let tile = point(u, v);
        if tile.chunk() == coord {
            batch.horizontal(
                base(tile) + rotation * offset + Vec3::Y * MARKING,
                (rotation * shape).abs().xz(),
                color(
                    [0.66, 0.46, 0.19],
                    0.78 + 0.18 * unit(visual_sample(0x571e_2fe5, tile)),
                ),
            );
        }
    };
    let right = left + machine.width - 1;
    for v in 0..machine.depth {
        paint(
            left,
            v,
            Vec3::new(-0.454, 0., 0.),
            Vec3::new(0.065, 0., 0.84),
        );
        paint(
            right,
            v,
            Vec3::new(0.454, 0., 0.),
            Vec3::new(0.065, 0., 0.84),
        );
    }
    for u in left..=right {
        // Leave the control edge open. Paint only along the far machine frame.
        paint(
            u,
            machine.depth - 1,
            Vec3::new(0., 0., 0.454),
            Vec3::new(0.84, 0., 0.065),
        );
    }
}

fn contact(batch: &mut Batch, support: &FactorySupport, base: Vec3) {
    let (dx, dz) = SIDES[usize::from(support.facing)];
    let tangent = Vec3::new(dz as f32, 0., -dx as f32);
    let rear = Vec3::new(-dx as f32, 0., -dz as f32);
    let origin = base + Vec3::Y * MARKING;
    let tint = color(
        match support.kind {
            FactorySupportKind::Intake => [0.74, 0.58, 0.29],
            FactorySupportKind::Discharge => [0.36, 0.55, 0.50],
        },
        0.96,
    );
    for side in [-1., 1.] {
        let at = origin + tangent * side * 0.309 + rear * 0.226;
        let dims = tangent.abs() * 0.148 + rear.abs() * 0.055;
        batch.horizontal(at, dims.xz(), tint);
        let at = origin + tangent * side * 0.354 + rear * 0.17;
        let dims = tangent.abs() * 0.057 + rear.abs() * 0.112;
        batch.horizontal(at, dims.xz(), tint);
    }
}
