//! Tier-L0 regional megaproject spine & engineering-wonder planner (Report 15 §3B).
//!
//! Reserved strictly upstream of `NonGridTownPlan::build` so streets and oriented
//! `NonGridBuilding` footprints yield cleanly around multi-chunk spans, caissons,
//! and portal abutments. Strictly empty when `WorldFeatures::megaprojects == false`.

use std::collections::BTreeMap;

use crate::{
    CHUNK_SIZE, ChunkCoord, Point,
    region::RoadClass,
    regional::{BridgeSpan, RegionAtlas},
    sample,
};

use super::non_grid_town::OrientedBox;

/// Authoritative Tier-L0 engineering wonder category (extensible without breaking layout framing).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum MegaKind {
    CableStayedCrossing,
    GrandCentralStation,
    CathedralCistern,
}

impl MegaKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::CableStayedCrossing => "Cable-Stayed River Crossing",
            Self::GrandCentralStation => "Grand Intermodal Central Station",
            Self::CathedralCistern => "Cathedral Flood-Retention Cistern",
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
    pub connector_legs: Vec<(Point, Point, i32)>,
}

impl MegaStructurePlan {
    /// The atlas may still carry a street under a later station or raised park.
    /// Only road portals admit through traffic. Rail and pedestrian connectors
    /// lead up to the reservation, never through its floor or retaining walls.
    #[inline]
    pub fn blocks_street_traffic(&self, wx: f64, wz: f64) -> bool {
        if self
            .portals
            .iter()
            .any(|p| p.kind == MegaPortalKind::RoadDeck)
        {
            return false;
        }
        let [cx, cz] = self.bounds.center;
        let [hx, hz] = self.bounds.half_extents;
        let (dx, dz) = (wx - cx, wz - cz);
        if dx.abs().max(dz.abs()) > hx + hz {
            return false;
        }
        let (s, c) = self.bounds.angle_rad.sin_cos();
        (dx * c + dz * s).abs() <= hx && (dz * c - dx * s).abs() <= hz
    }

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

    /// Analytic [`BridgeSpan`] covering the full cable-stayed deck from `portals[0]` to `portals[1]`.
    pub fn deck_bridge_span(&self) -> Option<BridgeSpan> {
        if self.kind != MegaKind::CableStayedCrossing {
            return None;
        }
        let half_l = f64::from(self.length_m) * 0.5;
        let sin_y = self.yaw_rad.sin();
        let cos_y = self.yaw_rad.cos();
        Some(BridgeSpan {
            start: [
                f64::from(self.anchor.x) - sin_y * half_l,
                f64::from(self.anchor.y) - cos_y * half_l,
            ],
            end: [
                f64::from(self.anchor.x) + sin_y * half_l,
                f64::from(self.anchor.y) + cos_y * half_l,
            ],
            half_width: f64::from(self.width_m) * 0.5,
        })
    }

    /// Returns `true` when `point` lies on this megaproject's elevated bridge deck.
    #[inline]
    pub fn covers_bridge_deck(&self, point: Point) -> bool {
        self.deck_bridge_span()
            .is_some_and(|span| span.covers_tile(point))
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
            let mut plan = build_cable_crossing(
                seed,
                seg_idx as u64,
                anchor,
                yaw_rad,
                width_m,
                sample_height_m(anchor),
            );
            plan.connector_legs = plan_portal_connector_legs(atlas, &plan, 6);
            let plan_idx = plans.len();
            for &cc in &plan.covered_chunks {
                by_chunk.entry(cc).or_default().push(plan_idx);
            }
            plans.push(plan);
        }

        // Plan Grand Intermodal Central Station & Subterranean Cathedral Cistern near the region's
        // largest hub settlement on wide clear dry ground without disturbing cable-bridge sites.
        if let Some(hub) = settlements
            .iter()
            .max_by_key(|s| (s.radius, std::cmp::Reverse(s.id)))
            .copied()
        {
            if let Some(st_anchor) =
                find_dry_mega_pad(atlas, &plans, hub.center, 46, 28, 280, 1_600, 0)
            {
                let mut plan = build_rect_landmark(
                    seed,
                    101,
                    MegaKind::GrandCentralStation,
                    st_anchor,
                    84.0,
                    46.0,
                    20.5,
                    sample_height_m(st_anchor),
                    MegaPortalKind::RailDeck,
                );
                plan.connector_legs = plan_portal_connector_legs(atlas, &plan, 5);
                let plan_idx = plans.len();
                for &cc in &plan.covered_chunks {
                    by_chunk.entry(cc).or_default().push(plan_idx);
                }
                plans.push(plan);
            }
            if let Some(ci_anchor) =
                find_dry_mega_pad(atlas, &plans, hub.center, 42, 26, 420, 1_800, 2)
            {
                let plan = build_rect_landmark(
                    seed,
                    202,
                    MegaKind::CathedralCistern,
                    ci_anchor,
                    74.0,
                    42.0,
                    14.8,
                    sample_height_m(ci_anchor),
                    MegaPortalKind::PedestrianPromenade,
                );
                let plan_idx = plans.len();
                for &cc in &plan.covered_chunks {
                    by_chunk.entry(cc).or_default().push(plan_idx);
                }
                plans.push(plan);
            }
        }

        Self { plans, by_chunk }
    }

    pub fn plans(&self) -> &[MegaStructurePlan] {
        &self.plans
    }

    pub fn first_of_kind(&self, kind: MegaKind) -> Option<&MegaStructurePlan> {
        self.plans.iter().find(|p| p.kind == kind)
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

    /// Portal connector road legs linking megaproject portals into the regional highway/street network.
    pub(crate) fn connector_legs(&self) -> impl Iterator<Item = (Point, Point, i32)> + '_ {
        self.plans
            .iter()
            .flat_map(|p| p.connector_legs.iter().copied())
    }

    pub(crate) fn encode_binary(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&(self.plans.len() as u32).to_le_bytes());
        for p in &self.plans {
            out.extend_from_slice(&p.id.to_le_bytes());
            out.push(match p.kind {
                MegaKind::CableStayedCrossing => 0,
                MegaKind::GrandCentralStation => 1,
                MegaKind::CathedralCistern => 2,
            });
            match p.state {
                MegaProjectState::Operational => {
                    out.push(0);
                    out.push(0);
                }
                MegaProjectState::UnderConstruction { stage } => {
                    out.push(1);
                    out.push(stage);
                }
            }
            out.extend_from_slice(&p.anchor.x.to_le_bytes());
            out.extend_from_slice(&p.anchor.y.to_le_bytes());
            out.extend_from_slice(&p.yaw_rad.to_bits().to_le_bytes());
            out.extend_from_slice(&p.length_m.to_bits().to_le_bytes());
            out.extend_from_slice(&p.main_span_m.to_bits().to_le_bytes());
            out.extend_from_slice(&p.width_m.to_bits().to_le_bytes());
            out.extend_from_slice(&p.pylon_height_m.to_bits().to_le_bytes());
            out.extend_from_slice(&p.deck_clearance_m.to_bits().to_le_bytes());
            out.extend_from_slice(&p.water_level_m.to_bits().to_le_bytes());
            out.extend_from_slice(&p.crossing_river_width_m.to_le_bytes());
            out.extend_from_slice(&p.owner_chunk.x.to_le_bytes());
            out.extend_from_slice(&p.owner_chunk.y.to_le_bytes());
            out.extend_from_slice(&p.bounds.center[0].to_bits().to_le_bytes());
            out.extend_from_slice(&p.bounds.center[1].to_bits().to_le_bytes());
            out.extend_from_slice(&p.bounds.half_extents[0].to_bits().to_le_bytes());
            out.extend_from_slice(&p.bounds.half_extents[1].to_bits().to_le_bytes());
            out.extend_from_slice(&p.bounds.angle_rad.to_bits().to_le_bytes());
            out.extend_from_slice(&(p.covered_chunks.len() as u32).to_le_bytes());
            for c in &p.covered_chunks {
                out.extend_from_slice(&c.x.to_le_bytes());
                out.extend_from_slice(&c.y.to_le_bytes());
            }
            for portal in &p.portals {
                out.extend_from_slice(&portal.point.x.to_le_bytes());
                out.extend_from_slice(&portal.point.y.to_le_bytes());
                out.extend_from_slice(&portal.yaw_rad.to_bits().to_le_bytes());
                out.push(match portal.kind {
                    MegaPortalKind::RoadDeck => 0,
                    MegaPortalKind::RailDeck => 1,
                    MegaPortalKind::PedestrianPromenade => 2,
                });
            }
            out.extend_from_slice(&(p.connector_legs.len() as u32).to_le_bytes());
            for &(from, to, hw) in &p.connector_legs {
                out.extend_from_slice(&from.x.to_le_bytes());
                out.extend_from_slice(&from.y.to_le_bytes());
                out.extend_from_slice(&to.x.to_le_bytes());
                out.extend_from_slice(&to.y.to_le_bytes());
                out.extend_from_slice(&hw.to_le_bytes());
            }
        }
    }

    pub(crate) fn decode_binary(cur: &mut &[u8]) -> Result<Self, String> {
        let read_u8 = |c: &mut &[u8]| -> Result<u8, String> {
            let (&b, rest) = c
                .split_first()
                .ok_or_else(|| "EOF decoding MegaProjectAtlas u8".to_string())?;
            *c = rest;
            Ok(b)
        };
        let read_u16 = |c: &mut &[u8]| -> Result<u16, String> {
            let (b, rest) = c
                .split_first_chunk::<2>()
                .ok_or_else(|| "EOF decoding MegaProjectAtlas u16".to_string())?;
            *c = rest;
            Ok(u16::from_le_bytes(*b))
        };
        let read_u32 = |c: &mut &[u8]| -> Result<u32, String> {
            let (b, rest) = c
                .split_first_chunk::<4>()
                .ok_or_else(|| "EOF decoding MegaProjectAtlas u32".to_string())?;
            *c = rest;
            Ok(u32::from_le_bytes(*b))
        };
        let read_i32 = |c: &mut &[u8]| -> Result<i32, String> {
            let (b, rest) = c
                .split_first_chunk::<4>()
                .ok_or_else(|| "EOF decoding MegaProjectAtlas i32".to_string())?;
            *c = rest;
            Ok(i32::from_le_bytes(*b))
        };
        let read_u64 = |c: &mut &[u8]| -> Result<u64, String> {
            let (b, rest) = c
                .split_first_chunk::<8>()
                .ok_or_else(|| "EOF decoding MegaProjectAtlas u64".to_string())?;
            *c = rest;
            Ok(u64::from_le_bytes(*b))
        };
        let read_f32 = |c: &mut &[u8]| -> Result<f32, String> { Ok(f32::from_bits(read_u32(c)?)) };
        let read_f64 = |c: &mut &[u8]| -> Result<f64, String> { Ok(f64::from_bits(read_u64(c)?)) };

        let count = read_u32(cur)? as usize;
        if count > 1_024 {
            return Err("MegaProjectAtlas count exceeds cap".into());
        }
        let mut plans = Vec::with_capacity(count);
        let mut by_chunk: BTreeMap<ChunkCoord, Vec<usize>> = BTreeMap::new();
        for plan_idx in 0..count {
            let id = read_u64(cur)?;
            let kind = match read_u8(cur)? {
                0 => MegaKind::CableStayedCrossing,
                1 => MegaKind::GrandCentralStation,
                2 => MegaKind::CathedralCistern,
                other => return Err(format!("unknown MegaKind {other}")),
            };
            let state_tag = read_u8(cur)?;
            let stage = read_u8(cur)?;
            let state = if state_tag == 0 {
                MegaProjectState::Operational
            } else {
                MegaProjectState::UnderConstruction { stage }
            };
            let anchor = Point::new(read_i32(cur)?, read_i32(cur)?);
            let yaw_rad = read_f64(cur)?;
            let length_m = read_f32(cur)?;
            let main_span_m = read_f32(cur)?;
            let width_m = read_f32(cur)?;
            let pylon_height_m = read_f32(cur)?;
            let deck_clearance_m = read_f32(cur)?;
            let water_level_m = read_f32(cur)?;
            let crossing_river_width_m = read_u16(cur)?;
            let owner_chunk = ChunkCoord::new(read_i32(cur)?, read_i32(cur)?);
            let bounds = OrientedBox {
                center: [read_f64(cur)?, read_f64(cur)?],
                half_extents: [read_f64(cur)?, read_f64(cur)?],
                angle_rad: read_f64(cur)?,
            };
            let cc_len = read_u32(cur)? as usize;
            if cc_len > 100_000 {
                return Err("covered_chunks exceeds cap".into());
            }
            let mut covered_chunks = Vec::with_capacity(cc_len);
            for _ in 0..cc_len {
                let cc = ChunkCoord::new(read_i32(cur)?, read_i32(cur)?);
                by_chunk.entry(cc).or_default().push(plan_idx);
                covered_chunks.push(cc);
            }
            let decode_portal = |c: &mut &[u8]| -> Result<MegaPortal, String> {
                let point = Point::new(read_i32(c)?, read_i32(c)?);
                let yaw_rad = read_f64(c)?;
                let kind = match read_u8(c)? {
                    0 => MegaPortalKind::RoadDeck,
                    1 => MegaPortalKind::RailDeck,
                    2 => MegaPortalKind::PedestrianPromenade,
                    other => return Err(format!("unknown MegaPortalKind {other}")),
                };
                Ok(MegaPortal {
                    point,
                    yaw_rad,
                    kind,
                })
            };
            let portals = [decode_portal(cur)?, decode_portal(cur)?];
            let leg_len = read_u32(cur)? as usize;
            if leg_len > 1_024 {
                return Err("connector_legs exceeds cap".into());
            }
            let mut connector_legs = Vec::with_capacity(leg_len);
            for _ in 0..leg_len {
                let from = Point::new(read_i32(cur)?, read_i32(cur)?);
                let to = Point::new(read_i32(cur)?, read_i32(cur)?);
                let hw = read_i32(cur)?;
                connector_legs.push((from, to, hw));
            }
            plans.push(MegaStructurePlan {
                id,
                kind,
                state,
                anchor,
                yaw_rad,
                length_m,
                main_span_m,
                width_m,
                pylon_height_m,
                deck_clearance_m,
                water_level_m,
                crossing_river_width_m,
                owner_chunk,
                bounds,
                covered_chunks,
                portals,
                connector_legs,
            });
        }
        Ok(Self { plans, by_chunk })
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
        connector_legs: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn find_dry_mega_pad(
    atlas: &RegionAtlas,
    existing: &[MegaStructurePlan],
    center: Point,
    half_x: i32,
    half_z: i32,
    min_r: i32,
    max_r: i32,
    quadrant_bias: i32,
) -> Option<Point> {
    let step = 32_i32;
    let mut r = min_r;
    while r <= max_r {
        for q in 0..4 {
            let qi = (q + quadrant_bias) % 4;
            let sx = if qi == 0 || qi == 3 { 1 } else { -1 };
            let sz = if qi < 2 { 1 } else { -1 };
            let mut off = 0;
            while off <= r {
                let candidates = [
                    Point::new(center.x + sx * r, center.y + sz * off),
                    Point::new(center.x + sx * off, center.y + sz * r),
                ];
                for cand in candidates {
                    if existing.iter().any(|p| {
                        f64::from(p.anchor.x - cand.x).hypot(f64::from(p.anchor.y - cand.y)) < 260.0
                    }) {
                        continue;
                    }
                    let mut ok = true;
                    'grid: for dz in (-half_z..=half_z).step_by(8) {
                        for dx in (-half_x..=half_x).step_by(8) {
                            let pt = Point::new(cand.x + dx, cand.y + dz);
                            let Some(s) = atlas.sample(pt) else {
                                ok = false;
                                break 'grid;
                            };
                            if !atlas.is_dry_ground(pt) || s.road.is_some() || atlas.county_road(pt)
                            {
                                ok = false;
                                break 'grid;
                            }
                        }
                    }
                    if ok {
                        return Some(cand);
                    }
                }
                off += step;
            }
        }
        r += step;
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn build_rect_landmark(
    seed: u64,
    ordinal: u64,
    kind: MegaKind,
    anchor: Point,
    width_x_m: f32,
    depth_z_m: f32,
    height_m: f32,
    ground_y_m: f32,
    portal_kind: MegaPortalKind,
) -> MegaStructurePlan {
    let half_w = f64::from(width_x_m) * 0.5 + 3.0;
    let half_d = f64::from(depth_z_m) * 0.5 + 3.0;
    let portals = [
        MegaPortal {
            point: Point::new(anchor.x - (width_x_m * 0.5).round() as i32, anchor.y),
            yaw_rad: std::f64::consts::FRAC_PI_2,
            kind: portal_kind,
        },
        MegaPortal {
            point: Point::new(anchor.x + (width_x_m * 0.5).round() as i32, anchor.y),
            yaw_rad: -std::f64::consts::FRAC_PI_2,
            kind: portal_kind,
        },
    ];
    let bounds = OrientedBox {
        center: [f64::from(anchor.x), f64::from(anchor.y)],
        half_extents: [half_w, half_d],
        angle_rad: 0.0,
    };
    let reach = half_w.hypot(half_d).ceil() as i32 + CHUNK_SIZE;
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
        0x7e6a_0002,
        anchor.x,
        anchor.y,
    );
    MegaStructurePlan {
        id,
        kind,
        state: MegaProjectState::Operational,
        anchor,
        yaw_rad: 0.0,
        length_m: depth_z_m,
        main_span_m: width_x_m,
        width_m: width_x_m,
        pylon_height_m: height_m,
        deck_clearance_m: 0.0,
        water_level_m: ground_y_m,
        crossing_river_width_m: 0,
        owner_chunk: anchor.chunk(),
        bounds,
        covered_chunks,
        portals,
        connector_legs: Vec::new(),
    }
}

fn plan_portal_connector_legs(
    atlas: &RegionAtlas,
    plan: &MegaStructurePlan,
    half_width: i32,
) -> Vec<(Point, Point, i32)> {
    let mut legs = Vec::new();
    for portal in &plan.portals {
        let p = portal.point;
        // Project an outward lead apron 18 m past the portal abutment so approaching lanes align
        // straight onto the bridge/station deck before curving toward the nearest regional road.
        let pdx = f64::from(p.x - plan.anchor.x);
        let pdy = f64::from(p.y - plan.anchor.y);
        let plen = pdx.hypot(pdy);
        let out_dir = if plen > 1.0 {
            [pdx / plen, pdy / plen]
        } else {
            [plan.yaw_rad.sin(), plan.yaw_rad.cos()]
        };
        let lead = Point::new(
            (f64::from(p.x) + out_dir[0] * 18.0).round() as i32,
            (f64::from(p.y) + out_dir[1] * 18.0).round() as i32,
        );
        let start = if RegionAtlas::contains(lead) && atlas.is_dry_ground(lead) {
            if lead != p {
                legs.push((p, lead, half_width));
            }
            lead
        } else {
            p
        };

        // Search for the nearest regional trunk/collector/local road point on the same river side.
        let sx = f64::from(start.x);
        let sy = f64::from(start.y);
        let ax_c = f64::from(plan.anchor.x);
        let ay_c = f64::from(plan.anchor.y);
        let portal_side = (sx - ax_c) * out_dir[0] + (sy - ay_c) * out_dir[1];

        let mut best: Option<(i64, Point)> = None;
        for link in atlas.roads() {
            let bonus = match link.class {
                RoadClass::Highway => -120_000_i64,
                RoadClass::Collector => -50_000_i64,
                RoadClass::Local => 0,
            };
            for seg in link.points.windows(2) {
                let x0 = f64::from(seg[0].x);
                let y0 = f64::from(seg[0].y);
                let vx = f64::from(seg[1].x - seg[0].x);
                let vy = f64::from(seg[1].y - seg[0].y);
                let l2 = vx * vx + vy * vy;
                let t = if l2 > 1.0 {
                    (((sx - x0) * vx + (sy - y0) * vy) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cand = Point::new((x0 + vx * t).round() as i32, (y0 + vy * t).round() as i32);
                if !RegionAtlas::contains(cand) || !atlas.is_dry_ground(cand) {
                    continue;
                }
                if plan.kind == MegaKind::CableStayedCrossing {
                    let cand_side = (f64::from(cand.x) - ax_c) * out_dir[0]
                        + (f64::from(cand.y) - ay_c) * out_dir[1];
                    if cand_side * portal_side < 0.0 {
                        continue;
                    }
                }
                let d2 = i64::from(cand.x - start.x).pow(2) + i64::from(cand.y - start.y).pow(2);
                if d2 <= 4_800 * 4_800 {
                    let score = d2 + bonus;
                    if best.is_none_or(|b| (score, cand.x, cand.y) < (b.0, b.1.x, b.1.y)) {
                        best = Some((score, cand));
                    }
                }
            }
        }

        if best.is_none() {
            // Fallback to nearest settlement edge on the same side.
            for s in atlas.settlements() {
                if plan.kind == MegaKind::CableStayedCrossing {
                    let cand_side = (f64::from(s.center.x) - ax_c) * out_dir[0]
                        + (f64::from(s.center.y) - ay_c) * out_dir[1];
                    if cand_side * portal_side < 0.0 {
                        continue;
                    }
                }
                let d2 =
                    i64::from(s.center.x - start.x).pow(2) + i64::from(s.center.y - start.y).pow(2);
                if best.is_none_or(|b| (d2, s.center.x, s.center.y) < (b.0, b.1.x, b.1.y)) {
                    best = Some((d2, s.center));
                }
            }
        }

        if let Some((_, join)) = best
            && join != start
        {
            legs.push((start, join, half_width));
        }
    }
    legs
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
        assert!(!plan.blocks_street_traffic(f64::from(anchor.x), f64::from(anchor.y)));
        let d = f64::from(plan.portals[1].point.x - plan.portals[0].point.x)
            .hypot(f64::from(plan.portals[1].point.y - plan.portals[0].point.y));
        assert!((d - f64::from(plan.length_m)).abs() <= 2.5);
    }

    #[test]
    fn rectangular_engineering_wonders_cover_owner_chunk_and_portals() {
        let st = build_rect_landmark(
            42,
            101,
            MegaKind::GrandCentralStation,
            Point::new(1000, -1000),
            84.0,
            46.0,
            20.5,
            0.0,
            MegaPortalKind::RailDeck,
        );
        let ci = build_rect_landmark(
            42,
            202,
            MegaKind::CathedralCistern,
            Point::new(1500, -1000),
            74.0,
            42.0,
            14.8,
            0.0,
            MegaPortalKind::PedestrianPromenade,
        );
        assert_eq!(st.kind, MegaKind::GrandCentralStation);
        assert_eq!(ci.kind, MegaKind::CathedralCistern);
        assert!(st.covered_chunks.contains(&st.owner_chunk));
        assert!(ci.covered_chunks.contains(&ci.owner_chunk));
        assert_eq!(st.portals[1].point.x - st.portals[0].point.x, 84);
        for mut plan in [st, ci] {
            let [cx, cz] = plan.bounds.center;
            let [hx, hz] = plan.bounds.half_extents;
            assert!(plan.blocks_street_traffic(cx + hx, cz - hz));
            assert!(!plan.blocks_street_traffic(cx, cz + hz + 0.01));
            plan.bounds.angle_rad = std::f64::consts::FRAC_PI_2;
            assert!(plan.blocks_street_traffic(cx, cz + hx - 0.01));
            assert!(!plan.blocks_street_traffic(cx + hz + 0.01, cz));
        }
    }
}
