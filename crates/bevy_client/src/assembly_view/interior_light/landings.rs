//! Keep the lower room's lighting within reach of a stair opening.
//! Visibility is tested at the upper landing. Occupancy and power still
//! belong to the place where the light is installed.
use super::*;
use sandbox_world::Sandbox;

#[derive(Clone, Copy)]
pub(super) struct Location {
    pub at: Point,
    pub below: Option<StoreyPosition>,
}

impl From<Point> for Location {
    fn from(at: Point) -> Self {
        Self { at, below: None }
    }
}

pub(super) fn ceilings(
    points: &[Point],
    strip: bool,
    deck: Option<stairwell::Deck<'_>>,
) -> Vec<Point> {
    let Some(deck) = deck.filter(|d| d.above.is_some()) else {
        return lamp_positions(points, if strip { 6 } else { 5 });
    };
    let solid: Vec<_> = points
        .iter()
        .copied()
        .filter(|&p| deck.ceiling(p))
        .collect();
    if solid.is_empty() {
        return vec![];
    }
    lamp_positions(&solid, if strip { 6 } else { 5 })
}

/// The same colour, radius and power budget apply on either side of a
/// transition. An occupied bedroom can dim it on either storey.
pub(super) fn domestic(
    building: &worldgen::BuildingPlan,
    level: i8,
    kind: RoomKind,
    points: &[Point],
    lamp: &mut PointLight,
) {
    if building
        .domestic_rooms(level)
        .iter()
        .any(|r| points.contains(&r.anchor))
    {
        (lamp.color, lamp.intensity) = if kind == RoomKind::Bath {
            (Color::srgb(0.95, 0.98, 1.), 110_000.)
        } else {
            (Color::srgb(1., 0.92, 0.81), 88_000.)
        };
        lamp.radius = 0.30;
    }
}

pub(in crate::assembly_view) fn through(
    world: &Sandbox,
    deck: stairwell::Deck<'_>,
    outdoors: impl Fn(Point, i8) -> bool,
    cinema: bool,
) -> Vec<(Point, StoreyPosition, PointLight)> {
    let (Some(plan), Some(above)) = (world.active_storeys(), deck.above) else {
        return vec![];
    };
    let Some(building) = world.active_building_plan() else {
        return vec![];
    };
    let floor = deck.floor;
    let mut used = BTreeSet::new();
    let mut lights = Vec::new();
    for flight in &plan.stairs {
        let (low, high) = (flight.lower, flight.upper);
        if low.level != floor.level
            || high.level != above.level
            || outdoors(low.point, low.level)
            || outdoors(high.point, high.level)
            || !stairwell::enclosed(world, plan, flight)
        {
            continue;
        }
        let Some(FloorCellKind::Room(kind)) = floor.cell(low.point) else {
            continue;
        };
        let points: Vec<_> = floor
            .room_region(low.point, |p| !outdoors(p, low.level))
            .into_iter()
            .collect();
        let (mut lamp, strip) = room_lamp(building.kind, kind, cinema);
        domestic(building, low.level, kind, &points, &mut lamp);
        // Keep every emitter whose range intersects the landing or
        // a tread, including a second source on the far side of a hall.
        // A stair shared by two flights must not double the light.
        for point in ceilings(&points, strip, Some(deck)) {
            let reaches = std::iter::once(&low.point)
                .chain(flight.treads.iter())
                .any(|p| {
                    let dx = (point.x - p.x) as f32;
                    let dz = (point.y - p.y) as f32;
                    dx * dx + dz * dz <= lamp.range * lamp.range
                });
            if reaches && used.insert(point) {
                lights.push((high.point, StoreyPosition { point, ..low }, lamp));
            }
        }
    }
    lights
}
