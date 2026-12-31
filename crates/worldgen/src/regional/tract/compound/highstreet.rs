//! Redevelop an operating HighStreet shop and its adjacent open frontage yard.
mod corner;
mod cover;
mod facade;
mod hardware;
mod study;
pub use corner::SideReceiving;
pub use cover::{HighStreetCover, HighStreetPlant, HighStreetPlantKind};
pub use facade::{
    HighStreetDoorFrame, HighStreetFacade, HighStreetFacadeBay, HighStreetFacadeOpening,
    HighStreetFacadeSide,
};
pub use hardware::HardwareFit;
pub use study::HighStreetStudy;

use super::{
    CompoundAddress, HighStreetParcels, PROGRAM, ParcelFrame, Program, Rect, TractCompound,
    assemble, compact,
};
use crate::{
    BuildingKind, BuildingPlan, ChunkCoord, Feature, Point, Terrain, Tile,
    district::{Block, District, Ground},
    region::{Settlement, SettlementKind},
    regional::{
        COMPACT_TRADE_REGION_GENERATOR_VERSION, CORNER_RECEIVING_REGION_GENERATOR_VERSION,
        FrontageYardKind, FrontageZone, HIGHSTREET_HARDWARE_REGION_GENERATOR_VERSION,
        RegionalWorld, zoning::main_street_width,
    },
    sample,
    storeys::FloorCellKind,
};
use std::collections::{BTreeMap, BTreeSet};

const MERCHANT_DEMAND: u64 = 0x742a_55cb_02e6_ab36;
const SITE_ORDER: u64 = 0x8641_437d_f137_157b;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(in crate::regional) struct HighStreetAtlas {
    sites: Vec<HighStreetSite>,
    chunks: BTreeMap<ChunkCoord, Vec<usize>>,
    buildings: BTreeMap<Point, usize>,
    retired_yards: BTreeSet<Point>,
    by_settlement: BTreeMap<u32, Vec<usize>>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct HighStreetSite {
    compound: TractCompound,
    settlement: u32,
    plans: [BuildingPlan; 3],
    facades: Option<[HighStreetFacade; 3]>,
    study: Option<HighStreetStudy>,
}

impl HighStreetSite {
    fn owns(&self, point: Point) -> bool {
        let (min, max) = self.compound.bounds;
        ((min.x..max.x).contains(&point.x) && (min.y..max.y).contains(&point.y))
            || self
                .compound
                .side_receiving
                .as_ref()
                .is_some_and(|access| access.paved(point))
    }

    fn owner_on(&self, point: Point, level: i8) -> Option<(Point, FloorCellKind)> {
        self.plans.iter().find_map(|plan| {
            plan.resolved_storeys
                .as_ref()?
                .floor(level)?
                .cell(point)
                .map(|kind| (plan.id, kind))
        })
    }
}

impl HighStreetAtlas {
    pub(in crate::regional) fn fit_bedrooms(&mut self, seed: u64, version: u32) {
        use rayon::prelude::*;
        let mut plans: Vec<&mut BuildingPlan> = self
            .sites
            .iter_mut()
            .flat_map(|site| &mut site.plans)
            .collect();
        plans.par_iter_mut().for_each(|plan| {
            crate::furnishing::domestic::fit_bedrooms(seed, version, plan);
        });
    }

    pub(in crate::regional) fn fit(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;
        let per_town: Vec<Vec<(HighStreetSite, Point)>> = world
            .atlas
            .settlements()
            .par_iter()
            .map(|&town| {
                if !merchant_demand(world.seed, town) {
                    return Vec::new();
                }
                let district = world.district(town);
                let edge = main_street_width(town.kind);
                let mut blocks: Vec<_> = [-1, 0]
                    .into_iter()
                    .flat_map(|y| (-edge..edge).map(move |x| district.block(Point::new(x, y))))
                    .collect();
                blocks.sort_unstable_by_key(|block| {
                    (
                        sample(
                            world.seed,
                            SITE_ORDER ^ u64::from(town.id),
                            block.key.x,
                            block.key.y,
                        ),
                        block.key,
                    )
                });
                let fit = |narrow, separated: Option<(Point, Point)>| {
                    let eligible: Vec<Block> = blocks
                        .iter()
                        .copied()
                        .filter(|block| {
                            separated
                                .is_none_or(|(primary, _)| block.key.x.abs_diff(primary.x) >= 2)
                        })
                        .collect();
                    let eval_block = |block: Block| {
                        let site = fit_block(
                            world,
                            town,
                            district,
                            block,
                            narrow,
                            separated.map(|(_, street)| street.y),
                        )?;
                        if let Some((_, primary)) = separated {
                            let crossing = site.0.compound.highstreet_frontage?.street;
                            if !(primary.x.min(crossing.x)..=primary.x.max(crossing.x)).all(|x| {
                                matches!(
                                    world.tile(Point::new(x, primary.y)).terrain,
                                    Terrain::Road | Terrain::Bridge
                                )
                            }) {
                                return None;
                            }
                        }
                        Some(site)
                    };
                    if eligible.len() > 8 {
                        for chunk in eligible.chunks(32) {
                            if let Some(hit) = chunk.par_iter().copied().find_map_first(eval_block)
                            {
                                return Some(hit);
                            }
                        }
                        None
                    } else {
                        eligible.into_iter().find_map(eval_block)
                    }
                };
                let compact = world.version >= COMPACT_TRADE_REGION_GENERATOR_VERSION;
                let mut fitted = Vec::new();
                if let Some((site, yard)) = fit(false, None) {
                    let frontage = site.compound.highstreet_frontage;
                    fitted.push((site, yard));
                    if compact
                        && matches!(town.kind, SettlementKind::Metro | SettlementKind::Regional)
                        && let Some(frontage) = frontage
                        && let Some(parcels) = frontage.parcels
                        && let Some((site, yard)) =
                            fit(true, Some((parcels.sources[0].block, frontage.street)))
                    {
                        fitted.push((site, yard));
                    }
                } else if compact && let Some((site, yard)) = fit(true, None) {
                    fitted.push((site, yard));
                }
                fitted
            })
            .collect();
        let mut atlas = Self::default();
        for sites in per_town {
            for (site, yard) in sites {
                atlas.insert(site, yard);
            }
        }
        atlas
    }

    fn insert(&mut self, site: HighStreetSite, yard: Point) {
        let index = self.sites.len();
        let (min, max) = site.compound.bounds;
        let first = min.chunk();
        let last = Point::new(max.x - 1, max.y - 1).chunk();
        let mut chunks: BTreeSet<_> = (first.y..=last.y)
            .flat_map(|y| (first.x..=last.x).map(move |x| ChunkCoord::new(x, y)))
            .collect();
        if let Some(access) = &site.compound.side_receiving {
            chunks.extend(access.connector().iter().map(|p| p.chunk()));
        }
        for coord in chunks {
            self.chunks.entry(coord).or_default().push(index);
        }
        for plan in &site.plans {
            self.buildings.insert(plan.id, index);
        }
        self.retired_yards.insert(yard);
        self.by_settlement
            .entry(site.settlement)
            .or_default()
            .push(index);
        self.sites.push(site);
    }

    fn in_chunk(&self, coord: ChunkCoord) -> impl Iterator<Item = &HighStreetSite> {
        self.chunks
            .get(&coord)
            .into_iter()
            .flatten()
            .map(|&index| &self.sites[index])
    }

    fn at(&self, point: Point) -> Option<&HighStreetSite> {
        self.in_chunk(point.chunk()).find(|site| site.owns(point))
    }

    pub(in crate::regional) fn owner_on(&self, point: Point, level: i8) -> Option<Point> {
        self.at(point)?.owner_on(point, level).map(|(id, _)| id)
    }

    pub(in crate::regional) fn contains(&self, point: Point) -> bool {
        self.at(point).is_some()
    }

    pub(in crate::regional) fn is_host(&self, door: Point) -> bool {
        self.for_building(door).is_some_and(|site| site.id == door)
    }

    pub(in crate::regional) fn has_shop_entrance(&self, door: Point) -> bool {
        self.at(door).is_some_and(|site| {
            site.plans
                .iter()
                .any(|plan| plan.kind == BuildingKind::Shop && plan.id == door && plan.door == door)
                && site.owner_on(door, 0) == Some((door, FloorCellKind::Door))
        })
    }

    pub(in crate::regional) fn retires_yard(&self, entrance: Point) -> bool {
        self.retired_yards.contains(&entrance)
    }

    pub(in crate::regional) fn compounds(&self) -> impl Iterator<Item = &TractCompound> {
        self.sites.iter().map(|site| &site.compound)
    }

    pub(in crate::regional) fn compounds_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = &TractCompound> {
        self.in_chunk(coord).map(|site| &site.compound)
    }

    pub(in crate::regional) fn for_building(&self, id: Point) -> Option<&TractCompound> {
        self.buildings
            .get(&id)
            .map(|&index| &self.sites[index].compound)
    }

    pub(in crate::regional) fn compound_at(&self, point: Point) -> Option<&TractCompound> {
        self.at(point).map(|site| &site.compound)
    }

    pub(in crate::regional) fn append_buildings(
        &self,
        coord: ChunkCoord,
        plans: &mut Vec<BuildingPlan>,
    ) {
        plans.extend(
            self.in_chunk(coord)
                .flat_map(|site| &site.plans)
                .filter(|plan| {
                    plan.resolved_storeys.as_ref().is_some_and(|storeys| {
                        storeys
                            .floors
                            .iter()
                            .any(|floor| floor.cells.iter().any(|cell| cell.point.chunk() == coord))
                    })
                })
                .cloned(),
        );
    }

    pub(in crate::regional) fn plans_in_settlement(
        &self,
        id: u32,
    ) -> impl Iterator<Item = &BuildingPlan> {
        self.by_settlement
            .get(&id)
            .into_iter()
            .flatten()
            .flat_map(|&index| &self.sites[index].plans)
    }

    pub(in crate::regional) fn shops(&self) -> impl Iterator<Item = &BuildingPlan> {
        self.sites
            .iter()
            .flat_map(|site| &site.plans)
            .filter(|plan| plan.kind == BuildingKind::Shop)
    }

    pub(in crate::regional) fn tile(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        let site = self.at(point)?;
        let (terrain, feature) = if let Some((_, role)) = site.owner_on(point, 0) {
            let feature = match role {
                FloorCellKind::Wall => Some(Feature::Wall),
                FloorCellKind::Door => Some(Feature::Door),
                _ => None,
            };
            (Terrain::Floor, feature)
        } else if let Some(landscape) = site.compound.outdoor_tile(point) {
            use super::TractTile;
            let fixture = matches!(
                landscape,
                TractTile::PavilionPost | TractTile::ParkBench { .. }
            );
            (Terrain::Pavement, fixture.then_some(Feature::Wall))
        } else {
            (Terrain::Grass, None)
        };
        Some(Tile {
            terrain,
            feature,
            elevation: elevation_m.min(255) as u8,
        })
    }
}

// A larger market can sustain both retailers and the upper flats. In smaller
// settlements, the same eligible frontage is redeveloped less frequently.
fn merchant_demand(seed: u64, town: Settlement) -> bool {
    let spacing = match town.kind {
        SettlementKind::Metro | SettlementKind::Regional => 1,
        SettlementKind::Town => 4,
        SettlementKind::Village => 32,
    };
    sample(seed, MERCHANT_DEMAND, town.center.x, town.center.y).is_multiple_of(spacing)
}

fn fit_block(
    world: &RegionalWorld,
    town: Settlement,
    district: District,
    block: Block,
    narrow: bool,
    street_y: Option<i32>,
) -> Option<(HighStreetSite, Point)> {
    let yards = world.zoning.as_ref()?.yards(world, district, town, block)?;
    // Resolving live lots can build an entire ward. Reject ineligible
    // yards first while retaining their order and all neighbours.
    let mut candidates = yards
        .iter()
        .copied()
        .filter(|yard| yard.kind == FrontageYardKind::ShopCourt)
        .filter(|yard| street_y.is_none_or(|y| yard.street.y == y))
        .peekable();
    candidates.peek()?;
    let lots: Vec<_> = world
        .live_lots_in(district, block, town, block.rect.min, block.rect.max)
        .collect();
    let corner_version = world.version >= CORNER_RECEIVING_REGION_GENERATOR_VERSION;
    let frontages: Vec<_> = district.frontages(block).collect();
    let frontage = |door: Point| {
        frontages
            .iter()
            .copied()
            .find(|&(_, left, right)| (left..right).contains(&door.x))
    };
    let mut sites: Vec<_> = candidates
        .filter_map(|yard| {
            let host = lots.iter().copied().find(|lot| {
                lot.door == yard.operator
                    && lot.frontage_kind() == BuildingKind::Shop
                    && lot.has_operating_frontage()
                    && lot.storefront().is_none()
            })?;
            let sources = host.frontage.zip(yard.source);
            let ((i, left, right), (j, yard_left, yard_right)) = if corner_version {
                let (a, b) = sources?;
                if a.block != block.key
                    || b.block != block.key
                    || a.street_y != yard.street.y
                    || b.street_y != yard.street.y
                    || a.inward != b.inward
                {
                    return None;
                }
                ((a.slot, a.left, a.right), (b.slot, b.left, b.right))
            } else {
                (frontage(host.door)?, frontage(yard.entrance)?)
            };
            (i.abs_diff(j) == 1).then_some((
                host,
                yard,
                left.min(yard_left)..right.max(yard_right),
                (yard.entrance.x - host.door.x).signum(),
                sources,
            ))
        })
        .collect();
    sites.sort_unstable_by_key(|(host, yard, _, _, _)| {
        (
            sample(world.seed, SITE_ORDER, host.door.x, host.door.y),
            host.door,
            yard.entrance,
        )
    });
    for (host, yard, span, side, sources) in sites {
        if host.door == world.objective.door
            || world.pottery_shop(host.door).is_some()
            || world.bank_branch(host.door).is_some()
            || world.commercial_service_at(host.door).is_some()
            || world.frontage_zone_at(host.door) != Some(FrontageZone::HighStreet)
            || world.frontage_zone_at(yard.entrance) != Some(FrontageZone::HighStreet)
        {
            continue;
        }
        let [dx, dy] = [0, (host.door.y - yard.street.y).signum()];
        if dy == 0 || host.outward_from_door(1) != Point::new(host.door.x, host.door.y - dy) {
            continue;
        }
        let draw = sample(world.seed, PROGRAM, host.door.x, host.door.y);
        let mut standard = Program::draw(draw);
        let Some(first_yard) = (-9..=0).find(|&depth| {
            let p = Point::new(host.door.x, host.door.y + depth * dy);
            block.rect.contains(p) && district.ground(block, p) == Ground::Yard
        }) else {
            continue;
        };
        standard.produce_front = -first_yard;
        if standard.produce_front > 5 {
            continue;
        }
        let programs = if narrow {
            standard.compact_forms().map(Some)
        } else {
            [Some(standard), None, None]
        };
        for program in programs.into_iter().flatten() {
            let [entrance, _, _] = program.entrances();
            let frame = ParcelFrame {
                origin: Point::new(host.door.x - side * entrance, host.door.y + first_yard * dy),
                forward: [dx, dy],
                mirror: side * dy,
            };
            let area = Rect::new(0..program.envelope(), 0..program.rear_court().end);
            let (min, max) = frame.bounds(&area);
            if min.x < span.start
                || max.x > span.end
                || !area.cells().all(|(x, y)| {
                    let p = frame.at(x, y);
                    district.ground(block, p) == Ground::Yard
                        && !lots
                            .iter()
                            .any(|lot| lot.door != host.door && lot.contains(p))
                        && !yards.iter().any(|other| {
                            other.entrance != yard.entrance && other.surface(p).is_some()
                        })
                })
            {
                continue;
            }
            let pad = Pad {
                world,
                town,
                block,
                district,
            };
            let road = (yard.street.y - frame.origin.y) * dy;
            if !pad.real_curb(frame, program, road) || !pad.dry_grade(frame, &area) {
                continue;
            }
            let (mut compound, parcels) =
                assemble(world.seed, world.version, host.door, frame, program);
            if narrow && !compact::usable(&compound, &parcels) {
                continue;
            }
            let lane = program.lane() + 1;
            compound.highstreet_frontage = Some(super::HighStreetFrontage {
                former_yard: yard.entrance,
                parcels: sources.filter(|_| corner_version).map(|(host, donor)| {
                    HighStreetParcels {
                        sources: [host, donor],
                        addresses: parcels.each_ref().map(|member| CompoundAddress {
                            entrance: member.id,
                            outside: member.approach,
                            min: member.min,
                            max: member.max,
                        }),
                    }
                }),
                sidewalk: frame.at(lane, -1),
                street: frame.at(lane, road),
            });
            if corner_version && let Some((a, b)) = sources {
                let cross = if a.slot.min(b.slot) == 0 {
                    Some(-1)
                } else if a.slot.max(b.slot) == frontages.len() as i32 - 1 {
                    Some(1)
                } else {
                    None
                };
                if let Some(cross) = cross {
                    compound.side_receiving = pad.fit_side_receiving(
                        &compound,
                        &parcels,
                        (cross, frame.at(0, 17).y),
                        &lots,
                        &yards,
                    );
                }
            }
            if world.version >= HIGHSTREET_HARDWARE_REGION_GENERATOR_VERSION {
                compound.hardware = hardware::fit(&compound, &parcels[2]);
            }
            let [p0, p1, p2] = parcels;
            let [Some(plan0), Some(plan1), Some(plan2)] = [p0.plan, p1.plan, p2.plan] else {
                continue;
            };
            let plans = [plan0, plan1, plan2];
            let mut site = HighStreetSite {
                compound,
                settlement: town.id,
                plans,
                facades: None,
                study: None,
            };
            if world.version >= crate::regional::HIGHSTREET_UPPER_STUDY_REGION_GENERATOR_VERSION
                && let Some((fitted, study)) = study::fit(&site)
                && let Some(lobby) = site.plans.iter().position(|b| b.id == site.compound.lobby)
            {
                let previous = std::mem::replace(&mut site.plans[lobby], fitted);
                if let Some(facades) = facade::fit(&site, &pad, &lots) {
                    site.study = Some(study);
                    site.facades = Some(facades);
                } else {
                    site.plans[lobby] = previous;
                }
            }
            if site.facades.is_none()
                && world.version >= crate::regional::HIGHSTREET_FACADE_REGION_GENERATOR_VERSION
            {
                site.facades = facade::fit(&site, &pad, &lots);
            }
            return Some((site, yard.entrance));
        }
    }
    None
}

struct Pad<'a> {
    world: &'a RegionalWorld,
    town: Settlement,
    block: Block,
    district: District,
}

impl Pad<'_> {
    fn dry_grade(&self, frame: ParcelFrame, area: &Rect) -> bool {
        // Two-pass pure boolean check (100% bit-exact): evaluate cheap terrain/grade/settlement
        // predicates across all cells before querying lazy studio/hotel SiteLayer caches.
        let mut heights: BTreeMap<(i32, i32), u16> = BTreeMap::new();
        for (x, y) in area.cells() {
            let p = frame.at(x, y);
            let Some(sample) = self.world.atlas.sample(p) else {
                return false;
            };
            let h = sample.elevation_m;
            let tile = self.world.compose(p, sample, None);
            if sample.water
                || sample.settlement.map(|town| town.id) != Some(self.town.id)
                || matches!(
                    tile.terrain,
                    Terrain::Bridge | Terrain::Road | Terrain::Water | Terrain::Floor
                )
                || [heights.get(&(x - 1, y)), heights.get(&(x, y - 1))]
                    .into_iter()
                    .flatten()
                    .any(|previous| previous.abs_diff(h) > 1)
                || self.world.commercial_pavement(p, sample)
                || self.world.driveway_tile(p, sample, tile).is_some()
            {
                return false;
            }
            heights.insert((x, y), h);
        }
        for (x, y) in area.cells() {
            let p = frame.at(x, y);
            let h = heights[&(x, y)];
            if self.world.studio_at_envelope(p).is_some()
                || self.world.projected_site_tile(p, h).is_some()
            {
                return false;
            }
        }
        true
    }

    fn real_curb(&self, frame: ParcelFrame, program: Program, road: i32) -> bool {
        if road >= -1 {
            return false;
        }
        let cols = || {
            program
                .entrances()
                .into_iter()
                .flat_map(|x| [x - 1, x])
                .chain(program.lane()..program.envelope())
        };
        let cheap_ok = cols().all(|x| {
            let mut previous = None::<u16>;
            (road..=0).all(|y| {
                let p = frame.at(x, y);
                let Some(s) = self.world.atlas.sample(p) else {
                    return false;
                };
                let grade = s.elevation_m;
                let tile = self.world.compose(p, s, None);
                let ground = self.district.ground(self.block, p);
                let checked = !s.water
                    && s.settlement.map(|town| town.id) == Some(self.town.id)
                    && previous.is_none_or(|h| h.abs_diff(grade) <= 1)
                    && match (y, ground) {
                        (0, Ground::Yard) => true,
                        (-1, Ground::Sidewalk) => tile.terrain == Terrain::Pavement,
                        (depth, Ground::Street) if depth < -1 => tile.terrain == Terrain::Road,
                        (depth, Ground::Sidewalk) if depth < -1 && depth != road => {
                            tile.terrain == Terrain::Pavement
                        }
                        _ => false,
                    }
                    && !self.world.commercial_pavement(p, s)
                    && self.world.driveway_tile(p, s, tile).is_none();
                previous = Some(grade);
                checked
            })
        });
        if !cheap_ok {
            return false;
        }
        cols().all(|x| {
            (road..=0).all(|y| {
                let p = frame.at(x, y);
                let Some(s) = self.world.atlas.sample(p) else {
                    return false;
                };
                self.world.studio_at_envelope(p).is_none()
                    && self.world.projected_site_tile(p, s.elevation_m).is_none()
            })
        })
    }
}
