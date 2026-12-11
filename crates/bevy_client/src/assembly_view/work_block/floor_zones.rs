//! Warehouse finishes and mesh guards follow signed zones and crossings.

use super::*;
use std::collections::{BTreeMap, BTreeSet};
use worldgen::regional::{WorksWarehouseLayout, WorksWarehouseZone};

const CONCRETE: f32 = 0.024;
const PAINT: f32 = 0.029;
const OCHRE: [f32; 3] = [0.75, 0.54, 0.22];

#[derive(Default)]
pub(super) struct Models {
    panel: Handle<WorldAsset>,
    joint: Handle<WorldAsset>,
    end: Handle<WorldAsset>,
}

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let model = |name| {
            server.load(
                GltfAssetLabel::Scene(0).from_asset(format!("kits/models/works121-{name}.glb")),
            )
        };
        Self {
            panel: model("mesh-panel"),
            joint: model("mesh-joint-post"),
            end: model("mesh-end-post"),
        }
    }
}

fn offset(point: Point, dx: i32, dy: i32) -> Point {
    Point::new(point.x + dx, point.y + dy)
}

fn edge_center(a: Point, b: Point, origin: Point, height: f32) -> Vec3 {
    let origin = ground(origin);
    let p = ((ground(a) - origin) + (ground(b) - origin)) * 0.5;
    p + Vec3::Y * (FLOOR + height)
}

fn edge_tangent(a: Point, b: Point) -> (i32, i32) {
    if a.x == b.x { (1, 0) } else { (0, 1) }
}

pub(super) fn spawn(
    commands: &mut Commands,
    models: &Models,
    layout: &WorksWarehouseLayout,
    (root, coord): (Entity, ChunkCoord),
    (building, active): (Point, Option<Point>),
) {
    let edges: BTreeSet<_> = layout
        .partition
        .iter()
        .map(|&[a, b]| (a.min(b), a.max(b)))
        .collect();
    let owned: Vec<_> = edges
        .iter()
        .copied()
        .filter(|(a, _)| a.chunk() == coord)
        .collect();
    if owned.is_empty() {
        return;
    }
    let parent = commands.spawn((Transform::IDENTITY, ChildOf(root))).id();
    mark_cutaway(commands, parent, building, true, active);
    for (a, b) in owned {
        let (dx, dy) = edge_tangent(a, b);
        let tangent = Vec3::new(dx as f32, 0., dy as f32);
        let rotation = if dx == 1 {
            Quat::IDENTITY
        } else {
            Quat::from_rotation_y(-FRAC_PI_2)
        };
        let base = edge_center(a, b, coord.origin(), CONCRETE);
        let mut place = |model: &Handle<WorldAsset>, at| {
            commands.spawn((
                WorldAssetRoot(model.clone()),
                Transform::from_translation(at).with_rotation(rotation),
                Visibility::Inherited,
                ChildOf(parent),
            ));
        };
        place(&models.panel, base);
        for sign in [-1, 1] {
            let neighbour = (
                offset(a, sign * dx, sign * dy),
                offset(b, sign * dx, sign * dy),
            );
            let joined = edges.contains(&neighbour);
            if joined && sign < 0 {
                continue;
            }
            // A shared post straddles the two blocked spans. At an opening the
            // 146 mm foot stays inside the last blocked cell instead.
            let (model, distance) = if joined {
                (&models.joint, 0.5)
            } else {
                (&models.end, 0.422)
            };
            place(model, base + tangent * (distance * sign as f32));
        }
    }
}

fn divide(batch: &mut Batch, center: Vec3, along_x: bool, length: f32, width: f32, tint: Tint) {
    let dims = if along_x {
        Vec2::new(length, width)
    } else {
        Vec2::new(width, length)
    };
    batch.horizontal(center, dims, tint);
}

fn lane_rails(batch: &mut Batch, center: Vec3, along_x: bool, wear: f32) {
    let side = if along_x { Vec3::Z } else { Vec3::X };
    for sign in [-1., 1.] {
        divide(
            batch,
            center + side * sign * 0.432,
            along_x,
            0.78,
            0.068,
            color(OCHRE, wear),
        );
    }
}

fn contact_corners(batch: &mut Batch, base: Vec3, tint: Tint) {
    for x in [-1., 1.] {
        for z in [-1., 1.] {
            divide(
                batch,
                base + Vec3::new(x * 0.261, 0., z * 0.329),
                true,
                0.18,
                0.039,
                tint,
            );
            divide(
                batch,
                base + Vec3::new(x * 0.329, 0., z * 0.261),
                false,
                0.18,
                0.039,
                tint,
            );
        }
    }
}

pub(super) fn draw_floor(
    out: &mut BuildingGeometry,
    address: &WorksAddress,
    layout: &WorksWarehouseLayout,
    grade: &FloorPlan,
    coord: ChunkCoord,
    lod: Lod,
) {
    let origin = coord.origin();
    let base = |point, height| ground(point) - ground(origin) + Vec3::Y * (FLOOR + height);
    for cell in grade
        .cells
        .iter()
        .filter(|cell| cell.point.chunk() == coord && matches!(cell.kind, FloorCellKind::Room(_)))
    {
        let tint = match layout.zone_at(cell.point) {
            Some(WorksWarehouseZone::Receiving) => [0.61, 0.62, 0.57],
            Some(WorksWarehouseZone::Aisle) => [0.67, 0.67, 0.63],
            Some(WorksWarehouseZone::BulkStorage) => [0.55, 0.58, 0.58],
            Some(WorksWarehouseZone::Dispatch) => [0.64, 0.62, 0.56],
            _ => continue,
        };
        let tone = 0.97 + 0.06 * unit(visual_sample(0x79f3_1e66, cell.point));
        out.room_faces.with(Surface::ShopConcrete).horizontal(
            base(cell.point, CONCRETE),
            Vec2::ONE,
            color(tint, tone),
        );
        let (across, depth) = coordinates(address.tenant, cell.point);
        if lod != Lod::Far {
            let [fx, _] = address.tenant.inward;
            if depth.rem_euclid(5) == 0 {
                divide(
                    &mut out.interior,
                    base(cell.point, PAINT - 0.002),
                    fx == 0,
                    0.995,
                    0.017,
                    color([0.43, 0.44, 0.41], tone),
                );
            }
            if across.rem_euclid(6) == 0 {
                divide(
                    &mut out.interior,
                    base(cell.point, PAINT - 0.001),
                    fx != 0,
                    0.995,
                    0.014,
                    color([0.44, 0.44, 0.41], tone),
                );
            }
        }
    }
    if lod == Lod::Far {
        return;
    }
    let mut lanes = BTreeMap::new();
    for dock in &layout.receiving {
        for pair in dock.route.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let axis = if dx.abs() == 1 && dy == 0 {
                1
            } else if dx == 0 && dy.abs() == 1 {
                2
            } else {
                continue;
            };
            for p in [a, b] {
                if p.chunk() == coord && grade.cell(p).is_some_and(FloorCellKind::walkable) {
                    *lanes.entry(p).or_insert(0) |= axis;
                }
            }
        }
        if dock.contact.chunk() == coord {
            let foot = base(dock.contact, PAINT + 0.002);
            contact_corners(&mut out.interior, foot, color(OCHRE, 0.94));
        }
    }
    for (point, axis) in lanes {
        // Leave a gap at corners and branches. A marked straight lane says
        // nothing about the radius of a cart turning into another aisle.
        if axis == 1 || axis == 2 {
            let wear = 0.78 + 0.17 * unit(visual_sample(0x78b9_2a1f, point));
            lane_rails(&mut out.interior, base(point, PAINT), axis == 1, wear);
        }
    }
    for &[a, b] in &layout.openings {
        if a.min(b).chunk() != coord {
            continue;
        }
        let crossing = edge_center(a, b, origin, PAINT + 0.003);
        let (dx, _) = edge_tangent(a, b);
        divide(
            &mut out.interior,
            crossing,
            dx == 1,
            0.912,
            0.056,
            color(OCHRE, 0.91),
        );
    }
}

pub(super) fn paint_apron(
    batch: &mut Batch,
    address: &WorksAddress,
    layout: &WorksWarehouseLayout,
    coord: ChunkCoord,
) {
    for dock in &layout.receiving {
        let Some(bay) = address.loading_bays().find(|bay| bay.anchor == dock.door) else {
            continue;
        };
        let apron = bay.approaches[1];
        if apron.chunk() == coord {
            let center =
                ground(apron) - ground(coord.origin()) + Vec3::Y * (PAVEMENT_HEIGHT + 0.008);
            lane_rails(batch, center, bay.inward[0] != 0, 0.84);
        }
    }
}
