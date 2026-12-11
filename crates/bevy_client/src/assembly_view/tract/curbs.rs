//! Round exposed sidewalk and path corners inside their existing metre cells.
use bevy::math::{Vec2, Vec3};
use worldgen::regional::TractTile;

use super::{Batch, Grounds, PAVEMENT_HEIGHT, Point, SIDES, Site, Tint};

const CORNERS: [Vec2; 4] = [
    Vec2::new(-0.5, -0.5),
    Vec2::new(-0.5, 0.5),
    Vec2::new(0.5, 0.5),
    Vec2::new(0.5, -0.5),
];
const NEIGHBORS: [(i32, i32); 4] = [(0, -1), (-1, 0), (0, 1), (1, 0)];
const RADIUS: f32 = 0.36;
const JOIN_RADIUS: f32 = 0.42;
const ARC_SEGMENTS: usize = 6;

#[derive(Clone, Copy, Eq, PartialEq)]
enum Backing {
    Road,
    Verge,
}

fn backing(tile: Option<TractTile>) -> Option<Backing> {
    match tile? {
        TractTile::Street => Some(Backing::Road),
        TractTile::Meadow | TractTile::Lawn => Some(Backing::Verge),
        _ => None,
    }
}

fn curb_exposed(tile: Option<TractTile>) -> bool {
    !matches!(
        tile,
        Some(
            TractTile::Sidewalk
                | TractTile::ParkBench { .. }
                | TractTile::PavilionPost
                | TractTile::Path
                | TractTile::Door
                | TractTile::Room(_)
        )
    )
}

pub(super) fn draw(
    batch: &mut Batch,
    site: &Site<'_>,
    cell: Point,
    top: Vec3,
    skin: &Grounds,
    finish: Tint,
    cuts: [[f32; 2]; 4],
) -> bool {
    let near = NEIGHBORS.map(|(x, y)| Point::new(cell.x + x, cell.y + y));
    if near.iter().any(|&point| site.crossing(point).is_some()) {
        return false;
    }
    let neighbors = near.map(|point| site.tile(point));
    let corners: [Option<Backing>; 4] = std::array::from_fn(|index| {
        let side = backing(neighbors[index])?;
        (backing(neighbors[(index + 1) % 4]) == Some(side)).then_some(side)
    });
    if corners.iter().all(Option::is_none) {
        return false;
    }

    let at = |point: Vec2, y: f32| top + Vec3::new(point.x, y, point.y);
    let rings: [Vec<Vec2>; 4] = std::array::from_fn(|index| {
        if corners[index].is_some() {
            arc(index, RADIUS).into()
        } else {
            vec![CORNERS[index]]
        }
    });
    let ring: Vec<_> = rings.iter().flatten().map(|&point| at(point, 0.)).collect();
    fan(batch, &ring, finish);

    let fascia = |batch: &mut Batch, start: Vec2, end: Vec2| {
        let first = batch.colors.len();
        batch.face(
            [
                at(start, 0.),
                at(start, -PAVEMENT_HEIGHT),
                at(end, -PAVEMENT_HEIGHT),
                at(end, 0.),
            ],
            skin.curb,
        );
        // Bake vertical contact AO at road gutter (0.65 at bottom, 0.78 at top edge).
        for (idx, ao) in [(0, 0.78), (1, 0.65), (2, 0.65), (3, 0.78)] {
            if let Some(c) = batch.colors.get_mut(first + idx) {
                c[0] *= ao;
                c[1] *= ao;
                c[2] *= ao;
            }
        }
    };
    for index in 0..4 {
        let current = &rings[index];
        let next = (index + 1) % 4;
        if let Some(under) = corners[index] {
            let base = match under {
                Backing::Road => skin.road,
                Backing::Verge => skin.lawn,
            };
            // That arc's outside wedge is the road or verge below the curb.
            let toe: Vec<_> = std::iter::once(at(CORNERS[index], -PAVEMENT_HEIGHT))
                .chain(
                    current
                        .iter()
                        .rev()
                        .map(|&point| at(point, -PAVEMENT_HEIGHT)),
                )
                .collect();
            fan(batch, &toe, base);
            for pair in current.windows(2) {
                fascia(batch, pair[0], pair[1]);
            }
        }
        if curb_exposed(neighbors[next]) {
            let side = (4 - next) % 4;
            let (start, end) =
                clip_fascia(*current.last().unwrap(), rings[next][0], side, cuts[side]);
            fascia(batch, start, end);
        }
    }
    true
}

pub(super) fn inside_corners(cell: Point, walk: impl Fn(Point) -> Option<TractTile>) -> [bool; 4] {
    std::array::from_fn(|index| {
        let (ax, az) = NEIGHBORS[index];
        let (bx, bz) = NEIGHBORS[(index + 1) % 4];
        let signed = |x, z| walk(Point::new(cell.x + x, cell.y + z));
        has_path_join([signed(ax, az), signed(bx, bz), signed(ax + bx, az + bz)])
    })
}

/// The neighboring lawn's infill owns the curb where it meets this cell.
pub(super) fn covered_ends(side: usize, corners: [bool; 4]) -> [f32; 2] {
    let (x, z) = SIDES[side];
    let inward = Vec2::new(-x as f32, -z as f32);
    let across = Vec2::new(-z as f32, x as f32);
    [-1., 1.].map(|end| {
        let corner = (inward + across * end) * 0.5;
        if CORNERS
            .iter()
            .zip(corners)
            .any(|(&at, fits)| at == corner && fits)
        {
            JOIN_RADIUS
        } else {
            0.
        }
    })
}

fn clip_fascia(
    start: Vec2,
    end: Vec2,
    side: usize,
    [negative, positive]: [f32; 2],
) -> (Vec2, Vec2) {
    let (x, z) = SIDES[side];
    let tangent = Vec2::new(-z as f32, x as f32);
    (
        start - tangent * (start.dot(tangent) - (0.5 - positive)).max(0.),
        end + tangent * ((-0.5 + negative) - end.dot(tangent)).max(0.),
    )
}

/// Widen the inside corner where two signed walks already meet at the same grade.
pub(super) fn join_inner(batch: &mut Batch, base: Vec3, path: Tint, curb: Tint, joins: [bool; 4]) {
    for (index, (corner, fits)) in CORNERS.into_iter().zip(joins).enumerate() {
        if !fits {
            continue;
        }
        let position = |p: Vec2| base + Vec3::new(p.x, PAVEMENT_HEIGHT, p.y);
        let rim = arc(index, JOIN_RADIUS).map(position);
        let mut top = [position(corner); ARC_SEGMENTS + 2];
        top[1..].copy_from_slice(&rim);
        top[1..].reverse();
        fan(batch, &top, path);
        let grade = Vec3::Y * PAVEMENT_HEIGHT;
        for pair in rim.windows(2) {
            batch.face([pair[1], pair[1] - grade, pair[0] - grade, pair[0]], curb);
        }
    }
}

fn has_path_join(neighbors: [Option<TractTile>; 3]) -> bool {
    neighbors
        .iter()
        .all(|tile| matches!(tile, Some(TractTile::Path | TractTile::Sidewalk)))
        && neighbors.contains(&Some(TractTile::Path))
}

fn arc(index: usize, radius: f32) -> [Vec2; ARC_SEGMENTS + 1] {
    let corner = CORNERS[index];
    let center = corner * (1. - 2. * radius);
    let entry = corner - (corner - CORNERS[(index + 3) % 4]) * radius;
    let exit = corner + (CORNERS[(index + 1) % 4] - corner) * radius;
    std::array::from_fn(|step| match step {
        0 => entry,
        ARC_SEGMENTS => exit,
        _ => {
            let theta = std::f32::consts::FRAC_PI_2 * step as f32 / ARC_SEGMENTS as f32;
            center + (entry - center) * theta.cos() + (exit - center) * theta.sin()
        }
    })
}

fn fan(batch: &mut Batch, ring: &[Vec3], tint: Tint) {
    let first = batch.positions.len() as u32;
    for &point in ring {
        batch.positions.push(point.to_array());
        batch.normals.push([0., 1., 0.]);
        batch.colors.push(tint);
    }
    for edge in 1..ring.len() as u32 - 1 {
        batch
            .indices
            .extend([first, first + edge, first + edge + 1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_rounded_curb_stays_inside_its_tile_and_meets_both_straight_edges() {
        for (index, corner) in CORNERS.into_iter().enumerate() {
            let points = arc(index, RADIUS);
            assert!(points.iter().all(|p| p.abs().max_element() <= 0.5));
            assert_eq!(points[0].abs().max_element(), 0.5);
            assert_eq!(points[ARC_SEGMENTS].abs().max_element(), 0.5);
            assert!(points.iter().all(|p| p.distance(corner) > 0.));
        }
    }

    #[test]
    fn inside_join_only_extends_paving_already_connected_on_three_sides() {
        let lawn = Point::new(-24, -24);
        let mut batch = Batch::default();
        let draw = |batch: &mut Batch, diagonal| {
            let corners = inside_corners(lawn, |p| match (p.x - lawn.x, p.y - lawn.y) {
                (0, -1) => Some(TractTile::Sidewalk),
                (-1, 0) => Some(TractTile::Path),
                (-1, -1) => diagonal,
                _ => None,
            });
            join_inner(batch, Vec3::ZERO, [1.; 4], [0.4; 4], corners);
        };
        draw(&mut batch, Some(TractTile::Street));
        assert!(batch.positions.is_empty());
        draw(&mut batch, Some(TractTile::Sidewalk));
        assert!(batch.positions.iter().all(|p| {
            (-0.5..=-0.5 + JOIN_RADIUS).contains(&p[0])
                && (-0.5..=-0.5 + JOIN_RADIUS).contains(&p[2])
        }));
        let top = &batch.positions[..ARC_SEGMENTS + 2];
        assert!(top.iter().all(|p| p[1] == PAVEMENT_HEIGHT));
        assert_eq!(top[1], [-0.5, PAVEMENT_HEIGHT, -0.5 + JOIN_RADIUS]);
        assert_eq!(
            top[ARC_SEGMENTS + 1],
            [-0.5 + JOIN_RADIUS, PAVEMENT_HEIGHT, -0.5]
        );
        let corner = Vec3::from_array(top[0]);
        assert!(top[1..].windows(2).all(|pair| {
            let first = Vec3::from_array(pair[0]) - corner;
            let second = Vec3::from_array(pair[1]) - corner;
            first.cross(second).y > 0.
        }));
    }

    #[test]
    fn each_join_replaces_both_straight_curbs_up_to_its_arc() {
        for corner in 0..CORNERS.len() {
            let joins = std::array::from_fn(|index| index == corner);
            let arc = arc(corner, JOIN_RADIUS);
            let mut attachments = 0;
            for (side, (x, z)) in SIDES.into_iter().enumerate() {
                let cuts = covered_ends(side, joins);
                let outward = Vec2::new(x as f32, z as f32);
                let along = Vec2::new(-outward.y, outward.x);
                let (start, end) =
                    clip_fascia(0.5 * (outward + along), 0.5 * (outward - along), side, cuts);
                if cuts == [0.; 2] {
                    assert_eq!(start.distance(end), 1.);
                    continue;
                }
                assert!((start.distance(end) - (1. - JOIN_RADIUS)).abs() < 1e-6);
                let junction = if cuts[0] > 0. { end } else { start } - outward;
                assert!(
                    junction
                        .distance(arc[0])
                        .min(junction.distance(arc[ARC_SEGMENTS]))
                        < 1e-6
                );
                attachments += 1;
            }
            assert_eq!(attachments, 2);
        }
    }
}
