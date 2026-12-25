//! Project accepted HighStreet lots and physical floor boundaries into one façade.
use super::{HighStreetAtlas, HighStreetSite, Pad};
use crate::{
    BuildingKind, BuildingPlan, Point, RoomKind, Terrain, Tile,
    district::{BuildingLot, Ground},
    regional::{CompoundAddress, HighStreetParcels, RegionalWorld, ShopDisplayKind},
    storeys::{
        BuildingStoreys, FloorCellKind as Cell, FloorEdgeKind, FloorPlan, StoreyPosition,
        plan_building,
    },
    windows::CurtainBay,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum HighStreetFacadeSide {
    Public,
    Side,
    Service,
    Party,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum HighStreetFacadeOpening {
    Blank,
    PublicEntry { anchor: Point },
    ReceivingEntry { anchor: Point },
    ShopPane { display_depth: Option<u8> },
    Curtain(CurtainBay),
}

/// Fixed door assembly limits in the signed bay, measured in millimetres.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HighStreetDoorFrame {
    pub width_mm: u16,
    pub jamb_mm: u16,
    /// Outer top of the frame above the grade floor.
    pub head_mm: u16,
    pub lintel_mm: u16,
    pub sill_mm: u16,
    /// Signed transverse and depth coordinates in the bay basis, with depth increasing inward.
    pub hinge_mm: [i16; 2],
    pub leaf_width_mm: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HighStreetFacadeBay {
    /// The emitting tile and its storey. An explicit edge is emitted from its inside cell.
    pub wall: StoreyPosition,
    /// The adjacent cell on the owning side. An opaque corner can meet another wall.
    pub inside: Point,
    pub outside: Point,
    pub outward: [i32; 2],
    pub side: HighStreetFacadeSide,
    pub opening: HighStreetFacadeOpening,
}

impl HighStreetFacadeBay {
    pub const fn receiving_frame(&self) -> Option<HighStreetDoorFrame> {
        match self.opening {
            HighStreetFacadeOpening::ReceivingEntry { .. } if self.wall.level == 0 => {
                Some(HighStreetDoorFrame {
                    width_mm: 1000,
                    jamb_mm: 108,
                    head_mm: 2140,
                    lintel_mm: 80,
                    sill_mm: 26,
                    hinge_mm: [-389, -316],
                    leaf_width_mm: 778,
                })
            }
            _ => None,
        }
    }

    /// Full width, sill and head in millimetres above the owning floor.
    pub const fn shop_dimensions_mm(&self) -> Option<[u16; 3]> {
        match self.opening {
            HighStreetFacadeOpening::ShopPane { .. } => Some([900, 490, 2050]),
            _ => None,
        }
    }

    /// Full width, sill and head in millimetres above the owning floor.
    pub const fn curtain_dimensions_mm(&self) -> Option<[u16; 3]> {
        match self.opening {
            HighStreetFacadeOpening::Curtain(_) => Some([890, 770, 1870]),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HighStreetFacade {
    pub building: Point,
    /// Ordered by signed wall position and normal, including both faces of a corner.
    pub bays: Vec<HighStreetFacadeBay>,
}

impl HighStreetFacade {
    pub fn bay(&self, wall: StoreyPosition, outward: [i32; 2]) -> Option<&HighStreetFacadeBay> {
        self.bays
            .binary_search_by_key(&(wall, outward), |bay| (bay.wall, bay.outward))
            .ok()
            .map(|index| &self.bays[index])
    }
}

impl RegionalWorld {
    /// The signed façade of one building address in a fitted ordinary HighStreet compound.
    pub fn highstreet_facade(&self, building: Point) -> Option<&HighStreetFacade> {
        self.highstreet.facade(building)
    }
}

impl HighStreetAtlas {
    fn facade(&self, building: Point) -> Option<&HighStreetFacade> {
        let site = &self.sites[*self.buildings.get(&building)?];
        site.facades
            .as_ref()?
            .iter()
            .find(|f| f.building == building)
    }
}

pub(super) fn fit(
    site: &HighStreetSite,
    pad: &Pad<'_>,
    lots: &[BuildingLot],
) -> Option<[HighStreetFacade; 3]> {
    let frontage = site.compound.highstreet_frontage?;
    let parcels = frontage.parcels?;
    if parcels.sources.iter().any(|source| {
        source.block != pad.block.key
            || source.street_y != frontage.street.y
            || source.inward != site.compound.forward
    }) {
        return None;
    }

    // Same-storey occupancy comes from the current compound members and the
    // accepted neighbors, leaving any retired host footprint out of the fit.
    let (min, max) = site.compound.bounds;
    let neighbors: Vec<_> = lots
        .iter()
        .copied()
        .filter(|lot| {
            !site.compound.is_member(lot.door)
                && lot.intersects(
                    Point::new(min.x - 1, min.y - 1),
                    Point::new(max.x + 1, max.y + 1),
                )
        })
        .map(|lot| plan_building(&lot.plan()))
        .collect();
    let placement = Placement {
        site,
        parcels,
        streetward: site.compound.forward.map(|x| -x),
        public_reach: public_reach(site, pad, parcels, frontage.sidewalk),
        neighbors,
    };
    let [produce, lobby, stationery] = site.plans.each_ref().map(|plan| placement.project(plan));
    Some([produce?, lobby?, stationery?])
}

struct Placement<'a> {
    site: &'a HighStreetSite,
    parcels: HighStreetParcels,
    streetward: [i32; 2],
    public_reach: BTreeSet<Point>,
    neighbors: Vec<BuildingStoreys>,
}

impl Placement<'_> {
    fn project(&self, plan: &BuildingPlan) -> Option<HighStreetFacade> {
        use HighStreetFacadeOpening::{Blank, Curtain, PublicEntry, ReceivingEntry, ShopPane};
        let address = self
            .parcels
            .addresses
            .iter()
            .find(|a| a.entrance == plan.id)?;
        let storeys = plan.resolved_storeys.as_ref()?;
        let shop = [self.site.compound.produce, self.site.compound.stationery]
            .into_iter()
            .find(|shop| shop.entrance == plan.id);
        let retail = self.retail_panes(plan, storeys.floor(0)?)?;
        let curtains: Vec<_> = storeys
            .upper_home
            .values()
            .flatten()
            .flat_map(|room| room.frontage.as_deref().unwrap_or_default())
            .copied()
            .collect();
        let mut facade = HighStreetFacade {
            building: plan.id,
            bays: Vec::new(),
        };

        for floor in &storeys.floors {
            for boundary in boundaries(floor) {
                let Boundary {
                    point,
                    inside,
                    outside,
                    outward,
                    kind,
                } = boundary;
                let wall = StoreyPosition {
                    point,
                    level: floor.level,
                };
                if !in_source_interval(self.parcels, point)
                    || (floor.level == 0 && !in_member_plot(address, point))
                {
                    return None;
                }
                let side = self.side(outside, floor.level, outward);
                let has_room = matches!(floor.cell(inside), Some(Cell::Room(_)));
                let has_opening = side != HighStreetFacadeSide::Party && has_room;
                let opening = match (floor.level, kind, has_opening) {
                    (0, FloorEdgeKind::Door { anchor }, true)
                        if address.entrance == anchor
                            && outside == address.outside
                            && side == HighStreetFacadeSide::Public
                            && self.public_reach.contains(&outside) =>
                    {
                        PublicEntry { anchor }
                    }
                    (0, FloorEdgeKind::Door { anchor }, true)
                        if shop.is_some_and(|s| s.receiving == anchor)
                            && side == HighStreetFacadeSide::Service
                            && self
                                .site
                                .compound
                                .receiving_apron
                                .binary_search(&outside)
                                .is_ok() =>
                    {
                        ReceivingEntry { anchor }
                    }
                    (0, FloorEdgeKind::Wall | FloorEdgeKind::Window, true)
                        if side == HighStreetFacadeSide::Public =>
                    {
                        match retail.get(&point) {
                            Some(&display_depth) => ShopPane { display_depth },
                            None if kind == FloorEdgeKind::Wall => Blank,
                            None => return None,
                        }
                    }
                    (1.., FloorEdgeKind::Wall | FloorEdgeKind::Window, true) => {
                        let latch_point = if point == inside { outside } else { point };
                        match curtains.iter().find(|bay| {
                            bay.wall
                                == StoreyPosition {
                                    point: latch_point,
                                    level: floor.level,
                                }
                                && bay.inside == inside
                                && bay.outward == (outward[0], outward[1])
                        }) {
                            Some(&bay) => Curtain(bay),
                            None if kind == FloorEdgeKind::Wall => Blank,
                            None => return None,
                        }
                    }
                    (_, FloorEdgeKind::Wall, _) => Blank,
                    // An unsupported physical aperture leaves this property on
                    // its existing geometry and projection. Never hide it.
                    _ => return None,
                };
                facade.bays.push(HighStreetFacadeBay {
                    wall,
                    inside,
                    outside,
                    outward,
                    side,
                    opening,
                });
            }
        }
        facade
            .bays
            .sort_unstable_by_key(|bay| (bay.wall, bay.outward));
        let has = |opening| facade.bays.iter().any(|bay| bay.opening == opening);
        if !has(PublicEntry { anchor: plan.door })
            || !shop.is_none_or(|s| {
                has(ReceivingEntry {
                    anchor: s.receiving,
                })
            })
            || !curtains.into_iter().all(|bay| has(Curtain(bay)))
        {
            return None;
        }
        Some(facade)
    }

    fn side(&self, outside: Point, level: i8, outward: [i32; 2]) -> HighStreetFacadeSide {
        if self.site.owner_on(outside, level).is_some()
            || self.neighbors.iter().any(|neighbor| {
                neighbor
                    .floor(level)
                    .is_some_and(|floor| floor.cell(outside).is_some())
            })
        {
            HighStreetFacadeSide::Party
        } else if outward == self.streetward {
            HighStreetFacadeSide::Public
        } else if outward == self.site.compound.forward {
            HighStreetFacadeSide::Service
        } else {
            HighStreetFacadeSide::Side
        }
    }

    fn retail_panes(
        &self,
        plan: &BuildingPlan,
        floor: &FloorPlan,
    ) -> Option<BTreeMap<Point, Option<u8>>> {
        let mut result = BTreeMap::new();
        if plan.kind != BuildingKind::Shop {
            return Some(result);
        }
        let [dx, dy] = self.streetward;
        let bay = |n| step(plan.door, [-dy, dx], n);
        let fits = |p| {
            let outside = step(p, self.streetward, 1);
            floor.cell(p) == Some(Cell::Wall)
                && floor.cell(step(p, self.streetward, -1)) == Some(Cell::Room(RoomKind::Retail))
                && floor.cell(outside).is_none()
                && self.public_reach.contains(&outside)
                && self.side(outside, 0, self.streetward) == HighStreetFacadeSide::Public
        };
        let span = |sign| {
            (1..)
                .map(move |n| bay(n * sign))
                .take_while(move |&p| fits(p))
        };
        result.extend(span(-1).chain(span(1)).map(|p| (p, None)));
        if result.len() < 2 {
            result.clear();
        }

        if let Some(window) = self
            .site
            .compound
            .shop_windows
            .iter()
            .find(|w| w.shop == plan.id)
        {
            if window.inward != self.site.compound.forward {
                return None;
            }
            let slot = self.site.compound.displays.iter().find(|s| {
                s.shop == plan.id
                    && matches!(
                        s.kind,
                        ShopDisplayKind::MarketStall | ShopDisplayKind::WritingCabinet
                    )
            })?;
            let [dx, dy] = window.inward;
            let x = slot.point.x - window.wall.x;
            let y = slot.point.y - window.wall.y;
            let depth = u8::try_from(x * dx + y * dy).ok()?;
            if depth == 0 || x * dy != y * dx {
                return None;
            }
            *result.get_mut(&window.wall)? = Some(depth);
        }
        Some(result)
    }
}

#[derive(Clone, Copy)]
struct Boundary {
    point: Point,
    inside: Point,
    outside: Point,
    outward: [i32; 2],
    kind: FloorEdgeKind,
}

fn boundaries(floor: &FloorPlan) -> impl Iterator<Item = Boundary> + '_ {
    let cell_walls = floor.cells.iter().flat_map(move |cell| {
        SIDES.into_iter().filter_map(move |outward| {
            let kind = match cell.kind {
                Cell::Wall => FloorEdgeKind::Wall,
                Cell::Door => FloorEdgeKind::Door { anchor: cell.point },
                _ => return None,
            };
            let inside = step(cell.point, outward, -1);
            let outside = step(cell.point, outward, 1);
            (floor.cell(inside).is_some()
                && floor.cell(outside).is_none()
                && floor.edge_between(cell.point, outside).is_none())
            .then_some(Boundary {
                point: cell.point,
                inside,
                outside,
                outward,
                kind,
            })
        })
    });
    let edge_walls = floor.edges.iter().filter_map(move |edge| {
        let (inside, outside) = match (floor.cell(edge.a), floor.cell(edge.b)) {
            (Some(_), None) => (edge.a, edge.b),
            (None, Some(_)) => (edge.b, edge.a),
            _ => return None,
        };
        let outward = [outside.x - inside.x, outside.y - inside.y];
        Some(Boundary {
            point: inside,
            inside,
            outside,
            outward,
            kind: edge.kind,
        })
    });
    cell_walls.chain(edge_walls)
}

fn in_source_interval(parcels: HighStreetParcels, p: Point) -> bool {
    parcels
        .sources
        .iter()
        .any(|source| (source.left..source.right).contains(&p.x))
}

fn in_member_plot(address: &CompoundAddress, p: Point) -> bool {
    (address.min.x..address.max.x).contains(&p.x) && (address.min.y..address.max.y).contains(&p.y)
}

fn step(p: Point, [dx, dy]: [i32; 2], distance: i32) -> Point {
    Point::new(p.x + dx * distance, p.y + dy * distance)
}

fn public_reach(
    site: &HighStreetSite,
    pad: &Pad<'_>,
    parcels: HighStreetParcels,
    sidewalk: Point,
) -> BTreeSet<Point> {
    let (min, max) = site.compound.bounds;
    let dy = site.compound.forward[1];
    let Some(last) = parcels.addresses.iter().map(|a| a.outside.y * dy).max() else {
        return BTreeSet::new();
    };
    let mut grade = BTreeMap::new();
    for x in min.x..max.x {
        for depth in sidewalk.y * dy..=last {
            let p = Point::new(x, depth * dy);
            if !in_source_interval(parcels, p)
                || site.owner_on(p, 0).is_some()
                || site.compound.canopy_posts.contains(&p)
                || site.compound.bench == Some(p)
            {
                continue;
            }
            if p.y == sidewalk.y {
                let tile: Tile = pad.world.tile(p);
                if pad.district.ground(pad.block, p) != Ground::Sidewalk
                    || tile.terrain != Terrain::Pavement
                    || !tile.walkable()
                {
                    continue;
                }
            } else if !site.owns(p) {
                continue;
            }
            if let Some(sample) = pad.world.atlas.sample(p) {
                grade.insert(p, sample.elevation_m);
            }
        }
    }
    let mut reached = BTreeSet::new();
    if !grade.contains_key(&sidewalk) {
        return reached;
    }
    reached.insert(sidewalk);
    let mut pending = VecDeque::from([sidewalk]);
    while let Some(p) = pending.pop_front() {
        for d in SIDES {
            let q = step(p, d, 1);
            if grade.get(&q).is_some_and(|h| h.abs_diff(grade[&p]) <= 1) && reached.insert(q) {
                pending.push_back(q);
            }
        }
    }
    reached
}
