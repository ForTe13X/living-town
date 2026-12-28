//! Keep the pantry address unique across storeys. Count only units that
//! can house the entire party while leaving access to the exit and bath.
use super::{District, FxHashSet};
use crate::{Sandbox, households, relations::RoleBond, urban_demographics};
use worldgen::Point;
impl District {
    pub(super) fn move_in(&mut self, world: &mut Sandbox, target_agents: usize) {
        let previous = world.households.households.len();
        let mut dwellings = std::mem::take(&mut self.dwellings);
        let Self {
            schools,
            parks,
            third_places,
            workplaces,
            clinics,
            settlements: settlements_meta,
            ..
        } = &*self;
        let seed = world.seed();
        for unit in &dwellings {
            world.routines.unit_index.register(unit);
            world
                .routines
                .home_floors
                .insert(unit.home, unit.floor.clone());
        }
        let occupied: FxHashSet<_> = world.households.households.iter().map(|h| h.home).collect();
        let pantries: FxHashSet<_> = occupied.iter().map(|p| p.point).collect();
        dwellings.retain(|lot| {
            !pantries.contains(&lot.home.point)
                && !lot.floor.positions().any(|p| occupied.contains(&p))
        });
        if self.urban {
            let spec = urban_demographics::demographics_spec();
            let mut pool = dwellings;
            pool.retain(|lot| lot.fits(1));
            let mut district_cultures: rustc_hash::FxHashMap<Point, [u32; 5]> =
                rustc_hash::FxHashMap::default();
            for family in &world.households.households {
                if let Some(demo) = world.households.demographics.get(&family.id) {
                    let tag = usize::from(demo.culture_tag).min(4);
                    district_cultures.entry(family.district).or_default()[tag] += 1;
                }
            }
            let mut draw_idx = previous as u64;
            while world.agents.len() < target_agents && !pool.is_empty() && draw_idx < 50_000 {
                let mut h = seed ^ draw_idx.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                h ^= h >> 30;
                h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
                h ^= h >> 27;
                draw_idx += 1;

                let sample_pt = pool[(h as usize) % pool.len()].building;
                let (s_center, s_rad, s_kind, s_base) = settlements_meta
                    .iter()
                    .copied()
                    .min_by_key(|(c, _, _, _)| {
                        let dx = i64::from(c.x - sample_pt.x);
                        let dy = i64::from(c.y - sample_pt.y);
                        dx * dx + dy * dy
                    })
                    .unwrap_or((
                        sample_pt,
                        400,
                        worldgen::region::SettlementKind::Town,
                        worldgen::regional::EconomicBase::AgriculturalMarket,
                    ));
                let (sub_kind, quintile) =
                    urban_demographics::sample_ipf_household(h, s_kind, s_base);
                let monthly_income = spec.quintile_income_usd[(quintile.clamp(1, 5) - 1) as usize];
                let ages = sub_kind.sample_member_ages(h.rotate_left(19));
                let desired_beds = sub_kind.desired_bedrooms(ages.len());
                let has_kids = sub_kind.has_youth();
                let hh_culture = ((h >> 40) % 5) as u8;
                let provisional_dist =
                    f64::from(sample_pt.x - s_center.x).hypot(f64::from(sample_pt.y - s_center.y));
                let provisional_val = worldgen::regional::bid_rent_value(
                    provisional_dist,
                    f64::from(s_rad),
                    provisional_dist,
                    provisional_dist,
                    0.5,
                    900.0,
                );
                let provisional_t =
                    worldgen::regional::TransectZone::from_bid_rent(provisional_val);
                let (owns_home, has_car) = urban_demographics::sample_tenure_and_car(
                    h.rotate_left(33),
                    sub_kind,
                    quintile,
                    provisional_t,
                );

                let window = pool.len().min(12);
                let mut best_pos = None;
                let mut best_score = f64::NEG_INFINITY;
                for (wi, lot) in pool
                    .iter()
                    .enumerate()
                    .filter(|(_, lot)| lot.fits(ages.len()))
                    .take(window)
                {
                    let b_pt = lot.building;
                    let d_pt = lot.district;
                    let beds = lot.beds;
                    let dist_cbd =
                        f64::from(b_pt.x - s_center.x).hypot(f64::from(b_pt.y - s_center.y));
                    let val = worldgen::regional::bid_rent_value(
                        dist_cbd,
                        f64::from(s_rad),
                        dist_cbd,
                        urban_demographics::nearest_school(b_pt, parks).map_or(500.0, |p| {
                            f64::from(p.x - b_pt.x).hypot(f64::from(p.y - b_pt.y))
                        }),
                        0.45,
                        900.0,
                    );
                    let transect = worldgen::regional::TransectZone::from_bid_rent(val);
                    let dist_school = urban_demographics::nearest_school(b_pt, schools)
                        .map_or(900.0, |s| {
                            f64::from(s.x - b_pt.x).hypot(f64::from(s.y - b_pt.y))
                        });
                    let dist_park = urban_demographics::nearest_school(b_pt, parks)
                        .map_or(420.0, |p| {
                            f64::from(p.x - b_pt.x).hypot(f64::from(p.y - b_pt.y))
                        });
                    let monthly_rent_usd = 520.0 + val * 1_650.0 + f64::from(beds) * 290.0;
                    let counts = district_cultures.get(&d_pt).copied().unwrap_or([0; 5]);
                    let total: u32 = counts.iter().sum();
                    let same_share = if total > 0 {
                        f64::from(counts[hh_culture as usize]) / f64::from(total)
                    } else {
                        0.50
                    };
                    let offer = urban_demographics::DwellingOffer {
                        building: b_pt,
                        bedrooms: beds,
                        monthly_rent_usd,
                        transect,
                        dist_transit_m: dist_cbd,
                        dist_school_m: dist_school,
                        dist_park_m: dist_park,
                        culture_tag: ((b_pt.x.wrapping_mul(31) ^ b_pt.y) as u64 % 5) as u8,
                    };
                    let jitter = (((h.wrapping_add(wi as u64 * 17) & 0xff) as f64) / 255.0) - 0.5;
                    let score = urban_demographics::score_dwelling_bid_rent(
                        monthly_income,
                        desired_beds,
                        has_kids,
                        has_car,
                        hh_culture,
                        same_share,
                        &offer,
                        jitter,
                    );
                    if score > best_score {
                        best_score = score;
                        best_pos = Some(wi);
                    }
                }
                let Some(best_pos) = best_pos else { continue };
                let lot = pool.swap_remove(best_pos);
                let school = if has_kids {
                    urban_demographics::nearest_school(lot.building, schools)
                } else {
                    None
                };
                let fav_third: Vec<Point> = third_places
                    .iter()
                    .copied()
                    .skip((draw_idx as usize) % third_places.len().max(1))
                    .take(3)
                    .collect();
                if world
                    .households
                    .generate_ipf_household_with_slots(
                        seed,
                        lot.building,
                        lot.home,
                        &lot.slots,
                        lot.district,
                        lot.beds,
                        sub_kind,
                        quintile,
                        monthly_income,
                        &ages,
                        owns_home,
                        has_car,
                        hh_culture,
                        school,
                        workplaces,
                        fav_third,
                        &mut world.agents,
                        &mut world.social,
                    )
                    .is_some()
                {
                    let entry = district_cultures.entry(lot.district).or_insert([0; 5]);
                    entry[hh_culture as usize] += 1;
                }
            }
            if previous == 0 {
                world.community.seed_community_ties(
                    seed,
                    &world.households,
                    &world.agents,
                    &mut world.social,
                    third_places,
                    clinics,
                );
            } else {
                introduce_newcomers(world, previous);
            }
            for lot in pool.into_iter().take(64) {
                let offer = urban_demographics::DwellingOffer {
                    building: lot.building,
                    bedrooms: lot.beds,
                    monthly_rent_usd: 520.0 + f64::from(lot.beds) * 290.0,
                    transect: worldgen::regional::TransectZone::T4GeneralUrban,
                    dist_transit_m: 260.0,
                    dist_school_m: 340.0,
                    dist_park_m: 240.0,
                    culture_tag: ((lot.building.x.wrapping_mul(31) ^ lot.building.y) as u64 % 5)
                        as u8,
                };
                world.economy.labor_market.register_vacant_dwelling(offer);
            }
        } else {
            let mut leftover_dwellings = Vec::new();
            for lot in dwellings {
                if !lot.fits(households::planned_members(seed, lot.home, lot.beds)) {
                    continue;
                }
                if world.agents.len() >= target_agents {
                    if leftover_dwellings.len() < 64 {
                        leftover_dwellings.push(lot);
                    }
                    continue;
                }
                world.households.generate_household_with_slots(
                    seed,
                    lot.building,
                    lot.home,
                    &lot.slots,
                    lot.district,
                    lot.beds,
                    workplaces,
                    &mut world.agents,
                    &mut world.social,
                );
            }
            for lot in leftover_dwellings {
                let offer = urban_demographics::DwellingOffer {
                    building: lot.building,
                    bedrooms: lot.beds,
                    monthly_rent_usd: 520.0 + f64::from(lot.beds) * 290.0,
                    transect: worldgen::regional::TransectZone::T3SubUrban,
                    dist_transit_m: 280.0,
                    dist_school_m: 360.0,
                    dist_park_m: 260.0,
                    culture_tag: ((lot.building.x.wrapping_mul(31) ^ lot.building.y) as u64 % 5)
                        as u8,
                };
                world.economy.labor_market.register_vacant_dwelling(offer);
            }
        }
    }
}

// A second census should leave established friendships and club schedules
// intact. Give new households a local contact without replaying old events.
fn introduce_newcomers(world: &mut Sandbox, previous: usize) {
    let homes = &world.households.households;
    let now = world.inhabitant_tick();
    for (i, h) in homes.iter().enumerate().skip(previous) {
        let Some(newcomer) = h.members.first() else {
            continue;
        };
        let closest = homes[..i]
            .iter()
            .filter(|n| n.district == h.district)
            .min_by_key(|n| {
                (
                    n.home.point.x.abs_diff(h.home.point.x)
                        + n.home.point.y.abs_diff(h.home.point.y),
                    n.id,
                )
            })
            .and_then(|n| n.members.first());
        if let Some(peer) = closest {
            world.social.record_pair(
                newcomer.stable_id,
                peer.stable_id,
                now,
                RoleBond::Neighbor,
                24,
                12,
                8,
            );
        }
    }
}
