//! Truth-Tracks cryptographic elevation datum signing (`BLAKE3` 64-bit receipts).
//!
//! Signs authoritative stage contact elevations at:
//! 1. **Water banks** (`ShoreSite` shoreline contacts and `v300` `InlandWaterBody` riparian banks),
//! 2. **Bridges** (`BridgeCrossing` trunk highway and rural county river-crossing abutments & decks),
//! 3. **`-2.60 m` `RootCellarPlan` stair thresholds** (`BulkheadCellarStairLink` `level 0 <-> -1`),
//!
//! and audits post-stage terrain heights to guarantee `0 cm` silent elevation drift across downstream
//! regional siting stages.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{ChunkCoord, Point, region::RegionAtlas};

use super::{BridgeCrossing, ROOT_CELLAR_FLOOR_ELEVATION_M, RegionalWorld};

/// Domain-separation prefix for individual 64-bit `BLAKE3` [`DatumGradeReceipt`] digests.
pub const DATUM_RECEIPT_DOMAIN_TAG: &[u8] = b"survival-lab.datum-grade-receipt.v1";
/// Domain-separation prefix for aggregate 64-bit `BLAKE3` [`DatumGradeAudit`] digests.
pub const DATUM_AUDIT_DOMAIN_TAG: &[u8] = b"survival-lab.datum-grade-audit.v1";

/// Expected subterranean root-cellar floor drop in centimetres (`-2.60 m` -> `260 cm`).
pub const ROOT_CELLAR_STAIR_DROP_CM: i32 = 260;

/// Class of terrain/structure elevation datum contact signed by a [`DatumGradeReceipt`].
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum DatumContactKind {
    /// Shoreline or inland-basin dry bank paired with adjacent water datum.
    WaterBank,
    /// Trunk highway or rural county bridge abutment paired with river-channel deck datum.
    Bridge,
    /// `-2.60 m` `RootCellarPlan` bulkhead stair ground threshold paired with cellar floor datum.
    RootCellarStairThreshold,
}

/// Cryptographic 64-bit `BLAKE3` elevation-datum receipt binding a stage's signed contact heights
/// to observed post-pipeline terrain elevations.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DatumGradeReceipt {
    pub contact_id: u64,
    pub kind: DatumContactKind,
    pub anchor: Point,
    pub secondary_anchor: Point,
    /// Authoritative primary terrain contact elevation signed at stage lock (`cm`).
    pub signed_elevation_cm: i32,
    /// Authoritative secondary contact/datum elevation signed at stage lock (`cm`).
    pub signed_secondary_cm: i32,
    /// Observed post-stage primary terrain contact elevation (`cm`).
    pub observed_elevation_cm: i32,
    /// Observed post-stage secondary contact/datum elevation (`cm`).
    pub observed_secondary_cm: i32,
    /// 64-bit `BLAKE3` digest over the stage-signed datum sample.
    pub signed_digest64: u64,
    /// 64-bit `BLAKE3` digest recomputed over the observed post-stage elevation sample.
    pub observed_digest64: u64,
}

impl DatumGradeReceipt {
    /// Computes the canonical 64-bit `BLAKE3` elevation-sample digest.
    #[allow(clippy::too_many_arguments)]
    pub fn compute_digest64(
        seed: u64,
        version: u32,
        contact_id: u64,
        kind: DatumContactKind,
        anchor: Point,
        secondary_anchor: Point,
        primary_cm: i32,
        secondary_cm: i32,
    ) -> u64 {
        let mut hasher = blake3::Hasher::new();
        hasher.update(DATUM_RECEIPT_DOMAIN_TAG);
        hasher.update(&seed.to_le_bytes());
        hasher.update(&version.to_le_bytes());
        hasher.update(&contact_id.to_le_bytes());
        hasher.update(&[kind as u8]);
        hasher.update(&anchor.x.to_le_bytes());
        hasher.update(&anchor.y.to_le_bytes());
        hasher.update(&secondary_anchor.x.to_le_bytes());
        hasher.update(&secondary_anchor.y.to_le_bytes());
        hasher.update(&primary_cm.to_le_bytes());
        hasher.update(&secondary_cm.to_le_bytes());
        let hash = hasher.finalize();
        let bytes = hash.as_bytes();
        u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ])
    }

    /// Creates a signed receipt and evaluates it against observed post-stage elevations.
    #[allow(clippy::too_many_arguments)]
    pub fn sign_and_observe(
        seed: u64,
        version: u32,
        contact_id: u64,
        kind: DatumContactKind,
        anchor: Point,
        secondary_anchor: Point,
        signed_elevation_cm: i32,
        signed_secondary_cm: i32,
        observed_elevation_cm: i32,
        observed_secondary_cm: i32,
    ) -> Self {
        let signed_digest64 = Self::compute_digest64(
            seed,
            version,
            contact_id,
            kind,
            anchor,
            secondary_anchor,
            signed_elevation_cm,
            signed_secondary_cm,
        );
        let observed_digest64 = Self::compute_digest64(
            seed,
            version,
            contact_id,
            kind,
            anchor,
            secondary_anchor,
            observed_elevation_cm,
            observed_secondary_cm,
        );
        Self {
            contact_id,
            kind,
            anchor,
            secondary_anchor,
            signed_elevation_cm,
            signed_secondary_cm,
            observed_elevation_cm,
            observed_secondary_cm,
            signed_digest64,
            observed_digest64,
        }
    }

    /// True iff both primary and secondary elevations and their 64-bit `BLAKE3` digests match.
    #[inline]
    pub const fn is_valid(&self) -> bool {
        self.signed_digest64 == self.observed_digest64
            && self.signed_elevation_cm == self.observed_elevation_cm
            && self.signed_secondary_cm == self.observed_secondary_cm
    }

    /// Maximum absolute post-stage elevation drift in centimetres across both signed contacts.
    #[inline]
    pub const fn drift_cm(&self) -> i32 {
        let d0 = (self.observed_elevation_cm - self.signed_elevation_cm).abs();
        let d1 = (self.observed_secondary_cm - self.signed_secondary_cm).abs();
        if d0 >= d1 { d0 } else { d1 }
    }

    /// Re-verifies this signed receipt against a new post-stage elevation sample.
    pub fn verify_elevation_sample(
        &self,
        seed: u64,
        version: u32,
        observed_elevation_cm: i32,
        observed_secondary_cm: i32,
    ) -> Self {
        let observed_digest64 = Self::compute_digest64(
            seed,
            version,
            self.contact_id,
            self.kind,
            self.anchor,
            self.secondary_anchor,
            observed_elevation_cm,
            observed_secondary_cm,
        );
        Self {
            observed_elevation_cm,
            observed_secondary_cm,
            observed_digest64,
            ..*self
        }
    }
}

/// Complete post-pipeline cryptographic audit report across water banks, bridges, and `-2.60 m`
/// `RootCellarPlan` stair thresholds.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DatumGradeAudit {
    pub seed: u64,
    pub version: u32,
    pub receipts: Vec<DatumGradeReceipt>,
    pub water_bank_count: usize,
    pub bridge_count: usize,
    pub root_cellar_stair_count: usize,
    pub drifted_receipt_count: usize,
    pub max_abs_drift_cm: i32,
    pub aggregate_digest64: u64,
    pub passed: bool,
}

impl DatumGradeAudit {
    #[inline]
    pub const fn is_clean(&self) -> bool {
        self.passed && self.drifted_receipt_count == 0 && self.max_abs_drift_cm == 0
    }
}

/// Stage-1 pre-parcel road/DEM datum elevation (`cm`) before any downstream building `ParcelPad`s.
///
/// Uses the exact Stage-1 3x3 C1-blended road corridor + DEM law from `surface_height` while
/// deliberately excluding Stage-2 building `ParcelPad`s and `OrientedParcelPad`s so any post-stage
/// building pad encroachment or height mutation on a signed contact trips the BLAKE3 receipt.
fn stage1_pre_parcel_height_cm(world: &RegionalWorld, point: Point) -> i32 {
    world.stage1_road_dem_height_cm(point)
}

fn find_natural_inland_bank_contact(
    world: &RegionalWorld,
    body: &crate::region::InlandWaterBody,
) -> Option<Point> {
    const DIRS: [(i32, i32); 8] = [
        (1, 0),
        (0, 1),
        (-1, 0),
        (0, -1),
        (1, 1),
        (-1, 1),
        (-1, -1),
        (1, -1),
    ];
    let max_cm = world.atlas.dem_max_cm();
    let start_r = (body.radius_m * 3 / 4).max(8);
    let end_r = body.radius_m + body.radius_m / 3 + 48;
    for (dx, dy) in DIRS {
        for r in (start_r..=end_r).step_by(2) {
            let p = Point::new(body.center.x + dx * r, body.center.y + dy * r);
            if !RegionAtlas::contains(p) || !body.bank_at(p) {
                continue;
            }
            let natural_cm = world.atlas.base_height_cm(p).clamp(0, max_cm);
            let near_road = world.atlas.county_road(p)
                || world.stitched.as_ref().is_some_and(|s| s.near_axis(p, 28))
                || world.stage1_road_dem_height_cm(p) != natural_cm;
            let in_settlement = world
                .atlas
                .sample(p)
                .is_some_and(|s| s.settlement.is_some());
            if !near_road && !in_settlement {
                return Some(p);
            }
        }
    }
    None
}

fn collect_audited_bridges(world: &RegionalWorld) -> Vec<BridgeCrossing> {
    let mut candidate_chunks: BTreeSet<(i32, i32)> = BTreeSet::new();
    if let Some(survey) = world.survey_route()
        && let Some(b) = survey.bridge
    {
        let c = b.chunk();
        for dy in -1..=1 {
            for dx in -1..=1 {
                candidate_chunks.insert((c.x + dx, c.y + dy));
            }
        }
    }
    for link in world.atlas.roads() {
        for &pt in link.points.iter().step_by(4) {
            if world.atlas.sample(pt).is_some_and(|s| s.water) {
                let c = pt.chunk();
                candidate_chunks.insert((c.x, c.y));
            }
        }
    }
    if world.features.pcg_v2 {
        for reach in world.atlas.rivers().iter().take(240) {
            let mid = Point::new(
                (reach.from.x + reach.to.x) / 2,
                (reach.from.y + reach.to.y) / 2,
            );
            let c = mid.chunk();
            for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                candidate_chunks.insert((c.x + dx, c.y + dy));
            }
        }
    }

    let mut crossings: Vec<BridgeCrossing> = Vec::new();
    for (cx, cy) in candidate_chunks {
        for crossing in world.bridge_crossings_in_chunk(ChunkCoord::new(cx, cy)) {
            let dup = crossings.iter().any(|existing| {
                existing.is_county == crossing.is_county && existing.span == crossing.span
            });
            if !dup {
                crossings.push(crossing);
            }
        }
        if crossings.len() >= 48 {
            break;
        }
    }
    crossings.sort_by_key(|c| {
        (
            (c.span.start[0] * 100.0).round() as i64,
            (c.span.start[1] * 100.0).round() as i64,
            (c.span.end[0] * 100.0).round() as i64,
            (c.span.end[1] * 100.0).round() as i64,
            c.is_county,
        )
    });
    crossings.truncate(48);
    crossings
}

/// Audits all stage-signed elevation datum receipts against `height_cm_at` (`world.height_cm` in
/// normal operation, or a perturbed sampler when unit-testing 1 cm drift detection).
pub(super) fn audit_world_datum_grade_receipts_with(
    world: &RegionalWorld,
    height_cm_at: impl Fn(Point) -> i32,
) -> DatumGradeAudit {
    let seed = world.seed();
    let version = world.version();
    let mut receipts = Vec::new();
    let mut water_bank_count = 0usize;
    let mut bridge_count = 0usize;
    let mut root_cellar_stair_count = 0usize;

    // 1. Water-bank datum contacts (Eastern Lake ShoreSites + v300 InlandWaterBody banks).
    for (idx, shore) in world.atlas.shore_sites().into_iter().enumerate() {
        let contact_id = 0x5742_0000_0000_0000_u64 | (idx as u64);
        let signed_dry_cm = stage1_pre_parcel_height_cm(world, shore.dry);
        let signed_water_cm = stage1_pre_parcel_height_cm(world, shore.water);
        let obs_dry_cm = height_cm_at(shore.dry);
        let obs_water_cm = height_cm_at(shore.water);
        receipts.push(DatumGradeReceipt::sign_and_observe(
            seed,
            version,
            contact_id,
            DatumContactKind::WaterBank,
            shore.dry,
            shore.water,
            signed_dry_cm,
            signed_water_cm,
            obs_dry_cm,
            obs_water_cm,
        ));
        water_bank_count += 1;
    }

    if world.features.pcg_v2 {
        for body in world.atlas.inland_water_bodies() {
            if let Some(bank_pt) = find_natural_inland_bank_contact(world, body) {
                let contact_id = 0x5742_1000_0000_0000_u64 | u64::from(body.id);
                let signed_bank_cm = stage1_pre_parcel_height_cm(world, bank_pt);
                let signed_pool_cm = stage1_pre_parcel_height_cm(world, body.center);
                let obs_bank_cm = height_cm_at(bank_pt);
                let obs_pool_cm = height_cm_at(body.center);
                receipts.push(DatumGradeReceipt::sign_and_observe(
                    seed,
                    version,
                    contact_id,
                    DatumContactKind::WaterBank,
                    bank_pt,
                    body.center,
                    signed_bank_cm,
                    signed_pool_cm,
                    obs_bank_cm,
                    obs_pool_cm,
                ));
                water_bank_count += 1;
            }
        }
    }

    // 2. Bridge abutment & channel-deck datum contacts (trunk highway & rural county crossings).
    for (idx, crossing) in collect_audited_bridges(world).into_iter().enumerate() {
        let contact_id =
            0x4252_0000_0000_0000_u64 | ((u64::from(crossing.is_county)) << 32) | (idx as u64);
        let abutment_pt = Point::new(
            crossing.span.start[0].round() as i32,
            crossing.span.start[1].round() as i32,
        );
        let mid_pt = Point::new(
            ((crossing.span.start[0] + crossing.span.end[0]) * 0.5).round() as i32,
            ((crossing.span.start[1] + crossing.span.end[1]) * 0.5).round() as i32,
        );
        let clearance_cm = if crossing.is_county { 90 } else { 120 };
        let abutment_in_settlement = world
            .atlas
            .sample(abutment_pt)
            .is_some_and(|s| s.settlement.is_some());
        let signed_abutment_cm = if world.features.pcg_v2 && !abutment_in_settlement {
            stage1_pre_parcel_height_cm(world, abutment_pt)
        } else {
            world.height_cm(abutment_pt)
        };
        let obs_abutment_cm = height_cm_at(abutment_pt);
        let (signed_deck_cm, obs_deck_cm) = if world.features.non_grid_towns {
            // The post-fit deck comes from the actual bank-to-bank surface,
            // independent of the channel height. Keep the bed observation
            // in the audit as well, so a later earthwork cannot go unnoticed.
            let fitted = world.road_decks_in_chunk(mid_pt.chunk());
            let measured =
                if let Some(deck) = fitted.iter().find(|d| d.crossing.span == crossing.span) {
                    let [x, z] = crossing.span.start;
                    let [u, v] = crossing.span.end;
                    let station = (u - x).hypot(v - z) * 0.5;
                    (deck.height_at(station, 0.) * 100.).round() as i32
                } else if let Some(beam) = world.cable_at(mid_pt) {
                    ((beam.height_m - super::CableDeck::PAVING_M) * 100.).round() as i32
                } else {
                    // Missing a physical span is itself an invalid elevation.
                    -1
                };
            let bed_drift = height_cm_at(mid_pt) - stage1_pre_parcel_height_cm(world, mid_pt);
            (crossing.deck_cm, measured + bed_drift)
        } else {
            let signed = if world.features.pcg_v2 {
                stage1_pre_parcel_height_cm(world, mid_pt) + clearance_cm
            } else {
                crossing.deck_cm
            };
            (signed, height_cm_at(mid_pt) + clearance_cm)
        };
        receipts.push(DatumGradeReceipt::sign_and_observe(
            seed,
            version,
            contact_id,
            DatumContactKind::Bridge,
            abutment_pt,
            mid_pt,
            signed_abutment_cm,
            signed_deck_cm,
            obs_abutment_cm,
            obs_deck_cm,
        ));
        bridge_count += 1;
    }

    // 3. `-2.60 m` `RootCellarPlan` stair thresholds (`level 0 <-> level -1`).
    if world.features.pcg_v2 {
        let expected_drop_cm = (-ROOT_CELLAR_FLOOR_ELEVATION_M * 100.0).round() as i32;
        debug_assert_eq!(expected_drop_cm, ROOT_CELLAR_STAIR_DROP_CM);

        for interior in world.outer_rural_village_atlas().rural_interiors() {
            let Some(cellar) = interior.root_cellar.as_ref() else {
                continue;
            };
            let host_anchor = Point::new(
                interior.frame.obb.center[0].round() as i32,
                interior.frame.obb.center[1].round() as i32,
            );
            let stair_top_pt = Point::new(
                cellar.stair.top_xyz[0].round() as i32,
                cellar.stair.top_xyz[2].round() as i32,
            );
            let stair_bottom_pt = Point::new(
                cellar.stair.bottom_xyz[0].round() as i32,
                cellar.stair.bottom_xyz[2].round() as i32,
            );
            let stair_top_plan_cm = (cellar.stair.top_xyz[1] * 100.0).round() as i32;
            let stair_bottom_plan_cm = (cellar.stair.bottom_xyz[1] * 100.0).round() as i32;
            let vault_floor_plan_cm = (cellar.world_floor_y_m * 100.0).round() as i32;
            let atlas_host_cm = world.atlas.base_height_cm(host_anchor);

            // Signed stage contract at `stair_top_pt`: terrain contact height paired with exact
            // `-2.60 m` (`-260 cm`) subterranean bulkhead stair floor threshold.
            let signed_contact_cm = world.height_cm(stair_top_pt);
            let signed_cellar_cm = signed_contact_cm - expected_drop_cm;

            // Observed post-stage evaluation: incorporates any post-signing terrain drift at
            // `stair_top_pt` plus any internal discrepancy in `RootCellarPlan`'s host/stair/vault
            // datum equations (`top == atlas_host`, `bottom == vault_floor`, `top - bottom == 260`).
            let host_plan_err_cm = stair_top_plan_cm - atlas_host_cm;
            let floor_plan_err_cm = vault_floor_plan_cm - stair_bottom_plan_cm;
            let actual_drop_cm = stair_top_plan_cm - stair_bottom_plan_cm;

            let obs_contact_cm = height_cm_at(stair_top_pt) + host_plan_err_cm;
            let obs_cellar_cm = height_cm_at(stair_top_pt) - actual_drop_cm + floor_plan_err_cm;

            receipts.push(DatumGradeReceipt::sign_and_observe(
                seed,
                version,
                cellar.stair.link_id,
                DatumContactKind::RootCellarStairThreshold,
                stair_top_pt,
                stair_bottom_pt,
                signed_contact_cm,
                signed_cellar_cm,
                obs_contact_cm,
                obs_cellar_cm,
            ));
            root_cellar_stair_count += 1;
        }
    }

    let mut drifted_receipt_count = 0usize;
    let mut max_abs_drift_cm = 0i32;
    let mut agg_hasher = blake3::Hasher::new();
    agg_hasher.update(DATUM_AUDIT_DOMAIN_TAG);
    agg_hasher.update(&seed.to_le_bytes());
    agg_hasher.update(&version.to_le_bytes());
    agg_hasher.update(&(receipts.len() as u64).to_le_bytes());

    for r in &receipts {
        agg_hasher.update(&r.observed_digest64.to_le_bytes());
        let drift = r.drift_cm();
        if !r.is_valid() || drift != 0 {
            drifted_receipt_count += 1;
            max_abs_drift_cm = max_abs_drift_cm.max(drift.max(1));
        }
    }

    let agg_hash = agg_hasher.finalize();
    let agg_bytes = agg_hash.as_bytes();
    let aggregate_digest64 = u64::from_le_bytes([
        agg_bytes[0],
        agg_bytes[1],
        agg_bytes[2],
        agg_bytes[3],
        agg_bytes[4],
        agg_bytes[5],
        agg_bytes[6],
        agg_bytes[7],
    ]);

    let passed = !receipts.is_empty() && drifted_receipt_count == 0 && max_abs_drift_cm == 0;
    DatumGradeAudit {
        seed,
        version,
        receipts,
        water_bank_count,
        bridge_count,
        root_cellar_stair_count,
        drifted_receipt_count,
        max_abs_drift_cm,
        aggregate_digest64,
        passed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitted_decks_retain_their_own_survey_over_the_channel() {
        for seed in [42, 573114, 99173] {
            let world =
                RegionalWorld::load_or_build_cached(seed, crate::PCG_V3_REGION_GENERATOR_VERSION)
                    .unwrap();
            let audit = world.audit_datum_grade_receipts();
            let errors = audit
                .receipts
                .iter()
                .filter(|r| r.drift_cm() != 0)
                .take(3)
                .collect::<Vec<_>>();
            assert!(
                audit.is_clean() && audit.bridge_count > 0,
                "{seed} {errors:?}, {} bridges",
                audit.bridge_count
            );
            let deck = audit
                .receipts
                .iter()
                .find(|r| r.kind == DatumContactKind::Bridge)
                .unwrap();
            let bed = deck.secondary_anchor;
            let moved =
                world.audit_datum_grade_receipts_with(|p| world.height_cm(p) + i32::from(p == bed));
            assert!(!moved.is_clean());
        }
    }

    #[test]
    fn datum_grade_receipts_prove_zero_post_stage_elevation_drift_across_seeds_42_and_573114() {
        for seed in [42_u64, 573_114] {
            let w300 = crate::surveys::version(seed, crate::PCG_V2_REGION_GENERATOR_VERSION);
            let audit = w300.audit_datum_grade_receipts();
            assert!(
                audit.is_clean(),
                "seed {seed} v300 had silent datum elevation drift: drifted={} max_cm={}",
                audit.drifted_receipt_count,
                audit.max_abs_drift_cm
            );
            assert!(
                audit.water_bank_count >= 12,
                "seed {seed}: expected >= 12 signed water-bank contacts, got {}",
                audit.water_bank_count
            );
            assert!(
                audit.bridge_count > 0,
                "seed {seed}: expected signed bridge contacts, got 0"
            );
            assert_eq!(
                audit.root_cellar_stair_count, 48,
                "seed {seed}: expected 48 signed -2.60 m RootCellarPlan stair threshold receipts"
            );
            for r in &audit.receipts {
                assert!(r.is_valid(), "seed {seed}: invalid receipt {r:?}");
                assert_eq!(r.drift_cm(), 0);
                if r.kind == DatumContactKind::RootCellarStairThreshold {
                    assert_eq!(
                        r.signed_elevation_cm - r.signed_secondary_cm,
                        ROOT_CELLAR_STAIR_DROP_CM,
                        "RootCellarPlan stair threshold must span exact -2.60 m (260 cm)"
                    );
                }
            }

            // Re-auditing must produce the exact same deterministic 64-bit BLAKE3 aggregate digest.
            let audit_again = w300.audit_datum_grade_receipts();
            assert_eq!(audit.aggregate_digest64, audit_again.aggregate_digest64);

            // Frozen v215 also signs its water banks & trunk highway bridges with 0 cm drift.
            let w215 = crate::surveys::current(seed);
            let audit_215 = w215.audit_datum_grade_receipts();
            assert!(
                audit_215.is_clean(),
                "seed {seed} v215 datum drift: {audit_215:?}"
            );
            assert!(audit_215.water_bank_count > 0);
            assert!(audit_215.bridge_count > 0);
            assert_eq!(audit_215.root_cellar_stair_count, 0);
        }
    }

    #[test]
    fn simulated_1cm_post_signing_height_mutation_trips_datum_grade_receipt_for_every_kind() {
        let world = crate::surveys::version(42, crate::PCG_V2_REGION_GENERATOR_VERSION);
        let clean = world.audit_datum_grade_receipts();
        assert!(clean.is_clean());

        for kind in [
            DatumContactKind::WaterBank,
            DatumContactKind::Bridge,
            DatumContactKind::RootCellarStairThreshold,
        ] {
            let target_receipt = clean
                .receipts
                .iter()
                .copied()
                .find(|r| r.kind == kind)
                .expect("receipt of target kind must exist");

            // Direct receipt-level +1 cm perturbation check.
            let tampered = target_receipt.verify_elevation_sample(
                world.seed(),
                world.version(),
                target_receipt.signed_elevation_cm + 1,
                target_receipt.signed_secondary_cm,
            );
            assert!(
                !tampered.is_valid(),
                "1 cm primary perturbation must invalidate {kind:?} receipt"
            );
            assert_eq!(tampered.drift_cm(), 1);
            assert_ne!(tampered.signed_digest64, tampered.observed_digest64);

            // Full world audit check with a simulated +1 cm post-signing terrain mutation at `anchor`.
            let mutated_point = target_receipt.anchor;
            let mutated_audit = world.audit_datum_grade_receipts_with(|p| {
                world.height_cm(p) + i32::from(p == mutated_point)
            });
            assert!(
                !mutated_audit.passed,
                "simulated 1 cm mutation at {mutated_point:?} ({kind:?}) must trip audit"
            );
            assert!(!mutated_audit.is_clean());
            assert!(mutated_audit.drifted_receipt_count >= 1);
            assert!(mutated_audit.max_abs_drift_cm >= 1);
            assert_ne!(
                mutated_audit.aggregate_digest64, clean.aggregate_digest64,
                "aggregate 64-bit BLAKE3 digest must change under 1 cm height mutation"
            );
            assert!(
                mutated_audit
                    .receipts
                    .iter()
                    .any(|r| r.contact_id == target_receipt.contact_id && !r.is_valid()),
                "target receipt {:?} must be flagged invalid",
                target_receipt.contact_id
            );
        }
    }
}
