//! Separate guest cutaways inside one regional building. Each conventional
//! four-metre frontage is assembled from the simulation's own threshold and windows.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    motel::{MotelGuest, MotelPaving, MotelSite, MotelSpace},
    regional::MotelBuilding,
    storeys::FloorEdgeKind,
};
#[path = "motel/gallery.rs"]
mod gallery;
#[path = "motel/guest_doors.rs"]
mod guest_doors;

pub(super) fn within_chunk(world: &Sandbox, c: ChunkCoord) -> Vec<&MotelBuilding> {
    let WorldSource::Region(region) = world.worldgen() else {
        return Vec::new();
    };
    let p = c.origin();
    region
        .motels()
        .iter()
        .filter(|m| {
            let (a, b) = m.parcel_bounds();
            a.x < p.x + CHUNK_SIZE && a.y < p.y + CHUNK_SIZE && b.x > p.x && b.y > p.y
        })
        .collect()
}

fn owner(site: &MotelSite, rooms: &[MotelGuest], space: MotelSpace) -> Point {
    match space {
        MotelSpace::Guest { row, index } | MotelSpace::Bath { row, index } => {
            rooms[if row == 0 {
                0
            } else {
                usize::from(site.front_bays)
            } + usize::from(index)]
            .entrance
        }
        _ => site.entrance,
    }
}

pub(crate) fn active_section(world: &Sandbox) -> Option<Point> {
    if world.player_level() == 1
        && let WorldSource::Region(r) = world.worldgen()
        && let Some(g) = r
            .motel_building_on(world.player(), 1)
            .and_then(|b| b.gallery())
    {
        // Grade cutaways are keyed by grade doors. The exterior landing is a distinct key.
        return Some(g.stairs[0].upper.point);
    }
    section_at(world, world.player())
}

pub(super) fn section_at(world: &Sandbox, at: Point) -> Option<Point> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let parcel = region.motel_building_on(at, world.player_level())?;
    let site = &parcel.site;
    match world.player_level() {
        1 => Some(gallery::section(parcel.gallery()?, at)),
        0 => site
            .space_at(world.seed(), at)
            .map(|s| owner(site, &site.guest_rooms(world.seed()), s))
            .or_else(|| Some(parcel.gallery()?.stairs[0].upper.point)),
        _ => None,
    }
}

pub(super) fn paving(
    ground_mesh: &mut Batch,
    decor: &mut Batch,
    sites: &[&MotelBuilding],
    p: Point,
    origin: Point,
    kit: &Kit,
) -> bool {
    let Some((parcel, kind)) = sites.iter().find_map(|m| m.paving_at(p).map(|v| (*m, v))) else {
        return false;
    };
    let site = &parcel.site;
    let base = ground(p) - ground(origin);
    let inward = ground(site.inward);
    let (_, depth) = coordinates(site, p);
    let pavement = kit.style(Role::Road);
    let tint = match kind {
        MotelPaving::Forecourt => mix_color(pavement.color, [0.37, 0.37, 0.35], 0.40),
        MotelPaving::Walkway => mix_color(pavement.accent, [0.72, 0.68, 0.60], 0.72),
        MotelPaving::ServiceYard => mix_color(pavement.color, [0.46, 0.44, 0.38], 0.55),
    };
    ground_mesh.horizontal(base + Vec3::Y * 0.061, Vec2::ONE, tint);
    let turn = rotation(-inward);
    if kind == MotelPaving::Forecourt {
        let side = Vec3::new(inward.z.abs(), 0., inward.x.abs());
        for (a, b) in parcel.parking_bays() {
            if !(a.x..b.x).contains(&p.x) || !(a.y..b.y).contains(&p.y) {
                continue;
            }
            for sign in [-1.0, 1.0] {
                let nx = p.x + (side.x * sign) as i32;
                let ny = p.y + (side.z * sign) as i32;
                if !(a.x..b.x).contains(&nx) || !(a.y..b.y).contains(&ny) {
                    decor.surface_oriented_box(
                        base + side * sign * 0.465 + Vec3::Y * 0.070,
                        Vec3::new(0.058, 0.008, 0.98),
                        turn,
                        color([0.86, 0.82, 0.65], 1.0),
                        Surface::Concrete,
                    );
                }
            }
            break;
        }
    } else if kind == MotelPaving::Walkway && (depth == -1 || depth == 18) {
        let out = if depth < 0 { -inward } else { inward };
        decor.surface_oriented_box(
            base + out * 0.47 + Vec3::Y * 0.075,
            Vec3::new(0.99, 0.03, 0.054),
            turn,
            color([0.76, 0.72, 0.62], 1.0),
            Surface::Concrete,
        );
    }
    true
}

fn coordinates(site: &MotelSite, p: Point) -> (i32, i32) {
    let d = Point::new(p.x - site.entrance.x, p.y - site.entrance.y);
    (
        d.x * site.inward.y.abs() + d.y * site.inward.x.abs(),
        d.x * site.inward.x + d.y * site.inward.y,
    )
}

fn rotation(out: Vec3) -> Quat {
    Quat::from_rotation_y((-out.x).atan2(-out.z))
}
const HEIGHT: f32 = 2.63;
fn shade(t: Tint, f: f32) -> Tint {
    [t[0] * f, t[1] * f, t[2] * f, 1.0]
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    root: Entity,
    world: &Sandbox,
    m: &MotelBuilding,
    coord: ChunkCoord,
    lod: Lod,
    active: Option<Point>,
) {
    let site = &m.site;
    let plan = m.plan();
    let furnishings = assets.furnishings(world, plan);
    let floor = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
    let seed = world.seed();
    let rooms = site.guest_rooms(seed);
    let mut sections = BTreeMap::<Point, BuildingGeometry>::new();
    let fitted = !worldgen::furnishing::lodging::guest_rooms(plan, 0).is_empty();
    let mut shell_tiles = BTreeMap::<Point, Vec<Point>>::new();
    let origin = ground(coord.origin());
    let kit = &assets.kit;
    let facade = mix_color(kit.style(Role::Wall).color, [0.79, 0.73, 0.60], 0.57);
    let accent = mix_color(kit.style(Role::Door).color, [0.20, 0.49, 0.44], 0.56);
    let dark = mix_color(kit.style(Role::Roof).color, [0.20, 0.25, 0.27], 0.64);
    for cell in floor.cells.iter().filter(|c| c.point.chunk() == coord) {
        let p = cell.point;
        let Some(space) = site.space_at(seed, p) else {
            continue;
        };
        let raised = m.gallery().is_some_and(|g| g.room_at(p).is_some());
        let key = owner(site, &rooms, space);
        if fitted {
            shell_tiles.entry(key).or_default().push(p);
        }
        let section = sections.entry(key).or_default();
        let base = ground(p) - origin;
        let (_, depth) = coordinates(site, p);
        let height = |v: f32| {
            if raised {
                storey_elevation(BuildingKind::Motel, 1) - 0.02
            } else {
                HEIGHT + 0.1 + v.min(17.0 - v).max(-0.5) * 0.115
            }
        };
        let mut corners = [
            Vec3::new(-0.5, 0., -0.5),
            Vec3::new(-0.5, 0., 0.5),
            Vec3::new(0.5, 0., 0.5),
            Vec3::new(0.5, 0., -0.5),
        ];
        for v in &mut corners {
            v.y = height(depth as f32 + v.dot(ground(site.inward)));
            *v += base;
        }
        let roof = &mut section.exterior.ground;
        if !raised {
            roof.face(
                corners,
                shade(dark, if depth.rem_euclid(2) == 0 { 1.0 } else { 0.95 }),
            );
        }
        if !raised && lod != Lod::Far {
            let q = corners[0].lerp(corners[3], 0.04);
            let r = corners[1].lerp(corners[2], 0.04);
            roof.face(
                [corners[0], corners[1], r, q].map(|v| v + Vec3::Y * 0.003),
                shade(dark, 0.73),
            );
        }
        let finish = match space {
            MotelSpace::Guest { .. } => {
                mix_color(kit.style(Role::Floor).color, [0.46, 0.47, 0.35], 0.56)
            }
            MotelSpace::Bath { .. } => color(
                [0.76, 0.82, 0.76],
                if (p.x + p.y) % 2 == 0 { 1.0 } else { 0.93 },
            ),
            MotelSpace::Reception => {
                mix_color(kit.style(Role::Floor).color, [0.53, 0.38, 0.25], 0.42)
            }
            _ => color([0.55, 0.54, 0.49], 1.0),
        };
        section
            .interior
            .horizontal(base + Vec3::Y * FLOOR, Vec2::ONE, finish);
        for (i, (dx, dy)) in SIDES.into_iter().enumerate() {
            let q = Point::new(p.x + dx, p.y + dy);
            let Some(edge) = floor.edge_between(p, q) else {
                continue;
            };
            let neighboring = site.space_at(seed, q);
            let outside = neighboring.is_none();
            if !outside && neighboring.is_some_and(|s| owner(site, &rooms, s) == key) && p > q {
                continue;
            }
            let out = Vec3::new(dx as f32, 0., dy as f32);
            let face = base + out * (if outside { 0.495 } else { 0.46 });
            let rot = rotation(out);
            let panel = |mesh: &mut Batch, x, y, z, w, h, d, t| {
                mesh.surface_oriented_box(
                    face + rot * Vec3::new(x, y, z),
                    Vec3::new(w, h, d),
                    rot,
                    t,
                    Surface::Concrete,
                )
            };
            let door = matches!(edge.kind, FloorEdgeKind::Door { .. });
            if !door {
                panel(&mut section.cutaway, 0., 0.18, 0., 1., 0.36, 0.075, facade);
            }
            if let FloorEdgeKind::Door { anchor } = edge.kind {
                let entry = Entry {
                    base: face,
                    facing: i,
                    exterior: false,
                    wall: kit.style(Role::Wall),
                    door: kit.style(Role::Door),
                    open: world.door_open(anchor),
                };
                if fitted
                    && worldgen::furnishing::lodging::guest_rooms(plan, 0)
                        .iter()
                        .any(|r| r.entrance == anchor || r.bath_door == anchor)
                {
                    guest_doors::draw(&mut section.cutaway, face, i, entry.open, outside);
                } else {
                    entry.draw_with_skin(&mut section.cutaway, 1.23, lod, accent);
                }
                if outside {
                    entry.draw_with_skin(roof, 2.15, lod, accent);
                    panel(roof, 0., 2.40, 0., 1., 0.49, 0.11, facade);
                    panel(
                        roof,
                        0.34,
                        1.78,
                        -0.07,
                        0.13,
                        0.22,
                        0.09,
                        color([0.98, 0.92, 0.67], 1.0),
                    );
                    panel(
                        roof,
                        0.,
                        0.043,
                        -0.38,
                        0.77,
                        0.07,
                        0.46,
                        color([0.29, 0.28, 0.22], 1.0),
                    );
                    if anchor == site.entrance
                        && !m.gallery().is_some_and(|g| g.room_at(q).is_some())
                    {
                        sign(roof, face, rot, accent, dark);
                    }
                }
            } else if neighboring.is_some_and(|s| owner(site, &rooms, s) != key) {
                // When an adjoining bay opens for viewing, the closed neighbor
                // presents its actual separating wall beneath its retained roof.
                let tangent = Vec3::new(-out.z, 0., out.x) * 0.5;
                let a = face - tangent;
                let b = face + tangent;
                let cap = |end| height(depth as f32 + ground(site.inward).dot(end - base)) - 0.003;
                roof.face([a, a + Vec3::Y * cap(a), b + Vec3::Y * cap(b), b], facade);
            } else if outside {
                if edge.kind == FloorEdgeKind::Window {
                    panel(roof, 0., 0.43, 0., 1., 0.86, 0.11, facade);
                    panel(roof, 0., 2.35, 0., 1., 0.56, 0.11, facade);
                    panel(roof, 0., 1.47, -0.005, 1., 1.21, 0.07, shade(dark, 0.86));
                    panel(
                        roof,
                        0.,
                        1.48,
                        -0.054,
                        0.85,
                        1.04,
                        0.045,
                        color([0.37, 0.56, 0.58], 1.0),
                    );
                    for x in [-0.39, 0.39] {
                        panel(
                            roof,
                            x,
                            1.48,
                            -0.078,
                            0.14,
                            1.02,
                            0.028,
                            color([0.83, 0.78, 0.65], 0.90),
                        );
                    }
                    panel(roof, 0., 1.51, -0.081, 0.042, 1.05, 0.035, dark);
                    panel(roof, 0., 0.90, -0.08, 0.96, 0.09, 0.22, facade);
                } else {
                    panel(roof, 0., HEIGHT / 2., 0., 1., HEIGHT, 0.11, facade);
                    if lod != Lod::Far {
                        for y in [0.24, 0.49, 0.74] {
                            panel(roof, 0., y, -0.064, 1., 0.022, 0.028, shade(facade, 0.82));
                        }
                    }
                }
            }
            if outside {
                let middle = height(depth as f32 + out.dot(ground(site.inward)) * 0.5);
                panel(
                    roof,
                    0.,
                    (HEIGHT + middle) / 2.,
                    0.,
                    1.,
                    (middle - HEIGHT).max(0.09),
                    0.13,
                    facade,
                );
                panel(roof, 0., middle - 0.04, -0.045, 1.02, 0.13, 0.20, dark);
                if out.dot(ground(site.inward)).abs() > 0.8
                    && !m.gallery().is_some_and(|g| g.room_at(q).is_some())
                {
                    panel(roof, 0., 2.52, -0.43, 1., 0.095, 0.90, shade(accent, 0.86));
                    if coordinates(site, p).0.rem_euclid(4) == 0 {
                        panel(roof, 0., 1.23, -0.79, 0.075, 2.47, 0.075, shade(dark, 1.12));
                    }
                }
            }
        }
    }
    for prop in plan.props.iter().filter(|p| p.point.chunk() == coord) {
        let Some(space) = site.space_at(seed, prop.point) else {
            continue;
        };
        let geo = sections.get_mut(&owner(site, &rooms, space)).unwrap();
        let base = ground(prop.point) - origin + Vec3::Y * FLOOR;
        if furnishings.place(
            &mut geo.interior,
            &mut geo.models,
            floor.cell(prop.point),
            prop,
            base,
        ) {
            continue;
        }

        let rot = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(prop.facing));
        let block = |b: &mut Batch, x, y, z, w, h, d, t| {
            b.surface_oriented_box(
                base + rot * Vec3::new(x, y, z),
                Vec3::new(w, h, d),
                rot,
                t,
                Surface::Concrete,
            )
        };
        if prop.role == PropRole::Cot {
            // All physical furniture remains on its authored obstacle square.
            block(
                &mut geo.interior,
                0.,
                0.25,
                0.,
                0.83,
                0.39,
                0.98,
                color([0.37, 0.27, 0.21], 1.0),
            );
            block(
                &mut geo.interior,
                0.,
                0.50,
                0.,
                0.89,
                0.16,
                0.98,
                color([0.90, 0.88, 0.75], 1.0),
            );
            block(&mut geo.interior, 0., 0.60, 0.14, 0.91, 0.07, 0.68, accent);
            block(
                &mut geo.interior,
                0.,
                0.64,
                -0.32,
                0.61,
                0.12,
                0.21,
                color([0.95, 0.93, 0.82], 1.0),
            );
            block(
                &mut geo.interior,
                0.,
                0.49,
                -0.47,
                0.90,
                0.81,
                0.068,
                shade(accent, 0.76),
            );
            for x in [-0.29, 0.29] {
                block(
                    &mut geo.interior,
                    x,
                    0.636,
                    0.24,
                    0.042,
                    0.011,
                    0.42,
                    shade(accent, 1.25),
                );
            }
        } else if prop.role == PropRole::Counter && space == MotelSpace::Reception {
            let wood = color([0.44, 0.29, 0.19], 1.0);
            block(&mut geo.interior, 0., 0.47, 0., 0.93, 0.90, 0.75, wood);
            block(&mut geo.interior, 0., 0.96, 0., 0.99, 0.10, 0.84, accent);
            block(
                &mut geo.interior,
                0.17,
                1.025,
                -0.13,
                0.30,
                0.025,
                0.24,
                color([0.84, 0.81, 0.64], 1.0),
            );
            block(
                &mut geo.interior,
                -0.29,
                1.065,
                0.17,
                0.12,
                0.08,
                0.12,
                color([0.77, 0.64, 0.38], 1.0),
            );
            block(&mut geo.interior, 0., 1.41, -0.33, 0.82, 0.68, 0.15, wood);
            for i in -1..=1 {
                for j in 0..2 {
                    block(
                        &mut geo.interior,
                        i as f32 * 0.23,
                        1.30 + j as f32 * 0.28,
                        -0.239,
                        0.18,
                        0.19,
                        0.04,
                        shade(dark, 0.73),
                    );
                    block(
                        &mut geo.interior,
                        i as f32 * 0.23,
                        1.30 + j as f32 * 0.28,
                        -0.210,
                        0.032,
                        0.09,
                        0.02,
                        color([0.83, 0.72, 0.45], 1.0),
                    );
                }
            }
        } else if prop.role == PropRole::Counter && matches!(space, MotelSpace::Bath { .. }) {
            let (_, depth) = coordinates(site, prop.point);
            let cap = base + Vec3::Y * (HEIGHT + 0.12 + depth.min(17 - depth) as f32 * 0.115);
            geo.exterior
                .ground
                .box_at(cap, Vec3::new(0.47, 0.09, 0.43), shade(dark, 1.14));
            geo.exterior.ground.surface_box(
                cap + Vec3::Y * 0.15,
                Vec3::new(0.18, 0.25, 0.18),
                color([0.54, 0.60, 0.56], 1.0),
                Surface::Concrete,
            );
            geo.exterior.ground.surface_box(
                cap + Vec3::Y * 0.29,
                Vec3::new(0.31, 0.06, 0.31),
                color([0.62, 0.65, 0.60], 1.0),
                Surface::Concrete,
            );
            block(&mut geo.interior, 0., 0.40, 0., 0.71, 0.80, 0.58, accent);
            block(
                &mut geo.interior,
                0.,
                0.84,
                0.,
                0.82,
                0.10,
                0.68,
                color([0.88, 0.89, 0.80], 1.0),
            );
            block(
                &mut geo.interior,
                0.,
                0.90,
                0.,
                0.40,
                0.015,
                0.27,
                color([0.52, 0.65, 0.62], 1.0),
            );
            block(&mut geo.interior, 0., 1.0, -0.20, 0.05, 0.20, 0.07, dark);
        } else {
            geo.models.push(ModelPlacement {
                role: fixture_role(prop.role),
                origin: base,
                rotation: rot,
                scale: 1.0,
            });
        }
    }
    for (id, mut pieces) in sections {
        let shell = std::mem::take(&mut pieces.exterior.ground);
        let outer = commands
            .spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(root)))
            .id();
        mark_cutaway(commands, outer, id, false, active);
        if let Some(e) = shell.spawn(commands, meshes, assets, outer) {
            let points = shell_tiles.remove(&id).unwrap_or_default();
            let mut privacy = Batch::default();
            for &p in &points {
                privacy.horizontal(
                    ground(p) - origin + Vec3::Y * 0.19,
                    Vec2::ONE,
                    shade(dark, 0.27),
                );
            }
            let cover = privacy.spawn(commands, meshes, assets, outer);
            if let Some(cover) = cover {
                commands.entity(cover).insert(Visibility::Hidden);
            }
            commands.entity(e).insert(MotelShell {
                venue: site.entrance,
                points,
                cover,
            });
        }

        pieces.attach(
            commands,
            meshes,
            assets,
            (root, coord.origin()),
            (id, active),
            lod,
        );
    }
    gallery::draw(commands, meshes, assets, root, world, m, coord);
}

#[derive(Component)]
pub(crate) struct MotelShell {
    venue: Point,
    points: Vec<Point>,
    cover: Option<Entity>,
}

#[derive(Default)]
pub(crate) struct Foreground {
    key: Option<(u64, Point, u32, u32)>,
    blocked: BTreeSet<Point>,
    gallery: gallery::Sight,
}

impl Foreground {
    fn update(&mut self, world: &Sandbox, camera: &Transform, parcel: &MotelBuilding) {
        let toward = camera.back().as_vec3();
        let key = active_section(world)
            .map(|p| (world.seed(), p, toward.x.to_bits(), toward.z.to_bits()));
        if self.key == key {
            return;
        }
        self.key = key;
        self.blocked.clear();
        let Some((_, door, _, _)) = key else { return };
        let Some(plan) = world.active_building_plan() else {
            return;
        };
        let Some(floor) = world.active_interior().and_then(|s| s.floor(0)) else {
            return;
        };
        let inside: BTreeSet<Point> = if let Some(gallery) = parcel.gallery()
            && door == gallery.stairs[0].upper.point
        {
            // Keep both shoulders and the three treads visible from the grade approach.
            gallery
                .stairs
                .iter()
                .flat_map(|s| {
                    std::iter::once(s.lower.point)
                        .chain(s.treads)
                        .chain([s.upper.point])
                })
                .collect()
        } else if door == parcel.site.entrance && parcel.gallery().is_some() {
            floor
                .cells
                .iter()
                .map(|c| c.point)
                .filter(|&p| parcel.site.space_at(world.seed(), p) == Some(MotelSpace::Reception))
                .collect()
        } else {
            let Some(room) = worldgen::furnishing::lodging::guest_rooms(plan, 0)
                .iter()
                .find(|r| r.entrance == door)
            else {
                return;
            };
            let Some(bed) = room.beds.first() else {
                return;
            };
            let mut cells = floor.room_region(bed.head, |_| true);
            if let Some(bath) = room.bath.first() {
                cells.extend(floor.room_region(bath.slot.point, |_| true));
            }
            cells
        };
        // Project the occupied footprint toward the lens through the full height of the pitched
        // roof. Neighbouring units keep their opaque floor caps and their contents remain private.
        let slope = Vec2::new(toward.x, toward.z) / toward.y.max(0.2);
        for &p in &inside {
            for step in 1..=10 {
                let delta = slope * (step as f32 * 0.43);
                for x in [delta.x.floor() as i32, delta.x.ceil() as i32] {
                    for z in [delta.y.floor() as i32, delta.y.ceil() as i32] {
                        let tile = Point::new(p.x + x, p.y + z);
                        if !inside.contains(&tile) {
                            self.blocked.insert(tile);
                        }
                    }
                }
            }
        }
    }
}

pub(crate) fn shadows(
    mut commands: Commands,
    exp: Res<crate::Expedition>,
    shells: Query<(Entity, &MotelShell, Has<NotShadowCaster>)>,
    gallery_pieces: Query<(Entity, &gallery::Piece)>,
    cameras: Query<(&Transform, Option<&Camera>), With<Camera3d>>,
    mut foreground: Local<Foreground>,
    mut visibility: Query<&mut Visibility, Without<Cutaway>>,
) {
    let WorldSource::Region(region) = exp.world.worldgen() else {
        return;
    };
    let Some((camera, _)) = cameras
        .iter()
        .find(|(_, cam)| cam.is_none_or(|c| c.is_active))
        .or_else(|| cameras.iter().next())
    else {
        return;
    };
    let parcel = region.motel_building_on(exp.world.player(), exp.world.player_level());
    let active = parcel.map(|m| m.site.entrance);
    if let Some(parcel) = parcel.filter(|_| exp.world.player_level() == 0) {
        foreground.update(&exp.world, camera, parcel);
    } else {
        foreground.key = None;
        foreground.blocked.clear();
    }
    foreground.gallery.update(&exp.world, parcel, camera);
    for (e, p) in &gallery_pieces {
        if let Ok(mut v) = visibility.get_mut(e) {
            v.set_if_neq(if foreground.gallery.visible(&exp.world, p) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
    for (entity, shell, unlit) in &shells {
        let inside = Some(shell.venue) == active;
        if let Some(cover) = shell.cover {
            let blocked = inside && shell.points.iter().any(|p| foreground.blocked.contains(p));
            for (e, visible) in [(entity, !blocked), (cover, blocked)] {
                if let Ok(mut value) = visibility.get_mut(e) {
                    value.set_if_neq(if visible {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    });
                }
            }
        }
        if inside != unlit {
            if unlit {
                commands.entity(entity).remove::<NotShadowCaster>();
            } else {
                commands.entity(entity).insert(NotShadowCaster);
            }
        }
    }
}

fn sign(mesh: &mut Batch, face: Vec3, rot: Quat, accent: Tint, dark: Tint) {
    let at = face + rot * Vec3::new(0., 3.17, -0.32);
    mesh.surface_oriented_box(at, Vec3::new(3.9, 0.85, 0.16), rot, dark, Surface::Concrete);
    mesh.surface_oriented_box(
        at + rot * Vec3::new(0., 0., -0.09),
        Vec3::new(3.78, 0.73, 0.04),
        rot,
        accent,
        Surface::Concrete,
    );
    // Original five-letter channel sign, laid out on the actual lobby fascia.
    let glyphs = [
        [0b101, 0b111, 0b101, 0b101, 0b101],
        [0b111, 0b101, 0b101, 0b101, 0b111],
        [0b111, 0b010, 0b010, 0b010, 0b010],
        [0b111, 0b100, 0b110, 0b100, 0b111],
        [0b100, 0b100, 0b100, 0b100, 0b111],
    ];
    for (i, glyph) in glyphs.iter().enumerate() {
        for (y, row) in glyph.iter().enumerate() {
            for x in 0..3 {
                if (row >> (2 - x)) & 1 == 1 {
                    let col = i * 4 + x;
                    mesh.surface_oriented_box(
                        at + rot
                            * Vec3::new(
                                (9.0 - col as f32) * 0.147,
                                (2.0 - y as f32) * 0.115,
                                -0.126,
                            ),
                        Vec3::new(0.15, 0.12, 0.045),
                        rot,
                        color([0.99, 0.92, 0.63], 1.0),
                        Surface::Concrete,
                    );
                }
            }
        }
    }
}
