//! Bend the middle of an existing urban approach between its two fixed gates.

mod rounded;

use std::collections::BTreeSet;

use crate::{Point, Terrain, region::LandUse};

use super::{RegionalWorld, TractTile, UrbanDistrict};
use crate::regional::roads::append_route;
use rounded::RoundedBend;

const GATE: usize = 12;
const SHIFT: i32 = 6;
const ROAD_WIDTH: i64 = 7;
const RESERVED_WIDTH: i64 = 11;

#[derive(Clone, Copy, Debug)]
pub struct UrbanCurveSample {
    /// Centreline distance from the first editable waypoint, in metres.
    pub along_metres: f32,
    /// Signed distance to the centreline, positive clockwise in world x/y.
    pub lateral_metres: f32,
    pub tangent: [f32; 2],
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UrbanApproachCurve {
    pub tap: usize,
    /// Two fixed gates and two interior reference points. Archived approaches
    /// use the three spans between these points as the actual centreline.
    pub waypoints: [Point; 4],
    rounded: Option<RoundedBend>,
    asphalt: Vec<Point>,
    retired: Vec<Point>,
    reserved: Vec<Point>,
    connection: Vec<Point>,
}

impl UrbanApproachCurve {
    pub fn is_rounded(&self) -> bool {
        self.rounded.is_some()
    }

    /// Asphalt cells in the edited interval, including retained asphalt.
    pub fn asphalt_cells(&self) -> &[Point] {
        &self.asphalt
    }

    pub fn retired_cells(&self) -> &[Point] {
        &self.retired
    }

    /// Clear swept envelope, including two metres beyond each asphalt edge.
    pub fn reserved_cells(&self) -> &[Point] {
        &self.reserved
    }

    /// Complete cardinal route from the first urban road tile to the loop.
    pub fn centerline(&self) -> &[Point] {
        &self.connection
    }

    pub fn project(&self, point: Point) -> UrbanCurveSample {
        self.project_offset(point, [0., 0.])
    }

    /// Project a sub-tile world offset while keeping signed integer anchors.
    pub fn project_offset(&self, point: Point, offset: [f32; 2]) -> UrbanCurveSample {
        if let Some(bend) = &self.rounded {
            return bend.project(point, offset);
        }
        let mut along = 0.;
        let mut nearest = f32::INFINITY;
        let mut result = UrbanCurveSample {
            along_metres: 0.,
            lateral_metres: 0.,
            tangent: [0., 0.],
        };
        for [a, b] in self.waypoints.array_windows::<2>() {
            let [dx, dy] = [(b.x - a.x) as f32, (b.y - a.y) as f32];
            let [x, y] = [
                (point.x - a.x) as f32 + offset[0],
                (point.y - a.y) as f32 + offset[1],
            ];
            let length = dx.hypot(dy);
            let direction = [dx / length, dy / length];
            let station = (x * direction[0] + y * direction[1]).clamp(0., length);
            let lateral = direction[0] * y - direction[1] * x;
            let distance =
                (x - station * direction[0]).powi(2) + (y - station * direction[1]).powi(2);
            if distance < nearest {
                nearest = distance;
                result = UrbanCurveSample {
                    along_metres: along + station,
                    lateral_metres: lateral,
                    tangent: direction,
                };
            }
            along += length;
        }
        result
    }
}

impl UrbanDistrict {
    pub fn approach_curves(&self) -> &[UrbanApproachCurve] {
        &self.curves
    }

    pub fn approach_curve_at(&self, point: Point) -> Option<&UrbanApproachCurve> {
        self.curves
            .iter()
            .find(|curve| curve.asphalt.binary_search(&point).is_ok())
    }
}

pub(super) fn fit(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    claimed: &mut BTreeSet<Point>,
    rounded: bool,
) -> Vec<UrbanApproachCurve> {
    let mut curves = Vec::new();
    for (tap, mouth) in district.accesses.into_iter().enumerate() {
        let Some(original) = district.road_connection(tap) else {
            continue;
        };
        let span = original.len() - 1;
        if !(61..=110).contains(&span)
            || !world.road_link_covers(district.road[0], district.road[1], mouth)
        {
            continue;
        }
        let [dx, dy] = district.forward;
        let across = [dy, -dx];
        let end = span - GATE;
        let interior = end - GATE;
        let shifts: &[_] = if rounded {
            &[-SHIFT, SHIFT, -5, 5, -4, 4, -3, 3]
        } else {
            &[-SHIFT, SHIFT]
        };
        for &shift in shifts {
            let bend = rounded.then(|| RoundedBend::new(original[GATE], [dx, dy], interior, shift));
            let waypoints = [
                original[GATE],
                bend.as_ref().map_or_else(
                    || shift_point(original[GATE + interior / 3], across, shift),
                    |bend| bend.route_point(interior / 3),
                ),
                bend.as_ref().map_or_else(
                    || shift_point(original[GATE + 2 * interior / 3], across, shift),
                    |bend| bend.route_point(2 * interior / 3),
                ),
                original[end],
            ];
            let geometry = UrbanApproachCurve {
                tap,
                waypoints,
                rounded: bend,
                asphalt: Vec::new(),
                retired: Vec::new(),
                reserved: Vec::new(),
                connection: Vec::new(),
            };
            let Some(curve) = fit_sweep(world, district, &original, end, geometry, claimed) else {
                continue;
            };
            claimed.extend(curve.reserved_cells());
            curves.push(curve);
            break;
        }
    }
    curves
}

fn fit_sweep(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    original: &[Point],
    end: usize,
    mut geometry: UrbanApproachCurve,
    claimed: &BTreeSet<Point>,
) -> Option<UrbanApproachCurve> {
    let mut asphalt = Vec::new();
    let mut retired = Vec::new();
    let mut reserved = Vec::new();
    let mut low = u16::MAX;
    let mut high = u16::MIN;
    let [dx, dy] = district.forward;
    let padding = (RESERVED_WIDTH / 2 + 1) as usize;
    let sweep = (SHIFT as i64 + RESERVED_WIDTH / 2 + 1) as i32;
    for (n, &center) in original
        .iter()
        .enumerate()
        .take(end + padding + 1)
        .skip(GATE - padding)
    {
        let editable = (GATE..=end).contains(&n);
        let mut width = 0;
        for side in -sweep..=sweep {
            let p = shift_point(center, [dy, -dx], side);
            let old = district.tile(p) == Some(TractTile::Street);
            let road = editable && geometry.contains(p, ROAD_WIDTH);
            let in_sweep = geometry.contains(p, RESERVED_WIDTH);
            let retire = editable && old && !road;
            if !in_sweep && !retire {
                continue;
            }
            let sample = world.atlas.sample(p)?;
            if sample.water
                || claimed.contains(&p)
                || world.parking_pavement_at(p)
                || world.residential_drive_at(p).is_some()
                || world.works_surface_at(p).is_some()
                || world.ground_detail_blocks_at(p)
                || world.building_id_at(p).is_some()
                || world
                    .farmsteads
                    .as_ref()
                    .is_some_and(|farms| farms.tile(p).is_some())
            {
                return None;
            }
            let item = world.tile(p);
            if item.feature.is_some() {
                return None;
            }
            if old {
                if item.terrain != Terrain::Road {
                    return None;
                }
                if retire {
                    let inherited = world.compose(p, sample, None);
                    if !matches!(inherited.terrain, Terrain::Grass | Terrain::Field)
                        || inherited.feature.is_some()
                    {
                        return None;
                    }
                    retired.push(p);
                }
            } else if sample.settlement.is_some()
                || sample.land_use != LandUse::Pasture
                || sample.road.is_some()
                || world.projected_site_tile(p, sample.elevation_m).is_some()
                || item.terrain != Terrain::Grass
            {
                return None;
            }
            if in_sweep {
                low = low.min(sample.elevation_m);
                high = high.max(sample.elevation_m);
                reserved.push(p);
            }
            if road {
                asphalt.push(p);
                width += 1;
            }
        }
        if (editable && width < ROAD_WIDTH) || high.saturating_sub(low) > 1 {
            return None;
        }
    }
    asphalt.sort_unstable();
    retired.sort_unstable();
    reserved.sort_unstable();
    let mut connection = original[..=GATE].to_vec();
    if let Some(bend) = &geometry.rounded {
        append_route(
            (0..end - GATE).map(|i| (bend.route_point(i), bend.route_point(i + 1))),
            &mut connection,
            usize::MAX,
        );
    } else {
        append_route(
            geometry
                .waypoints
                .array_windows::<2>()
                .map(|&[a, b]| (a, b)),
            &mut connection,
            usize::MAX,
        );
    }
    if !connection[GATE..]
        .iter()
        .all(|p| asphalt.binary_search(p).is_ok())
    {
        return None;
    }
    connection.extend(&original[end + 1..]);
    geometry.asphalt = asphalt;
    geometry.retired = retired;
    geometry.reserved = reserved;
    geometry.connection = connection;
    Some(geometry)
}

impl UrbanApproachCurve {
    fn contains(&self, point: Point, width: i64) -> bool {
        if let Some(bend) = &self.rounded {
            bend.contains(point, width)
        } else {
            contains(&self.waypoints, point, width)
        }
    }
}

fn contains(waypoints: &[Point; 4], p: Point, width: i64) -> bool {
    waypoints.array_windows::<2>().any(|&[a, b]| {
        let [dx, dy] = [i64::from(b.x - a.x), i64::from(b.y - a.y)];
        let [x, y] = [i64::from(p.x - a.x), i64::from(p.y - a.y)];
        let along = x * dx + y * dy;
        let length = dx * dx + dy * dy;
        // Distance to a round-ended span with width measured edge-to-edge.
        // An odd width preserves all seven occupied tiles at a straight gate.
        if along <= 0 {
            4 * (x * x + y * y) <= width * width
        } else if along >= length {
            4 * ((x - dx).pow(2) + (y - dy).pow(2)) <= width * width
        } else {
            4 * (x * dy - y * dx).pow(2) <= width * width * length
        }
    })
}

fn shift_point(point: Point, [x, y]: [i32; 2], amount: i32) -> Point {
    Point::new(point.x + amount * x, point.y + amount * y)
}
