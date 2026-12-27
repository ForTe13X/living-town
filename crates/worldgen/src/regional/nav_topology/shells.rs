//! Prepared structural geometry for roads and navigation. Each plan is
//! reduced once to a handful of wall runs and ground reservations. The
//! nine overlapping neighborhood queries share those immutable results.
use super::*;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub(super) enum ShellId {
    Building(Point),
    Urban(u64),
    Rural(u64),
}

pub(in crate::regional) struct Shell {
    pub(super) id: ShellId,
    pub(super) reserved: Vec<OrientedBox>,
    pub(super) walls: Vec<StaticObstacle2D>,
}

impl Shell {
    fn new(id: ShellId) -> Self {
        Self {
            id,
            reserved: Vec::new(),
            walls: Vec::new(),
        }
    }

    fn building(plan: &BuildingPlan, namespace: u64, open_air: bool) -> Self {
        let mut s = Self::new(ShellId::Building(plan.id));
        s.reserved.extend(building_plan_footprint_obb(plan));
        emit_building_plan_wall_and_cellar_obstacles(plan, namespace, open_air, &mut s.walls);
        for wall in &s.walls {
            if wall.kind == StaticObstacleKind::CellarStairwellObb
                && let StaticObstacleShape2D::Obb {
                    center,
                    half_extents,
                    angle_rad,
                } = wall.shape
            {
                s.reserved.push(OrientedBox {
                    center,
                    half_extents,
                    angle_rad,
                });
            }
        }
        s
    }
}

pub(super) fn in_chunk(
    world: &RegionalWorld,
    coord: ChunkCoord,
    pinned: Option<Point>,
) -> Arc<[Shell]> {
    world
        .street_cache
        .shells
        .get_or_init((coord, pinned), || build(world, coord, pinned))
}

fn build(world: &RegionalWorld, coord: ChunkCoord, pinned: Option<Point>) -> Arc<[Shell]> {
    let mut out = Vec::new();
    for plan in world.active_buildings_in_chunk(coord, pinned) {
        out.push(Shell::building(&plan, 5, false));
    }
    // Open-air variant sites have no ordinary enclosing building. Only
    // their true walled cores may stop a pedestrian.
    if world.features.modular_variants_v1 {
        for site in world
            .modular_variants
            .iter_in_chunk(coord)
            .filter(|site| site.is_open_air)
        {
            out.push(Shell::building(&site.plan, 6, true));
        }
    }
    if world.features.pcg_v2 {
        for urb in world.rotated_interiors_in_chunk(coord) {
            let mut shell = Shell::new(ShellId::Urban(urb.id));
            shell.reserved.push(urb.frame.obb);
            shell.reserved.extend(urb.patio_obb);
            emit_rotated_shell_wall_obstacles(7, urb.id, &urb.frame, urb.portal, &mut shell.walls);
            out.push(shell);
        }
        for rur in world.outer_rural_interiors_in_chunk(coord) {
            let mut shell = Shell::new(ShellId::Rural(rur.id));
            shell.reserved.push(rur.frame.obb);
            shell.reserved.extend(rur.porch_obb);
            emit_rotated_shell_wall_obstacles(8, rur.id, &rur.frame, rur.portal, &mut shell.walls);
            if let Some(rc) = &rur.root_cellar {
                let obb = rc.stairwell_obb;
                shell.reserved.push(obb);
                shell.walls.push(StaticObstacle2D {
                    id: (10_u64 << 58) | (rur.id & 0x00ff_ffff_ffff_ffff),
                    kind: StaticObstacleKind::CellarStairwellObb,
                    shape: StaticObstacleShape2D::Obb {
                        center: obb.center,
                        half_extents: obb.half_extents,
                        angle_rad: obb.angle_rad,
                    },
                    door_world: None,
                    approach_world: None,
                });
            }
            out.push(shell);
        }
    }
    out.into()
}

fn emit_building_plan_wall_and_cellar_obstacles(
    plan: &BuildingPlan,
    id_namespace: u64,
    only_storey_walls: bool,
    out: &mut Vec<StaticObstacle2D>,
) {
    if plan.tiles.is_empty() {
        return;
    }
    let tile_set: FxHashSet<Point> = plan.tiles.iter().copied().collect();
    let mut door_set: FxHashSet<Point> = FxHashSet::default();
    door_set.insert(plan.door);
    if let Some(sf) = plan.storefront {
        door_set.insert(sf.entrance);
        door_set.insert(sf.stockroom_door);
    }
    if let Some(grade) = plan.resolved_storeys.as_deref().and_then(|s| s.floor(0)) {
        for cell in &grade.cells {
            if cell.kind == FloorCellKind::Door {
                door_set.insert(cell.point);
            }
        }
    }

    let approach = CARDINAL
        .into_iter()
        .map(|[dx, dy]| Point::new(plan.door.x + dx, plan.door.y + dy))
        .find(|p| !tile_set.contains(p))
        .unwrap_or_else(|| Point::new(plan.door.x, plan.door.y + 1));

    let mut wall_tiles: FxHashSet<Point> = FxHashSet::default();
    if let Some(grade) = plan.resolved_storeys.as_deref().and_then(|s| s.floor(0)) {
        for cell in &grade.cells {
            if cell.kind != FloorCellKind::Wall || door_set.contains(&cell.point) {
                continue;
            }
            let touches_exterior = (-1..=1).any(|dy| {
                (-1..=1).any(|dx| {
                    (dx != 0 || dy != 0)
                        && !tile_set.contains(&Point::new(cell.point.x + dx, cell.point.y + dy))
                })
            });
            if touches_exterior {
                wall_tiles.insert(cell.point);
            }
        }
    }
    if wall_tiles.is_empty() && !only_storey_walls {
        for &pt in &plan.tiles {
            if door_set.contains(&pt) {
                continue;
            }
            let touches_exterior = CARDINAL
                .into_iter()
                .any(|[dx, dy]| !tile_set.contains(&Point::new(pt.x + dx, pt.y + dy)));
            if touches_exterior {
                wall_tiles.insert(pt);
            }
        }
    }

    // Coalesce perimeter wall tiles into maximal contiguous horizontal/vertical runs so every
    // doorway remains an open portal and shoppers/residents inside rooms are never ejected.
    let mut wall_boxes: Vec<OrientedBox> = Vec::new();
    let mut used: FxHashSet<Point> = FxHashSet::default();

    let mut by_row: Vec<Point> = wall_tiles.iter().copied().collect();
    by_row.sort_unstable_by_key(|p| (p.y, p.x));
    for p in by_row {
        if used.contains(&p) {
            continue;
        }
        let mut x_end = p.x;
        while wall_tiles.contains(&Point::new(x_end + 1, p.y))
            && !used.contains(&Point::new(x_end + 1, p.y))
        {
            x_end += 1;
        }
        if x_end > p.x {
            for x in p.x..=x_end {
                used.insert(Point::new(x, p.y));
            }
            wall_boxes.push(inclusive_tile_bounds_to_obb(p.x, p.y, x_end, p.y));
        }
    }

    let mut by_col: Vec<Point> = wall_tiles
        .iter()
        .copied()
        .filter(|p| !used.contains(p))
        .collect();
    by_col.sort_unstable_by_key(|p| (p.x, p.y));
    for p in by_col {
        if used.contains(&p) {
            continue;
        }
        let mut y_end = p.y;
        while wall_tiles.contains(&Point::new(p.x, y_end + 1))
            && !used.contains(&Point::new(p.x, y_end + 1))
        {
            y_end += 1;
        }
        for y in p.y..=y_end {
            used.insert(Point::new(p.x, y));
        }
        wall_boxes.push(inclusive_tile_bounds_to_obb(p.x, p.y, p.x, y_end));
    }

    let key = point_key_48(plan.id);
    for (piece_idx, obb) in wall_boxes.into_iter().enumerate() {
        let obs = StaticObstacle2D {
            id: (id_namespace << 58) | (((piece_idx as u64) & 0x3ff) << 48) | key,
            kind: StaticObstacleKind::BuildingObb,
            shape: StaticObstacleShape2D::Obb {
                center: obb.center,
                half_extents: obb.half_extents,
                angle_rad: obb.angle_rad,
            },
            door_world: Some(plan.door),
            approach_world: Some(approach),
        };
        out.push(obs);
    }

    // Emit exterior / below-grade cellar stairwell OBBs (`floor(-1)` flights).
    if let Some(storeys) = plan.resolved_storeys.as_deref() {
        for (fi, flight) in storeys.stairs.iter().enumerate() {
            if flight.lower.level >= 0 {
                continue;
            }
            let pts = [
                flight.lower.point,
                flight.treads[0],
                flight.treads[1],
                flight.treads[2],
            ];
            let mut sx0 = i32::MAX;
            let mut sx1 = i32::MIN;
            let mut sz0 = i32::MAX;
            let mut sz1 = i32::MIN;
            for p in pts {
                sx0 = sx0.min(p.x);
                sx1 = sx1.max(p.x);
                sz0 = sz0.min(p.y);
                sz1 = sz1.max(p.y);
            }
            if sx0 <= sx1 && sz0 <= sz1 {
                let obb = inclusive_tile_bounds_to_obb(sx0, sz0, sx1, sz1);
                let obs = StaticObstacle2D {
                    id: (9_u64 << 58) | (((fi as u64) & 0x3ff) << 48) | key,
                    kind: StaticObstacleKind::CellarStairwellObb,
                    shape: StaticObstacleShape2D::Obb {
                        center: obb.center,
                        half_extents: obb.half_extents,
                        angle_rad: 0.0,
                    },
                    door_world: None,
                    approach_world: None,
                };
                out.push(obs);
            }
        }
        if let Some(cellar_floor) = storeys.floor(-1) {
            let mut ox0 = i32::MAX;
            let mut ox1 = i32::MIN;
            let mut oz0 = i32::MAX;
            let mut oz1 = i32::MIN;
            for cell in &cellar_floor.cells {
                if !tile_set.contains(&cell.point) {
                    ox0 = ox0.min(cell.point.x);
                    ox1 = ox1.max(cell.point.x);
                    oz0 = oz0.min(cell.point.y);
                    oz1 = oz1.max(cell.point.y);
                }
            }
            if ox0 <= ox1 && oz0 <= oz1 {
                let obb = inclusive_tile_bounds_to_obb(ox0, oz0, ox1, oz1);
                let obs = StaticObstacle2D {
                    id: (9_u64 << 58) | (0x3ff_u64 << 48) | key,
                    kind: StaticObstacleKind::CellarStairwellObb,
                    shape: StaticObstacleShape2D::Obb {
                        center: obb.center,
                        half_extents: obb.half_extents,
                        angle_rad: 0.0,
                    },
                    door_world: None,
                    approach_world: None,
                };
                out.push(obs);
            }
        }
    }
}

fn emit_rotated_shell_wall_obstacles(
    id_namespace: u64,
    shell_id: u64,
    frame: &RigidInteriorFrame,
    portal: RotatedInteriorPortal,
    out: &mut Vec<StaticObstacle2D>,
) {
    let [hx, hz] = frame.obb.half_extents;
    if hx < 0.8 || hz < 0.8 {
        return;
    }
    let wall_half_t = 0.24_f64;
    let angle = frame.obb.angle_rad;
    let front_sign = if portal.local_socket[1] <= 0.0 {
        -1.0_f64
    } else {
        1.0_f64
    };
    let front_z = front_sign * (hz - wall_half_t);
    let back_z = -front_sign * (hz - wall_half_t);
    let door_x = portal.local_socket[0].clamp(-hx + 0.5, hx - 0.5);
    let gap_half = 0.85_f64;

    let mut strips: Vec<([f64; 2], [f64; 2])> = Vec::with_capacity(5);
    strips.push(([0.0, back_z], [hx, wall_half_t]));
    strips.push(([-hx + wall_half_t, 0.0], [wall_half_t, hz]));
    strips.push(([hx - wall_half_t, 0.0], [wall_half_t, hz]));
    let left_end = door_x - gap_half;
    if left_end > -hx + 0.25 {
        strips.push((
            [0.5 * (-hx + left_end), front_z],
            [0.5 * (left_end - (-hx)), wall_half_t],
        ));
    }
    let right_start = door_x + gap_half;
    if right_start < hx - 0.25 {
        strips.push((
            [0.5 * (right_start + hx), front_z],
            [0.5 * (hx - right_start), wall_half_t],
        ));
    }

    let key = shell_id & 0x0000_ffff_ffff_ffff;
    for (piece_idx, (local_c, he)) in strips.into_iter().enumerate() {
        let wc = frame.local_to_world(local_c);
        let obs = StaticObstacle2D {
            id: (id_namespace << 58) | (((piece_idx as u64) & 0x3ff) << 48) | key,
            kind: StaticObstacleKind::BuildingObb,
            shape: StaticObstacleShape2D::Obb {
                center: wc,
                half_extents: he,
                angle_rad: angle,
            },
            door_world: Some(portal.door_tile),
            approach_world: Some(portal.approach_tile),
        };
        out.push(obs);
    }
}
