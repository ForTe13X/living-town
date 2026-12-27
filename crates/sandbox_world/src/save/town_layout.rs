//! Version the playable room layout independently of the atlas and file format.
//! Old saves used the whole interior tile set as floor, including the space now
//! occupied by walls and furniture. Only the old layout can request a refit.

use crate::{Sandbox, WorldSource, agents::AgentKinematic, ai::affordances::AffordanceKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum TownLayout {
    #[default]
    Unfitted,
    FittedV1,
}

impl TownLayout {
    pub(crate) fn is_unfitted(&self) -> bool {
        *self == Self::Unfitted
    }

    pub(crate) fn needs_refit(self, world: &Sandbox) -> bool {
        self.is_unfitted() && world.town_layout() == Self::FittedV1
    }
}

impl Sandbox {
    pub(crate) fn town_layout(&self) -> TownLayout {
        if matches!(self.worldgen(), WorldSource::Region(r) if r.features().non_grid_towns) {
            TownLayout::FittedV1
        } else {
            TownLayout::Unfitted
        }
    }

    /// Never repair an invalid floor, an exterior point, or an unrelated site.
    /// Room geometry is deterministic, so both loaders choose the same free tile.
    pub(crate) fn refit_point(&self, point: Point, level: i8) -> Option<Point> {
        if !point.in_bounds() {
            return None;
        }
        let (_, fx) = self.resolve_non_grid_at(point)?;
        if fx.walkable(level, point) || !fx.interior_tiles.contains(&point) {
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
    pub(crate) fn refit_resident(&self, k: &mut AgentKinematic) -> bool {
        let pos = Point::new(k.pos_x, k.pos_y);
        let goal = Point::new(k.goal_x, k.goal_y);
        let new_pos = self.refit_point(pos, k.level);
        let new_goal = if pos == goal {
            new_pos
        } else if goal.in_bounds() {
            self.refit_point(goal, k.level)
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

    pub(crate) fn refit_town_bindings(&mut self) {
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
                let point = self.refit_point(at.point, at.level)?;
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
        records.retain(|a| {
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
                    fx.interior_tiles.contains(&a.at.point)
                        && AffordanceKind::town_service(fx, a.at) != Some(a.kind)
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
    fn only_unfitted_positions_migrate_and_only_displaced_services_are_replaced() {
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
                    .find(|&&p| w.refit_point(p, 1).is_some())?;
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
        assert_eq!(snapshot["town_layout"], "FittedV1");
        snapshot["player"] = serde_json::json!(blocked);
        snapshot["player_level"] = serde_json::json!(1);
        assert!(matches!(
            w.restore_matching_json(&snapshot.to_string()),
            Err(SaveError::UnwalkableStorey(_))
        ));
        snapshot.as_object_mut().unwrap().remove("town_layout");
        let loaded = w.restore_matching_json(&snapshot.to_string()).unwrap();
        let expected = w.refit_point(blocked, 1).unwrap();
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
