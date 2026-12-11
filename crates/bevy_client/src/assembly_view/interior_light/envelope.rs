//! The visible cutaway can drop a near wall without opening a hole for the sun.
use super::*;
use crate::assembly_view::upper_windows::{HALF_WIDTH, HEAD, SILL};
use std::collections::BTreeMap;

pub(super) struct Envelope {
    pub shell: Batch,
    pub doors: BTreeMap<Point, Batch>,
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
    let venue = b.civic_venue();
    let cadence = worldgen::windows::window_cadence(seed, b.id);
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
