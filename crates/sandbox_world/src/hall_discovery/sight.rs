use crate::{Sandbox, WorldSource};
use worldgen::{
    BuildingKind, Point,
    hall_hotel::HallHotelSpace as Room,
    regional::HALL_HOTEL_REGION_GENERATOR_VERSION,
    storeys::{FloorEdgeKind, FloorPlan, StoreyPosition},
};

fn bit(room: Room) -> u32 {
    match room {
        Room::Guest { index } => 1 << (2 * u32::from(index)),
        Room::Bath { index } => 2 << (2 * u32::from(index)),
        _ => 0,
    }
}

impl Sandbox {
    /// Current visible and known private rooms on a particular hotel floor.
    /// A visible room is known to the observer even on the first frame of an old save.
    pub fn hall_room_sight(&self, entrance: Point, level: i8) -> (u32, u32) {
        let visible = self
            .current_hall_sight
            .filter(|(site, _)| site.point == entrance && site.level == level)
            .map_or(0, |(_, mask)| mask);
        (visible, self.known_hall_rooms(entrance, level) | visible)
    }

    pub(crate) fn update_hall_sight(&mut self, remember: bool) {
        self.current_hall_sight = self.sample_hall_sight();
        if remember
            && let Some((site, visible)) = self.current_hall_sight
            && visible != 0
        {
            *self.seen_hall_rooms.entry(site).or_default() |= visible;
        }
    }

    fn sample_hall_sight(&self) -> Option<(StoreyPosition, u32)> {
        let active = self.active_building_plan()?;
        if active.kind != BuildingKind::Hotel
            || self.generation_version() < HALL_HOTEL_REGION_GENERATOR_VERSION
        {
            return None;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let level = self.player_level();
        let eye = self.player();
        let site = region.hall_hotel_building_on(eye, level)?.site;
        if site.entrance != active.id {
            return None;
        }
        let room = site.space_at(self.seed(), eye, level)?;
        let floor = self.active_interior()?.floor(level)?;
        let open = |anchor| {
            self.door_open_at(StoreyPosition {
                point: anchor,
                level,
            })
        };
        let visible_through = |door, approach| open(door) && sightline(floor, eye, approach, &open);
        let mut visible = bit(room);
        for suite in site.guest_rooms(self.seed(), level) {
            let guest = Room::Guest { index: suite.index };
            let bath = Room::Bath { index: suite.index };
            if room == Room::Hall && visible_through(suite.entrance, suite.outside)
                || room == bath && visible_through(suite.bath_door, suite.bath_door)
            {
                visible |= bit(guest);
            }
            if (room == guest || room == Room::Hall)
                && visible_through(suite.bath_door, suite.bath_approach)
            {
                visible |= bit(bath);
            }
        }
        Some((
            StoreyPosition {
                point: site.entrance,
                level,
            },
            visible,
        ))
    }
}

/// Follow a grid ray through floors, windows and open doors. At an exact
/// corner either complete pair of cardinal crossings admits the ray.
fn sightline(floor: &FloorPlan, from: Point, to: Point, open: &impl Fn(Point) -> bool) -> bool {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    if dx * dx + dy * dy > 64 {
        return false;
    }
    grid_sightline(from, to, |a, b| {
        floor.cell(b).is_some()
            && match floor.edge_between(a, b).map(|edge| edge.kind) {
                None | Some(FloorEdgeKind::Window) => true,
                Some(FloorEdgeKind::Door { anchor }) => open(anchor),
                Some(FloorEdgeKind::Wall) => false,
            }
    })
}

/// Trace a segment between cell centers. At a corner the ray may cross either
/// pair of cardinal edges when both crossings in that pair are clear.
pub(crate) fn grid_sightline(
    from: Point,
    to: Point,
    mut pass: impl FnMut(Point, Point) -> bool,
) -> bool {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let mut at = from;
    let (mut ix, mut iy) = (0, 0);
    while at != to {
        let tx = (2 * ix + 1) * dy.abs();
        let ty = (2 * iy + 1) * dx.abs();
        let ax = Point::new(at.x + dx.signum(), at.y);
        let ay = Point::new(at.x, at.y + dy.signum());
        if dx != 0 && (dy == 0 || tx < ty) {
            if !pass(at, ax) {
                return false;
            }
            at = ax;
            ix += 1;
        } else if dy != 0 && (dx == 0 || ty < tx) {
            if !pass(at, ay) {
                return false;
            }
            at = ay;
            iy += 1;
        } else {
            let diag = Point::new(ax.x, ay.y);
            if !(pass(at, ax) && pass(ax, diag) || pass(at, ay) && pass(ay, diag)) {
                return false;
            }
            at = diag;
            ix += 1;
            iy += 1;
        }
    }
    true
}
