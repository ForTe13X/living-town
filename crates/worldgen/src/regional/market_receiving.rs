//! Receiving annexes and grade-level cart paths for retained public markets.
mod site;

use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, BTreeSet};

use crate::{ChunkCoord, Feature, Point, Terrain, Tile};

use super::{PrimaryPlot, RegionalWorld};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MarketReceivingKind {
    Compact,
    Extended,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MarketReceivingTile {
    Ground,
    Vehicle,
    Walk,
    Crossing,
    Floor,
    ColdFloor,
    Wall,
    Door,
    Receiving,
    Sort,
    Reserve,
    StaffWash,
}

impl MarketReceivingTile {
    pub const fn blocks(self) -> bool {
        matches!(
            self,
            Self::Wall | Self::Receiving | Self::Sort | Self::Reserve | Self::StaffWash
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MarketReceivingStation {
    pub point: Point,
    pub stand: Point,
    pub facing: u8,
    pub capacity: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MarketStaffWash {
    pub point: Point,
    pub stand: Point,
    pub backing: Point,
    pub facing: u8,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MarketCartRoute {
    pub stall: Point,
    /// Starts at the reserve stand and ends behind the addressed counter.
    pub path: Vec<Point>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MarketReceiving {
    pub court: Point,
    pub source: PrimaryPlot,
    pub source_shed: Point,
    pub source_access: Point,
    pub kind: MarketReceivingKind,
    /// Half-open annex bounds, including the walls and two openings.
    pub min: Point,
    pub max: Point,
    /// Retained street access at the start of the measured approach.
    pub delivery_road: Point,
    pub vehicle_bay: Point,
    pub truck_route: Vec<Point>,
    pub dock_door: Point,
    pub cart_door: Point,
    pub cooler_door: Option<Point>,
    pub receiving: MarketReceivingStation,
    pub sort: MarketReceivingStation,
    pub reserve: MarketReceivingStation,
    pub staff_wash: Option<MarketStaffWash>,
    pub cart_routes: Vec<MarketCartRoute>,
    cells: BTreeMap<Point, MarketReceivingTile>,
}

impl MarketReceiving {
    pub fn tile(&self, point: Point) -> Option<MarketReceivingTile> {
        self.cells.get(&point).copied()
    }

    pub fn tiles(&self) -> impl Iterator<Item = (Point, MarketReceivingTile)> + '_ {
        self.cells.iter().map(|(&point, &role)| (point, role))
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct MarketReceivingAtlas {
    sites: Vec<MarketReceiving>,
    by_id: FxHashMap<Point, usize>,
    by_chunk: FxHashMap<ChunkCoord, Vec<usize>>,
}

impl MarketReceivingAtlas {
    pub(super) fn claims_chunk(&self, chunk: ChunkCoord) -> bool {
        self.by_chunk.contains_key(&chunk)
    }

    pub(super) fn fit(world: &RegionalWorld) -> Self {
        let markets = world.market_pavilions();
        let empty = Self::default();
        let optimistic: Vec<_> = markets
            .par_iter()
            .map(|market| site::fit(world, market, &empty))
            .collect();
        let mut atlas = Self::default();
        for (market, candidate) in markets.iter().zip(optimistic) {
            let nearby = {
                let c = market.court.id.chunk();
                (-5..=5).any(|dx| {
                    (-5..=5).any(|dy| {
                        atlas
                            .by_chunk
                            .contains_key(&ChunkCoord::new(c.x + dx, c.y + dy))
                    })
                })
            };
            let site = if nearby {
                site::fit(world, market, &atlas)
            } else {
                candidate
            };
            let Some(site) = site else {
                continue;
            };
            let index = atlas.sites.len();
            atlas.by_id.insert(site.court, index);
            for chunk in site
                .tiles()
                .map(|(point, _)| point)
                .chain(site.truck_route.iter().copied())
                .chain(
                    site.cart_routes
                        .iter()
                        .flat_map(|cart| cart.path.iter().copied()),
                )
                .map(Point::chunk)
                .collect::<BTreeSet<_>>()
            {
                atlas.by_chunk.entry(chunk).or_default().push(index);
            }
            atlas.sites.push(site);
        }
        atlas
    }

    pub(super) fn all(&self) -> &[MarketReceiving] {
        &self.sites
    }

    pub(super) fn get(&self, id: Point) -> Option<&MarketReceiving> {
        self.by_id.get(&id).map(|&index| &self.sites[index])
    }

    pub(super) fn in_chunk(&self, coord: ChunkCoord) -> impl Iterator<Item = &MarketReceiving> {
        self.by_chunk
            .get(&coord)
            .into_iter()
            .flatten()
            .map(|&index| &self.sites[index])
    }

    pub(super) fn at(&self, point: Point) -> Option<(&MarketReceiving, MarketReceivingTile)> {
        self.in_chunk(point.chunk())
            .find_map(|site| site.tile(point).map(|role| (site, role)))
    }

    pub(super) fn tile(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        let (_, role) = self.at(point)?;
        // The marked bay and the signed cart crossing keep their original surfaces.
        if matches!(
            role,
            MarketReceivingTile::Vehicle | MarketReceivingTile::Crossing
        ) {
            return None;
        }
        Some(Tile {
            terrain: Terrain::Pavement,
            feature: role.blocks().then_some(Feature::Wall),
            elevation: elevation_m.min(255) as u8,
        })
    }
}
