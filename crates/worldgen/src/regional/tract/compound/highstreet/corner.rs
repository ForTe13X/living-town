use super::{Ground, Pad, TractCompound};
use crate::{
    Point, Terrain,
    district::BuildingLot,
    regional::{FrontageYard, TractParcel},
    storeys::FloorCellKind,
};

/// A separate crossing-facing receiving approach. The curb remains public
/// land. Only the new, checked pavement is owned by the HighStreet site.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SideReceiving {
    pub sidewalk: Point,
    pub street: Point,
    pub apron: Point,
    pub receiving_door: Point,
    pub marker_wall: Point,
    connector: Vec<Point>,
}

impl SideReceiving {
    pub fn connector(&self) -> &[Point] {
        &self.connector
    }

    pub fn paved(&self, point: Point) -> bool {
        self.connector.binary_search(&point).is_ok()
    }
}

impl Pad<'_> {
    pub(super) fn fit_side_receiving(
        &self,
        compound: &TractCompound,
        parcels: &[TractParcel; 3],
        (toward, center): (i32, i32),
        lots: &[BuildingLot],
        yards: &[FrontageYard],
    ) -> Option<SideReceiving> {
        let (min, max) = compound.bounds;
        let street_x = if toward < 0 {
            self.block.rect.min.x
        } else {
            self.block.rect.max.x
        };
        let apron_x = if toward < 0 { min.x } else { max.x - 1 };
        let sidewalk_x = (1..=12)
            .map(|distance| apron_x + distance * toward)
            .find(|&x| {
                self.district.ground(self.block, Point::new(x, center)) == Ground::Sidewalk
            })?;
        let width = apron_x.abs_diff(sidewalk_x) as i32;
        if width < 2 {
            return None;
        }
        let [dx, dy] = compound.forward;
        for y in [center, center - dy, center + dy] {
            let apron = Point::new(apron_x, y);
            let sidewalk = Point::new(sidewalk_x, y);
            let street = Point::new(street_x, y);
            let valid = |at| {
                let land = self.world.atlas.sample(at)?;
                if land.water
                    || land.settlement?.id != self.town.id
                    || self.world.studio_at_envelope(at).is_some()
                    || self
                        .world
                        .projected_site_tile(at, land.elevation_m)
                        .is_some()
                    || self.world.commercial_pavement(at, land)
                    || lots
                        .iter()
                        .any(|lot| lot.door != compound.id && lot.contains(at))
                {
                    return None;
                }
                let base = self.world.compose(at, land, None);
                if self.world.driveway_tile(at, land, base).is_some() {
                    return None;
                }
                Some((land.elevation_m, base.terrain))
            };
            if valid(street).is_none_or(|(_, surface)| surface != Terrain::Road) {
                continue;
            }
            let check = |offset| -> Option<Vec<Point>> {
                let mut previous: [Option<u16>; 3] = [None; 3];
                let mut connector = Vec::new();
                for step in 0..=width {
                    let x = apron_x + step * toward;
                    let mut below: Option<u16> = None;
                    for (index, py) in (offset - 1..=offset + 1).enumerate() {
                        let at = Point::new(x, py);
                        let (height, terrain) = valid(at)?;
                        let ground = self.district.ground(self.block, at);
                        if previous[index].is_some_and(|h| h.abs_diff(height) > 1)
                            || below.is_some_and(|h| h.abs_diff(height) > 1)
                        {
                            return None;
                        }
                        previous[index] = Some(height);
                        below = Some(height);
                        match step {
                            0 if compound.receiving_apron.binary_search(&at).is_ok()
                                || compound.service_lane.binary_search(&at).is_ok() => {}
                            n if n == width
                                && ground == Ground::Sidewalk
                                && terrain == Terrain::Pavement => {}
                            n if n > 0
                                && n < width
                                && ground == Ground::Yard
                                && terrain == Terrain::Grass
                                && !yards.iter().any(|yard| yard.surface(at).is_some()) =>
                            {
                                connector.push(at);
                            }
                            _ => return None,
                        }
                    }
                }
                Some(connector)
            };
            let Some(mut connector) = check(y) else {
                continue;
            };
            connector.sort_unstable();
            let (receiving_door, floor) = [
                (compound.produce.receiving, &parcels[0]),
                (compound.stationery.receiving, &parcels[2]),
            ]
            .into_iter()
            .min_by_key(|(p, _)| (p.x.abs_diff(apron_x), *p))
            .and_then(|(door, member)| {
                Some((
                    door,
                    member.plan_ref()?.resolved_storeys.as_ref()?.floor(0)?,
                ))
            })?;
            let marker_wall = [toward, -toward, 2 * toward, -2 * toward]
                .into_iter()
                .map(|offset| Point::new(receiving_door.x + offset, receiving_door.y))
                .find(|&p| {
                    floor.cell(p) == Some(FloorCellKind::Wall)
                        && compound
                            .receiving_apron
                            .binary_search(&Point::new(p.x + dx, p.y + dy))
                            .is_ok()
                })?;
            return Some(SideReceiving {
                sidewalk,
                street,
                apron,
                receiving_door,
                marker_wall,
                connector,
            });
        }
        None
    }
}
