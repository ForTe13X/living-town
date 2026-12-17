//! 3-Layer AI Architecture (Layer 1 Reactive Interrupts, Layer 2 Utility Scorer with
//! `+25%` commitment hysteresis + 6-axis `Traits`, Layer 3 `HtnPlanner`, Smart Object
//! `AdvertisedAffordance` registry, and per-site/district `Blackboard`).

#![warn(clippy::unwrap_used)]

pub mod affordances;
pub mod blackboard;
pub mod htn;
pub mod social_acting;
pub mod traits;
pub mod utility;

use crate::agents::{AgentId, FLAG_ALIVE};
use crate::{Sandbox, WorldSource};
use affordances::{AffordanceKind, AffordanceRegistry};
use blackboard::Blackboard;
use htn::{HtnPlan, HtnPlanner};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use traits::Traits;
use utility::{AiGoal, EmergencyInterrupt, ScoredDecision, UtilityContext, UtilityScorer};
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiBrainState {
    pub traits: Traits,
    pub current_goal: AiGoal,
    pub goal_switches: u32,
    pub last_interrupt: Option<EmergencyInterrupt>,
    pub plan: HtnPlan,
}

impl Default for AiBrainState {
    fn default() -> Self {
        Self {
            traits: Traits::default(),
            current_goal: AiGoal::Idle,
            goal_switches: 0,
            last_interrupt: None,
            plan: HtnPlan::default(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AiWorldState {
    pub affordances: AffordanceRegistry,
    pub blackboard: Blackboard,
    pub brains: FxHashMap<AgentId, AiBrainState>,
}

impl Sandbox {
    pub fn ai_affordances(&self) -> &AffordanceRegistry {
        &self.ai_state.affordances
    }

    pub fn ai_affordances_mut(&mut self) -> &mut AffordanceRegistry {
        &mut self.ai_state.affordances
    }

    pub fn ai_blackboard(&self) -> &Blackboard {
        &self.ai_state.blackboard
    }

    pub fn ai_blackboard_mut(&mut self) -> &mut Blackboard {
        &mut self.ai_state.blackboard
    }

    pub fn ai_brain(&self, agent: AgentId) -> Option<&AiBrainState> {
        self.ai_state.brains.get(&agent)
    }

    /// Register Smart Object affordances from a generated building's `FixtureSlot`s & `R2VenueKind`s.
    pub fn index_building_affordances(&mut self, building: Point) {
        let source = self.generator.clone();
        let WorldSource::Region(region) = source.as_ref() else {
            return;
        };
        let mut plans = region.buildings_in_chunk(building.chunk());
        let Some(plan) = plans.drain(..).find(|b| b.id == building) else {
            return;
        };
        let door = plan.door;
        let fixtures = region.building_fixtures(&plan);
        for slot in fixtures {
            if let Some(kind) = AffordanceKind::from_fixture(slot.kind) {
                let power = matches!(
                    kind,
                    AffordanceKind::CoffeeMachine
                        | AffordanceKind::Toaster
                        | AffordanceKind::Fridge
                        | AffordanceKind::Television
                );
                let water = matches!(
                    kind,
                    AffordanceKind::Shower | AffordanceKind::Toilet | AffordanceKind::Vanity
                );
                self.ai_state.affordances.register(
                    kind,
                    StoreyPosition {
                        point: slot.point,
                        level: 0,
                    },
                    building,
                    power,
                    water,
                    100,
                    1,
                );
            }
        }
        if let Some(venue) = region.building_r2_venue(building) {
            self.ai_state.affordances.register(
                AffordanceKind::for_r2_venue(venue),
                StoreyPosition {
                    point: door,
                    level: 0,
                },
                building,
                false,
                false,
                120,
                8,
            );
        }
    }

    /// Evaluate 3-layer AI for one agent (`Layer 1` -> `Layer 2` -> `Layer 3`).
    pub fn evaluate_agent_ai(
        &mut self,
        agent: AgentId,
        ctx: UtilityContext,
    ) -> Option<ScoredDecision> {
        if !self.agents.is_alive(agent) {
            return None;
        }
        let stable_id = self.agents.get_warm(agent)?.stable_id;
        let needs = self.agents.needs_of(agent);
        let conditions = self.agents.conditions_of(agent);
        let brain = self
            .ai_state
            .brains
            .entry(agent)
            .or_insert_with(|| AiBrainState {
                traits: Traits::from_stable_id(stable_id),
                ..Default::default()
            });
        let decision =
            UtilityScorer::select_goal(brain.current_goal, needs, conditions, brain.traits, ctx);
        if decision.switched {
            brain.goal_switches = brain.goal_switches.saturating_add(1);
            brain.current_goal = decision.goal;
            let pos = if let Some(k) = self.agents.get_kinematic(agent) {
                Point::new(k.pos_x, k.pos_y)
            } else {
                self.player
            };
            let power_available = self.routines.utilities.power_on
                && self
                    .utilities_sim
                    .districts
                    .get(&crate::utilities_sim::district_anchor_for(
                        &self.generator,
                        pos,
                    ))
                    .is_none_or(|d| d.power_on);
            let variant = self
                .routines
                .agents
                .get(&agent)
                .and_then(|s| s.chain.as_ref())
                .map_or(
                    crate::routines::atomic::BreakfastVariant::GrilledToast,
                    |c| c.breakfast_variant,
                );
            let has_moka = self
                .agents
                .bag_of(agent)
                .iter()
                .any(|s| s.item == crate::stock::ItemKind::MokaPot && s.quantity > 0);
            brain.plan = HtnPlanner::decompose_for_agent(
                decision.goal,
                matches!(
                    decision.goal,
                    AiGoal::CommuteToWork | AiGoal::WorkShift | AiGoal::EveningLeisure(_)
                ),
                variant,
                power_available,
                has_moka,
            );
        }
        brain.last_interrupt = decision.interrupt;
        Some(decision)
    }

    pub fn step_all_agent_ai(&mut self, ctx_template: UtilityContext) -> usize {
        let mut evaluated = 0usize;
        let len = self.agents.kinematics().len();
        for idx in 1..len {
            if (self.agents.kinematics()[idx].flags & FLAG_ALIVE) == 0 {
                continue;
            }
            let id = AgentId(idx as u32);
            if self.evaluate_agent_ai(id, ctx_template).is_some() {
                evaluated += 1;
            }
        }
        evaluated
    }
}
