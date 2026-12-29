//! One section schedule for a cable crossing: dressed girder, roadway,
//! elevated footways and the centre median. Its profile is polygonal so a
//! sample between two ribs is exactly on the two triangles joining them.

use super::super::{MegaKind, MegaStructurePlan};
use super::{ApproachSection, BridgeContact, RegionalWorld, approach};
use crate::{ChunkCoord, Point};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub struct CableDeck {
    pub id: u64,
    pub anchor: Point,
    pub tangent: [f64; 2],
    pub half_length: f64,
    pub half_width: f64,
    crown: f32,
}

impl MegaStructurePlan {
    pub fn cable_deck(&self) -> Option<CableDeck> {
        if self.kind != MegaKind::CableStayedCrossing {
            return None;
        }
        let (s, c) = self.yaw_rad.sin_cos();
        Some(CableDeck {
            id: self.id,
            anchor: self.anchor,
            tangent: [s, c],
            half_length: f64::from(self.length_m) * 0.5,
            half_width: f64::from(self.width_m) * 0.5,
            crown: self.water_level_m + self.deck_clearance_m,
        })
    }
}

impl CableDeck {
    pub const SEGMENTS: usize = 24;
    pub const WALK_WIDTH: f64 = 2.05;
    pub const PAVING_M: f32 = 0.03;
    pub const WALK_RISE_M: f32 = 0.20;
    pub const MEDIAN_HALF_M: f64 = 0.34;

    /// Keep the specified navigation clearance at the crown. The two
    /// approach viaducts carry the descent to the banks. The grade reaches
    /// 4% at the ends of the main span.
    pub fn beam_y(&self, along: f64) -> f32 {
        let last = (Self::SEGMENTS / 2) as f64;
        let t = (along.abs() / self.half_length).min(1.) * last;
        let k = t.floor();
        let drop = self.half_length * 0.02 / (last * last);
        self.crown - (drop * (k * k + (2. * k + 1.) * (t - k))) as f32
    }

    #[inline]
    pub fn road_half_width(&self) -> f64 {
        self.half_width - Self::WALK_WIDTH
    }

    #[inline]
    pub fn world(&self, lateral: f64, along: f64) -> [f64; 2] {
        let [s, c] = self.tangent;
        [
            f64::from(self.anchor.x) + along * s + lateral * c,
            f64::from(self.anchor.y) + along * c - lateral * s,
        ]
    }

    #[inline]
    pub fn local(&self, x: f64, z: f64) -> (f64, f64) {
        let [s, c] = self.tangent;
        let (dx, dz) = (x - f64::from(self.anchor.x), z - f64::from(self.anchor.y));
        (dx * c - dz * s, dx * s + dz * c)
    }

    pub fn contact(&self, x: f64, z: f64) -> Option<BridgeContact> {
        let (lat, along) = self.local(x, z);
        if along.abs() > self.half_length + 1e-7 || lat.abs() > self.half_width {
            return None;
        }
        let road = self.road_half_width();
        let promenade = lat.abs() > road;
        let y =
            self.beam_y(along) + Self::PAVING_M + if promenade { Self::WALK_RISE_M } else { 0. };
        let nose = lat.abs() - Self::MEDIAN_HALF_M;
        Some(BridgeContact {
            height_m: y,
            tangent: self.tangent,
            motor_margin_m: nose.min(road - lat.abs()) as f32,
            walking_margin_m: nose.min(self.half_width - 0.13 - lat.abs()) as f32,
            divider: Some((self.id, lat.signum() as i8)),
            promenade,
            open_to_bank: false,
        })
    }
}

#[derive(Default)]
pub(super) struct CableChunk {
    decks: Vec<CableDeck>,
    pub(super) sections: Vec<ApproachSection>,
}

impl CableChunk {
    pub(super) fn contact(&self, x: f64, z: f64) -> Option<BridgeContact> {
        self.decks
            .iter()
            .find_map(|deck| deck.contact(x, z))
            .or_else(|| self.sections.iter().find_map(|s| s.contact(x, z)))
    }
}

#[derive(Default)]
pub(super) struct CableNetwork {
    pub(super) displaced: FxHashSet<Point>,
    bins: FxHashMap<ChunkCoord, Arc<CableChunk>>,
    pub(super) banks: FxHashMap<u64, [super::ApproachStation; 2]>,
}

impl CableNetwork {
    pub(super) fn fit(region: &RegionalWorld) -> Self {
        let mut bins: FxHashMap<ChunkCoord, CableChunk> = FxHashMap::default();
        let mut banks = FxHashMap::default();
        for plan in region.megaprojects() {
            let Some(deck) = plan.cable_deck() else {
                continue;
            };
            for &cc in &plan.covered_chunks {
                bins.entry(cc).or_default().decks.push(deck);
            }
            let approaches = [0, 1].map(|end| approach::fit(region, plan, deck, end));
            if let [Some(a), Some(b)] = approaches.each_ref().map(|s| s.last().map(|s| s.b)) {
                banks.insert(deck.id, [a, b]);
            }
            for approach in approaches {
                for section in approach {
                    let (lo, hi) = section.chunks();
                    for y in lo.y..=hi.y {
                        for x in lo.x..=hi.x {
                            bins.entry(ChunkCoord::new(x, y))
                                .or_default()
                                .sections
                                .push(section);
                        }
                    }
                }
            }
        }
        let mut network = Self {
            displaced: FxHashSet::default(),
            banks,
            bins: bins.into_iter().map(|(cc, c)| (cc, Arc::new(c))).collect(),
        };
        // Reserve lots by identity. Editing only the struck tiles would
        // leave a partial building with rooms or doors on the carriageway.
        network.displaced = network
            .footprint()
            .filter_map(|p| region.building_id_at(p))
            .collect();
        network
    }

    /// Include the median, footways and tapered landings. These have a
    /// different footprint from the stitched road used for lot admission.
    pub(super) fn footprint(&self) -> impl Iterator<Item = Point> + '_ {
        self.bins.iter().flat_map(|(coord, chunk)| {
            let origin = coord.origin();
            (0..crate::CHUNK_SIZE).flat_map(move |dy| {
                (0..crate::CHUNK_SIZE).filter_map(move |dx| {
                    let p = Point::new(origin.x + dx, origin.y + dy);
                    chunk.contact(f64::from(p.x), f64::from(p.y)).map(|_| p)
                })
            })
        })
    }

    #[inline]
    pub(super) fn chunk(&self, cc: ChunkCoord) -> Option<&Arc<CableChunk>> {
        self.bins.get(&cc)
    }
}
