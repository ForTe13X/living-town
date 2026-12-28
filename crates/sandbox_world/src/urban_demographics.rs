//! Report 16 Phase `v8c`: deterministic Iterative Proportional Fitting (IPF) synthetic
//! populations, bid-rent + inverted-U homophily dwelling allocation, doubly-constrained gravity
//! commute assignment, `Youth -> School` linking, and canonical `Resident` hydration.

use serde::{Deserialize, Serialize};
pub use worldgen::regional::{DemographicsSpec, demographics_spec};
use worldgen::{
    Point,
    region::SettlementKind,
    regional::{EconomicBase, TransectZone},
};

use crate::{
    agents::AgentStore,
    households::{AgeBracket, HouseholdKind, HouseholdLedger},
    inhabitants::Resident,
};

/// Six realistic household life-stage archetypes mapped cleanly onto [`HouseholdKind`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HouseholdSubKind {
    SoloWorking,
    SoloRetiree,
    CoupleNoKids,
    NuclearFamily,
    SingleParentFamily,
    RoommatesOrMultiGen,
}

impl HouseholdSubKind {
    pub const ALL: [Self; 6] = [
        Self::SoloWorking,
        Self::SoloRetiree,
        Self::CoupleNoKids,
        Self::NuclearFamily,
        Self::SingleParentFamily,
        Self::RoommatesOrMultiGen,
    ];

    pub const fn household_kind(self) -> HouseholdKind {
        match self {
            Self::SoloWorking | Self::SoloRetiree => HouseholdKind::Solo,
            Self::CoupleNoKids => HouseholdKind::Couple,
            Self::NuclearFamily | Self::SingleParentFamily => HouseholdKind::Family,
            Self::RoommatesOrMultiGen => HouseholdKind::Roommates,
        }
    }

    pub const fn desired_bedrooms(self, members: usize) -> u8 {
        match self {
            Self::SoloWorking | Self::SoloRetiree => 1,
            Self::CoupleNoKids => 2,
            Self::NuclearFamily | Self::SingleParentFamily => {
                if members <= 3 {
                    2
                } else if members == 4 {
                    3
                } else {
                    4
                }
            }
            Self::RoommatesOrMultiGen => {
                if members <= 2 {
                    2
                } else if members >= 4 {
                    4
                } else {
                    members as u8
                }
            }
        }
    }

    pub const fn has_youth(self) -> bool {
        matches!(self, Self::NuclearFamily | Self::SingleParentFamily)
    }

    pub fn sample_member_ages(self, draw: u64) -> Vec<u8> {
        let pick = |shift: u32, lo: u8, span: u8| -> u8 {
            lo.saturating_add(((draw >> shift) % u64::from(span.max(1))) as u8)
        };
        match self {
            Self::SoloWorking => vec![pick(0, 21, 39)],
            Self::SoloRetiree => vec![pick(0, 66, 17)],
            Self::CoupleNoKids => {
                let a = pick(0, 24, 48);
                let delta = ((draw >> 8) % 9) as i16 - 4;
                let b = (i16::from(a) + delta).clamp(21, 82) as u8;
                vec![a, b]
            }
            Self::NuclearFamily => {
                let p1 = pick(0, 29, 22);
                let delta = ((draw >> 8) % 7) as i16 - 3;
                let p2 = (i16::from(p1) + delta).clamp(26, 56) as u8;
                let kids = 1 + ((draw >> 16) % 3) as usize;
                let mut out = vec![p1, p2];
                let oldest_cap = p1.saturating_sub(23).clamp(5, 17);
                let mut age = pick(20, 5, oldest_cap.saturating_sub(4).max(1));
                for _ in 0..kids {
                    out.push(age.clamp(5, 17));
                    age = age.saturating_sub(2 + ((draw >> 28) % 3) as u8).max(5);
                }
                out
            }
            Self::SingleParentFamily => {
                let p1 = pick(0, 27, 23);
                let kids = 1 + ((draw >> 12) % 2) as usize;
                let mut out = vec![p1];
                let mut age = pick(18, 6, 11);
                for _ in 0..kids {
                    out.push(age.clamp(5, 17));
                    age = age.saturating_sub(3).max(5);
                }
                out
            }
            Self::RoommatesOrMultiGen => {
                let count = 2 + ((draw >> 4) % 3) as usize;
                (0..count)
                    .map(|i| pick((i as u32) * 8 + 8, 19, 16))
                    .collect()
            }
        }
    }
}

/// Sidecar socio-economic profile per household ID (stored separately so legacy saves stay slim).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemographicProfile {
    pub sub_kind: HouseholdSubKind,
    pub income_quintile: u8,
    pub monthly_income: u32,
    pub owns_home: bool,
    pub has_car: bool,
    pub culture_tag: u8,
    pub school: Option<Point>,
    pub mean_commute_m: u32,
    pub third_places: Vec<Point>,
}

/// Deterministic Iterative Proportional Fitting over a `rows × cols` seed contingency table.
pub fn fit_ipf(
    seed_table: &[f64],
    row_targets: &[f64],
    col_targets: &[f64],
    rows: usize,
    cols: usize,
    iterations: usize,
) -> Vec<f64> {
    let mut table: Vec<f64> = seed_table.iter().map(|&v| v.max(1e-9)).collect();
    for _ in 0..iterations.max(1) {
        for r in 0..rows {
            let sum: f64 = (0..cols).map(|c| table[r * cols + c]).sum();
            if sum > 1e-12 {
                let factor = row_targets[r].max(0.0) / sum;
                for c in 0..cols {
                    table[r * cols + c] *= factor;
                }
            }
        }
        for c in 0..cols {
            let sum: f64 = (0..rows).map(|r| table[r * cols + c]).sum();
            if sum > 1e-12 {
                let factor = col_targets[c].max(0.0) / sum;
                for r in 0..rows {
                    table[r * cols + c] *= factor;
                }
            }
        }
    }
    let total: f64 = table.iter().sum::<f64>().max(1e-12);
    for v in &mut table {
        *v /= total;
    }
    table
}

/// Sample `(HouseholdSubKind, income_quintile 1..=5)` from the IPF-fitted joint distribution.
pub fn sample_ipf_household(
    draw: u64,
    kind: SettlementKind,
    base: EconomicBase,
) -> (HouseholdSubKind, u8) {
    let spec = demographics_spec();
    let mut flat = [0.0_f64; 30];
    for r in 0..6 {
        for c in 0..5 {
            flat[r * 5 + c] = spec.seed_joint_6x5[r][c];
        }
    }
    let row_t = match base {
        EconomicBase::MetropolitanHub => &spec.metro_kind_weights,
        EconomicBase::UniversityCivic => &spec.university_kind_weights,
        EconomicBase::IndustrialManufacturing
        | EconomicBase::RailLogistics
        | EconomicBase::RiverPort => &spec.industrial_kind_weights,
        EconomicBase::AgriculturalMarket => &spec.agricultural_kind_weights,
    };
    let col_t = match kind {
        SettlementKind::Metro => &spec.metro_income_weights,
        SettlementKind::Regional => &spec.regional_income_weights,
        SettlementKind::Town | SettlementKind::Village => &spec.rural_income_weights,
    };
    let weights = fit_ipf(&flat, row_t, col_t, 6, 5, 10);
    let u = ((draw & 0xffff_ffff) as f64) / (u32::MAX as f64);
    let mut acc = 0.0;
    for (idx, &w) in weights.iter().enumerate() {
        acc += w;
        if u <= acc || idx + 1 == weights.len() {
            return (HouseholdSubKind::ALL[idx / 5], (idx % 5) as u8 + 1);
        }
    }
    (HouseholdSubKind::CoupleNoKids, 3)
}

/// Ownership & vehicle ownership probabilities conditioned on income quintile and transect tier.
pub fn sample_tenure_and_car(
    draw: u64,
    sub_kind: HouseholdSubKind,
    quintile: u8,
    transect: TransectZone,
) -> (bool, bool) {
    let own_base: f64 = match quintile {
        1 => 0.24,
        2 => 0.40,
        3 => 0.58,
        4 => 0.74,
        _ => 0.86,
    };
    let own_adj = match transect {
        TransectZone::T6UrbanCore => -0.22,
        TransectZone::T5UrbanCenter => -0.14,
        TransectZone::T4GeneralUrban => 0.0,
        _ => 0.14,
    } + if sub_kind == HouseholdSubKind::SoloRetiree {
        0.16
    } else if sub_kind == HouseholdSubKind::RoommatesOrMultiGen {
        -0.28
    } else {
        0.0
    };
    let car_base = match transect {
        TransectZone::T6UrbanCore => 0.36,
        TransectZone::T5UrbanCenter => 0.58,
        TransectZone::T4GeneralUrban => 0.78,
        _ => 0.93,
    } + (f64::from(quintile) - 3.0) * 0.08;
    let r_own = ((draw & 0xffff) as f64) / 65_535.0;
    let r_car = (((draw >> 16) & 0xffff) as f64) / 65_535.0;
    (
        r_own < (own_base + own_adj).clamp(0.05, 0.96),
        r_car < car_base.clamp(0.10, 0.98),
    )
}

/// Pancs & Vriend bounded-integration inverted-U homophily peaking near `f = 0.52` so enclaves
/// emerge with fuzzy organic borders instead of 100% hard-segregated walls (Report 16 §3.2).
#[inline]
pub fn inverted_u_homophily(same_share: f64) -> f64 {
    let f = same_share.clamp(0.0, 1.0);
    if f <= 0.52 {
        f / 0.52
    } else {
        1.0 - 0.65 * ((f - 0.52) / 0.48)
    }
}

/// Candidate residential dwelling described for Alonso-Muth-Mills bid-rent allocation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DwellingOffer {
    pub building: Point,
    pub bedrooms: u8,
    pub monthly_rent_usd: f64,
    pub transect: TransectZone,
    pub dist_transit_m: f64,
    pub dist_school_m: f64,
    pub dist_park_m: f64,
    pub culture_tag: u8,
}

#[allow(clippy::too_many_arguments)]
pub fn score_dwelling_bid_rent(
    monthly_income: u32,
    desired_beds: u8,
    has_kids: bool,
    has_car: bool,
    hh_culture: u8,
    same_culture_share: f64,
    offer: &DwellingOffer,
    jitter: f64,
) -> f64 {
    let cap = (f64::from(monthly_income.max(1)) * 0.30).max(1.0);
    let burden = ((offer.monthly_rent_usd / cap) - 1.0).max(0.0);
    let bed_gap = f64::from(offer.bedrooms.abs_diff(desired_beds));
    let a_transit = (-offer.dist_transit_m.max(0.0) / 450.0).exp();
    let a_school = (-offer.dist_school_m.max(0.0) / 700.0).exp();
    let a_park = (-offer.dist_park_m.max(0.0) / 380.0).exp();
    let eff_share = if offer.culture_tag == hh_culture {
        (same_culture_share + 0.20).min(1.0)
    } else {
        same_culture_share
    };
    -4.2 * burden * burden - 1.35 * bed_gap
        + (if has_car { 0.45 } else { 1.45 }) * a_transit
        + (if has_kids { 1.55 } else { 0.15 }) * a_school
        + 0.65 * a_park
        + 0.70 * inverted_u_homophily(eff_share)
        + jitter * 0.35
}

/// Bid-rent relocation utility combining `score_dwelling_bid_rent`, district rent pressure
/// (`rent_multiplier_bps`), and workplace commute impedance so households organically relocate
/// closer to new jobs or out of overheated rent districts.
#[allow(clippy::too_many_arguments)]
pub fn score_relocation_dwelling(
    monthly_income: u32,
    desired_beds: u8,
    has_kids: bool,
    has_car: bool,
    hh_culture: u8,
    same_culture_share: f64,
    offer: &DwellingOffer,
    rent_multiplier_bps: u16,
    primary_workplace: Option<Point>,
    jitter: f64,
) -> f64 {
    let mut adjusted = *offer;
    adjusted.monthly_rent_usd =
        (offer.monthly_rent_usd * (f64::from(rent_multiplier_bps.max(5_000)) / 10_000.0)).max(50.0);
    let base = score_dwelling_bid_rent(
        monthly_income,
        desired_beds,
        has_kids,
        has_car,
        hh_culture,
        same_culture_share,
        &adjusted,
        jitter,
    );
    let commute_pen = if let Some(wp) = primary_workplace {
        let dist_m = f64::from(wp.x - offer.building.x).hypot(f64::from(wp.y - offer.building.y));
        let scale = if has_car { 550.0 } else { 220.0 };
        (dist_m / scale).min(8.0)
    } else {
        0.0
    };
    base - commute_pen
}

/// Gravity-impedance workplace assignment (`exp(-beta * dist_m)`) replacing uniform `idx % len()`.
pub fn assign_weighted_workplace(
    seed: u64,
    stable_id: u64,
    home: Point,
    workplaces: &[Point],
    has_car: bool,
) -> Option<(Point, u32)> {
    if workplaces.is_empty() {
        return None;
    }
    let beta = if has_car {
        1.0 / 3_200.0
    } else {
        1.0 / 1_100.0
    };
    // Evaluate up to 24 nearest/deterministic sampled workplaces for O(1) speed at 10k+ scale.
    let stride = (workplaces.len() / 64).max(1);
    let mut scored: Vec<(Point, f64, f64)> = Vec::with_capacity(64);
    let mut w_sum = 0.0_f64;
    for &wp in workplaces.iter().step_by(stride) {
        let d = f64::from(wp.x - home.x).hypot(f64::from(wp.y - home.y));
        let w = (-beta * d).exp().max(1e-6);
        scored.push((wp, d, w));
        w_sum += w;
    }
    let mut h = seed ^ stable_id.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let u = ((h & 0xffff_ffff) as f64) / (u32::MAX as f64) * w_sum;
    let mut acc = 0.0;
    for (wp, d, w) in scored {
        acc += w;
        if u <= acc {
            return Some((wp, d.round() as u32));
        }
    }
    let first = workplaces[0];
    let d = f64::from(first.x - home.x).hypot(f64::from(first.y - home.y));
    Some((first, d.round() as u32))
}

/// Nearest available school for `Youth (5..=17)` enrollment.
pub fn nearest_school(home: Point, schools: &[Point]) -> Option<Point> {
    schools.iter().copied().min_by_key(|s| {
        let dx = i64::from(s.x - home.x);
        let dy = i64::from(s.y - home.y);
        (dx * dx + dy * dy, s.x, s.y)
    })
}

/// Synchronize a site-local streaming [`Resident`] projection from canonical `AgentStore` and
/// `HouseholdLedger` state whenever the stable citizen ID is registered.
pub fn hydrate_resident_from_agent(
    resident: &mut Resident,
    agents: &AgentStore,
    households: &HouseholdLedger,
) {
    let Some(slot) = agents.slot_for_stable_id(resident.id) else {
        return;
    };
    if let Some(warm) = agents.get_warm(slot) {
        resident.age_years = warm.age_years;
        resident.hunger = warm.hunger;
        resident.meals = warm.meals;
        resident.jobs = warm.jobs;
    }
    if let Some(&h_idx) = households.agent_to_household.get(&slot)
        && let Some(hh) = households.households.get(h_idx)
        && let Some(member) = hh.members.iter().find(|m| m.agent == slot)
        && (member.bracket == AgeBracket::Youth
            || member.bracket == AgeBracket::Retiree
            || member.occupation_role.is_some())
    {
        resident.occupation = member.occupation_label();
    }
}

/// Report 17 `v9b` menu / room-rate economy scaling helper mapping base price across tiers `1..=5`.
#[must_use]
pub fn menu_price_cents(base_cents: i64, price_tier: u8) -> i64 {
    let bps: i64 = match price_tier.clamp(1, 5) {
        1 => 65,
        2 => 100,
        3 => 155,
        4 => 235,
        _ => 360,
    };
    base_cents.max(0).saturating_mul(bps) / 100
}

/// Report 17 §4 (`v9c`) patron demand utility scorer matching IPF household `quintile` (`1..=5`),
/// `hh_culture` enclave tag, venue `price_tier` (`1..=5`), `enclave_tags`, distance in metres,
/// and recurring `CommunityGroup` anchor match.
#[must_use]
pub fn score_variant_patronage(
    quintile: u8,
    hh_culture: u8,
    price_tier: u8,
    enclave_tags: &[u8],
    dist_m: f64,
    club_match: bool,
) -> f64 {
    let q = f64::from(quintile.clamp(1, 5));
    let p = f64::from(price_tier.clamp(1, 5));
    let culture_bonus = if enclave_tags.contains(&hh_culture) {
        0.55
    } else {
        0.0
    };
    let club_bonus = if club_match { 0.40 } else { 0.0 };
    -0.85 * (p - q).abs() + culture_bonus - dist_m.max(0.0) / 1_800.0 + club_bonus
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipf_converges_to_target_row_and_col_marginals() {
        let spec = demographics_spec();
        let mut flat = [0.0; 30];
        for r in 0..6 {
            for c in 0..5 {
                flat[r * 5 + c] = spec.seed_joint_6x5[r][c];
            }
        }
        let fitted = fit_ipf(
            &flat,
            &spec.metro_kind_weights,
            &spec.metro_income_weights,
            6,
            5,
            12,
        );
        for (r, &target) in spec.metro_kind_weights.iter().enumerate() {
            let sum: f64 = (0..5).map(|c| fitted[r * 5 + c]).sum();
            assert!((sum - target).abs() < 0.002, "row {r}: {sum} vs {target}");
        }
        for (c, &target) in spec.metro_income_weights.iter().enumerate() {
            let sum: f64 = (0..6).map(|r| fitted[r * 5 + c]).sum();
            assert!((sum - target).abs() < 0.002, "col {c}: {sum} vs {target}");
        }
    }

    #[test]
    fn inverted_u_homophily_peaks_at_integrated_mix() {
        let low = inverted_u_homophily(0.05);
        let peak = inverted_u_homophily(0.52);
        let segregated = inverted_u_homophily(1.0);
        assert!(peak > low && peak > segregated);
    }

    #[test]
    fn gravity_workplace_assignment_beats_uniform_modulo_by_35_percent() {
        let workplaces: Vec<Point> = (0..40)
            .map(|i| Point::new((i % 8) * 2_000, (i / 8) * 2_000))
            .collect();
        let mut rand_d = Vec::new();
        let mut grav_d = Vec::new();
        for a in 0..200u64 {
            let home = Point::new(((a * 313) % 14_000) as i32, ((a * 727) % 8_000) as i32);
            let rw = workplaces[(a as usize) % workplaces.len()];
            rand_d.push(f64::from(rw.x - home.x).hypot(f64::from(rw.y - home.y)));
            let (_, gd) = assign_weighted_workplace(42, a + 1, home, &workplaces, false).unwrap();
            grav_d.push(f64::from(gd));
        }
        rand_d.sort_by(f64::total_cmp);
        grav_d.sort_by(f64::total_cmp);
        let med_r = rand_d[rand_d.len() / 2];
        let med_g = grav_d[grav_d.len() / 2];
        assert!(
            med_g <= med_r * 0.65,
            "expected >=35% commute drop: gravity={med_g:.0}m vs uniform={med_r:.0}m"
        );
    }

    #[test]
    fn variant_v9bc_price_tier_and_patronage_monotonicity() {
        let prices: Vec<i64> = (1..=5).map(|t| menu_price_cents(1_200, t)).collect();
        for w in prices.windows(2) {
            assert!(w[1] > w[0], "prices must strictly increase: {prices:?}");
        }
        // Affordability monotonicity: Q5 outscores Q1 on luxury tiers 4–5; Q1 outscores Q5 on tier 1.
        for tier in [4u8, 5] {
            let q5 = score_variant_patronage(5, 1, tier, &[], 400.0, false);
            let q1 = score_variant_patronage(1, 1, tier, &[], 400.0, false);
            assert!(q5 > q1, "tier {tier}: expected Q5 ({q5:.2}) > Q1 ({q1:.2})");
        }
        assert!(
            score_variant_patronage(1, 1, 1, &[], 400.0, false)
                > score_variant_patronage(5, 1, 1, &[], 400.0, false)
        );
        // Cultural enclave & CommunityGroup bonuses strictly raise affinity.
        let base = score_variant_patronage(3, 2, 3, &[4], 600.0, false);
        let cult = score_variant_patronage(3, 2, 3, &[2, 4], 600.0, false);
        let club = score_variant_patronage(3, 2, 3, &[4], 600.0, true);
        let far = score_variant_patronage(3, 2, 3, &[4], 2_400.0, false);
        assert!(cult > base && club > base && far < base);
    }
}
