//! Exterior roofs and room-specific finishes for compact roadside homes.

use super::{Opening, Sash, Surface, fenestration};
use bevy::prelude::*;
use std::collections::HashSet;
use worldgen::{
    FringeSite, PropRole, PropSlot,
    regional::CompactHouseFamily,
    storeys::{FloorCellKind, FloorPlan},
};

use super::{
    Batch, BuildingPlan, Entry, ExteriorLevels, FRAC_PI_2, FacadeFace, Kit, Lod, ModelPlacement,
    Point, RegionalFacade, Role, RoomKind, SIDES, Tint, civic, color, fixture, fixture_role,
    mix_color, unit, visual_sample,
};

#[path = "compact/roof.rs"]
mod roof;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum RoofForm {
    Hip,
    StreetGable,
    SideGable,
}

#[derive(Clone, Copy)]
pub(super) struct ResidentialRoof {
    pub(super) form: RoofForm,
    pub(super) pitch: f32,
    pub(super) cover: Surface,
    pub(super) tint: [f32; 3],
    pub(super) trim: [f32; 3],
}

struct ResidentialFit {
    spec: ResidentialRoof,
    grade_rectangle: bool,
    cap_rectangle: bool,
}

pub(super) struct Envelope<'a> {
    ground: HashSet<Point>,
    upper: Option<(HashSet<Point>, &'a FloorPlan)>,
    roof: RoofFrame,
    chimney: Option<Point>,
    ground_box: RoofBounds,
    upper_box: Option<RoofBounds>,
    pitch: f32,
    residential: Option<ResidentialFit>,
}

impl<'a> Envelope<'a> {
    pub(super) fn from_plan(site: FringeSite, plan: &'a BuildingPlan) -> Option<Self> {
        Self::from_program(site.forward, site.compact_family()?, plan)
    }

    pub(super) fn from_program(
        forward: [i32; 2],
        family: CompactHouseFamily,
        plan: &'a BuildingPlan,
    ) -> Option<Self> {
        let frame = RoofFrame::new(forward, family == CompactHouseFamily::LivingEntry);
        let ground = plan.tiles.iter().copied().collect();
        let ground_box = frame.bounds(&ground)?;
        let upper: Option<(HashSet<_>, _)> = plan
            .resolved_storeys
            .as_ref()
            .and_then(|plan| plan.floor(1))
            .map(|floor| (floor.cells.iter().map(|cell| cell.point).collect(), floor));
        let upper_box = upper.as_ref().and_then(|(mask, _)| frame.bounds(mask));
        let roof_mask = upper.as_ref().map(|(mask, _)| mask).unwrap_or(&ground);
        let chimney = super::chimney_tile(roof_mask.iter().copied(), plan.id);
        Some(Self {
            chimney,
            ground,
            upper,
            roof: frame,
            ground_box,
            upper_box,
            residential: None,
            pitch: if family == CompactHouseFamily::LivingEntry {
                0.29
            } else {
                0.35
            },
        })
    }

    pub(super) fn with_residential_roof(
        mut self,
        forward: [i32; 2],
        mut spec: ResidentialRoof,
    ) -> Self {
        let cap = self.upper.as_ref().map_or(&self.ground, |(mask, _)| mask);
        let mut frame = RoofFrame::new(forward, spec.form == RoofForm::SideGable);
        let Some(initial) = frame.bounds(cap) else {
            return self;
        };
        if spec.form == RoofForm::Hip && !initial.filled(cap.len()) {
            spec.form = if initial.a_max - initial.a_min > initial.b_max - initial.b_min {
                RoofForm::SideGable
            } else {
                RoofForm::StreetGable
            };
            frame = RoofFrame::new(forward, spec.form == RoofForm::SideGable);
        }
        let Some(ground_box) = frame.bounds(&self.ground) else {
            return self;
        };
        self.ground_box = ground_box;
        self.upper_box = self.upper.as_ref().and_then(|(mask, _)| frame.bounds(mask));
        let cap_box = self.upper_box.unwrap_or(self.ground_box);
        self.residential = Some(ResidentialFit {
            spec,
            grade_rectangle: ground_box.filled(self.ground.len()),
            cap_rectangle: cap_box.filled(cap.len()),
        });
        self.roof = frame;
        self
    }

    pub(super) fn tile(
        &self,
        output: &mut ExteriorLevels,
        point: Point,
        base: Vec3,
        lod: Lod,
        kit: &Kit,
        facade: &RegionalFacade,
    ) {
        if let Some((upper, floor)) = &self.upper {
            if upper.contains(&point) {
                let upper_outside = super::exterior_faces(upper, point);
                exterior_wall(
                    output.at(1),
                    floor,
                    point,
                    base + Vec3::Y * facade.storey_height,
                    upper_outside,
                    facade,
                    lod,
                );
                self.cap(output.at(2), point, base, RoofLayer::Upper, kit, facade);
            } else {
                self.lower_roof(output.at(1), point, base, kit, facade);
            }
        } else {
            self.cap(output.at(1), point, base, RoofLayer::Grade, kit, facade);
        }
    }

    pub(super) fn lower_roof(
        &self,
        batch: &mut Batch,
        point: Point,
        base: Vec3,
        kit: &Kit,
        facade: &RegionalFacade,
    ) {
        if self
            .upper
            .as_ref()
            .is_some_and(|(upper, _)| !upper.contains(&point))
        {
            self.cap(batch, point, base, RoofLayer::Lower, kit, facade);
        }
    }

    fn cap(
        &self,
        batch: &mut Batch,
        point: Point,
        base: Vec3,
        layer: RoofLayer,
        kit: &Kit,
        facade: &RegionalFacade,
    ) {
        let (mask, wall_height) = match layer {
            RoofLayer::Upper => (
                &self.upper.as_ref().expect("upper roof has a floor mask").0,
                facade.storey_height * 2.0,
            ),
            _ => (&self.ground, facade.storey_height),
        };
        if let Some(fit) = &self.residential {
            let lower = layer == RoofLayer::Lower;
            roof::RoofTile {
                frame: &self.roof,
                spec: fit.spec,
                point,
                base,
                cap_bounds: self.upper_box.unwrap_or(self.ground_box),
                wall: wall_height,
                wall_tint: color(facade.skin, 0.93),
                wall_finish: facade.finish,
                outer: [0, 1, 2, 3].map(|side| self.roof.outside(mask, point, side)),
                lower,
                overhang: if lower {
                    fit.grade_rectangle
                } else {
                    fit.cap_rectangle
                },
                chimney: self.chimney == Some(point),
            }
            .draw(batch);
            return;
        }

        let (a, b) = self.roof.local(point);
        let roof = kit.style(Role::Roof);
        let bounds = self.upper_box.unwrap_or(self.ground_box);
        let ridge = (bounds.a_min + bounds.a_max) * 0.5;
        let rise = (bounds.a_max - bounds.a_min) * self.pitch * 0.5;
        let elevation = |x: f32, z: f32| {
            let across = a as f32 + x;
            if layer == RoofLayer::Lower {
                let depth = b as f32 + z;
                let horizontal = (bounds.a_min - across).max(across - bounds.a_max).max(0.0);
                let longitudinal = (bounds.b_min - depth).max(depth - bounds.b_max).max(0.0);
                // A low sloped roof sits under the wall of the inset storey.
                wall_height + (0.32 - 0.046 * horizontal.max(longitudinal)).max(0.10)
            } else {
                wall_height + 0.14 + rise - (across - ridge).abs() * self.pitch
            }
        };
        let tint = mix_color(roof.color, [0.31, 0.32, 0.29], 0.47);
        let trim = mix_color(roof.accent, [0.49, 0.48, 0.42], 0.55);
        let wall = color(facade.skin, 0.93);
        let at = |x, z| base + self.roof.rotation * Vec3::new(x, elevation(x, z), z);
        let corner = [at(-0.5, -0.5), at(-0.5, 0.5), at(0.5, 0.5), at(0.5, -0.5)];

        if layer != RoofLayer::Lower && self.chimney == Some(point) {
            super::chimney_stack(batch, at(0., 0.), self.pitch);
        }
        let split = (ridge - a as f32).clamp(-0.5, 0.5);
        if layer != RoofLayer::Lower && (-0.5..0.5).contains(&split) && split != -0.5 {
            let n = at(split, -0.5);
            let s = at(split, 0.5);
            batch.surface_face([corner[0], corner[1], s, n], tint, Surface::Slate);
            batch.surface_face([n, s, corner[2], corner[3]], tint, Surface::Slate);
            if self.roof.outside(mask, point, 0) {
                eave(batch, corner[3], n, base.y + wall_height, wall, trim);
                eave(batch, n, corner[0], base.y + wall_height, wall, trim);
            }
            if self.roof.outside(mask, point, 2) {
                eave(batch, corner[1], s, base.y + wall_height, wall, trim);
                eave(batch, s, corner[2], base.y + wall_height, wall, trim);
            }
            for (side, i, j) in [(1, 2, 3), (3, 0, 1)] {
                if self.roof.outside(mask, point, side) {
                    eave(
                        batch,
                        corner[i],
                        corner[j],
                        base.y + wall_height,
                        wall,
                        trim,
                    );
                }
            }
        } else {
            batch.surface_face(corner, tint, Surface::Slate);
            for (side, i, j) in [(0, 3, 0), (1, 2, 3), (2, 1, 2), (3, 0, 1)] {
                if self.roof.outside(mask, point, side) {
                    eave(
                        batch,
                        corner[i],
                        corner[j],
                        base.y + wall_height,
                        wall,
                        trim,
                    );
                }
            }
        }
    }
}

#[derive(Eq, PartialEq, Clone, Copy)]
enum RoofLayer {
    Grade,
    Lower,
    Upper,
}

#[derive(Clone, Copy)]
struct RoofBounds {
    a_min: f32,
    a_max: f32,
    b_min: f32,
    b_max: f32,
}

impl RoofBounds {
    fn filled(self, count: usize) -> bool {
        (self.a_max - self.a_min) as usize * (self.b_max - self.b_min) as usize == count
    }
}

struct RoofFrame {
    across: [i32; 2],
    depth: [i32; 2],
    rotation: Quat,
}

impl RoofFrame {
    fn new([x, y]: [i32; 2], transverse: bool) -> Self {
        let (across, depth) = if transverse {
            ([x, y], [-y, x])
        } else {
            ([y, -x], [x, y])
        };
        let side = SIDES
            .iter()
            .position(|&side| side == (-depth[0], -depth[1]))
            .expect("cardinal home frontage");
        Self {
            across,
            depth,
            rotation: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
        }
    }

    fn local(&self, point: Point) -> (i32, i32) {
        let dot = |[x, y]: [i32; 2]| point.x * x + point.y * y;
        (dot(self.across), dot(self.depth))
    }

    fn outside(&self, mask: &HashSet<Point>, point: Point, side: usize) -> bool {
        let (x, z) = SIDES[side];
        !mask.contains(&Point::new(
            point.x + self.across[0] * x + self.depth[0] * z,
            point.y + self.across[1] * x + self.depth[1] * z,
        ))
    }

    fn bounds(&self, mask: &HashSet<Point>) -> Option<RoofBounds> {
        let mut points = mask.iter().copied().map(|point| self.local(point));
        let (a, b) = points.next()?;
        let (a0, a1, b0, b1) = points.fold((a, a, b, b), |(a0, a1, b0, b1), (a, b)| {
            (a0.min(a), a1.max(a), b0.min(b), b1.max(b))
        });
        Some(RoofBounds {
            a_min: a0 as f32 - 0.5,
            a_max: a1 as f32 + 0.5,
            b_min: b0 as f32 - 0.5,
            b_max: b1 as f32 + 0.5,
        })
    }
}

fn eave(batch: &mut Batch, a: Vec3, b: Vec3, wall_y: f32, wall: Tint, trim: Tint) {
    let outward = (b - a).cross(Vec3::Y).normalize_or_zero() * 0.008;
    let lower = Vec3::Y * 0.09;
    let bottom = |p: Vec3| Vec3::new(p.x, wall_y, p.z);
    batch.face([a, bottom(a), bottom(b), b], wall);
    batch.face(
        [
            a + outward,
            a + outward - lower,
            b + outward - lower,
            b + outward,
        ],
        trim,
    );
}

pub(super) fn exterior_wall(
    batch: &mut Batch,
    floor: &FloorPlan,
    point: Point,
    base: Vec3,
    outer: [bool; 4],
    facade: &RegionalFacade,
    lod: Lod,
) {
    if floor.cell(point) != Some(FloorCellKind::Wall) {
        return;
    }
    for (side, _) in outer
        .into_iter()
        .enumerate()
        .filter(|&(_, exposed)| exposed)
    {
        let face = FacadeFace {
            base,
            rotation: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
        };
        let shade = if side == facade.street_face {
            1.04
        } else {
            0.96
        };
        let opening = match window_at(floor, point, side) {
            Some(RoomKind::Bath) => Some(Opening::new(
                Sash::Privacy,
                0.52,
                0.46,
                facade.storey_height * 0.74,
            )),
            Some(_) => Some(facade.opening(0., false)),
            None => None,
        };
        if let Some(opening) = opening {
            opening.wall(
                batch,
                &face,
                0.,
                facade.storey_height,
                color(facade.skin, shade),
                facade.finish,
            );
            opening.fit(batch, &face, point, lod, facade.frame, facade.glazing);
        } else {
            face.wall_finish(
                batch,
                0.,
                facade.storey_height,
                color(facade.skin, shade),
                facade.finish,
            );
        }
        fenestration::corner(batch, &face, outer, side, 0., facade, lod);
        face.panel(
            batch,
            Vec3::new(0., 0.095, -0.505),
            Vec2::new(1., 0.19),
            facade.frame,
        );
    }
}

/// Each straight exterior room span gets a centered opening, or two for a
/// wide living room. The supporting wall tiles and corners stay intact.
pub(super) fn window_at(floor: &FloorPlan, point: Point, side: usize) -> Option<RoomKind> {
    worldgen::windows::compact_window_bay(floor, point, side)
}

pub(super) fn doorway_side(door: Point, approach: Point) -> Option<usize> {
    SIDES
        .iter()
        .position(|&(x, y)| Point::new(door.x + x, door.y + y) == approach)
}

pub(super) fn kitchen_side(site: FringeSite, floor: &FloorPlan, point: Point) -> Option<usize> {
    if site.kitchen_yard_door()? != point {
        return None;
    }
    kitchen_outward(floor, point, site.kitchen_yard_approach()?)
}

fn kitchen_outward(floor: &FloorPlan, door: Point, approach: Point) -> Option<usize> {
    let side = doorway_side(door, approach)?;
    let (dx, dy) = SIDES[side];
    let inside = Point::new(door.x - dx, door.y - dy);
    (floor.cell(door) == Some(FloorCellKind::Door)
        && floor.cell(approach).is_none()
        && floor.cell(inside) == Some(FloorCellKind::Room(RoomKind::Kitchen)))
    .then_some(side)
}

pub(super) fn kitchen_entry(entry: &Entry<'_>, batch: &mut Batch, height: f32, lod: Lod) {
    let paint = mix_color(entry.door.color, [0.36, 0.40, 0.33], 0.72);
    entry.draw_with_skin(batch, height, lod, paint);
}

pub(super) fn kitchen_landing(batch: &mut Batch, at: Vec3, side: usize, tint: Tint) {
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
    batch.oriented_box(
        at + rotation * Vec3::new(0.0, 0.014, 0.07),
        Vec3::new(0.88, 0.028, 0.85),
        rotation,
        tint,
    );
}

pub(super) struct Finishes {
    hallway: [f32; 3],
    living: [f32; 3],
    bedroom: [f32; 3],
    kitchen: [f32; 3],
    bath: [f32; 3],
    wood: Tint,
    counter: Tint,
    pillow: Tint,
    linen: Tint,
    seat: Tint,
    porcelain: Tint,
    chrome: Tint,
    stove: Tint,
}

impl Finishes {
    pub(super) fn gallery(kit: &Kit, fabric: Tint) -> Self {
        Self {
            linen: fabric,
            seat: fabric,
            ..Self::new(kit)
        }
    }
    pub(super) fn new(kit: &Kit) -> Self {
        let finish = kit.style(Role::Floor);
        let wall = kit.style(Role::Wall);
        let cot = kit.style(Role::Cot);
        let warm = |rgb: [f32; 3], ratio| {
            std::array::from_fn(|i| rgb[i] * ratio + finish.color[i] * (1.0 - ratio))
        };
        Self {
            hallway: warm([0.47, 0.51, 0.49], 0.70),
            living: warm([0.66, 0.47, 0.28], 0.79),
            bedroom: warm([0.54, 0.56, 0.49], 0.68),
            kitchen: warm([0.64, 0.60, 0.52], 0.76),
            bath: warm([0.64, 0.70, 0.68], 0.87),
            wood: mix_color(kit.style(Role::Table).color, [0.53, 0.40, 0.28], 0.59),
            counter: mix_color(kit.style(Role::Counter).accent, [0.66, 0.61, 0.53], 0.73),
            pillow: mix_color(cot.color, [0.89, 0.84, 0.74], 0.80),
            linen: mix_color(cot.accent, [0.39, 0.52, 0.53], 0.54),
            seat: mix_color(kit.style(Role::Chair).color, [0.43, 0.45, 0.39], 0.77),
            porcelain: mix_color(wall.accent, [0.83, 0.85, 0.80], 0.91),
            chrome: color([0.48, 0.54, 0.55], 1.16),
            stove: color([0.20, 0.22, 0.23], 0.93),
        }
    }

    pub(super) fn floor(
        &self,
        batch: &mut Batch,
        at: Vec3,
        point: Point,
        role: RoomKind,
        lod: Lod,
    ) {
        let rgb = match role {
            RoomKind::Living => self.living,
            RoomKind::Rest => self.bedroom,
            RoomKind::Kitchen => self.kitchen,
            RoomKind::Bath => self.bath,
            _ => self.hallway,
        };
        let tint = color(rgb, 0.98 + 0.04 * unit(visual_sample(0x7a47_3471, point)));
        batch.horizontal(at, Vec2::ONE, tint);
        if lod == Lod::Far {
            return;
        }
        let texture = at + Vec3::Y * 0.004;
        if matches!(role, RoomKind::Bath | RoomKind::Kitchen) {
            for x in [-0.25, 0.25] {
                for z in [-0.25, 0.25] {
                    batch.horizontal(
                        texture + Vec3::new(x, 0.0, z),
                        Vec2::splat(0.486),
                        color(rgb, 1.12),
                    );
                }
            }
        } else if role == RoomKind::Living {
            for row in 0..3 {
                let strip = point.y * 3 + row;
                let board = (point.x + strip.rem_euclid(2)).div_euclid(2);
                let shade = 0.92 + 0.19 * unit(visual_sample(0x2f00d, Point::new(board, strip)));
                batch.horizontal(
                    texture + Vec3::Z * ((row - 1) as f32 / 3.0),
                    Vec2::new(1.0, 0.325),
                    color(rgb, shade),
                );
            }
        }
    }
}

/// Draw from the actual floor's solid prop slots. Paired beds and seats emit
/// one half per owned slot, even when that seam is also a chunk edge.
pub(super) fn place_fixture(
    batch: &mut Batch,
    models: &mut Vec<ModelPlacement>,
    floor: &FloorPlan,
    slot: &PropSlot,
    origin: Vec3,
    finish: &Finishes,
    furnishings: super::Furnishings,
) {
    let cell = floor.cell(slot.point);
    let Some(FloorCellKind::Room(room)) = cell else {
        return;
    };
    let half = match (room, slot.role) {
        (RoomKind::Rest | RoomKind::Living, PropRole::Cot) => pair(floor, slot, false),
        (RoomKind::Living, PropRole::Chair) => pair(floor, slot, true),
        _ => Half::Single,
    };
    // Adjacent, like-facing living seats share an upholstered sofa shell.
    let sofa = room == RoomKind::Living && slot.role == PropRole::Chair && half != Half::Single;
    if sofa
        && furnishings
            .dressing
            .is_some_and(|fit| fit.lounge_slot(slot))
    {
        return;
    }
    if !sofa && furnishings.place(batch, models, cell, slot, origin) {
        return;
    }
    let kit = furnishings.kit;
    let role = fixture_role(slot.role);
    let placement = ModelPlacement {
        role,
        origin,
        rotation: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing)),
        scale: 1.0,
    };
    let style = kit.style(role);
    let mut part = |offset, size, tint| {
        batch.oriented_box(
            origin + placement.rotation * Vec3::from_array(offset),
            Vec3::from_array(size),
            placement.rotation,
            tint,
        );
    };
    match (room, slot.role) {
        (RoomKind::Bath, PropRole::Counter | PropRole::Chair) => {
            civic::washroom_fixture(
                batch,
                placement,
                [finish.porcelain, color(finish.bath, 0.92), finish.chrome],
            );
        }
        (RoomKind::Rest | RoomKind::Living, PropRole::Cot)
            if style.model.is_none() || half != Half::Single =>
        {
            make_bed(&mut part, finish, half);
        }
        (RoomKind::Living, PropRole::Chair) if style.model.is_none() || half != Half::Single => {
            upholstered(&mut part, finish, half);
        }
        (RoomKind::Kitchen, PropRole::Counter) if style.model.is_none() => {
            cooker(&mut part, finish)
        }
        (RoomKind::Kitchen, PropRole::Shelf) if style.model.is_none() => {
            part([0.0, 0.80, 0.02], [0.72, 1.60, 0.72], finish.porcelain);
            part([0.0, 1.07, -0.351], [0.68, 0.021, 0.017], finish.chrome);
            part([-0.196, 0.82, -0.37], [0.048, 0.24, 0.038], finish.chrome);
        }
        _ if style.model.is_some() => models.push(placement),
        _ => fixture(batch, placement, style),
    }
}

#[derive(Eq, PartialEq, Debug, Clone, Copy)]
enum Half {
    Single,
    Front,
    Rear,
    Middle,
}

fn pair(floor: &FloorPlan, slot: &PropSlot, lateral: bool) -> Half {
    let (dx, dy) = SIDES[usize::from(slot.facing) % SIDES.len()];
    let (dx, dy) = if lateral { (-dy, dx) } else { (dx, dy) };
    let neighbor = |sign| {
        let point = Point::new(slot.point.x + sign * dx, slot.point.y + sign * dy);
        floor.cell(point) == floor.cell(slot.point)
            && floor.props.iter().any(|other| {
                other.point == point && other.role == slot.role && other.facing == slot.facing
            })
    };
    match (neighbor(1), neighbor(-1)) {
        (true, false) => Half::Rear,
        (false, true) => Half::Front,
        (true, true) if lateral => Half::Middle,
        _ => Half::Single,
    }
}

fn make_bed(part: &mut impl FnMut([f32; 3], [f32; 3], Tint), color: &Finishes, half: Half) {
    let (z, length) = match half {
        Half::Single | Half::Middle => (0.0, 0.89),
        Half::Front => (0.044, 0.912),
        Half::Rear => (-0.044, 0.912),
    };
    part([0.0, 0.14, z], [0.82, 0.28, length], color.wood);
    part([0.0, 0.334, z], [0.79, 0.15, length], color.pillow);
    part(
        [0.0, 0.408, z - 0.047],
        [0.81, 0.066, length - 0.094],
        color.linen,
    );
    if half != Half::Front {
        part([0.0, 0.38, 0.424], [0.86, 0.74, 0.078], color.wood);
        part([0.0, 0.440, 0.271], [0.65, 0.082, 0.22], color.pillow);
    }
}

fn upholstered(part: &mut impl FnMut([f32; 3], [f32; 3], Tint), tint: &Finishes, half: Half) {
    let (x, width) = match half {
        Half::Single => (0.0, 0.88),
        Half::Front => (-0.04, 0.92),
        Half::Rear => (0.04, 0.92),
        Half::Middle => (0.0, 1.0),
    };
    part([x, 0.22, 0.02], [width, 0.37, 0.76], tint.seat);
    part([x, 0.44, -0.047], [width - 0.107, 0.13, 0.57], tint.linen);
    part([x, 0.53, 0.327], [width, 0.52, 0.13], tint.seat);
    for arm in [-0.387, 0.387] {
        if half == Half::Single || (half != Half::Middle && (half == Half::Front) == (arm > 0.0)) {
            part([arm, 0.45, -0.01], [0.11, 0.25, 0.67], tint.seat);
        }
    }
}

fn cooker(part: &mut impl FnMut([f32; 3], [f32; 3], Tint), tint: &Finishes) {
    part([0.0, 0.427, 0.016], [0.90, 0.85, 0.80], tint.porcelain);
    part([0.0, 0.837, 0.015], [0.92, 0.092, 0.813], tint.counter);
    part([0.0, 0.436, -0.392], [0.72, 0.36, 0.029], tint.stove);
    part([0.0, 0.656, -0.414], [0.56, 0.045, 0.067], tint.chrome);
    for x in [-0.205, 0.205] {
        for z in [-0.180, 0.180] {
            part([x, 0.896, z], [0.195, 0.027, 0.198], tint.stove);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::FloorCell;

    #[test]
    fn compact_roof_shell_keeps_the_same_y_and_seams_across_detail_levels() {
        let kit = Kit::default();
        let tiles: Vec<_> = (-28..=-20)
            .flat_map(|y| (-28..=-21).map(move |x| Point::new(x, y)))
            .collect();
        let footprint = tiles.iter().copied().collect();
        let door = Point::new(-25, -28);
        let plan = BuildingPlan {
            id: door,
            kind: super::super::BuildingKind::House,
            door,
            supply: Point::new(-25, -24),
            tiles,
            room_tiles: Vec::new(),
            props: Vec::new(),
            storeys: 1,
            dwellings: Vec::new(),
            resolved_storeys: None,
            detached_family: None,
            storefront: None,
        };
        let facade = RegionalFacade::new(
            &plan,
            &footprint,
            kit.style(Role::Wall),
            kit.style(Role::Door),
            42,
        )
        .unwrap();
        let envelope = Envelope::from_program([0, 1], CompactHouseFamily::EntryHall, &plan)
            .unwrap()
            .with_residential_roof(
                [0, 1],
                ResidentialRoof {
                    form: RoofForm::Hip,
                    pitch: 0.33,
                    cover: Surface::RoofTile,
                    tint: [0.57, 0.41, 0.31],
                    trim: [0.83, 0.79, 0.68],
                },
            );
        let visible_piece = |lod| {
            let mut exterior = ExteriorLevels::new(1);
            for point in [Point::new(-25, -26), Point::new(-24, -26)] {
                let base =
                    super::super::ground(point) - super::super::ground(point.chunk().origin());
                envelope.tile(&mut exterior, point, base, lod, &kit, &facade);
            }
            let roof = exterior.at(1);
            assert!(!roof.positions.is_empty());
            (
                roof.positions.clone(),
                roof.normals.clone(),
                roof.indices.clone(),
            )
        };
        assert_eq!(visible_piece(Lod::Near), visible_piece(Lod::Mid));
        assert_eq!(visible_piece(Lod::Mid), visible_piece(Lod::Far));
    }

    #[test]
    fn roof_frame_preserves_missing_corner_independently_of_facing() {
        let notch = Point::new(-24, -24);
        let present = Point::new(-25, -24);
        let mask = HashSet::from([present, Point::new(-25, -23), Point::new(-24, -23)]);
        for facing in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            for across in [false, true] {
                let frame = RoofFrame::new(facing, across);
                let offset = frame.local(notch);
                let local = frame.local(present);
                let side = SIDES
                    .iter()
                    .position(|&delta| delta == (offset.0 - local.0, offset.1 - local.1))
                    .expect("right-angle roof frame preserves adjacency");
                assert!(frame.outside(&mask, present, side));
                let direction =
                    frame.rotation * Vec3::new(SIDES[side].0 as f32, 0.0, SIDES[side].1 as f32);
                assert!((direction - Vec3::X).length() < 0.0001);
            }
        }
    }

    #[test]
    fn facade_opens_onto_rooms_and_preserves_the_portal() {
        let mut cells = Vec::new();
        for x in 0..=11 {
            let outer = Point::new(x - 4, -1);
            let inner = Point::new(x - 4, 0);
            let room = match x {
                1..=5 => FloorCellKind::Room(RoomKind::Living),
                6 => FloorCellKind::Room(RoomKind::Circulation),
                9..=10 => FloorCellKind::Room(RoomKind::Bath),
                _ => FloorCellKind::Wall,
            };
            cells.push(FloorCell {
                point: outer,
                kind: if x == 6 {
                    FloorCellKind::Door
                } else {
                    FloorCellKind::Wall
                },
            });
            cells.push(FloorCell {
                point: inner,
                kind: room,
            });
        }
        let floor = FloorPlan {
            edges: Vec::new(),
            level: 0,
            cells,
            props: Vec::new(),
        };
        let opened: Vec<_> = (0..=11)
            .filter_map(|x| window_at(&floor, Point::new(x - 4, -1), 0).map(|role| (x, role)))
            .collect();
        assert_eq!(
            opened,
            [
                (2, RoomKind::Living),
                (4, RoomKind::Living),
                (10, RoomKind::Bath)
            ]
        );
    }

    #[test]
    fn secondary_door_faces_its_own_yard_approach() {
        let door = Point::new(-25, -5);
        for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
            let approach = Point::new(door.x + dx, door.y + dy);
            let interior = Point::new(door.x - dx, door.y - dy);
            let mut floor = FloorPlan {
                edges: Vec::new(),
                level: 0,
                cells: vec![
                    FloorCell {
                        point: door,
                        kind: FloorCellKind::Door,
                    },
                    FloorCell {
                        point: interior,
                        kind: FloorCellKind::Room(RoomKind::Kitchen),
                    },
                ],
                props: Vec::new(),
            };
            floor.cells.sort_unstable_by_key(|cell| cell.point);
            assert_eq!(kitchen_outward(&floor, door, approach), Some(side));
            assert_eq!(kitchen_outward(&floor, door, interior), None);
            assert_eq!(kitchen_outward(&floor, door, door), None);
        }
    }

    #[test]
    fn paired_bed_resolves_both_owned_tiles_across_negative_seam() {
        let points = [Point::new(-1, 4), Point::new(0, 4)];
        let floor = FloorPlan {
            edges: Vec::new(),
            level: 0,
            cells: points
                .into_iter()
                .map(|point| FloorCell {
                    point,
                    kind: FloorCellKind::Room(RoomKind::Rest),
                })
                .collect(),
            props: points
                .into_iter()
                .map(|point| PropSlot {
                    point,
                    facing: 1,
                    role: PropRole::Cot,
                })
                .collect(),
        };
        assert_ne!(points[0].chunk(), points[1].chunk());
        assert_eq!(pair(&floor, &floor.props[0], false), Half::Rear);
        assert_eq!(pair(&floor, &floor.props[1], false), Half::Front);
        assert_eq!(pair(&floor, &floor.props[1], true), Half::Single);
    }
}
