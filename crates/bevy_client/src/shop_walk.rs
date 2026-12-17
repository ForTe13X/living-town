//! A room showcase can face away from the counter. During ordinary shopping,
//! follow the interpolated player within an actual aisle on the current floor.
use super::{here, in_shop};
use crate::Expedition;
use bevy::prelude::*;
use worldgen::{
    Point, RoomKind,
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

// Invalidated by a step, a restore or leaving the automatic perspective view.
pub type Cache = Option<(u64, StoreyPosition, Option<Vec2>)>;

pub(crate) fn pose(exp: &Expedition, anchor: Vec3, cache: &mut Cache) -> Option<Transform> {
    if exp.force_exterior
        || exp.camera_focus.is_some()
        || exp.studio_camera_offset.is_some()
        || exp.archviz_yaw_deg.is_some()
        || exp.camera_orbit_deg.abs() > 0.01
        || exp.archviz_pitch_deg.abs() > 0.01
        || (exp.archviz_eye_height_m - 1.55).abs() > 0.01
        || !in_shop(exp)
    {
        *cache = None;
        return None;
    }
    let at = here(&exp.world);
    if cache.is_none_or(|(epoch, p, _)| epoch != exp.view_restore_epoch || p != at) {
        let floor = exp.world.active_interior()?.floor(at.level)?;
        let offset = if floor.cell(at.point) == Some(FloorCellKind::Room(RoomKind::Retail)) {
            let prev = cache
                .filter(|&(epoch, p, _)| {
                    epoch == exp.view_restore_epoch
                        && at.level == p.level
                        && crate::manhattan(p.point, at.point) == 1
                })
                .and_then(|(_, p, off)| {
                    Some(
                        off? + Vec2::new(
                            (p.point.x - at.point.x) as f32,
                            (p.point.y - at.point.y) as f32,
                        ),
                    )
                });
            let occupants: Vec<_> = exp
                .world
                .observed_site_positions()
                .map(|(_, point)| point)
                .collect();
            let occupied = |p| occupants.contains(&p);
            prev.filter(|delta| {
                can_pan(floor, at.point, *delta, occupied)
                    && overlaps(at.point, *delta, &occupied) <= 0.01
            })
            .or_else(|| choose(floor, at.point, prev, occupied))
        } else {
            None
        };
        *cache = Some((exp.view_restore_epoch, at, offset));
    }
    let delta = cache.as_ref()?.2?;
    let tile = (crate::ground(at.point) - crate::ground(exp.render_origin)).xz();
    let to_eye = tile + delta - anchor.xz();
    Some(compose(
        anchor,
        if to_eye.length_squared() > 1. {
            to_eye
        } else {
            delta
        },
    ))
}

fn compose(anchor: Vec3, offset: Vec2) -> Transform {
    let wide = ((offset.length() - 1.1) / 1.65).clamp(0., 1.);
    let eye = anchor + Vec3::new(offset.x, 1.80 + 0.20 * wide, offset.y);
    Transform::from_translation(eye).looking_at(anchor + Vec3::Y * (1.47 - 0.38 * wide), Vec3::Y)
}

// Prefer a pan from a fixed position over reversing angles on consecutive
// steps. Re-check the whole line on a new tile. At most 24 samples, and
// floor lookups only on crossings. Never pan through a thin partition.
fn can_pan(floor: &FloorPlan, home: Point, delta: Vec2, occupied: impl Fn(Point) -> bool) -> bool {
    if !(2.2..=4.4).contains(&delta.length()) {
        return false;
    }
    let mut prev = home;
    for i in 1..=24 {
        let sample = (delta * (i as f32 / 24.)).round().as_ivec2();
        let p = Point::new(home.x + sample.x, home.y + sample.y);
        if p == prev {
            continue;
        }
        if occupied(p) || !clear(floor, prev, p) {
            return false;
        }
        prev = p;
    }
    true
}

fn clear(floor: &FloorPlan, prev: Point, next: Point) -> bool {
    let open = |a, b| {
        floor.cell(b) == Some(FloorCellKind::Room(RoomKind::Retail))
            && floor.edge_between(a, b).is_none()
            && !floor.props.iter().any(|p| p.point == b)
    };
    if prev.x == next.x || prev.y == next.y {
        open(prev, next)
    } else {
        [Point::new(prev.x, next.y), Point::new(next.x, prev.y)]
            .into_iter()
            .all(|corner| open(prev, corner) && open(corner, next))
    }
}

// Horizontal coordinates at the player's plane. In a diagonal view the
// player can be unobstructed while one neighbor completely hides another.
// There are at most four possible speakers. Evaluate on entry or a step.
fn overlaps(home: Point, eye: Vec2, occupied: &impl Fn(Point) -> bool) -> f32 {
    let depth = eye.length();
    let normal = eye.normalize_or_zero();
    let mut marks = [(0., 0.194); 5];
    let mut count = 1;
    let mut worst = 0.0_f32;
    for v in [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y] {
        if !occupied(Point::new(home.x + v.x as i32, home.y + v.y as i32)) {
            continue;
        }
        let scale = depth / (depth - v.dot(normal)).max(0.15);
        let x = normal.perp_dot(v) * scale;
        let radius = 0.17 * scale;
        // Leave the outer tenth of the walking view clear.
        worst = worst.max(x.abs() + radius - 0.624 * depth);
        for &(other, width) in &marks[..count] {
            worst = worst.max(radius + width + 0.09 - (x - other).abs());
        }
        marks[count] = (x, radius);
        count += 1;
    }
    worst.clamp(0., 0.6)
}

fn choose(
    floor: &FloorPlan,
    at: Point,
    previous: Option<Vec2>,
    occupied: impl Fn(Point) -> bool,
) -> Option<Vec2> {
    // Eight short rays on entry, then reuse the result. Both sides of a
    // diagonal have to be open. Thin edges are partitions even when the
    // tiles either side have the same room label.
    let mut best = None;
    let mut high = f32::NEG_INFINITY;
    for (x, z) in [
        (1, 1),
        (-1, 1),
        (0, 1),
        (1, 0),
        (-1, 0),
        (1, -1),
        (-1, -1),
        (0, -1),
    ] {
        let d = Vec2::new(x as f32, z as f32);
        let mut prev = at;
        let mut crowded = false;
        for steps in 1..=3 {
            let next = Point::new(prev.x + x, prev.y + z);
            if !clear(floor, prev, next) {
                break;
            }
            crowded |= occupied(next);
            let axis = d.normalize();
            let distance = (d.length() * steps as f32 + 0.18).min(3.08);
            let keep = previous.map_or(0., |v| axis.dot(v.normalize_or_zero()).max(0.).powi(4));
            let score = distance + keep * 1.36 + 0.13 * axis.y
                - overlaps(at, axis * distance, &occupied).min(0.28) * 20.
                - if crowded { 3.4 } else { 0. };
            if score > high {
                best = Some(axis * distance);
                high = score;
            }
            if distance >= 3.08 {
                break;
            }
            prev = next;
        }
    }
    // When a wall closes two sides of the junction, a 45 degree ray
    // can stack both residents. Try a shallow view down the aisle only
    // if the current winner would lose a face. Use the same corner tests.
    if best.is_some_and(|eye| overlaps(at, eye, &occupied) > 0.01) {
        for x in [-1., 1.] {
            for y in [-1., 1.] {
                for d in [Vec2::new(x * 0.84, y * 0.54), Vec2::new(x * 0.54, y * 0.84)] {
                    let axis = d.normalize();
                    for distance in [3.08, 2.36] {
                        let eye = axis * distance;
                        let score = distance
                            + previous
                                .map_or(0., |v| axis.dot(v.normalize_or_zero()).max(0.).powi(4))
                                * 1.36
                            + 0.13 * axis.y
                            - overlaps(at, eye, &occupied).min(0.28) * 20.;
                        if score > high && can_pan(floor, at, eye, &occupied) {
                            best = Some(eye);
                            high = score;
                        }
                    }
                }
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::{FloorCell, FloorEdge, FloorEdgeKind};
    fn aisle(cells: &[(i32, i32)]) -> FloorPlan {
        let mut cells: Vec<_> = cells
            .iter()
            .map(|&(x, z)| FloorCell {
                point: Point::new(x, z),
                kind: FloorCellKind::Room(RoomKind::Retail),
            })
            .collect();
        cells.sort_by_key(|c| c.point);
        FloorPlan {
            level: 0,
            edges: vec![],
            props: vec![],
            cells,
        }
    }
    #[test]
    fn pan_holds_the_same_station_until_an_edge_or_person_intervenes() {
        let mut floor = aisle(&[
            (0, 0),
            (0, 1),
            (0, 2),
            (0, 3),
            (1, 0),
            (1, 1),
            (1, 2),
            (1, 3),
        ]);
        let previous = Point::new(0, 0);
        let now = Point::new(1, 0);
        let eye = Vec2::new(0., 3.08);
        assert!(can_pan(&floor, previous, eye, |_| false));
        assert!(can_pan(&floor, now, eye - Vec2::X, |_| false));
        assert!(!can_pan(&floor, now, eye - Vec2::X, |p| p.y == 2));
        floor.edges.push(FloorEdge {
            a: now,
            b: Point::new(1, 1),
            kind: FloorEdgeKind::Wall,
        });
        assert!(!can_pan(&floor, now, eye - Vec2::X, |_| false));
    }
    #[test]
    fn never_peeks_through_corners_or_thin_partitions() {
        let home = Point::new(0, 0);
        let mut floor = aisle(&[(0, 0), (1, 1), (2, 2), (1, 0)]);
        let east = Point::new(1, 0);
        let offset = choose(&floor, home, None, |_| false).unwrap();
        assert!(offset.x > 1.0 && offset.y.abs() < 1e-4);
        floor.edges.push(FloorEdge {
            a: home,
            b: east,
            kind: FloorEdgeKind::Window,
        });
        assert!(choose(&floor, home, None, |_| false).is_none());
    }
    #[test]
    fn follow_separates_two_possible_speakers_on_the_corner() {
        let cells: Vec<_> = (-3..=3)
            .flat_map(|x| (-3..=3).map(move |z| (x, z)))
            .collect();
        let floor = aisle(&cells);
        let home = Point::new(0, 0);
        for x in [-1, 1] {
            for z in [-1, 1] {
                let occupied = |p| p == Point::new(x, 0) || p == Point::new(0, z);
                let bad = Vec2::new(-2. * x as f32, 2. * z as f32);
                assert!(overlaps(home, bad, &occupied) > 0.06);
                let station = choose(&floor, home, Some(bad), occupied).unwrap();
                assert_eq!(overlaps(home, station, &occupied), 0.);
                assert!(can_pan(&floor, home, station, occupied));
            }
        }
    }
    #[test]
    fn turn_in_a_one_sided_aisle_still_shows_both_neighbors() {
        let cells: Vec<_> = (-3..=1)
            .flat_map(|x| (0..=3).map(move |y| (x, y)))
            .collect();
        let floor = aisle(&cells);
        let home = Point::new(0, 0);
        let occupied = |p| p == Point::new(1, 0) || p == Point::new(0, 1);
        let station = choose(&floor, home, None, occupied).unwrap();
        assert!(can_pan(&floor, home, station, occupied));
        assert!(overlaps(home, station, &occupied) < 0.02, "{station:?}");
    }
    #[test]
    fn follow_avoids_people_and_keeps_head_and_chest_in_view() {
        let home = Point::new(0, 0);
        let floor = aisle(&[(0, 0), (0, -1), (0, -2), (0, 1), (0, 2), (0, 3)]);
        let front = choose(&floor, home, None, |_| false).unwrap();
        assert!(front.y > 3.);
        let back = choose(&floor, home, None, |p| p.y == 1).unwrap();
        assert!(back.y < -2.);
        let sticky = choose(&floor, home, Some(back), |_| false).unwrap();
        assert_eq!(back, sticky);
        let player = Vec3::new(2.3, 44.52, 12.7);
        for offset in [front, back, Vec2::X * 1.18, Vec2::NEG_X * 1.59] {
            let pose = compose(player, offset);
            for h in [1.23, 1.84] {
                let relative = pose.rotation.inverse() * (player + Vec3::Y * h - pose.translation);
                assert!(
                    relative.z < 0. && relative.y.abs() < -relative.z * 23f32.to_radians().tan()
                );
            }
        }
    }
}
