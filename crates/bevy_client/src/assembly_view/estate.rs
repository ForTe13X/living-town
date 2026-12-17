//! Shared yard and independent grade-level building shells for employment estates.

use bevy::prelude::*;
use std::collections::HashSet;
use worldgen::{
    regional::{EmploymentEstate, EstateBuilding, EstateBuildingKind, EstateTile},
    storeys::{FloorCellKind, FloorPlan},
};

use super::{
    Batch, BuildingGeometry, BuildingPlan, CHUNK_SIZE, ChunkCoord, Entry, ExteriorLevels, FLOOR,
    FRAC_PI_2, FacadeFace, Feature, Kit, Lod, ModelPlacement, PAVEMENT_HEIGHT, Point, Role,
    RoomKind, SIDES, Sandbox, StoreyView, Surface, Tint, color, exterior_faces, fixture,
    fixture_role, ground, mix_color, partition_door_face, storey_elevation, tile_foundation, unit,
    visual_sample,
};

const SIDE: usize = CHUNK_SIZE as usize;

pub(super) struct ChunkEstate {
    origin: Point,
    sites: Vec<EmploymentEstate>,
    tiles: Vec<Option<(usize, EstateTile)>>,
    skin: YardSkin,
    fitted_turf: bool,
}

impl ChunkEstate {
    pub(super) fn new(
        coord: ChunkCoord,
        sites: Vec<EmploymentEstate>,
        kit: &Kit,
        fitted_turf: bool,
    ) -> Self {
        let origin = coord.origin();
        let mut tiles = if sites.is_empty() {
            Vec::new()
        } else {
            vec![None; SIDE * SIDE]
        };
        for (index, site) in sites.iter().enumerate() {
            let min = Point::new(site.min.x.max(origin.x), site.min.y.max(origin.y));
            let max = Point::new(
                site.max.x.min(origin.x + CHUNK_SIZE),
                site.max.y.min(origin.y + CHUNK_SIZE),
            );
            for y in min.y..max.y {
                for x in min.x..max.x {
                    let point = Point::new(x, y);
                    if let Some(
                        tile @ (EstateTile::Drive
                        | EstateTile::Yard
                        | EstateTile::Parking
                        | EstateTile::Walk
                        | EstateTile::Lawn
                        | EstateTile::Planting),
                    ) = site.tile(point)
                    {
                        let slot = (y - origin.y) as usize * SIDE + (x - origin.x) as usize;
                        tiles[slot] = Some((index, tile));
                    }
                }
            }
        }
        Self {
            origin,
            sites,
            tiles,
            skin: YardSkin::new(kit),
            fitted_turf,
        }
    }

    pub(super) fn building(&self, id: Point) -> Option<EstateBuilding> {
        self.sites
            .iter()
            .find_map(|site| site.building_at(id).filter(|building| building.id == id))
    }

    pub(super) fn draw_tile(
        &self,
        terrain: &mut Batch,
        details: &mut Batch,
        point: Point,
        lod: Lod,
        seed: u64,
    ) -> bool {
        if self.tiles.is_empty() {
            return false;
        }
        let x = (point.x - self.origin.x) as usize;
        let z = (point.y - self.origin.y) as usize;
        let Some((index, tile)) = self.tiles[z * SIDE + x] else {
            return false;
        };
        let site = self.sites[index];
        let base = Vec3::new(x as f32, 0.0, z as f32);
        let between = visual_sample(seed ^ 0x9d30_ad46, point);
        let tint = match tile {
            EstateTile::Drive | EstateTile::Parking => self.skin.asphalt,
            EstateTile::Yard => self.skin.yard,
            EstateTile::Walk => self.skin.pavers,
            EstateTile::Lawn => self.skin.lawn,
            EstateTile::Planting => self.skin.mulch,
            _ => return false,
        };
        let height = match tile {
            EstateTile::Drive => 0.016,
            EstateTile::Yard | EstateTile::Parking | EstateTile::Walk => PAVEMENT_HEIGHT,
            _ => 0.0,
        };
        let surface = base + Vec3::Y * height;
        if tile == EstateTile::Lawn && self.fitted_turf {
            terrain.cut_turf(surface, 1.0);
        } else {
            terrain.horizontal(surface, Vec2::ONE, tone(tint, 0.96 + unit(between) * 0.08));
        }
        if lod == Lod::Far {
            return true;
        }
        let rotation = facing(site.forward);
        let paint = surface + Vec3::Y * 0.008;
        let [dx, dy] = site.forward;
        let right = [dy, -dx];
        match tile {
            EstateTile::Drive => {
                for sign in [-1, 1] {
                    if site.tile(shift(point, right, sign)) != Some(EstateTile::Drive) {
                        strip(
                            details,
                            paint,
                            rotation,
                            [sign as f32 * 0.37, 0.0],
                            [0.038, 1.0],
                            self.skin.white,
                        );
                    }
                }
            }
            EstateTile::Parking => {
                let (across, _) = axes(point, site.parking, site.forward);
                for sign in [-1, 1] {
                    let neighbor =
                        site.tile(shift(point, right, sign)) == Some(EstateTile::Parking);
                    if !neighbor || (sign == 1 && across.rem_euclid(3) == 2) {
                        strip(
                            details,
                            paint,
                            rotation,
                            [sign as f32 * 0.46, 0.0],
                            [0.058, 1.0],
                            self.skin.white,
                        );
                    }
                }
                if site.tile(shift(point, site.forward, 1)) != Some(EstateTile::Parking) {
                    strip(
                        details,
                        paint,
                        rotation,
                        [0.0, 0.42],
                        [1.0, 0.062],
                        self.skin.white,
                    );
                }
            }
            EstateTile::Yard => {
                let (px, pz) = axes(point, site.apron, site.forward);
                let loading = site
                    .buildings
                    .iter()
                    .find_map(|building| building.loading_door)
                    .map(|door| axes(point, door, site.forward))
                    .filter(|(x, z)| x.abs() <= 1 && (-6..=-1).contains(z));
                if let Some((x, z)) = loading {
                    if x != 0 {
                        strip(
                            details,
                            paint,
                            rotation,
                            [x as f32 * 0.18, 0.0],
                            [0.076, 1.0],
                            self.skin.amber,
                        );
                    } else if z == -6 {
                        strip(
                            details,
                            paint,
                            rotation,
                            [0.0, 0.0],
                            [1.0, 0.076],
                            self.skin.amber,
                        );
                    }
                } else if px.rem_euclid(5) == 0 || pz.rem_euclid(6) == 0 {
                    let (w, d) = if px.rem_euclid(5) == 0 {
                        (0.015, 1.0)
                    } else {
                        (1.0, 0.015)
                    };
                    strip(
                        details,
                        paint,
                        rotation,
                        [0.0, 0.0],
                        [w, d],
                        self.skin.joint,
                    );
                }
            }
            EstateTile::Walk => {
                for offset in [-0.27, 0.27] {
                    strip(
                        details,
                        paint,
                        rotation,
                        [offset, 0.0],
                        [0.022, 1.0],
                        self.skin.joint,
                    );
                }
            }
            EstateTile::Planting => {
                let height = 0.48 + unit(between) * 0.28;
                details.tapered(base, Vec3::new(0.91, height, 0.86), 0.52, self.skin.leaf);
                if lod == Lod::Near {
                    details.tapered(
                        base + Vec3::Y * height * 0.48,
                        Vec3::new(0.71, height * 0.61, 0.73),
                        0.28,
                        tone(self.skin.leaf, 1.16),
                    );
                }
            }
            _ => {}
        }
        true
    }
}

struct YardSkin {
    asphalt: Tint,
    yard: Tint,
    pavers: Tint,
    lawn: Tint,
    mulch: Tint,
    leaf: Tint,
    white: Tint,
    amber: Tint,
    joint: Tint,
}

impl YardSkin {
    fn new(kit: &Kit) -> Self {
        let road = kit.style(Role::Road);
        let floor = kit.style(Role::Floor);
        let grass = kit.style(Role::Grass);
        Self {
            asphalt: mix_color(road.color, [0.31, 0.34, 0.34], 0.64),
            yard: mix_color(floor.color, [0.58, 0.57, 0.51], 0.86),
            pavers: mix_color(floor.accent, [0.70, 0.67, 0.57], 0.81),
            lawn: mix_color(grass.color, [0.37, 0.49, 0.32], 0.41),
            mulch: color([0.29, 0.24, 0.17], 1.0),
            leaf: mix_color(kit.style(Role::Tree).color, [0.27, 0.40, 0.26], 0.72),
            white: color([0.77, 0.74, 0.59], 1.0),
            amber: color([0.76, 0.56, 0.22], 1.0),
            joint: color([0.40, 0.40, 0.36], 1.0),
        }
    }
}

fn shift(point: Point, [dx, dy]: [i32; 2], steps: i32) -> Point {
    Point::new(point.x + dx * steps, point.y + dy * steps)
}

fn axes(point: Point, reference: Point, [dx, dy]: [i32; 2]) -> (i32, i32) {
    let x = point.x - reference.x;
    let y = point.y - reference.y;
    (x * dy - y * dx, x * dx + y * dy)
}

fn front([dx, dy]: [i32; 2]) -> usize {
    SIDES
        .iter()
        .position(|&side| side == (-dx, -dy))
        .expect("cardinal footprint")
}

fn facing(forward: [i32; 2]) -> Quat {
    Quat::from_rotation_y(-FRAC_PI_2 * front(forward) as f32)
}

fn tone(tint: Tint, amount: f32) -> Tint {
    [
        tint[0] * amount,
        tint[1] * amount,
        tint[2] * amount,
        tint[3],
    ]
}

fn strip(
    batch: &mut Batch,
    at: Vec3,
    rotation: Quat,
    [x, z]: [f32; 2],
    [width, depth]: [f32; 2],
    tint: Tint,
) {
    let corner = |x, z| at + rotation * Vec3::new(x, 0.0, z);
    let (left, right) = (x - width * 0.5, x + width * 0.5);
    let (front, back) = (z - depth * 0.5, z + depth * 0.5);
    batch.face(
        [
            corner(left, front),
            corner(left, back),
            corner(right, back),
            corner(right, front),
        ],
        tint,
    );
}

pub(super) fn assemble(
    plan: &BuildingPlan,
    building: EstateBuilding,
    world: &Sandbox,
    coord: ChunkCoord,
    lod: Lod,
    furnishings: super::Furnishings,
) -> Option<BuildingGeometry> {
    let kit = furnishings.kit;
    let storeys = plan.resolved_storeys.as_deref()?;
    let grade = storeys.floor(0)?;
    let footprint: HashSet<_> = plan.tiles.iter().copied().collect();
    let origin = ground(coord.origin());
    let wall = kit.style(Role::Wall);
    let door = kit.style(Role::Door);
    let skin = ShellSkin::new(building.kind, kit);
    let roof = Roof::new(building, skin.height);
    let mezzanine = storeys
        .floor(1)
        .and_then(|floor| Mezzanine::new(building, floor, plan));
    let mut low_walls = super::RegionalFacade::new(plan, &footprint, wall, door, world.seed())?;
    low_walls.skin = skin.wall;
    let mut geometry = BuildingGeometry {
        exterior: ExteriorLevels::new(plan.storeys),
        ..Default::default()
    };
    let shutter = building
        .loading_door
        .map(|_| super::industry::ShedSkin::new(worldgen::IndustryKind::Warehouse, kit));
    for &point in plan.tiles.iter().filter(|point| point.chunk() == coord) {
        let base = ground(point) - origin + Vec3::Y * FLOOR;
        let exposed = exterior_faces(&footprint, point);
        let tile = world.tile(point);
        let entry = tile.feature == Some(Feature::Door);
        let out = &mut geometry.exterior.ground;
        tile_foundation(out, base, exposed, skin.plinth);
        tile_foundation(&mut geometry.cutaway, base, exposed, skin.plinth);
        if let Some(mezzanine) = &mezzanine
            && mezzanine.mask.contains(&point)
        {
            mezzanine.exterior(&mut geometry.exterior, base, point, building, skin, lod);
            mezzanine.column(
                &mut geometry.cutaway,
                grade,
                base,
                point,
                building.forward,
                skin.trim,
            );
        } else {
            roof.tile(geometry.exterior.at(1), point, base, exposed, &skin, lod);
        }
        let out = &mut geometry.exterior.ground;
        for (side, exterior) in exposed.into_iter().enumerate() {
            if exterior && !entry {
                let (dx, dy) = SIDES[side];
                let inner = Point::new(point.x - dx, point.y - dy);
                let room = grade.cell(inner);
                skin.wall(out, base, (point, side), room, building, lod);
            }
        }
        if entry {
            let side = if point == building.id || building.loading_door == Some(point) {
                front(building.forward)
            } else {
                partition_door_face(grade, point)
            };
            let portal = Entry {
                base,
                facing: side,
                exterior: exposed.contains(&true),
                wall,
                door,
                open: world.door_open(point),
            };
            if building.loading_door == Some(point)
                && let Some(shutter) = &shutter
            {
                shutter.loading_door(out, base, side, skin.height, portal.open, lod);
                skin.dock_header(out, base, side);
            } else if portal.exterior {
                portal.draw_with_skin(out, skin.height, lod, skin.entry);
                skin.entry_shelter(out, base, side, lod);
            }
            portal.draw_with_skin(&mut geometry.cutaway, 0.78, lod, skin.entry);
        } else if tile.feature == Some(Feature::Wall) {
            super::cutaway_partition(
                &mut geometry.cutaway,
                grade,
                point,
                base,
                exposed,
                &low_walls,
            );
        } else if let Some(FloorCellKind::Room(room)) = grade.cell(point) {
            skin.floor(
                &mut geometry.interior,
                base + Vec3::Y * 0.006,
                point,
                room,
                lod,
            );
        }
    }

    if lod != Lod::Far {
        for prop in grade
            .props
            .iter()
            .filter(|prop| prop.point.chunk() == coord)
        {
            let role = fixture_role(prop.role);
            let style = kit.style(role);
            let placement = ModelPlacement {
                role,
                origin: ground(prop.point) - origin + Vec3::Y * FLOOR,
                rotation: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(prop.facing)),
                scale: 1.0,
            };
            if furnishings.place(
                &mut geometry.interior,
                &mut geometry.models,
                grade.cell(prop.point),
                prop,
                placement.origin,
            ) {
                continue;
            }
            if grade.cell(prop.point) == Some(FloorCellKind::Room(RoomKind::Bath))
                && matches!(role, Role::Counter | Role::Chair)
            {
                super::civic::washroom_fixture(
                    &mut geometry.interior,
                    placement,
                    [color([0.81, 0.82, 0.76], 1.0), skin.room, skin.trim],
                );
            } else if style.model.is_some() {
                geometry.models.push(placement);
            } else if !skin.fixture(&mut geometry.interior, placement, building.kind) {
                fixture(&mut geometry.interior, placement, style);
            }
        }
    }
    Some(geometry)
}

/// The inset envelope is driven by the upper floor cells, including the
/// clearance over the stair opening. The normal storey view owns the slab.
struct Mezzanine<'a> {
    floor: &'a FloorPlan,
    mask: HashSet<Point>,
    rise: f32,
    roof: Roof,
}

impl<'a> Mezzanine<'a> {
    fn new(building: EstateBuilding, floor: &'a FloorPlan, plan: &BuildingPlan) -> Option<Self> {
        let first = floor.cells.first()?.point;
        let (min, max) =
            floor
                .cells
                .iter()
                .map(|cell| cell.point)
                .fold((first, first), |(min, max), point| {
                    (
                        Point::new(min.x.min(point.x), min.y.min(point.y)),
                        Point::new(max.x.max(point.x), max.y.max(point.y)),
                    )
                });
        Some(Self {
            floor,
            mask: floor.cells.iter().map(|cell| cell.point).collect(),
            rise: storey_elevation(plan.kind, floor.level),
            roof: Roof::for_bounds(
                EstateBuildingKind::Warehouse,
                building.forward,
                (min, Point::new(max.x + 1, max.y + 1)),
                2.22,
                0.062,
            ),
        })
    }

    fn exterior(
        &self,
        exterior: &mut ExteriorLevels,
        base: Vec3,
        point: Point,
        building: EstateBuilding,
        skin: ShellSkin,
        lod: Lod,
    ) {
        let outer = exterior_faces(&self.mask, point);
        let at = base + Vec3::Y * self.rise;
        let upper = ShellSkin {
            height: self.roof.height,
            ..skin
        };
        self.roof
            .tile(exterior.at(2), point, at, outer, &upper, lod);
        for (side, exposed) in outer.into_iter().enumerate() {
            if exposed {
                let (dx, dy) = SIDES[side];
                let room = self.floor.cell(Point::new(point.x - dx, point.y - dy));
                upper.wall(exterior.at(1), at, (point, side), room, building, lod);
            }
        }
    }

    fn column(
        &self,
        batch: &mut Batch,
        grade: &FloorPlan,
        base: Vec3,
        point: Point,
        forward: [i32; 2],
        tint: Tint,
    ) {
        let (across, _) = axes(point, Point::new(0, 0), forward);
        if across.rem_euclid(5) == 0 && grade.cell(point) == Some(FloorCellKind::Wall) {
            // Place load-bearing steel at a real partition. Open warehouse
            // aisle cells retain their full walkable clearance. End the cap
            // below the walking surface so its top cannot flicker through it.
            let underside = self.rise - 0.04;
            batch.surface_box(
                base + Vec3::Y * (underside * 0.5),
                Vec3::new(0.24, underside, 0.24),
                tint,
                Surface::Concrete,
            );
            batch.surface_box(
                base + Vec3::Y * (underside - 0.11),
                Vec3::new(0.63, 0.22, 0.57),
                tint,
                Surface::Concrete,
            );
        }
    }
}

pub(super) fn mezzanine_support(
    mesh: &mut Batch,
    view: &StoreyView<'_>,
    origin: Vec3,
    footprint: &HashSet<Point>,
    building: EstateBuilding,
    open: [bool; 2],
    kit: &Kit,
) {
    let (Some(grade), Some(upper)) = (view.storeys.floor(0), view.storeys.floor(1)) else {
        return;
    };
    let Some(mezzanine) = Mezzanine::new(building, upper, view.building) else {
        return;
    };
    let skin = ShellSkin::new(building.kind, kit);
    let shutter = super::industry::ShedSkin::new(worldgen::IndustryKind::Warehouse, kit);
    let [personnel_open, dock_open] = open;
    for &point in &view.building.tiles {
        let base = ground(point) - origin + Vec3::Y * FLOOR;
        if mezzanine.mask.contains(&point) {
            mezzanine.column(mesh, grade, base, point, building.forward, skin.trim);
        }
        let outer = exterior_faces(footprint, point);
        if !outer.contains(&true) {
            continue;
        }
        tile_foundation(mesh, base, outer, skin.plinth);
        if point == building.id {
            let entry = Entry {
                base,
                facing: front(building.forward),
                exterior: true,
                wall: kit.style(Role::Wall),
                door: kit.style(Role::Door),
                open: personnel_open,
            };
            entry.draw_with_skin(mesh, skin.height, Lod::Mid, skin.entry);
            skin.entry_shelter(mesh, base, entry.facing, Lod::Mid);
        } else if building.loading_door == Some(point) {
            let side = front(building.forward);
            shutter.loading_door(mesh, base, side, skin.height, dock_open, Lod::Mid);
            skin.dock_header(mesh, base, side);
        } else {
            for (side, exposed) in outer.into_iter().enumerate() {
                if exposed {
                    let (dx, dy) = SIDES[side];
                    let room = grade.cell(Point::new(point.x - dx, point.y - dy));
                    skin.wall(mesh, base, (point, side), room, building, Lod::Mid);
                }
            }
        }
    }
}

struct Roof {
    kind: EstateBuildingKind,
    forward: [i32; 2],
    center: f32,
    half: f32,
    start: f32,
    height: f32,
    pitch: f32,
}

impl Roof {
    fn new(building: EstateBuilding, height: f32) -> Self {
        let pitch = if building.has_mezzanine() { 0.07 } else { 0.15 };
        Self::for_bounds(
            building.kind,
            building.forward,
            building.bounds(),
            height,
            pitch,
        )
    }

    fn for_bounds(
        kind: EstateBuildingKind,
        forward: [i32; 2],
        (min, max): (Point, Point),
        height: f32,
        pitch: f32,
    ) -> Self {
        let coords = |point| axes(point, Point::new(0, 0), forward);
        let (a, b) = coords(min);
        let (c, d) = coords(Point::new(max.x - 1, max.y - 1));
        Self {
            kind,
            forward,
            center: (a as f32 + c as f32) * 0.5,
            half: (a.abs_diff(c) + 1) as f32 * 0.5,
            start: b.min(d) as f32 - 0.5,
            height,
            pitch,
        }
    }

    fn tile(
        &self,
        batch: &mut Batch,
        point: Point,
        base: Vec3,
        exposed: [bool; 4],
        skin: &ShellSkin,
        lod: Lod,
    ) {
        let rotation = facing(self.forward);
        let (x, z) = axes(point, Point::new(0, 0), self.forward);
        let height_at = |dx: f32, dz: f32| {
            let rise = match self.kind {
                EstateBuildingKind::Warehouse => {
                    self.pitch * (self.half - (x as f32 + dx - self.center).abs())
                }
                EstateBuildingKind::Workshop => 0.023 * (z as f32 + dz - self.start),
                EstateBuildingKind::Office => 0.0,
            };
            self.height + 0.13 + rise
        };
        let at = |dx, dz| base + rotation * Vec3::new(dx, height_at(dx, dz), dz);
        let middle = if self.kind == EstateBuildingKind::Warehouse {
            (self.center - x as f32).clamp(-0.5, 0.5)
        } else {
            0.5
        };
        let tint = tone(skin.roof, if x.rem_euclid(3) == 0 { 1.04 } else { 0.99 });
        let front_side = front(self.forward);
        for (left, right) in [(-0.5, middle), (middle, 0.5)] {
            if left >= right {
                continue;
            }
            let corners = [
                at(left, -0.5),
                at(left, 0.5),
                at(right, 0.5),
                at(right, -0.5),
            ];
            batch.face(corners, tint);
            for (side, a, b, include) in [
                (0, 3, 0, true),
                (1, 2, 3, right == 0.5),
                (2, 1, 2, true),
                (3, 0, 1, left == -0.5),
            ] {
                if include && exposed[(side + front_side) % 4] {
                    let (a, b) = (corners[a], corners[b]);
                    let settled = |point: Vec3| Vec3::new(point.x, base.y + self.height, point.z);
                    batch.face([a, settled(a), settled(b), b], tone(skin.roof, 0.82));
                }
            }
        }
        if lod != Lod::Far
            && !exposed.contains(&true)
            && match self.kind {
                EstateBuildingKind::Warehouse => x.rem_euclid(13) == 3 && z.rem_euclid(10) == 6,
                EstateBuildingKind::Workshop => x.rem_euclid(8) == 2 && z.rem_euclid(7) == 3,
                EstateBuildingKind::Office => x.rem_euclid(6) == 4 && z.rem_euclid(9) == 4,
            }
        {
            batch.surface_oriented_box(
                at(0.0, 0.0) + Vec3::Y * 0.115,
                Vec3::new(0.65, 0.23, 0.69),
                rotation,
                skin.trim,
                Surface::Concrete,
            );
        }
    }
}

#[derive(Clone, Copy)]
struct ShellSkin {
    height: f32,
    wall: [f32; 3],
    plinth: Tint,
    trim: Tint,
    entry: Tint,
    glass: Tint,
    roof: Tint,
    floor: Tint,
    room: Tint,
    timber: Tint,
}

impl ShellSkin {
    fn new(kind: EstateBuildingKind, kit: &Kit) -> Self {
        let (height, wall, trim, door, roof, floor) = match kind {
            EstateBuildingKind::Warehouse => (
                3.65,
                [0.61, 0.65, 0.62],
                [0.39, 0.43, 0.40],
                [0.34, 0.45, 0.39],
                [0.46, 0.50, 0.47],
                [0.49, 0.49, 0.45],
            ),
            EstateBuildingKind::Workshop => (
                3.16,
                [0.48, 0.56, 0.57],
                [0.33, 0.39, 0.43],
                [0.63, 0.44, 0.29],
                [0.36, 0.41, 0.43],
                [0.56, 0.53, 0.49],
            ),
            EstateBuildingKind::Office => (
                2.82,
                [0.65, 0.53, 0.40],
                [0.75, 0.65, 0.53],
                [0.31, 0.37, 0.42],
                [0.48, 0.46, 0.42],
                [0.62, 0.54, 0.43],
            ),
        };
        let facade = kit.style(Role::Wall);
        let wood = kit.style(Role::Table);
        Self {
            height,
            wall: std::array::from_fn(|i| facade.color[i] * 0.20 + wall[i] * 0.80),
            plinth: mix_color(facade.accent, [0.41, 0.42, 0.39], 0.78),
            trim: mix_color(facade.accent, trim, 0.81),
            entry: mix_color(kit.style(Role::Door).color, door, 0.69),
            glass: mix_color(facade.color, [0.27, 0.42, 0.45], 0.85),
            roof: mix_color(kit.style(Role::Roof).color, roof, 0.81),
            floor: mix_color(kit.style(Role::Floor).color, floor, 0.76),
            room: mix_color(kit.style(Role::Floor).color, [0.52, 0.56, 0.51], 0.73),
            timber: mix_color(wood.color, [0.60, 0.43, 0.27], 0.65),
        }
    }

    fn wall(
        &self,
        batch: &mut Batch,
        base: Vec3,
        (point, side): (Point, usize),
        room: Option<FloorCellKind>,
        building: EstateBuilding,
        lod: Lod,
    ) {
        let face = FacadeFace {
            base,
            rotation: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
        };
        let axis = if side.is_multiple_of(2) {
            point.x
        } else {
            point.y
        };
        let street = side == front(building.forward);
        let blend = if axis.rem_euclid(3) == 0 { 1.03 } else { 0.98 };
        let finish = if building.kind == EstateBuildingKind::Office {
            super::Surface::StripBrick
        } else {
            super::Surface::Sheet
        };
        let wall = color(self.wall, blend);
        face.panel(
            batch,
            Vec3::new(0.0, 0.22, -0.508),
            Vec2::new(1.0, 0.44),
            self.plinth,
        );
        let can_glaze =
            matches!(room, Some(FloorCellKind::Room(kind)) if kind != RoomKind::Storage);
        let glass_height = match building.kind {
            EstateBuildingKind::Office if can_glaze && (street || axis.rem_euclid(3) == 0) => {
                Some((1.49, 0.89))
            }
            EstateBuildingKind::Workshop if can_glaze && axis.rem_euclid(2) == 0 => {
                Some((2.18, 0.48))
            }
            EstateBuildingKind::Warehouse
                if matches!(
                    room,
                    Some(FloorCellKind::Room(RoomKind::Staff | RoomKind::Service))
                ) && axis.rem_euclid(3) == 0 =>
            {
                Some((self.height * 0.62, 0.52))
            }
            _ => None,
        };
        if let Some((y, height)) = glass_height {
            let sash = if building.kind == EstateBuildingKind::Office {
                super::Sash::Shopfront
            } else {
                super::Sash::Steel
            };
            let opening = super::Opening::new(sash, 0.89, height, y);
            opening.wall(batch, &face, 0., self.height, wall, finish);
            opening.fit(batch, &face, point, lod, self.trim, self.glass);
        } else {
            face.wall_finish(batch, 0., self.height, wall, finish);
        }
        if glass_height.is_none() && lod != Lod::Far && building.kind != EstateBuildingKind::Office
        {
            for y in [0.82, 1.52, 2.71].into_iter().filter(|&y| y < self.height) {
                face.panel(
                    batch,
                    Vec3::new(0.0, y, -0.504),
                    Vec2::new(1.0, 0.029),
                    self.trim,
                );
            }
        }
        if street && let Some(dock) = building.loading_door {
            let (x, z) = axes(point, dock, building.forward);
            if x.abs() == 1 && z == 0 {
                self.dock_header(batch, base, side);
                face.panel(
                    batch,
                    Vec3::new(0.0, self.height * 0.43, -0.514),
                    Vec2::new(0.38, self.height * 0.67),
                    self.plinth,
                );
            }
        }
    }

    fn dock_header(&self, batch: &mut Batch, base: Vec3, side: usize) {
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
        batch.surface_oriented_box(
            base + rotation * Vec3::new(0.0, self.height - 0.22, -0.55),
            Vec3::new(1.0, 0.35, 0.18),
            rotation,
            self.trim,
            Surface::Concrete,
        );
    }

    fn entry_shelter(&self, batch: &mut Batch, base: Vec3, side: usize, lod: Lod) {
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
        batch.surface_oriented_box(
            base + rotation * Vec3::new(0.0, self.height - 0.08, -0.68),
            Vec3::new(0.98, 0.12, 0.38),
            rotation,
            self.trim,
            Surface::Concrete,
        );
        if lod == Lod::Near {
            batch.surface_oriented_box(
                base + rotation * Vec3::new(0.0, self.height - 0.22, -0.60),
                Vec3::new(0.24, 0.064, 0.12),
                rotation,
                color([0.82, 0.70, 0.46], 1.16),
                Surface::Concrete,
            );
        }
    }

    fn floor(&self, batch: &mut Batch, at: Vec3, point: Point, room: RoomKind, lod: Lod) {
        let tint = if matches!(room, RoomKind::Circulation | RoomKind::Storage) {
            self.room
        } else {
            self.floor
        };
        batch.horizontal(
            at,
            Vec2::ONE,
            tone(tint, 0.98 + 0.035 * unit(visual_sample(0x8312, point))),
        );
        if lod != Lod::Far && matches!(room, RoomKind::Staff | RoomKind::Service) {
            batch.horizontal(at + Vec3::Y * 0.004, Vec2::splat(0.984), tone(tint, 1.10));
        }
    }

    fn fixture(
        &self,
        batch: &mut Batch,
        placement: ModelPlacement,
        kind: EstateBuildingKind,
    ) -> bool {
        let mut box_part = |x, y, z, width, height, depth, tint| {
            batch.surface_oriented_box(
                placement.origin + placement.rotation * Vec3::new(x, y, z),
                Vec3::new(width, height, depth),
                placement.rotation,
                tint,
                Surface::Concrete,
            );
        };
        if kind != EstateBuildingKind::Office && placement.role == Role::Shelf {
            for x in [-0.38, 0.38] {
                for z in [-0.30, 0.30] {
                    box_part(x, 0.62, z, 0.072, 1.24, 0.066, self.trim);
                }
            }
            for y in [0.15, 0.58, 1.02] {
                box_part(0.0, y, 0.0, 0.83, 0.060, 0.65, self.trim);
                for x in [-0.19, 0.19] {
                    box_part(x, y + 0.15, 0.014, 0.34, 0.23, 0.52, self.timber);
                }
            }
            return true;
        }
        if !matches!(placement.role, Role::Counter | Role::Table) {
            return false;
        }
        let tabletop = if kind == EstateBuildingKind::Office {
            self.timber
        } else {
            self.trim
        };
        box_part(0.0, 0.75, 0.0, 0.88, 0.09, 0.67, tabletop);
        for x in [-0.35, 0.35] {
            for z in [-0.24, 0.24] {
                box_part(x, 0.35, z, 0.062, 0.70, 0.061, self.plinth);
            }
        }
        if kind == EstateBuildingKind::Office {
            box_part(0.09, 0.98, 0.14, 0.37, 0.33, 0.058, self.plinth);
            box_part(0.09, 0.97, 0.103, 0.31, 0.24, 0.023, self.glass);
            box_part(
                -0.19,
                0.813,
                -0.12,
                0.23,
                0.026,
                0.24,
                color([0.78, 0.74, 0.64], 1.08),
            );
        } else {
            box_part(-0.24, 0.89, -0.13, 0.23, 0.18, 0.16, self.plinth);
            box_part(0.20, 0.84, 0.12, 0.27, 0.096, 0.22, self.timber);
        }
        true
    }
}
