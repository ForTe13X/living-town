use super::*;

// These IDs select each of the six historical canvases once in the expanded palette,
// followed by the tidal reach and orchard. A signed support keeps its canvas on reload.
pub(super) fn collection_edition(seed: u64, anchor: Point, facing: u8, offset: usize) -> u8 {
    let origin = worldgen::windows::facade_sample(seed, anchor) as usize;
    let index = origin
        .wrapping_add(usize::from(facing))
        .wrapping_add(3 * offset);
    [1, 3, 4, 6, 0, 2, 8, 9][index % 8]
}

#[derive(Default)]
pub(in crate::assembly_view) struct Prints {
    canvas: [Handle<StandardMaterial>; 8],
}
impl Prints {
    pub(super) fn image(&self, variant: u8, expanded: bool) -> Handle<StandardMaterial> {
        let index = match (expanded, variant) {
            (_, 8 | 9) => usize::from(variant - 2),
            (true, 0 | 5) => 4,
            (true, 2 | 7) => 5,
            _ => usize::from(variant / 2),
        };
        self.canvas[index].clone()
    }

    pub(in crate::assembly_view) fn load(
        server: &AssetServer,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        Self {
            canvas: [
                "kits/models/riverside-print.png",
                "kits/models/stoneware-print.png",
                "kits/models/orchard-print.png",
                "kits/models/freight-yard-print.png",
                "kits/models/field-frond-print.png",
                "kits/models/spillway-print.png",
                "kits/models/workroom-tidal-reach.png",
                "kits/models/workroom-orchard.png",
            ]
            .map(|file| {
                materials.add(StandardMaterial {
                    base_color_texture: Some(server.load(file)),
                    perceptual_roughness: 0.91,
                    reflectance: 0.18,
                    ..default()
                })
            }),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Support {
    Outer,
    Partition,
    Door,
    Other,
}

fn wall_at(floor: &FloorPlan, mark: &RoomDressing, across: i32) -> Support {
    use worldgen::storeys::FloorEdgeKind;
    let (x, y) = SIDES[usize::from(mark.facing)];
    let p = Point::new(mark.anchor.x - y * across, mark.anchor.y + x * across);
    if floor.cell(p) != floor.cell(mark.anchor) {
        return Support::Other;
    }
    let wall = Point::new(p.x + x, p.y + y);
    if let Some(edge) = floor.edge_between(p, wall) {
        return match edge.kind {
            FloorEdgeKind::Wall if floor.cell(wall).is_none() => Support::Outer,
            FloorEdgeKind::Wall => Support::Partition,
            FloorEdgeKind::Door { .. } => Support::Door,
            _ => Support::Other,
        };
    }
    match floor.cell(wall) {
        Some(FloorCellKind::Wall) if floor.cell(Point::new(wall.x + x, wall.y + y)).is_none() => {
            Support::Outer
        }
        Some(FloorCellKind::Wall) => Support::Partition,
        Some(FloorCellKind::Door) => Support::Door,
        _ => Support::Other,
    }
}

// Trace the actual continuous inside wall, terminating exactly at real openings and corners.
fn partition_span(floor: &FloorPlan, mark: &RoomDressing) -> Option<(i32, i32)> {
    if wall_at(floor, mark, 0) != Support::Partition {
        return None;
    }
    let mut left = 0;
    let mut right = 0;
    while wall_at(floor, mark, left - 1) == Support::Partition {
        left -= 1;
    }
    while wall_at(floor, mark, right + 1) == Support::Partition {
        right += 1;
    }
    Some((left, right))
}

fn retain_partition(
    frame: &mut Batch,
    floor: &FloorPlan,
    mark: &RoomDressing,
    left: i32,
    right: i32,
) {
    let finish = color([0.718, 0.698, 0.617], 1.);
    let wood = color([0.438, 0.329, 0.228], 1.);
    let x = (left + right) as f32 * 0.5;
    let length = (right - left + 1) as f32;
    frame.box_at(
        Vec3::new(x, 1.187, -0.554),
        Vec3::new(length, 2.374, 0.104),
        finish,
    );
    frame.box_at(
        Vec3::new(x, 0.082, -0.492),
        Vec3::new(length, 0.128, 0.032),
        wood,
    );
    frame.box_at(
        Vec3::new(x, 2.357, -0.535),
        Vec3::new(length, 0.055, 0.151),
        wood,
    );
    for end in [left - 1, right + 1] {
        if wall_at(floor, mark, end) != Support::Door {
            continue;
        }
        let x = end as f32;
        frame.box_at(
            Vec3::new(x, 2.224, -0.554),
            Vec3::new(1., 0.300, 0.104),
            finish,
        );
        frame.box_at(
            Vec3::new(x, 2.051, -0.534),
            Vec3::new(1., 0.059, 0.141),
            wood,
        );
        for side in [-0.466, 0.466] {
            frame.box_at(
                Vec3::new(x + side, 1.016, -0.534),
                Vec3::new(0.068, 2.033, 0.141),
                wood,
            );
        }
    }
}

fn in_room(mark: &RoomDressing, across: i32, depth: i32) -> Point {
    let (dx, dy) = SIDES[usize::from(mark.facing)];
    Point::new(
        mark.anchor.x - dy * across - dx * depth,
        mark.anchor.y + dx * across - dy * depth,
    )
}

// Retain the corner of the very same room when a two-bay partition meets a perpendicular wall.
// Front-facing return ends still participate in the ordinary camera cutaway.
fn corner_returns(
    cmd: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    root: Entity,
    floor: &FloorPlan,
    mark: &RoomDressing,
    span: (i32, i32),
) {
    for (end, sign) in [(span.0, -1), (span.1, 1)] {
        let mut branch = *mark;
        branch.facing = (i32::from(mark.facing) + sign).rem_euclid(4) as u8;
        let mut support = Batch::default();
        let wood = color([0.438, 0.329, 0.228], 1.);
        let finish = color([0.718, 0.698, 0.617], 1.);
        let x = end as f32 + 0.5 * sign as f32;
        let mut count = 0;
        for depth in 0.. {
            branch.anchor = in_room(mark, end, depth);
            if floor.cell(branch.anchor) != floor.cell(mark.anchor) {
                break;
            }
            let kind = wall_at(floor, &branch, 0);
            let z = depth as f32;
            match kind {
                Support::Partition => {
                    support.box_at(Vec3::new(x, 1.187, z), Vec3::new(0.104, 2.374, 1.), finish);
                    support.box_at(
                        Vec3::new(x - sign as f32 * 0.050, 0.082, z),
                        Vec3::new(0.032, 0.128, 1.),
                        wood,
                    );
                }
                Support::Door => {
                    support.box_at(Vec3::new(x, 2.224, z), Vec3::new(0.104, 0.300, 1.), finish);
                    for side in [-0.466, 0.466] {
                        support.box_at(
                            Vec3::new(x, 1.016, z + side),
                            Vec3::new(0.141, 2.033, 0.068),
                            wood,
                        );
                    }
                }
                _ => break,
            }
            support.box_at(Vec3::new(x, 2.357, z), Vec3::new(0.151, 0.055, 1.), wood);
            count += 1;
        }
        if count != 0
            && let Some(e) = support.spawn(cmd, meshes, assets, root)
        {
            let (dx, dz) = SIDES[usize::from(branch.facing)];
            cmd.entity(e)
                .insert(ExteriorDetailFacing(Vec3::new(-dx as f32, 0., -dz as f32)));
        }
    }
}

// An upper apartment's active edge mesh cuts all elevations to 36 cm, even its outside walls.
// Restore its near-side plaster and see-through window apertures using the exact owning floor edges.
fn suite_outer(frame: &mut Batch, floor: &FloorPlan, mark: &RoomDressing) -> bool {
    use worldgen::storeys::FloorEdgeKind;
    let (dx, dy) = SIDES[usize::from(mark.facing)];
    let boundary = |i| {
        let p = in_room(mark, i, 0);
        let q = Point::new(p.x + dx, p.y + dy);
        if floor.cell(p) != floor.cell(mark.anchor) || floor.cell(q).is_some() {
            return None;
        }
        floor.edge_between(p, q).map(|e| e.kind)
    };
    if boundary(0) != Some(FloorEdgeKind::Wall) {
        return false;
    }
    let solid_or_window = |i| {
        matches!(
            boundary(i),
            Some(FloorEdgeKind::Wall | FloorEdgeKind::Window)
        )
    };
    let mut left = 0;
    let mut right = 0;
    let through = |a, b| {
        floor
            .edge_between(in_room(mark, a, 0), in_room(mark, b, 0))
            .is_none()
    };
    while solid_or_window(left - 1) && through(left, left - 1) {
        left -= 1;
    }
    while solid_or_window(right + 1) && through(right, right + 1) {
        right += 1;
    }
    let paint = color([0.753, 0.741, 0.665], 1.);
    let trim = color([0.458, 0.400, 0.321], 1.);
    let h = 2.57;
    for i in left..=right {
        let x = i as f32;
        if boundary(i) == Some(FloorEdgeKind::Wall) {
            frame.box_at(
                Vec3::new(x, 0.5 * h, -0.473),
                Vec3::new(1., h, 0.086),
                paint,
            );
        } else {
            let (sill, head) = (h * 0.60 - 0.565, h * 0.60 + 0.565);
            frame.box_at(
                Vec3::new(x, sill * 0.5, -0.473),
                Vec3::new(1., sill, 0.086),
                paint,
            );
            frame.box_at(
                Vec3::new(x, (h + head) * 0.5, -0.473),
                Vec3::new(1., h - head, 0.086),
                paint,
            );
            for side in [-0.452, 0.452] {
                frame.box_at(
                    Vec3::new(x + side, (sill + head) * 0.5, -0.473),
                    Vec3::new(0.096, head - sill, 0.086),
                    paint,
                );
            }
            for side in [-0.396, 0.396] {
                frame.box_at(
                    Vec3::new(x + side, (sill + head) * 0.5, -0.439),
                    Vec3::new(0.039, head - sill, 0.082),
                    trim,
                );
            }
            for y in [sill, head] {
                frame.box_at(
                    Vec3::new(x, y, -0.437),
                    Vec3::new(0.858, 0.046, 0.095),
                    trim,
                );
            }
        }
        frame.box_at(
            Vec3::new(x, 0.107, -0.423),
            Vec3::new(1., 0.148, 0.037),
            trim,
        );
    }
    true
}

#[derive(Clone, Copy)]
struct PictureLight {
    offset: Vec3,
    arm_depth: f32,
    shade_depth: f32,
    arm_center: f32,
    light_depth: f32,
}

impl PictureLight {
    // Mount to the actual backing frame. With the survey camera, a long bracket projects
    // down across the canvas even when its true vertical position clears the top rail.
    fn above(center_x: f32, frame_top: f32, surface: f32) -> Self {
        Self {
            offset: Vec3::new(center_x, frame_top + 0.161 - 2.142, surface),
            arm_depth: 0.143,
            shade_depth: -0.333,
            arm_center: -0.4045,
            light_depth: -0.313,
        }
    }
    const ARCHIVED: Self = Self {
        offset: Vec3::ZERO,
        arm_depth: 0.439,
        shade_depth: -0.038,
        arm_center: -0.257,
        light_depth: -0.018,
    };
}

fn picture_light(mesh: &mut Batch, cmd: &mut Commands, mount: Entity, fit: PictureLight) {
    let bronze = color([0.48, 0.351, 0.196], 1.);
    mesh.box_at(
        fit.offset + Vec3::new(0., 2.127, -0.476),
        Vec3::new(0.11, 0.13, 0.037),
        bronze,
    );
    mesh.box_at(
        fit.offset + Vec3::new(0., 2.152, fit.arm_center),
        Vec3::new(0.025, 0.031, fit.arm_depth),
        bronze,
    );
    mesh.oriented_box(
        fit.offset + Vec3::new(0., 2.142, fit.shade_depth),
        Vec3::new(0.373, 0.071, 0.094),
        Quat::from_rotation_x(-0.17),
        bronze,
    );
    mesh.box_at(
        fit.offset + Vec3::new(0., 2.106, fit.shade_depth),
        Vec3::new(0.311, 0.012, 0.067),
        color([0.988, 0.853, 0.580], 1.),
    );
    cmd.spawn((
        PointLight {
            color: Color::srgb(1., 0.898, 0.736),
            intensity: 49_000.,
            range: 5.35,
            radius: 0.29,
            ..default()
        },
        Transform::from_translation(fit.offset + Vec3::new(0., 2.08, fit.light_depth)),
        ChildOf(mount),
    ));
}

pub(super) struct Framing {
    pub(super) gallery: Option<Handle<WorldAsset>>,
    kind: BuildingKind,
    center: f32,
    width_scale: f32,
    cabinet_lamp: bool,
    upper_finish: bool,
    focal_version: bool,
    expanded_prints: bool,
    variant: u8,
}

/// A local original print mounted on the interior face of the suite's registered wall edge.
pub(super) fn guest(
    cmd: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    parent: Entity,
    variant: u8,
    expanded: bool,
) {
    let mut frame = Batch::default();
    let wood = color([0.354, 0.252, 0.168], 1.);
    frame.box_at(
        Vec3::new(0., 1.609, 0.433),
        Vec3::new(0.837, 0.623, 0.044),
        wood,
    );
    frame.box_at(
        Vec3::new(0., 1.609, 0.402),
        Vec3::new(0.792, 0.578, 0.026),
        color([0.875, 0.831, 0.718], 1.),
    );
    frame.spawn(cmd, meshes, assets, parent);
    cmd.spawn((
        Mesh3d(meshes.add(Rectangle::new(0.697, 0.471))),
        MeshMaterial3d(assets.prints.image(variant, expanded)),
        Transform::from_xyz(0., 1.609, 0.387)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
        ChildOf(parent),
    ));
}

impl Framing {
    pub(super) fn for_wall(
        world: &Sandbox,
        plan: &BuildingPlan,
        floor: &FloorPlan,
        mark: &RoomDressing,
        groups: &[SeatingGroup],
    ) -> Self {
        let mut frame = Self {
            gallery: None,
            kind: plan.kind,
            center: 0.,
            width_scale: 1.,
            cabinet_lamp: false,
            upper_finish: plan
                .resolved_storeys
                .as_ref()
                .and_then(|s| s.upper_home.get(&floor.level))
                .is_some_and(|rooms| {
                    rooms.iter().any(|r| {
                        r.frontage.is_some() && r.cells.binary_search(&mark.anchor).is_ok()
                    })
                }),
            focal_version: world.generation_version() >= FOCAL_FURNITURE_REGION_GENERATOR_VERSION,
            expanded_prints: world.generation_version() >= COURT_DISTRICT_REGION_GENERATOR_VERSION,
            variant: if workroom_collection(world.generation_version())
                && matches!(plan.kind, BuildingKind::House | BuildingKind::Apartment)
            {
                collection_edition(world.seed(), mark.anchor, mark.facing, 0)
            } else {
                mark.variant
            },
        };
        if frame.upper_finish {
            return frame;
        }
        let Some(group) = groups
            .iter()
            .find(|g| (g.facing + 2) % 4 == mark.facing && g.seats.contains(&mark.anchor))
        else {
            return frame;
        };
        frame.cabinet_lamp = group.has_lamp();
        if group.seats.len() != 2 {
            return frame;
        }
        let (dx, dz) = SIDES[usize::from(mark.facing)];
        let other = group
            .seats
            .iter()
            .find(|&&p| p != mark.anchor)
            .copied()
            .expect("two distinct seats");
        let across = (other.x - mark.anchor.x) * -dz + (other.y - mark.anchor.y) * dx;
        if across.abs() != 1
            || !matches!(
                wall_at(floor, mark, across),
                Support::Partition | Support::Outer
            )
        {
            return frame;
        }
        let bay = Point::new(other.x + dx, other.y + dz);
        // A tile-encoded exterior can carry fitted glazing even though its cell kind is Wall.
        if floor.edge_between(other, bay).is_none()
            && (plan
                .domestic_window_side(world.seed(), floor, bay)
                .is_some()
                || (plan.resolved_storeys.is_some()
                    && worldgen::windows::compact_window_bay(floor, bay, usize::from(mark.facing))
                        .is_some()))
        {
            return frame;
        }
        frame.center = across as f32 * 0.5;
        frame.width_scale = 1.59;
        frame
    }
}

pub(super) fn spawn(
    cmd: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    root: Entity,
    mark: &RoomDressing,
    floor: &FloorPlan,
    framing: Framing,
) {
    let rot = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(mark.facing));
    let mount = cmd
        .spawn((
            Transform::from_rotation(rot),
            Visibility::Inherited,
            ChildOf(root),
            ExteriorDetailFacing(rot * Vec3::Z),
        ))
        .id();
    if let Some(gallery) = framing.gallery {
        cmd.spawn((
            WorldAssetRoot(gallery),
            Transform::from_xyz(0., 0., -0.054)
                .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
            ChildOf(mount),
        ));
        return;
    }
    let mut frame = Batch::default();
    if !framing.upper_finish
        && let Some((left, right)) = partition_span(floor, mark)
    {
        if left == right {
            return;
        }
        retain_partition(&mut frame, floor, mark, left, right);
        corner_returns(cmd, meshes, assets, mount, floor, mark, (left, right));
    }
    let retained_outer = !framing.upper_finish
        && framing.kind == BuildingKind::Apartment
        && floor.level > 0
        && suite_outer(&mut frame, floor, mark);
    let surface = if retained_outer { 0.042 } else { 0. };

    let width = framing.width_scale;
    let height = if width > 1. { 1.35 } else { 1. };
    let x = framing.center;
    let y = if framing.focal_version && !framing.cabinet_lamp {
        // Keep the same headroom under a domestic cornice for both frame sizes.
        1.762 - (height - 1.) * 0.717 * 0.5
    } else {
        1.762
    };
    if !framing.cabinet_lamp
        && floor.cell(mark.anchor) == Some(FloorCellKind::Room(RoomKind::Living))
    {
        let fixture = if framing.focal_version {
            PictureLight::above(x, y + 0.717 * height * 0.5, surface)
        } else {
            PictureLight::ARCHIVED
        };
        picture_light(&mut frame, cmd, mount, fixture);
    }
    let wood = if mark.variant.is_multiple_of(2) {
        [0.414, 0.251, 0.128]
    } else {
        [0.282, 0.267, 0.232]
    };
    frame.box_at(
        Vec3::new(x, y, -0.472 + surface),
        Vec3::new(0.952 * width, 0.717 * height, 0.056),
        color(wood, 1.),
    );
    frame.box_at(
        Vec3::new(x, y, -0.437 + surface),
        Vec3::new(0.896 * width, 0.664 * height, 0.020),
        color([0.848, 0.785, 0.657], 1.),
    );
    frame.spawn(cmd, meshes, assets, mount);
    cmd.spawn((
        Mesh3d(meshes.add(Rectangle::new(0.802 * width, 0.535 * height))),
        MeshMaterial3d(
            assets
                .prints
                .image(framing.variant, framing.expanded_prints),
        ),
        Transform::from_xyz(x, y, -0.425 + surface),
        ChildOf(mount),
    ));
}
#[cfg(test)]
mod wall_tests {
    use super::*;
    use worldgen::storeys::{FloorCell, FloorEdge, FloorEdgeKind};

    #[test]
    fn signed_walls_select_from_all_eight_canvases_across_properties_and_facings() {
        let mut seen = BTreeSet::new();
        for seed in [3, 42, 191, 170219] {
            for x in -5..=5 {
                let property = Point::new(x * 17, x * 23 + 5);
                for facing in 0..4 {
                    let edition = collection_edition(seed, property, facing, 0);
                    seen.insert(edition);
                    assert_ne!(edition, collection_edition(seed, property, facing, 1));
                }
            }
        }
        assert_eq!(seen, [0, 1, 2, 3, 4, 6, 8, 9].into_iter().collect());
    }

    #[test]
    fn an_exterior_edge_uses_existing_wall_and_partition_ends_at_real_door() {
        for facing in 0..4 {
            let mark = RoomDressing {
                kind: DressingKind::Painting,
                anchor: Point::new(9, -3),
                facing,
                mount: DressingMount::Wall,
                variant: 2,
            };
            let (dx, dy) = SIDES[usize::from(facing)];
            let tile = |across, depth| {
                Point::new(
                    mark.anchor.x - dy * across + dx * depth,
                    mark.anchor.y + dx * across + dy * depth,
                )
            };
            let mut floor = FloorPlan {
                level: 1,
                cells: (-2..=2)
                    .map(|i| FloorCell {
                        point: tile(i, 0),
                        kind: FloorCellKind::Room(RoomKind::Living),
                    })
                    .collect(),
                props: vec![],
                edges: vec![],
            };
            floor.cells.sort_by_key(|c| c.point);
            let e = |a: Point, b: Point, kind| FloorEdge {
                a: a.min(b),
                b: a.max(b),
                kind,
            };
            floor.edges = vec![e(tile(0, 0), tile(0, 1), FloorEdgeKind::Wall)];
            assert_eq!(wall_at(&floor, &mark, 0), Support::Outer);
            assert_eq!(partition_span(&floor, &mark), None);
            for i in -2..=2 {
                floor.cells.push(FloorCell {
                    point: tile(i, 1),
                    kind: FloorCellKind::Room(RoomKind::Living),
                });
            }
            floor.cells.sort_by_key(|c| c.point);
            floor.edges.extend([
                e(tile(-1, 0), tile(-1, 1), FloorEdgeKind::Wall),
                e(
                    tile(1, 0),
                    tile(1, 1),
                    FloorEdgeKind::Door { anchor: tile(1, 0) },
                ),
                e(tile(-2, 0), tile(-2, 1), FloorEdgeKind::Window),
            ]);
            floor.edges.sort_by_key(|edge| (edge.a, edge.b));
            assert_eq!(partition_span(&floor, &mark), Some((-1, 0)));
            assert_eq!(wall_at(&floor, &mark, 1), Support::Door);
            assert_eq!(wall_at(&floor, &mark, -2), Support::Other);
        }
    }
}
