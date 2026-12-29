//! Version the playable room layout independently of the atlas and file format.
//! Old saves used the whole interior tile set as floor, including the space now
//! occupied by walls and furniture. The first fitted layout could also
//! occupy an open courtyard or a terrace above a wing. The next layout
//! respected setbacks but predates enclosed suites and scaled departments.
//! The fourth reserves the swept approach to each working side.

use crate::{Sandbox, WorldSource, agents::AgentKinematic, ai::affordances::AffordanceKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum TownLayout {
    #[default]
    Unfitted,
    FittedV1,
    FittedV2,
    FittedV3,
    FittedV4,
}

impl TownLayout {
    pub(crate) fn is_unfitted(&self) -> bool {
        *self == Self::Unfitted
    }

    pub(crate) fn needs_refit(self, world: &Sandbox) -> bool {
        world.town_layout() > self
    }
}

impl Sandbox {
    pub(crate) fn town_layout(&self) -> TownLayout {
        if matches!(self.worldgen(), WorldSource::Region(r) if r.features().non_grid_towns) {
            TownLayout::FittedV4
        } else {
            TownLayout::Unfitted
        }
    }

    /// Never repair an invalid floor, an exterior point, or an unrelated site.
    /// Room geometry is deterministic, so both loaders choose the same free tile.
    pub(crate) fn refit_point(&self, point: Point, level: i8, source: TownLayout) -> Option<Point> {
        if !source.needs_refit(self) || !point.in_bounds() || level < 0 {
            return None;
        }
        // Resolve through the old lot raster first. A point may be in an
        // open yard now, but still have been an indoor bed or landing.
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let b = region.town_lot_at(point)?;
        if region
            .active_town_building_at(b.door_world, self.pinned_legacy_building())?
            .id
            != b.id
        {
            return None;
        }
        // V2 already respected courtyards. A person standing outside must
        // stay outside when only the indoor layout has changed.
        if source >= TownLayout::FittedV2
            && !b
                .structure()
                .level(level as u8)?
                .covers(b.interior_point_mm(point), 0)
        {
            return None;
        }
        let fx = region.shared_town_interior(b.id)?;
        if point == fx.door || fx.walkable(level, point) {
            return None;
        }
        fx.reachable_tiles(level).min_by_key(|p| {
            let dx = p.x - point.x;
            let dy = p.y - point.y;
            (dx * dx + dy * dy, p.y, p.x)
        })
    }

    /// Invalidate only routes touching the changed endpoints. The next movement
    /// step still checks each edge against the new partitions.
    pub(crate) fn refit_resident(&self, k: &mut AgentKinematic, source: TownLayout) -> bool {
        let pos = Point::new(k.pos_x, k.pos_y);
        let goal = Point::new(k.goal_x, k.goal_y);
        let new_pos = self.refit_point(pos, k.level, source);
        let new_goal = if pos == goal {
            new_pos
        } else if goal.in_bounds() {
            self.refit_point(goal, k.level, source)
        } else {
            None
        };
        if let Some(p) = new_pos {
            k.pos_x = p.x;
            k.pos_y = p.y;
            k.sub_x = 0;
            k.sub_y = 0;
            k.vel_x = 0;
            k.vel_y = 0;
        }
        if let Some(p) = new_goal {
            k.goal_x = p.x;
            k.goal_y = p.y;
        }
        new_pos.is_some() || new_goal.is_some()
    }

    pub(crate) fn refit_town_bindings(&mut self, source: TownLayout) {
        let slots = self
            .households
            .households
            .iter()
            .enumerate()
            .flat_map(|(h, household)| {
                household
                    .member_slots
                    .iter()
                    .enumerate()
                    .map(move |(i, &at)| (h, i, at))
            })
            .filter_map(|(h, i, at)| {
                let point = self.refit_point(at.point, at.level, source)?;
                Some((h, i, StoreyPosition { point, ..at }))
            })
            .collect::<Vec<_>>();
        for (h, i, at) in slots {
            self.households.households[h].member_slots[i] = at;
        }

        // The old index assigned 110 to physical anchors and 105 to a service
        // alias at the entry. Keep IDs and leases for fittings that still exist.
        let (next, mut records) = self.ai_state.affordances.snapshot_parts();
        let mut sites = BTreeMap::new();
        let mut obsolete = BTreeSet::new();
        let mut bed_sides = BTreeMap::new();
        records.retain_mut(|a| {
            if !matches!(a.base_score, 105 | 110) || !a.building.in_bounds() {
                return true;
            }
            let Some(fx) = sites.entry(a.building).or_insert_with(|| {
                let (_, fx) = self.resolve_non_grid_at(a.building)?;
                (fx.door == a.building).then_some(fx)
            }) else {
                return true;
            };
            let stale = match a.base_score {
                105 => a.at.level == 0 && a.at.point == fx.entry,
                _ => {
                    let prior_lot = matches!(self.worldgen(),WorldSource::Region(region) if
                        region.town_lot_at(a.at.point).is_some_and(|b|b.id==fx.building_id));
                    let current = AffordanceKind::town_service(fx, a.at);
                    if prior_lot && current == Some(a.kind) {
                        (a.requires_power, a.requires_water, a.max_users) =
                            crate::ai::town_requirements(a.kind);
                        if a.kind == AffordanceKind::Bed {
                            // Keep the physical address, ID and any live lease.
                            // Upgrade only the preferred place to stand.
                            a.working = bed_sides
                                .entry(a.building)
                                .or_insert_with(|| crate::housing::town_bed_sides(fx))
                                .get(&a.at)
                                .copied();
                        }
                    }
                    prior_lot && current != Some(a.kind)
                }
            };
            if stale {
                obsolete.insert(a.id);
            }
            !stale
        });
        self.ai_state.affordances.restore_parts(next, records);
        for state in self.routines.agents.values_mut() {
            if state
                .claimed_affordance
                .is_some_and(|id| obsolete.contains(&id))
            {
                state.claimed_affordance = None;
            }
        }
        for fx in sites.values().flatten() {
            self.index_town_fixtures(fx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SaveError;
    use worldgen::PCG_V3_REGION_GENERATOR_VERSION;

    #[test]
    fn department_refits_do_not_drag_occupants_of_an_open_court_indoors() {
        let mut w = Sandbox::new_region_version(42, PCG_V3_REGION_GENERATOR_VERSION).unwrap();
        let handle = w.shared_worldgen();
        let WorldSource::Region(r) = handle.as_ref() else {
            unreachable!()
        };
        let yard = r
            .non_grid_towns()
            .iter()
            .flat_map(|t| &t.buildings)
            .find_map(|b| {
                // A court is intentionally absent from the indoor tile set.
                let court = b.structure().ground().court()?.expanded(-850);
                let [x, z] = b.survey_box(court).center;
                let p = Point::new(x.round() as i32, z.round() as i32);
                (court.contains(b.interior_point_mm(p))
                    && w.refit_point(p, 0, TownLayout::FittedV1).is_some()
                    && w.move_near_outdoor(p, 0))
                .then_some(p)
            })
            .expect("outdoor point reclaimed from an old rectangular layout");
        assert_eq!(yard, w.player());
        assert!(w.active_non_grid_building().is_none());
        assert!(w.refit_point(yard, 0, TownLayout::FittedV2).is_none());
        let mut save: serde_json::Value = serde_json::from_str(&w.to_json().unwrap()).unwrap();
        save["town_layout"] = serde_json::json!("FittedV2");
        let current = w.restore_matching_json(&save.to_string()).unwrap();
        assert_eq!(current.player(), yard);
        assert!(current.active_non_grid_building().is_none());
        let mut actor = AgentKinematic {
            pos_x: yard.x,
            pos_y: yard.y,
            goal_x: yard.x,
            goal_y: yard.y,
            ..Default::default()
        };
        assert!(!w.refit_resident(&mut actor, TownLayout::FittedV2));
        assert!(w.refit_resident(&mut actor, TownLayout::FittedV1));
    }

    #[test]
    fn only_superseded_positions_migrate_and_only_displaced_services_are_replaced() {
        let mut w = Sandbox::new_region_version(42, PCG_V3_REGION_GENERATOR_VERSION).unwrap();
        let handle = w.shared_worldgen();
        let WorldSource::Region(r) = handle.as_ref() else {
            unreachable!()
        };
        let (fx, blocked) = r
            .non_grid_towns()
            .iter()
            .flat_map(|t| &t.buildings)
            .filter(|b| b.storeys > 1 && b.role() == worldgen::NonGridBuildingRole::GroceryShop)
            .find_map(|b| {
                let fx = r.shared_town_interior(b.id)?;
                let &point = fx
                    .interior_tiles
                    .iter()
                    .find(|&&p| w.refit_point(p, 1, TownLayout::FittedV2).is_some())?;
                Some((fx, point))
            })
            .unwrap();
        let player = w.ensure_player_agent();
        let actor = w
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: blocked.x,
                    pos_y: blocked.y,
                    goal_x: blocked.x,
                    goal_y: blocked.y,
                    sub_x: 25,
                    vel_x: -120,
                    level: 1,
                    ..Default::default()
                },
                Default::default(),
            )
            .unwrap();
        let stale = w.ai_affordances_mut().register(
            AffordanceKind::RetailShelf,
            StoreyPosition {
                point: fx.entry,
                level: 0,
            },
            fx.door,
            false,
            false,
            105,
            1,
        );
        let retained = w.ai_affordances_mut().register(
            AffordanceKind::ParkBench,
            StoreyPosition {
                point: fx.approach,
                level: 0,
            },
            fx.door,
            false,
            false,
            90,
            1,
        );
        assert!(w.ai_affordances_mut().claim(retained, player));
        let mut snapshot: serde_json::Value = serde_json::from_str(&w.to_json().unwrap()).unwrap();
        assert_eq!(snapshot["town_layout"], "FittedV4");
        snapshot["player"] = serde_json::json!(blocked);
        snapshot["player_level"] = serde_json::json!(1);
        assert!(matches!(
            w.restore_matching_json(&snapshot.to_string()),
            Err(SaveError::UnwalkableStorey(_))
        ));
        snapshot["town_layout"] = serde_json::json!("FittedV3");
        let before_working_sides = w.restore_matching_json(&snapshot.to_string()).unwrap();
        snapshot["town_layout"] = serde_json::json!("FittedV2");
        let previous_fit = w.restore_matching_json(&snapshot.to_string()).unwrap();
        assert_eq!(
            before_working_sides.to_json().unwrap(),
            previous_fit.to_json().unwrap()
        );
        snapshot["town_layout"] = serde_json::json!("FittedV1");
        let initial_fit = w.restore_matching_json(&snapshot.to_string()).unwrap();
        snapshot.as_object_mut().unwrap().remove("town_layout");
        let loaded = w.restore_matching_json(&snapshot.to_string()).unwrap();
        let expected = w.refit_point(blocked, 1, TownLayout::Unfitted).unwrap();
        assert_eq!(
            previous_fit.to_json().unwrap(),
            initial_fit.to_json().unwrap()
        );
        assert_eq!(initial_fit.to_json().unwrap(), loaded.to_json().unwrap());
        assert_eq!(loaded.player(), expected);
        assert_eq!(loaded.player_level(), 1);
        assert_eq!(
            loaded.active_non_grid_building().unwrap().id,
            fx.building_id
        );
        let k = loaded.agents.get_kinematic(actor).unwrap();
        assert_eq!(
            (
                k.pos_x, k.pos_y, k.goal_x, k.goal_y, k.level, k.sub_x, k.vel_x
            ),
            (expected.x, expected.y, expected.x, expected.y, 1, 0, 0)
        );
        let index = loaded.ai_affordances();
        assert!(index.get(stale).is_none());
        assert_eq!(index.get(retained).unwrap().claimed_by, [player]);
        assert_eq!(
            index.affordances_in_building(fx.door).count(),
            fx.anchors.len() + 1
        );
        let current = loaded.to_json().unwrap();
        assert_eq!(
            current,
            loaded
                .restore_matching_json(&current)
                .unwrap()
                .to_json()
                .unwrap()
        );
        snapshot["player_level"] = serde_json::json!(fx.storey_count);
        assert!(matches!(
            w.restore_matching_json(&snapshot.to_string()),
            Err(SaveError::UnwalkableStorey(_))
        ));
    }
}
