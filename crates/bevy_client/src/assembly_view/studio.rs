use std::collections::{HashMap, HashSet};
use worldgen::storeys::FloorEdgeKind;

use super::{
    Batch, BuildingPlan, FacadeFace, FloorCellKind, Lod, Point, RoomKind, SIDES, Surface, Tint,
    Vec2, Vec3, color,
};

#[derive(Clone, Copy)]
pub(crate) struct StudioDoors {
    entrance_open: bool,
    branched: bool,
}

impl StudioDoors {
    pub(crate) fn for_building(world: &super::Sandbox, plan: &BuildingPlan) -> Option<Self> {
        let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        let studio = region.studio_building_at(plan.id)?;
        Some(Self {
            entrance_open: world.door_open(plan.door),
            branched: studio.branched,
        })
    }
}

/// Window heads and sill heights follow the room immediately inside the wall.
pub(super) struct StudioSkin {
    rooms: HashMap<(u8, Point, usize), RoomKind>,
    hall_doors: HashSet<(i8, Point)>,
    head: u8,
    entrance_open: bool,
    entrance: Point,
    masonry: Tint,
    trim: Tint,
    sash: Tint,
    glass: Tint,
}

pub(super) struct StudioRoof {
    head: u8,
    vents: HashSet<Point>,
}

impl StudioRoof {
    pub(super) fn new(plan: &BuildingPlan) -> Option<Self> {
        let top = plan.dwellings.iter().map(|d| d.entrance.level).max()?;
        let floor = plan.resolved_storeys.as_ref()?.floor(top)?;
        let vents = floor
            .props
            .iter()
            .filter(|p| {
                p.role == worldgen::PropRole::Counter
                    && floor.cell(p.point) == Some(FloorCellKind::Room(RoomKind::Bath))
            })
            .map(|p| p.point)
            .collect();
        Some(Self {
            head: plan.storeys,
            vents,
        })
    }

    pub(super) fn cap(
        &self,
        mesh: &mut Batch,
        deck: Vec3,
        point: Point,
        column: u8,
        sides: [bool; 4],
    ) {
        let head = column == self.head;
        let paint = if head {
            [0.40, 0.49, 0.47]
        } else {
            [0.49, 0.47, 0.43]
        };
        let metal = color([0.60, 0.64, 0.59], 1.0);
        let stripe = if head || point.x.rem_euclid(4) == 0 {
            0.94
        } else {
            1.0
        };
        mesh.surface_top(deck, Vec2::ONE, color(paint, stripe), Surface::Felt);
        if head || point.x.rem_euclid(4) == 0 {
            mesh.horizontal(
                deck + Vec3::new(-0.47, 0.008, 0.0),
                Vec2::new(0.045, 1.0),
                color(paint, 0.80),
            );
        }
        for (index, yes) in sides.into_iter().enumerate() {
            if !yes {
                continue;
            }
            let turn = super::Quat::from_rotation_y(-super::FRAC_PI_2 * index as f32);
            mesh.surface_oriented_box(
                deck + turn * Vec3::new(0.0, 0.17, -0.44),
                Vec3::new(1.0, 0.34, 0.12),
                turn,
                color([0.57, 0.50, 0.42], 1.0),
                Surface::Concrete,
            );
            mesh.surface_oriented_box(
                deck + turn * Vec3::new(0.0, 0.35, -0.44),
                Vec3::new(1.0, 0.06, 0.17),
                turn,
                metal,
                Surface::Sheet,
            );
        }
        if !head && self.vents.contains(&point) {
            mesh.surface_box(
                deck + Vec3::Y * 0.065,
                Vec3::new(0.60, 0.13, 0.57),
                color(paint, 0.76),
                Surface::Concrete,
            );
            mesh.surface_box(
                deck + Vec3::Y * 0.28,
                Vec3::new(0.38, 0.40, 0.34),
                metal,
                Surface::Sheet,
            );
            mesh.surface_box(
                deck + Vec3::Y * 0.51,
                Vec3::new(0.52, 0.09, 0.48),
                color([0.46, 0.53, 0.51], 1.0),
                Surface::Concrete,
            );
        }
    }
}

impl StudioSkin {
    pub(super) fn new(plan: &BuildingPlan, doors: StudioDoors) -> Option<Self> {
        let stack = plan.resolved_storeys.as_ref()?;
        let mut rooms = HashMap::new();
        for floor in &stack.floors {
            let level = u8::try_from(floor.level).ok()?;
            for edge in floor
                .edges
                .iter()
                .filter(|e| e.kind == FloorEdgeKind::Window)
            {
                let (inside, outside, room) = match (floor.cell(edge.a), floor.cell(edge.b)) {
                    (Some(FloorCellKind::Room(room)), None) => (edge.a, edge.b, room),
                    (None, Some(FloorCellKind::Room(room))) => (edge.b, edge.a, room),
                    _ => continue,
                };
                let side = SIDES.iter().position(|&(dx, dy)| {
                    inside.x + dx == outside.x && inside.y + dy == outside.y
                })?;
                rooms.insert((level, inside, side), room);
            }
        }
        let mut hall_doors = HashSet::new();
        if doors.branched {
            hall_doors.extend(
                plan.dwellings
                    .iter()
                    .map(|d| (d.entrance.level, d.entrance.point)),
            );
            for floor in &stack.floors {
                let common = Some(FloorCellKind::Room(RoomKind::Circulation));
                hall_doors.extend(floor.edges.iter().filter_map(|e| match e.kind {
                    FloorEdgeKind::Door { anchor }
                        if floor.cell(e.a) == common && floor.cell(e.b) == common =>
                    {
                        Some((floor.level, anchor))
                    }
                    _ => None,
                }));
            }
        }
        Some(Self {
            rooms,
            hall_doors,
            entrance_open: doors.entrance_open,
            entrance: plan.door,
            head: plan.storeys - 1,
            masonry: color([0.66, 0.47, 0.34], 1.0),
            trim: color([0.79, 0.74, 0.62], 1.0),
            sash: color([0.24, 0.31, 0.30], 1.0),
            glass: color([0.37, 0.56, 0.57], 1.0),
        })
    }

    pub(super) fn hall_door(&self, level: i8, anchor: Point) -> bool {
        self.hall_doors.contains(&(level, anchor))
    }

    pub(super) fn bay(
        &self,
        batch: &mut Batch,
        face: &FacadeFace,
        floor: (u8, f32),
        at: (Point, usize),
        lod: Lod,
    ) {
        let (level, height) = floor;
        let (point, side) = at;
        let bottom = f32::from(level) * height;
        let part = |batch: &mut Batch, x, y, z, width, depth, tint| {
            face.panel(
                batch,
                Vec3::new(x, bottom + y, z),
                Vec2::new(width, depth),
                tint,
            );
        };
        let wall = if level == self.head {
            self.sash
        } else if level == 0 {
            self.trim
        } else {
            self.masonry
        };
        if level == 0 && point == self.entrance {
            let tint = self.sash;
            let part = |mesh: &mut Batch, x, y, z, w, h, d| {
                mesh.surface_oriented_box(
                    face.base + face.rotation * Vec3::new(x, y, z),
                    Vec3::new(w, h, d),
                    face.rotation,
                    tint,
                    Surface::Concrete,
                );
            };
            for x in [-0.456, 0.456] {
                part(batch, x, 1.06, -0.47, 0.088, 2.12, 0.13);
            }
            part(
                batch,
                0.0,
                (height + 2.09) * 0.5,
                -0.48,
                1.0,
                height - 2.09,
                0.14,
            );
            let rotation = face.rotation
                * super::Quat::from_rotation_y(if self.entrance_open {
                    std::f32::consts::FRAC_PI_2
                } else {
                    0.0
                });
            let hinge = face.base + face.rotation * Vec3::new(-0.40, 0.0, -0.47);
            batch.surface_oriented_box(
                hinge + rotation * Vec3::new(0.40, 1.035, 0.0),
                Vec3::new(0.80, 2.07, 0.06),
                rotation,
                self.sash,
                Surface::Concrete,
            );
            batch.surface_oriented_box(
                hinge + rotation * Vec3::new(0.40, 1.46, -0.034),
                Vec3::new(0.64, 0.84, 0.035),
                rotation,
                self.glass,
                Surface::FacadeGlass,
            );
            return;
        }
        face.wall(batch, bottom, bottom + height, wall);
        part(batch, 0.0, height - 0.10, -0.516, 1.0, 0.18, self.trim);
        let Some(room) = self.rooms.get(&(level, point, side)) else {
            return;
        };
        let (w, h, y) = match room {
            RoomKind::Bath | RoomKind::Service => (0.58, 0.65, 1.65),
            RoomKind::Kitchen => (0.80, 0.92, 1.53),
            RoomKind::Circulation => (0.48, 1.51, 1.39),
            _ => (0.86, 1.37, 1.40),
        };
        part(batch, 0.0, y, -0.520, w, h, self.sash);
        part(batch, 0.0, y, -0.526, w - 0.095, h - 0.11, self.glass);
        if lod != Lod::Far {
            part(batch, 0.0, y - 0.16, -0.534, w, 0.052, self.sash);
            part(
                batch,
                0.0,
                y - h * 0.5 - 0.035,
                -0.540,
                w + 0.07,
                0.085,
                self.trim,
            );
        }
    }

    pub(super) fn entrance(&self, batch: &mut Batch, face: &FacadeFace, height: f32) {
        let element = |batch: &mut Batch, at: Vec3, size, tint| {
            batch.surface_oriented_box(
                face.base + face.rotation * at,
                size,
                face.rotation,
                tint,
                Surface::Concrete,
            );
        };
        element(
            batch,
            Vec3::new(0.0, height - 0.32, -0.94),
            Vec3::new(2.76, 0.14, 1.48),
            self.sash,
        );
        element(
            batch,
            Vec3::new(0.0, height - 0.30, -1.66),
            Vec3::new(2.82, 0.20, 0.07),
            self.trim,
        );
        for x in [-1.17, 1.17] {
            element(
                batch,
                Vec3::new(x, (height - 0.39) * 0.5, -1.46),
                Vec3::new(0.08, height - 0.39, 0.08),
                self.sash,
            );
        }
    }
}
