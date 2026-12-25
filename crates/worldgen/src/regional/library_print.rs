//! Assign a production storefront to an existing library service walk.

use std::collections::BTreeMap;

use crate::{Feature, Point, Terrain, district::BuildingLot, region::Settlement};

use super::{
    CivicSite, RegionalWorld,
    zoning::{CIVIC_WALK_LIMIT, civic_owner},
};

pub use crate::district::{
    LibraryPrintLayout, PrintAmenity, PrintAmenityKind, PrintFixture, PrintFixtureKind,
};

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LibraryPrintRoom {
    pub library: Point,
    pub entrance: Point,
    pub layout: LibraryPrintLayout,
    pub production_door: Point,
    /// Cardinal walk from the signed frontage street to the original public door.
    pub approach_from_street: Vec<Point>,
    /// From the print room's frontage street to the library's existing road curb.
    pub road_to_library: Vec<Point>,
    pub fixtures: [PrintFixture; 4],
    pub amenities: Vec<PrintAmenity>,
}

impl LibraryPrintRoom {
    pub fn fixture(&self, kind: PrintFixtureKind) -> Option<&PrintFixture> {
        self.fixtures.iter().find(|fixture| fixture.kind == kind)
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct PrintSite {
    lot: BuildingLot,
    room: LibraryPrintRoom,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct LibraryPrintAtlas(BTreeMap<Point, PrintSite>);

impl LibraryPrintAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;
        Self(
            world
                .civic_sites()
                .par_iter()
                .copied()
                .filter(|site| site.recreation().is_none())
                .filter_map(|library| {
                    let site = fit_room(world, library)?;
                    Some((site.room.entrance, site))
                })
                .collect(),
        )
    }

    pub(super) fn resolve_lot(&self, lot: BuildingLot) -> BuildingLot {
        self.0.get(&lot.door).map_or(lot, |site| site.lot)
    }
}

impl RegionalWorld {
    pub fn library_print_rooms(&self) -> impl Iterator<Item = &LibraryPrintRoom> {
        self.library_print.0.values().map(|site| &site.room)
    }

    pub fn library_print_room(&self, entrance: Point) -> Option<&LibraryPrintRoom> {
        self.library_print.0.get(&entrance).map(|site| &site.room)
    }
}

fn fit_room(world: &RegionalWorld, library: CivicSite) -> Option<PrintSite> {
    let zoning = world.zoning.as_ref()?;
    let anchor = civic_owner(world, library.access)?;
    let district = world.district(anchor);
    let reach = i32::from(CIVIC_WALK_LIMIT);
    let curb = library.access;
    let min = Point::new(curb.x - reach, curb.y - reach);
    let max = Point::new(curb.x + reach + 1, curb.y + reach + 1);
    let first = district.block_at(min).key;
    let last = district.block_at(max).key;
    let mut candidates = Vec::new();
    for y in first.y..=last.y {
        for x in first.x..=last.x {
            let block = district.block(Point::new(x, y));
            for lot in world.live_lots_in(district, block, anchor, min, max) {
                if !lot.is_library_print_candidate() {
                    continue;
                }
                let Some(frontage) = lot.frontage else {
                    continue;
                };
                let street = Point::new(lot.door.x, frontage.street_y);
                if curb.x.abs_diff(street.x) + curb.y.abs_diff(street.y)
                    > u32::from(CIVIC_WALK_LIMIT)
                {
                    continue;
                }
                let Some(connection) = zoning.civic_connection(anchor.id, street) else {
                    continue;
                };
                if connection.entrance == library.id && connection.road_route.last() == Some(&curb)
                {
                    let total = u32::from(connection.metres) + lot.door.y.abs_diff(street.y);
                    candidates.push((total, lot, connection));
                }
            }
        }
    }
    candidates.sort_unstable_by_key(|(total, lot, _)| (*total, lot.door));
    candidates
        .into_iter()
        .find_map(|(_, original, connection)| {
            let approach = public_approach(world, anchor, original, connection.street)?;
            if !connection.road_route.iter().all(|&point| {
                let tile = world.tile(point);
                tile.feature.is_none() && matches!(tile.terrain, Terrain::Road | Terrain::Bridge)
            }) {
                return None;
            }
            let (lot, interior) = original.fit_library_print()?;
            if world.building_id_at(original.door) != Some(original.door)
                || original.footprint_tiles().any(|p| {
                    let Some(ground) = world.atlas.sample(p) else {
                        return true;
                    };
                    world.projected_site_tile(p, ground.elevation_m).is_some()
                        || world.studio_at_envelope(p).is_some()
                })
            {
                return None;
            }
            Some(PrintSite {
                lot,
                room: LibraryPrintRoom {
                    library: library.id,
                    entrance: lot.door,
                    layout: interior.layout,
                    production_door: interior.production_door,
                    approach_from_street: approach,
                    road_to_library: connection.road_route,
                    fixtures: interior.fixtures,
                    amenities: interior.amenities,
                },
            })
        })
}

fn public_approach(
    world: &RegionalWorld,
    anchor: Settlement,
    lot: BuildingLot,
    street: Point,
) -> Option<Vec<Point>> {
    let entrance = lot.door;
    let inward = (entrance.y - street.y).signum();
    let distance = entrance.y.abs_diff(street.y);
    if distance == 0 || lot.outward_from_door(1).y != entrance.y - inward {
        return None;
    }
    let mut walk = Vec::with_capacity(distance as usize + 1);
    let mut previous = None::<u16>;
    for step in 0..=distance {
        let point = Point::new(street.x, street.y + inward * step as i32);
        let ground = world.atlas.sample(point)?;
        if ground.water
            || ground.settlement.map(|site| site.id) != Some(anchor.id)
            || previous.is_some_and(|height| height.abs_diff(ground.elevation_m) > 1)
        {
            return None;
        }
        let tile = world.tile(point);
        if step == distance {
            if tile.terrain != Terrain::Floor || tile.feature != Some(Feature::Door) {
                return None;
            }
        } else if tile.feature.is_some()
            || !tile.walkable()
            || tile.terrain == Terrain::Floor
            || (step == 0 && tile.terrain != Terrain::Road)
            || world.ground_detail_blocks_at(point)
        {
            return None;
        }
        previous = Some(ground.elevation_m);
        walk.push(point);
    }
    Some(walk)
}
