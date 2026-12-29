//! Walk to a service through ordinary movement, latch and clock APIs.
use super::*;
use crate::actions::{ActionOutcome, ActionVerb};

pub(super) fn walk(w: &mut Sandbox, id: AgentId, at: StoreyPosition) -> usize {
    let path = w.local_actor_path(id, at.point).expect("within one unit");
    for &to in &path {
        let p = w.agent_position(id).point;
        let dest = StoreyPosition {
            point: to,
            level: at.level,
        };
        if let Some(door) = w.door_on_step(w.agent_position(id), dest)
            && !w.door_open_at(door)
        {
            assert_eq!(
                w.operate_door_for(id, to, true),
                crate::ActionResult::DoorOpened
            );
        }
        assert_eq!(
            w.execute_actor_action(
                id,
                ActionVerb::MoveStep {
                    dx: to.x - p.x,
                    dy: to.y - p.y,
                }
            ),
            ActionOutcome::Moved(to)
        );
    }
    assert_eq!(w.agent_position(id), at);
    path.len()
}

pub(super) fn tick(w: &mut Sandbox, id: AgentId, n: usize) {
    // Advance the clock along with the action. Calling the per-agent
    // integrator repeatedly at tick zero repeats the first hunger pulse.
    assert!(w.agents.is_alive(id));
    for _ in 0..n {
        w.advance_time(crate::WORLD_TICK);
    }
}

pub(super) fn select(
    w: &mut Sandbox,
    at: StoreyPosition,
    accepts: impl Fn(&Sandbox, PlayerUsableFixture) -> bool,
) -> usize {
    let id = w.active_protagonist_id();
    let first = w.usable_fixture_for(id).expect("a control at the fitting");
    let mut prompt = first;
    let mut turns = 0;
    loop {
        if prompt.at == at && accepts(w, prompt) {
            return turns;
        }
        prompt = w.cycle_player_fixture().expect("another control");
        turns += 1;
        assert!(prompt != first && turns < 32, "missing control at {at:?}");
    }
}
