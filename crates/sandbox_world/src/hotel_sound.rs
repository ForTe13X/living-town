use super::{Sandbox, WorldSource};
use crate::compat_math::{CELLS, SIDE, inside_fraction};
use worldgen::{
    Point, RoomKind,
    hotel::HotelSpace,
    regional::HOTEL_INTERIOR_REGION_GENERATOR_VERSION,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

impl Sandbox {
    /// Sample this storey's generated enclosure and the current state of its doors.
    /// Open-air galleries, terraces and private balconies return zero.
    pub fn hotel_inside_fraction(&self) -> Option<f32> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if region.version() < HOTEL_INTERIOR_REGION_GENERATOR_VERSION {
            return None;
        }
        let center = self.player();
        let level = self.player_level();
        if self.active_building_kind() == Some(worldgen::BuildingKind::Motel) {
            let b = region.motel_building_on(center, level)?;
            let g = b.gallery()?;
            return Some(floor_enclosure(self, b.floor_on(level)?, |p| {
                if level == 1 {
                    g.room_at(p)
                        .is_some_and(|kind| kind != RoomKind::Circulation)
                } else {
                    b.site.space_at(self.seed(), p).is_some()
                }
            }));
        }
        let (plan, outdoor_terraces) = if let Some(b) = region.hall_hotel_building_on(center, level)
        {
            (b.plan(), None)
        } else {
            let b = region.hotel_building_on(center, level)?;
            (b.plan(), Some(b.site))
        };
        let floor = plan.resolved_storeys.as_ref()?.floor(level)?;
        let interior = |p| match outdoor_terraces {
            None => floor.cell(p).is_some(),
            Some(site) => {
                floor.cell(p) == Some(FloorCellKind::Opening)
                    || !matches!(
                        site.space_at(self.seed(), p, level),
                        None | Some(HotelSpace::Terrace | HotelSpace::Balcony { .. })
                    )
            }
        };
        let passes = |a, b| match floor.edge_between(a, b).map(|e| e.kind) {
            None => true,
            Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => false,
            Some(FloorEdgeKind::Door { anchor }) => self.door_open_at(StoreyPosition {
                point: anchor,
                level,
            }),
        };
        Some(enclosure_at(center, interior, passes))
    }

    /// Sample acoustic enclosure at an arbitrary world `StoreyPosition` inside a hotel or motel.
    pub(crate) fn hotel_enclosure_at(&self, pos: StoreyPosition) -> Option<f32> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if region.version() < HOTEL_INTERIOR_REGION_GENERATOR_VERSION {
            return None;
        }
        let center = pos.point;
        let level = pos.level;
        if let Some(b) = region.motel_building_on(center, level) {
            let g = b.gallery()?;
            return Some(floor_enclosure_at(
                self,
                center,
                b.floor_on(level)?,
                |p| {
                    if level == 1 {
                        g.room_at(p)
                            .is_some_and(|kind| kind != RoomKind::Circulation)
                    } else {
                        b.site.space_at(self.seed(), p).is_some()
                    }
                },
                |_, _| false,
            ));
        }
        let (plan, outdoor_terraces) = if let Some(b) = region.hall_hotel_building_on(center, level)
        {
            (b.plan(), None)
        } else {
            let b = region.hotel_building_on(center, level)?;
            (b.plan(), Some(b.site))
        };
        let floor = plan.resolved_storeys.as_ref()?.floor(level)?;
        let interior = |p| match outdoor_terraces {
            None => floor.cell(p).is_some(),
            Some(site) => {
                floor.cell(p) == Some(FloorCellKind::Opening)
                    || !matches!(
                        site.space_at(self.seed(), p, level),
                        None | Some(HotelSpace::Terrace | HotelSpace::Balcony { .. })
                    )
            }
        };
        let passes = |a, b| match floor.edge_between(a, b).map(|e| e.kind) {
            None => true,
            Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => false,
            Some(FloorEdgeKind::Door { anchor }) => self.door_open_at(StoreyPosition {
                point: anchor,
                level,
            }),
        };
        Some(enclosure_at(center, interior, passes))
    }

    /// Follow the built gallery finish and the fitted carpet and ceramic bathroom floor.
    pub fn gallery_motel_step_surface(&self) -> Option<&'static str> {
        if self.active_building_kind() != Some(worldgen::BuildingKind::Motel) {
            return None;
        }
        let WorldSource::Region(r) = self.worldgen() else {
            return None;
        };
        let p = self.player();
        let level = self.player_level();
        let b = r.motel_building_on(p, level)?;
        let g = b.gallery()?;
        let kind = if level == 1 {
            g.room_at(p)?
        } else {
            b.site.space_at(self.seed(), p)?.room_kind()
        };
        match kind {
            RoomKind::Circulation => Some(match g.finish {
                worldgen::motel::GalleryDeckFinish::Boards => "Wood",
                worldgen::motel::GalleryDeckFinish::Tile => "Ceramic",
                worldgen::motel::GalleryDeckFinish::Concrete => "Concrete",
            }),
            RoomKind::Rest => Some("Carpet"),
            RoomKind::Bath => Some("Ceramic"),
            _ => None,
        }
    }
}

/// Floors with full-cell walls can also use walls, windows and doors on cell edges.
pub(super) fn floor_enclosure(
    world: &Sandbox,
    floor: &FloorPlan,
    indoors: impl Fn(Point) -> bool,
) -> f32 {
    floor_enclosure_with_open_above(world, floor, indoors, |_, _| false)
}

pub(super) fn floor_enclosure_with_open_above(
    world: &Sandbox,
    floor: &FloorPlan,
    indoors: impl Fn(Point) -> bool,
    open_above: impl Fn(Point, Point) -> bool,
) -> f32 {
    floor_enclosure_at(world, world.player(), floor, indoors, open_above)
}

pub(super) fn floor_enclosure_at(
    world: &Sandbox,
    center: Point,
    floor: &FloorPlan,
    indoors: impl Fn(Point) -> bool,
    open_above: impl Fn(Point, Point) -> bool,
) -> f32 {
    let level = floor.level;
    let open_cell = |at| match floor.cell(at) {
        Some(FloorCellKind::Wall) => false,
        Some(FloorCellKind::Door) => world.door_open_at(StoreyPosition { point: at, level }),
        _ => true,
    };
    let passes = |a, b| {
        open_cell(a)
            && open_cell(b)
            && match floor.edge_between(a, b).map(|e| e.kind) {
                None => true,
                Some(FloorEdgeKind::Door { anchor }) => world.door_open_at(StoreyPosition {
                    point: anchor,
                    level,
                }),
                Some(FloorEdgeKind::Wall) => open_above(a, b),
                Some(FloorEdgeKind::Window) => false,
            }
    };
    enclosure_at(center, indoors, passes)
}

pub(super) fn enclosure_at(
    center: Point,
    interior: impl Fn(Point) -> bool,
    passes: impl Fn(Point, Point) -> bool,
) -> f32 {
    if !interior(center) {
        return 0.0;
    }
    let mut grid = [0; CELLS];
    for (i, value) in grid.iter_mut().enumerate() {
        let x = center.x + (i % SIDE) as i32 - 9;
        let y = center.y + (i / SIDE) as i32 - 9;
        let point = Point::new(x, y);
        let membership = if interior(point) { 1 } else { 2 };
        *value = membership
            | (u8::from(passes(point, Point::new(x, y - 1))) << 2)
            | (u8::from(passes(point, Point::new(x - 1, y))) << 3);
    }
    inside_fraction(&grid)
}
