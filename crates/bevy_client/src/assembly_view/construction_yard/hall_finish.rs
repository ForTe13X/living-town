//! Grade cutaway fittings at the walls of the signed precast work chambers.
//!
//! The separate inspection, tool, curing, and dispatch fittings take their cues
//! from PCI Midwest's Precast Concrete Production and the University of Illinois
//! visit to Utility Concrete Products in Morris.

use crate::assembly_view::{
    Batch, FLOOR, FacadeFace, SIDES, ViewAssets, color, ground,
    surfaces::{Surface, SurfaceBatches},
    work_block,
};
use bevy::prelude::*;
use std::collections::BTreeSet;
use worldgen::{
    ChunkCoord, Point,
    regional::{ConstructionYard, GrainStation},
    storeys::{FloorCellKind, FloorPlan},
};

const INK: [f32; 3] = [0.91, 0.87, 0.70];
const STEEL: [f32; 3] = [0.63, 0.66, 0.63];
const CHARCOAL: [f32; 3] = [0.22, 0.27, 0.27];
const AMBER: [f32; 3] = [0.79, 0.53, 0.25];
const RED: [f32; 3] = [0.61, 0.27, 0.19];
const GREEN: [f32; 3] = [0.35, 0.59, 0.42];
const SLATE: [f32; 3] = [0.25, 0.40, 0.44];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Work {
    Intake,
    Binder,
    Casting,
    Curing,
    Packout,
}

impl Work {
    fn anchors(yard: &ConstructionYard) -> impl Iterator<Item = (Self, GrainStation)> {
        [
            Some((Self::Intake, yard.intake)),
            Some((Self::Binder, yard.auxiliary)),
            Some((Self::Casting, yard.machine)),
            yard.curing.map(|rack| (Self::Curing, rack)),
            Some((Self::Packout, yard.output)),
        ]
        .into_iter()
        .flatten()
    }

    fn sign(self) -> (&'static str, [f32; 3]) {
        match self {
            Self::Intake => ("LOT", [0.46, 0.35, 0.22]),
            Self::Binder => ("INLET", [0.19, 0.41, 0.44]),
            Self::Casting => ("CAST", [0.20, 0.35, 0.47]),
            Self::Curing => ("CURE", [0.33, 0.42, 0.33]),
            Self::Packout => ("PACK", [0.45, 0.31, 0.26]),
        }
    }

    fn illumination(self) -> Option<([f32; 3], f32, f32)> {
        match self {
            Self::Intake => Some(([1., 0.90, 0.75], 9_400., 2.85)),
            Self::Casting => Some(([0.88, 0.95, 1.], 12_600., 3.4)),
            Self::Curing => Some(([1., 0.88, 0.69], 10_200., 2.85)),
            Self::Binder | Self::Packout => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Mount {
    wall: Point,
    room: Point,
    direction: (i32, i32),
    perimeter: bool,
    work: Work,
    primary: bool,
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn advance(point: Point, (dx, dz): (i32, i32)) -> Point {
    Point::new(point.x + dx, point.y + dz)
}

fn fit(yard: &ConstructionYard, floor: &FloorPlan) -> Vec<Mount> {
    let doors: Vec<_> = floor
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Door)
        .map(|cell| cell.point)
        .collect();
    let fixtures: BTreeSet<_> = floor.props.iter().map(|prop| prop.point).collect();
    let walls: Vec<_> = floor
        .cells
        .iter()
        .filter(|cell| {
            cell.kind == FloorCellKind::Wall
                && doors.iter().all(|&door| distance(door, cell.point) > 1)
        })
        .collect();
    let mut options = Vec::new();
    for (work, station) in Work::anchors(yard) {
        let room = floor.room_region(station.stand, |_| true);
        let mut candidates = Vec::new();
        for cell in &walls {
            let perimeter = SIDES
                .into_iter()
                .any(|side| floor.cell(advance(cell.point, side)).is_none());
            for direction in SIDES {
                let front = advance(cell.point, direction);
                if room.contains(&front) && !fixtures.contains(&front) {
                    candidates.push(Mount {
                        wall: cell.point,
                        room: front,
                        direction,
                        perimeter,
                        work,
                        primary: true,
                    });
                }
            }
        }
        // Perimeter bays keep the partition at the working side of the room
        // low and clear in the camera cutaway.
        candidates.sort_unstable_by_key(|fit| {
            (
                distance(fit.room, station.stand) + if fit.perimeter { 0 } else { 5 },
                distance(fit.wall, station.point),
                fit.wall,
                fit.direction,
            )
        });
        options.push(candidates);
    }

    let mut used = BTreeSet::new();
    let main: Vec<_> = options
        .iter()
        .map(|choices| {
            choices
                .iter()
                .copied()
                .find(|mount| used.insert(mount.wall))
        })
        .collect();
    let mut fitted = Vec::new();
    for (primary, choices) in main.into_iter().zip(options) {
        let Some(primary) = primary else { continue };
        fitted.push(primary);
        if let Some(next) = choices.into_iter().find(|next| {
            distance(primary.wall, next.wall) == 1
                && primary.direction == next.direction
                && primary.perimeter == next.perimeter
                && used.insert(next.wall)
        }) {
            fitted.push(Mount {
                primary: false,
                ..next
            });
        }
    }
    fitted
}

struct Panel {
    face: FacadeFace,
    skirting: f32,
}

impl Panel {
    fn new(mount: Mount, origin: Point) -> Self {
        let (dx, dz) = mount.direction;
        Self {
            face: FacadeFace {
                base: ground(mount.wall) - ground(origin) + Vec3::Y * FLOOR,
                rotation: Quat::from_rotation_y((-(dx as f32)).atan2(-(dz as f32))),
            },
            skirting: if mount.perimeter { 0.32 } else { 0.76 },
        }
    }

    fn position(&self, local: [f32; 3]) -> Vec3 {
        self.face.base + self.face.rotation * Vec3::from_array(local)
    }

    fn part(&self, mesh: &mut Batch, local: [f32; 3], size: [f32; 3], tint: [f32; 3]) {
        mesh.oriented_box(
            self.position(local),
            Vec3::from_array(size),
            self.face.rotation,
            color(tint, 1.),
        );
    }

    fn plate(&self, mesh: &mut Batch, local: [f32; 3], size: [f32; 2], tint: [f32; 3]) {
        self.face.panel(
            mesh,
            Vec3::from_array(local),
            Vec2::from_array(size),
            color(tint, 1.),
        );
    }

    fn housing(&self, mesh: &mut Batch, mount: Mount) {
        let foot = self.skirting;
        let crown = if mount.primary { 1.53 } else { 1.22 };
        let neutral = if mount.wall.x.wrapping_add(mount.wall.y) & 1 == 0 {
            [0.58, 0.57, 0.52]
        } else {
            [0.54, 0.55, 0.51]
        };
        self.part(
            mesh,
            [0., foot + crown * 0.5, -0.13],
            [0.94, crown, 0.36],
            neutral,
        );
        self.part(
            mesh,
            [0., foot + 0.17, -0.325],
            [0.92, 0.34, 0.044],
            [0.32, 0.36, 0.35],
        );
        self.part(mesh, [0., foot + 0.352, -0.35], [0.92, 0.024, 0.05], STEEL);
        for x in [-0.45, 0.45] {
            self.part(
                mesh,
                [x, foot + crown * 0.52, -0.334],
                [0.032, crown * 0.96, 0.046],
                CHARCOAL,
            );
            self.plate(mesh, [x * 0.88, foot + 0.08, -0.351], [0.025, 0.025], STEEL);
        }
        let scuff = if mount.primary { 0.11 } else { -0.19 };
        for (x, y, length) in [
            (-0.26, 0.11, 0.20),
            (scuff, 0.065, 0.17),
            (0.28, 0.19, 0.13),
        ] {
            self.plate(
                mesh,
                [x, foot + y, -0.351],
                [length, 0.018],
                [0.28, 0.31, 0.30],
            );
        }
    }

    fn skins(&self, mount: Mount) -> [(Surface, [Vec3; 4], [f32; 3]); 2] {
        let foot = self.skirting;
        let top = if mount.primary { 1.51 } else { 1.20 };
        let plane = |x: f32, low, high, z| {
            [[x, low, z], [-x, low, z], [-x, high, z], [x, high, z]]
                .map(|local| self.position(local))
        };
        [
            (
                Surface::WorksBlock,
                plane(0.43, foot + 0.37, foot + top, -0.313),
                [0.58, 0.57, 0.53],
            ),
            (
                Surface::Sheet,
                plane(0.44, foot + 0.019, foot + 0.329, -0.348),
                [0.37, 0.40, 0.39],
            ),
        ]
    }

    fn destination_plate(&self, mesh: &mut Batch, work: Work) {
        let (title, enamel) = work.sign();
        let y = self.skirting + 1.27;
        self.part(mesh, [0., y, -0.36], [0.846, 0.244, 0.08], CHARCOAL);
        self.plate(mesh, [0., y, -0.401], [0.796, 0.192], enamel);
        for x in [-0.375, 0.375] {
            self.plate(mesh, [x, y + 0.071, -0.402], [0.021, 0.021], STEEL);
        }
        work_block::lettering::letters(
            mesh,
            &self.face,
            title,
            Vec3::new(0., y + 0.002, -0.403),
            0.134,
            INK,
        );
    }

    fn primary(&self, mesh: &mut Batch, work: Work) {
        self.destination_plate(mesh, work);
        let y = self.skirting + 0.78;
        match work {
            Work::Intake => {
                self.part(
                    mesh,
                    [-0.145, y - 0.07, -0.381],
                    [0.52, 0.52, 0.114],
                    [0.42, 0.32, 0.22],
                );
                self.plate(mesh, [-0.145, y - 0.075, -0.439], [0.43, 0.43], INK);
                self.part(
                    mesh,
                    [-0.145, y + 0.126, -0.451],
                    [0.205, 0.044, 0.027],
                    STEEL,
                );
                for row in 0..5 {
                    let line = y + 0.043 - row as f32 * 0.068;
                    self.plate(mesh, [-0.127, line, -0.441], [0.28, 0.011], CHARCOAL);
                    self.plate(mesh, [-0.307, line + 0.008, -0.441], [0.022, 0.025], SLATE);
                }
                self.part(
                    mesh,
                    [0.236, y - 0.027, -0.374],
                    [0.232, 0.35, 0.084],
                    SLATE,
                );
                self.plate(mesh, [0.236, y + 0.058, -0.417], [0.172, 0.09], GREEN);
                self.plate(mesh, [0.236, y - 0.093, -0.417], [0.12, 0.038], STEEL);
            }
            Work::Binder => {
                self.part(mesh, [0., y - 0.08, -0.352], [0.73, 0.47, 0.085], SLATE);
                self.part(mesh, [0., y - 0.213, -0.433], [0.665, 0.065, 0.110], STEEL);
                for (x, tone) in [(-0.216, SLATE), (0.0, GREEN), (0.216, AMBER)] {
                    self.part(mesh, [x, y - 0.115, -0.452], [0.055, 0.20, 0.052], STEEL);
                    self.part(mesh, [x, y, -0.444], [0.14, 0.072, 0.073], tone);
                }
                self.part(
                    mesh,
                    [-0.249, y + 0.183, -0.379],
                    [0.29, 0.139, 0.08],
                    CHARCOAL,
                );
                self.plate(mesh, [-0.249, y + 0.183, -0.420], [0.23, 0.071], INK);
            }
            Work::Casting => {
                self.part(mesh, [0., y + 0.022, -0.36], [0.75, 0.49, 0.09], SLATE);
                self.plate(
                    mesh,
                    [-0.143, y + 0.05, -0.407],
                    [0.364, 0.29],
                    [0.33, 0.48, 0.49],
                );
                for x in [-0.276, -0.13, 0.008] {
                    self.part(mesh, [x, y + 0.067, -0.438], [0.025, 0.239, 0.043], STEEL);
                    self.part(mesh, [x, y - 0.071, -0.437], [0.054, 0.09, 0.049], CHARCOAL);
                }
                for (offset, tint) in [(-0.086, AMBER), (0.018, GREEN), (0.124, RED)] {
                    self.part(
                        mesh,
                        [0.236, y + offset, -0.434],
                        [0.096, 0.063, 0.057],
                        tint,
                    );
                }
                self.part(mesh, [0.328, y - 0.36, -0.335], [0.031, 0.41, 0.061], STEEL);
            }
            Work::Curing => {
                self.part(mesh, [0., y + 0.068, -0.39], [0.70, 0.34, 0.075], CHARCOAL);
                self.plate(
                    mesh,
                    [-0.116, y + 0.092, -0.429],
                    [0.39, 0.217],
                    [0.49, 0.63, 0.46],
                );
                for (x, step) in [
                    (-0.271, -0.058),
                    (-0.18, -0.016),
                    (-0.091, 0.023),
                    (-0.002, 0.044),
                ] {
                    self.plate(
                        mesh,
                        [x, y + 0.092 + step, -0.431],
                        [0.092, 0.019],
                        CHARCOAL,
                    );
                }
                self.part(
                    mesh,
                    [0.221, y + 0.107, -0.443],
                    [0.126, 0.114, 0.064],
                    AMBER,
                );
                self.part(mesh, [-0.285, y - 0.24, -0.345], [0.061, 0.31, 0.08], STEEL);
                self.part(
                    mesh,
                    [0.298, y - 0.221, -0.34],
                    [0.041, 0.295, 0.07],
                    CHARCOAL,
                );
            }
            Work::Packout => {
                self.part(mesh, [0., y - 0.157, -0.389], [0.73, 0.071, 0.181], STEEL);
                for (x, tint) in [(-0.224, AMBER), (0., RED), (0.224, AMBER)] {
                    self.part(mesh, [x, y - 0.019, -0.438], [0.091, 0.247, 0.066], tint);
                    self.part(mesh, [x, y + 0.11, -0.409], [0.143, 0.029, 0.09], STEEL);
                    self.part(mesh, [x, y - 0.14, -0.453], [0.078, 0.048, 0.047], CHARCOAL);
                }
            }
        }
    }

    fn storage(&self, mesh: &mut Batch, work: Work) {
        let foot = self.skirting;
        let swatches = match work {
            Work::Intake => [INK, [0.62, 0.56, 0.46], [0.51, 0.46, 0.43]],
            Work::Binder => [[0.37, 0.46, 0.46], GREEN, SLATE],
            Work::Casting => [STEEL, CHARCOAL, SLATE],
            Work::Curing => [[0.48, 0.54, 0.39], [0.65, 0.58, 0.41], [0.56, 0.57, 0.43]],
            Work::Packout => [[0.52, 0.43, 0.32], AMBER, [0.57, 0.49, 0.39]],
        };
        for (level, center) in [0.50, 0.82].into_iter().enumerate() {
            let rail = foot + center;
            self.part(mesh, [0., rail, -0.391], [0.792, 0.059, 0.179], CHARCOAL);
            for (index, x) in [-0.249, 0., 0.249].into_iter().enumerate() {
                let height = if work == Work::Curing {
                    0.092
                } else {
                    0.158 + index as f32 * 0.017
                };
                let tint = swatches[(index + level) % swatches.len()];
                self.part(
                    mesh,
                    [x, rail + height * 0.5 + 0.03, -0.409],
                    [0.201, height, 0.141],
                    tint,
                );
                self.plate(
                    mesh,
                    [x, rail + height * 0.5 + 0.034, -0.481],
                    [0.096, 0.029],
                    STEEL,
                );
            }
        }
    }

    fn fixture_light(&self, trim: &mut Batch, lenses: &mut Batch) -> Vec3 {
        let y = self.skirting + 1.477;
        self.part(trim, [0., y, -0.367], [0.52, 0.092, 0.134], CHARCOAL);
        self.part(
            lenses,
            [0., y - 0.023, -0.438],
            [0.423, 0.048, 0.086],
            [0.97, 0.96, 0.88],
        );
        self.position([0., y - 0.088, -0.462])
    }
}

pub(super) fn attach(
    yard: &ConstructionYard,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    parent: (Entity, ChunkCoord),
) {
    let Some(floor) = yard
        .building
        .as_ref()
        .and_then(|plan| plan.resolved_storeys.as_deref())
        .and_then(|plan| plan.floor(0))
    else {
        return;
    };
    let (root, chunk) = parent;
    let origin = chunk.origin();
    let mut trim = Batch::default();
    let mut glow = Batch::default();
    let mut skins = SurfaceBatches::default();
    for mount in fit(yard, floor)
        .into_iter()
        .filter(|mount| mount.wall.chunk() == chunk)
    {
        let panel = Panel::new(mount, origin);
        panel.housing(&mut trim, mount);
        for (surface, points, tint) in panel.skins(mount) {
            skins.with(surface).face(points, color(tint, 1.));
        }
        if mount.primary {
            panel.primary(&mut trim, mount.work);
            if let Some(([r, g, b], intensity, range)) = mount.work.illumination() {
                let position = panel.fixture_light(&mut trim, &mut glow);
                commands.spawn((
                    PointLight {
                        color: Color::srgb(r, g, b),
                        intensity,
                        range,
                        radius: 0.14,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_translation(position),
                    ChildOf(root),
                ));
            }
        } else {
            panel.storage(&mut trim, mount.work);
        }
    }
    trim.spawn(commands, meshes, assets, root);
    skins.spawn_with_fallback(commands, meshes, assets, root, origin);
    if !glow.indices.is_empty() {
        commands.spawn((
            Mesh3d(meshes.add(glow.into_mesh())),
            MeshMaterial3d(assets.hotel_diffuser.clone()),
            bevy::light::NotShadowCaster,
            ChildOf(root),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::{ConstructionTier, RegionalWorld};

    #[test]
    fn visible_fittings_stay_on_blocked_supports_in_both_real_hall_sizes() {
        let region = RegionalWorld::new(42).unwrap();
        let mut tiers = Vec::new();
        for pair in region.construction_pairs() {
            let yard = &pair.precast;
            let floor = yard
                .building
                .as_ref()
                .unwrap()
                .resolved_storeys
                .as_deref()
                .unwrap()
                .floor(0)
                .unwrap();
            tiers.push(yard.tier);
            let all = fit(yard, floor);
            assert_eq!(all.iter().filter(|m| m.primary).count(), 5);
            assert!(all.len() >= 8);
            let mut walls = BTreeSet::new();
            for mount in all {
                assert!(walls.insert(mount.wall));
                assert_eq!(floor.cell(mount.wall), Some(FloorCellKind::Wall));
                assert!(!yard.operating_route.contains(&mount.wall));
                assert!(!yard.service_route.contains(&mount.wall));
                let station = Work::anchors(yard)
                    .find(|&(work, _)| work == mount.work)
                    .unwrap()
                    .1;
                assert!(
                    floor
                        .room_region(station.stand, |_| true)
                        .contains(&mount.room)
                );
                assert!(!floor.props.iter().any(|prop| prop.point == mount.wall));
                let panel = Panel::new(mount, mount.wall);
                let mut trim = Batch::default();
                let mut glow = Batch::default();
                panel.housing(&mut trim, mount);
                for (_, points, _) in panel.skins(mount) {
                    trim.face(points, color(STEEL, 1.));
                }
                if mount.primary {
                    panel.primary(&mut trim, mount.work);
                    if mount.work.illumination().is_some() {
                        let emitter = panel.fixture_light(&mut trim, &mut glow);
                        assert!(emitter.x.abs() < 0.50 && emitter.z.abs() < 0.50);
                    }
                } else {
                    panel.storage(&mut trim, mount.work);
                }
                for &[x, y, z] in trim.positions.iter().chain(&glow.positions) {
                    assert!(
                        x.abs() < 0.50 && z.abs() < 0.50 && (FLOOR..2.35).contains(&y),
                        "{x},{y},{z}"
                    );
                }
            }
        }
        assert!(tiers.contains(&ConstructionTier::Compact));
        assert!(tiers.contains(&ConstructionTier::Standard));
    }
}
