//! Static contact surfaces for the regional world. Keep the terrain datum,
//! structural plans and curb plan separate until the final query. A crowd
//! batch can hold one patch while a car samples wheels across several.

mod approach;
mod cable;
mod front_walk;
mod span;
#[cfg(test)]
mod tests;

pub use approach::{ApproachSection, ApproachStation};
pub use cable::CableDeck;
pub use front_walk::{FrontWalk, WalkCourse, WalkFinish};
pub use span::RoadDeck;

use super::{
    ParcelPad, RegionalWorld, TerrainSurface, block_cache::SharedPlanCache,
    streets::paving::StreetSurface,
};
use crate::{ChunkCoord, Point};
use cable::{CableChunk, CableNetwork};
use std::sync::Arc;

/// Measurements at a point on the actual deck. Margins are signed distances
/// from the road edge, parapet or median, before allowing for body width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BridgeContact {
    pub height_m: f32,
    pub tangent: [f64; 2],
    pub motor_margin_m: f32,
    pub walking_margin_m: f32,
    /// Crossing identity and side of a continuous median. No point step can
    /// cross the divider, even on an oblique segment between grid centres.
    pub divider: Option<(u64, i8)>,
    pub promenade: bool,
    /// A ramp toe may transition to the ground. A bridge rail may not.
    pub open_to_bank: bool,
}

impl BridgeContact {
    pub fn walkable(self) -> bool {
        self.walking_margin_m >= 0.18
    }
}

pub(super) struct GroundCache {
    patches: SharedPlanCache<(ChunkCoord, Option<Point>), GroundPatch>,
    walks: SharedPlanCache<(u64, Option<Point>), FrontWalk>,
    roads: SharedPlanCache<ChunkCoord, [RoadDeck]>,
    pub(super) rail: SharedPlanCache<ChunkCoord, super::rail_surface::RailPatch>,
    profiles: SharedPlanCache<[u64; 6], [span::Section]>,
    cables: CableNetwork,
}

impl Default for GroundCache {
    fn default() -> Self {
        Self {
            patches: SharedPlanCache::new(256),
            walks: SharedPlanCache::new(1536),
            roads: SharedPlanCache::new(512),
            profiles: SharedPlanCache::new(512),
            rail: SharedPlanCache::new(256),
            cables: CableNetwork::default(),
        }
    }
}

pub struct GroundPatch {
    origin: Point,
    terrain: Option<Arc<TerrainSurface>>,
    street: Option<Arc<StreetSurface>>,
    rail: Option<Arc<super::rail_surface::RailPatch>>,
    walks: Vec<Arc<FrontWalk>>,
    pads: Arc<Vec<ParcelPad>>,
    roads: Arc<[RoadDeck]>,
    cables: Option<Arc<CableChunk>>,
}

#[inline]
fn contact_tile(x: f64, z: f64) -> Point {
    Point::new((x + 0.5).floor() as i32, (z + 0.5).floor() as i32)
}

/// Integer tile centres own their negative half boundary, including west
/// and north of zero. Subtract the origin in f64 before converting to f32.
#[inline]
pub fn contact_chunk(x: f64, z: f64) -> ChunkCoord {
    contact_tile(x, z).chunk()
}

#[inline]
fn local(origin: Point, x: f64, z: f64) -> (f32, f32) {
    (
        (x - f64::from(origin.x)) as f32,
        (z - f64::from(origin.y)) as f32,
    )
}

/// At a bend two overlapping slabs form a single paved area. Follow
/// the branch with the better clearance. The visible top is the higher
/// of the two triangulations of the common survey.
fn slab_contact(decks: &[RoadDeck], x: f64, z: f64) -> Option<BridgeContact> {
    decks
        .iter()
        .filter_map(|deck| deck.contact(x, z))
        .reduce(|a, b| {
            let mut joint = if b.motor_margin_m > a.motor_margin_m {
                b
            } else {
                a
            };
            joint.height_m = a.height_m.max(b.height_m);
            joint
        })
}

impl RegionalWorld {
    pub(super) fn fit_bridge_approaches(&mut self) {
        if self.features().megaprojects {
            self.ground_cache.cables = CableNetwork::fit(self);
        }
    }

    #[inline]
    pub(super) fn cable_uses_legacy_lot(&self, id: Point) -> bool {
        self.features().megaprojects && self.ground_cache.cables.displaced.contains(&id)
    }

    /// The immutable terrain mesh without roads, decks or building floors.
    pub fn terrain_y_at(&self, x: f64, z: f64) -> f32 {
        let coord = contact_chunk(x, z);
        self.terrain_surface(coord).map_or(0., |s| {
            let (u, v) = local(coord.origin(), x, z);
            s.elevation_m(u, v)
        })
    }

    /// Ordinary slab bridges only. The cable-stayed deck has its own
    /// surveyed profile and must never also acquire a flat midspan slab.
    pub fn road_decks_in_chunk(&self, coord: ChunkCoord) -> Arc<[RoadDeck]> {
        let decks = self.transport_decks_in_chunk(coord);
        if !decks.iter().any(|d| d.railway) {
            return decks;
        }
        decks.iter().filter(|d| !d.railway).cloned().collect()
    }

    /// Give adjacent highway and rail spans the same bank controls,
    /// joint clipping, support and height samples. Keep their traffic
    /// permissions distinct even when the corridors meet over water.
    pub fn transport_decks_in_chunk(&self, coord: ChunkCoord) -> Arc<[RoadDeck]> {
        self.ground_cache.roads.get_or_init(coord, || {
            let first = coord.origin();
            let last = Point::new(first.x + crate::CHUNK_SIZE, first.y + crate::CHUNK_SIZE);
            let rail = self
                .surface_rail
                .spans_in_window(first, last)
                .into_iter()
                .filter_map(|span| {
                    let center = |i: usize| (span.start[i] + span.end[i]) * 0.5;
                    let y = self.road_survey_y(center(0), center(1))? + RoadDeck::SURFACING_M;
                    let crossing = super::BridgeCrossing {
                        span,
                        is_county: false,
                        deck_cm: (y * 100.).round() as i32,
                    };
                    let mut deck = RoadDeck::fit(self, crossing)?;
                    deck.railway = true;
                    Some(deck)
                });
            self.road_crossings_in_chunk(coord)
                .into_iter()
                .filter_map(|span| RoadDeck::fit(self, span))
                .chain(rail)
                .collect()
        })
    }

    /// Network portals at the two undivided road connections. The pylon
    /// anchor and the main span's ends are on the concrete divider.
    pub fn cable_banks(&self, crossing: u64) -> Option<[ApproachStation; 2]> {
        self.ground_cache.cables.banks.get(&crossing).copied()
    }

    pub fn cable_approaches_in_chunk(&self, coord: ChunkCoord) -> &[ApproachSection] {
        self.ground_cache
            .cables
            .chunk(coord)
            .map_or(&[], |c| &c.sections)
    }

    #[inline]
    pub fn cable_contact(&self, x: f64, z: f64) -> Option<BridgeContact> {
        if !self.features().megaprojects {
            return None;
        }
        let chunk = self.ground_cache.cables.chunk(contact_chunk(x, z))?;
        chunk.contact(x, z)
    }

    /// Cheap narrow query for movement. No terrain, paving or building
    /// work on a point far from a cable crossing.
    #[inline]
    pub fn cable_at(&self, p: Point) -> Option<BridgeContact> {
        self.cable_contact(f64::from(p.x), f64::from(p.y))
    }

    /// Static contact without baking a terrain patch for every route node.
    /// The horizontal index rejects points outside a crossing bin first.
    #[inline]
    pub fn fitted_deck_at(&self, p: Point) -> Option<BridgeContact> {
        if let Some(contact) = self.cable_at(p) {
            return Some(contact);
        }
        if !self.features().non_grid_towns
            || !(self.stitched.as_ref().is_some_and(|s| s.near_deck(p))
                || self.county_bridges.near_deck(p)
                || self.surface_rail.near_deck(p))
        {
            return None;
        }
        slab_contact(
            &self.transport_decks_in_chunk(p.chunk()),
            f64::from(p.x),
            f64::from(p.y),
        )
    }

    /// A viaduct can only be entered from the bank where the rail and
    /// median end. Ground underneath is a different elevation, even when
    /// it has a road tile or an approach spur directly below the deck.
    pub fn deck_step(&self, from: Point, to: Point) -> Option<bool> {
        if let Some(allowed) = self.platform_step(from, to) {
            return Some(allowed);
        }
        let (a, b) = (self.fitted_deck_at(from), self.fitted_deck_at(to));
        match (a, b) {
            (None, None) => None,
            (Some(a), Some(b)) => Some(
                a.walkable()
                    && b.walkable()
                    && !matches!((a.divider,b.divider),(Some(x),Some(y)) if x != y)
                    && (a.height_m - b.height_m).abs() <= 0.45,
            ),
            (Some(deck), None) | (None, Some(deck)) => {
                let bank = if a.is_none() { from } else { to };
                Some(
                    deck.open_to_bank
                        && deck.walkable()
                        && (self.terrain_y_at(f64::from(bank.x), f64::from(bank.y))
                            - deck.height_m)
                            .abs()
                            <= 0.45
                        && self.water_table_depth_cm(bank) > 0,
                )
            }
        }
    }

    pub fn ground_patch(&self, coord: ChunkCoord, pinned: Option<Point>) -> Arc<GroundPatch> {
        self.ground_cache.patches.get_or_init((coord, pinned), || {
            let active = self.features().pcg_v2;
            let mut pads = if active {
                self.terrain_surfaces.parcel_pads(self, coord)
            } else {
                Arc::default()
            };
            if active
                && let Some(id) = pinned
                && self.is_legacy_building_suppressed(id, None)
                && let Some(plan) = self
                    .building_envelopes_in_chunk(coord)
                    .into_iter()
                    .find(|b| b.id == id)
            {
                Arc::make_mut(&mut pads).push(self.build_parcel_pad(&plan));
            }
            Arc::new(GroundPatch {
                origin: coord.origin(),
                terrain: self.terrain_surface(coord),
                rail: (active && self.features().non_grid_towns).then(|| self.rail_patch(coord)),
                walks: if active {
                    self.walks_touching(coord, pinned)
                } else {
                    Vec::new()
                },
                street: (active && self.features().non_grid_towns)
                    .then(|| self.street_surface(coord, pinned)),
                roads: if active {
                    self.transport_decks_in_chunk(coord)
                } else {
                    Arc::default()
                },
                cables: self.ground_cache.cables.chunk(coord).cloned(),
                pads,
            })
        })
    }
}

impl GroundPatch {
    #[inline]
    pub fn terrain_y(&self, x: f64, z: f64) -> f32 {
        let (u, v) = local(self.origin, x, z);
        self.terrain.as_ref().map_or(0., |s| s.elevation_m(u, v))
    }

    pub fn bridge(&self, x: f64, z: f64) -> Option<BridgeContact> {
        self.cables
            .as_ref()
            .and_then(|c| c.contact(x, z))
            .or_else(|| slab_contact(&self.roads, x, z))
    }

    /// Apply the legacy tile thickness only where the tile owns the visible
    /// surface. A street, deck or ramp supplies its own finished elevation.
    pub fn surface_y(&self, x: f64, z: f64, tile_offset_m: f32) -> f32 {
        self.support(x, z, tile_offset_m).0
    }

    /// Elevation plus structural foot clearance. Dynamic blockers and site
    /// access are resolved by the simulation after this geometric query.
    pub fn support(&self, x: f64, z: f64, tile_offset_m: f32) -> (f32, bool) {
        debug_assert_eq!(self.origin, contact_chunk(x, z).origin());
        let ground = self.terrain_y(x, z);
        let rail = self.rail.as_ref().and_then(|r| r.height(x, z));
        if let Some(deck) = self.bridge(x, z) {
            return (
                deck.height_m
                    .max(ground)
                    .max(rail.unwrap_or(f32::NEG_INFINITY)),
                deck.walkable(),
            );
        }
        let (u, v) = local(self.origin, x, z);
        let street = self.street.as_ref().and_then(|s| s.contact_local(u, v));
        let mut y = ground + street.map_or(tile_offset_m, |c| c.height_m);
        if let Some(h) = rail {
            // A projected pad beneath a reserved transport corridor is
            // not a second floor or a higher landing.
            return (y.max(h), true);
        }
        let p = contact_tile(x, z);
        for pad in self.pads.iter().filter(|pad| pad.contains_pad(p)) {
            let floor = pad.pad_cm as f32 * 0.01;
            if (0.02..=6.0).contains(&(floor - ground)) {
                y = y.max(floor);
            }
        }
        for plan in &self.walks {
            if let Some(top) = plan.height(x, z) {
                y = y.max(top);
            }
        }
        (y, true)
    }
}
