//! Observe the actual counter, the teller and both sides of a finite exchange.
use super::{Position, Value, json};
use crate::{Expedition, bank_service};
use sandbox_world::{
    bank::{BankCustomer, BankPhase},
    stock::{ItemKind, ItemStack},
};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Idle,
    Requested,
    Ready,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Customer {
    None,
    Player,
    Resident,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Input {
    Request,
    Collect,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct BankWatch {
    phase: Phase,
    customer: Customer,
    completed: u32,
    action: Option<Input>,
    /// Delay relative to reaching this position, measured on the game clock.
    /// A cold replay can press E the same frame after a prepared handoff.
    #[serde(default)]
    input_delay_ms: u16,
}

impl BankWatch {
    pub(super) fn valid(self) -> bool {
        if self.input_delay_ms > 0 && self.action.is_none() {
            return false;
        }
        let valid_owner = (self.phase == Phase::Idle) == (self.customer == Customer::None);
        valid_owner
            && match self.action {
                Some(Input::Request) => {
                    self.phase == Phase::Requested && self.customer == Customer::Player
                }
                Some(Input::Collect) => self.phase == Phase::Idle && self.completed > 0,
                None => true,
            }
    }

    pub(super) fn input_due(self, elapsed: f32) -> bool {
        elapsed * 1000. >= f32::from(self.input_delay_ms)
    }

    pub(super) fn sample(self, exp: &mut Expedition, sent: &mut bool) -> Option<(bool, Value)> {
        let mut s = exp.world.bank_service()?;
        let mut pressed = false;
        if !*sent && let Some(input) = self.action {
            let expected = match input {
                Input::Request if s.phase == BankPhase::Idle && s.completed == self.completed => {
                    Some(bank_service::Action::Request)
                }
                Input::Collect
                    if s.phase == BankPhase::Ready
                        && s.customer == Some(BankCustomer::Player)
                        && s.completed.checked_add(1) == Some(self.completed) =>
                {
                    Some(bank_service::Action::Collect)
                }
                _ => None,
            };
            if let Some(expected) = expected {
                pressed = bank_service::interact(exp) == Some(expected);
                *sent = pressed;
                s = exp.world.bank_service()?;
            }
        }
        let phase = match s.phase {
            BankPhase::Idle => Phase::Idle,
            BankPhase::Requested => Phase::Requested,
            BankPhase::Ready => Phase::Ready,
        };
        let customer = match s.customer {
            None => Customer::None,
            Some(BankCustomer::Player) => Customer::Player,
            Some(BankCustomer::Resident(_)) => Customer::Resident,
        };
        let matched = (self.action.is_none() || *sent)
            && self.phase == phase
            && self.customer == customer
            && self.completed == s.completed;
        let actors = exp.world.inhabitants();
        let actor = |id| {
            actors.iter().find(|a| a.id == id).map(|a|
            json!({"id":id,"name":a.name,"at":a.at,"facing":a.facing,"activity":a.activity,"carrying":a.carrying}))
        };
        let drawer = exp
            .world
            .stock_on_floor(s.counter.level)
            .into_iter()
            .find(|b| b.at == s.counter)?;
        let quantities = |stacks: &[ItemStack]| {
            let count = |item| {
                stacks
                    .iter()
                    .filter(|s| s.item == item)
                    .map(|s| u32::from(s.quantity))
                    .sum::<u32>()
            };
            json!({"slips":count(ItemKind::DepositSlip),"rolls":count(ItemKind::CoinRoll)})
        };
        let player = Position {
            point: exp.world.player(),
            level: exp.world.player_level(),
        };
        let patron = match s.customer {
            Some(BankCustomer::Resident(id)) => actor(id),
            _ => None,
        };
        Some((
            matched,
            json!({"service":s,"input":pressed,"teller":actor(s.teller)?,"resident_customer":patron,
            "drawer":quantities(&drawer.stacks),"player":player,"inventory":quantities(&exp.world.inventory())}),
        ))
    }
}
