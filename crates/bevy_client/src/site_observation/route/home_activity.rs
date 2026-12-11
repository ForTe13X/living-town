use super::{Expedition, Position, Value, json};
use sandbox_world::stock::ItemKind;
use serde::Deserialize;
use worldgen::furnishing::activity::ActivityKind;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Input {
    Use,
    Leave,
    EditDocument,
    SaveDocument,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    fixture: Position,
    kind: ActivityKind,
    using: bool,
    action: Option<Input>,
    from: Option<Position>,
    select: Option<Position>,
    food: Option<ItemKind>,
    text: Option<String>,
    draft: Option<String>,
    revision: Option<u32>,
    meals: Option<u32>,
    resident: Option<bool>,
    #[serde(default)]
    hold_ticks: u64,
}

impl Watch {
    pub(super) fn approach(&self, target: Position, sent: bool) -> Position {
        if sent {
            target
        } else {
            self.from.unwrap_or(target)
        }
    }

    pub(super) fn valid_at(&self, at: Position) -> bool {
        [Some(self.fixture), self.from, self.select]
            .into_iter()
            .flatten()
            .all(|p| p.level == at.level && p.point.in_bounds())
            && self
                .text
                .as_ref()
                .is_none_or(|s| s.len() <= 512 && self.kind == ActivityKind::Study)
            && (self.action != Some(Input::SaveDocument) || self.text.is_some() && self.using)
            && self
                .draft
                .as_ref()
                .is_none_or(|s| s.len() <= 512 && self.kind == ActivityKind::Study && self.using)
            && (self.action != Some(Input::EditDocument) || self.draft.is_some())
            && self.hold_ticks <= 96
    }

    pub(super) fn sample(&self, exp: &mut Expedition, sent: &mut bool) -> Option<(bool, Value)> {
        if !*sent && let Some(input) = self.action {
            *sent = match input {
                Input::Use => crate::home_activity::use_at(
                    exp,
                    self.select.unwrap_or(self.fixture),
                    self.food,
                ),
                Input::Leave => crate::home_activity::leave(exp),
                Input::EditDocument => {
                    if !crate::household_desk::open(exp) {
                        return None;
                    }
                    let draft = exp.desk_draft.as_mut()?;
                    draft.replace(self.draft.as_deref()?);
                    draft.text() == self.draft.as_deref()?
                }
                Input::SaveDocument => crate::household_desk::commit(exp),
            };
        }
        let world = &exp.world;
        let position = super::player(world);
        let use_state = world.player_home_activity();
        let active = use_state.is_some_and(|s| {
            s.fixture == self.fixture && s.kind == self.kind && s.position == position
        });
        let elapsed = use_state.map_or(0, |s| {
            world.inhabitant_tick().saturating_sub(s.started_tick)
        });
        let record = (self.kind == ActivityKind::Study)
            .then(|| world.home_document(self.fixture))
            .flatten();
        let people = world.inhabitants();
        let occupant = people.iter().find(|r| {
            r.home_activity_fixture == Some(self.fixture) && r.home_activity == Some(self.kind)
        });
        let ok = active == self.using
            && (self.action.is_none() || *sent)
            && self
                .draft
                .as_ref()
                .is_none_or(|t| exp.desk_draft.as_ref().is_some_and(|d| d.text() == t))
            && elapsed >= self.hold_ticks
            && self
                .text
                .as_ref()
                .is_none_or(|s| record.as_ref().is_some_and(|d| d.text == *s))
            && self
                .revision
                .is_none_or(|n| record.as_ref().is_some_and(|d| d.revision == n))
            && self.meals.is_none_or(|n| world.meals_eaten() == n)
            && self
                .resident
                .is_none_or(|expect| occupant.is_some() == expect);
        let audible = world.audible_home_piano();
        Some((
            ok,
            json!({"fixture":self.fixture,"kind":self.kind,"using":active,"player":position,
             "session":use_state,"draft":exp.desk_draft.as_ref().map(|d| d.text()),"input":*sent,"ticks_in_session":elapsed,"document":record,"meals":world.meals_eaten(),
             "inventory":world.inventory(),"piano":audible,"resident":occupant.map(|r|json!({"id":r.id,"name":r.name,"at":r.at,"facing":r.facing}))}),
        ))
    }
}
