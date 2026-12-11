use java_compat::numeric::{f2i, f2l, fmin};
use serde::{Deserialize, Serialize};

/// Scalar state of the inspected BaseAction methods. Character/UI/audio effects
/// belong to a separate host adapter and are not silently simulated here.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaseAction {
    pub current_time: f32,
    pub last_time: f32,
    pub prev_last_time: f32,
    pub max_time: i32,
    pub delta: f32,
    pub started: bool,
    pub wait_for_finished: bool,
    pub force_stop: bool,
    pub force_complete: bool,
}

impl Default for BaseAction {
    fn default() -> Self {
        Self {
            current_time: -2.0,
            last_time: -1.0,
            prev_last_time: 0.0,
            max_time: 60,
            delta: 0.0,
            started: false,
            wait_for_finished: false,
            force_stop: false,
            force_complete: false,
        }
    }
}

impl BaseAction {
    /// Original update arithmetic; the supplied multiplier is the observed
    /// GameTime.getMultiplier result, not a new fixed-step delta.
    pub fn update(&mut self, multiplier: f32) {
        self.prev_last_time = self.last_time;
        self.last_time = self.current_time;
        self.current_time += multiplier;
        if self.current_time < 0.0 {
            self.current_time = 0.0;
        }
        if self.max_time == -1 {
            return;
        }
        self.delta = if self.max_time == 0 {
            0.0
        } else {
            fmin(self.current_time / self.max_time as f32, 1.0)
        };
    }

    /// BaseAction.reset intentionally does not clear delta/history/wait/started.
    pub fn reset(&mut self) {
        self.current_time = 0.0;
        self.force_complete = false;
        self.force_stop = false;
    }

    pub fn reset_job_delta(&mut self) {
        self.delta = 0.0;
        self.current_time = 0.0;
    }

    pub fn set_job_delta(&mut self, delta: f32) {
        self.current_time = self.max_time as f32 * delta;
        self.delta = delta;
    }

    /// Scalar branch of BaseAction.start; character weapon-model effects are
    /// outside this projection, and start itself does not set `started`.
    pub fn start(&mut self) {
        self.force_complete = false;
        self.force_stop = false;
    }

    pub fn finished(&self) -> bool {
        !self.wait_for_finished && self.current_time >= self.max_time as f32 && self.max_time != -1
    }

    pub fn has_stalled(&self) -> bool {
        if !self.started {
            return false;
        }
        (self.last_time == self.current_time
            && self.last_time == self.prev_last_time
            && self.last_time < 0.0)
            || self.current_time < 0.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransactionState {
    Request,
    Accept,
    Done,
    Reject,
}

/// Server-clock half of an action. Client progress is independently BaseAction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerAction {
    pub id: i8,
    pub state: TransactionState,
    pub start_time: i64,
    pub duration: i64,
    pub end_time: i64,
}

impl ServerAction {
    pub fn new(last_id: &mut i8, start_ms: i64, duration: f32, fallback_ms: i64) -> Self {
        if *last_id == 0 {
            *last_id = last_id.wrapping_add(1);
        }
        let id = *last_id;
        *last_id = last_id.wrapping_add(1);
        let mut action = Self {
            id,
            state: TransactionState::Request,
            start_time: 0,
            duration: 0,
            end_time: 0,
        };
        action.set_time_data(start_ms, duration, fallback_ms);
        action
    }

    pub fn set_time_data(&mut self, start_ms: i64, duration: f32, fallback_ms: i64) {
        self.start_time = start_ms;
        self.duration = f2l(duration);
        let extent = if self.duration < 0 {
            fallback_ms
        } else {
            self.duration
        };
        self.end_time = self.start_time.wrapping_add(extent);
    }

    /// Returns whether the supplied perform callback was invoked. Network
    /// packet/logging effects are host boundaries, not represented by this bool.
    pub fn update(&mut self, now_ms: i64, perform_result: bool) -> bool {
        if self.state != TransactionState::Accept || self.end_time > now_ms {
            return false;
        }
        self.state = if perform_result {
            TransactionState::Done
        } else {
            TransactionState::Reject
        };
        true
    }
}

/// NetTimedAction.getDuration after its Lua Double→float adjustment boundary.
pub fn network_duration(adjusted_lua_duration: f64) -> f32 {
    let duration = adjusted_lua_duration as f32;
    if duration == -1.0 {
        duration
    } else {
        duration * 20.0
    }
}

/// Java LuaTimedActionNew lifecycle with recorded, non-mutating callback and
/// ActionManager boundaries. Actual Lua callback bodies remain external.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LuaAction {
    pub base: BaseAction,
    pub client: bool,
    pub custom_sync: bool,
    pub transaction_id: i8,
    pub table_max: Option<f64>,
    pub events: Vec<String>,
}

impl LuaAction {
    pub fn start(&mut self, created_id: i8) {
        self.base.start();
        self.base.current_time = 0.0;
        self.events.push("lua:start".into());
        if self.client && !self.custom_sync {
            self.base.wait_for_finished = true;
            self.events.push("net:create".into());
            self.transaction_id = created_id;
            self.base.started = true;
        }
    }

    pub fn update(
        &mut self,
        multiplier: f32,
        done: bool,
        rejected: bool,
        net_duration: i32,
        looped: bool,
    ) {
        self.base.update(multiplier);
        self.events.push(format!(
            "lua:update:{:08x}",
            self.base.current_time.to_bits()
        ));
        if self.client && !self.custom_sync {
            if done {
                self.base.force_complete = true;
            } else if rejected {
                self.base.force_stop = true;
            }
            if self.base.max_time == -1 {
                let duration = net_duration as f32 / 20.0f32;
                if duration > 0.0 && !looped {
                    self.table_max = Some(duration as f64);
                    self.base.max_time = f2i(duration);
                }
            }
        }
    }

    pub fn perform(&mut self) {
        self.events.push("lua:perform".into());
        if self.client && !self.custom_sync {
            self.events.push("net:remove".into());
        }
    }

    pub fn complete(&mut self) {
        if !self.client {
            self.events.push("lua:complete".into());
        }
    }

    pub fn stop(&mut self) {
        self.events.push("lua:stop".into());
        if self.client && !self.custom_sync {
            self.events.push("net:remove".into());
            if self.transaction_id != 0 {
                self.events.push("net:cancel".into());
            }
            self.base.started = false;
        }
    }
}

/// NetTimedAction protected-call boundaries. The returned event sequence is the
/// ordered Lua-caller observation, not a replacement implementation of Lua.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct NetDurationInputs {
    pub action_present: bool,
    pub server: bool,
    pub success: bool,
    pub duration: f64,
    pub adjust_success: bool,
    pub adjusted: f64,
    pub complete_result: Option<bool>,
}

pub fn net_duration_projection(input: NetDurationInputs) -> (f32, bool, Vec<String>) {
    let mut events = vec![];
    if !input.action_present {
        return (0.0, false, events);
    }
    events.push("getDuration".into());
    let duration = if input.success {
        let mut value = input.duration as f32;
        if input.server {
            events.push(format!("adjustMaxTime:{:08x}", value.to_bits()));
            if input.adjust_success {
                value = input.adjusted as f32;
            }
        }
        if value == -1.0 { -1.0 } else { value * 20.0f32 }
    } else {
        0.0
    };
    events.push("complete".into());
    (duration, input.complete_result.unwrap_or(false), events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentinel_wait_reset_and_history_are_distinct() {
        let mut action = BaseAction {
            max_time: -1,
            delta: 0.75,
            started: true,
            ..Default::default()
        };
        action.update(1.0);
        assert_eq!(action.current_time.to_bits(), 0.0f32.to_bits());
        assert_eq!(action.delta.to_bits(), 0.75f32.to_bits());
        assert!(!action.finished());
        assert!(action.has_stalled() == (action.current_time < 0.0));
        action.force_stop = true;
        action.reset();
        assert!(!action.force_stop);
        assert_eq!(action.last_time, -2.0);
        assert_eq!(action.delta, 0.75);
        action.max_time = 0;
        action.update(0.0);
        assert!(action.finished());
        action.wait_for_finished = true;
        assert!(!action.finished());
    }

    #[test]
    fn server_id_wrap_and_completion_are_separate_from_client_progress() {
        let mut id = 127;
        let mut server = ServerAction::new(&mut id, 100, 20.75, 999);
        assert_eq!((server.id, id, server.end_time), (127, -128, 120));
        assert!(!server.update(500, true));
        server.state = TransactionState::Accept;
        assert!(!server.update(119, true));
        assert!(server.update(120, false));
        assert_eq!(server.state, TransactionState::Reject);
        assert!(!server.update(121, true));
        id = 0;
        let sentinel = ServerAction::new(&mut id, 5, -1.0, 999);
        assert_eq!(
            (sentinel.id, id, sentinel.duration, sentinel.end_time),
            (1, 2, -1, 1004)
        );
    }
}
