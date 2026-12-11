//! Shape the fitted gateway paving around the same body that claimed its tiles.
use std::collections::BTreeMap;

use bevy::math::DVec2;
use worldgen::{
    CHUNK_SIZE, ChunkCoord, Point, Terrain,
    regional::{AirportLinkGeometryPose, AirportLinkLine, RegionalWorld},
};

use super::super::{Batch, ChunkGeometry, Surface, Tint, color};

const HALF_LENGTH: f64 = 3.05;
const HALF_WIDTH: f64 = 1.09;
const GRID: usize = 8;
// Allow for the short gap between fitted poses and grid vertices.
const ASPHALT: f64 = 0.22;
const SHOULDER: f64 = 0.43;
// Bounding circle of the widest padded body, plus half a cell on either axis.
const REACH: f64 = 4.32;

#[derive(Clone, Copy)]
struct Body {
    center: DVec2,
    forward: DVec2,
    right: DVec2,
}

impl From<AirportLinkGeometryPose> for Body {
    fn from(pose: AirportLinkGeometryPose) -> Self {
        let forward = DVec2::from_array(pose.forward.map(f64::from));
        Self {
            center: DVec2::from_array(pose.position.map(f64::from)),
            forward,
            right: DVec2::new(-forward.y, forward.x),
        }
    }
}

impl Body {
    fn distance(self, point: DVec2) -> f64 {
        let delta = point - self.center;
        (self.forward.dot(delta).abs() - HALF_LENGTH).max(self.right.dot(delta).abs() - HALF_WIDTH)
    }
}

fn gateway_bodies(line: &AirportLinkLine) -> impl Iterator<Item = Body> + '_ {
    let gate = line.stops[0].lane_index;
    let handoffs = line.gateway_handoffs();
    let approach = handoffs.arrival.first().zip(handoffs.departure.first());
    approach.into_iter().flat_map(move |(arrival, exit)| {
        let len = line.lane.len();
        let incoming = (gate + len - arrival.lane_index) % len;
        let outgoing = (exit.lane_index + len - gate) % len;
        let count = incoming + outgoing;
        (0..=GRID * count).map(move |step| {
            let i = (arrival.lane_index + step / GRID) % len;
            line.pose(i, (step % GRID) as f32 / GRID as f32).into()
        })
    })
}

fn grid_origin(point: Point) -> DVec2 {
    DVec2::new(f64::from(point.x), f64::from(point.y))
}

enum Paving {
    Turnout(Terrain),
    Verge,
}

fn paving_at(region: &RegionalWorld, point: Point, extend_verge: bool) -> Option<Paving> {
    if let Some(soil) = region.airport_link_soil_at(point) {
        return Some(Paving::Turnout(soil));
    }
    if !extend_verge {
        return None;
    }

    // The fitted sweep reserves cells for the vehicle. The thin finish may
    // continue onto adjoining bare ground so that width does not end at the
    // boundary of that reservation. Each tile retains its ordinary backing.
    let beside_turnout = (-1..=1).any(|x| {
        (-1..=1).any(|z| {
            let neighbor = Point::new(point.x + x, point.y + z);
            region.airport_link_soil_at(neighbor).is_some()
        })
    });
    if !beside_turnout
        || region.airport_link_surface_at(point).is_some()
        || region.airport_at(point).is_some()
    {
        return None;
    }
    let tile = region.tile(point);
    (tile.feature.is_none()
        && matches!(tile.terrain, Terrain::Grass | Terrain::Sand)
        && !region.ground_detail_blocks_at(point))
    .then_some(Paving::Verge)
}

pub(super) fn draw(
    geom: &mut ChunkGeometry,
    region: &RegionalWorld,
    coord: ChunkCoord,
    extend_verge: bool,
) -> BTreeMap<Point, Terrain> {
    let origin = coord.origin();
    let min = grid_origin(origin) - DVec2::ONE;
    let max = grid_origin(origin) + DVec2::splat(f64::from(CHUNK_SIZE));
    let mut tiles = BTreeMap::<Point, Option<(Paving, Vec<Body>)>>::new();
    for body in region.airport_links().flat_map(gateway_bodies) {
        let a = (body.center - DVec2::splat(REACH)).ceil().max(min);
        let b = (body.center + DVec2::splat(REACH)).floor().min(max);
        for x in a.x as i32..=b.x as i32 {
            for z in a.y as i32..=b.y as i32 {
                let point = Point::new(x, z);
                let tile = tiles.entry(point).or_insert_with(|| {
                    paving_at(region, point, extend_verge).map(|paving| (paving, Vec::new()))
                });
                if let Some((_, bodies)) = tile {
                    bodies.push(body);
                }
            }
        }
    }

    let mut soils = BTreeMap::new();
    for (point, tile) in tiles {
        let Some((paving, bodies)) = tile else {
            continue;
        };
        let field = TileField::sample(point, &bodies);
        if !field.has_finish() {
            continue;
        }
        if let Paving::Turnout(soil) = paving {
            soils.insert(point, soil);
        }
        if point.chunk() != coord {
            continue;
        }
        let solid_asphalt = field.fills_tile(ASPHALT);
        for (surface, distance, height, tint) in [
            (
                Surface::Gravel,
                SHOULDER,
                0.012,
                color([0.43, 0.405, 0.344], 1.),
            ),
            (
                Surface::Asphalt,
                ASPHALT,
                0.026,
                color([0.38, 0.41, 0.41], 1.),
            ),
        ] {
            if surface == Surface::Gravel && solid_asphalt {
                continue;
            }
            let batch = if geom.habitat_trees {
                geom.ground_surfaces.with(surface)
            } else {
                &mut geom.ground
            };
            field.faces(distance, |corners| {
                append(batch, corners, origin, height, tint)
            });
        }
    }
    soils
}

#[derive(Clone, Copy)]
struct Sample {
    point: DVec2,
    distance: f64,
}

struct TileField([[Sample; GRID + 1]; GRID + 1]);

impl TileField {
    fn sample(point: Point, bodies: &[Body]) -> Self {
        let corner = grid_origin(point) - DVec2::splat(0.5);
        Self(std::array::from_fn(|z| {
            std::array::from_fn(|x| {
                let point = corner + DVec2::new(x as f64, z as f64) / GRID as f64;
                let distance = bodies
                    .iter()
                    .map(|body| body.distance(point))
                    .fold(f64::INFINITY, f64::min);
                Sample { point, distance }
            })
        }))
    }

    fn has_finish(&self) -> bool {
        self.reaches(SHOULDER)
    }

    fn reaches(&self, distance: f64) -> bool {
        self.0
            .iter()
            .flatten()
            .any(|sample| sample.distance < distance)
    }

    fn fills_tile(&self, distance: f64) -> bool {
        self.0
            .iter()
            .flatten()
            .all(|sample| sample.distance <= distance)
    }

    fn faces(&self, distance: f64, mut draw: impl FnMut(&[DVec2])) {
        if self.fills_tile(distance) {
            draw(&[
                self.0[0][0].point,
                self.0[GRID][0].point,
                self.0[GRID][GRID].point,
                self.0[0][GRID].point,
            ]);
            return;
        }
        if !self.reaches(distance) {
            return;
        }
        for z in 0..GRID {
            for x in 0..GRID {
                let [a, b, c, d] = [
                    self.0[z][x],
                    self.0[z + 1][x],
                    self.0[z + 1][x + 1],
                    self.0[z][x + 1],
                ];
                for triangle in [[a, b, c], [a, c, d]] {
                    let mut face = [DVec2::ZERO; 4];
                    let count = clip(triangle, distance, &mut face);
                    if count >= 3 {
                        draw(&face[..count]);
                    }
                }
            }
        }
    }
}

fn clip(triangle: [Sample; 3], threshold: f64, output: &mut [DVec2; 4]) -> usize {
    let mut previous = triangle[2];
    let mut count = 0;
    for next in triangle {
        if (previous.distance < threshold && next.distance > threshold)
            || (previous.distance > threshold && next.distance < threshold)
        {
            let (inside, outside) = if previous.distance < threshold {
                (previous, next)
            } else {
                (next, previous)
            };
            let alpha = (threshold - inside.distance) / (outside.distance - inside.distance);
            output[count] = inside.point.lerp(outside.point, alpha);
            count += 1;
        }
        if next.distance <= threshold {
            output[count] = next.point;
            count += 1;
        }
        previous = next;
    }
    count
}

fn append(batch: &mut Batch, corners: &[DVec2], origin: Point, height: f32, tint: Tint) {
    let origin = grid_origin(origin);
    let first = batch.positions.len() as u32;
    for &corner in corners {
        let point = (corner - origin).as_vec2();
        batch.positions.push([point.x, height, point.y]);
        batch.normals.push([0., 1., 0.]);
        batch.colors.push(tint);
    }
    for i in 1..corners.len() as u32 - 1 {
        batch.indices.extend([first, first + i, first + i + 1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(center: DVec2) -> Body {
        let forward = DVec2::new(0.8, 0.6);
        Body {
            center,
            forward,
            right: DVec2::new(-0.6, 0.8),
        }
    }

    #[test]
    fn nearby_disjoint_turnout_legs_keep_the_inner_island() {
        let poses = [body(DVec2::new(-4.5, 0.)), body(DVec2::new(4.5, 0.))];
        let field = TileField::sample(Point::new(0, 0), &poses);
        assert!(!field.has_finish());
    }

    #[test]
    fn diagonal_finishes_match_across_signed_chunk_edges() {
        for (axis, a, b) in [
            (0, Point::new(CHUNK_SIZE - 1, 2), Point::new(CHUNK_SIZE, 2)),
            (1, Point::new(2, -1), Point::new(2, 0)),
        ] {
            let border = grid_origin(a)[axis] + 0.5;
            let mut center = DVec2::new(-0.25, 0.);
            center[axis] = border;
            let poses = [body(center)];
            for distance in [ASPHALT, SHOULDER] {
                let edge = |point| {
                    let mut values = Vec::new();
                    TileField::sample(point, &poses).faces(distance, |face| {
                        values.extend(
                            face.iter()
                                .filter(|p| p[axis] == border)
                                .map(|p| p[1 - axis]),
                        );
                    });
                    values.sort_by(f64::total_cmp);
                    values.dedup();
                    values
                };
                let shared = edge(a);
                assert!(shared.len() >= 2);
                assert_eq!(shared, edge(b));
                assert!(
                    shared
                        .iter()
                        .any(|value| (value * GRID as f64).fract() != 0.)
                );
            }
        }
    }
}
