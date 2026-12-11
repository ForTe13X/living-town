//! Tier-L0 regional megaproject spine & engineering-wonder planner (Report 15 §3B).
//!
//! Reserved strictly upstream of `NonGridTownPlan::build` so streets and oriented
//! `NonGridBuilding` footprints yield cleanly around multi-chunk spans, caissons,
//! and portal abutments. Strictly empty when `WorldFeatures::megaprojects == false`.

use std::collections::BTreeMap;

use crate::{CHUNK_SIZE, ChunkCoord, Point, regional::RegionAtlas, sample};

use super::non_grid_town::OrientedBox;

/// Authoritative Tier-L0 engineering wonder category (extensible without breaking layout framing).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum MegaKind {
    CableStayedCrossing,
}

impl MegaKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::CableStayedCrossing => "Cable-Stayed River Crossing",
        }
    }
}

/// Lifecycle state supporting future phased construction progression (ISIC F41-F42).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MegaProjectState {
    Operational,
    UnderConstruction { stage: u8 },
}

/// Endpoint socket connecting a multi-chunk megaproject cleanly into regional transport graphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MegaPortalKind {
    RoadDeck,
    RailDeck,
    PedestrianPromenade,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MegaPortal {
    pub point: Point,
    pub yaw_rad: f64,
    pub kind: MegaPortalKind,
}

/// Authoritative multi-chunk megaproject footprint shared by `NonGridTownAtlas` reservation,
/// Ring-0/1 modular geometry emission, and Ring-2/Ring-3 horizon beacon silhouettes.
#[derive(Clone, Debug, PartialEq)]
pub struct MegaStructurePlan {
    pub id: u64,
    pub kind: MegaKind,
    pub state: MegaProjectState,
    pub anchor: Point,
    /// Span axis heading (`+local Z = (sin yaw, cos yaw)`).
    pub yaw_rad: f64,
    pub length_m: f32,
    pub main_span_m: f32,
    pub width_m: f32,
    pub pylon_height_m: f32,
    pub deck_clearance_m: f32,
    pub water_level_m: f32,
    pub crossing_river_width_m: u16,
    pub owner_chunk: ChunkCoord,
    pub bounds: OrientedBox,
    pub covered_chunks: Vec<ChunkCoord>,
    pub portals: [MegaPortal; 2],
}

impl MegaStructurePlan {
    /// Walkable riverbank overlook viewpoint oriented near `anchor` to keep the crossing central.
    pub fn showcase_point(&self) -> Point {
        let sin_y = self.yaw_rad.sin();
        let cos_y = self.yaw_rad.cos();
        let along = f64::from(self.main_span_m) * 0.34;
        let side = f64::from(self.width_m) * 0.72;
        Point::new(
            (f64::from(self.anchor.x) - sin_y * along + cos_y * side).round() as i32,
            (f64::from(self.anchor.y) - cos_y * along - sin_y * side).round() as i32,
        )
    }
}

#[derive(Clone, Debug, Default)]
pub struct MegaProjectAtlas {
    plans: Vec<MegaStructurePlan>,
    by_chunk: BTreeMap<ChunkCoord, Vec<usize>>,
}

const MAX_REGIONAL_CROSSINGS: usize = 2;
const MIN_CROSSING_SPACING_M: f64 = 2_400.0;

impl MegaProjectAtlas {
    /// Plan geographically grounded cable-stayed crossings over the widest navigable rivers in
    /// the atlas, preferring spans close to major settlements while maintaining wide separation.
    pub(crate) fn build(
        seed: u64,
        atlas: &RegionAtlas,
        sample_height_m: impl Fn(Point) -> f32,
    ) -> Self {
        let rivers = atlas.rivers();
        if rivers.is_empty() {
            return Self::default();
        }
        let settlements = atlas.settlements();
        let mut candidates: Vec<(i64, usize, Point, f64, u16)> = Vec::new();
        for (idx, seg) in rivers.iter().enumerate() {
            let rx = f64::from(seg.to.x - seg.from.x);
            let rz = f64::from(seg.to.y - seg.from.y);
            let seg_len = rx.hypot(rz);
            if seg_len < 12.0 {
                continue;
            }
            let mid = Point::new(
                seg.from.x + (seg.to.x - seg.from.x) / 2,
                seg.from.y + (seg.to.y - seg.from.y) / 2,
            );
            // Cross strictly perpendicular to the river centerline.
            let perp_x = -rz / seg_len;
            let perp_z = rx / seg_len;
            let yaw_rad = perp_x.atan2(perp_z);
            let nearest_dist = settlements
                .iter()
                .map(|s| {
                    f64::from(s.center.x - mid.x)
                        .hypot(f64::from(s.center.y - mid.y))
                        .round() as i64
                })
                .min()
                .unwrap_or(5_000);
            // Prefer navigable, realistically crossable river channels (18..=72 m) near settlements
            // where both riverbanks and twin inverted-Y pylons anchor firmly across the waterway.
            let channel_bonus: i64 = if (18..=72).contains(&seg.width_m) {
                25_000 + i64::from(seg.width_m) * 120
            } else {
                i64::from(seg.width_m.min(90)) * 60
            };
            let score = channel_bonus - nearest_dist.min(4_500);
            candidates.push((score, idx, mid, yaw_rad, seg.width_m));
        }
        candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        let mut plans = Vec::new();
        let mut by_chunk: BTreeMap<ChunkCoord, Vec<usize>> = BTreeMap::new();
        for &(_, seg_idx, anchor, yaw_rad, width_m) in &candidates {
            if plans.len() >= MAX_REGIONAL_CROSSINGS {
                break;
            }
            if !plans.is_empty() && width_m < 20 {
                break;
            }
            let far_enough = plans.iter().all(|p: &MegaStructurePlan| {
                f64::from(p.anchor.x - anchor.x).hypot(f64::from(p.anchor.y - anchor.y))
                    >= MIN_CROSSING_SPACING_M
            });
            if !far_enough {
                continue;
            }
            let plan = build_cable_crossing(
                seed,
                seg_idx as u64,
                anchor,
                yaw_rad,
                width_m,
                sample_height_m(anchor),
            );
            let plan_idx = plans.len();
            for &cc in &plan.covered_chunks {
                by_chunk.entry(cc).or_default().push(plan_idx);
            }
            plans.push(plan);
        }

        Self { plans, by_chunk }
    }

    pub fn plans(&self) -> &[MegaStructurePlan] {
        &self.plans
    }

    pub fn in_chunk(&self, coord: ChunkCoord) -> Vec<&MegaStructurePlan> {
        self.by_chunk
            .get(&coord)
            .map(|ids| ids.iter().map(|&i| &self.plans[i]).collect())
            .unwrap_or_default()
    }

    /// Reserved oriented footprints forwarded into `NonGridTownAtlas::build_with_reserved`.
    pub(crate) fn reserved_obbs(&self) -> Vec<OrientedBox> {
        self.plans.iter().map(|p| p.bounds).collect()
    }
}

fn build_cable_crossing(
    seed: u64,
    ordinal: u64,
    anchor: Point,
    yaw_rad: f64,
    river_width_m: u16,
    water_level_m: f32,
) -> MegaStructurePlan {
    let main_span_m = (f32::from(river_width_m) * 1.55).clamp(56.0, 96.0);
    let length_m = (main_span_m * 1.76).clamp(108.0, 176.0);
    let width_m = 16.4_f32;
    let pylon_height_m = (main_span_m * 0.56).clamp(38.0, 58.0);
    let deck_clearance_m = 16.5_f32;
    let half_l = f64::from(length_m) * 0.5;
    let half_w = f64::from(width_m) * 0.5 + 3.0;
    let sin_y = yaw_rad.sin();
    let cos_y = yaw_rad.cos();
    let portals = [
        MegaPortal {
            point: Point::new(
                (f64::from(anchor.x) - sin_y * half_l).round() as i32,
                (f64::from(anchor.y) - cos_y * half_l).round() as i32,
            ),
            yaw_rad,
            kind: MegaPortalKind::RoadDeck,
        },
        MegaPortal {
            point: Point::new(
                (f64::from(anchor.x) + sin_y * half_l).round() as i32,
                (f64::from(anchor.y) + cos_y * half_l).round() as i32,
            ),
            yaw_rad: yaw_rad + std::f64::consts::PI,
            kind: MegaPortalKind::RoadDeck,
        },
    ];
    let bounds = OrientedBox {
        center: [f64::from(anchor.x), f64::from(anchor.y)],
        half_extents: [half_w, half_l],
        angle_rad: -yaw_rad,
    };
    let reach = half_l.hypot(half_w).ceil() as i32 + CHUNK_SIZE;
    let c0 = Point::new(anchor.x - reach, anchor.y - reach).chunk();
    let c1 = Point::new(anchor.x + reach, anchor.y + reach).chunk();
    let mut covered_chunks = Vec::new();
    for cy in c0.y..=c1.y {
        for cx in c0.x..=c1.x {
            covered_chunks.push(ChunkCoord::new(cx, cy));
        }
    }
    let id = sample(
        seed ^ ordinal.wrapping_mul(0x9e37_79b9),
        0x7e6a_0001,
        anchor.x,
        anchor.y,
    );
    MegaStructurePlan {
        id,
        kind: MegaKind::CableStayedCrossing,
        state: MegaProjectState::Operational,
        anchor,
        yaw_rad,
        length_m,
        main_span_m,
        width_m,
        pylon_height_m,
        deck_clearance_m,
        water_level_m,
        crossing_river_width_m: river_width_m,
        owner_chunk: anchor.chunk(),
        bounds,
        covered_chunks,
        portals,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cable_crossing_plan_has_ferry_clearance_and_symmetric_portals() {
        let anchor = Point::new(400, -240);
        let plan = build_cable_crossing(42, 0, anchor, 0.35, 52, 0.0);
        assert_eq!(plan.kind, MegaKind::CableStayedCrossing);
        assert!(plan.deck_clearance_m >= 16.0);
        assert!(plan.pylon_height_m >= 38.0);
        assert!(plan.covered_chunks.contains(&plan.owner_chunk));
        let d = f64::from(plan.portals[1].point.x - plan.portals[0].point.x)
            .hypot(f64::from(plan.portals[1].point.y - plan.portals[0].point.y));
        assert!((d - f64::from(plan.length_m)).abs() <= 2.5);
    }
}
