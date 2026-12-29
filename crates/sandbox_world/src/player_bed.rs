mod town;
use super::{PlayerActivity, Point, Sandbox, StoreyPosition, cardinal_neighbors};
use serde::{Deserialize, Serialize};
use worldgen::{
    furnishing::{
        domestic::{DomesticFixture, DomesticRole},
        lodging::{GuestBed, guest_rooms},
    },
    regional::{DOMESTIC_ROOM_REGION_GENERATOR_VERSION, TWIN_GUEST_REGION_GENERATOR_VERSION},
};

/// The mattress is identified by its fitted head. The player occupies the
/// selected edge tile until standing up; other people can still use the aisle.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BedRest {
    pub head: StoreyPosition,
    pub approach: Point,
}

impl Sandbox {
    pub fn player_bed_rest(&self) -> Option<BedRest> {
        match self.activity {
            PlayerActivity::BedRest(rest) => Some(rest),
            _ => None,
        }
    }

    fn sleeping_at(&self, actor: crate::agents::AgentId, head: StoreyPosition) -> bool {
        self.agent_fixture_use(actor).is_some_and(|a| {
            a.at == head
                && a.service == crate::ai::affordances::AffordanceKind::Bed
                && a.activity == crate::routines::atomic::AtomicKind::Sleep
        })
    }

    pub fn player_resting_on(&self, head: StoreyPosition) -> bool {
        self.player_bed_rest().is_some_and(|rest| rest.head == head)
            || self.sleeping_at(self.active_protagonist_id(), head)
    }

    /// Continuous rest (the bed shortcut) can outlive a timed routine.
    /// A physical mattress remains occupied across a change of protagonist.
    pub fn bed_occupied(&self, head: StoreyPosition) -> bool {
        self.player_bed_rest().is_some_and(|rest| rest.head == head)
            || self.actor_custody.beds.values().any(|b| b.head == head)
            || self.ai_affordances().at_position(head).any(|ad| {
                ad.kind == crate::ai::affordances::AffordanceKind::Bed
                    && ad.claimed_by.iter().any(|&id| self.sleeping_at(id, head))
            })
    }

    /// Private beds use the same signed lease cells as meal preparation.
    /// An unoccupied unit has no tenant to displace.
    pub(crate) fn may_rest_at_home(
        &self,
        actor: crate::agents::AgentId,
        site: Point,
        at: StoreyPosition,
    ) -> bool {
        if self.resident_at_home(actor, at) {
            return self
                .household_of(actor)
                .is_some_and(|hh| hh.building == site);
        }
        !self.households().iter().any(|h| {
            h.building == site
                && h.members
                    .first()
                    .is_some_and(|m| self.resident_at_home(m.agent, at))
        })
    }

    pub(crate) fn bed_allows(
        &self,
        actor: crate::agents::AgentId,
        bed: &crate::ai::affordances::AdvertisedAffordance,
    ) -> bool {
        if self.bed_occupied(bed.at) {
            return false;
        }
        if let Some(side) = bed.standing() {
            return self.may_rest_at_home(actor, bed.building, side);
        }
        self.resolve_non_grid_at(bed.at.point)
            .is_none_or(|(_, fx)| self.can_use_town_bed(actor, &fx, bed.at))
    }

    fn take_fitted_bed(&mut self, actor: crate::agents::AgentId, head: StoreyPosition) -> bool {
        if self.agent_position(actor).level != head.level {
            return false;
        }
        self.control_for_action(actor, head, crate::PlayerFixtureActionKind::Bed)
            .is_some_and(|offer| {
                offer.at == head && self.start_fixture_action(actor, offer).accepted
            })
    }

    fn guest_beds(&self) -> impl Iterator<Item = &GuestBed> {
        self.active_building_plan()
            .filter(|_| self.generation_version() >= TWIN_GUEST_REGION_GENERATOR_VERSION)
            .into_iter()
            .flat_map(|b| guest_rooms(b, self.player_level))
            .flat_map(|r| &r.beds)
    }

    fn domestic_beds(&self) -> impl Iterator<Item = &DomesticFixture> {
        self.active_building_plan()
            .filter(|_| self.generation_version() >= DOMESTIC_ROOM_REGION_GENERATOR_VERSION)
            .into_iter()
            .flat_map(|b| b.domestic_rooms(self.player_level))
            .flat_map(|room| &room.fixtures)
            .filter(|bed| bed.role == DomesticRole::Bed && bed.footprint == [bed.point])
    }

    fn rest_target(&self, tile: Point, approach: Point) -> Option<Point> {
        self.guest_beds()
            .find(|bed| bed.occupied().any(|point| point == tile))
            .map(|bed| bed.head)
            .or_else(|| {
                self.domestic_beds()
                    .find(|bed| bed.point == tile && bed.working.contains(&approach))
                    .map(|bed| bed.point)
            })
    }

    pub(super) fn bed_has_resident(&self, head: StoreyPosition) -> bool {
        self.guest_beds()
            .find(|b| b.head == head.point)
            .is_some_and(|b| {
                b.occupied().any(|point| {
                    self.resident_at(StoreyPosition {
                        point,
                        level: head.level,
                    })
                })
            })
            || self.domestic_beds().any(|bed| bed.point == head.point) && self.resident_at(head)
    }

    fn seat_open_to(&self, tile: Point, approach: Point) -> bool {
        cardinal_neighbors(tile, approach)
            && self.is_walkable(approach)
            && self.floor_edge(tile, approach, self.player_level).is_none()
    }

    /// Use the adjacent part of the chosen mattress. Both the clicked tile and
    /// any resident's claim resolve back to the same generated bed.
    pub fn rest_on_bed(&mut self, tile: Point) -> bool {
        if self.active_non_grid_fixtures().is_some() {
            return self.take_town_bed(self.active_protagonist_id(), tile);
        }
        if !self.activity.is_free() || !self.seat_open_to(tile, self.player) {
            return false;
        }
        let actor = self.active_protagonist_id();
        let at = StoreyPosition {
            point: tile,
            level: self.player_level,
        };
        // Keep continuous rest and its saved position on existing
        // mattresses. A fitted extension also reserves its clear aisle.
        let installed = self.ai_affordances().at_position(at).find(|a| {
            a.kind == crate::ai::affordances::AffordanceKind::Bed && a.standing().is_some()
        });
        if installed.is_some_and(|bed| {
            bed.destination().point != self.player
                || !self
                    .ai_affordances()
                    .available(bed, self.inhabitant_tick(), None)
                || !self.bed_allows(actor, bed)
        }) {
            return false;
        }
        let Some(point) = self.rest_target(tile, self.player) else {
            return installed.is_some() && self.take_fitted_bed(actor, at);
        };
        let head = StoreyPosition {
            point,
            level: self.player_level,
        };
        if self.bed_has_resident(head)
            || self.bed_occupied(head)
            || self.active_building_plan().is_some_and(|plan| {
                plan.residential_floor(head.level)
                    && !self.may_rest_at_home(
                        actor,
                        plan.id,
                        StoreyPosition {
                            point: self.player,
                            level: head.level,
                        },
                    )
            })
        {
            return false;
        }
        self.activity = PlayerActivity::BedRest(BedRest {
            head,
            approach: self.player,
        });
        self.player = tile;
        self.update_hall_sight(true);
        self.sync_player_to_agent();
        true
    }

    /// Unified bed rest for both active protagonist and autonomous NPCs, resolving
    /// guest, domestic, and `v400` non-grid beds via `interior_lru` / `resolve_non_grid_at`.
    pub fn rest_on_bed_for(&mut self, agent: crate::agents::AgentId, tile: Point) -> bool {
        if self.is_active_protagonist(agent) {
            return self.rest_on_bed(tile);
        }
        if !self.agents.is_alive(agent) || !self.actor_activity_of(agent).is_free() {
            return false;
        }
        let pos = self.agent_position(agent);
        if self.resolve_non_grid_at(pos.point).is_some() || self.resolve_non_grid_at(tile).is_some()
        {
            return self.take_town_bed(agent, tile);
        }
        // An NPC must resolve the same control as a local player. A
        // nearby wall or arbitrary floor tile cannot become a mattress.
        self.take_fitted_bed(
            agent,
            StoreyPosition {
                point: tile,
                level: pos.level,
            },
        )
    }

    /// Unified leave-bed verb for both active protagonist and autonomous NPCs.
    pub fn leave_bed_for(&mut self, agent: crate::agents::AgentId) -> bool {
        if self.is_active_protagonist(agent) {
            return self.leave_bed();
        }
        if self
            .agent_routine(agent)
            .is_some_and(|a| a.active_player_fixture == Some(crate::PlayerFixtureActionKind::Bed))
        {
            return self.abort_agent_atomic(agent, true);
        }
        let Some(rest) = self.actor_custody.beds.remove(&agent) else {
            if let Some(km) = self.agents.get_kinematic_mut(agent)
                && (km.flags & crate::agents::FLAG_SLEEPING) != 0
            {
                km.flags &= !(crate::agents::FLAG_SEATED | crate::agents::FLAG_SLEEPING);
                return true;
            }
            return false;
        };
        self.actor_custody.activities.remove(&agent);
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = rest.approach.x;
            km.pos_y = rest.approach.y;
            km.level = rest.head.level;
            km.flags &= !(crate::agents::FLAG_SEATED | crate::agents::FLAG_SLEEPING);
        }
        true
    }

    /// Prefer the fitted approach when a player standing between beds uses the
    /// keyboard shortcut. Keep mouse selection and recorded input tile-specific.
    pub fn rest_on_adjacent_bed(&mut self) -> bool {
        let from = self.player;
        let town = self.active_non_grid_fixtures().is_some();
        let at = StoreyPosition {
            point: from,
            level: self.player_level,
        };
        // Both keyboard controls use the registered service when standing
        // at its control. A hotel guest can still select either adjacent twin.
        let bed = self
            .ai_affordances()
            .at_destination(at)
            .find(|a| {
                a.kind == crate::ai::affordances::AffordanceKind::Bed
                    && (town || a.standing() == Some(at))
            })
            .map(|a| a.at);
        if let Some(head) = bed {
            return self.activity.is_free()
                && self.take_fitted_bed(self.active_protagonist_id(), head);
        }
        if town {
            return [(0, 0), (0, -1), (1, 0), (0, 1), (-1, 0)]
                .into_iter()
                .any(|(dx, dy)| self.rest_on_bed(Point::new(from.x + dx, from.y + dy)));
        }
        let mut choices: Vec<_> = self
            .guest_beds()
            .flat_map(|b| {
                b.occupied()
                    .filter(move |p| cardinal_neighbors(*p, from))
                    .map(move |p| (b.approach != from, p != b.head, p))
            })
            .chain(
                self.domestic_beds()
                    .filter(|bed| bed.working.contains(&from))
                    .map(|bed| (false, false, bed.point)),
            )
            .collect();
        choices.sort_unstable();
        choices.into_iter().any(|(_, _, p)| self.rest_on_bed(p))
    }

    pub fn leave_bed(&mut self) -> bool {
        let PlayerActivity::BedRest(rest) = self.activity else {
            return self.player_active_fixture_action()
                == Some(crate::PlayerFixtureActionKind::Bed)
                && self.abort_agent_atomic(self.active_protagonist_id(), true);
        };
        let at = self.player;
        if self.active_non_grid_fixtures().is_some() {
            self.activity = PlayerActivity::Free;
            if self.player_active_fixture_action() == Some(crate::PlayerFixtureActionKind::Bed) {
                self.abort_agent_atomic(self.active_protagonist_id(), true);
            }
            return true;
        }
        let exits = [
            rest.approach,
            Point::new(at.x, at.y - 1),
            Point::new(at.x + 1, at.y),
            Point::new(at.x, at.y + 1),
            Point::new(at.x - 1, at.y),
        ];
        let allowed = self
            .domestic_beds()
            .find(|bed| bed.point == rest.head.point)
            .map_or([true; 5], |bed| exits.map(|to| bed.working.contains(&to)));
        exits.into_iter().zip(allowed).any(|(to, allowed)| {
            allowed && self.seat_open_to(at, to) && self.step(to.x - at.x, to.y - at.y)
        })
    }

    pub(super) fn restore_bed_position(&mut self, at: StoreyPosition, rest: BedRest) -> bool {
        if self.resolve_non_grid_at(at.point).is_some() {
            return self.restore_town_bed(at, rest);
        }
        if !self.activity.is_free()
            || rest.head.level != at.level
            || !rest.approach.in_bounds()
            || !self.restore_position(StoreyPosition {
                point: rest.approach,
                level: at.level,
            })
            || !self.seat_open_to(at.point, rest.approach)
            || self.rest_target(at.point, rest.approach) != Some(rest.head.point)
        {
            return false;
        }
        self.player = at.point;
        self.activity = PlayerActivity::BedRest(rest);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::{CORNER_RECEIVING_REGION_GENERATOR_VERSION, RegionalWorld};

    #[test]
    fn a_guest_can_sit_on_either_twin_and_reload_on_the_same_mattress() {
        let region = RegionalWorld::with_version(42, TWIN_GUEST_REGION_GENERATOR_VERSION).unwrap();
        let (street, beds) = region
            .motels()
            .iter()
            .find_map(|m| {
                let suite = guest_rooms(m.plan(), 1)
                    .iter()
                    .find(|r| r.shared_twin_surface().is_some())?;
                Some((m.street, [suite.beds[0], suite.beds[1]]))
            })
            .unwrap();
        let mut world = Sandbox::from_region_at(region, street).unwrap();
        let upper = |point| StoreyPosition { point, level: 1 };
        for (i, bed) in beds.iter().enumerate() {
            assert!(world.restore_position(upper(bed.approach)));
            assert!(!world.rest_on_bed(beds[1 - i].head));
            assert!(world.rest_on_adjacent_bed());
            assert_eq!(world.player(), bed.head);
            assert!(world.player_resting_on(upper(bed.head)));
            assert!(!world.player_resting_on(upper(beds[1 - i].head)));
            let save = world.to_json().unwrap();
            let mut loaded = world.restore_json(&save).unwrap();
            assert_eq!(save, loaded.to_json().unwrap());
            let mut edited: serde_json::Value = serde_json::from_str(&save).unwrap();
            edited["bed_rest"]["head"] = serde_json::json!(upper(beds[1 - i].head));
            assert!(world.restore_json(&edited.to_string()).is_err());
            assert!(loaded.leave_bed());
            assert_eq!(loaded.player(), bed.approach);
            assert!(loaded.player_bed_rest().is_none());
            world = loaded;
        }
    }

    #[test]
    fn a_domestic_bed_uses_its_signed_side_and_round_trips_on_the_upper_floor() {
        let region =
            RegionalWorld::with_version(42, DOMESTIC_ROOM_REGION_GENERATOR_VERSION).unwrap();
        let start = region.spawn();
        let mut world = Sandbox::from_region_at(region, start).unwrap();
        let upper = |point| StoreyPosition { point, level: 1 };
        let bed = Point::new(63137, -212108);
        let approach = Point::new(63137, -212109);
        let unsigned_side = Point::new(63138, -212108);

        assert!(world.restore_position(upper(approach)));
        assert_eq!(world.rest_target(bed, approach), Some(bed));
        assert_eq!(world.rest_target(bed, unsigned_side), None);
        assert_ne!(
            world.rest_target(bed, Point::new(63137, -212110)),
            Some(bed)
        );

        assert!(world.rest_on_bed(bed));
        assert_eq!(world.player(), bed);
        let rest = BedRest {
            head: upper(bed),
            approach,
        };
        assert_eq!(world.player_bed_rest(), Some(rest));

        let save = world.to_json().unwrap();
        let mut loaded = Sandbox::from_json(&save).unwrap();
        assert_eq!(loaded.player_bed_rest(), Some(rest));
        assert_eq!(loaded.to_json().unwrap(), save);

        let mut edited: serde_json::Value = serde_json::from_str(&save).unwrap();
        edited["bed_rest"]["approach"] = serde_json::json!(unsigned_side);
        assert!(world.restore_json(&edited.to_string()).is_err());

        assert!(loaded.leave_bed());
        assert_eq!(loaded.player(), approach);
        assert!(loaded.player_bed_rest().is_none());
        assert!(loaded.rest_on_adjacent_bed());
        assert_eq!(loaded.player_bed_rest(), Some(rest));
    }

    #[test]
    fn an_archived_domestic_cot_keeps_its_previous_behavior() {
        let region =
            RegionalWorld::with_version(42, CORNER_RECEIVING_REGION_GENERATOR_VERSION).unwrap();
        let start = region.spawn();
        let mut world = Sandbox::from_region_at(region, start).unwrap();
        let upper = |point| StoreyPosition { point, level: 1 };
        let bed = Point::new(63137, -212108);
        let approach = Point::new(63137, -212109);

        assert!(world.restore_position(upper(approach)));
        assert!(!world.rest_on_bed(bed));
        assert!(!world.rest_on_adjacent_bed());
        assert!(!world.restore_bed_position(
            upper(bed),
            BedRest {
                head: upper(bed),
                approach
            }
        ));
    }
}
