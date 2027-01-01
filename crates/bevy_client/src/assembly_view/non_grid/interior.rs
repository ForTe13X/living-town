//! Active storeys are a view of the same surveyed floor that drives movement.
//! Millimetres stay local until the final rotation and render-origin rebase.

pub(super) mod display;
pub(in crate::assembly_view) mod drives;
mod kit;
#[cfg(test)]
use crate::assembly_view::body_contact as town_contact;
use crate::assembly_view::fittings::{Frame, MM, Mounted, cook, live, water};
pub(crate) use kit::town_contact_for;
pub(in crate::assembly_view) use kit::{town_body, town_installation};
use worldgen::storeys::StoreyPosition;
mod perimeter;
pub(in crate::assembly_view) mod projection;
pub(super) mod stairs;
#[cfg(test)]
mod tests;

use super::*;
use worldgen::{
    RoomKind,
    regional::{
        NonGridBuildingRole, NonGridInteriorFixtures,
        town_interior::{FloorRect, TownFloor},
    },
};

const SLAB: f32 = 0.12;
const FINISH: f32 = 0.016;

fn planar([x, z]: [i32; 2]) -> Vec3 {
    Vec3::new(x as f32 * MM, 0., z as f32 * MM)
}

impl Frame {
    fn storey(b: &NonGridBuilding, top: f32, anchor_origin: Point) -> Self {
        Self {
            origin: Vec3::new(
                (b.obb.center[0] - f64::from(anchor_origin.x)) as f32,
                top,
                (b.obb.center[1] - f64::from(anchor_origin.y)) as f32,
            ),
            rot: Quat::from_rotation_y(-(b.obb.angle_rad as f32)),
        }
    }

    fn aligned(self, r: FloorRect, turn: u8) -> Self {
        Self {
            origin: self.point(planar(r.center())),
            rot: self.rot * Quat::from_rotation_y(f32::from(turn) * FRAC_PI_2),
        }
    }

    fn block(self, batch: &mut Batch, local: Vec3, size: Vec3, tint: Tint, surface: Surface) {
        draw_box_projected(batch, self.point(local), self.rot, size, tint, surface);
    }

    fn plate(self, batch: &mut Batch, rect: FloorRect, base: f32, top: f32, finish: Material) {
        let centre = planar(rect.min) + planar(rect.size()) * 0.5;
        self.block(
            batch,
            centre + Vec3::Y * ((top + base) * 0.5),
            planar(rect.size()) + Vec3::Y * (top - base),
            finish.1,
            finish.0,
        );
    }

    fn soffit(self, batch: &mut Batch, rect: FloorRect, y: f32, finish: Material) {
        let a = planar(rect.min) + Vec3::Y * y;
        let size = planar(rect.size());
        let (dx, dz) = (Vec3::X * size.x, Vec3::Z * size.z);
        projected_quad(
            batch,
            [a, a + dx, a + dx + dz, a + dz].map(|v| self.point(v)),
            self.rot * Vec3::X,
            self.rot * Vec3::Z,
            finish.1,
            finish.0,
        );
    }
}

type Material = (Surface, Tint);

struct Finish {
    wall: Material,
    floor: Material,
    trim: Material,
    accent: Material,
    height: f32,
    archviz: bool,
    travelling: bool,
}

impl Finish {
    fn new(b: &NonGridBuilding, level: i8, rise: f32, archviz: bool) -> Self {
        use NonGridBuildingRole::*;
        let style = genre_style(b);
        let role = b.role().use_on_floor(level);
        let (floor, wall) = match role {
            ClinicApothecary => (
                (Surface::ClinicalSheet, [0.84, 0.88, 0.85]),
                (Surface::ClinicalPlaster, [0.93, 0.95, 0.94]),
            ),
            ResidentialHouse | ApartmentBlock | HotelLodging => (
                (Surface::LivingParquet, [0.78, 0.67, 0.52]),
                (Surface::UpperLimewash, [0.92, 0.89, 0.83]),
            ),
            GroceryShop => (
                (Surface::Terrazzo, [0.83, 0.81, 0.75]),
                (Surface::UpperLimewash, [0.93, 0.90, 0.84]),
            ),
            DinerCafe | BarLounge => (
                (Surface::KitchenQuarry, [0.80, 0.74, 0.65]),
                (Surface::UpperLimewash, [0.91, 0.86, 0.78]),
            ),
            CivicHall => (
                (Surface::LibraryReadingOak, [0.75, 0.63, 0.48]),
                (Surface::AuditoriumPlaster, [0.92, 0.90, 0.85]),
            ),
            CinemaEntertainment => (
                (Surface::CinemaAisleCarpet, [0.54, 0.26, 0.30]),
                (Surface::AuditoriumPlaster, [0.84, 0.80, 0.76]),
            ),
            WorkshopIndustrial | WarehouseDepot => (
                (Surface::ShopConcrete, [0.72, 0.72, 0.70]),
                (Surface::Concrete, [0.86, 0.85, 0.82]),
            ),
        };
        let rail = match b.identity.genre {
            ArchitecturalGenre::ArtDeco | ArchitecturalGenre::BauhausModern => Surface::Sheet,
            _ => Surface::Oak,
        };
        Self {
            wall: (wall.0, color(wall.1, 1.)),
            floor: (floor.0, color(floor.1, 1.)),
            trim: (rail, color(style.trim_rgb, 1.)),
            accent: (rail, color(style.accent_rgb, 1.)),
            height: rise - SLAB,
            archviz,
            travelling: false,
        }
    }

    fn room(&self, kind: RoomKind) -> Material {
        use RoomKind::*;
        match kind {
            Bath => (Surface::Terrazzo, color([0.68, 0.79, 0.79], 1.)),
            Kitchen => (Surface::KitchenQuarry, color([0.79, 0.66, 0.56], 1.)),
            Ward | Nursing | Examination => (Surface::ClinicalSheet, color([0.75, 0.83, 0.81], 1.)),
            Reading | Rest => (Surface::UpperBoards, color([0.74, 0.60, 0.45], 1.)),
            Reception => (
                Surface::ApartmentLobbyTerrazzo,
                color([0.89, 0.82, 0.72], 1.),
            ),
            Circulation => (Surface::Carpet, color([0.50, 0.32, 0.27], 1.)),
            Storage | Service => (Surface::ShopConcrete, color([0.67, 0.66, 0.62], 1.)),
            Staff => (Surface::LibraryStairLinoleum, color([0.54, 0.61, 0.54], 1.)),
            _ => self.floor,
        }
    }
}

/// The last occupied cell is already in the surveyed building. Read its
/// finished floor just as the renderer does, including stacked shop flats.
pub(crate) fn town_floor_surface(world: &Sandbox) -> Option<Surface> {
    let building = world.active_non_grid_building()?;
    let level = world.player_level();
    let floor = world.active_non_grid_fixtures()?.floor(level)?;
    let room = floor.room_at(building.interior_point_mm(world.player()));
    let finish = Finish::new(&building, level, non_grid_storey_height(&building), false);
    Some(room.map_or(finish.floor, |room| finish.room(room.kind)).0)
}

/// Rectangular difference in the same integer frame as the circulation graph.
/// The four output strips are disjoint even when the cut clips a corner.
fn subtract(rect: FloorRect, hole: FloorRect, out: &mut Vec<FloorRect>) {
    if !rect.intersects(hole) {
        out.push(rect);
        return;
    }
    let mut middle = rect;
    for axis in 0..2 {
        if middle.min[axis] < hole.min[axis] {
            let mut part = middle;
            part.max[axis] = hole.min[axis];
            out.push(part);
            middle.min[axis] = hole.min[axis];
        }
        if middle.max[axis] > hole.max[axis] {
            let mut part = middle;
            part.min[axis] = hole.max[axis];
            out.push(part);
            middle.max[axis] = hole.max[axis];
        }
    }
}

fn plates(rect: FloorRect, holes: impl IntoIterator<Item = FloorRect>) -> Vec<FloorRect> {
    let mut parts = vec![rect];
    for hole in holes {
        let mut next = Vec::new();
        for part in parts {
            subtract(part, hole, &mut next);
        }
        parts = next;
    }
    parts
}

/// Shared by the physical light casing and the live point/area lights.
pub(in crate::assembly_view) struct CeilingMount {
    pub room: usize,
    pub local: Vec3,
    pub width: f32,
    pub depth: f32,
    pub area_m2: f32,
}

pub(in crate::assembly_view) fn ceiling_mounts(floor: &TownFloor) -> Vec<CeilingMount> {
    let mut mounts = Vec::with_capacity(floor.rooms.len());
    for (index, room) in floor.rooms.iter().enumerate() {
        let shaft = floor.core.map(|core| core.bounds);
        let hanging = floor
            .auditorium
            .iter()
            .flat_map(|h| &h.screens)
            .map(|p| p.bounds.expanded(65));
        let panels = plates(room.bounds, room.cutouts().chain(shaft).chain(hanging));
        let area = |r: &FloorRect| {
            let [w, d] = r.size();
            i64::from(w) * i64::from(d)
        };
        let area_m2 = panels.iter().map(area).sum::<i64>() as f32 * 0.000_001;
        let Some(rect) = panels.into_iter().max_by_key(area) else {
            continue;
        };
        let size = planar(rect.size());
        let along = if size.x >= size.z { Vec3::X } else { Vec3::Z };
        let run = size.x.max(size.z);
        let count = if run >= 13. {
            3
        } else if run >= 7.5 {
            2
        } else {
            1
        };
        let long = matches!(
            room.kind,
            RoomKind::Ward | RoomKind::Storage | RoomKind::Workshop | RoomKind::Nursing
        );
        for slot in 0..count {
            let shift = run * ((slot as f32 + 0.5) / count as f32 - 0.5);
            mounts.push(CeilingMount {
                room: index,
                local: planar(rect.center()) + along * shift,
                width: size.x.min(if long { 1.14 } else { 0.48 }),
                depth: size.z.min(0.32),
                area_m2: area_m2 / count as f32,
            });
        }
    }
    mounts
}

fn deck(batch: &mut Batch, frame: Frame, finish: &Finish, floor: &TownFloor, down: bool) {
    let shaft = floor.core.map(|core| core.bounds);
    let opening = shaft.filter(|_| down);
    for rect in floor.plate.slabs().flat_map(|r| plates(r, opening)) {
        frame.plate(batch, rect, -SLAB, -FINISH, finish.floor);
    }
    for room in &floor.rooms {
        let material = finish.room(room.kind);
        for panel in plates(room.bounds, room.cutouts().chain(opening)) {
            frame.plate(batch, panel, -FINISH, 0., material);
        }
    }
    if !finish.archviz {
        return;
    }
    for lamp in ceiling_mounts(floor) {
        let mid = lamp.local + Vec3::Y * (finish.height - 0.035);
        frame.block(
            batch,
            mid,
            Vec3::new(lamp.width, 0.07, lamp.depth),
            finish.trim.1,
            finish.trim.0,
        );
        let x = (lamp.local.x / MM).round() as i32;
        let z = (lamp.local.z / MM).round() as i32;
        let (w, d) = ((lamp.width * 455.) as i32, (lamp.depth * 421.) as i32);
        frame.soffit(
            batch,
            FloorRect {
                min: [x - w, z - d],
                max: [x + w, z + d],
            },
            finish.height - 0.071,
            (Surface::ClinicalSheet, color([1., 0.95, 0.84], 1.2)),
        );
    }
}

fn ceiling(batch: &mut Batch, frame: Frame, finish: &Finish, floor: &TownFloor, up: bool) {
    let shaft = floor.core.map(|c| c.bounds);
    let plaster = (Surface::UpperLimewash, color([0.95, 0.94, 0.91], 1.));
    for rect in floor
        .plate
        .slabs()
        .flat_map(|r| plates(r, shaft.filter(|_| up)))
    {
        frame.plate(batch, rect, finish.height, finish.height + SLAB, plaster);
        frame.soffit(batch, rect, finish.height, plaster);
    }
}
fn partitions(batch: &mut Batch, frame: Frame, finish: &Finish, floor: &TownFloor) {
    let h = if finish.archviz { finish.height } else { 0.86 };
    // Trim on a return or intersecting partition can overhang the
    // adjacent opening. Cut every casing against the same clear spans.
    let trim = |batch: &mut Batch, r: FloorRect, lo: f32, hi: f32, material: Material| {
        let openings = floor
            .openings
            .iter()
            .map(|o| o.gap)
            .filter(|g| g.intersects(r));
        for part in plates(r, openings) {
            frame.plate(batch, part, lo, hi, material);
        }
    };
    for &wall in &floor.partitions {
        frame.plate(batch, wall, -FINISH, h, finish.wall);
        trim(batch, wall.expanded(10), 0., 0.11, finish.trim);
        trim(batch, wall.expanded(5), 0.74, 0.78, finish.accent);
        if !finish.archviz {
            trim(
                batch,
                wall.expanded(8),
                h,
                h + 0.036,
                (LINDEN_POCHE_SURFACE, color(LINDEN_POCHE_RGB, 1.)),
            );
        }
    }
    for opening in &floor.openings {
        let gap = opening.gap;
        let [w, d] = gap.size();
        let axis = usize::from(d > w);
        let lintel = 2.14;
        frame.plate(batch, gap, -FINISH, 0., finish.trim);
        // Keep the entire opening free. The uprights sit on the wall ends.
        for i in 0..2 {
            let mut jamb = gap.expanded(16);
            if i == 0 {
                jamb.max[axis] = gap.min[axis];
                jamb.min[axis] = gap.min[axis] - 70;
            } else {
                jamb.min[axis] = gap.max[axis];
                jamb.max[axis] = gap.max[axis] + 70;
            }
            trim(batch, jamb, 0., (h + 0.05).min(lintel), finish.trim);
        }
        if finish.archviz {
            let mut casing = gap.expanded(16);
            casing.min[axis] -= 54;
            casing.max[axis] += 54;
            frame.plate(batch, casing, lintel, lintel + 0.09, finish.trim);
            frame.soffit(batch, casing, lintel, finish.trim);
            frame.plate(batch, gap, lintel + 0.09, h, finish.wall);
        }
    }
}

/// Build once. Live lights and outlets must use the very same fitted pieces
/// as the static batch, including its decisions about openings and stock.
pub(super) type Mounts = Vec<(StoreyPosition, Mounted)>;

pub(super) fn install_live(
    world: &Sandbox,
    key: NonGridInteriorKey,
    (root, origin): (Entity, Point),
    mounts: Mounts,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &crate::assembly_view::ViewAssets,
) {
    let Some(fx) = world.active_non_grid_fixtures() else {
        return;
    };
    let Some(floor) = fx.floor(key.level) else {
        return;
    };
    let Some(b) = world.active_non_grid_building() else {
        return;
    };
    let frame = Frame::storey(&b, non_grid_floor_y(world, &b, key.level), origin);
    if key.archviz
        && let Some(core) = floor.core
    {
        let at = worldgen::storeys::StoreyPosition {
            point: fx.stair_tile,
            level: key.level,
        };
        let up = key.level + 1 < fx.storey_count as i8;
        for fit in stairs::lights(frame, core, non_grid_storey_height(&b), up, key.travelling) {
            Mounted::from(fit).install_lights(commands, root, fx.door, at);
        }
    }
    let mut finishes = None;
    for (at, mounted) in mounts {
        mounted.install_lights(commands, root, fx.door, at);
        let fit = mounted.fit;
        if fit.model.chair.is_some() {
            let palette =
                finishes.get_or_insert_with(|| std::sync::Arc::new(kit::Finishes::new(&b)));
            fit.install_chair(commands, (meshes, assets), root, fx.door, at, palette);
        }
        if let Some(outlet) = water::Outlet::new(&fit) {
            live::install_one(commands, root, fx.door, at, outlet);
        }
        if let Some(meal) = cook::Cooking::new(fit, || {
            finishes
                .get_or_insert_with(|| std::sync::Arc::new(kit::Finishes::new(&b)))
                .clone()
        }) {
            live::install_one(commands, root, fx.door, at, meal);
        }
    }
}

pub(super) fn build(
    world: &Sandbox,
    b: &NonGridBuilding,
    fixtures: &NonGridInteriorFixtures,
    level: i8,
    anchor_origin: Point,
    archviz: bool,
    travelling: bool,
) -> (Batch, Mounts) {
    let mut batch = Batch::default();
    let Some(floor) = fixtures.floor(level) else {
        return (batch, Vec::new());
    };
    let section = section(world, b);
    let exposure = envelope(world, b);
    let perimeter = perimeter::Perimeter::survey(b, section, anchor_origin, &exposure);
    let rise = section.rise;
    let top = section.finish(level);
    let frame = Frame::storey(b, top, anchor_origin);
    let finish = Finish::new(b, level, rise, archviz);
    let base = section.finish(0);
    for r in fixtures.floors[0].plate.slabs() {
        frame.plate(
            &mut batch,
            r,
            section.low - 0.50 - top,
            base - top - SLAB,
            (Surface::TowerDressedStone, color([0.56, 0.55, 0.52], 1.)),
        );
    }
    // Each level owns the flight starting at its landing. Perspective can
    // see through the shaft all the way to the roof. The cutaway stops here.
    let last = if archviz {
        fixtures.storey_count as i8 - 1
    } else {
        level
    };
    for index in 0..=last {
        let Some(plan) = fixtures.floor(index) else {
            continue;
        };
        let frame = Frame {
            origin: frame.origin.with_y(section.finish(index)),
            ..frame
        };
        let mut skin = Finish::new(b, index, rise, archviz || index < level);
        skin.travelling = travelling && index == level;
        let up = (index as u8) + 1 < fixtures.storey_count;
        if index < level {
            let shaft = plan.core.filter(|_| index > 0).map(|c| c.bounds);
            for plate in plan.plate.slabs().flat_map(|r| plates(r, shaft)) {
                frame.plate(&mut batch, plate, -SLAB, 0., skin.floor);
            }
            // A shorter wing needs a roof only where it is exposed.
            if let Some(above) = fixtures.floor(index + 1) {
                for roof in plan
                    .plate
                    .slabs()
                    .flat_map(|r| plates(r, above.plate.slabs()))
                {
                    frame.plate(
                        &mut batch,
                        roof,
                        skin.height,
                        rise,
                        (Surface::ShopConcrete, color([0.55, 0.54, 0.5], 1.)),
                    );
                }
            }
        } else if index == level {
            deck(&mut batch, frame, &skin, plan, index > 0);
        }
        // The ceiling slab above the active floor also serves as the
        // floor of the next storey. Never draw either surface twice.
        if archviz && index >= level {
            ceiling(&mut batch, frame, &skin, plan, up);
        }
        perimeter.emit(&mut batch, frame, &skin, index, plan);
        if index == level || (archviz && index.abs_diff(level) == 1) {
            partitions(&mut batch, frame, &skin, plan);
        }
        if let Some(core) = plan.core {
            stairs::emit(&mut batch, frame, &skin, core, up);
        }
    }
    let finishes = kit::Finishes::new(b);
    if archviz && let Some(core) = floor.core {
        let up = level + 1 < fixtures.storey_count as i8;
        for fit in stairs::lights(frame, core, rise, up, travelling) {
            fit.emit(&mut batch, &finishes);
        }
    }
    if let Some(show) = &floor.auditorium {
        projection::cases(&mut batch, frame, &finish, &finishes, show);
    }
    let stock = world.town_stock(fixtures);
    let mut mounts = Vec::with_capacity(floor.fixtures.len());
    for &f in &floor.fixtures {
        let at = StoreyPosition {
            point: f.point,
            level,
        };
        let public = stock.shelf_at(at).is_some_and(|r| r.public);
        let fit = kit::Fitted::installed(frame, f, floor, fixtures.role, public, stock.tenant);
        let mounted = fit.with_backing(|| perimeter.supports(floor, level, f));
        mounted.emit_mounted(&mut batch, &finishes);
        mounts.push((at, mounted));
    }
    (batch, mounts)
}
