//! Reconcile earlier household service advertisements against a
//! fresh service survey. No agent positions or chunk payloads are needed.
//! Binary saves can still leave distant residents on disk.
use super::*;
use affordances::AdvertisedAffordance as Ad;
use std::collections::{BTreeMap, BTreeSet};

fn appliance(kind: AffordanceKind) -> bool {
    use AffordanceKind::*;
    matches!(kind, Fridge | Stove | Toaster | CoffeeMachine | Radio)
}

type ServiceKey = (Point, StoreyPosition, AffordanceKind);

// Historical grid plans named one of the first two bathroom
// tiles when the service did not have its own cabinet. A live
// claim may move only to an unambiguous replacement in that room.
fn public_wash_aliases(
    plan: &worldgen::BuildingPlan,
    local: &AffordanceRegistry,
    aliases: &mut BTreeMap<ServiceKey, ServiceKey>,
) {
    if plan.residential_floor(0)
        || !plan
            .room_tiles
            .iter()
            .any(|&(_, r)| r == worldgen::RoomKind::Bath)
    {
        return;
    }
    let built;
    let storeys = match plan.resolved_storeys.as_deref() {
        Some(s) => s,
        None => {
            built = worldgen::storeys::plan_building(plan);
            &built
        }
    };
    let Some(floor) = storeys.floor(0) else {
        return;
    };
    let mut bath = plan
        .room_tiles
        .iter()
        .filter_map(|&(point, r)| (r == worldgen::RoomKind::Bath).then_some(point));
    let Some(first) = bath.next() else {
        return;
    };
    let second = bath.next().unwrap_or(first);
    for (kind, point) in [
        (AffordanceKind::Toilet, first),
        (AffordanceKind::Vanity, second),
    ] {
        let room = floor.room_region(point, |_| true);
        let mut candidates = local.affordances_in_building(plan.id).filter(|a| {
            a.kind == kind && a.at.level == 0 && a.working.is_some() && room.contains(&a.at.point)
        });
        if let Some(replacement) = candidates.next()
            && candidates.next().is_none()
        {
            aliases.insert(
                (plan.id, StoreyPosition { point, level: 0 }, kind),
                key(replacement),
            );
        }
    }
}

fn key(a: &Ad) -> ServiceKey {
    (a.building, a.at, a.kind)
}

impl Sandbox {
    pub(crate) fn refit_grid_services(&mut self) {
        let WorldSource::Region(region) = self.worldgen() else {
            return;
        };
        let (mut next, mut records) = self.ai_affordances().snapshot_parts();
        // Include indexed but unoccupied premises. A first visit to an
        // unseen site will already use the current furnishing rules.
        let sites: BTreeSet<_> = records
            .iter()
            .filter(|a| {
                (matches!(a.base_score, 95 | 100)
                    || a.base_score == 110 && (a.kind.washroom() || a.kind == AffordanceKind::Bed))
                    && a.building.in_bounds()
            })
            .map(|a| a.building)
            .chain(self.households().iter().map(|h| h.building))
            .collect();
        let mut ground = BTreeSet::new();
        let mut furniture = BTreeMap::new();
        let mut private_aliases = BTreeSet::new();
        let mut bathrooms = BTreeSet::new();
        let mut wash_aliases = BTreeMap::new();
        let mut cots = BTreeMap::new();
        let mut approaches = BTreeMap::new();
        let mut fresh = BTreeMap::new();
        for site in sites {
            let Some((plan, program)) = self.grid_plan(region, site) else {
                continue;
            };
            ground.extend(
                plan.room_tiles
                    .iter()
                    .filter_map(|&(p, r)| (r == worldgen::RoomKind::Kitchen).then_some((site, p))),
            );
            // Retire only generated aliases on residential furniture.
            // A shop or a custom service elsewhere keeps its own identity.
            for prop in plan.props.iter().filter(|p| home_furniture(&plan, p.point)) {
                let kind = match prop.role {
                    PropRole::Shelf => AffordanceKind::RetailShelf,
                    PropRole::Counter => AffordanceKind::Workstation,
                    _ => continue,
                };
                private_aliases.insert((
                    site,
                    StoreyPosition {
                        point: prop.point,
                        level: 0,
                    },
                    kind,
                ));
                if prop.role == PropRole::Shelf {
                    private_aliases.insert((
                        site,
                        StoreyPosition {
                            point: prop.point,
                            level: 0,
                        },
                        AffordanceKind::ApparelRack,
                    ));
                }
            }
            // Ground-floor aliases named an arbitrary bathroom tile.
            // Later domestic rooms identified a service by its approach.
            bathrooms.extend(plan.room_tiles.iter().filter_map(|&(point, r)| {
                (r == worldgen::RoomKind::Bath)
                    .then_some((site, StoreyPosition { point, level: 0 }))
            }));
            // Older worlds advertised any chair or table as a dining
            // place, even a television stand. Only re-evaluate generated
            // furniture in homes, leaving authored services untouched.
            let mut survey = |level, props: &[worldgen::PropSlot]| {
                if plan.residential_floor(level) {
                    for slot in props {
                        let at = StoreyPosition {
                            point: slot.point,
                            level,
                        };
                        match slot.role {
                            PropRole::Cot => {
                                cots.insert((site, at), at);
                            }
                            PropRole::Table | PropRole::Chair | PropRole::Shelf => {
                                furniture.insert((site, at), slot.role);
                            }
                            _ => {}
                        }
                    }
                }
            };
            survey(0, &plan.props);
            if let Some(storeys) = &plan.resolved_storeys {
                for f in &storeys.floors {
                    survey(f.level, &f.props);
                    if f.level == 0 || plan.residential_floor(f.level) {
                        bathrooms.extend(f.cells.iter().filter_map(|c| {
                            (c.kind
                                == worldgen::storeys::FloorCellKind::Room(worldgen::RoomKind::Bath))
                            .then_some((
                                site,
                                StoreyPosition {
                                    point: c.point,
                                    level: f.level,
                                },
                            ))
                        }));
                    }
                }
            }
            // Earlier domestic advertisements used the first usable
            // edge of a mattress. Only resolve these documented aliases.
            if let Some(storeys) = &plan.resolved_storeys {
                for (&level, rooms) in &storeys.domestic_rooms {
                    for bed in rooms.iter().flat_map(|r| &r.fixtures) {
                        if bed.role == worldgen::furnishing::domestic::DomesticRole::Bed
                            && let Some(&point) = bed.working.first()
                            && plan.residential_floor(level)
                        {
                            let head = StoreyPosition {
                                point: bed.point,
                                level,
                            };
                            cots.entry((site, StoreyPosition { point, level }))
                                .or_insert(head);
                        }
                    }
                }
            }
            let mut local = AffordanceRegistry::new();
            Self::publish_building(&mut local, region, &plan, program);
            public_wash_aliases(&plan, &local, &mut wash_aliases);
            for a in local.affordances_in_building(site) {
                let surface = a.at.level == 0 && ground.contains(&(site, a.at.point));
                if (a.kind.washroom() || a.kind == AffordanceKind::Bed)
                    && let Some(standing) = a.standing()
                {
                    approaches.insert((site, standing, a.kind), key(a));
                }
                if a.working.is_some()
                    || a.kind.washroom() && bathrooms.contains(&(site, a.at))
                    || matches!(a.kind, AffordanceKind::DiningChair | AffordanceKind::Radio)
                        && matches!(
                            furniture.get(&(site, a.at)),
                            Some(PropRole::Chair | PropRole::Table)
                        )
                    || surface && appliance(a.kind)
                {
                    fresh.insert(key(a), a.clone());
                }
            }
        }

        // An occupied address wins over an empty alias. For competing
        // live leases keep the oldest ID, independent of snapshot order.
        let now = self.inhabitant_tick();
        records.sort_unstable_by_key(|a| (a.users_at(now) == 0, a.id));
        let mut occupied = BTreeSet::new();
        let mut changed = BTreeSet::new();
        records.retain_mut(|a| {
            let wash = matches!(a.base_score, 95 | 100 | 110)
                && a.kind.washroom()
                && bathrooms.contains(&(a.building, a.at));
            let bed = if matches!(a.base_score, 95 | 100 | 110) && a.kind == AffordanceKind::Bed {
                cots.get(&(a.building, a.at))
                    .copied()
                    .or_else(|| approaches.get(&key(a)).map(|(_, head, _)| *head))
            } else {
                None
            };
            let refitting = wash || bed.is_some();
            let address = if refitting && a.working.is_none() {
                wash_aliases
                    .get(&key(a))
                    .or_else(|| approaches.get(&key(a)))
                    .copied()
                    .unwrap_or((a.building, bed.unwrap_or(a.at), a.kind))
            } else {
                key(a)
            };
            let Some(current) = fresh.remove(&address) else {
                // A full bed may have freed a daybed bay for a table,
                // chair or wardrobe. Retire only the installed control.
                let retired = refitting
                    || a.base_score == 100
                        && a.working.is_some()
                        && a.kind == AffordanceKind::Bed
                        && furniture.contains_key(&(a.building, a.at))
                    || a.base_score == 95
                        && a.working.is_none()
                        && private_aliases.contains(&key(a))
                    || a.base_score == 100
                        && appliance(a.kind)
                        && a.at.level == 0
                        && ground.contains(&(a.building, a.at.point))
                    || matches!(a.base_score, 95 | 100)
                        && matches!(a.kind, AffordanceKind::DiningChair | AffordanceKind::Radio)
                        && matches!(
                            furniture.get(&(a.building, a.at)),
                            Some(PropRole::Chair | PropRole::Table)
                        );
                if retired {
                    changed.insert(a.id);
                }
                return !retired;
            };
            if !refitting && !matches!(a.base_score, 95 | 100) || current.working.is_none() {
                return true;
            }
            a.at = current.at;
            a.base_score = current.base_score;
            a.working = current.working;
            a.support = current.support;
            a.requires_power = current.requires_power;
            a.requires_water = current.requires_water;
            a.max_users = current.max_users;
            changed.insert(a.id);
            a.expire(now);
            if let Some(stand) = a.standing()
                && !a.claimed_by.is_empty()
            {
                let capacity = usize::from(occupied.insert(stand));
                a.claimed_by.truncate(capacity);
                a.claim_until.retain(|(id, _)| a.claimed_by.contains(id));
            }
            true
        });
        for mut a in fresh.into_values() {
            next = next.saturating_add(1);
            a.id = next;
            records.push(a);
        }
        self.ai_state.affordances.restore_parts(next, records);
        for (&actor, state) in &mut self.routines.agents {
            if state.claimed_affordance.is_some_and(|id| {
                changed.contains(&id)
                    && self
                        .ai_state
                        .affordances
                        .get(id)
                        .is_none_or(|a| !a.held_at(actor, now))
            }) {
                // The next integration boundary rejects disconnected
                // kitchen work before a portion or a charge can settle.
                state.claimed_affordance = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::AgentId;
    use AffordanceKind::*;

    #[test]
    fn a_public_washroom_moves_a_held_legacy_control_without_reopening_its_supply() {
        let mut w = Sandbox::new_region_version(99173, 215).expect("legacy shops");
        w.populate_regional_living_world(96);
        let WorldSource::Region(region) = w.worldgen() else {
            unreachable!()
        };
        let (next, mut saved) = w.ai_affordances().snapshot_parts();
        let (service, old_point) = w
            .routines
            .venues
            .public_restrooms
            .iter()
            .find_map(|&site| {
                let (plan, _) = w.grid_plan(region, site)?;
                let first = plan
                    .room_tiles
                    .iter()
                    .find_map(|&(point, r)| (r == worldgen::RoomKind::Bath).then_some(point))?;
                let mut controls = w
                    .ai_affordances()
                    .affordances_in_building(site)
                    .filter(|a| a.kind == Toilet && a.at.level == 0 && w.public_washroom(a));
                let control = controls.next()?;
                (controls.next().is_none()
                    && control.at.point != first
                    && !plan.residential_floor(0))
                .then_some((control.clone(), first))
            })
            .expect("a shop whose old room address differed from the installed toilet");
        let site = service.building;
        let before = w.venue_toiletry_units(site);
        w.consume_toiletry_supply(site, false);
        let drawn = w.venue_toiletry_units(site);
        assert_ne!(before, drawn);
        let old = saved
            .iter_mut()
            .find(|a| a.id == service.id)
            .expect("saved public fixture");
        old.at.point = old_point;
        old.working = None;
        old.support = None;
        assert!(old.claim_until_tick(AgentId(1), 0, 250));
        w.ai_affordances_mut().restore_parts(next, saved);
        let mut data: serde_json::Value =
            serde_json::from_str(&w.to_json().expect("snapshot")).expect("JSON");
        data["living_world"]["department_revision"] = serde_json::json!(12);
        let mut w = w.restore_matching_json(&data.to_string()).expect("upgrade");
        for _ in 0..2 {
            let a = w
                .ai_affordances()
                .get(service.id)
                .expect("held installation");
            assert_eq!(
                (a.at, a.working, a.support),
                (service.at, service.working, service.support)
            );
            assert!(w.public_washroom(a) && a.held_at(AgentId(1), 249));
            assert!(!a.held_at(AgentId(1), 250));
            assert_eq!(w.venue_toiletry_units(site), drawn);
            assert_eq!(
                w.ai_affordances()
                    .affordances_in_building(site)
                    .filter(|a| a.kind == Toilet && a.at.level == 0)
                    .count(),
                1
            );
            w = w
                .restore_matching_json(&w.to_json().expect("refitted snapshot"))
                .expect("reload");
        }
    }

    #[test]
    fn old_kitchen_bindings_keep_ids_and_merge_competing_leases() {
        let mut world = Sandbox::new_region_version(42, 300).expect("housing");
        world.populate_regional_living_world(64);
        let (next, mut saved) = world.ai_affordances().snapshot_parts();
        // Look for a compact home with several buttons on one worktop.
        let (cold, second) = saved
            .iter()
            .filter(|a| a.at.level == 0 && a.kind == Fridge && a.working.is_some())
            .find_map(|a| {
                let b = saved.iter().find(|b| {
                    b.id != a.id
                        && b.standing() == a.standing()
                        && b.at == a.at
                        && appliance(b.kind)
                })?;
                Some((a.clone(), b.clone()))
            })
            .expect("shared cabinet");
        let (kept, loser) = if cold.id < second.id {
            (&cold, &second)
        } else {
            (&second, &cold)
        };
        let missed = saved
            .iter()
            .find(|a| a.at.level > 0 && a.working.is_some() && a.kind == Fridge)
            .cloned()
            .expect("upper kitchen");
        saved.retain(|a| a.working.is_none() || a.at.level == 0);
        for a in &mut saved {
            a.working = None;
            if a.id == kept.id || a.id == loser.id {
                assert!(a.claim_until_tick(
                    if a.id == kept.id {
                        AgentId(1)
                    } else {
                        AgentId(2)
                    },
                    0,
                    250
                ));
            }
        }
        world.ai_affordances_mut().restore_parts(next, saved);
        let registry = world.ai_affordances_mut();
        let custom = registry.register(Bookcase, cold.at, cold.building, false, false, 77, 2);
        assert!(registry.claim(custom, AgentId(3)));
        let manual = registry.get(custom).expect("shelf").clone();
        let mut old: serde_json::Value =
            serde_json::from_str(&world.to_json().expect("snapshot")).expect("JSON");
        old["living_world"]["department_revision"] = serde_json::json!(4);
        let restored = world
            .restore_matching_json(&old.to_string())
            .expect("upgrade");
        let catalog = restored.ai_affordances();
        assert_eq!(catalog.get(custom), Some(&manual));
        let grant = catalog.get(kept.id).expect("survivor");
        assert_eq!(grant.working, cold.working);
        assert!(grant.held_at(AgentId(1), 249));
        let sibling = catalog.get(loser.id).expect("second control");
        assert!(!catalog.available(sibling, 249, Some(AgentId(2))));
        assert!(sibling.claimed_by.is_empty());
        assert!(catalog.available(sibling, 250, Some(AgentId(2))));
        let mut installed = catalog.at_position(missed.at).filter(|a| a.kind == Fridge);
        let upstairs = installed.next().expect("upper fridge");
        assert_eq!(upstairs.working, missed.working);
        assert!(upstairs.id > custom && installed.next().is_none());
        let after = restored.to_json().expect("migrated");
        let next = restored.restore_matching_json(&after).expect("current");
        assert_eq!(next.to_json().expect("stable"), after);
    }

    #[test]
    fn only_fitted_meal_places_inherit_legacy_chair_claims() {
        let mut world = Sandbox::new_region_version(42, 300).expect("housing");
        world.populate_regional_living_world(64);
        let (next, mut saved) = world.ai_affordances().snapshot_parts();
        let mut bindings = Vec::new();
        for (actor, tray) in [(AgentId(1), false), (AgentId(3), true)] {
            let seat = saved
                .iter_mut()
                .find(|a| {
                    a.at.level > 0
                        && a.kind == DiningChair
                        && a.working.is_some()
                        && a.uses_lap_tray() == tray
                        && bindings
                            .iter()
                            .all(|(_, prior): &(AgentId, Ad)| prior.standing() != a.standing())
                })
                .expect("distinct fitted upstairs seats");
            bindings.push((actor, seat.clone()));
            seat.working = None;
            seat.support = None;
            seat.base_score = 95;
            assert!(seat.claim_until_tick(actor, 0, 250));
        }
        let WorldSource::Region(region) = world.worldgen() else {
            unreachable!()
        };
        let (building, at) = world
            .households()
            .iter()
            .find_map(|home| {
                let (plan, _) = world.grid_plan(region, home.building)?;
                let storeys = plan.resolved_storeys?;
                storeys.seating.iter().find_map(|(&level, groups)| {
                    let point = groups.iter().find_map(|g| g.television.map(|t| t.point))?;
                    Some((home.building, StoreyPosition { point, level }))
                })
            })
            .expect("television stand in a surveyed home");
        world.ai_affordances_mut().restore_parts(next, saved);
        let registry = world.ai_affordances_mut();
        let retired = registry.register(DiningChair, at, building, false, false, 95, 1);
        assert!(registry.claim(retired, AgentId(2)));
        let extra = registry.register(Radio, at, building, true, false, 100, 1);
        let mut old: serde_json::Value =
            serde_json::from_str(&world.to_json().expect("snapshot")).expect("save JSON");
        old["living_world"]["department_revision"] = serde_json::json!(5);
        let loaded = world
            .restore_matching_json(&old.to_string())
            .expect("refit");
        let index = loaded.ai_affordances();
        assert!(index.get(retired).is_none() && index.get(extra).is_none());
        for (actor, current) in bindings {
            let live = index.get(current.id).expect("same reservation");
            assert_eq!(live.standing(), current.standing());
            assert_eq!(live.uses_lap_tray(), current.uses_lap_tray());
            assert_eq!(live.support.is_some(), !current.uses_lap_tray());
            assert_eq!(live.support, current.support);
            assert_eq!(live.base_score, current.base_score);
            assert!(live.held_at(actor, 249));
        }
    }

    #[test]
    fn a_held_working_square_wins_over_an_empty_ground_floor_alias() {
        let mut w = Sandbox::new_region_version(42, 300).expect("district");
        w.populate_regional_living_world(96);
        let (mut next, mut saved) = w.ai_affordances().snapshot_parts();
        let actual = saved
            .iter()
            .find(|a| {
                a.kind == Vanity && a.standing().is_some() && a.at.level == 0 && a.support.is_none()
            })
            .expect("a fitted ground floor basin")
            .clone();
        // Older snapshots named the physical surface as well as the
        // working side. It is the latter currently supplying water.
        let mut held = actual.clone();
        next += 1;
        held.id = next;
        held.at = actual.destination();
        held.working = None;
        held.base_score = 110;
        assert!(held.claim_until_tick(AgentId(1), 0, 250));
        saved
            .iter_mut()
            .find(|a| a.id == actual.id)
            .expect("original basin record")
            .working = None;
        saved.push(held);
        w.ai_affordances_mut().restore_parts(next, saved);
        let mut old: serde_json::Value =
            serde_json::from_str(&w.to_json().expect("snapshot")).expect("saved JSON");
        old["living_world"]["department_revision"] = serde_json::json!(6);
        let loaded = w.restore_matching_json(&old.to_string()).expect("upgrade");
        let registry = loaded.ai_affordances();
        assert!(registry.get(actual.id).is_none());
        let live = registry.get(next).expect("kept the live lease");
        assert_eq!(live.at, actual.at);
        assert_eq!(live.standing(), actual.standing());
        assert!(live.held_at(AgentId(1), 249));
        assert_eq!(
            registry
                .operated_from(actual.destination())
                .filter(|a| a.kind == Vanity)
                .count(),
            1
        );
    }

    #[test]
    fn household_storage_cannot_turn_into_a_shop_on_publication_or_reload() {
        for (v, seed) in [(215, 99173), (300, 42)] {
            let mut w = Sandbox::new_region_version(seed, v).expect("homes");
            w.populate_regional_living_world(96);
            let WorldSource::Region(r) = w.worldgen() else {
                unreachable!()
            };
            let (plan, shelf) = w
                .households()
                .iter()
                .find_map(|h| {
                    let (b, _) = w.grid_plan(r, h.building)?;
                    let p = b
                        .props
                        .iter()
                        .find(|s| {
                            s.role == PropRole::Shelf
                                && home_furniture(&b, s.point)
                                && b.room_tiles.iter().any(|&(p, k)| {
                                    p == s.point
                                        && matches!(
                                            k,
                                            worldgen::RoomKind::Rest | worldgen::RoomKind::Living
                                        )
                                })
                        })?
                        .point;
                    Some((b, p))
                })
                .expect("private cabinet");
            let at = StoreyPosition {
                point: shelf,
                level: 0,
            };
            let site = plan.id;
            assert!(
                !w.ai_affordances()
                    .at_position(at)
                    .any(|a| matches!(a.kind, RetailShelf | ApparelRack))
            );
            // The same prop on a commercial floor is eligible for retail.
            let mut commercial = plan;
            commercial.kind = worldgen::BuildingKind::Shop;
            commercial.dwellings.clear();
            let mut business = AffordanceRegistry::new();
            register_plan_services(
                &mut business,
                &commercial,
                &FloorFixtures::default(),
                95,
                None,
            );
            assert!(business.at_position(at).any(|a| a.kind == RetailShelf));
            let old = w
                .ai_affordances_mut()
                .register(RetailShelf, at, site, false, false, 95, 1);
            let custom =
                w.ai_affordances_mut()
                    .register(ApparelRack, at, site, false, false, 71, 1);
            let mut json: serde_json::Value =
                serde_json::from_str(&w.to_json().expect("snapshot")).expect("saved JSON");
            json["living_world"]["department_revision"] = serde_json::json!(8);
            let loaded = w
                .restore_matching_json(&json.to_string())
                .expect("retire generated aliases");
            assert!(loaded.ai_affordances().get(old).is_none());
            assert_eq!(
                loaded.ai_affordances().get(custom),
                w.ai_affordances().get(custom)
            );
        }
    }

    #[test]
    fn a_sleeping_resident_keeps_the_claim_across_a_change_of_bed_address() {
        for (v, seed) in [(215, 99173), (300, 42)] {
            let mut w = Sandbox::new_region_version(seed, v).expect("residences");
            w.populate_regional_living_world(96);
            let (mut seq, mut old) = w.ai_affordances().snapshot_parts();
            let fitted = old
                .iter()
                .find(|a| a.kind == Bed && a.standing().is_some() && a.at.level > 0)
                .expect("upper floor")
                .clone();
            let mut claimed = fitted.clone();
            seq += 1;
            claimed.id = seq;
            claimed.at = fitted.destination();
            claimed.working = None;
            claimed.base_score = 110;
            assert!(claimed.claim_until_tick(AgentId(1), 0, 160));
            old.push(claimed);
            w.ai_affordances_mut().restore_parts(seq, old);
            let mut json: serde_json::Value =
                serde_json::from_str(&w.to_json().expect("snapshot")).expect("saved JSON");
            json["living_world"]["department_revision"] = serde_json::json!(7);
            let loaded = w.restore_matching_json(&json.to_string()).expect("upgrade");
            let registry = loaded.ai_affordances();
            assert!(registry.get(fitted.id).is_none());
            let live = registry.get(seq).expect("retained claim");
            assert_eq!((live.at, live.standing()), (fitted.at, fitted.standing()));
            assert!(live.held_at(AgentId(1), 159));
            assert!(!live.held_at(AgentId(1), 160));
            let packed = loaded.to_binary().expect("upgraded");
            let second = loaded.restore_matching_binary(&packed).expect("current");
            assert_eq!(
                second.ai_affordances().get(seq).expect("existing bed").at,
                fitted.at
            );
        }
    }

    #[test]
    fn a_full_cot_retires_the_old_foldaway_bay_before_the_seat_is_used_again() {
        for (version, seed) in [(215, 99173), (300, 42)] {
            let mut w = Sandbox::new_region_version(seed, version).expect("district");
            w.populate_regional_living_world(96);
            let (mut next, mut list) = w.ai_affordances().snapshot_parts();
            let seat = list
                .iter()
                .find(|a| {
                    a.kind == DiningChair
                        && a.working.is_some()
                        && list.iter().any(|b| {
                            b.kind == Bed
                                && b.working.is_some()
                                && b.building == a.building
                                && b.at.level == a.at.level
                        })
                        && !list.iter().any(|b| b.kind == Bed && b.at == a.at)
                })
                .expect("a household with a fitted seat and a bed")
                .clone();
            // Revision 11 could have put a daybed in a chair or table bay.
            // Only the obsolete signed installation should be retired.
            let mut obsolete = seat.clone();
            next += 1;
            obsolete.id = next;
            obsolete.kind = Bed;
            obsolete.support = None;
            assert!(obsolete.claim_until_tick(AgentId(1), 0, 180));
            let mut personal = obsolete.clone();
            personal.id = next + 1;
            personal.base_score = 73;
            personal.release(AgentId(1));
            list.extend([obsolete, personal.clone()]);
            w.ai_affordances_mut().restore_parts(next + 1, list);
            let mut json: serde_json::Value =
                serde_json::from_str(&w.to_json().expect("snapshot")).expect("saved JSON");
            json["living_world"]["department_revision"] = serde_json::json!(11);
            let upgraded = w.restore_matching_json(&json.to_string()).expect("upgrade");
            let packed = upgraded.to_binary().expect("upgraded");
            let loaded = upgraded.restore_matching_binary(&packed).expect("reload");
            for state in [&upgraded, &loaded] {
                let registry = state.ai_affordances();
                assert!(registry.get(next).is_none());
                assert_eq!(registry.get(personal.id), Some(&personal));
                assert_eq!(registry.get(seat.id), Some(&seat));
                assert!(registry.available(&seat, 0, None));
            }
        }
    }

    #[test]
    fn a_displaced_lot_can_supply_only_a_session_that_kept_it() {
        for seed in [42, 99173] {
            let mut w = Sandbox::new_region_version(seed, 400).expect("town");
            let shared = w.shared_worldgen();
            let WorldSource::Region(r) = shared.as_ref() else {
                unreachable!()
            };
            let site = std::iter::once(r.non_grid_start_point())
                .chain(
                    r.non_grid_towns()
                        .iter()
                        .filter_map(|t| t.buildings.first().map(|b| b.door_world)),
                )
                .take(100)
                .flat_map(|at| r.buildings_in_chunk(at.chunk()))
                .map(|plan| plan.id)
                .find(|&id| r.is_legacy_building_suppressed(id, w.pinned_legacy_building()))
                .expect("a grid lot displaced by the town");
            assert!(w.grid_plan(r, site).is_none());
            w.pinned_legacy_building = Some(site);
            assert!(w.grid_plan(r, site).is_some());
        }
    }
}
