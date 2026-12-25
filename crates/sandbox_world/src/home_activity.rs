//! Household sessions use the generated chair, piano front and signed private entrance.
#[cfg(test)]
mod tests;
use crate::{PlayerActivity, Sandbox, stock::ItemKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    BuildingPlan, Point,
    furnishing::activity::{ActivityKind, ActivityRole, activity_groups},
    storeys::{FloorCellKind, FloorEdgeKind, StoreyPosition},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HomeActivityUse {
    pub kind: ActivityKind,
    pub fixture: StoreyPosition,
    pub position: StoreyPosition,
    pub facing: u8,
    pub approach: Point,
    pub started_tick: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskDocument {
    pub text: String,
    pub revision: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HomeActivityResult {
    Started(HomeActivityUse),
    Ate(HomeActivityUse, ItemKind),
    NeedsFood,
    Occupied,
    OutOfReach,
    AlreadyUsing,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct HomeStand {
    pub entrance: StoreyPosition,
    pub subject: Point,
    pub session: HomeActivityUse,
}

pub(crate) fn stands(b: &BuildingPlan, level: i8) -> impl Iterator<Item = HomeStand> + '_ {
    activity_groups(b, level).flat_map(move |g| {
        g.fixtures.iter().filter_map(move |f| {
            let (point, facing) = match (g.kind, f.role) {
                (ActivityKind::Study, ActivityRole::DeskChair)
                | (ActivityKind::Dining, ActivityRole::DiningChair) => (f.point, f.facing),
                (ActivityKind::Music, ActivityRole::PianoLeft | ActivityRole::PianoRight) => {
                    (f.approach, (f.facing + 2) % 4)
                }
                _ => return None,
            };
            Some(HomeStand {
                entrance: g.entrance,
                subject: f.point,
                session: HomeActivityUse {
                    kind: g.kind,
                    fixture: StoreyPosition {
                        point: g.anchor,
                        level,
                    },
                    position: StoreyPosition { point, level },
                    facing,
                    approach: f.approach,
                    started_tick: 0,
                },
            })
        })
    })
}

fn valid_text(text: &str) -> bool {
    text.len() <= 512
        && text
            .chars()
            .all(|c| !c.is_control() || matches!(c, '\n' | '\t'))
}

impl Sandbox {
    pub fn player_home_activity(&self) -> Option<HomeActivityUse> {
        match self.activity {
            PlayerActivity::HomeActivity(activity) => Some(activity),
            _ => None,
        }
    }

    fn home_stands(&self) -> impl Iterator<Item = HomeStand> + '_ {
        self.active_building_plan()
            .into_iter()
            .flat_map(|b| stands(b, self.player_level()))
    }

    fn available_home_stands(&self) -> impl Iterator<Item = HomeStand> + '_ {
        self.home_stands().filter(|s| {
            let a = s.session;
            self.player() == a.approach
                && self.is_walkable(a.approach)
                && (a.kind == ActivityKind::Music
                    || crate::cardinal_neighbors(a.approach, a.position.point)
                        && self
                            .floor_edge(a.approach, a.position.point, a.position.level)
                            .is_none())
        })
    }

    pub fn home_activity_in_reach(&self) -> Option<StoreyPosition> {
        let s = self
            .available_home_stands()
            .min_by_key(|s| (self.resident_at(s.session.position), s.subject))?;
        Some(StoreyPosition {
            point: s.subject,
            level: s.session.position.level,
        })
    }

    pub fn use_home_activity(
        &mut self,
        target: StoreyPosition,
        food: Option<ItemKind>,
    ) -> HomeActivityResult {
        if matches!(self.activity, PlayerActivity::HomeActivity(_)) {
            return HomeActivityResult::AlreadyUsing;
        }
        if !self.activity.is_free() || target.level != self.player_level() {
            return HomeActivityResult::OutOfReach;
        }
        // Both halves of a long dining table address its one fitted group.
        let tabletop = self.active_building_plan().and_then(|b| {
            activity_groups(b, target.level)
                .find(|g| {
                    g.kind == ActivityKind::Dining
                        && g.fixtures
                            .iter()
                            .any(|f| f.point == target.point && f.role == ActivityRole::DiningTable)
                })
                .map(|g| g.anchor)
        });
        let Some(s) = self
            .available_home_stands()
            .filter(|s| {
                s.subject == target.point
                    || s.session.fixture == target
                    || Some(s.session.fixture.point) == tabletop
            })
            .min_by_key(|s| {
                (
                    self.resident_at(s.session.position),
                    s.subject != target.point,
                    s.subject,
                )
            })
        else {
            return HomeActivityResult::OutOfReach;
        };
        let mut a = s.session;
        if self.resident_at(a.position)
            || (a.kind == ActivityKind::Music
                && self
                    .inhabitants()
                    .iter()
                    .any(|r| r.home_activity_fixture == Some(a.fixture)))
        {
            return HomeActivityResult::Occupied;
        }
        a.started_tick = self.inhabitant_tick();
        let result = if a.kind == ActivityKind::Dining {
            let meal = food.or_else(|| {
                self.inventory()
                    .into_iter()
                    .find(|s| s.item.is_food())
                    .map(|s| s.item)
            });
            let Some(meal) = meal.filter(|item| self.eat_item(*item)) else {
                return HomeActivityResult::NeedsFood;
            };
            HomeActivityResult::Ate(a, meal)
        } else {
            HomeActivityResult::Started(a)
        };
        self.player = a.position.point;
        self.activity = PlayerActivity::HomeActivity(a);
        self.update_hall_sight(true);
        self.sync_player_to_agent();
        result
    }

    /// Unified home activity verb for both active protagonist and autonomous NPCs.
    pub fn use_home_activity_for(
        &mut self,
        agent: crate::agents::AgentId,
        target: StoreyPosition,
        food: Option<ItemKind>,
    ) -> HomeActivityResult {
        if self.is_active_protagonist(agent) {
            return self.use_home_activity(target, food);
        }
        if !self.agents.is_alive(agent) {
            return HomeActivityResult::OutOfReach;
        }
        if self.actor_custody.home_activities.contains_key(&agent) {
            return HomeActivityResult::AlreadyUsing;
        }
        let pos = self.agent_position(agent);
        if target.level != pos.level
            || pos
                .point
                .x
                .abs_diff(target.point.x)
                .saturating_add(pos.point.y.abs_diff(target.point.y))
                > 2
        {
            return HomeActivityResult::OutOfReach;
        }
        let activity = HomeActivityUse {
            kind: ActivityKind::Study,
            fixture: target,
            position: target,
            facing: self.agents.get_kinematic(agent).map_or(0, |k| k.facing % 4),
            approach: pos.point,
            started_tick: self.inhabitant_tick(),
        };
        self.actor_custody.home_activities.insert(agent, activity);
        self.actor_custody
            .activities
            .insert(agent, PlayerActivity::HomeActivity(activity));
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = target.point.x;
            km.pos_y = target.point.y;
            km.flags |= crate::agents::FLAG_SEATED;
        }
        HomeActivityResult::Started(activity)
    }

    /// Unified leave home activity for both active protagonist and autonomous NPCs.
    pub fn leave_home_activity_for(&mut self, agent: crate::agents::AgentId) -> bool {
        if self.is_active_protagonist(agent) {
            return self.leave_home_activity();
        }
        let Some(a) = self.actor_custody.home_activities.remove(&agent) else {
            return false;
        };
        self.actor_custody.activities.remove(&agent);
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = a.approach.x;
            km.pos_y = a.approach.y;
            km.level = a.position.level;
            km.flags &= !crate::agents::FLAG_SEATED;
        }
        true
    }

    pub fn leave_home_activity(&mut self) -> bool {
        let PlayerActivity::HomeActivity(a) = self.activity else {
            return false;
        };
        if a.kind == ActivityKind::Music {
            self.activity = PlayerActivity::Free;
            return true;
        }
        let p = self.player();
        [
            a.approach,
            Point::new(p.x, p.y - 1),
            Point::new(p.x + 1, p.y),
            Point::new(p.x, p.y + 1),
            Point::new(p.x - 1, p.y),
        ]
        .into_iter()
        .any(|to| self.step(to.x - p.x, to.y - p.y))
    }

    pub(super) fn restore_home_activity(
        &mut self,
        at: StoreyPosition,
        s: HomeActivityUse,
        tick: u64,
    ) -> bool {
        if !self.activity.is_free()
            || at != s.position
            || s.started_tick > tick
            || !s.approach.in_bounds()
            || !self.restore_position(StoreyPosition {
                point: s.approach,
                level: at.level,
            })
            || !self.available_home_stands().any(|v| {
                HomeActivityUse {
                    started_tick: s.started_tick,
                    ..v.session
                } == s
            })
        {
            return false;
        }
        self.player = at.point;
        self.activity = PlayerActivity::HomeActivity(s);
        true
    }

    pub fn home_document(&self, terminal: StoreyPosition) -> Option<DeskDocument> {
        self.home_stands()
            .any(|s| s.session.kind == ActivityKind::Study && s.session.fixture == terminal)
            .then(|| {
                self.desk_documents
                    .get(&terminal)
                    .cloned()
                    .unwrap_or_default()
            })
    }

    /// Edit the single file on the occupied computer. One slot has no recurring paper yield.
    pub fn edit_home_document(&mut self, text: &str) -> Option<DeskDocument> {
        let a = self
            .player_home_activity()
            .filter(|s| s.kind == ActivityKind::Study && s.position.point == self.player())?;
        if !valid_text(text) {
            return None;
        }
        let mut doc = self
            .desk_documents
            .get(&a.fixture)
            .cloned()
            .unwrap_or_default();
        if doc.text != text {
            doc.revision = doc.revision.checked_add(1)?;
            doc.text = text.to_owned();
            self.desk_documents.insert(a.fixture, doc.clone());
        }
        Some(doc)
    }

    pub(super) fn restore_home_document(&mut self, at: StoreyPosition, doc: DeskDocument) -> bool {
        if !at.point.in_bounds()
            || doc.revision == 0
            || !valid_text(&doc.text)
            || self.desk_documents.contains_key(&at)
            || !self.interior_at(at).is_some_and(|b| {
                b.storeys()
                    .upper_home
                    .get(&at.level)
                    .into_iter()
                    .flatten()
                    .flat_map(|r| &r.activities)
                    .any(|g| g.kind == ActivityKind::Study && g.anchor == at.point)
            })
        {
            return false;
        }
        self.desk_documents.insert(at, doc);
        true
    }

    /// One original eight-pitch phrase per instrument and session, advanced by world ticks.
    pub fn audible_home_piano(&self) -> Option<(StoreyPosition, u8, u8)> {
        let playing = self
            .player_home_activity()
            .filter(|s| s.kind == ActivityKind::Music)
            .into_iter()
            .map(|s| (s.fixture, s.position, s.started_tick))
            .chain(self.resident_pianos())
            .filter(|(_, p, _)| p.level == self.player_level())
            .collect::<Vec<_>>();
        if playing.is_empty() {
            return None;
        }
        let floor = self.active_interior()?.floor(self.player_level())?;
        let start = self.player();
        let mut seen = BTreeSet::from([start]);
        let mut q = VecDeque::from([(start, 0u8)]);
        while let Some((p, dist)) = q.pop_front() {
            if let Some(&(anchor, _, started)) = playing
                .iter()
                .filter(|(_, at, _)| at.point == p)
                .min_by_key(|s| s.0)
            {
                let melody = [0, 2, 4, 3, 1, 5, 4, 7, 6, 4, 2, 1];
                let key = crate::stock::draw(
                    self.seed(),
                    &[anchor.point.x, anchor.point.y, i32::from(anchor.level)],
                );
                let idx = (self.inhabitant_tick() - started) % 12;
                return Some((anchor, melody[((idx + key % 12) % 12) as usize], 10 - dist));
            }
            if dist == 9 {
                continue;
            }
            for next in [
                Point::new(p.x, p.y - 1),
                Point::new(p.x + 1, p.y),
                Point::new(p.x, p.y + 1),
                Point::new(p.x - 1, p.y),
            ] {
                let door_open = |a| {
                    self.door_open_at(StoreyPosition {
                        point: a,
                        level: self.player_level(),
                    })
                };
                if floor
                    .cell(next)
                    .is_none_or(|c| !c.walkable() || c == FloorCellKind::Door && !door_open(next))
                    || floor.edge_between(p, next).is_some_and(
                        |e| !matches!(e.kind,FloorEdgeKind::Door{anchor} if door_open(anchor)),
                    )
                    || !seen.insert(next)
                {
                    continue;
                }
                q.push_back((next, dist + 1));
            }
        }
        None
    }
}
