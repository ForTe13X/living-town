//! Street elevations, setback terraces and the current hotel's occupied floor.
use super::*;
use worldgen::{
    furnishing::lodging::{HotelLight, HotelLightKind, public_lights},
    hotel::{HotelSite, HotelSpace},
    regional::HOTEL_LIGHTING_REGION_GENERATOR_VERSION,
    storeys::{FloorEdgeKind, StoreyPosition},
};
#[path = "hotel/commercial.rs"]
mod commercial;
#[path = "hotel/lighting.rs"]
pub(super) mod lighting;
#[path = "hotel/lowrise.rs"]
pub(super) mod lowrise;
#[path = "hotel/perception.rs"]
pub(super) mod perception;
#[path = "hotel/service.rs"]
mod service;
#[path = "hotel/windows.rs"]
pub(super) mod windows;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HotelLayout {
    City(HotelSite),
    Hall(worldgen::hall_hotel::HallHotelSite),
}
impl HotelLayout {
    fn space_at(self, seed: u64, p: Point, level: i8) -> Option<HotelSpace> {
        match self {
            Self::City(s) => s.space_at(seed, p, level),
            Self::Hall(s) => s.space_at(seed, p, level).map(lowrise::finish),
        }
    }
    fn entrance(self) -> Point {
        match self {
            Self::City(s) => s.entrance,
            Self::Hall(s) => s.entrance,
        }
    }
    fn furnished(self) -> bool {
        match self {
            Self::City(s) => {
                s.version >= worldgen::regional::HOTEL_INTERIOR_REGION_GENERATOR_VERSION
            }
            Self::Hall(_) => true,
        }
    }
    pub(super) fn kitchen_station(self, p: Point) -> Option<worldgen::hotel::HotelKitchenStation> {
        match self {
            Self::City(s) => s.kitchen_station(p),
            Self::Hall(s) => s.kitchen_station(p),
        }
    }
}

fn suite(space: Option<HotelSpace>) -> Option<u8> {
    match space {
        Some(
            HotelSpace::Guest { index }
            | HotelSpace::Bath { index }
            | HotelSpace::Balcony { index },
        ) => Some(index),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HotelCutaway {
    sight: Option<perception::HallSight>,
    hall_room: Option<worldgen::hall_hotel::HallHotelSpace>,
    guest: Option<u8>,
    grade: Option<HotelSpace>,
    in_service: bool,
    eye: Point,
}

pub(super) fn fitted_service(
    world: &Sandbox,
    id: Point,
) -> Option<&worldgen::hotel::HotelServiceCorridor> {
    if world.generation_version()
        < worldgen::regional::HOTEL_SERVICE_CORRIDOR_REGION_GENERATOR_VERSION
    {
        return None;
    }
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region
        .hotel_building_at(id)
        .filter(|building| building.site.entrance == id)?
        .service_corridor()
}

pub(super) fn fitted_lights(
    world: &Sandbox,
    building: &BuildingPlan,
    level: i8,
) -> Vec<HotelLight> {
    if level != 0
        || building.kind != BuildingKind::Hotel
        || world.generation_version() < HOTEL_LIGHTING_REGION_GENERATOR_VERSION
    {
        return Vec::new();
    }
    public_lights(building, fitted_service(world, building.id))
}

pub(super) fn spawn_luminaires(
    world: &Sandbox,
    view: &StoreyView<'_>,
    assets: &ViewAssets,
    root: Entity,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
) {
    let Some((_, cutaway)) = view.hotel else {
        return;
    };
    let fitted = fitted_lights(world, view.building, view.level);
    if fitted.is_empty() {
        return;
    }
    let Some(floor) = view.storeys.floor(view.level) else {
        return;
    };
    let seen = super::interior_light::lit_cells(floor, world.player(), |point| {
        view.opened.contains(&StoreyPosition {
            point,
            level: view.level,
        })
    });
    let origin = ground(view.building.id);
    let mut bodies = Batch::default();
    let mut diffusers = Batch::default();
    for light in fitted {
        let (dx, dz) = SIDES[usize::from(light.facing)];
        // A service fixture disappears with the near wall during the cutaway.
        let wall = Point::new(light.tile.x + dx, light.tile.y + dz);
        let wall_retained = cutaway.keeps_service_wall(light.tile, wall);
        // Hide unanchored ceiling-hung Reception/Waiting pendants during room cutaway so globes
        // never float visually through sofas or tables; PointLight emitters stay active.
        if seen.contains(&light.tile) && light.kind == HotelLightKind::Service && wall_retained {
            lighting::fixture(
                &mut bodies,
                &mut diffusers,
                ground(light.tile) - origin + Vec3::Y * FLOOR,
                light.facing,
                light.kind,
            );
        }
    }
    if let Some(body) = bodies.spawn(commands, meshes, assets, root) {
        commands.entity(body).insert(bevy::light::NotShadowCaster);
    }
    if !diffusers.indices.is_empty() {
        commands.spawn((
            Mesh3d(meshes.add(diffusers.into_mesh())),
            MeshMaterial3d(assets.hotel_diffuser.clone()),
            bevy::light::NotShadowCaster,
            ChildOf(root),
        ));
    }
}

impl HotelCutaway {
    fn keeps_service_wall(self, inside: Point, outside: Point) -> bool {
        self.in_service
            && self.eye.x * (outside.x - inside.x) + self.eye.y * (outside.y - inside.y) < 0
    }

    pub(super) fn observed(self, site: HotelLayout, seed: u64, at: StoreyPosition) -> bool {
        let space = site.space_at(seed, at.point, at.level);
        match (self.sight, space) {
            (Some(sight), Some(room)) => sight.state(room).0,
            _ => suite(space).is_none_or(|room| Some(room) == self.guest),
        }
    }
    pub(crate) fn new(site: HotelLayout, world: &Sandbox, eye: Vec3) -> Self {
        let space = site.space_at(world.seed(), world.player(), world.player_level());
        let grade = ((world.player_level() == 0 || matches!(site, HotelLayout::Hall(_)))
            && site.furnished())
        .then_some(space)
        .flatten();
        Self {
            hall_room: match site {
                HotelLayout::Hall(s) => {
                    s.space_at(world.seed(), world.player(), world.player_level())
                }
                _ => None,
            },
            guest: suite(space),
            sight: match site {
                HotelLayout::Hall(h) => Some(perception::HallSight::at(world, h.entrance)),
                _ => None,
            },
            grade,
            in_service: world.player_level() == 0
                && fitted_service(world, site.entrance())
                    .is_some_and(|corridor| corridor.contains(world.player())),
            eye: if grade.is_some() {
                Point::new(eye.x.signum() as i32, eye.z.signum() as i32)
            } else {
                Point::new(0, 0)
            },
        }
    }
}

struct Finishes {
    stone: Tint,
    brick: Tint,
    glass: Tint,
    frame: Tint,
    cloth: Tint,
    brass: Tint,
    carpet: Tint,
    tile: Tint,
    wood: Tint,
    porcelain: Tint,
}
impl Finishes {
    fn new(kit: &Kit) -> Self {
        let wall = kit.style(Role::Wall);
        let doors = kit.style(Role::Door);
        let floor = kit.style(Role::Floor);
        Self {
            stone: mix_color(wall.accent, [0.77, 0.72, 0.60], 0.64),
            brick: mix_color(wall.color, [0.52, 0.36, 0.29], 0.58),
            glass: mix_color(kit.style(Role::Roof).accent, [0.31, 0.51, 0.54], 0.67),
            frame: mix_color(doors.color, [0.16, 0.23, 0.23], 0.72),
            cloth: mix_color(doors.accent, [0.20, 0.42, 0.36], 0.47),
            brass: color([0.79, 0.63, 0.35], 1.0),
            carpet: mix_color(floor.color, [0.36, 0.43, 0.43], 0.49),
            tile: mix_color(floor.accent, [0.73, 0.73, 0.65], 0.66),
            wood: mix_color(doors.color, [0.47, 0.30, 0.19], 0.65),
            porcelain: color([0.90, 0.88, 0.76], 1.0),
        }
    }
}
fn outdoor(space: Option<HotelSpace>) -> bool {
    matches!(
        space,
        Some(HotelSpace::Balcony { .. } | HotelSpace::Terrace)
    )
}
fn railing(m: &mut Batch, face: &FacadeFace, p: &Finishes) {
    block(m, face, [0., 0.14, -0.47], [1., 0.28, 0.10], p.stone);
    for x in [-0.34, 0., 0.34] {
        block(m, face, [x, 0.56, -0.46], [0.04, 0.67, 0.046], p.frame);
    }
    block(m, face, [0., 0.91, -0.46], [1., 0.07, 0.085], p.brass);
}
fn shade(t: Tint, f: f32) -> Tint {
    [t[0] * f, t[1] * f, t[2] * f, t[3]]
}

fn face_at(p: Point, outside: Point, origin: Vec3, y: f32) -> FacadeFace {
    let d = ground(outside) - ground(p);
    FacadeFace {
        base: ground(p) - origin + Vec3::Y * y,
        rotation: Quat::from_rotation_y((-d.x).atan2(-d.z)),
    }
}
fn block(m: &mut Batch, face: &FacadeFace, c: [f32; 3], size: [f32; 3], paint: Tint) {
    m.surface_oriented_box(
        face.base + face.rotation * Vec3::from_array(c),
        Vec3::from_array(size),
        face.rotation,
        paint,
        Surface::Concrete,
    );
}

pub(super) fn shell(
    plan: &BuildingPlan,
    site: HotelSite,
    world: &Sandbox,
    coord: ChunkCoord,
    kit: &Kit,
    lod: Lod,
) -> BuildingGeometry {
    let mut result = BuildingGeometry {
        exterior: ExteriorLevels::new(plan.storeys),
        ..default()
    };
    let Some(stack) = &plan.resolved_storeys else {
        return result;
    };
    let palette = Finishes::new(kit);
    let origin = ground(coord.origin());
    for floor in &stack.floors {
        let level = floor.level;
        let Some(raised) = level.checked_add(1).and_then(|v| u8::try_from(v).ok()) else {
            continue;
        };
        let y = storey_elevation(plan.kind, level) + FLOOR;
        let high = storey_elevation(plan.kind, level + 1) + FLOOR;
        let h = high - y;
        let above = stack.floor(level + 1);
        for edge in &floor.edges {
            let (p, q) = match (floor.cell(edge.a), floor.cell(edge.b)) {
                (Some(_), None) => (edge.a, edge.b),
                (None, Some(_)) => (edge.b, edge.a),
                (Some(_), Some(_)) => {
                    if edge.a.chunk() != coord && edge.b.chunk() != coord {
                        continue;
                    }
                    let a = outdoor(site.space_at(world.seed(), edge.a, level));
                    let b = outdoor(site.space_at(world.seed(), edge.b, level));
                    match (a, b) {
                        (false, true) => (edge.a, edge.b),
                        (true, false) => (edge.b, edge.a),
                        _ => continue,
                    }
                }
                _ => continue,
            };
            if p.chunk() != coord {
                continue;
            }
            let face = face_at(p, q, origin, y);
            let current = result.exterior.at(level as u8);
            let door = matches!(edge.kind, FloorEdgeKind::Door { .. });
            let window = edge.kind == FloorEdgeKind::Window;
            let space = site.space_at(world.seed(), p, level);
            if outdoor(space) {
                railing(current, &face, &palette);
                continue;
            }
            let near = lod != Lod::Far;
            let pier = (p.x + p.y).rem_euclid(4) == 0;
            let paint = if level < 2 || pier {
                palette.stone
            } else {
                palette.brick
            };
            let finish = if level < 2 || pier {
                Surface::Concrete
            } else {
                Surface::StripBrick
            };
            if !door && !window {
                face.wall_finish(current, 0., h, paint, finish);
            }
            if window {
                let opening = hotel_window(h, space, level);
                opening.wall(current, &face, 0., h, paint, finish);
                opening.fit(current, &face, p, lod, palette.frame, palette.glass);
            } else if door {
                entrance(
                    current,
                    &face,
                    &palette,
                    world.door_open_at(StoreyPosition { point: p, level }),
                    h,
                );
                if level == 0 && p == site.entrance {
                    marquee(current, &face, &palette);
                }
            } else if level == 0 && near {
                for band in [0.24, 0.49, 0.74] {
                    face.panel(
                        current,
                        Vec3::new(0., band, -0.503),
                        Vec2::new(1., 0.025),
                        shade(paint, 0.76),
                    );
                }
            }
            if level == 0 || level == 2 || level == 4 || level == 6 {
                block(
                    current,
                    &face,
                    [0., h - 0.09, -0.52],
                    [1., 0.17, 0.12],
                    shade(palette.stone, 0.93),
                );
            }
            // The transfer floor is a mezzanine. Glaze the double-height ground
            // frontage beneath an overlapping upper guest plate.
            if level == 0
                && above.is_some_and(|f| f.cell(p).is_none())
                && stack
                    .floor(2)
                    .is_some_and(|f| f.cell(p).is_some() && f.cell(q).is_none())
            {
                let loft = face_at(p, q, origin, high);
                let m = result.exterior.at(1);
                if window || door {
                    let opening = hotel_window(2.9, Some(HotelSpace::Lobby), 1);
                    opening.wall(m, &loft, 0., 2.9, palette.stone, Surface::Concrete);
                    opening.fit(m, &loft, p, lod, palette.frame, palette.glass);
                } else {
                    loft.wall(m, 0., 2.9, palette.stone);
                }
            }
        }
        for cell in floor.cells.iter().filter(|c| c.point.chunk() == coord) {
            let p = cell.point;
            if outdoor(site.space_at(world.seed(), p, level)) {
                result.exterior.at(level as u8).horizontal(
                    ground(p) - origin + Vec3::Y * y,
                    Vec2::ONE,
                    shade(palette.tile, 0.84),
                );
                continue;
            }
            if above.is_some_and(|f| f.cell(p).is_some())
                || (level == 0 && stack.floor(2).is_some_and(|f| f.cell(p).is_some()))
            {
                continue;
            }
            let roof = result.exterior.at(raised);
            let base = ground(p) - origin + Vec3::Y * high;
            roof.horizontal(
                base,
                Vec2::ONE,
                shade(
                    palette.stone,
                    if (p.x + p.y).rem_euclid(5) == 0 {
                        0.75
                    } else {
                        0.80
                    },
                ),
            );
            for (dx, dy) in SIDES {
                let q = Point::new(p.x + dx, p.y + dy);
                if floor.cell(q).is_some() {
                    continue;
                }
                let face = face_at(p, q, origin, high);
                block(
                    roof,
                    &face,
                    [0., 0.13, -0.43],
                    [1., 0.26, 0.14],
                    palette.stone,
                );
                let rail = if above.is_some() { 0.73 } else { 0.41 };
                block(
                    roof,
                    &face,
                    [0., rail, -0.43],
                    [1., 0.07, 0.105],
                    palette.frame,
                );
                if lod != Lod::Far {
                    block(
                        roof,
                        &face,
                        [0.41, rail / 2., -0.43],
                        [0.055, rail, 0.06],
                        palette.frame,
                    );
                }
            }
        }
    }
    result
}

fn hotel_window(h: f32, space: Option<HotelSpace>, level: i8) -> Opening {
    let service = matches!(
        space,
        Some(
            HotelSpace::Bath { .. } | HotelSpace::Kitchen | HotelSpace::Storage | HotelSpace::Staff
        )
    );
    let (w, high, sill) = if service {
        (0.58, 0.76, 1.39)
    } else if level < 2 {
        (0.93, h * 0.66, 0.54)
    } else {
        (0.83, 1.52, 0.66)
    };
    let sash = if service {
        Sash::Privacy
    } else if level < 2 {
        Sash::Shopfront
    } else {
        Sash::DoubleHung
    };
    Opening::new(sash, w, high, sill + high * 0.5)
}
fn entrance(m: &mut Batch, f: &FacadeFace, p: &Finishes, open: bool, h: f32) {
    block(
        m,
        f,
        [0., (h + 2.42) / 2., -0.49],
        [1., h - 2.42, 0.14],
        p.stone,
    );
    for x in [-0.46, 0.46] {
        block(m, f, [x, 1.21, -0.49], [0.08, 2.42, 0.12], p.frame);
    }
    let rot = f.rotation * Quat::from_rotation_y(if open { FRAC_PI_2 } else { 0. });
    let hinge = f.base + f.rotation * Vec3::new(-0.41, 0., -0.50);
    for (c, s, t) in [
        ([0.405, 1.19, 0.], [0.81, 2.38, 0.055], p.frame),
        ([0.405, 1.41, -0.034], [0.68, 1.66, 0.03], p.glass),
        ([0.71, 1.07, -0.074], [0.039, 0.45, 0.042], p.brass),
    ] {
        m.surface_oriented_box(
            hinge + rot * Vec3::from_array(c),
            Vec3::from_array(s),
            rot,
            t,
            Surface::Concrete,
        );
    }
}
fn marquee(m: &mut Batch, f: &FacadeFace, p: &Finishes) {
    block(m, f, [0., 2.72, -1.60], [5.10, 0.23, 2.50], p.cloth);
    block(m, f, [0., 2.76, -2.81], [5.16, 0.46, 0.14], p.frame);
    block(m, f, [0., 2.54, -2.89], [5.10, 0.045, 0.045], p.brass);
    for x in [-2.15, 2.15] {
        block(m, f, [x, 1.31, -2.60], [0.16, 2.62, 0.16], p.frame);
        block(m, f, [x, 0.23, -2.60], [0.25, 0.46, 0.25], p.stone);
    }
    // Five lettering glyphs are part of the physical canopy mesh at the entrance.
    let letters = [
        [5, 5, 7, 5, 5],
        [7, 5, 5, 5, 7],
        [7, 2, 2, 2, 2],
        [7, 4, 6, 4, 7],
        [4, 4, 4, 4, 7],
    ];
    for (i, g) in letters.iter().enumerate() {
        for (row, mask) in g.iter().enumerate() {
            for col in 0..3 {
                if mask & (4 >> col) != 0 {
                    block(
                        m,
                        f,
                        [
                            (i as f32 - 2.) * 0.45 + (col as f32 - 1.) * 0.087,
                            2.78 + (2. - row as f32) * 0.070,
                            -2.905,
                        ],
                        [0.088, 0.072, 0.028],
                        p.brass,
                    );
                }
            }
        }
    }
}

/// Reveal the occupied guest suite and its bathroom together. The other guest
/// suites keep neutral ceiling panels when viewed from the common gallery.
pub(super) fn interior(
    (m, models, imports, finishes): (
        &mut Batch,
        &mut Vec<ModelPlacement>,
        &mut Vec<ImportedFixture>,
        &mut surfaces::SurfaceBatches,
    ),
    site: HotelLayout,
    floor: &FloorPlan,
    cutaway: HotelCutaway,
    view: &StoreyView,
    furnishings: super::Furnishings,
    laundry: Option<&worldgen::hall_hotel::LaundryPlan>,
) {
    let kit = furnishings.kit;
    let guest = cutaway.guest;
    let room_light = |s| match (cutaway.sight, s) {
        (Some(sight), Some(room)) => sight.state(room),
        _ => {
            let known = suite(s).is_none_or(|r| Some(r) == guest);
            (known, known)
        }
    };
    let p = Finishes::new(kit);
    let y = FLOOR + storey_elevation(view.building.kind, floor.level) + 0.018;
    let origin = ground(view.building.id);
    let service = furnishings
        .dressing
        .and_then(|binding| binding.service_corridor)
        .filter(|_| floor.level == 0);
    let space_at = |point| site.space_at(view.seed, point, floor.level);
    let fitted_suite = guest.is_some()
        && furnishings.live
        && worldgen::furnishing::lodging::guest_rooms(view.building, floor.level)
            .iter()
            .filter_map(|room| room.beds.first())
            .any(|bed| suite(space_at(bed.head)) == guest);
    for cell in &floor.cells {
        if cell.kind == FloorCellKind::Opening {
            continue;
        }
        let at = cell.point;
        let space = space_at(at);
        let (visible, known) = room_light(space);
        let hidden = !known;
        let tint = if hidden {
            if cutaway.sight.is_some() {
                shade(p.frame, 0.22)
            } else {
                shade(p.stone, 0.75)
            }
        } else {
            match space {
                Some(HotelSpace::Lobby | HotelSpace::Dining) => shade(
                    p.tile,
                    if (at.x + at.y).rem_euclid(2) == 0 {
                        1.0
                    } else {
                        0.89
                    },
                ),
                Some(HotelSpace::Bath { .. } | HotelSpace::Kitchen) => shade(
                    p.porcelain,
                    if (at.x + at.y).rem_euclid(2) == 0 {
                        0.96
                    } else {
                        0.88
                    },
                ),
                Some(HotelSpace::Bar | HotelSpace::Lounge) => shade(p.wood, 0.92),
                Some(HotelSpace::Guest { index }) => {
                    shade(p.carpet, 0.91 + f32::from(index % 4) * 0.046)
                }
                Some(HotelSpace::Hall | HotelSpace::Transfer) => shade(p.cloth, 0.90),
                _ => shade(p.tile, 0.73),
            }
        };
        let base = ground(at) - origin + Vec3::Y * y;
        m.horizontal(
            base + Vec3::Y * (if hidden { 0.56 } else { 0. }),
            Vec2::ONE,
            if !visible && known {
                shade(tint, 0.50)
            } else {
                tint
            },
        );
        if visible
            && laundry.is_some_and(|fit| {
                fit.contains(StoreyPosition {
                    point: at,
                    level: floor.level,
                })
            })
        {
            super::laundry::finish_floor(finishes, base, at);
        }
        if !hidden
            && matches!(
                space,
                Some(HotelSpace::Lobby | HotelSpace::Hall | HotelSpace::Transfer)
            )
        {
            for (dx, dy) in SIDES {
                let q = Point::new(at.x + dx, at.y + dy);
                if space_at(q) == space {
                    continue;
                }
                let out = Vec3::new(dx as f32, 0., dy as f32);
                m.horizontal(
                    base + out * 0.34 + Vec3::Y * 0.005,
                    Vec2::new(
                        if dx == 0 { 1.0 } else { 0.052 },
                        if dy == 0 { 1.0 } else { 0.052 },
                    ),
                    shade(p.brass, 0.92),
                );
            }
        }
    }
    for edge in &floor.edges {
        let (a, b) = if floor.cell(edge.a).is_some() {
            (edge.a, edge.b)
        } else {
            (edge.b, edge.a)
        };
        let sa = space_at(a);
        let sb = space_at(b);
        let concealed = |s| !room_light(s).1;
        if concealed(sa) && concealed(sb) {
            continue;
        }
        let face = face_at(a, b, origin, y);
        let grade_room = cutaway.grade;
        let across = (b.x - a.x) * cutaway.eye.x + (b.y - a.y) * cutaway.eye.y;
        let rear = if let HotelLayout::Hall(s) = site {
            let ra = s.space_at(view.seed, a, floor.level);
            let rb = s.space_at(view.seed, b, floor.level);
            cutaway.hall_room.is_some()
                && ra != rb
                && ((cutaway.hall_room == ra && across < 0)
                    || (cutaway.hall_room == rb && across > 0))
        } else {
            grade_room.is_some()
                && sa != sb
                && ((grade_room == sa && across < 0) || (grade_room == sb && across > 0))
        };
        if floor.cell(b).is_none() && outdoor(sa) {
            railing(m, &face, &p);
            continue;
        }
        if let FloorEdgeKind::Door { anchor } = edge.kind {
            let opened = view.opened.contains(&StoreyPosition {
                point: anchor,
                level: floor.level,
            });
            let gate = matches!(
                (sa, sb),
                (
                    Some(HotelSpace::Stairwell),
                    Some(HotelSpace::Hall | HotelSpace::Transfer | HotelSpace::Lobby)
                ) | (
                    Some(HotelSpace::Hall | HotelSpace::Transfer | HotelSpace::Lobby),
                    Some(HotelSpace::Stairwell)
                )
            );
            let finish = if gate { p.frame } else { p.wood };
            if service.is_some_and(|corridor| anchor == corridor.rear_door) {
                service::staff_portal(m, &face);
            } else if grade_room.is_some() {
                commercial::portal(m, &face, sa, sb, &p);
            }
            if floor.level == 0 && anchor == site.entrance() {
                for x in [-0.465, 0.465] {
                    block(m, &face, [x, 0.75, -0.50], [0.07, 1.50, 0.12], p.frame);
                }
            } else {
                for x in [-0.47, 0.47] {
                    block(m, &face, [x, 0.71, -0.50], [0.062, 1.42, 0.10], finish);
                }
                block(m, &face, [0., 1.40, -0.50], [1.0, 0.065, 0.10], finish);
            }
            let hinge = face.base + face.rotation * Vec3::new(-0.42, 0., -0.50);
            let rot = face.rotation * Quat::from_rotation_y(if opened { FRAC_PI_2 } else { 0. });
            let panel = |m: &mut Batch, center: Vec3, size: Vec3, tint| {
                m.surface_oriented_box(hinge + rot * center, size, rot, tint, Surface::Concrete)
            };
            panel(
                m,
                Vec3::new(0.415, 0.67, 0.),
                Vec3::new(0.83, 1.34, 0.055),
                if gate { p.cloth } else { p.wood },
            );
            if gate {
                panel(
                    m,
                    Vec3::new(0.42, 0.92, -0.039),
                    Vec3::new(0.23, 0.36, 0.023),
                    p.glass,
                );
            }
            panel(
                m,
                Vec3::new(0.71, 0.61, -0.050),
                Vec3::new(0.115, 0.035, 0.052),
                p.brass,
            );
        } else {
            if let Some(corridor) = service.filter(|c| c.partitions.contains(edge)) {
                let (inside, outside) = if corridor.contains(a) { (a, b) } else { (b, a) };
                service::wall(m, &face, cutaway.keeps_service_wall(inside, outside));
                continue;
            }
            let fitted_wall = fitted_suite
                && matches!(
                    grade_room,
                    Some(HotelSpace::Guest { .. } | HotelSpace::Bath { .. })
                );
            if !fitted_wall
                && matches!(site, HotelLayout::Hall(_))
                && edge.kind == FloorEdgeKind::Window
                && floor.cell(b).is_none()
                && !concealed(sa)
            {
                windows::frame(m, &face, rear, &p);
                continue;
            }
            if rear && !fitted_wall {
                commercial::wall(
                    m,
                    &face,
                    grade_room,
                    edge.kind,
                    (a.x + a.y).rem_euclid(5) == 0,
                    &p,
                );
                continue;
            }
            let height = if concealed(sa) || concealed(sb) {
                0.62
            } else if floor.cell(b).is_none() {
                0.44
            } else {
                0.36
            };
            block(
                m,
                &face,
                [0., height / 2., -0.50],
                [1., height, 0.10],
                p.stone,
            );
            block(
                m,
                &face,
                [0., height + 0.015, -0.50],
                [1., 0.035, 0.12],
                if edge.kind == FloorEdgeKind::Window {
                    p.frame
                } else {
                    shade(p.wood, 0.93)
                },
            );
        }
    }
    for slot in &floor.props {
        let space = space_at(slot.point);
        if !room_light(space).1 {
            continue;
        }
        if let Some(station) = laundry.and_then(|fit| {
            fit.fixture_at(StoreyPosition {
                point: slot.point,
                level: floor.level,
            })
        }) {
            if room_light(space).0 {
                imports.push(super::laundry::placement(station, origin, y));
            }
            continue;
        }
        if furnishings.place(
            m,
            models,
            floor.cell(slot.point),
            slot,
            ground(slot.point) - origin + Vec3::Y * y,
        ) {
            continue;
        }
        let commercial_grade =
            (floor.level == 0 || matches!(site, HotelLayout::Hall(_))) && site.furnished();
        let f = FacadeFace {
            base: ground(slot.point) - origin + Vec3::Y * y,
            rotation: Quat::from_rotation_y(
                (if commercial_grade {
                    std::f32::consts::PI
                } else {
                    0.
                }) - FRAC_PI_2 * f32::from(slot.facing),
            ),
        };
        if matches!(site, HotelLayout::Hall(_))
            && matches!(space, Some(HotelSpace::Bath { .. }))
            && slot.role == worldgen::PropRole::Counter
            && floor
                .props
                .iter()
                .find(|other| other.role == slot.role && space_at(other.point) == space)
                .is_some_and(|first| first.point != slot.point)
        {
            lowrise::water_closet(m, &f, &p);
            continue;
        }
        if let HotelLayout::Hall(h) = site
            && lowrise::fixture(
                m,
                &f,
                h.space_at(view.seed, slot.point, floor.level),
                slot.role,
                &p,
            )
        {
            continue;
        }
        if commercial_grade && commercial::furnish(m, &f, space, slot, site, &p) {
            continue;
        }
        furniture(m, &f, space, slot.role, &p);
    }
}
fn furniture(
    m: &mut Batch,
    f: &FacadeFace,
    space: Option<HotelSpace>,
    role: worldgen::PropRole,
    p: &Finishes,
) {
    use worldgen::PropRole::*;
    let item = |mesh: &mut Batch, c, s, t| block(mesh, f, c, s, t);
    match (role, space) {
        (
            BedFoot | MachineFrame | TextileMachine | WoodMachine | FoodMachine | MetalMachine
            | DepositBox | CinemaScreen | FilmProjector | PottedFicus | LitterBin,
            _,
        ) => {}
        (Cot, _) => {
            let quilt = shade(
                p.cloth,
                0.82 + f32::from(suite(space).unwrap_or(0) % 4) * 0.10,
            );
            item(m, [0., 0.24, 0.], [0.87, 0.46, 0.96], p.wood);
            item(m, [0., 0.50, 0.], [0.91, 0.16, 0.98], p.porcelain);
            item(m, [0., 0.60, 0.13], [0.92, 0.061, 0.66], quilt);
            item(m, [0., 0.637, 0.32], [0.92, 0.015, 0.12], p.brass);
            item(m, [0., 0.63, -0.31], [0.65, 0.12, 0.24], p.porcelain);
            item(m, [0., 0.55, -0.47], [0.92, 1.01, 0.067], p.wood);
        }
        (Counter, Some(HotelSpace::Bath { .. })) => {
            item(m, [0., 0.37, 0.], [0.80, 0.74, 0.56], p.wood);
            item(m, [0., 0.79, 0.], [0.88, 0.11, 0.64], p.porcelain);
            item(m, [0., 0.848, 0.03], [0.55, 0.015, 0.38], p.glass);
            item(m, [0., 0.956, -0.19], [0.045, 0.22, 0.045], p.brass);
            item(m, [0., 1.32, -0.28], [0.66, 0.49, 0.045], p.glass);
        }
        (Counter, Some(HotelSpace::Lobby | HotelSpace::Bar)) => {
            let reception = space == Some(HotelSpace::Lobby);
            item(m, [0., 0.52, 0.], [0.95, 1.04, 0.70], p.wood);
            item(
                m,
                [0., 1.075, 0.],
                [0.99, 0.095, 0.80],
                if reception { p.stone } else { p.frame },
            );
            item(m, [0., 0.83, 0.357], [0.88, 0.040, 0.020], p.brass);
            item(m, [0.12, 1.14, 0.14], [0.29, 0.026, 0.18], p.porcelain);
            if reception {
                item(m, [-0.22, 1.25, -0.10], [0.32, 0.24, 0.046], p.frame);
            } else {
                for x in [-0.29, -0.10, 0.12] {
                    item(m, [x, 1.22, -0.22], [0.072, 0.20, 0.072], p.glass);
                }
            }
        }
        (Table, _) => {
            item(m, [0., 0.34, 0.], [0.14, 0.68, 0.14], p.frame);
            item(m, [0., 0.71, 0.], [0.88, 0.085, 0.70], p.wood);
            if space == Some(HotelSpace::Dining) {
                for x in [-0.23, 0.23] {
                    item(m, [x, 0.761, 0.04], [0.22, 0.018, 0.20], p.porcelain);
                }
            }
        }
        (Chair, _) => {
            item(m, [0., 0.20, 0.], [0.45, 0.39, 0.41], p.wood);
            item(m, [0., 0.44, 0.], [0.61, 0.14, 0.54], p.cloth);
            item(m, [0., 0.65, -0.23], [0.62, 0.45, 0.10], p.cloth);
        }
        (Shelf, _) => {
            item(m, [0., 0.67, -0.23], [0.86, 1.33, 0.075], p.wood);
            for y in [0.12, 0.55, 0.99, 1.36] {
                item(m, [0., y, 0.], [0.87, 0.062, 0.52], p.wood);
            }
            for x in [-0.25, -0.04, 0.22] {
                item(
                    m,
                    [x, 0.71, 0.12],
                    [0.12, 0.26, 0.14],
                    if x > 0. { p.cloth } else { p.brass },
                );
            }
        }
        (Counter, _) => {
            item(m, [0., 0.42, 0.], [0.92, 0.84, 0.65], p.frame);
            item(m, [0., 0.87, 0.], [0.97, 0.08, 0.72], p.tile);
        }
        (Lamp, _) => {
            item(m, [0., 0.45, 0.], [0.055, 0.91, 0.055], p.brass);
            item(m, [0., 1.02, 0.], [0.36, 0.26, 0.35], p.porcelain);
            item(m, [0., 0.045, 0.], [0.29, 0.08, 0.28], p.frame);
        }
    }
}
