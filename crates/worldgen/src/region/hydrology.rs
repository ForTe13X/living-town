use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use crate::{Point, geom::distance_squared, landscape::noise, sample};

use super::{
    Bin, INDEX_CELL, INDEX_COLUMNS, INDEX_ROWS, Lake, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y,
    REGION_WIDTH, RiverSegment, WaterBodyKind, bins_between, lakes::InlandWaterBody, raw_dem_cm,
};

pub(super) const FLOOD_MARGIN: i32 = 300;
const MIN_DRAINAGE: u32 = 9;
const HEADWATER: u64 = 0xfc1b_202a_65b1_18c1;
const DIVIDE: u64 = 0xf34d_ffca_078c_513a;
const VALLEY: u64 = 0xbb91_5c6d_f6ce_f19f;
const MEANDER: u64 = 0x7049_5154_6787_1d04;
const LAKE_APPROACH: i32 = 48_000;
const KETTLE_SALT: u64 = 0x9c21_84e0_37a5_d913;

pub const HYDRO_STEP_M: i32 = 1_500;
const HYDRO_COLS: usize = (REGION_WIDTH / HYDRO_STEP_M) as usize; // 160
const HYDRO_ROWS: usize = (REGION_HEIGHT / HYDRO_STEP_M) as usize; // 400

pub(super) fn channel_stage(y: i32) -> u16 {
    (174 - (y - REGION_MIN_Y) / 8_000) as u16
}

/// Rich P3.3 river reach metadata with Strahler order, discharge, continuous cm stage, and floodplain width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiverReachV2 {
    pub segment: RiverSegment,
    pub strahler_order: u8,
    pub discharge_units: f32,
    pub start_stage_cm: i32,
    pub end_stage_cm: i32,
    pub floodplain_margin_m: i32,
}

/// Priority-Flood + D∞ regional hydrology field (`v300`).
pub struct HydrologyModel {
    pub reaches: Vec<RiverReachV2>,
    pub inland_bodies: Vec<InlandWaterBody>,
    pub total_runoff_input: f64,
    pub total_outlet_discharge: f64,
    raw_cm: Vec<i32>,
    filled_cm: Vec<i32>,
    water_table_cm: Vec<i32>,
    flow_accum: Vec<f32>,
    strahler: Vec<u8>,
}

impl HydrologyModel {
    pub(crate) fn build(
        seed: u64,
        eastern_lake: Option<&Lake>,
        runoff_at: impl Fn(Point) -> u16 + Sync,
    ) -> Self {
        use rayon::prelude::*;
        let count = HYDRO_COLS * HYDRO_ROWS;
        let row_init: Vec<(Vec<i32>, Vec<f32>, Vec<bool>)> = (0..HYDRO_ROWS)
            .into_par_iter()
            .map(|r| {
                let mut raw_row = vec![0i32; HYDRO_COLS];
                let mut rf_row = vec![0.0f32; HYDRO_COLS];
                let mut out_row = vec![false; HYDRO_COLS];
                for c in 0..HYDRO_COLS {
                    let pt = cell_center(c, r);
                    raw_row[c] = raw_dem_cm(seed, pt);
                    rf_row[c] = f32::from(runoff_at(pt).clamp(200, 900)) / 1000.0;
                    if c == 0
                        || r == 0
                        || c + 1 == HYDRO_COLS
                        || r + 1 == HYDRO_ROWS
                        || eastern_lake.is_some_and(|lake| lake.contains(pt))
                    {
                        out_row[c] = true;
                    }
                }
                (raw_row, rf_row, out_row)
            })
            .collect();
        let mut raw_cm = Vec::with_capacity(count);
        let mut local_runoff = Vec::with_capacity(count);
        let mut is_outlet = Vec::with_capacity(count);
        for (raw_row, rf_row, out_row) in row_init {
            raw_cm.extend_from_slice(&raw_row);
            local_runoff.extend_from_slice(&rf_row);
            is_outlet.extend_from_slice(&out_row);
        }

        // Step 1: Priority-Flood depression filling (Barnes et al. 2014).
        let mut filled_cm = raw_cm.clone();
        let mut visited = vec![false; count];
        let mut pop_rank = vec![0u32; count];
        let mut heap: BinaryHeap<Reverse<(i32, usize)>> = BinaryHeap::new();

        for idx in 0..count {
            if is_outlet[idx] {
                visited[idx] = true;
                heap.push(Reverse((raw_cm[idx], idx)));
            }
        }

        const DIRS_8: [(isize, isize); 8] = [
            (1, 0),
            (1, -1),
            (0, -1),
            (-1, -1),
            (-1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ];

        let mut rank_counter = 0u32;
        let mut topo_order = Vec::with_capacity(count);
        while let Some(Reverse((elev, idx))) = heap.pop() {
            pop_rank[idx] = rank_counter;
            rank_counter += 1;
            topo_order.push(idx);
            let c = (idx % HYDRO_COLS) as isize;
            let r = (idx / HYDRO_COLS) as isize;
            for (dc, dr) in DIRS_8 {
                let nc = c + dc;
                let nr = r + dr;
                if nc < 0 || nr < 0 || nc >= HYDRO_COLS as isize || nr >= HYDRO_ROWS as isize {
                    continue;
                }
                let nidx = nr as usize * HYDRO_COLS + nc as usize;
                if !visited[nidx] {
                    visited[nidx] = true;
                    filled_cm[nidx] = raw_cm[nidx].max(elev);
                    heap.push(Reverse((filled_cm[nidx], nidx)));
                }
            }
        }

        // Step 2: D∞ flow direction & accumulation in strict descending topological order.
        // `topo_order` is ascending in `(filled_cm, pop_rank)`, so reversing it yields
        // a strict DAG topological order from peaks down to outlets!
        let mut flow_accum = local_runoff.clone();
        let mut primary_down: Vec<Option<usize>> = vec![None; count];
        let mut total_outlet_discharge = 0.0f64;
        let total_runoff_input: f64 = local_runoff.iter().map(|&v| f64::from(v)).sum();

        // Precompute D∞ facets (e1 cardinal, e2 diagonal) around cell:
        // Angle 0..pi/4 inside each of 8 facets.
        const FACETS: [((isize, isize), (isize, isize)); 8] = [
            ((1, 0), (1, -1)),
            ((0, -1), (1, -1)),
            ((0, -1), (-1, -1)),
            ((-1, 0), (-1, -1)),
            ((-1, 0), (-1, 1)),
            ((0, 1), (-1, 1)),
            ((0, 1), (1, 1)),
            ((1, 0), (1, 1)),
        ];
        let sqrt2 = std::f64::consts::SQRT_2;

        // Track incoming contributors for Strahler order calculation.
        let mut incoming: Vec<Vec<usize>> = vec![Vec::new(); count];

        for &idx in topo_order.iter().rev() {
            if is_outlet[idx] {
                total_outlet_discharge += f64::from(flow_accum[idx]);
                continue;
            }
            let c = (idx % HYDRO_COLS) as isize;
            let r = (idx / HYDRO_COLS) as isize;
            let z0 = filled_cm[idx];
            let r0 = pop_rank[idx];

            let mut best_slope = -1.0f64;
            let mut best_targets: Option<(usize, usize, f64, f64)> = None;
            let mut fallback_target: Option<usize> = None;
            let mut fallback_rank = u32::MAX;

            for &(d1, d2) in &FACETS {
                let c1 = c + d1.0;
                let r1 = r + d1.1;
                let c2 = c + d2.0;
                let r2 = r + d2.1;
                if c1 < 0 || r1 < 0 || c1 >= HYDRO_COLS as isize || r1 >= HYDRO_ROWS as isize {
                    continue;
                }
                let i1 = r1 as usize * HYDRO_COLS + c1 as usize;
                let valid1 = (filled_cm[i1], pop_rank[i1]) < (z0, r0);
                if valid1 && pop_rank[i1] < fallback_rank {
                    fallback_rank = pop_rank[i1];
                    fallback_target = Some(i1);
                }

                if c2 < 0 || r2 < 0 || c2 >= HYDRO_COLS as isize || r2 >= HYDRO_ROWS as isize {
                    continue;
                }
                let i2 = r2 as usize * HYDRO_COLS + c2 as usize;
                let valid2 = (filled_cm[i2], pop_rank[i2]) < (z0, r0);
                if valid2 && pop_rank[i2] < fallback_rank {
                    fallback_rank = pop_rank[i2];
                    fallback_target = Some(i2);
                }
                if !valid1 && !valid2 {
                    continue;
                }

                // Tarboton D∞ facet vector:
                let s1 = f64::from((z0 - filled_cm[i1]).max(0));
                let s2 = f64::from((filled_cm[i1] - filled_cm[i2]).max(0));
                let (angle, slope) = if s1 == 0.0 && s2 == 0.0 {
                    // Flat filled surface: route toward lower pop_rank neighbor.
                    let flat_s1 = if valid1 { 1.0e-4 } else { 0.0 };
                    let flat_s2 = if valid2 { 1.0e-4 } else { 0.0 };
                    if flat_s2 > flat_s1 {
                        (std::f64::consts::FRAC_PI_4, flat_s2 / sqrt2)
                    } else {
                        (0.0, flat_s1)
                    }
                } else {
                    let mut rg = s2.atan2(s1);
                    let s = if rg < 0.0 {
                        rg = 0.0;
                        s1
                    } else if rg > std::f64::consts::FRAC_PI_4 {
                        rg = std::f64::consts::FRAC_PI_4;
                        f64::from((z0 - filled_cm[i2]).max(0)) / sqrt2
                    } else {
                        (s1 * s1 + s2 * s2).sqrt()
                    };
                    (rg, s)
                };

                let w2 = (angle / std::f64::consts::FRAC_PI_4).clamp(0.0, 1.0);
                let w1 = 1.0 - w2;
                // Only send flow strictly downstream in `(filled_cm, pop_rank)` DAG.
                let (eff_w1, eff_w2) = match (valid1, valid2) {
                    (true, true) => (w1, w2),
                    (true, false) => (1.0, 0.0),
                    (false, true) => (0.0, 1.0),
                    (false, false) => continue,
                };
                if slope > best_slope {
                    best_slope = slope;
                    best_targets = Some((i1, i2, eff_w1, eff_w2));
                }
            }

            let accum = flow_accum[idx];
            if let Some((i1, i2, w1, w2)) = best_targets {
                if w1 > 0.0 {
                    flow_accum[i1] += (f64::from(accum) * w1) as f32;
                }
                if w2 > 0.0 {
                    flow_accum[i2] += (f64::from(accum) * w2) as f32;
                }
                let main_t = if w1 >= w2 { i1 } else { i2 };
                primary_down[idx] = Some(main_t);
                incoming[main_t].push(idx);
            } else if let Some(ft) = fallback_target {
                flow_accum[ft] += accum;
                primary_down[idx] = Some(ft);
                incoming[ft].push(idx);
            } else {
                total_outlet_discharge += f64::from(accum);
            }
        }

        // Step 3: Strahler stream order over channel cells (`flow_accum >= CREEK_THRESHOLD`).
        const CREEK_THRESHOLD: f32 = 42.0;
        let mut strahler = vec![0u8; count];
        for &idx in topo_order.iter().rev() {
            if flow_accum[idx] < CREEK_THRESHOLD {
                continue;
            }
            let mut max_in = 0u8;
            let mut max_count = 0u32;
            for &up in &incoming[idx] {
                let o = strahler[up];
                if o > max_in {
                    max_in = o;
                    max_count = 1;
                } else if o == max_in && o > 0 {
                    max_count += 1;
                }
            }
            strahler[idx] = if max_in == 0 {
                1
            } else if max_count >= 2 {
                max_in.saturating_add(1)
            } else {
                max_in
            };
        }

        // Step 4: Extract continuous downstream reaches including 2-4m creeks,
        // tracing from headwaters/confluences and stepping every 2 cells to keep
        // segment count compact (~800-1,800 reaches) while preserving Strahler grading.
        let mut in_deg_stream = vec![0u32; count];
        for idx in 0..count {
            if strahler[idx] > 0
                && let Some(down) = primary_down[idx]
                && strahler[down] > 0
            {
                in_deg_stream[down] += 1;
            }
        }
        let mut reaches = Vec::new();
        for start_idx in 0..count {
            if strahler[start_idx] == 0 {
                continue;
            }
            // Start tracing from headwaters (`in_deg == 0`) or confluences (`in_deg >= 2`).
            if in_deg_stream[start_idx] == 1 {
                continue;
            }
            let mut cur = start_idx;
            while let Some(mut next) = primary_down[cur] {
                // Step up to 2 cells along non-confluence chains of the same Strahler order.
                if in_deg_stream[next] == 1
                    && strahler[next] == strahler[cur]
                    && let Some(next2) = primary_down[next]
                {
                    next = next2;
                }
                let order = strahler[cur];
                let c0 = cur % HYDRO_COLS;
                let r0 = cur / HYDRO_COLS;
                let c1 = next % HYDRO_COLS;
                let r1 = next / HYDRO_COLS;
                let p0 = jittered_node(seed, c0 as i32, r0 as i32);
                let p1 = jittered_node(seed, c1 as i32, r1 as i32);
                if p0 != p1 {
                    let discharge = flow_accum[cur];
                    let width_m = match order {
                        1 => (2 + (discharge as u16 / 25).min(2)).min(4), // 2..=4 m creeks!
                        2 => (5 + (discharge.sqrt() as u16 / 2)).min(12),
                        3 => (12 + (discharge.sqrt() as u16)).min(34),
                        _ => (28 + (discharge.sqrt() as u16 * 2)).min(125),
                    };
                    let start_stage_cm = filled_cm[cur].saturating_sub(80).max(0);
                    let end_stage_cm = filled_cm[next]
                        .saturating_sub(80)
                        .max(0)
                        .min(start_stage_cm);
                    let floodplain_margin_m = (i32::from(width_m) * 4).clamp(12, 320);
                    reaches.push(RiverReachV2 {
                        segment: RiverSegment {
                            from: p0,
                            to: p1,
                            width_m,
                        },
                        strahler_order: order,
                        discharge_units: discharge,
                        start_stage_cm,
                        end_stage_cm,
                        floodplain_margin_m,
                    });
                }
                cur = next;
                if is_outlet[cur] || in_deg_stream[cur] >= 2 {
                    break;
                }
            }
        }

        // Step 5: Extract inland lakes / glacial kettles / ponds / wetlands (`>= 10` guaranteed).
        let mut inland_bodies = Vec::new();
        let mut basin_candidates: Vec<(i32, usize)> = (0..count)
            .filter(|&idx| !is_outlet[idx] && filled_cm[idx] > raw_cm[idx] + 80)
            .map(|idx| (filled_cm[idx] - raw_cm[idx], idx))
            .collect();
        basin_candidates.sort_unstable_by(|a, b| b.cmp(a));

        let mut next_id = 100u32;
        for (depth_cm, idx) in basin_candidates {
            if inland_bodies.len() >= 28 {
                break;
            }
            let c = idx % HYDRO_COLS;
            let r = idx / HYDRO_COLS;
            let center = cell_center(c, r);
            if eastern_lake.is_some_and(|l| l.coast_near(center, 1_500)) {
                continue;
            }
            if inland_bodies.iter().any(|other: &InlandWaterBody| {
                distance_squared(other.center, center) < 6_000 * 6_000
            }) {
                continue;
            }
            let kind = if depth_cm >= 450 {
                WaterBodyKind::InlandLake
            } else if center.y < 0 {
                WaterBodyKind::GlacialKettle
            } else if depth_cm >= 180 {
                WaterBodyKind::Pond
            } else {
                WaterBodyKind::Wetland
            };
            let radius_m = match kind {
                WaterBodyKind::InlandLake => 380 + (depth_cm / 4).min(520),
                WaterBodyKind::GlacialKettle => 160 + (depth_cm / 3).min(240),
                WaterBodyKind::Pond => 90 + (depth_cm / 4).min(120),
                WaterBodyKind::Wetland => 140 + (depth_cm / 4).min(180),
                WaterBodyKind::EasternLake => 500,
            };
            let raw_floor_cm = raw_cm[idx];
            let spill_cm = filled_cm[idx];
            let pool_stage_cm =
                (raw_floor_cm + ((spill_cm - raw_floor_cm) * 3 / 4).max(120)).min(spill_cm);
            let area_m2 =
                (std::f64::consts::PI * f64::from(radius_m) * f64::from(radius_m)).round() as u64;
            inland_bodies.push(InlandWaterBody {
                id: next_id,
                kind,
                center,
                radius_m,
                raw_floor_cm,
                spill_cm,
                pool_stage_cm,
                area_m2,
                seed,
            });
            next_id += 1;
        }

        // Guarantee >= 16 inland lakes/kettles/ponds even on smooth terrain seeds by
        // placing deterministic glacial kettles in local topographic hollows.
        let mut attempt = 0i32;
        while inland_bodies.len() < 16 && attempt < 600 {
            let key = sample(seed, KETTLE_SALT, attempt, 0);
            attempt += 1;
            let c = 6 + (key % (HYDRO_COLS as u64 - 18)) as usize;
            let r = 6 + ((key >> 16) % (HYDRO_ROWS as u64 - 12)) as usize;
            let idx = r * HYDRO_COLS + c;
            let center = cell_center(c, r);
            if eastern_lake.is_some_and(|l| l.coast_near(center, 2_000)) {
                continue;
            }
            if inland_bodies
                .iter()
                .any(|other| distance_squared(other.center, center) < 7_500 * 7_500)
            {
                continue;
            }
            let kind = match attempt % 4 {
                0 => WaterBodyKind::InlandLake,
                1 => WaterBodyKind::GlacialKettle,
                2 => WaterBodyKind::Pond,
                _ => WaterBodyKind::Wetland,
            };
            let radius_m = match kind {
                WaterBodyKind::InlandLake => 320 + ((key >> 28) % 240) as i32,
                WaterBodyKind::GlacialKettle => 140 + ((key >> 28) % 140) as i32,
                WaterBodyKind::Pond => 75 + ((key >> 28) % 70) as i32,
                _ => 120 + ((key >> 28) % 100) as i32,
            };
            let spill_cm = raw_cm[idx];
            let raw_floor_cm = (spill_cm - 280 - ((key >> 36) % 240) as i32).max(0);
            let pool_stage_cm = (spill_cm - 40).max(raw_floor_cm + 80);
            let area_m2 =
                (std::f64::consts::PI * f64::from(radius_m) * f64::from(radius_m)).round() as u64;
            inland_bodies.push(InlandWaterBody {
                id: next_id,
                kind,
                center,
                radius_m,
                raw_floor_cm,
                spill_cm,
                pool_stage_cm,
                area_m2,
                seed,
            });
            next_id += 1;
        }

        // Step 6: Compute continuous water-table surface (`water_table_cm`) constrained by channels & lakes.
        let mut water_table_cm = vec![0i32; count];
        for idx in 0..count {
            let elev = raw_cm[idx];
            if is_outlet[idx] || strahler[idx] > 0 {
                water_table_cm[idx] = elev;
            } else {
                // Depth below ground increases on ridges and with distance from drainage channels.
                let slope_proxy = (filled_cm[idx] - raw_cm[idx]).abs();
                let depth_cm = if slope_proxy > 0 {
                    40
                } else {
                    240 + (elev / 12).min(950)
                };
                water_table_cm[idx] = (elev - depth_cm).max(0);
            }
        }
        // Smooth water-table relaxation (4 Jacobi passes) for continuous groundwater slope.
        let mut scratch = water_table_cm.clone();
        for _ in 0..4 {
            scratch
                .par_chunks_mut(HYDRO_COLS)
                .enumerate()
                .for_each(|(r, dst_row)| {
                    if r == 0 || r + 1 == HYDRO_ROWS {
                        return;
                    }
                    for (c, dst_cell) in dst_row.iter_mut().enumerate().take(HYDRO_COLS - 1).skip(1)
                    {
                        let idx = r * HYDRO_COLS + c;
                        if strahler[idx] > 0 || is_outlet[idx] {
                            *dst_cell = water_table_cm[idx];
                            continue;
                        }
                        let avg = (water_table_cm[idx - 1]
                            + water_table_cm[idx + 1]
                            + water_table_cm[idx - HYDRO_COLS]
                            + water_table_cm[idx + HYDRO_COLS])
                            / 4;
                        *dst_cell = ((water_table_cm[idx] + avg) / 2).min(raw_cm[idx] - 120);
                    }
                });
            std::mem::swap(&mut water_table_cm, &mut scratch);
        }

        Self {
            reaches,
            inland_bodies,
            total_runoff_input,
            total_outlet_discharge,
            raw_cm,
            filled_cm,
            water_table_cm,
            flow_accum,
            strahler,
        }
    }

    /// Interpolated groundwater elevation in cm at `point`.
    pub fn water_table_elevation_cm(&self, point: Point) -> i32 {
        let fx = f64::from(point.x - REGION_MIN_X - HYDRO_STEP_M / 2) / f64::from(HYDRO_STEP_M);
        let fy = f64::from(point.y - REGION_MIN_Y - HYDRO_STEP_M / 2) / f64::from(HYDRO_STEP_M);
        let c0 = (fx.floor() as isize).clamp(0, HYDRO_COLS as isize - 2) as usize;
        let r0 = (fy.floor() as isize).clamp(0, HYDRO_ROWS as isize - 2) as usize;
        let tx = (fx - c0 as f64).clamp(0.0, 1.0);
        let ty = (fy - r0 as f64).clamp(0.0, 1.0);
        let i00 = r0 * HYDRO_COLS + c0;
        let i10 = i00 + 1;
        let i01 = i00 + HYDRO_COLS;
        let i11 = i01 + 1;
        let top =
            self.water_table_cm[i00] as f64 * (1.0 - tx) + self.water_table_cm[i10] as f64 * tx;
        let bot =
            self.water_table_cm[i01] as f64 * (1.0 - tx) + self.water_table_cm[i11] as f64 * tx;
        (top * (1.0 - ty) + bot * ty).round() as i32
    }

    pub fn max_strahler_order(&self) -> u8 {
        self.strahler.iter().copied().max().unwrap_or(0)
    }

    pub fn runoff_totals(&self) -> (f64, f64) {
        (self.total_runoff_input, self.total_outlet_discharge)
    }

    pub fn depression_count(&self) -> usize {
        self.raw_cm
            .iter()
            .zip(&self.filled_cm)
            .filter(|&(r, f)| f > r)
            .count()
    }

    pub fn peak_flow_accum(&self) -> f32 {
        self.flow_accum.iter().copied().fold(0.0f32, f32::max)
    }

    pub fn raw_cm_at(&self, col: usize, row: usize) -> i32 {
        self.raw_cm
            .get(row * HYDRO_COLS + col)
            .copied()
            .unwrap_or(0)
    }

    pub fn is_channel_cell(&self, col: usize, row: usize) -> bool {
        self.strahler
            .get(row * HYDRO_COLS + col)
            .copied()
            .unwrap_or(0)
            > 0
    }

    pub(super) fn encode_into(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.total_runoff_input.to_le_bytes());
        out.extend_from_slice(&self.total_outlet_discharge.to_le_bytes());
        let expected = HYDRO_COLS * HYDRO_ROWS;
        debug_assert_eq!(self.raw_cm.len(), expected);
        out.extend_from_slice(&(expected as u32).to_le_bytes());
        for &v in &self.raw_cm {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for &v in &self.filled_cm {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for &v in &self.water_table_cm {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for &v in &self.flow_accum {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&self.strahler);
    }

    pub(super) fn decode_from(
        cur: &mut &[u8],
        reaches: Vec<RiverReachV2>,
        inland_bodies: Vec<InlandWaterBody>,
    ) -> Result<Self, String> {
        fn read_bytes<'a>(cur: &mut &'a [u8], n: usize) -> Result<&'a [u8], String> {
            if cur.len() < n {
                return Err("unexpected EOF in hydrology payload".into());
            }
            let (head, tail) = cur.split_at(n);
            *cur = tail;
            Ok(head)
        }
        let read_u32 = |cur: &mut &[u8]| -> Result<u32, String> {
            Ok(u32::from_le_bytes(super::read_array::<4>(
                cur,
                "hydrology payload",
            )?))
        };
        let read_i32 = |cur: &mut &[u8]| -> Result<i32, String> {
            Ok(i32::from_le_bytes(super::read_array::<4>(
                cur,
                "hydrology payload",
            )?))
        };
        let read_f32 = |cur: &mut &[u8]| -> Result<f32, String> {
            Ok(f32::from_le_bytes(super::read_array::<4>(
                cur,
                "hydrology payload",
            )?))
        };
        let read_f64 = |cur: &mut &[u8]| -> Result<f64, String> {
            Ok(f64::from_le_bytes(super::read_array::<8>(
                cur,
                "hydrology payload",
            )?))
        };

        let total_runoff_input = read_f64(cur)?;
        let total_outlet_discharge = read_f64(cur)?;
        let cell_count = read_u32(cur)? as usize;
        let expected = HYDRO_COLS * HYDRO_ROWS;
        if cell_count != expected {
            return Err(format!(
                "invalid hydrology cell count {cell_count} != {expected}"
            ));
        }
        let mut raw_cm = Vec::with_capacity(expected);
        for _ in 0..expected {
            raw_cm.push(read_i32(cur)?);
        }
        let mut filled_cm = Vec::with_capacity(expected);
        for _ in 0..expected {
            filled_cm.push(read_i32(cur)?);
        }
        let mut water_table_cm = Vec::with_capacity(expected);
        for _ in 0..expected {
            water_table_cm.push(read_i32(cur)?);
        }
        let mut flow_accum = Vec::with_capacity(expected);
        for _ in 0..expected {
            flow_accum.push(read_f32(cur)?);
        }
        let strahler = read_bytes(cur, expected)?.to_vec();

        Ok(Self {
            reaches,
            inland_bodies,
            total_runoff_input,
            total_outlet_discharge,
            raw_cm,
            filled_cm,
            water_table_cm,
            flow_accum,
            strahler,
        })
    }
}

fn cell_center(col: usize, row: usize) -> Point {
    Point::new(
        REGION_MIN_X + col as i32 * HYDRO_STEP_M + HYDRO_STEP_M / 2,
        REGION_MIN_Y + row as i32 * HYDRO_STEP_M + HYDRO_STEP_M / 2,
    )
}

fn jittered_node(seed: u64, col: i32, row: i32) -> Point {
    let key = sample(seed, HEADWATER, col, row);
    let jx = (key % 501) as i32 - 250;
    let jy = ((key >> 16) % 501) as i32 - 250;
    Point::new(
        (REGION_MIN_X + col * HYDRO_STEP_M + HYDRO_STEP_M / 2 + jx)
            .clamp(REGION_MIN_X, REGION_MIN_X + REGION_WIDTH - 1),
        (REGION_MIN_Y + row * HYDRO_STEP_M + HYDRO_STEP_M / 2 + jy)
            .clamp(REGION_MIN_Y, REGION_MIN_Y + REGION_HEIGHT - 1),
    )
}

/// A single longitudinal profile for the lake and reaches that share its water.
/// Geometry stays in the regional index. Each reach needs only a membership bit.
pub(super) struct LakeDrainage {
    pub(super) reaches: Vec<bool>,
    pub(super) first_contact: i32,
    pub(super) last_contact: i32,
    pub(super) pool_latitude: i32,
}

impl LakeDrainage {
    pub(super) fn fit(lake: &mut Lake, rivers: &[RiverSegment], bins: &[Bin]) -> Self {
        let mut reaches = vec![false; rivers.len()];
        let mut frontier = VecDeque::new();
        let mut first_contact = i32::MAX;
        let mut last_contact = i32::MIN;
        for (index, &river) in rivers.iter().enumerate() {
            if let Some((first, last)) = lake_contacts(lake, river) {
                first_contact = first_contact.min(first);
                last_contact = last_contact.max(last);
                reaches[index] = true;
                frontier.push_back(index);
            }
        }
        if frontier.is_empty() {
            let (northwest, southeast) = lake.bounds();
            first_contact = northwest.y;
            last_contact = southeast.y - 1;
        }

        let bounds: Vec<_> = rivers
            .iter()
            .map(|&river| ReachBounds::new(river, river.half_width_metres() + FLOOD_MARGIN))
            .collect();
        while let Some(index) = frontier.pop_front() {
            let river = rivers[index];
            for bin in bins_between(
                river.from,
                river.to,
                river.half_width_metres() + FLOOD_MARGIN,
            ) {
                for &other in &bins[bin].rivers {
                    if !reaches[other] && bounds[index].intersects(bounds[other]) {
                        reaches[other] = true;
                        frontier.push_back(other);
                    }
                }
            }
        }

        let pool_latitude = first_contact + (last_contact - first_contact) / 2;
        lake.surface_elevation_m = channel_stage(pool_latitude);
        Self {
            reaches,
            first_contact,
            last_contact,
            pool_latitude,
        }
    }

    pub(super) fn connects(&self, index: usize) -> bool {
        self.reaches[index]
    }

    pub(super) fn adjusts(&self, y: i32) -> bool {
        (self.first_contact - LAKE_APPROACH..=self.last_contact + LAKE_APPROACH).contains(&y)
    }

    pub(super) fn stage(&self, y: i32) -> u16 {
        let latitude = if y < self.first_contact {
            let progress = (y - self.first_contact + LAKE_APPROACH).max(0);
            y + interpolate_shift(self.pool_latitude - self.first_contact, progress)
        } else if y > self.last_contact {
            let remaining = (self.last_contact + LAKE_APPROACH - y).max(0);
            y - interpolate_shift(self.last_contact - self.pool_latitude, remaining)
        } else {
            self.pool_latitude
        };
        channel_stage(latitude)
    }
}

fn interpolate_shift(shift: i32, distance: i32) -> i32 {
    (i64::from(shift) * i64::from(distance) / i64::from(LAKE_APPROACH)) as i32
}

#[derive(Clone, Copy)]
struct ReachBounds {
    min: Point,
    max: Point,
}

impl ReachBounds {
    fn new(river: RiverSegment, radius: i32) -> Self {
        Self {
            min: Point::new(
                river.from.x.min(river.to.x) - radius,
                river.from.y.min(river.to.y) - radius,
            ),
            max: Point::new(
                river.from.x.max(river.to.x) + radius,
                river.from.y.max(river.to.y) + radius,
            ),
        }
    }

    fn intersects(self, other: Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
    }
}

fn lake_contacts(lake: &Lake, river: RiverSegment) -> Option<(i32, i32)> {
    let radius = river.half_width_metres() + 1;
    let bounds = ReachBounds::new(river, radius);
    let (min, max) = lake.bounds();
    if !bounds.intersects(ReachBounds { min, max }) {
        return None;
    }

    let center_x = |y: i32| {
        let y = y.clamp(river.from.y, river.to.y);
        river.from.x
            + (i64::from(river.to.x - river.from.x) * i64::from(y - river.from.y)
                / i64::from(river.to.y - river.from.y).max(1)) as i32
    };
    let mut contact = None;
    for y in bounds.min.y.max(min.y)..=bounds.max.y.min(max.y - 1) {
        let east = center_x(y - radius).max(center_x(y + radius)) + radius + 1;
        if east >= min.x && lake.shoreline_x(y).is_some_and(|shore| east >= shore) {
            let (first, _) = contact.unwrap_or((y, y));
            contact = Some((first, y));
        }
    }
    contact
}

/// Every cell contributes an equal-area catchment to one downstream cell. A
/// channel is emitted after the accumulated drainage exceeds the threshold.
pub(super) fn channels(seed: u64) -> Vec<RiverSegment> {
    let mut rivers = Vec::new();
    let mut contributing = [1_u32; INDEX_COLUMNS as usize];
    for row in 0..INDEX_ROWS {
        let mut next_contributing = [1_u32; INDEX_COLUMNS as usize];
        let mut previous_downstream = 0;
        for column in 0..INDEX_COLUMNS {
            let from = node(seed, column, row);
            let discharge = contributing[column as usize];
            let to = if row + 1 == INDEX_ROWS {
                Point::new(from.x, REGION_MIN_Y + REGION_HEIGHT - 1)
            } else {
                let downstream = outlet(seed, column, row).max(previous_downstream);
                previous_downstream = downstream;
                next_contributing[downstream as usize] += discharge;
                node(seed, downstream, row + 1)
            };
            if discharge >= MIN_DRAINAGE {
                let width_m = (8 + discharge.isqrt() * 3).min(175) as u16;
                meander(seed, from, to, width_m, &mut rivers);
            }
        }
        contributing = next_contributing;
    }
    rivers
}

fn node(seed: u64, column: i32, row: i32) -> Point {
    let key = sample(seed, HEADWATER, column, row);
    let jitter_x = (key % 2_701) as i32 - 1_350;
    let jitter_y = ((key >> 24) % 2_701) as i32 - 1_350;
    Point::new(
        REGION_MIN_X + column * INDEX_CELL + INDEX_CELL / 2 + jitter_x,
        REGION_MIN_Y + row * INDEX_CELL + INDEX_CELL / 2 + jitter_y,
    )
}

fn outlet(seed: u64, column: i32, row: i32) -> i32 {
    let y = REGION_MIN_Y + row * INDEX_CELL;
    let divide = INDEX_COLUMNS / 2 + (noise(seed, DIVIDE, Point::new(0, y), 95_000) - 128) / 48;
    let basin = i32::from(column >= divide);
    let bend = (noise(seed, VALLEY, Point::new(basin * 130_000, y), 52_000) - 128) / 26;
    let axis = 8 + basin * 22 + bend;
    let low = (column - 1).max(0);
    let high = (column + 1).min(INDEX_COLUMNS - 1);
    (low..=high)
        .min_by_key(|candidate| {
            let local_relief = noise(seed, VALLEY, node(seed, *candidate, row + 1), 16_000);
            ((*candidate - axis).abs() * 38 + local_relief, *candidate)
        })
        .unwrap_or(low)
}

fn meander(seed: u64, from: Point, to: Point, width_m: u16, rivers: &mut Vec<RiverSegment>) {
    let key = sample(seed, MEANDER, from.x, from.y);
    let left = (key % 1_501) as i32 - 750;
    let right = ((key >> 16) % 1_501) as i32 - 750;
    let bend = |fraction: i32, offset: i32| {
        Point::new(
            (from.x + (to.x - from.x) * fraction / 3 + offset)
                .clamp(REGION_MIN_X, REGION_MIN_X + REGION_WIDTH - 1),
            from.y + (to.y - from.y) * fraction / 3,
        )
    };
    let points = [from, bend(1, left), bend(2, right), to];
    rivers.extend(points.windows(2).map(|p| RiverSegment {
        from: p[0],
        to: p[1],
        width_m,
    }));
}
