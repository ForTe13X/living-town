//! The visible cutaway can drop a near wall without opening a hole for the sun.
use super::*;
use crate::assembly_view::upper_windows::{HALF_WIDTH, HEAD, SILL};
use std::collections::BTreeMap;

pub(super) struct Envelope {
    pub shell: Batch,
    pub doors: BTreeMap<Point, Batch>,
}

type Face = (i32, i32);
type Opening = (i32, i32, f32, f32);

/// Use the same openings for the visible lining, sun casters and dialogue.
fn wall_glazing<'a>(
    b: &'a BuildingPlan,
    f: &'a FloorPlan,
    seed: u64,
    height: f32,
) -> impl Fn(Point) -> (Option<Face>, Option<Opening>) + 'a {
    let venue = b.civic_venue();
    let cadence = worldgen::windows::window_cadence(seed, b.id);
    move |p| {
        let mut outside = SIDES
            .into_iter()
            .filter(|&(dx, dy)| f.cell(Point::new(p.x + dx, p.y + dy)).is_none());
        let side = outside.next().filter(|_| outside.next().is_none());
        let window = side.and_then(|(dx, dy)| {
            if f.level < 0 {
                return None;
            }
            if let Some(fit) = worldgen::windows::upper_window_face(
                b,
                f.level,
                Point::new(p.x - dx, p.y - dy),
                (dx, dy),
            ) {
                return fit.map(|_| (dx, dy, SILL, HEAD));
            }
            let axis = if dx == 0 { p.x } else { p.y };
            let offset = axis - if dx == 0 { b.door.x } else { b.door.y };
            let (sill, head) = match venue {
                Some(CivicVenue::Cinema) => return None,
                Some(CivicVenue::Bank) if public_venue::bank_window_bay(axis) => (1.70, 2.42),
                Some(CivicVenue::Bank) => return None,
                None if offset.rem_euclid(cadence) == 0 => (0.92, height - 0.52),
                None => return None,
            };
            Some((dx, dy, sill, head))
        });
        (side, window)
    }
}

/// A fixed fitting needs an unbroken face. Ask the same upper frontages,
/// partitions, compact envelopes and glazing as the room renderers.
pub(in crate::assembly_view) fn solid_backing(
    world: &sandbox_world::Sandbox,
    plan: &BuildingPlan,
    floor: &FloorPlan,
    inside: Point,
    outward: Face,
) -> bool {
    let Some(side) = SIDES.iter().position(|&d| d == outward) else {
        return false;
    };
    if let Some(window) = worldgen::windows::upper_window_face(plan, floor.level, inside, outward) {
        return window.is_none();
    }
    let (dx, dy) = outward;
    let wall = Point::new(inside.x + dx, inside.y + dy);
    if let Some(edge) = floor.edge_between(inside, wall) {
        return edge.kind == worldgen::storeys::FloorEdgeKind::Wall;
    }
    if floor.cell(wall) != Some(FloorCellKind::Wall) {
        return false;
    }
    if floor.cell(Point::new(wall.x + dx, wall.y + dy)).is_some() || floor.level < 0 {
        return true;
    }
    let height = storey_elevation(plan.kind, 1) - 0.10;
    if clinical_sight::applies(world.generation_version(), Some(plan.kind)) {
        let cadence = worldgen::windows::window_cadence(world.seed(), plan.id);
        return clinical_sight::window(floor, wall, outward, plan.door, cadence, height).is_none();
    }
    let compact = world.attached_bay_at(plan.id).is_some()
        || world
            .fringe_site_at(plan.id)
            .is_some_and(|s| s.id == plan.id && s.compact_family().is_some())
        || crate::assembly_view::tract::parcel(world, plan.id)
            .is_some_and(|parcel| parcel.compact_family().is_some());
    if compact && worldgen::windows::compact_window_bay(floor, wall, side).is_some() {
        return false;
    }
    wall_glazing(plan, floor, world.seed(), height)(wall)
        .1
        .is_none()
}

/// Measure from the pair midpoint in tile space. Test a 9 x 9 patch once
/// on entry to the shot. An internal screen can block the direct bounce.
pub(crate) fn shop_window_axis(
    b: &BuildingPlan,
    f: &FloorPlan,
    seed: u64,
    first: Point,
    second: Point,
) -> Option<Vec3> {
    use worldgen::BuildingKind;
    if b.kind != BuildingKind::Shop || f.level < 0 {
        return None;
    }
    let cut = wall_glazing(
        b,
        f,
        seed,
        (storey_elevation(b.kind, f.level + 1) - storey_elevation(b.kind, f.level))
            .clamp(2.36, 3.85),
    );
    let delta = Vec3::new((second.x - first.x) as f32, 0., (second.y - first.y) as f32);
    let center = delta * 0.5;
    let point = |offset: Vec3| {
        Point::new(
            first.x + offset.x.round() as i32,
            first.y + offset.z.round() as i32,
        )
    };
    let mut best = None;
    let mut nearest = 4.5_f32.powi(2);
    for x in -4..=4 {
        for y in -4..=4 {
            let wall = Point::new(first.x + x, first.y + y);
            let offset = Vec3::new(x as f32, 0., y as f32);
            if center.distance_squared(offset) >= nearest
                || f.cell(wall) != Some(FloorCellKind::Wall)
            {
                continue;
            }
            let (_, Some((dx, dy, _, _))) = cut(wall) else {
                continue;
            };
            let ray = offset - center;
            let normal = Vec3::new(dx as f32, 0., dy as f32);
            if ray.dot(normal) <= 0.0 {
                continue;
            }
            let mut last: Option<Point> = None;
            let open = (1..=24).all(|i| {
                let p = point(center + ray * (i as f32 / 24.));
                if p == wall || last == Some(p) {
                    return true;
                }
                let clear = matches!(f.cell(p), Some(FloorCellKind::Room(_)))
                    && last.is_none_or(|before| {
                        if before.x == p.x || before.y == p.y {
                            return f.edge_between(before, p).is_none();
                        }
                        // A diagonal sample crosses two grid faces. Use a
                        // conservative test on the two possible corner cells.
                        [Point::new(p.x, before.y), Point::new(before.x, p.y)]
                            .into_iter()
                            .all(|via| {
                                matches!(f.cell(via), Some(FloorCellKind::Room(_)))
                                    && f.edge_between(before, via).is_none()
                                    && f.edge_between(via, p).is_none()
                            })
                    });
                last = Some(p);
                clear
            });
            if open {
                nearest = ray.length_squared();
                best = (ray + normal * 0.38).try_normalize();
            }
        }
    }
    best
}

/// The retail finish ends at the edge of the sales cells. The section
/// wall is only 22 cm thick. Continue the terrazzo into its deep reveal.
fn sales_border(shell: &mut Batch, at: Vec3, outer: [bool; 4], door: bool) {
    if !outer.contains(&true) {
        return;
    }
    let mut center = at + Vec3::Y * (super::super::room_floors::FINISH_HEIGHT * 0.5);
    let mut size = Vec3::new(1., super::super::room_floors::FINISH_HEIGHT, 1.);
    for ((dx, dy), outside) in SIDES.into_iter().zip(outer) {
        if outside {
            let n = Vec3::new(dx as f32, 0., dy as f32);
            center -= n * 0.085;
            size -= n.abs() * 0.17;
        }
    }
    let tint = if door {
        [0.45, 0.39, 0.28]
    } else {
        [0.46, 0.51, 0.46]
    };
    shell.surface_box(center, size, color(tint, 1.), Surface::Terrazzo);
    if !door && outer.into_iter().filter(|&b| b).count() == 1 {
        let (dx, dy) = SIDES[outer.iter().position(|v| *v).unwrap()];
        let n = Vec3::new(dx as f32, 0., dy as f32);
        let span = n.cross(Vec3::Y).abs();
        for (depth, w, rgb) in [
            (0.433, 0.052, [0.77, 0.70, 0.54]),
            (0.364, 0.017, [0.28, 0.315, 0.30]),
        ] {
            shell.surface_box(
                at - n * depth + Vec3::Y * (size.y + 0.00075),
                span + n.abs() * w + Vec3::Y * 0.0015,
                color(rgb, 1.),
                Surface::Terrazzo,
            );
        }
    }
}

/// The finish runs to the inside face of the next panel. At a right
/// angle the back panel continues to the plaster, the return stops
/// against its face. Each rail has a different depth.
#[derive(Clone, Copy)]
enum PanelEnd {
    Through,
    Corner { toward: Vec3, returns: bool },
}

fn panel(shell: &mut Batch, at: Vec3, outward: Vec3, cap: f32, end: PanelEnd) {
    if cap <= 0.18 {
        return;
    }
    let (span, limit) = match end {
        PanelEnd::Through => (Vec3::Y.cross(outward), 0.5),
        PanelEnd::Corner { toward, .. } => (toward, 0.279),
    };
    let mut piece = |lo: f32, hi: f32, y: f32, h: f32, front: f32, back: f32, tint| {
        let at = at + span * ((lo + hi) * 0.5) + outward * ((back + front) * 0.5) + Vec3::Y * y;
        let size = span.abs() * (hi - lo) + outward.abs() * (back - front) + Vec3::Y * h;
        shell.surface_box(at, size, tint, Surface::Oak);
    };
    let green = color([0.255, 0.315, 0.292], 1.);
    let moulding = color([0.315, 0.39, 0.355], 1.);
    let oak = color([0.38, 0.245, 0.139], 1.);
    let edge = color([0.64, 0.455, 0.243], 1.);
    for (y, h, front, back, tint) in [
        ((0.105 + cap) * 0.5, cap - 0.105, 0.2425, 0.2855, green),
        (cap, 0.059, 0.204, 0.288, oak),
        (cap + 0.032, 0.011, 0.195, 0.269, edge),
        (0.055, 0.110, 0.208, 0.284, oak),
    ] {
        let hi = if matches!(end, PanelEnd::Corner { returns: true, .. }) {
            front
        } else {
            limit
        };
        piece(-0.5, hi, y, h, front, back, tint);
    }
    if cap > 0.46 {
        let last = if matches!(end, PanelEnd::Through) {
            0.453
        } else {
            0.17
        };
        for s in [-0.453, last] {
            piece(
                s - 0.019,
                s + 0.019,
                cap * 0.5 + 0.04,
                cap - 0.14,
                0.224,
                0.245,
                moulding,
            );
        }
        for y in [0.145, cap - 0.068] {
            piece(-0.434, last - 0.019, y, 0.023, 0.228, 0.245, moulding);
        }
    }
}

/// A square pier has no single window normal. Look diagonally into
/// the room before turning the skirting. A stepped facade or a wall
/// against a store room is not a sales corner.
fn sales_corner(f: &FloorPlan, p: Point) -> Option<[Vec3; 2]> {
    let mut faces = SIDES
        .into_iter()
        .filter(|&(x, y)| f.cell(Point::new(p.x + x, p.y + y)).is_none());
    let (x, z) = faces.next()?;
    let (dx, dz) = faces.next()?;
    if faces.next().is_some()
        || x * dx + z * dz != 0
        // A jamb can immediately adjoin a corner. The panel stops at
        // the cell boundary, where the jamb starts.
        || !matches!(f.cell(Point::new(p.x - x, p.y - z)),Some(FloorCellKind::Wall | FloorCellKind::Door))
        || !matches!(f.cell(Point::new(p.x - dx, p.y - dz)),Some(FloorCellKind::Wall | FloorCellKind::Door))
        || f.cell(Point::new(p.x - x - dx, p.y - z - dz))
            != Some(FloorCellKind::Room(RoomKind::Retail))
    {
        return None;
    }
    Some([
        Vec3::new(x as f32, 0., z as f32),
        Vec3::new(dx as f32, 0., dz as f32),
    ])
}

/// A painted timber lining on the sales side of a shop perimeter. Coordinates
/// are local to one existing wall cell. The wide lower pane remains clear for
/// pedestrians and the upper light is divided above a standing sightline.
fn sales_lining(
    shell: &mut Batch,
    at: Vec3,
    outward: Vec3,
    height: f32,
    opening: Option<(f32, f32)>,
) {
    let cap = opening.map_or(0.81, |(s, _)| (s - 0.10).min(0.81));
    panel(shell, at, outward, cap, PanelEnd::Through);
    let span = Vec3::Y.cross(outward);
    let rail = color([0.255, 0.315, 0.292], 1.);
    let oak = color([0.38, 0.245, 0.139], 1.);
    let edge = color([0.64, 0.455, 0.243], 1.);
    let mut piece = |across: f32, y: f32, depth: f32, w: f32, h: f32, d: f32, tint| {
        let c = at + outward * depth + span * across + Vec3::Y * y;
        let size = outward.abs() * d + span.abs() * w + Vec3::Y * h;
        shell.surface_box(c, size, tint, Surface::Oak);
    };

    let Some((sill, head)) = opening else { return };
    let h = head - sill;
    if h < 0.48 || head > height {
        return;
    }
    // Complete the missing crown above a window and project the sill into
    // the room. Neither piece occupies the adjoining walkable cell.
    piece(0., sill + 0.012, 0.236, 1., 0.057, 0.154, oak);
    piece(0., head - 0.015, 0.275, 1., 0.068, 0.123, oak);
    for sign in [-1., 1.] {
        piece(
            0.469 * sign,
            sill + h * 0.5,
            0.326,
            0.062,
            h - 0.036,
            0.195,
            oak,
        );
        piece(
            0.439 * sign,
            sill + h * 0.5,
            0.233,
            0.016,
            h - 0.094,
            0.028,
            edge,
        );
    }
    if h > 1.05 {
        let top = (0.25 * h).min(0.35);
        piece(0., head - top, 0.309, 0.90, 0.047, 0.068, rail);
        piece(0., head - top * 0.5, 0.31, 0.030, top - 0.03, 0.053, rail);
    }
    shell.surface_box(
        at + outward * 0.375 + Vec3::Y * (height - 0.095),
        span.abs() + outward.abs() * 0.245 + Vec3::Y * 0.075,
        color([0.95, 0.94, 0.91], 1.),
        Surface::ClinicalPlaster,
    );
}

/// Complete the shop's outer reveal without replacing the simulated door leaf.
/// The opening, including its full height at the middle, stays unobstructed.
fn sales_portal(shell: &mut Batch, at: Vec3, outward: Vec3, height: f32) {
    let head = 2.13;
    if height < head + 0.24 {
        return;
    }
    let along = Vec3::Y.cross(outward);
    let stain = color([0.325, 0.208, 0.118], 1.);
    let return_edge = color([0.55, 0.41, 0.245], 1.);
    let green = color([0.19, 0.282, 0.256], 1.);
    let mut piece = |x: f32, low: f32, high: f32, depth: f32, w: f32, thick: f32, tint| {
        shell.surface_box(
            at + along * x + outward * depth + Vec3::Y * ((low + high) * 0.5),
            outward.abs() * thick + along.abs() * w + Vec3::Y * (high - low),
            tint,
            Surface::Oak,
        );
    };
    for s in [-1., 1.] {
        piece(s * 0.468, 0., height - 0.08, 0.348, 0.064, 0.277, stain);
        piece(s * 0.446, 0., head, 0.205, 0.022, 0.036, return_edge);
        piece(
            s * 0.221,
            head + 0.089,
            height - 0.10,
            0.322,
            0.031,
            0.078,
            green,
        );
    }
    piece(0., head, head + 0.094, 0.349, 0.9, 0.271, stain);
    piece(
        0.,
        head + 0.018,
        head + 0.038,
        0.21,
        0.904,
        0.023,
        return_edge,
    );
    piece(0., height - 0.11, height, 0.348, 1.0, 0.27, stain);
}

// One impression near the till and one on a different solid wall by
// the public entrance. A decorative print must never imply live stock.
// Reuse the aperture test from the wall builder, including its exclusions.
#[derive(Clone, Copy)]
struct Pier {
    wall: Point,
    side: Face,
}

fn hang_prints(
    shell: &mut Batch,
    piers: &[Pier],
    center: impl Fn(Point) -> Vec3,
    till: Point,
    door: Point,
) {
    use super::super::signage::{DiegeticSign, MarketPrint, SignStyle};
    let distance = |p: Point, q: Point| p.x.abs_diff(q.x) + p.y.abs_diff(q.y);
    let mut last: Option<Pier> = None;
    for (goal, plate) in [(till, MarketPrint::Harvest), (door, MarketPrint::Orchard)] {
        let Some(pier) = piers
            .iter()
            .copied()
            .filter(|p| last.is_none_or(|q| q.side != p.side && distance(q.wall, p.wall) > 2))
            .min_by_key(|p| (distance(p.wall, goal), p.wall))
        else {
            continue;
        };
        last = Some(pier);
        let (dx, dz) = pier.side;
        let out = Vec3::new(dx as f32, 0., dz as f32);
        let along = out.cross(Vec3::Y);
        // Keep a margin to the window casings on metre-wide piers.
        // The two plates fit a 50 x 67 cm print in the same mount.
        let scale = 0.855;
        let c = center(pier.wall) + Vec3::Y * 1.664;
        let orientation = Quat::from_rotation_y((-out.x).atan2(-out.z));
        // The frame is inside the wall cell and well above the rail.
        let mut batten = |x: f32, y: f32, w: f32, h: f32, d: f32, t: f32, tint| {
            shell.surface_box(
                c + (along * x + Vec3::Y * y) * scale + out * d,
                (along.abs() * w + Vec3::Y * h) * scale + out.abs() * t,
                color(tint, 1.),
                Surface::Oak,
            );
        };
        let oak = [0.34, 0.214, 0.125];
        let brass = [0.72, 0.505, 0.272];
        batten(0., 0., 0.646, 0.844, 0.256, 0.052, [0.19, 0.135, 0.095]);
        for s in [-1., 1.] {
            batten(0., s * 0.407, 0.65, 0.034, 0.227, 0.038, oak);
            batten(s * 0.309, 0., 0.034, 0.780, 0.227, 0.038, oak);
            batten(0., s * 0.389, 0.587, 0.006, 0.224, 0.010, brass);
            batten(s * 0.2905, 0., 0.006, 0.774, 0.224, 0.010, brass);
        }
        shell.add_sign(DiegeticSign::new(
            c + out * 0.228,
            orientation,
            0.585 * scale,
            0.78 * scale,
            SignStyle::Market(plate),
            std::iter::empty::<String>(),
        ));
    }
}

/// Builds a PBR-textured full-height interior architectural shell (ceilings, full-height walls
/// with daylight window apertures, timber baseboards, crown moldings & window casings) for
/// Real-Estate ArchViz perspective interior inspection.
#[allow(clippy::too_many_arguments)]
pub(super) fn build_archviz_shell(
    b: &BuildingPlan,
    deck: stairwell::Deck<'_>,
    seed: u64,
    height: f32,
    center: impl Fn(Point) -> Vec3,
    (exterior, rail): (impl Fn(Point) -> bool, impl Fn(Point) -> bool),
    screens: &BTreeSet<[Point; 2]>,
    market_till: Option<Point>,
) -> Batch {
    let mut shell = Batch::default();
    let f = deck.floor;
    let mut piers = Vec::new();
    let ceiling_tint = color([0.93, 0.92, 0.89], 1.0);
    let wall_tint = match b.kind {
        BuildingKind::Workshop => color([0.84, 0.83, 0.80], 1.0),
        BuildingKind::Hospital => color([0.91, 0.93, 0.92], 1.0),
        BuildingKind::Hotel => color([0.92, 0.89, 0.84], 1.0),
        _ => color([0.92, 0.89, 0.83], 1.0),
    };
    let wall_surface = match b.kind {
        BuildingKind::Workshop => Surface::Concrete,
        BuildingKind::Hospital => Surface::ClinicalPlaster,
        _ => Surface::UpperLimewash,
    };
    let trim_tint = color([0.74, 0.65, 0.54], 1.0);
    let crown_tint = color([0.95, 0.94, 0.91], 1.0);

    // The top of a lower ceiling must stay below the finished upper floor.
    // The ordinary grade mesh already closes the bottom of the building.
    if deck.below_view && f.level > 0 {
        for c in f.cells.iter().filter(|c| !exterior(c.point)) {
            shell.horizontal(center(c.point), Vec2::ONE, color([0.45, 0.37, 0.30], 1.0));
        }
    }
    let mut roof_run: Option<(Point, Point)> = None;
    let mut finish_ceiling = |first: Point, last: Point| {
        let span = last.y - first.y + 1;
        let middle = (center(first) + center(last)) * 0.5 + Vec3::Y * (height - 0.075);
        shell.surface_box(
            middle,
            Vec3::new(1.02, 0.10, span as f32 + 0.02),
            ceiling_tint,
            Surface::UpperLimewash,
        );
    };
    for p in f
        .cells
        .iter()
        .filter(|c| deck.ceiling(c.point) && !exterior(c.point))
        .map(|c| c.point)
    {
        if let Some((first, last)) = roof_run {
            if p.x == last.x && p.y == last.y + 1 {
                roof_run = Some((first, p));
                continue;
            }
            finish_ceiling(first, last);
        }
        roof_run = Some((p, p));
    }
    if let Some((first, last)) = roof_run {
        finish_ceiling(first, last);
    }

    // 2. Full-height textured perimeter & partition walls with preserved window daylight apertures,
    //    timber baseboards, crown moldings, and window sills.
    let glazing = wall_glazing(b, f, seed, height);
    for c in &f.cells {
        let p = c.point;
        if f.level == 0
            && c.kind == FloorCellKind::Door
            && p == b.door
            && !rail(p)
            && let Some((dx, dy)) = SIDES.into_iter().find(|&(dx, dy)| {
                f.cell(Point::new(p.x + dx, p.y + dy)).is_none()
                    && f.cell(Point::new(p.x - dx, p.y - dy))
                        == Some(FloorCellKind::Room(RoomKind::Retail))
            })
        {
            sales_portal(
                &mut shell,
                center(p),
                Vec3::new(dx as f32, 0., dy as f32),
                height,
            );
        }
        if f.level == 0
            && b.kind == BuildingKind::Shop
            && !exterior(p)
            && !rail(p)
            && matches!(c.kind, FloorCellKind::Wall | FloorCellKind::Door)
        {
            sales_border(
                &mut shell,
                center(p),
                SIDES.map(|(x, y)| f.cell(Point::new(p.x + x, p.y + y)).is_none()),
                c.kind == FloorCellKind::Door,
            );
        }
        if exterior(p) || rail(p) || c.kind != FloorCellKind::Wall {
            continue;
        }
        let at = center(p);
        let (side, window) = glazing(p);
        if f.level == 0
            && b.kind == BuildingKind::Shop
            && side.is_none()
            && let Some([a, c]) = sales_corner(f, p)
        {
            panel(
                &mut shell,
                at,
                a,
                0.81,
                PanelEnd::Corner {
                    toward: c,
                    returns: false,
                },
            );
            panel(
                &mut shell,
                at,
                c,
                0.81,
                PanelEnd::Corner {
                    toward: a,
                    returns: true,
                },
            );
        }
        if f.level == 0
            && let Some((dx, dy)) = side
            && f.cell(Point::new(p.x - dx, p.y - dy)) == Some(FloorCellKind::Room(RoomKind::Retail))
        {
            if let Some(till) = market_till
                && window.is_none()
            {
                let inside = Point::new(p.x - dx, p.y - dy);
                if inside == till || !f.props.iter().any(|s| s.point == inside) {
                    piers.push(Pier {
                        wall: p,
                        side: (dx, dy),
                    });
                }
            }
            sales_lining(
                &mut shell,
                at,
                Vec3::new(dx as f32, 0., dy as f32),
                height,
                window.map(|(_, _, s, h)| (s, h)),
            );
        }
        if let Some((dx, dy, sill, head)) = window {
            let pos = at + Vec3::new(dx as f32, 0.0, dy as f32) * 0.38;
            let cross = if dx == 0 {
                Vec3::new(1.0, 0.0, 0.22)
            } else {
                Vec3::new(0.22, 0.0, 1.0)
            };
            for (low, high) in [(0.0, sill), (head, height)] {
                shell.surface_box(
                    pos + Vec3::Y * ((low + high) * 0.5),
                    cross + Vec3::Y * (high - low),
                    wall_tint,
                    wall_surface,
                );
            }
            // Timber window sill & head casing.
            shell.surface_box(
                pos + Vec3::Y * (sill + 0.02),
                cross + Vec3::new(0.04, 0.045, 0.04),
                trim_tint,
                Surface::Oak,
            );
            shell.surface_box(
                pos + Vec3::Y * (head - 0.02),
                cross + Vec3::new(0.04, 0.045, 0.04),
                trim_tint,
                Surface::Oak,
            );
        } else {
            // Thin architectural wall (0.22 m) matching `facade::cutaway_partition` so kitchen
            // counters, shelves, and props adjacent to walls are never swallowed by a 1 m cube.
            let outer_flags =
                SIDES.map(|(dx, dy)| f.cell(Point::new(p.x + dx, p.y + dy)).is_none());
            if outer_flags.contains(&true) {
                for (idx, (dx, dy)) in SIDES.into_iter().enumerate() {
                    if !outer_flags[idx] {
                        continue;
                    }
                    let pos = at + Vec3::new(dx as f32, 0.0, dy as f32) * 0.39;
                    let size = if dx == 0 {
                        Vec3::new(1.0, height, 0.22)
                    } else {
                        Vec3::new(0.22, height, 1.0)
                    };
                    let trim_size = if dx == 0 {
                        Vec3::new(1.0, 0.105, 0.25)
                    } else {
                        Vec3::new(0.25, 0.105, 1.0)
                    };
                    let crown_size = if dx == 0 {
                        Vec3::new(1.0, 0.075, 0.26)
                    } else {
                        Vec3::new(0.26, 0.075, 1.0)
                    };
                    shell.surface_box(
                        pos + Vec3::Y * (height * 0.5),
                        size,
                        wall_tint,
                        wall_surface,
                    );
                    shell.surface_box(pos + Vec3::Y * 0.052, trim_size, trim_tint, Surface::Oak);
                    shell.surface_box(
                        pos + Vec3::Y * (height - 0.095),
                        crown_size,
                        crown_tint,
                        Surface::ClinicalPlaster,
                    );
                }
            } else {
                // Interior partition post + thin 0.11 m arms connecting adjacent Wall/Door cells.
                shell.surface_box(
                    at + Vec3::Y * (height * 0.5),
                    Vec3::new(0.11, height, 0.11),
                    wall_tint,
                    wall_surface,
                );
                shell.surface_box(
                    at + Vec3::Y * 0.052,
                    Vec3::new(0.132, 0.105, 0.132),
                    trim_tint,
                    Surface::Oak,
                );
                shell.surface_box(
                    at + Vec3::Y * (height - 0.095),
                    Vec3::new(0.138, 0.075, 0.138),
                    crown_tint,
                    Surface::ClinicalPlaster,
                );
                for (dx, dy) in SIDES {
                    if matches!(
                        f.cell(Point::new(p.x + dx, p.y + dy)),
                        Some(FloorCellKind::Wall | FloorCellKind::Door)
                    ) {
                        let axis = Vec3::new(dx as f32, 0.0, dy as f32);
                        let arm_size = Vec3::new(0.11, height, 0.11) + axis.abs() * 0.39;
                        let trim_arm = Vec3::new(0.132, 0.105, 0.132) + axis.abs() * 0.39;
                        let crown_arm = Vec3::new(0.138, 0.075, 0.138) + axis.abs() * 0.39;
                        let arm_pos = at + axis * 0.25;
                        shell.surface_box(
                            arm_pos + Vec3::Y * (height * 0.5),
                            arm_size,
                            wall_tint,
                            wall_surface,
                        );
                        shell.surface_box(
                            arm_pos + Vec3::Y * 0.052,
                            trim_arm,
                            trim_tint,
                            Surface::Oak,
                        );
                        shell.surface_box(
                            arm_pos + Vec3::Y * (height - 0.095),
                            crown_arm,
                            crown_tint,
                            Surface::ClinicalPlaster,
                        );
                    }
                }
            }
        }
    }

    for edge in &f.edges {
        if exterior(edge.a) && exterior(edge.b) || screens.contains(&[edge.a, edge.b]) {
            continue;
        }
        let at = (center(edge.a) + center(edge.b)) * 0.5;
        let along_z = edge.a.x == edge.b.x;
        let cross = if along_z {
            Vec3::new(1.0, 0.0, 0.11)
        } else {
            Vec3::new(0.11, 0.0, 1.0)
        };
        let trim_cross = if along_z {
            Vec3::new(1.0, 0.0, 0.132)
        } else {
            Vec3::new(0.132, 0.0, 1.0)
        };
        let mut wall_panel = |low: f32, high: f32| {
            shell.surface_box(
                at + Vec3::Y * ((low + high) * 0.5),
                cross + Vec3::Y * (high - low),
                wall_tint,
                wall_surface,
            );
        };
        match edge.kind {
            FloorEdgeKind::Wall => {
                wall_panel(0.0, height);
                shell.surface_box(
                    at + Vec3::Y * 0.055,
                    trim_cross + Vec3::Y * 0.11,
                    trim_tint,
                    Surface::Oak,
                );
                shell.surface_box(
                    at + Vec3::Y * (height - 0.095),
                    trim_cross + Vec3::Y * 0.075,
                    crown_tint,
                    Surface::ClinicalPlaster,
                );
            }
            FloorEdgeKind::Door { .. } => {
                // Header lintel above doorway opening (keeps full door passage open!).
                let head = (height - 0.36).max(2.05);
                if height > head + 0.04 {
                    wall_panel(head, height);
                }
                shell.surface_box(
                    at + Vec3::Y * (head - 0.025),
                    trim_cross + Vec3::Y * 0.05,
                    trim_tint,
                    Surface::Oak,
                );
            }
            FloorEdgeKind::Window => {
                wall_panel(0.0, 0.90);
                wall_panel(height - 0.42, height);
                shell.surface_box(
                    at + Vec3::Y * 0.92,
                    trim_cross + Vec3::Y * 0.045,
                    trim_tint,
                    Surface::Oak,
                );
                shell.surface_box(
                    at + Vec3::Y * (height - 0.44),
                    trim_cross + Vec3::Y * 0.045,
                    trim_tint,
                    Surface::Oak,
                );
            }
        }
    }
    if let Some(till) = market_till {
        hang_prints(&mut shell, &piers, center, till, b.door);
    }
    shell
}

pub(super) fn build(
    b: &BuildingPlan,
    f: &FloorPlan,
    seed: u64,
    height: f32,
    center: impl Fn(Point) -> Vec3,
    (exterior, rail): (impl Fn(Point) -> bool, impl Fn(Point) -> bool),
    screens: &BTreeSet<[Point; 2]>,
) -> Envelope {
    let mut shell = Batch::default();
    let mut doors = BTreeMap::<Point, Batch>::new();
    let white = [1.; 4];
    let mut roof_run: Option<(Point, Point)> = None;
    let mut finish = |first: Point, last: Point| {
        let span = last.y - first.y + 1;
        let middle = (center(first) + center(last)) * 0.5 + Vec3::Y * height;
        shell.box_at(middle, Vec3::new(1., 0.11, span as f32), white);
    };
    // FloorPlan orders cells by x, then y. Split runs at openings and outdoor galleries.
    for p in f
        .cells
        .iter()
        .filter(|c| c.kind != FloorCellKind::Opening && !exterior(c.point))
        .map(|c| c.point)
    {
        if let Some((first, last)) = roof_run {
            if p.x == last.x && p.y == last.y + 1 {
                roof_run = Some((first, p));
                continue;
            }
            finish(first, last);
        }
        roof_run = Some((p, p));
    }
    if let Some((first, last)) = roof_run {
        finish(first, last);
    }
    let glazing = wall_glazing(b, f, seed, height);
    for c in &f.cells {
        let p = c.point;
        // The visible metal rails already cast the pen boundary shadows.
        if exterior(p) || rail(p) {
            continue;
        }
        let at = center(p);
        if c.kind == FloorCellKind::Door {
            doors.entry(p).or_default().box_at(
                at + Vec3::Y * height * 0.5,
                Vec3::new(0.86, height, 0.86),
                white,
            );
            continue;
        }
        if c.kind != FloorCellKind::Wall {
            continue;
        }
        let (_, window) = glazing(p);
        if let Some((dx, dy, sill, head)) = window {
            if worldgen::windows::upper_window_face(
                b,
                f.level,
                Point::new(p.x - dx, p.y - dy),
                (dx, dy),
            )
            .is_some()
            {
                aperture_caster(&mut shell, at, (dx, dy), height, -0.48);
                continue;
            }
            let pos = at + Vec3::new(dx as f32, 0., dy as f32) * 0.3;
            let cross = if dx == 0 {
                Vec3::new(1., 0., 0.18)
            } else {
                Vec3::new(0.18, 0., 1.)
            };
            for (low, high) in [(0., sill), (head, height)] {
                shell.box_at(
                    pos + Vec3::Y * ((low + high) * 0.5),
                    cross + Vec3::Y * (high - low),
                    white,
                );
            }
        } else {
            shell.box_at(
                at + Vec3::Y * height * 0.5,
                Vec3::new(1., height, 1.),
                white,
            );
        }
    }
    for edge in &f.edges {
        // A boundary between two open-air squares can be a low guardrail.
        if exterior(edge.a) && exterior(edge.b) || screens.contains(&[edge.a, edge.b]) {
            continue;
        }
        let at = (center(edge.a) + center(edge.b)) * 0.5;
        let cross = if edge.a.x == edge.b.x {
            Vec3::new(1., 0., 0.1)
        } else {
            Vec3::new(0.1, 0., 1.)
        };
        let panel = |batch: &mut Batch, low: f32, high: f32| {
            batch.box_at(
                at + Vec3::Y * ((low + high) * 0.5),
                cross + Vec3::Y * (high - low),
                white,
            );
        };
        let (inside, outside) = if f.cell(edge.a).is_some() {
            (edge.a, edge.b)
        } else {
            (edge.b, edge.a)
        };
        if let Some(fit) = worldgen::windows::upper_window_face(
            b,
            f.level,
            inside,
            (outside.x - inside.x, outside.y - inside.y),
        ) {
            if fit.is_some() {
                aperture_caster(
                    &mut shell,
                    at,
                    (outside.x - inside.x, outside.y - inside.y),
                    height,
                    0.,
                );
            } else {
                panel(&mut shell, 0., height);
            }
            continue;
        }
        match edge.kind {
            FloorEdgeKind::Wall => panel(&mut shell, 0., height),
            FloorEdgeKind::Door { anchor } => panel(doors.entry(anchor).or_default(), 0., height),
            FloorEdgeKind::Window => {
                panel(&mut shell, 0., 0.90);
                panel(&mut shell, height - 0.42, height);
            }
        }
    }
    Envelope { shell, doors }
}

/// A cut-away jamb still casts its shadow. The aperture matches the room-side sash and curtain.
fn aperture_caster(shell: &mut Batch, at: Vec3, (dx, dy): (i32, i32), height: f32, offset: f32) {
    let normal = Vec3::new(dx as f32, 0., dy as f32);
    let rotation = Quat::from_rotation_y(normal.x.atan2(normal.z));
    let base = at + normal * offset;
    let mut block = |x: f32, y: f32, w: f32, h: f32| {
        shell.oriented_box(
            base + rotation * Vec3::new(x, y, 0.),
            Vec3::new(w, h, 0.08),
            rotation,
            [1.; 4],
        )
    };
    block(0., SILL / 2., 1., SILL);
    block(0., (HEAD + height) / 2., 1., height - HEAD);
    for sign in [-1., 1.] {
        block(
            sign * (0.5 + HALF_WIDTH) * 0.5,
            (SILL + HEAD) * 0.5,
            0.5 - HALF_WIDTH,
            HEAD - SILL,
        );
    }
}

#[cfg(test)]
mod shop_tests {
    use super::*;

    #[test]
    fn bounce_requires_an_aperture_and_clear_floor_to_the_pair() {
        use worldgen::storeys::FloorCell;
        let window = Point::new(0, -2);
        let door = Point::new(0, 2);
        let a = Point::new(0, 0);
        let b = Point::new(0, 1);
        let mut floor = FloorPlan {
            level: 0,
            edges: vec![],
            cells: vec![],
            props: vec![],
        };
        for x in -1..=1 {
            for y in -2..=2 {
                let point = Point::new(x, y);
                let kind = if point == window {
                    FloorCellKind::Wall
                } else {
                    FloorCellKind::Room(RoomKind::Retail)
                };
                floor.cells.push(FloorCell { point, kind });
            }
        }
        floor.cells.sort_by_key(|c| c.point);
        let plan = BuildingPlan {
            id: door,
            kind: BuildingKind::Shop,
            storeys: 1,
            door,
            supply: a,
            tiles: floor.cells.iter().map(|c| c.point).collect(),
            room_tiles: vec![],
            props: vec![],
            resolved_storeys: None,
            dwellings: vec![],
            detached_family: None,
            storefront: None,
        };
        let incoming = shop_window_axis(&plan, &floor, 73, a, b).unwrap();
        assert!(incoming.distance(Vec3::NEG_Z) < 0.00001);
        floor
            .cells
            .iter_mut()
            .find(|c| c.point == Point::new(0, -1))
            .unwrap()
            .kind = FloorCellKind::Wall;
        assert!(shop_window_axis(&plan, &floor, 73, a, b).is_none());
        floor.level = -1;
        assert!(shop_window_axis(&plan, &floor, 73, a, b).is_none());
    }

    #[test]
    fn sales_border_meets_the_floor_but_stays_behind_the_outer_wall() {
        for (idx, (dx, dz)) in SIDES.into_iter().enumerate() {
            let mut flags = [false; 4];
            flags[idx] = true;
            let mut s = Batch::default();
            sales_border(&mut s, Vec3::ZERO, flags, false);
            let normal = Vec3::new(dx as f32, 0., dz as f32);
            let p = s.positions.iter().copied().map(Vec3::from_array);
            assert_eq!(s.positions.len(), 3 * 24);
            assert!(p.clone().all(|v| v.dot(normal) <= 0.331 && v.y <= 0.023));
            assert!(p.clone().any(|v| (v.dot(normal) + 0.50).abs() < 0.0001));
            assert!(p.clone().any(|v| v.dot(normal) > 0.28));
        }
        let mut s = Batch::default();
        sales_border(&mut s, Vec3::ZERO, [false; 4], false);
        assert!(s.positions.is_empty());
    }

    #[test]
    fn door_casing_clears_a_standing_person_and_stays_in_the_reveal() {
        for out in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            let mut shell = Batch::default();
            sales_portal(&mut shell, Vec3::ZERO, out, 3.07);
            assert_eq!(shell.positions.len(), 24 * 9);
            for piece in shell.positions.chunks_exact(24) {
                let p = piece.iter().copied().map(Vec3::from_array);
                let along = Vec3::Y.cross(out);
                assert!(p.clone().all(|v| (0.17..0.5).contains(&v.dot(out))));
                assert!(
                    p.clone().all(|v| v.y >= 2.12)
                        || p.clone().all(|v| v.dot(along) > 0.43)
                        || p.clone().all(|v| v.dot(along) < -0.43)
                );
            }
        }
    }

    #[test]
    fn market_prints_and_corner_rails_respect_the_actual_glazing() {
        use worldgen::storeys::FloorCell;
        let door = Point::new(1, 0);
        let a = Point::new(2, 1);
        let mut floor = FloorPlan {
            level: 0,
            cells: vec![],
            edges: vec![],
            props: vec![],
        };
        for x in 0..=8 {
            for y in 0..=8 {
                let point = Point::new(x, y);
                let kind = if point == door {
                    FloorCellKind::Door
                } else if matches!(x, 0 | 8) || matches!(y, 0 | 8) {
                    FloorCellKind::Wall
                } else {
                    FloorCellKind::Room(RoomKind::Retail)
                };
                floor.cells.push(FloorCell { point, kind });
            }
        }
        floor.cells.sort_by_key(|c| c.point);
        let plan = BuildingPlan {
            id: door,
            kind: BuildingKind::Shop,
            storeys: 1,
            door,
            supply: a,
            tiles: floor.cells.iter().map(|c| c.point).collect(),
            room_tiles: vec![],
            props: vec![],
            resolved_storeys: None,
            dwellings: vec![],
            detached_family: None,
            storefront: None,
        };
        for x in [0, 8] {
            for y in [0, 8] {
                let [u, v] = sales_corner(&floor, Point::new(x, y)).unwrap();
                assert_eq!(u.dot(v), 0.);
                let mut batch = Batch::default();
                panel(
                    &mut batch,
                    Vec3::ZERO,
                    u,
                    0.81,
                    PanelEnd::Corner {
                        toward: v,
                        returns: false,
                    },
                );
                panel(
                    &mut batch,
                    Vec3::ZERO,
                    v,
                    0.81,
                    PanelEnd::Corner {
                        toward: u,
                        returns: true,
                    },
                );
                for p in batch.positions.iter().copied().map(Vec3::from_array) {
                    assert!(p.y < 0.85 && p.y >= -0.0001);
                    assert!(p.x.abs() <= 0.501 && p.z.abs() <= 0.501);
                    assert!(p.dot(u) > 0.19 || p.dot(v) > 0.19);
                }
            }
        }
        for seed in [42, 73, 573114] {
            let shell = |till| {
                build_archviz_shell(
                    &plan,
                    stairwell::Deck {
                        floor: &floor,
                        above: None,
                        below_view: false,
                    },
                    seed,
                    3.07,
                    |p| Vec3::new(p.x as f32, 0., p.y as f32),
                    (|_| false, |_| false),
                    &BTreeSet::new(),
                    till,
                )
            };
            assert!(shell(None).diegetic_signs.is_empty());
            let batch = shell(Some(a));
            assert_eq!(batch.diegetic_signs.len(), 2);
            let glazing = wall_glazing(&plan, &floor, seed, 3.07);
            for sign in &batch.diegetic_signs {
                let p = Point::new(
                    sign.position.x.round() as i32,
                    sign.position.z.round() as i32,
                );
                assert_eq!(floor.cell(p), Some(FloorCellKind::Wall));
                let (side, opening) = glazing(p);
                assert!(opening.is_none());
                let (dx, dz) = side.unwrap();
                let out = Vec3::new(dx as f32, 0., dz as f32);
                assert!((sign.rotation * Vec3::Z).dot(out) < -0.999);
                let offset = sign.position - Vec3::new(p.x as f32, 0., p.y as f32);
                assert!((0.22..0.23).contains(&offset.dot(out)));
                assert!(
                    offset.y - sign.height_m * 0.5 > 1.0 && offset.y + sign.height_m * 0.5 < 2.2
                );
            }
        }
        let p = Point::new(1, 1);
        floor.cells.iter_mut().find(|c| c.point == p).unwrap().kind = FloorCellKind::Wall;
        assert!(sales_corner(&floor, Point::new(0, 0)).is_none());
    }

    #[test]
    fn sales_lining_stays_in_the_wall_and_keeps_the_main_aperture_clear() {
        for normal in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            for opening in [None, Some((0.92, 2.55))] {
                let mut batch = Batch::default();
                let base = Vec3::new(-7., 31., 9.);
                sales_lining(&mut batch, base, normal, 3.07, opening);
                assert_eq!(
                    batch.positions.len(),
                    24 * if opening.is_some() { 17 } else { 8 }
                );
                for part in batch.positions.chunks_exact(24) {
                    let verts = part.iter().map(|v| Vec3::from_array(*v) - base);
                    let along = Vec3::Y.cross(normal);
                    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
                    for v in verts {
                        let p = Vec2::new(v.dot(along), v.y);
                        assert!(p.x.abs() <= 0.501 && (-0.0001..3.07).contains(&p.y));
                        assert!((0.15..0.51).contains(&v.dot(normal)));
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                    if opening.is_some() {
                        assert!(hi.y <= 1.00 || lo.y >= 2.15 || hi.x <= -0.40 || lo.x >= 0.40);
                    } else {
                        assert!(hi.y < 0.86)
                    }
                }
            }
        }
    }
}
